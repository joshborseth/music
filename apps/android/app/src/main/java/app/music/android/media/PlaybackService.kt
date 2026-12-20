package app.music.android.media

import android.app.PendingIntent
import android.content.Intent
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.os.Bundle
import android.os.Handler
import android.os.Looper
import android.util.Log
import androidx.annotation.OptIn
import androidx.media3.common.AudioAttributes
import androidx.media3.common.C
import androidx.media3.common.ForwardingPlayer
import androidx.media3.common.MediaItem
import androidx.media3.common.MediaMetadata
import androidx.media3.common.PlaybackException
import androidx.media3.common.Player
import androidx.media3.common.util.UnstableApi
import androidx.media3.exoplayer.ExoPlayer
import androidx.media3.session.CommandButton
import androidx.media3.session.MediaSession
import androidx.media3.session.MediaSessionService
import androidx.media3.session.SessionCommand
import androidx.media3.session.SessionResult
import app.music.android.JoshifyApplication
import app.music.android.MainActivity
import app.music.android.R
import app.music.android.playback.MediaKey
import com.google.common.util.concurrent.Futures
import com.google.common.util.concurrent.ListenableFuture
import java.io.ByteArrayOutputStream
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.cancel
import kotlinx.coroutines.delay
import kotlinx.coroutines.isActive
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import okhttp3.Request

/**
 * Callback bridge between [PlaybackService] (ExoPlayer + Media3 MediaSession)
 * and the application's [app.music.android.controller.PlaybackController].
 */
interface MediaEngineHost {
    fun onMediaKey(key: MediaKey)
    fun onMediaSeekTo(seconds: Double)
    fun onMediaToggleLike()
    fun onMediaToggleShuffle()
    fun onAudioTimeUpdate(entryId: String, seconds: Double)
    fun onAudioBufferingChanged(entryId: String, isBuffering: Boolean)
    fun onAudioEnded(entryId: String)
    fun onAudioFailed(entryId: String, message: String)
    fun onAudioSystemPlayStateChanged(entryId: String, isPlaying: Boolean)
}

interface MediaEngineBridge {
    fun loadTrack(
        entryId: String,
        videoId: String,
        title: String,
        artists: String,
        album: String?,
        artworkUrl: String?,
        durationSeconds: Double?,
        startSeconds: Double,
        isPlaying: Boolean,
    )
    fun setPlaying(isPlaying: Boolean)
    fun seekTo(seconds: Double)
    fun stop()
    fun updateNotificationActions(isLiked: Boolean, isShuffle: Boolean)
}

/**
 * Foreground Media3 [MediaSessionService] that keeps playback alive when the phone
 * locks or the app is swiped away, supplies local album artwork bytes so JoshOS
 * displays cover art everywhere without web leaks, and adds Like & Shuffle buttons
 * to the media notification.
 */
@OptIn(UnstableApi::class)
class PlaybackService : MediaSessionService(), MediaEngineBridge {

    private val mainHandler = Handler(Looper.getMainLooper())
    private val serviceScope = CoroutineScope(SupervisorJob() + Dispatchers.Main.immediate)

    private lateinit var exoPlayer: ExoPlayer
    private lateinit var sessionPlayer: Player
    private var mediaSession: MediaSession? = null

    private var currentEntryId: String? = null
    private var currentArtworkUrl: String? = null
    private var artworkJob: Job? = null
    private var positionJob: Job? = null
    private var isInternalStateChange = false
    private var cachedIsLiked = false
    private var cachedIsShuffle = false

    private val appContainer
        get() = (application as JoshifyApplication).container

    private val host: MediaEngineHost
        get() = appContainer.playbackController

