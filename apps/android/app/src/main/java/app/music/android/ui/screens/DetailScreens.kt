package app.music.android.ui.screens

import android.content.ClipData
import android.content.ClipboardManager
import android.content.Context
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.rounded.ArrowBack
import androidx.compose.material.icons.rounded.Bookmark
import androidx.compose.material.icons.rounded.BookmarkBorder
import androidx.compose.material.icons.rounded.ContentCopy
import androidx.compose.material.icons.rounded.Delete
import androidx.compose.material.icons.rounded.Download
import androidx.compose.material.icons.rounded.DownloadDone
import androidx.compose.material.icons.rounded.Edit
import androidx.compose.material.icons.rounded.PersonAdd
import androidx.compose.material.icons.rounded.PlayArrow
import androidx.compose.material.icons.rounded.Radio
import androidx.compose.material.icons.rounded.Shuffle
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import app.music.android.controller.AppContainer
import app.music.android.controller.AuthState
import app.music.android.media.DownloadedCollectionKind
import app.music.android.network.ServerConfig
import app.music.android.playback.PlayOrder
import app.music.android.protocol.AccountRole
import app.music.android.protocol.AlbumDetails
import app.music.android.protocol.ArtistDetails
import app.music.android.protocol.MoodDetails
import app.music.android.protocol.MyPlaylistDetails
import app.music.android.protocol.People
import app.music.android.protocol.PlaylistDetails
import app.music.android.protocol.PlayingFrom
import app.music.android.protocol.PlayingFromKind
import app.music.android.protocol.Song
import app.music.android.protocol.Viewer
import app.music.android.protocol.bestUrl
import app.music.android.ui.components.AlbumCard
import app.music.android.ui.components.ArtistCard
import app.music.android.ui.components.CenteredLoading
import app.music.android.ui.components.CoverArt
import app.music.android.ui.components.ErrorBanner
import app.music.android.ui.components.MyPlaylistCover
import app.music.android.ui.components.PlaylistCard
import app.music.android.ui.components.SectionHeader
import app.music.android.ui.components.SongRow
import app.music.android.ui.navigation.Destination
import app.music.android.ui.theme.JoshifyColors
import app.music.android.ui.theme.parseHexColor
import kotlinx.coroutines.launch

