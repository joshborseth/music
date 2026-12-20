package app.music.android.controller

import android.content.ComponentName
import android.content.Context
import android.content.Intent
import androidx.media3.session.MediaController
import androidx.media3.session.SessionToken
import app.music.android.media.AudioCache
import app.music.android.media.MediaEngineBridge
import app.music.android.media.MediaEngineHost
import app.music.android.media.PlaybackService
import app.music.android.network.ServerConfig
import app.music.android.network.SessionSocketClient
import app.music.android.network.SocketEvent
import app.music.android.playback.Connection
import app.music.android.playback.MediaKey
import app.music.android.playback.PlayOrder
import app.music.android.playback.PlaybackCommand
import app.music.android.playback.PlaybackModel
import app.music.android.playback.PlaybackReducer
import app.music.android.playback.PlaybackTransition
import app.music.android.protocol.Placement
import app.music.android.protocol.PlayingFrom
import app.music.android.protocol.RepeatMode
import app.music.android.protocol.ServerMessage
import app.music.android.protocol.SleepTimerChoice
import app.music.android.protocol.Song
import app.music.android.protocol.toSong
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.isActive
import kotlinx.coroutines.launch
import okhttp3.OkHttpClient

/**
 * Process-scoped playback coordinator that runs the pure [PlaybackReducer],
 * drives the WebSocket to `/session`, prefetches upcoming tracks into [AudioCache],
 * and keeps [PlaybackService] (Media3 ExoPlayer + MediaSession) in lockstep.
 */
