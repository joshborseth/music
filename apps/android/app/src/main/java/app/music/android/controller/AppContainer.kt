package app.music.android.controller

import android.content.Context
import androidx.lifecycle.DefaultLifecycleObserver
import androidx.lifecycle.LifecycleOwner
import androidx.lifecycle.ProcessLifecycleOwner
import app.music.android.media.AudioCache
import app.music.android.media.DownloadStore
import app.music.android.network.AuthCheckResult
import app.music.android.network.AuthClient
import app.music.android.network.MusicRpcClient
import app.music.android.network.PersistentCookieJar
import app.music.android.network.ServerConfig
import app.music.android.network.SignInResult
import app.music.android.protocol.AlbumSummary
import app.music.android.protocol.ArtistSummary
import app.music.android.protocol.HomeFeed
import app.music.android.protocol.LibrarySong
import app.music.android.protocol.MoodGroup
import app.music.android.protocol.MyLibrary
import app.music.android.protocol.PlaylistEdit
import app.music.android.protocol.Song
import app.music.android.protocol.Viewer
import coil3.ImageLoader
import coil3.network.okhttp.OkHttpNetworkFetcherFactory
import java.util.concurrent.TimeUnit
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.SupervisorJob
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch
import okhttp3.OkHttpClient

sealed interface AuthState {
    data object Checking : AuthState
    data class NeedsSignIn(val message: String? = null) : AuthState
    data class Ready(val viewer: Viewer) : AuthState
    data class OfflineReady(val reason: String) : AuthState
}

data class HomeUiState(
    val loading: Boolean = false,
    val feed: HomeFeed? = null,
    val newReleases: List<AlbumSummary> = emptyList(),
    val moreLikeSongs: List<Song> = emptyList(),
    val error: String? = null,
)

data class LibraryUiState(
    val loading: Boolean = false,
    val library: MyLibrary = MyLibrary(),
    val librarySongs: List<LibrarySong> = emptyList(),
    val loaded: Boolean = false,
    val error: String? = null,
)

class AppContainer(context: Context) {
    private val appContext = context.applicationContext
    val scope = CoroutineScope(SupervisorJob() + Dispatchers.Main.immediate)

    val serverConfig = ServerConfig(appContext)
    val cookieJar = PersistentCookieJar(appContext)

    val httpClient: OkHttpClient = OkHttpClient.Builder()
        .cookieJar(cookieJar)
        .connectTimeout(15, TimeUnit.SECONDS)
        .readTimeout(30, TimeUnit.SECONDS)
        .writeTimeout(30, TimeUnit.SECONDS)
        .pingInterval(20, TimeUnit.SECONDS)
        .build()

    val imageLoader: ImageLoader = ImageLoader.Builder(appContext)
        .components {
            add(OkHttpNetworkFetcherFactory(callFactory = { httpClient }))
        }
        .build()

    val authClient = AuthClient(httpClient, cookieJar)
    val audioCache = AudioCache(appContext, httpClient)
    val downloadStore = DownloadStore(appContext, audioCache, serverConfig, scope)
    val shortcutUpdater = ShortcutUpdater(appContext)

    private val _authState = MutableStateFlow<AuthState>(AuthState.Checking)
    val authState: StateFlow<AuthState> = _authState.asStateFlow()

    private val _homeState = MutableStateFlow(HomeUiState())
    val homeState: StateFlow<HomeUiState> = _homeState.asStateFlow()

    private val _libraryState = MutableStateFlow(LibraryUiState())
    val libraryState: StateFlow<LibraryUiState> = _libraryState.asStateFlow()

    private val _moodGroups = MutableStateFlow<List<MoodGroup>>(emptyList())
    val moodGroups: StateFlow<List<MoodGroup>> = _moodGroups.asStateFlow()

    val rpcClient = MusicRpcClient(
        httpClient = httpClient,
        serverConfig = serverConfig,
        onUnauthorized = { handleUnauthorized() },
    )

    val playbackController = PlaybackController(
        context = appContext,
        httpClient = httpClient,
        serverConfig = serverConfig,
        audioCache = audioCache,
        scope = scope,
        onUnauthorized = { handleUnauthorized() },
        onToggleLikeCurrent = { song -> toggleLike(song) },
        isSongLiked = { videoId -> videoId in _libraryState.value.library.likedVideoIds },
    )