    override fun onCreate() {
        super.onCreate()

        val audioAttributes = AudioAttributes.Builder()
            .setUsage(C.USAGE_MEDIA)
            .setContentType(C.AUDIO_CONTENT_TYPE_MUSIC)
            .build()

        exoPlayer = ExoPlayer.Builder(this)
            .setMediaSourceFactory(appContainer.audioCache.createMediaSourceFactory())
            .setAudioAttributes(audioAttributes, /* handleAudioFocus = */ true)
            .setHandleAudioBecomingNoisy(true)
            .setWakeMode(C.WAKE_MODE_NETWORK)
            .build()

        exoPlayer.addListener(playerListener)

        sessionPlayer = object : ForwardingPlayer(exoPlayer) {
            override fun getAvailableCommands(): Player.Commands {
                return super.getAvailableCommands().buildUpon()
                    .add(Player.COMMAND_PLAY_PAUSE)
                    .add(Player.COMMAND_SEEK_TO_NEXT)
                    .add(Player.COMMAND_SEEK_TO_NEXT_MEDIA_ITEM)
                    .add(Player.COMMAND_SEEK_TO_PREVIOUS)
                    .add(Player.COMMAND_SEEK_TO_PREVIOUS_MEDIA_ITEM)
                    .add(Player.COMMAND_SEEK_IN_CURRENT_MEDIA_ITEM)
                    .build()
            }

            override fun play() {
                host.onMediaKey(MediaKey.Play)
            }

            override fun pause() {
                host.onMediaKey(MediaKey.Pause)
            }

            override fun setPlayWhenReady(playWhenReady: Boolean) {
                host.onMediaKey(if (playWhenReady) MediaKey.Play else MediaKey.Pause)
            }

            override fun seekToNext() {
                host.onMediaKey(MediaKey.NextTrack)
            }

            override fun seekToNextMediaItem() {
                host.onMediaKey(MediaKey.NextTrack)
            }

            override fun seekToPrevious() {
                host.onMediaKey(MediaKey.PreviousTrack)
            }

            override fun seekToPreviousMediaItem() {
                host.onMediaKey(MediaKey.PreviousTrack)
            }

            override fun seekTo(positionMs: Long) {
                host.onMediaSeekTo(positionMs / 1000.0)
            }

            override fun hasNextMediaItem(): Boolean = true
            override fun hasPreviousMediaItem(): Boolean = true
        }

        val openPlayerIntent = PendingIntent.getActivity(
            this,
            100,
            Intent(this, MainActivity::class.java).apply {
                action = MainActivity.ACTION_OPEN_PLAYER
                flags = Intent.FLAG_ACTIVITY_SINGLE_TOP or Intent.FLAG_ACTIVITY_CLEAR_TOP
            },
            PendingIntent.FLAG_UPDATE_CURRENT or PendingIntent.FLAG_IMMUTABLE,
        )

        mediaSession = MediaSession.Builder(this, sessionPlayer)
            .setSessionActivity(openPlayerIntent)
            .setCallback(sessionCallback)
            .build()

        updateNotificationActions(cachedIsLiked, cachedIsShuffle)
        appContainer.playbackController.attachMediaEngine(this)

        positionJob = serviceScope.launch {
            while (isActive) {
                val entryId = currentEntryId
                if (entryId != null && exoPlayer.playbackState != Player.STATE_IDLE) {
                    val seconds = (exoPlayer.currentPosition.coerceAtLeast(0L)) / 1000.0
                    host.onAudioTimeUpdate(entryId, seconds)
                }
                delay(250L)
            }
        }
    }

    override fun onGetSession(controllerInfo: MediaSession.ControllerInfo): MediaSession? = mediaSession

    override fun onTaskRemoved(rootIntent: Intent?) {
        val player = mediaSession?.player
        if (player == null || !player.playWhenReady || player.mediaItemCount == 0) {
            stopSelf()
        }
    }

    override fun onDestroy() {
        appContainer.playbackController.detachMediaEngine(this)
        positionJob?.cancel()
        artworkJob?.cancel()
        serviceScope.cancel()
        mediaSession?.run {
            release()
            mediaSession = null
        }
        exoPlayer.removeListener(playerListener)
        exoPlayer.release()
        super.onDestroy()
    }

    // MEDIA ENGINE BRIDGE (called from PlaybackController on any thread)