@Composable
private fun DetailTopBar(
    title: String = "",
    onBack: () -> Unit,
    trailing: @Composable () -> Unit = {},
) {
    Row(
        modifier = Modifier
            .fillMaxWidth()
            .statusBarsPadding()
            .padding(horizontal = 6.dp, vertical = 6.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        IconButton(onClick = onBack) {
            Icon(Icons.AutoMirrored.Rounded.ArrowBack, contentDescription = "Back", tint = JoshifyColors.TextPrimary)
        }
        Text(
            text = title,
            style = MaterialTheme.typography.titleMedium,
            color = JoshifyColors.TextPrimary,
            maxLines = 1,
            overflow = TextOverflow.Ellipsis,
            modifier = Modifier.weight(1f),
        )
        trailing()
    }
}

@Composable
private fun PlayShuffleButtons(
    onPlay: () -> Unit,
    onShuffle: () -> Unit,
) {
    Row(
        modifier = Modifier
            .fillMaxWidth()
            .padding(horizontal = 20.dp),
        horizontalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        Button(
            onClick = onPlay,
            shape = RoundedCornerShape(14.dp),
            colors = ButtonDefaults.buttonColors(
                containerColor = JoshifyColors.Primary,
                contentColor = JoshifyColors.OnPrimary,
            ),
            modifier = Modifier
                .weight(1f)
                .height(48.dp),
        ) {
            Icon(Icons.Rounded.PlayArrow, contentDescription = null)
            Spacer(Modifier.width(6.dp))
            Text("Play", fontWeight = FontWeight.Bold)
        }
        OutlinedButton(
            onClick = onShuffle,
            shape = RoundedCornerShape(14.dp),
            modifier = Modifier
                .weight(1f)
                .height(48.dp),
        ) {
            Icon(Icons.Rounded.Shuffle, contentDescription = null, tint = JoshifyColors.Primary)
            Spacer(Modifier.width(6.dp))
            Text("Shuffle", color = JoshifyColors.TextPrimary, fontWeight = FontWeight.SemiBold)
        }
    }
}

@Composable
fun AlbumDetailScreen(
    albumId: String,
    container: AppContainer,
    bottomPadding: PaddingValues,
    onBack: () -> Unit,
    onNavigate: (Destination) -> Unit,
    onSongMore: (Song) -> Unit,
) {
    var details by remember(albumId) { mutableStateOf<AlbumDetails?>(null) }
    var loading by remember(albumId) { mutableStateOf(true) }
    var error by remember(albumId) { mutableStateOf<String?>(null) }
    val libraryState by container.libraryState.collectAsState()
    val downloads by container.downloadStore.state.collectAsState()
    val playback by container.playbackController.model.collectAsState()
    val scope = rememberCoroutineScope()

    LaunchedEffect(albumId) {
        loading = true
        error = null
        runCatching { container.rpcClient.getAlbum(albumId) }
            .onSuccess { details = it; loading = false }
            .onFailure { error = it.message ?: "Could not load album"; loading = false }
    }

    Column(modifier = Modifier.fillMaxSize()) {
        val d = details
        val dlKey = container.downloadStore.collectionKey(DownloadedCollectionKind.Album, albumId)
        val isDownloaded = downloads.collections.any { it.key == dlKey }
        val activeProgress = downloads.active[dlKey]
        val isSaved = libraryState.library.albums.any { it.id == albumId }

        DetailTopBar(
            onBack = onBack,
            trailing = {
                if (d != null) {
                    IconButton(onClick = {
                        if (isDownloaded) {
                            container.downloadStore.removeCollection(dlKey)
                        } else {
                            container.downloadStore.downloadCollection(
                                kind = DownloadedCollectionKind.Album,
                                id = albumId,
                                title = d.album.title,
                                subtitle = d.album.artistText,
                                artworkUrl = d.album.artwork.bestUrl(544),
                                songs = d.tracks,
                            )
                        }
                    }) {
                        if (activeProgress != null) {
                            CircularProgressIndicator(
                                strokeWidth = 2.dp,
                                color = JoshifyColors.Primary,
                                modifier = Modifier.size(20.dp),
                            )
                        } else {
                            Icon(
                                imageVector = if (isDownloaded) Icons.Rounded.DownloadDone else Icons.Rounded.Download,
                                contentDescription = "Download",
                                tint = if (isDownloaded) JoshifyColors.Primary else JoshifyColors.TextPrimary,
                            )
                        }
                    }
                    IconButton(onClick = { container.toggleSaveAlbum(d.album) }) {
                        Icon(
                            imageVector = if (isSaved) Icons.Rounded.Bookmark else Icons.Rounded.BookmarkBorder,
                            contentDescription = "Save album",
                            tint = if (isSaved) JoshifyColors.Primary else JoshifyColors.TextPrimary,
                        )
                    }
                }
            },
        )

        if (loading) {
            CenteredLoading()
            return
        }
        if (error != null || d == null) {
            ErrorBanner(error ?: "Album unavailable")
            return
        }

        val currentVideoId = playback.currentEntry?.track?.videoId
        val likedIds = libraryState.library.likedVideoIds.toSet()
        val explicitSet = d.explicitVideoIds.toSet()
        val playingFrom = PlayingFrom(PlayingFromKind.Album, d.album.title, d.album.id)

        LazyColumn(
            modifier = Modifier.fillMaxSize(),
            contentPadding = PaddingValues(bottom = bottomPadding.calculateBottomPadding() + 24.dp),
        ) {
            item(key = "hero") {
                Column(
                    modifier = Modifier
                        .fillMaxWidth()
                        .padding(horizontal = 20.dp),
                    horizontalAlignment = Alignment.CenterHorizontally,
                ) {
                    CoverArt(
                        url = d.album.artwork.bestUrl(544),
                        imageLoader = container.imageLoader,
                        modifier = Modifier.size(220.dp),
                        shape = RoundedCornerShape(16.dp),
                    )
                    Spacer(Modifier.height(16.dp))
                    Text(
                        text = d.album.title,
                        style = MaterialTheme.typography.headlineSmall,
                        color = JoshifyColors.TextPrimary,
                        textAlign = TextAlign.Center,
                    )
                    Spacer(Modifier.height(4.dp))
                    val primaryArtist = d.album.artists.firstOrNull()
                    Text(
                        text = d.album.artistText,
                        style = MaterialTheme.typography.titleMedium,
                        color = JoshifyColors.Primary,
                        modifier = Modifier.clickable(enabled = primaryArtist?.maybeId?.value != null) {
                            primaryArtist?.maybeId?.value?.let { onNavigate(Destination.Artist(it)) }
                        },
                    )
                    val meta = listOfNotNull(d.album.maybeKind.value?.name, d.album.maybeYear.value, d.maybeLengthSummary.value).joinToString(" · ")
                    if (meta.isNotBlank()) {
                        Spacer(Modifier.height(2.dp))
                        Text(meta, style = MaterialTheme.typography.bodyMedium, color = JoshifyColors.TextSecondary)
                    }
                    Spacer(Modifier.height(18.dp))
                }
                PlayShuffleButtons(
                    onPlay = { container.playbackController.playSongs(d.tracks, 0, playingFrom, PlayOrder.InOrder) },
                    onShuffle = { container.playbackController.playSongs(d.tracks, 0, playingFrom, PlayOrder.Shuffled) },
                )
                d.maybeRadio.value?.let { station ->
                    Row(
                        modifier = Modifier
                            .fillMaxWidth()
                            .padding(horizontal = 20.dp, vertical = 10.dp),
                        horizontalArrangement = Arrangement.Center,
                    ) {
                        TextButton(onClick = {
                            scope.launch {
                                runCatching { container.rpcClient.getRadio(station) }
                                    .onSuccess { radioSongs ->
                                        container.playbackController.playStationRadio(
                                            radioSongs,
                                            PlayingFrom(PlayingFromKind.Radio, d.album.title, station.playlistId),
                                        )
                                    }
                            }
                        }) {
                            Icon(Icons.Rounded.Radio, contentDescription = null, tint = JoshifyColors.Primary)
                            Spacer(Modifier.width(6.dp))
                            Text("Start Mix", color = JoshifyColors.Primary)
                        }
                    }
                } ?: Spacer(Modifier.height(16.dp))
            }

            itemsIndexed(d.tracks, key = { idx, s -> "${s.videoId}_$idx" }) { index, song ->
                SongRow(
                    song = song,
                    imageLoader = container.imageLoader,
                    isPlaying = song.videoId == currentVideoId,
                    isLiked = song.videoId in likedIds,
                    trackNumber = index + 1,
                    isExplicit = song.videoId in explicitSet,
                    showCover = false,
                    onClick = {
                        container.playbackController.playSongs(d.tracks, index, playingFrom, PlayOrder.KeepShuffle)
                    },
                    onMoreClick = { onSongMore(song) },
                )
            }
        }
    }
}

@Composable
fun PlaylistDetailScreen(
    playlistId: String,
    container: AppContainer,
    bottomPadding: PaddingValues,
    onBack: () -> Unit,
    onSongMore: (Song) -> Unit,
) {
    var details by remember(playlistId) { mutableStateOf<PlaylistDetails?>(null) }
    var loading by remember(playlistId) { mutableStateOf(true) }
    var error by remember(playlistId) { mutableStateOf<String?>(null) }
    val libraryState by container.libraryState.collectAsState()
    val downloads by container.downloadStore.state.collectAsState()
    val playback by container.playbackController.model.collectAsState()

    LaunchedEffect(playlistId) {
        loading = true
        error = null
        runCatching { container.rpcClient.getPlaylist(playlistId) }
            .onSuccess { details = it; loading = false }
            .onFailure { error = it.message ?: "Could not load playlist"; loading = false }
    }

    Column(modifier = Modifier.fillMaxSize()) {
        val d = details
        val dlKey = container.downloadStore.collectionKey(DownloadedCollectionKind.Playlist, playlistId)
        val isDownloaded = downloads.collections.any { it.key == dlKey }
        val activeProgress = downloads.active[dlKey]

        DetailTopBar(
            onBack = onBack,
            trailing = {
                if (d != null) {
                    IconButton(onClick = {
                        if (isDownloaded) {
                            container.downloadStore.removeCollection(dlKey)
                        } else {
                            container.downloadStore.downloadCollection(
                                kind = DownloadedCollectionKind.Playlist,
                                id = playlistId,
                                title = d.playlist.title,
                                subtitle = d.maybeOwner.value?.name ?: d.playlist.maybeSubtitle.value ?: "Playlist",
                                artworkUrl = d.playlist.artwork.bestUrl(544),
                                songs = d.tracks,
                            )
                        }
                    }) {
                        if (activeProgress != null) {
                            CircularProgressIndicator(strokeWidth = 2.dp, color = JoshifyColors.Primary, modifier = Modifier.size(20.dp))
                        } else {
                            Icon(
                                imageVector = if (isDownloaded) Icons.Rounded.DownloadDone else Icons.Rounded.Download,
                                contentDescription = "Download",
                                tint = if (isDownloaded) JoshifyColors.Primary else JoshifyColors.TextPrimary,
                            )
                        }
                    }
                }
            },
        )

        if (loading) {
            CenteredLoading()
            return
        }
        if (error != null || d == null) {
            ErrorBanner(error ?: "Playlist unavailable")
            return
        }

        val currentVideoId = playback.currentEntry?.track?.videoId
        val likedIds = libraryState.library.likedVideoIds.toSet()
        val playingFrom = PlayingFrom(PlayingFromKind.Playlist, d.playlist.title, d.playlist.id)

        LazyColumn(
            modifier = Modifier.fillMaxSize(),
            contentPadding = PaddingValues(bottom = bottomPadding.calculateBottomPadding() + 24.dp),
        ) {
            item(key = "hero") {
                Column(
                    modifier = Modifier
                        .fillMaxWidth()
                        .padding(horizontal = 20.dp),
                    horizontalAlignment = Alignment.CenterHorizontally,
                ) {
                    CoverArt(
                        url = d.playlist.artwork.bestUrl(544),
                        imageLoader = container.imageLoader,
                        modifier = Modifier.size(210.dp),
                        shape = RoundedCornerShape(16.dp),
                    )
                    Spacer(Modifier.height(14.dp))
                    Text(d.playlist.title, style = MaterialTheme.typography.headlineSmall, color = JoshifyColors.TextPrimary, textAlign = TextAlign.Center)
                    val sub = listOfNotNull(d.maybeOwner.value?.name ?: d.playlist.maybeSubtitle.value, d.maybeLengthSummary.value).joinToString(" · ")
                    if (sub.isNotBlank()) {
                        Spacer(Modifier.height(4.dp))
                        Text(sub, style = MaterialTheme.typography.bodyMedium, color = JoshifyColors.TextSecondary, textAlign = TextAlign.Center)
                    }
                    Spacer(Modifier.height(16.dp))
                }
                PlayShuffleButtons(
                    onPlay = { container.playbackController.playSongs(d.tracks, 0, playingFrom, PlayOrder.InOrder) },
                    onShuffle = { container.playbackController.playSongs(d.tracks, 0, playingFrom, PlayOrder.Shuffled) },
                )
                Spacer(Modifier.height(14.dp))
            }

            itemsIndexed(d.tracks, key = { idx, s -> "${s.videoId}_$idx" }) { index, song ->
                SongRow(
                    song = song,
                    imageLoader = container.imageLoader,
                    isPlaying = song.videoId == currentVideoId,
                    isLiked = song.videoId in likedIds,
                    onClick = { container.playbackController.playSongs(d.tracks, index, playingFrom) },
                    onMoreClick = { onSongMore(song) },
                )
            }
        }
    }
}

@Composable
fun MyPlaylistDetailScreen(
    playlistId: String,
    container: AppContainer,
    bottomPadding: PaddingValues,
    onBack: () -> Unit,
    onSongMore: (Song) -> Unit,
) {
    var details by remember(playlistId) { mutableStateOf<MyPlaylistDetails?>(null) }
    var loading by remember(playlistId) { mutableStateOf(true) }
    var error by remember(playlistId) { mutableStateOf<String?>(null) }
    var showRename by remember { mutableStateOf(false) }
    var showDelete by remember { mutableStateOf(false) }
    var reloadNonce by remember { mutableStateOf(0) }

    val libraryState by container.libraryState.collectAsState()
    val downloads by container.downloadStore.state.collectAsState()
    val playback by container.playbackController.model.collectAsState()

    LaunchedEffect(playlistId, reloadNonce, libraryState.library.playlists) {
        runCatching { container.rpcClient.getMyPlaylist(playlistId) }
            .onSuccess { details = it; loading = false; error = null }
            .onFailure {
                if (details == null) error = it.message ?: "Could not load playlist"
                loading = false
            }
    }

    Column(modifier = Modifier.fillMaxSize()) {
        val d = details
        val dlKey = container.downloadStore.collectionKey(DownloadedCollectionKind.MyPlaylist, playlistId)
        val isDownloaded = downloads.collections.any { it.key == dlKey }
        val activeProgress = downloads.active[dlKey]

        DetailTopBar(
            onBack = onBack,
            trailing = {
                if (d != null) {
                    IconButton(onClick = {
                        if (isDownloaded) {
                            container.downloadStore.removeCollection(dlKey)
                        } else {
                            container.downloadStore.downloadCollection(
                                kind = DownloadedCollectionKind.MyPlaylist,
                                id = playlistId,
                                title = d.playlist.title,
                                subtitle = "My Playlist",
                                artworkUrl = d.playlist.covers.firstOrNull()?.bestUrl(544),
                                songs = d.songs,
                            )
                        }
                    }) {
                        if (activeProgress != null) {
                            CircularProgressIndicator(strokeWidth = 2.dp, color = JoshifyColors.Primary, modifier = Modifier.size(20.dp))
                        } else {
                            Icon(
                                imageVector = if (isDownloaded) Icons.Rounded.DownloadDone else Icons.Rounded.Download,
                                contentDescription = "Download",
                                tint = if (isDownloaded) JoshifyColors.Primary else JoshifyColors.TextPrimary,
                            )
                        }
                    }
                    if (!d.playlist.isLiked) {
                        IconButton(onClick = { showRename = true }) {
                            Icon(Icons.Rounded.Edit, contentDescription = "Rename", tint = JoshifyColors.TextPrimary)
                        }
                        IconButton(onClick = { showDelete = true }) {
                            Icon(Icons.Rounded.Delete, contentDescription = "Delete", tint = JoshifyColors.Destructive)
                        }
                    }
                }
            },
        )

        if (loading && d == null) {
            CenteredLoading()
            return
        }
        if (d == null) {
            ErrorBanner(error ?: "Playlist unavailable")
            return
        }

        val currentVideoId = playback.currentEntry?.track?.videoId
        val likedIds = libraryState.library.likedVideoIds.toSet()
        val playingFrom = PlayingFrom(PlayingFromKind.MyPlaylist, d.playlist.title, d.playlist.id)

        LazyColumn(
            modifier = Modifier.fillMaxSize(),
            contentPadding = PaddingValues(bottom = bottomPadding.calculateBottomPadding() + 24.dp),
        ) {
            item(key = "hero") {
                Column(
                    modifier = Modifier
                        .fillMaxWidth()
                        .padding(horizontal = 20.dp),
                    horizontalAlignment = Alignment.CenterHorizontally,
                ) {
                    MyPlaylistCover(
                        playlist = d.playlist,
                        imageLoader = container.imageLoader,
                        modifier = Modifier.size(200.dp),
                        shape = RoundedCornerShape(16.dp),
                    )
                    Spacer(Modifier.height(14.dp))
                    Text(d.playlist.title, style = MaterialTheme.typography.headlineSmall, color = JoshifyColors.TextPrimary, textAlign = TextAlign.Center)
                    Text(
                        text = if (d.songs.size == 1) "1 song" else "${d.songs.size} songs",
                        style = MaterialTheme.typography.bodyMedium,
                        color = JoshifyColors.TextSecondary,
                    )
                    Spacer(Modifier.height(16.dp))
                }
                if (d.songs.isNotEmpty()) {
                    PlayShuffleButtons(
                        onPlay = { container.playbackController.playSongs(d.songs, 0, playingFrom, PlayOrder.InOrder) },
                        onShuffle = { container.playbackController.playSongs(d.songs, 0, playingFrom, PlayOrder.Shuffled) },
                    )
                    Spacer(Modifier.height(14.dp))
                }
            }

            itemsIndexed(d.songs, key = { idx, s -> "${s.videoId}_$idx" }) { index, song ->
                SongRow(
                    song = song,
                    imageLoader = container.imageLoader,
                    isPlaying = song.videoId == currentVideoId,
                    isLiked = song.videoId in likedIds,
                    onClick = { container.playbackController.playSongs(d.songs, index, playingFrom) },
                    onMoreClick = { onSongMore(song) },
                )
            }
        }

        if (showRename) {
            var name by remember { mutableStateOf(d.playlist.title) }
            AlertDialog(
                onDismissRequest = { showRename = false },
                title = { Text("Rename Playlist") },
                text = {
                    OutlinedTextField(value = name, onValueChange = { name = it }, singleLine = true)
                },
                confirmButton = {
                    TextButton(onClick = {
                        if (name.isNotBlank()) {
                            container.renamePlaylist(playlistId, name) { reloadNonce += 1 }
                            showRename = false
                        }
                    }) { Text("Save", color = JoshifyColors.Primary) }
                },
                dismissButton = {
                    TextButton(onClick = { showRename = false }) { Text("Cancel") }
                },
            )
        }

        if (showDelete) {
            AlertDialog(
                onDismissRequest = { showDelete = false },
                title = { Text("Delete “${d.playlist.title}”?") },
                text = { Text("The playlist goes away on every device. Its songs stay on YouTube Music.") },
                confirmButton = {
                    TextButton(onClick = {
                        showDelete = false
                        container.deletePlaylist(playlistId) { onBack() }
                    }) { Text("Delete", color = JoshifyColors.Destructive) }
                },
                dismissButton = {
                    TextButton(onClick = { showDelete = false }) { Text("Cancel") }
                },
            )
        }
    }
}

@Composable
fun ArtistDetailScreen(
    artistId: String,
    container: AppContainer,
    bottomPadding: PaddingValues,
    onBack: () -> Unit,
    onNavigate: (Destination) -> Unit,
    onSongMore: (Song) -> Unit,
) {
    var details by remember(artistId) { mutableStateOf<ArtistDetails?>(null) }
    var loading by remember(artistId) { mutableStateOf(true) }
    var error by remember(artistId) { mutableStateOf<String?>(null) }
    val libraryState by container.libraryState.collectAsState()
    val playback by container.playbackController.model.collectAsState()
    val scope = rememberCoroutineScope()

    LaunchedEffect(artistId) {
        loading = true
        error = null
        runCatching { container.rpcClient.getArtist(artistId) }
            .onSuccess { details = it; loading = false }
            .onFailure { error = it.message ?: "Could not load artist"; loading = false }
    }

    Column(modifier = Modifier.fillMaxSize()) {
        DetailTopBar(onBack = onBack)
        if (loading) {
            CenteredLoading()
            return
        }
        val d = details
        if (error != null || d == null) {
            ErrorBanner(error ?: "Artist unavailable")
            return
        }

        val isFollowed = libraryState.library.artists.any { it.id == artistId }
        val currentVideoId = playback.currentEntry?.track?.videoId
        val likedIds = libraryState.library.likedVideoIds.toSet()
        val playingFrom = PlayingFrom(PlayingFromKind.Artist, d.artist.name, d.artist.id)

        LazyColumn(
            modifier = Modifier.fillMaxSize(),
            contentPadding = PaddingValues(bottom = bottomPadding.calculateBottomPadding() + 24.dp),
        ) {
            item(key = "hero") {
                Column(
                    modifier = Modifier
                        .fillMaxWidth()
                        .padding(horizontal = 20.dp),
                    horizontalAlignment = Alignment.CenterHorizontally,
                ) {
                    CoverArt(
                        url = d.artist.artwork.bestUrl(544),
                        imageLoader = container.imageLoader,
                        modifier = Modifier.size(164.dp),
                        shape = CircleShape,
                        isArtist = true,
                    )
                    Spacer(Modifier.height(14.dp))
                    Text(d.artist.name, style = MaterialTheme.typography.displaySmall, color = JoshifyColors.TextPrimary, textAlign = TextAlign.Center)
                    d.artist.maybeAudience.value?.let {
                        Text(it, style = MaterialTheme.typography.bodyMedium, color = JoshifyColors.TextSecondary)
                    }
                    Spacer(Modifier.height(14.dp))
                    Row(horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                        Button(
                            onClick = { container.playbackController.playSongs(d.topSongs, 0, playingFrom, PlayOrder.InOrder) },
                            shape = RoundedCornerShape(24.dp),
                            colors = ButtonDefaults.buttonColors(containerColor = JoshifyColors.Primary, contentColor = JoshifyColors.OnPrimary),
                        ) {
                            Icon(Icons.Rounded.PlayArrow, contentDescription = null)
                            Spacer(Modifier.width(4.dp))
                            Text("Play", fontWeight = FontWeight.Bold)
                        }
                        d.maybeRadio.value?.let { station ->
                            OutlinedButton(
                                onClick = {
                                    scope.launch {
                                        runCatching { container.rpcClient.getRadio(station) }
                                            .onSuccess { radio ->
                                                container.playbackController.playStationRadio(
                                                    radio,
                                                    PlayingFrom(PlayingFromKind.Radio, d.artist.name, station.playlistId),
                                                )
                                            }
                                    }
                                },
                                shape = RoundedCornerShape(24.dp),
                            ) {
                                Icon(Icons.Rounded.Radio, contentDescription = null, tint = JoshifyColors.Primary)
                                Spacer(Modifier.width(4.dp))
                                Text("Radio", color = JoshifyColors.TextPrimary)
                            }
                        }
                        OutlinedButton(
                            onClick = { container.toggleFollowArtist(d.artist) },
                            shape = RoundedCornerShape(24.dp),
                        ) {
                            Text(
                                if (isFollowed) "Following" else "Follow",
                                color = if (isFollowed) JoshifyColors.Primary else JoshifyColors.TextPrimary,
                            )
                        }
                    }
                    Spacer(Modifier.height(18.dp))
                }
            }

            if (d.topSongs.isNotEmpty()) {
                item(key = "top_hdr") { SectionHeader("Top Songs") }
                itemsIndexed(d.topSongs.take(10), key = { idx, s -> "ts_${s.videoId}_$idx" }) { idx, song ->
                    SongRow(
                        song = song,
                        imageLoader = container.imageLoader,
                        isPlaying = song.videoId == currentVideoId,
                        isLiked = song.videoId in likedIds,
                        subtitleOverride = d.topSongPlays[song.videoId] ?: song.artistText,
                        onClick = { container.playbackController.playSongs(d.topSongs, idx, playingFrom) },
                        onMoreClick = { onSongMore(song) },
                    )
                }
                item { Spacer(Modifier.height(14.dp)) }
            }

            if (d.albums.isNotEmpty()) {
                item(key = "alb_hdr") { SectionHeader("Albums") }
                item(key = "alb_row") {
                    LazyRow(
                        contentPadding = PaddingValues(horizontal = 16.dp),
                        horizontalArrangement = Arrangement.spacedBy(12.dp),
                    ) {
                        items(d.albums, key = { it.id }) { album ->
                            AlbumCard(album, container.imageLoader, onClick = { onNavigate(Destination.Album(album.id)) })
                        }
                    }
                    Spacer(Modifier.height(16.dp))
                }
            }

            if (d.singles.isNotEmpty()) {
                item(key = "sing_hdr") { SectionHeader("Singles & EPs") }
                item(key = "sing_row") {
                    LazyRow(
                        contentPadding = PaddingValues(horizontal = 16.dp),
                        horizontalArrangement = Arrangement.spacedBy(12.dp),
                    ) {
                        items(d.singles, key = { it.id }) { single ->
                            AlbumCard(single, container.imageLoader, onClick = { onNavigate(Destination.Album(single.id)) })
                        }
                    }
                    Spacer(Modifier.height(16.dp))
                }
            }

            if (d.relatedArtists.isNotEmpty()) {
                item(key = "rel_hdr") { SectionHeader("Fans Might Also Like") }
                item(key = "rel_row") {
                    LazyRow(
                        contentPadding = PaddingValues(horizontal = 16.dp),
                        horizontalArrangement = Arrangement.spacedBy(12.dp),
                    ) {
                        items(d.relatedArtists, key = { it.id }) { artist ->
                            ArtistCard(artist, container.imageLoader, onClick = { onNavigate(Destination.Artist(artist.id)) })
                        }
                    }
                }
            }
        }
    }
}

@Composable
fun MoodDetailScreen(
    params: String,
    fallbackTitle: String,
    colorHex: String?,
    container: AppContainer,
    bottomPadding: PaddingValues,
    onBack: () -> Unit,
    onNavigate: (Destination) -> Unit,
    onSongMore: (Song) -> Unit,
) {
    var details by remember(params) { mutableStateOf<MoodDetails?>(null) }
    var loading by remember(params) { mutableStateOf(true) }
    var error by remember(params) { mutableStateOf<String?>(null) }
    val libraryState by container.libraryState.collectAsState()
    val playback by container.playbackController.model.collectAsState()

    LaunchedEffect(params) {
        loading = true
        error = null
        runCatching { container.rpcClient.getMood(params) }
            .onSuccess { details = it; loading = false }
            .onFailure { error = it.message ?: "Could not load mood"; loading = false }
    }

    Column(modifier = Modifier.fillMaxSize()) {
        DetailTopBar(title = details?.title ?: fallbackTitle, onBack = onBack)
        if (loading) {
            CenteredLoading()
            return
        }
        val d = details
        if (error != null || d == null) {
            ErrorBanner(error ?: "Unavailable")
            return
        }

        val accent = parseHexColor(colorHex) ?: JoshifyColors.Primary
        val currentVideoId = playback.currentEntry?.track?.videoId
        val likedIds = libraryState.library.likedVideoIds.toSet()

        LazyColumn(
            modifier = Modifier.fillMaxSize(),
            contentPadding = PaddingValues(bottom = bottomPadding.calculateBottomPadding() + 24.dp),
        ) {
            item(key = "hdr") {
                Column(modifier = Modifier.padding(horizontal = 16.dp, vertical = 10.dp)) {
                    Box(
                        modifier = Modifier
                            .width(44.dp)
                            .height(6.dp)
                            .clip(RoundedCornerShape(3.dp))
                            .background(accent),
                    )
                    Spacer(Modifier.height(8.dp))
                    Text(d.title, style = MaterialTheme.typography.displaySmall, color = JoshifyColors.TextPrimary)
                }
            }

            if (d.songs.isNotEmpty()) {
                item(key = "songs_hdr") { SectionHeader("Songs") }
                itemsIndexed(d.songs.take(15), key = { idx, s -> "ms_${s.videoId}_$idx" }) { idx, song ->
                    SongRow(
                        song = song,
                        imageLoader = container.imageLoader,
                        isPlaying = song.videoId == currentVideoId,
                        isLiked = song.videoId in likedIds,
                        onClick = { container.playbackController.playSongs(d.songs, idx) },
                        onMoreClick = { onSongMore(song) },
                    )
                }
            }

            d.playlistShelves.forEach { shelf ->
                item(key = "ps_${shelf.title}") {
                    Spacer(Modifier.height(12.dp))
                    SectionHeader(shelf.title)
                }
                item(key = "psr_${shelf.title}") {
                    LazyRow(
                        contentPadding = PaddingValues(horizontal = 16.dp),
                        horizontalArrangement = Arrangement.spacedBy(12.dp),
                    ) {
                        items(shelf.playlists, key = { it.id }) { pl ->
                            PlaylistCard(pl, container.imageLoader, onClick = { onNavigate(Destination.Playlist(pl.id)) })
                        }
                    }
                }
            }

            if (d.albums.isNotEmpty()) {
                item(key = "albs_hdr") {
                    Spacer(Modifier.height(12.dp))
                    SectionHeader("Albums")
                }
                item(key = "albs_row") {
                    LazyRow(
                        contentPadding = PaddingValues(horizontal = 16.dp),
                        horizontalArrangement = Arrangement.spacedBy(12.dp),
                    ) {
                        items(d.albums, key = { it.id }) { album ->
                            AlbumCard(album, container.imageLoader, onClick = { onNavigate(Destination.Album(album.id)) })
                        }
                    }
                }
            }
        }
    }
}

@Composable
fun DownloadedDetailScreen(
    key: String,
    container: AppContainer,
    bottomPadding: PaddingValues,
    onBack: () -> Unit,
    onSongMore: (Song) -> Unit,
) {
    val downloads by container.downloadStore.state.collectAsState()
    val libraryState by container.libraryState.collectAsState()
    val playback by container.playbackController.model.collectAsState()
    val collection = downloads.collections.firstOrNull { it.key == key }

    Column(modifier = Modifier.fillMaxSize()) {
        DetailTopBar(
            title = collection?.title ?: "Downloaded",
            onBack = onBack,
            trailing = {
                if (collection != null) {
                    IconButton(onClick = {
                        container.downloadStore.removeCollection(key)
                        onBack()
                    }) {
                        Icon(Icons.Rounded.Delete, contentDescription = "Remove download", tint = JoshifyColors.Destructive)
                    }
                }
            },
        )
        if (collection == null) {
            ErrorBanner("Download removed")
            return
        }
        val currentVideoId = playback.currentEntry?.track?.videoId
        val likedIds = libraryState.library.likedVideoIds.toSet()
        val playingFrom = PlayingFrom(collection.toPlayingFromKind(), collection.title, collection.id)

        LazyColumn(
            modifier = Modifier.fillMaxSize(),
            contentPadding = PaddingValues(bottom = bottomPadding.calculateBottomPadding() + 24.dp),
        ) {
            item(key = "hero") {
                Column(
                    modifier = Modifier
                        .fillMaxWidth()
                        .padding(horizontal = 20.dp),
                    horizontalAlignment = Alignment.CenterHorizontally,
                ) {
                    CoverArt(
                        url = collection.artworkUrl,
                        imageLoader = container.imageLoader,
                        modifier = Modifier.size(200.dp),
                        shape = RoundedCornerShape(16.dp),
                    )
                    Spacer(Modifier.height(14.dp))
                    Text(collection.title, style = MaterialTheme.typography.headlineSmall, color = JoshifyColors.TextPrimary, textAlign = TextAlign.Center)
                    Text("${collection.songs.size} downloaded songs", style = MaterialTheme.typography.bodyMedium, color = JoshifyColors.Primary)
                    Spacer(Modifier.height(16.dp))
                }
                PlayShuffleButtons(
                    onPlay = { container.playbackController.playSongs(collection.songs, 0, playingFrom, PlayOrder.InOrder) },
                    onShuffle = { container.playbackController.playSongs(collection.songs, 0, playingFrom, PlayOrder.Shuffled) },
                )
                Spacer(Modifier.height(14.dp))
            }

            itemsIndexed(collection.songs, key = { idx, s -> "dl_${s.videoId}_$idx" }) { idx, song ->
                SongRow(
                    song = song,
                    imageLoader = container.imageLoader,
                    isPlaying = song.videoId == currentVideoId,
                    isLiked = song.videoId in likedIds,
                    onClick = { container.playbackController.playSongs(collection.songs, idx, playingFrom) },
                    onMoreClick = { onSongMore(song) },
                )
            }
        }
    }
}

@Composable
fun AccountScreen(
    container: AppContainer,
    bottomPadding: PaddingValues,
    onBack: () -> Unit,
) {
    val authState by container.authState.collectAsState()
    val origin by container.serverConfig.origin.collectAsState()
    val scope = rememberCoroutineScope()
    val context = LocalContext.current

    val viewer = (authState as? AuthState.Ready)?.viewer
    var serverInput by remember(origin) { mutableStateOf(origin) }
    var people by remember { mutableStateOf<People?>(null) }
    var inviteName by remember { mutableStateOf("") }
    var latestInviteLink by remember { mutableStateOf<String?>(null) }
    var showInviteDialog by remember { mutableStateOf(false) }

    val isAdmin = viewer is Viewer.SignedIn && viewer.role == AccountRole.Admin

    LaunchedEffect(isAdmin) {
        if (isAdmin) {
            runCatching { container.rpcClient.getPeople() }
                .onSuccess { people = it }
        }
    }

    Column(modifier = Modifier.fillMaxSize()) {
        DetailTopBar(title = "Account & Server", onBack = onBack)

        LazyColumn(
            modifier = Modifier.fillMaxSize(),
            contentPadding = PaddingValues(
                start = 16.dp,
                end = 16.dp,
                top = 8.dp,
                bottom = bottomPadding.calculateBottomPadding() + 28.dp,
            ),
            verticalArrangement = Arrangement.spacedBy(14.dp),
        ) {
            item(key = "viewer") {
                Surface(
                    color = JoshifyColors.SurfaceElevated,
                    shape = RoundedCornerShape(16.dp),
                    modifier = Modifier.fillMaxWidth(),
                ) {
                    Column(modifier = Modifier.padding(16.dp), verticalArrangement = Arrangement.spacedBy(6.dp)) {
                        when (viewer) {
                            is Viewer.SignedIn -> {
                                Text(viewer.username, style = MaterialTheme.typography.titleLarge, color = JoshifyColors.TextPrimary)
                                Text(
                                    if (viewer.isOwner) "Owner · Admin" else viewer.role.name,
                                    style = MaterialTheme.typography.bodyMedium,
                                    color = JoshifyColors.Primary,
                                )
                            }
                            is Viewer.Guest -> {
                                Text("Guest (Home Wi-Fi)", style = MaterialTheme.typography.titleLarge, color = JoshifyColors.TextPrimary)
                                Text("Using the owner's library and TV session", style = MaterialTheme.typography.bodyMedium, color = JoshifyColors.TextSecondary)
                            }
                            null -> {
                                Text("Offline Mode", style = MaterialTheme.typography.titleLarge, color = JoshifyColors.TextPrimary)
                            }
                        }
                        Spacer(Modifier.height(6.dp))
                        OutlinedButton(
                            onClick = { container.signOut() },
                            shape = RoundedCornerShape(12.dp),
                        ) {
                            Text(if (viewer is Viewer.SignedIn) "Sign Out" else "Switch Account", color = JoshifyColors.Destructive)
                        }
                    }
                }
            }

            item(key = "server") {
                Surface(
                    color = JoshifyColors.SurfaceElevated,
                    shape = RoundedCornerShape(16.dp),
                    modifier = Modifier.fillMaxWidth(),
                ) {
                    Column(modifier = Modifier.padding(16.dp), verticalArrangement = Arrangement.spacedBy(10.dp)) {
                        Text("Server Address", style = MaterialTheme.typography.titleMedium, color = JoshifyColors.TextPrimary)
                        OutlinedTextField(
                            value = serverInput,
                            onValueChange = { serverInput = it },
                            singleLine = true,
                            shape = RoundedCornerShape(12.dp),
                            modifier = Modifier.fillMaxWidth(),
                        )
                        Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                            TextButton(onClick = { serverInput = ServerConfig.DEFAULT_PUBLIC_ORIGIN }) {
                                Text("Public", color = JoshifyColors.Primary)
                            }
                            TextButton(onClick = { serverInput = ServerConfig.DEFAULT_LAN_ORIGIN }) {
                                Text("Home Wi-Fi", color = JoshifyColors.Primary)
                            }
                            Spacer(Modifier.weight(1f))
                            Button(
                                onClick = { container.switchServer(serverInput) },
                                colors = ButtonDefaults.buttonColors(containerColor = JoshifyColors.Primary, contentColor = JoshifyColors.OnPrimary),
                                shape = RoundedCornerShape(10.dp),
                            ) {
                                Text("Connect")
                            }
                        }
                    }
                }
            }

            if (isAdmin && people != null) {
                item(key = "people_hdr") {
                    Row(
                        modifier = Modifier.fillMaxWidth(),
                        horizontalArrangement = Arrangement.SpaceBetween,
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        Text("People & Invites", style = MaterialTheme.typography.titleLarge, color = JoshifyColors.TextPrimary)
                        TextButton(onClick = { showInviteDialog = true }) {
                            Icon(Icons.Rounded.PersonAdd, contentDescription = null, tint = JoshifyColors.Primary)
                            Spacer(Modifier.width(4.dp))
                            Text("Invite", color = JoshifyColors.Primary)
                        }
                    }
                }

                items(people!!.people, key = { "p_${it.id}" }) { person ->
                    Surface(
                        color = JoshifyColors.Surface,
                        shape = RoundedCornerShape(12.dp),
                        modifier = Modifier.fillMaxWidth(),
                    ) {
                        Row(
                            modifier = Modifier.padding(14.dp),
                            verticalAlignment = Alignment.CenterVertically,
                            horizontalArrangement = Arrangement.SpaceBetween,
                        ) {
                            Column {
                                Text(person.username, color = JoshifyColors.TextPrimary, fontWeight = FontWeight.SemiBold)
                                Text(
                                    if (person.isOwner) "Owner" else person.role.name,
                                    color = JoshifyColors.TextSecondary,
                                    style = MaterialTheme.typography.labelMedium,
                                )
                            }
                        }
                    }
                }

                items(people!!.invites, key = { "inv_${it.id}" }) { invite ->
                    Surface(
                        color = JoshifyColors.Surface,
                        shape = RoundedCornerShape(12.dp),
                        modifier = Modifier.fillMaxWidth(),
                    ) {
                        Row(
                            modifier = Modifier.padding(14.dp),
                            verticalAlignment = Alignment.CenterVertically,
                        ) {
                            Column(modifier = Modifier.weight(1f)) {
                                Text(invite.name.ifBlank { "Invite" }, color = JoshifyColors.TextPrimary, fontWeight = FontWeight.Medium)
                                Text(invite.role.name, color = JoshifyColors.TextSecondary, style = MaterialTheme.typography.labelMedium)
                            }
                            invite.link?.let { link ->
                                IconButton(onClick = {
                                    val cm = context.getSystemService(Context.CLIPBOARD_SERVICE) as ClipboardManager
                                    cm.setPrimaryClip(ClipData.newPlainText("Invite link", link))
                                    container.playbackController.showNotice("Copied invite link")
                                }) {
                                    Icon(Icons.Rounded.ContentCopy, contentDescription = "Copy link", tint = JoshifyColors.Primary)
                                }
                            }
                            IconButton(onClick = {
                                scope.launch {
                                    runCatching { container.rpcClient.revokeInvite(invite.id) }
                                        .onSuccess { people = it }
                                }
                            }) {
                                Icon(Icons.Rounded.Delete, contentDescription = "Revoke", tint = JoshifyColors.Destructive)
                            }
                        }
                    }
                }
            }
        }
    }

    if (showInviteDialog) {
        AlertDialog(
            onDismissRequest = { showInviteDialog = false },
            title = { Text("Invite Someone") },
            text = {
                Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                    OutlinedTextField(
                        value = inviteName,
                        onValueChange = { inviteName = it },
                        label = { Text("Name") },
                        singleLine = true,
                    )
                    latestInviteLink?.let { link ->
                        Text(link, style = MaterialTheme.typography.labelMedium, color = JoshifyColors.Primary)
                    }
                }
            },
            confirmButton = {
                TextButton(onClick = {
                    scope.launch {
                        runCatching { container.rpcClient.createInvite(inviteName.trim(), AccountRole.Member) }
                            .onSuccess { created ->
                                people = created.people
                                latestInviteLink = created.invite.link
                                created.invite.link?.let { link ->
                                    val cm = context.getSystemService(Context.CLIPBOARD_SERVICE) as ClipboardManager
                                    cm.setPrimaryClip(ClipData.newPlainText("Invite link", link))
                                    container.playbackController.showNotice("Invite link copied")
                                }
                                inviteName = ""
                                showInviteDialog = false
                            }
                    }
                }) { Text("Create Link", color = JoshifyColors.Primary) }
            },
            dismissButton = {
                TextButton(onClick = { showInviteDialog = false }) { Text("Close") }
            },
        )
    }
}
