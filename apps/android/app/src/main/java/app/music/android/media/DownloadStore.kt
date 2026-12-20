package app.music.android.media

import android.content.Context
import app.music.android.network.ServerConfig
import app.music.android.protocol.PlayingFromKind
import app.music.android.protocol.Song
import java.io.File
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.Job
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.update
import kotlinx.coroutines.launch
import kotlinx.serialization.Serializable
import kotlinx.serialization.builtins.ListSerializer
import kotlinx.serialization.json.Json

@Serializable
enum class DownloadedCollectionKind {
    Album,
    Playlist,
    MyPlaylist,
}

@Serializable
data class DownloadedCollection(
    val key: String,
    val kind: DownloadedCollectionKind,
    val id: String,
    val title: String,
    val subtitle: String,
    val artworkUrl: String? = null,
    val songs: List<Song>,
    val savedAtMs: Long,
) {
    fun toPlayingFromKind(): PlayingFromKind = when (kind) {
        DownloadedCollectionKind.Album -> PlayingFromKind.Album
        DownloadedCollectionKind.Playlist -> PlayingFromKind.Playlist
        DownloadedCollectionKind.MyPlaylist -> PlayingFromKind.MyPlaylist
    }
}

data class DownloadProgress(
    val completed: Int,
    val total: Int,
)

data class DownloadsUiState(
    val collections: List<DownloadedCollection> = emptyList(),
    val active: Map<String, DownloadProgress> = emptyMap(),
    val downloadedVideoIds: Set<String> = emptySet(),
    val storageBytes: Long = 0L,
)

/**
 * Manages offline downloaded albums and playlists so they play with zero network.
 */
class DownloadStore(
    context: Context,
    private val audioCache: AudioCache,
    private val serverConfig: ServerConfig,
    private val scope: CoroutineScope,
) {
    private val indexFile = File(context.filesDir, "downloads_index.json")
    private val json = Json { ignoreUnknownKeys = true; encodeDefaults = true }
    private val activeJobs = mutableMapOf<String, Job>()

    private val _state = MutableStateFlow(loadInitialState())
    val state: StateFlow<DownloadsUiState> = _state.asStateFlow()

    private fun loadInitialState(): DownloadsUiState {
        val collections = runCatching {
            if (!indexFile.isFile) emptyList()
            else json.decodeFromString(ListSerializer(DownloadedCollection.serializer()), indexFile.readText())
        }.getOrDefault(emptyList())
        val downloadedIds = collections
            .flatMap { it.songs }
            .map { it.videoId }
            .filter { audioCache.isDownloaded(it) }
            .toSet()
        return DownloadsUiState(
            collections = collections,
            downloadedVideoIds = downloadedIds,
            storageBytes = audioCache.downloadedStorageBytes(),
        )
    }

    private fun persist(collections: List<DownloadedCollection>) {
        runCatching {
            val encoded = json.encodeToString(ListSerializer(DownloadedCollection.serializer()), collections)
            val tmp = File(indexFile.parentFile, "downloads_index.tmp")
            tmp.writeText(encoded)
            tmp.renameTo(indexFile)
        }
    }

    fun collectionKey(kind: DownloadedCollectionKind, id: String): String = "${kind.name}:$id"

    fun isDownloaded(kind: DownloadedCollectionKind, id: String): Boolean {
        val key = collectionKey(kind, id)
        return _state.value.collections.any { it.key == key }
    }

    fun downloadCollection(
        kind: DownloadedCollectionKind,
        id: String,
        title: String,
        subtitle: String,
        artworkUrl: String?,
        songs: List<Song>,
    ) {
        if (songs.isEmpty()) return
        val key = collectionKey(kind, id)
        activeJobs[key]?.cancel()

        val job = scope.launch(Dispatchers.IO) {
            _state.update { it.copy(active = it.active + (key to DownloadProgress(0, songs.size))) }
            val origin = serverConfig.origin.value.trimEnd('/')
            var completed = 0
            val newlyDownloaded = mutableSetOf<String>()
            for (song in songs) {
                val url = serverConfig.audioUrl(song.videoId, origin)
                val ok = audioCache.downloadPermanent(song.videoId, url, origin)
                if (ok) {
                    completed += 1
                    newlyDownloaded += song.videoId
                }
                _state.update {
                    it.copy(
                        active = it.active + (key to DownloadProgress(completed, songs.size)),
                        downloadedVideoIds = it.downloadedVideoIds + newlyDownloaded,
                        storageBytes = audioCache.downloadedStorageBytes(),
                    )
                }
            }
            val collection = DownloadedCollection(
                key = key,
                kind = kind,
                id = id,
                title = title,
                subtitle = subtitle,
                artworkUrl = artworkUrl,
                songs = songs,
                savedAtMs = System.currentTimeMillis(),
            )
            _state.update { current ->
                val updated = listOf(collection) + current.collections.filterNot { it.key == key }
                persist(updated)
                current.copy(
                    collections = updated,
                    active = current.active - key,
                    downloadedVideoIds = current.downloadedVideoIds + newlyDownloaded,
                    storageBytes = audioCache.downloadedStorageBytes(),
                )
            }
            activeJobs.remove(key)
        }
        activeJobs[key] = job
    }

    fun removeCollection(key: String) {
        activeJobs.remove(key)?.cancel()
        scope.launch(Dispatchers.IO) {
            val current = _state.value.collections
            val removed = current.firstOrNull { it.key == key } ?: return@launch
            val remaining = current.filterNot { it.key == key }
            val stillNeeded = remaining.flatMap { it.songs }.map { it.videoId }.toSet()
            for (song in removed.songs) {
                if (song.videoId !in stillNeeded) {
                    audioCache.deletePermanent(song.videoId)
                }
            }
            persist(remaining)
            _state.update { state ->
                state.copy(
                    collections = remaining,
                    active = state.active - key,
                    downloadedVideoIds = stillNeeded.filter { audioCache.isDownloaded(it) }.toSet(),
                    storageBytes = audioCache.downloadedStorageBytes(),
                )
            }
        }
    }
}