    override fun loadTrack(
        entryId: String,
        videoId: String,
        title: String,
        artists: String,
        album: String?,
        artworkUrl: String?,
        durationSeconds: Double?,
        startSeconds: Double,
        isPlaying: Boolean,
    ) {
        runOnMain {
            currentEntryId = entryId
            currentArtworkUrl = artworkUrl

            val remoteUrl = appContainer.serverConfig.audioUrl(videoId)
            val playbackUri = appContainer.audioCache.playbackUri(videoId, remoteUrl)

            val metadataBuilder = MediaMetadata.Builder()
                .setTitle(title)
                .setArtist(artists)
                .setDisplayTitle(title)
                .setSubtitle(artists)
            if (!album.isNullOrBlank()) metadataBuilder.setAlbumTitle(album)
            if (durationSeconds != null && durationSeconds > 0) {
                metadataBuilder.setDurationMs((durationSeconds * 1000.0).toLong())
            }

            val mediaItem = MediaItem.Builder()
                .setMediaId(entryId)
                .setUri(playbackUri)
                .setMediaMetadata(metadataBuilder.build())
                .build()

            withInternalChange {
                exoPlayer.setMediaItem(mediaItem, (startSeconds * 1000.0).toLong().coerceAtLeast(0L))
                exoPlayer.prepare()
                exoPlayer.playWhenReady = isPlaying
            }

            if (!artworkUrl.isNullOrBlank()) {
                loadLocalArtworkForJoshOs(entryId, artworkUrl, metadataBuilder.build())
            }
        }
    }

    override fun setPlaying(isPlaying: Boolean) {
        runOnMain {
            withInternalChange {
                exoPlayer.playWhenReady = isPlaying
            }
        }
    }

    override fun seekTo(seconds: Double) {
        runOnMain {
            withInternalChange {
                exoPlayer.seekTo((seconds * 1000.0).toLong().coerceAtLeast(0L))
            }
        }
    }

    override fun stop() {
        runOnMain {
            artworkJob?.cancel()
            currentEntryId = null
            currentArtworkUrl = null
            withInternalChange {
                exoPlayer.stop()
                exoPlayer.clearMediaItems()
            }
        }
    }

    override fun updateNotificationActions(isLiked: Boolean, isShuffle: Boolean) {
        cachedIsLiked = isLiked
        cachedIsShuffle = isShuffle
        runOnMain {
            val session = mediaSession ?: return@runOnMain
            val likeButton = CommandButton.Builder(
                if (isLiked) CommandButton.ICON_HEART_FILLED else CommandButton.ICON_HEART_UNFILLED,
            )
                .setDisplayName(if (isLiked) "Unlike" else "Like")
                .setCustomIconResId(
                    if (isLiked) R.drawable.ic_media_heart_filled else R.drawable.ic_media_heart_outline,
                )
                .setSessionCommand(SessionCommand(CMD_TOGGLE_LIKE, Bundle.EMPTY))
                .build()

            val shuffleButton = CommandButton.Builder(
                if (isShuffle) CommandButton.ICON_SHUFFLE_ON else CommandButton.ICON_SHUFFLE_OFF,
            )
                .setDisplayName(if (isShuffle) "Shuffle on" else "Shuffle off")
                .setCustomIconResId(R.drawable.ic_media_shuffle)
                .setSessionCommand(SessionCommand(CMD_TOGGLE_SHUFFLE, Bundle.EMPTY))
                .build()

            session.setMediaButtonPreferences(listOf(likeButton, shuffleButton))
        }
    }

    /**
     * Fetches and shrinks cover art into local JPEG bytes embedded directly in
     * [MediaMetadata], so JoshOS's `NowPlaying` renders cover art on the control
     * center card, lock screen, and home widget without making any network requests.
     */
    private fun loadLocalArtworkForJoshOs(
        entryId: String,
        url: String,
        baseMetadata: MediaMetadata,
    ) {
        artworkJob?.cancel()
        artworkJob = serviceScope.launch {
            val bytes = withContext(Dispatchers.IO) { fetchShrunkArtworkBytes(url) } ?: return@launch
            if (currentEntryId != entryId || currentArtworkUrl != url) return@launch
            if (exoPlayer.mediaItemCount == 0) return@launch
            val currentItem = exoPlayer.currentMediaItem ?: return@launch
            val updatedMeta = baseMetadata.buildUpon()
                .setArtworkData(bytes, MediaMetadata.PICTURE_TYPE_FRONT_COVER)
                .build()
            val updatedItem = currentItem.buildUpon()
                .setMediaMetadata(updatedMeta)
                .build()
            exoPlayer.replaceMediaItem(exoPlayer.currentMediaItemIndex, updatedItem)
        }
    }