    init {
        ProcessLifecycleOwner.get().lifecycle.addObserver(
            object : DefaultLifecycleObserver {
                override fun onStart(owner: LifecycleOwner) {
                    playbackController.onAppForegrounded()
                }

                override fun onStop(owner: LifecycleOwner) {
                    playbackController.onAppBackgrounded()
                }
            },
        )
    }

    fun bootstrap() {
        scope.launch {
            _authState.value = AuthState.Checking
            when (val check = authClient.checkSignedIn(serverConfig.origin.value)) {
                is AuthCheckResult.Ready -> enterApp()
                is AuthCheckResult.NeedsSignIn -> {
                    playbackController.stop()
                    _authState.value = AuthState.NeedsSignIn()
                }
                is AuthCheckResult.Unreachable -> {
                    if (downloadStore.state.value.collections.isNotEmpty()) {
                        playbackController.start()
                        _authState.value = AuthState.OfflineReady(check.message)
                    } else {
                        _authState.value = AuthState.NeedsSignIn(check.message)
                    }
                }
            }
        }
    }

    suspend fun signIn(origin: String, username: String, password: String): SignInResult {
        val normalized = serverConfig.setOrigin(origin)
        val result = authClient.signIn(normalized, username, password)
        if (result is SignInResult.Success) {
            enterApp()
        }
        return result
    }

    suspend fun continueAsGuest(origin: String): AuthCheckResult {
        val normalized = serverConfig.setOrigin(origin)
        val check = authClient.checkSignedIn(normalized)
        if (check is AuthCheckResult.Ready) {
            enterApp()
        }
        return check
    }

    fun switchServer(newOrigin: String) {
        serverConfig.setOrigin(newOrigin)
        playbackController.stop()
        _homeState.value = HomeUiState()
        _libraryState.value = LibraryUiState()
        _moodGroups.value = emptyList()
        bootstrap()
    }

    fun signOut() {
        scope.launch {
            authClient.signOut(serverConfig.origin.value)
            playbackController.stop()
            _homeState.value = HomeUiState()
            _libraryState.value = LibraryUiState()
            _authState.value = AuthState.NeedsSignIn()
        }
    }

    private fun handleUnauthorized() {
        if (_authState.value is AuthState.NeedsSignIn) return
        playbackController.stop()
        _authState.value = AuthState.NeedsSignIn("Session expired. Please sign in again.")
    }

    private suspend fun enterApp() {
        val viewer = runCatching { rpcClient.getViewer() }.getOrElse { Viewer.Guest }
        _authState.value = AuthState.Ready(viewer)
        playbackController.start()
        refreshHome()
        refreshLibrary()
        loadMoods()
    }

    fun refreshHome() {
        scope.launch {
            _homeState.update { it.copy(loading = true, error = null) }
            runCatching {
                val feed = rpcClient.getHome()
                _homeState.update { it.copy(loading = false, feed = feed, error = null) }
                launch {
                    runCatching { rpcClient.getNewReleases() }
                        .onSuccess { releases -> _homeState.update { it.copy(newReleases = releases) } }
                }
                feed.maybeLastPlayed.value?.let { last ->
                    launch {
                        runCatching { rpcClient.getSongRadio(last.videoId) }
                            .onSuccess { radio -> _homeState.update { it.copy(moreLikeSongs = radio) } }
                    }
                }
            }.onFailure { err ->
                _homeState.update { it.copy(loading = false, error = err.message ?: "Could not load Home") }
            }
        }
    }

    fun refreshLibrary() {
        scope.launch {
            _libraryState.update { it.copy(loading = true, error = null) }
            runCatching {
                val lib = rpcClient.getMyLibrary()
                _libraryState.update { it.copy(loading = false, library = lib, loaded = true, error = null) }
                shortcutUpdater.updateFromLibrary(lib)
                playbackController.syncNotificationButtons()
            }.onFailure { err ->
                _libraryState.update { it.copy(loading = false, error = err.message ?: "Could not load Library") }
            }
        }
    }