class PlaybackController(
    private val context: Context,
    private val httpClient: OkHttpClient,
    private val serverConfig: ServerConfig,
    private val audioCache: AudioCache,
    private val scope: CoroutineScope,
    private val onUnauthorized: () -> Unit,
    private val onToggleLikeCurrent: (Song) -> Unit,
    private val isSongLiked: (String) -> Boolean,
) : MediaEngineHost {

    private val lock = Any()
    private val _model = MutableStateFlow(PlaybackModel(nowMs = System.currentTimeMillis()))
    val model: StateFlow<PlaybackModel> = _model.asStateFlow()

    private val socketClient = SessionSocketClient(httpClient, serverConfig, ::onSocketEvent)

    @Volatile
    private var mediaEngine: MediaEngineBridge? = null
    private var pendingLoad: PlaybackCommand.LoadPhoneAudio? = null
    private var mediaControllerStarted = false
    private var reconnectJob: Job? = null
    private var noticeJob: Job? = null
    private var clockJob: Job? = null
    private var isStarted = false

    fun start() {
        synchronized(lock) {
            if (isStarted) return
            isStarted = true
        }
        applyTransition {
            PlaybackReducer.completeLoadDeviceIdentity(
                it.copy(nowMs = System.currentTimeMillis()),
                serverConfig.deviceId,
                serverConfig.deviceName,
            )
        }
        socketClient.connect(_model.value.socketGeneration)
        startClockLoop()
    }

    fun stop() {
        synchronized(lock) {
            isStarted = false
        }
        reconnectJob?.cancel()
        clockJob?.cancel()
        socketClient.disconnect()
        mediaEngine?.stop()
        _model.value = PlaybackModel(nowMs = System.currentTimeMillis())
    }

    fun reconnectNow() {
        if (!isStarted) {
            start()
            return
        }
        reconnectJob?.cancel()
        val gen = synchronized(lock) {
            val next = _model.value.socketGeneration + 1
            _model.value = _model.value.copy(
                connection = Connection.Connecting,
                socketGeneration = next,
            )
            next
        }
        socketClient.connect(gen)
    }

    fun onAppBackgrounded() {
        applyTransition { PlaybackReducer.hideApp(it, System.currentTimeMillis()) }
    }

    fun onAppForegrounded() {
        if (!isStarted) return
        applyTransition { PlaybackReducer.returnToApp(it, System.currentTimeMillis()) }
    }

    fun attachMediaEngine(engine: MediaEngineBridge) {
        val toLoad: PlaybackCommand.LoadPhoneAudio?
        synchronized(lock) {
            mediaEngine = engine
            toLoad = pendingLoad
            pendingLoad = null
        }
        toLoad?.let { executeLoad(engine, it) }
        syncNotificationButtons()
    }

    fun detachMediaEngine(engine: MediaEngineBridge) {
        synchronized(lock) {
            if (mediaEngine === engine) mediaEngine = null
        }
    }

    fun syncNotificationButtons() {
        val current = _model.value
        val videoId = current.currentEntry?.track?.videoId
        val liked = videoId != null && isSongLiked(videoId)
        val shuffle = current.session?.state?.shuffle == true
        mediaEngine?.updateNotificationActions(isLiked = liked, isShuffle = shuffle)
    }

    // USER ACTIONS

    fun togglePlayback() = applyTransition { PlaybackReducer.togglePlayback(it) }
    fun setPlaying(playing: Boolean) = applyTransition { PlaybackReducer.setPlaying(it, playing) }
    fun skipToNext() = applyTransition { PlaybackReducer.skipToNext(it) }
    fun skipToPrevious() = applyTransition { PlaybackReducer.skipToPrevious(it) }
    fun seekTo(seconds: Double) = applyTransition { PlaybackReducer.seekTo(it, seconds) }
    fun skipBy(deltaSeconds: Double) = applyTransition { PlaybackReducer.skipBy(it, deltaSeconds) }
    fun scrub(seconds: Double) = applyTransition { PlaybackReducer.scrub(it, seconds) }
    fun cancelScrub() = applyTransition { PlaybackReducer.cancelScrub(it) }
    fun clickQueueEntry(entryId: String) = applyTransition { PlaybackReducer.clickQueueEntry(it, entryId) }
    fun removeEntry(entryId: String) = applyTransition { PlaybackReducer.removeEntry(it, entryId) }
    fun moveQueueEntry(entryId: String, beforeEntryId: String?) =
        applyTransition { PlaybackReducer.moveQueueEntry(it, entryId, beforeEntryId) }
    fun clearUpcoming() = applyTransition { PlaybackReducer.clearUpcoming(it) }
    fun transferToDevice(deviceId: String) = applyTransition { PlaybackReducer.transferToDevice(it, deviceId) }
    fun wakeDevice(deviceId: String) = applyTransition { PlaybackReducer.wakeDevice(it, deviceId) }
    fun setDeviceVolume(deviceId: String, level: Double) =
        applyTransition { PlaybackReducer.setDeviceVolume(it, deviceId, level) }
    fun setAutoplay(enabled: Boolean) = applyTransition { PlaybackReducer.setAutoplay(it, enabled) }
    fun setRepeat(mode: RepeatMode) = applyTransition { PlaybackReducer.setRepeat(it, mode) }
    fun setShuffle(enabled: Boolean) = applyTransition { PlaybackReducer.setShuffle(it, enabled) }
    fun setSoundCheck(enabled: Boolean) = applyTransition { PlaybackReducer.setSoundCheck(it, enabled) }
    fun setSleepTimer(timer: SleepTimerChoice?) = applyTransition { PlaybackReducer.setSleepTimer(it, timer) }
    fun dismissNotice() = applyTransition { PlaybackReducer.dismissNotice(it) }
    fun showNotice(message: String) = applyTransition { PlaybackReducer.receiveNotice(it, message) }

    fun playSongs(
        songs: List<Song>,
        startIndex: Int = 0,
        playingFrom: PlayingFrom? = null,
        order: PlayOrder = PlayOrder.KeepShuffle,
    ) = applyTransition { PlaybackReducer.playSongs(it, songs, startIndex, playingFrom, order) }

    fun startRadio(song: Song) = applyTransition { PlaybackReducer.startRadio(it, song) }

    fun playStationRadio(songs: List<Song>, playingFrom: PlayingFrom) =
        applyTransition { PlaybackReducer.playStationRadio(it, songs, playingFrom) }

    fun enqueueSongs(songs: List<Song>, placement: Placement) =
        applyTransition { PlaybackReducer.enqueueSongs(it, songs, placement) }

    // MEDIA ENGINE HOST CALLBACKS

    override fun onMediaKey(key: MediaKey) {
        applyTransition { PlaybackReducer.pressMediaKey(it, key) }
    }

    override fun onMediaSeekTo(seconds: Double) {
        seekTo(seconds)
    }

    override fun onMediaToggleLike() {
        val track = _model.value.currentEntry?.track ?: return
        onToggleLikeCurrent(track.toSong())
    }

    override fun onMediaToggleShuffle() {
        val current = _model.value.session?.state?.shuffle ?: false
        setShuffle(!current)
    }

    override fun onAudioTimeUpdate(entryId: String, seconds: Double) {
        applyTransition { PlaybackReducer.updatePhoneAudioTime(it, entryId, seconds, System.currentTimeMillis()) }
    }

    override fun onAudioBufferingChanged(entryId: String, isBuffering: Boolean) {
        applyTransition { PlaybackReducer.changePhoneAudioBuffering(it, entryId, isBuffering) }
    }

    override fun onAudioEnded(entryId: String) {
        applyTransition { PlaybackReducer.endPhoneAudio(it, entryId) }
    }

    override fun onAudioFailed(entryId: String, message: String) {
        applyTransition { PlaybackReducer.failPhoneAudio(it, entryId, message) }
    }

    override fun onAudioSystemPlayStateChanged(entryId: String, isPlaying: Boolean) {
        applyTransition { PlaybackReducer.followPhoneAudio(it, entryId, isPlaying) }
    }

    // SOCKET EVENTS

    private fun onSocketEvent(event: SocketEvent) {
        when (event) {
            is SocketEvent.Opened -> {
                if (event.generation != _model.value.socketGeneration) return
                applyTransition { PlaybackReducer.acquireSessionSocket(it) }
            }
            is SocketEvent.Message -> {
                if (event.generation != _model.value.socketGeneration) return
                when (val msg = event.message) {
                    is ServerMessage.State -> {
                        applyTransition {
                            PlaybackReducer.receiveSessionState(
                                it,
                                msg.state,
                                msg.serverNow,
                                msg.ack,
                                System.currentTimeMillis(),
                            )
                        }
                        syncNotificationButtons()
                    }
                    is ServerMessage.Notice -> {
                        applyTransition { PlaybackReducer.receiveNotice(it, msg.message) }
                    }
                    is ServerMessage.SetVolume -> Unit
                }
            }
            is SocketEvent.Closed -> {
                if (event.generation != _model.value.socketGeneration) return
                applyTransition { PlaybackReducer.closeSessionSocket(it) }
            }
            is SocketEvent.Unauthorized -> {
                if (event.generation != _model.value.socketGeneration) return
                onUnauthorized()
            }
        }
    }

    // REDUCER DISPATCH & COMMAND EXECUTION

    private fun applyTransition(step: (PlaybackModel) -> PlaybackTransition) {
        val commands: List<PlaybackCommand>
        synchronized(lock) {
            val result = step(_model.value)
            _model.value = result.model
            commands = result.commands
        }
        commands.forEach(::executeCommand)
    }

    private fun executeCommand(cmd: PlaybackCommand) {
        when (cmd) {
            is PlaybackCommand.SendToSession -> {
                socketClient.send(cmd.message)
            }
            is PlaybackCommand.SendLocalChange -> {
                val seq = socketClient.send(cmd.message)
                applyTransition { PlaybackReducer.completeSendLocalChange(it, seq) }
            }
            is PlaybackCommand.SendHandOver -> {
                socketClient.sendBatch(cmd.messages)
            }
            is PlaybackCommand.SendQueueMove -> {
                val seq = socketClient.send(cmd.message)
                applyTransition { PlaybackReducer.completeSendQueueMove(it, cmd.message.entryId, seq) }
            }
            is PlaybackCommand.SendQueueClear -> {
                val seq = socketClient.send(app.music.android.protocol.ClientMessage.ClearUpcoming)
                applyTransition { PlaybackReducer.completeSendQueueClear(it, seq) }
            }
            is PlaybackCommand.LoadPhoneAudio -> {
                ensureServiceBound()
                val engine = synchronized(lock) {
                    val existing = mediaEngine
                    if (existing == null) pendingLoad = cmd
                    existing
                }
                if (engine != null) {
                    executeLoad(engine, cmd)
                }
            }
            is PlaybackCommand.SetPhoneAudioPlaying -> {
                mediaEngine?.setPlaying(cmd.isPlaying)
            }
            is PlaybackCommand.SeekPhoneAudio -> {
                mediaEngine?.seekTo(cmd.seconds)
            }
            is PlaybackCommand.StopPhoneAudio -> {
                synchronized(lock) { pendingLoad = null }
                mediaEngine?.stop()
            }
            is PlaybackCommand.PrefetchSongs -> {
                val origin = serverConfig.origin.value.trimEnd('/')
                scope.launch(Dispatchers.IO) {
                    for (videoId in cmd.videoIds.distinct().take(4)) {
                        audioCache.prefetch(videoId, serverConfig.audioUrl(videoId, origin), origin)
                    }
                }
            }
            is PlaybackCommand.WaitBeforeHideNotice -> {
                noticeJob?.cancel()
                noticeJob = scope.launch {
                    delay(3_000L)
                    applyTransition { PlaybackReducer.dismissNotice(it, cmd.message) }
                }
            }
            is PlaybackCommand.WaitBeforeReconnect -> {
                reconnectJob?.cancel()
                reconnectJob = scope.launch {
                    delay(2_500L)
                    applyTransition { PlaybackReducer.completeWaitBeforeReconnect(it) }
                    if (isStarted && _model.value.connection == Connection.Connecting) {
                        socketClient.connect(_model.value.socketGeneration)
                    }
                }
            }
            is PlaybackCommand.ReconnectFreshSocket -> {
                reconnectJob?.cancel()
                socketClient.connect(cmd.generation)
            }
        }
    }

    private fun executeLoad(engine: MediaEngineBridge, cmd: PlaybackCommand.LoadPhoneAudio) {
        engine.loadTrack(
            entryId = cmd.entryId,
            videoId = cmd.videoId,
            title = cmd.title,
            artists = cmd.artists,
            album = cmd.album,
            artworkUrl = cmd.artworkUrl,
            durationSeconds = cmd.durationSeconds,
            startSeconds = cmd.startSeconds,
            isPlaying = cmd.isPlaying,
        )
        syncNotificationButtons()
    }

    private fun ensureServiceBound() {
        if (mediaControllerStarted) return
        mediaControllerStarted = true
        runCatching {
            val intent = Intent(context, PlaybackService::class.java)
            context.startService(intent)
            val token = SessionToken(context, ComponentName(context, PlaybackService::class.java))
            MediaController.Builder(context, token).buildAsync()
        }
    }

    private fun startClockLoop() {
        clockJob?.cancel()
        clockJob = scope.launch {
            while (isActive) {
                delay(500L)
                val current = _model.value
                if (current.isPlaying || current.session?.state?.sleepTimer != null) {
                    applyTransition { PlaybackReducer.tickClock(it, System.currentTimeMillis()) }
                }
            }
        }
    }
}