    private fun fetchShrunkArtworkBytes(url: String): ByteArray? = runCatching {
        val request = Request.Builder().url(url).get().build()
        val rawBytes = appContainer.httpClient.newCall(request).execute().use { resp ->
            if (!resp.isSuccessful) return null
            resp.body.bytes()
        }
        val decoded = BitmapFactory.decodeByteArray(rawBytes, 0, rawBytes.size) ?: return null
        val maxSide = 512
        val scaled = if (decoded.width > maxSide || decoded.height > maxSide) {
            val ratio = minOf(maxSide.toFloat() / decoded.width, maxSide.toFloat() / decoded.height)
            Bitmap.createScaledBitmap(
                decoded,
                (decoded.width * ratio).toInt().coerceAtLeast(1),
                (decoded.height * ratio).toInt().coerceAtLeast(1),
                true,
            ).also { decoded.recycle() }
        } else {
            decoded
        }
        val out = ByteArrayOutputStream()
        scaled.compress(Bitmap.CompressFormat.JPEG, 88, out)
        scaled.recycle()
        out.toByteArray()
    }.getOrNull()

    private val sessionCallback = object : MediaSession.Callback {
        override fun onConnect(
            session: MediaSession,
            controller: MediaSession.ControllerInfo,
        ): MediaSession.ConnectionResult {
            val sessionCommands = MediaSession.ConnectionResult.DEFAULT_SESSION_COMMANDS
                .buildUpon()
                .add(SessionCommand(CMD_TOGGLE_LIKE, Bundle.EMPTY))
                .add(SessionCommand(CMD_TOGGLE_SHUFFLE, Bundle.EMPTY))
                .build()
            return MediaSession.ConnectionResult.AcceptedResultBuilder(session)
                .setAvailableSessionCommands(sessionCommands)
                .build()
        }

        override fun onCustomCommand(
            session: MediaSession,
            controller: MediaSession.ControllerInfo,
            customCommand: SessionCommand,
            args: Bundle,
        ): ListenableFuture<SessionResult> {
            when (customCommand.customAction) {
                CMD_TOGGLE_LIKE -> host.onMediaToggleLike()
                CMD_TOGGLE_SHUFFLE -> host.onMediaToggleShuffle()
            }
            return Futures.immediateFuture(SessionResult(SessionResult.RESULT_SUCCESS))
        }
    }

    private val playerListener = object : Player.Listener {
        override fun onPlaybackStateChanged(playbackState: Int) {
            val entryId = currentEntryId ?: return
            when (playbackState) {
                Player.STATE_BUFFERING -> host.onAudioBufferingChanged(entryId, true)
                Player.STATE_READY -> host.onAudioBufferingChanged(entryId, false)
                Player.STATE_ENDED -> host.onAudioEnded(entryId)
                Player.STATE_IDLE -> Unit
            }
        }

        override fun onPlayWhenReadyChanged(playWhenReady: Boolean, reason: Int) {
            if (isInternalStateChange) return
            val entryId = currentEntryId ?: return
            // Report audio focus loss, becoming noisy (headphones unplugged), etc.
            if (reason == Player.PLAY_WHEN_READY_CHANGE_REASON_AUDIO_FOCUS_LOSS ||
                reason == Player.PLAY_WHEN_READY_CHANGE_REASON_AUDIO_BECOMING_NOISY
            ) {
                host.onAudioSystemPlayStateChanged(entryId, playWhenReady)
            }
        }

        override fun onPlayerError(error: PlaybackException) {
            val entryId = currentEntryId ?: return
            Log.w(TAG, "ExoPlayer error for $entryId: ${error.errorCodeName}", error)
            host.onAudioFailed(entryId, error.message ?: error.errorCodeName)
        }
    }

    private fun runOnMain(block: () -> Unit) {
        if (Looper.myLooper() == Looper.getMainLooper()) {
            block()
        } else {
            mainHandler.post(block)
        }
    }

    private inline fun withInternalChange(block: () -> Unit) {
        isInternalStateChange = true
        try {
            block()
        } finally {
            isInternalStateChange = false
        }
    }

    companion object {
        private const val TAG = "PlaybackService"
        const val CMD_TOGGLE_LIKE = "app.music.android.TOGGLE_LIKE"
        const val CMD_TOGGLE_SHUFFLE = "app.music.android.TOGGLE_SHUFFLE"
    }
}