    fun loadLibrarySongs() {
        scope.launch {
            runCatching { rpcClient.getLibrarySongs() }
                .onSuccess { songs -> _libraryState.update { it.copy(librarySongs = songs) } }
        }
    }

    private fun loadMoods() {
        scope.launch {
            runCatching { rpcClient.getMoodsAndGenres() }
                .onSuccess { _moodGroups.value = it }
        }
    }

    // LIBRARY EDITS

    fun toggleLike(song: Song) {
        val currentlyLiked = song.videoId in _libraryState.value.library.likedVideoIds
        editLibrary(PlaylistEdit.SetLiked(song, !currentlyLiked)) {
            playbackController.showNotice(if (currentlyLiked) "Removed from Liked Songs" else "Added to Liked Songs")
        }
    }

    fun toggleSaveAlbum(album: AlbumSummary) {
        val saved = _libraryState.value.library.albums.any { it.id == album.id }
        editLibrary(PlaylistEdit.SetAlbumSaved(album, !saved)) {
            playbackController.showNotice(if (saved) "Removed from Library" else "Saved to Library")
        }
    }

    fun toggleFollowArtist(artist: ArtistSummary) {
        val followed = _libraryState.value.library.artists.any { it.id == artist.id }
        editLibrary(PlaylistEdit.SetArtistFollowed(artist, !followed)) {
            playbackController.showNotice(if (followed) "Unfollowed ${artist.name}" else "Following ${artist.name}")
        }
    }

    fun createPlaylist(title: String, songs: List<Song> = emptyList(), onDone: (String?) -> Unit = {}) {
        val trimmed = title.trim()
        if (trimmed.isEmpty()) return
        scope.launch {
            runCatching { rpcClient.editPlaylists(PlaylistEdit.Create(trimmed, songs)) }
                .onSuccess { res ->
                    _libraryState.update { it.copy(library = res.library, loaded = true) }
                    shortcutUpdater.updateFromLibrary(res.library)
                    playbackController.showNotice("Created “$trimmed”")
                    onDone(res.maybePlaylist.value?.playlist?.id)
                }
                .onFailure { err ->
                    playbackController.showNotice(err.message ?: "Could not create playlist")
                    onDone(null)
                }
        }
    }

    fun addSongsToPlaylist(playlistId: String, playlistTitle: String, songs: List<Song>) {
        if (songs.isEmpty()) return
        scope.launch {
            runCatching { rpcClient.editPlaylists(PlaylistEdit.AddSongs(playlistId, songs)) }
                .onSuccess { res ->
                    _libraryState.update { it.copy(library = res.library, loaded = true) }
                    val msg = if (res.alreadyHeldVideoIds.size == songs.size) {
                        "Already in $playlistTitle"
                    } else {
                        "Added to $playlistTitle"
                    }
                    playbackController.showNotice(msg)
                }
                .onFailure { err ->
                    playbackController.showNotice(err.message ?: "Could not add songs")
                }
        }
    }

    fun renamePlaylist(playlistId: String, newTitle: String, onDone: () -> Unit = {}) {
        editLibrary(PlaylistEdit.Rename(playlistId, newTitle.trim())) {
            playbackController.showNotice("Renamed playlist")
            onDone()
        }
    }

    fun deletePlaylist(playlistId: String, onDone: () -> Unit = {}) {
        editLibrary(PlaylistEdit.Delete(playlistId)) {
            playbackController.showNotice("Deleted playlist")
            onDone()
        }
    }

    fun removeSongFromPlaylist(playlistId: String, videoId: String, onDone: () -> Unit = {}) {
        editLibrary(PlaylistEdit.RemoveSong(playlistId, videoId)) {
            onDone()
        }
    }

    private fun editLibrary(edit: PlaylistEdit, onSuccess: () -> Unit = {}) {
        scope.launch {
            runCatching { rpcClient.editPlaylists(edit) }
                .onSuccess { res ->
                    _libraryState.update { it.copy(library = res.library, loaded = true) }
                    shortcutUpdater.updateFromLibrary(res.library)
                    playbackController.syncNotificationButtons()
                    onSuccess()
                }
                .onFailure { err ->
                    playbackController.showNotice(err.message ?: "Could not update library")
                }
        }
    }
}
