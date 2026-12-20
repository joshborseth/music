package app.music.android.ui.screens

import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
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
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.AccountCircle
import androidx.compose.material.icons.rounded.Add
import androidx.compose.material.icons.rounded.Clear
import androidx.compose.material.icons.rounded.DeleteOutline
import androidx.compose.material.icons.rounded.DownloadDone
import androidx.compose.material.icons.rounded.Search
import androidx.compose.material3.FilterChip
import androidx.compose.material3.FilterChipDefaults
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.OutlinedTextFieldDefaults
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import app.music.android.controller.AppContainer
import app.music.android.protocol.MyPlaylistSummary
import app.music.android.protocol.Song
import app.music.android.ui.components.AlbumCard
import app.music.android.ui.components.ArtistCard
import app.music.android.ui.components.CoverArt
import app.music.android.ui.components.MyPlaylistCover
import app.music.android.ui.components.SectionHeader
import app.music.android.ui.components.SongRow
import app.music.android.ui.components.formatBytes
import app.music.android.ui.navigation.Destination
import app.music.android.ui.theme.JoshifyColors

enum class LibraryFilter(val label: String) {
    All("All"),
    Playlists("Playlists"),
    Albums("Albums"),
    Artists("Artists"),
    Songs("Songs"),
    Downloaded("Downloaded"),
}

@Composable
fun LibraryScreen(
    container: AppContainer,
    bottomPadding: PaddingValues,
    onNavigate: (Destination) -> Unit,
    onNewPlaylist: () -> Unit,
    onSongMore: (Song) -> Unit,
) {
    val libraryState by container.libraryState.collectAsState()
    val downloadsState by container.downloadStore.state.collectAsState()
    val playback by container.playbackController.model.collectAsState()
    val currentVideoId = playback.currentEntry?.track?.videoId
    val likedIds = libraryState.library.likedVideoIds.toSet()

    var filter by remember { mutableStateOf(LibraryFilter.All) }
    var search by remember { mutableStateOf("") }

    LaunchedEffect(filter) {
        if (filter == LibraryFilter.Songs && libraryState.librarySongs.isEmpty()) {
            container.loadLibrarySongs()
        }
    }

    val q = search.trim().lowercase()
    val lib = libraryState.library
    val playlists = lib.playlists.filter { q.isEmpty() || it.title.lowercase().contains(q) }
    val albums = lib.albums.filter {
        q.isEmpty() || it.title.lowercase().contains(q) || it.artistText.lowercase().contains(q)
    }
    val artists = lib.artists.filter { q.isEmpty() || it.name.lowercase().contains(q) }
    val songs = libraryState.librarySongs.map { it.song }.filter {
        q.isEmpty() || it.title.lowercase().contains(q) || it.artistText.lowercase().contains(q)
    }
    val downloads = downloadsState.collections.filter {
        q.isEmpty() || it.title.lowercase().contains(q) || it.subtitle.lowercase().contains(q)
    }

    LazyColumn(
        modifier = Modifier
            .fillMaxSize()
            .statusBarsPadding(),
        contentPadding = PaddingValues(bottom = bottomPadding.calculateBottomPadding() + 24.dp),
    ) {
        item(key = "header") {
            Row(
                modifier = Modifier
                    .fillMaxWidth()
                    .padding(horizontal = 16.dp, vertical = 14.dp),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.SpaceBetween,
            ) {
                Text(
                    text = "Library",
                    style = MaterialTheme.typography.displaySmall,
                    color = JoshifyColors.TextPrimary,
                )
                Row {
                    IconButton(onClick = onNewPlaylist) {
                        Icon(Icons.Rounded.Add, contentDescription = "New Playlist", tint = JoshifyColors.Primary)
                    }
                    IconButton(onClick = { onNavigate(Destination.Account) }) {
                        Icon(Icons.Rounded.AccountCircle, contentDescription = "Account", tint = JoshifyColors.TextPrimary)
                    }
                }
            }
        }

        item(key = "search") {
            OutlinedTextField(
                value = search,
                onValueChange = { search = it },
                placeholder = { Text("Filter library", color = JoshifyColors.TextMuted) },
                leadingIcon = { Icon(Icons.Rounded.Search, contentDescription = null, tint = JoshifyColors.TextSecondary) },
                trailingIcon = {
                    if (search.isNotEmpty()) {
                        IconButton(onClick = { search = "" }) {
                            Icon(Icons.Rounded.Clear, contentDescription = "Clear", tint = JoshifyColors.TextSecondary)
                        }
                    }
                },
                singleLine = true,
                shape = RoundedCornerShape(14.dp),
                colors = OutlinedTextFieldDefaults.colors(
                    focusedBorderColor = JoshifyColors.Primary,
                    unfocusedBorderColor = JoshifyColors.Border,
                    focusedContainerColor = JoshifyColors.Surface,
                    unfocusedContainerColor = JoshifyColors.Surface,
                    focusedTextColor = JoshifyColors.TextPrimary,
                    unfocusedTextColor = JoshifyColors.TextPrimary,
                ),
                modifier = Modifier
                    .fillMaxWidth()
                    .padding(horizontal = 16.dp),
            )
        }

        item(key = "chips") {
            LazyRow(
                contentPadding = PaddingValues(horizontal = 16.dp, vertical = 12.dp),
                horizontalArrangement = Arrangement.spacedBy(8.dp),
            ) {
                items(LibraryFilter.entries) { item ->
                    FilterChip(
                        selected = filter == item,
                        onClick = { filter = item },
                        label = { Text(item.label) },
                        colors = FilterChipDefaults.filterChipColors(
                            selectedContainerColor = JoshifyColors.Primary,
                            selectedLabelColor = JoshifyColors.OnPrimary,
                        ),
                    )
                }
            }
        }

        when (filter) {
            LibraryFilter.All -> {
                if (playlists.isNotEmpty()) {
                    item(key = "pl_hdr") { SectionHeader("Playlists", actionLabel = "New", onAction = onNewPlaylist) }
                    items(playlists, key = { "pl_${it.id}" }) { pl ->
                        MyPlaylistRow(pl, container) { onNavigate(Destination.MyPlaylist(pl.id)) }
                    }
                    item { Spacer(Modifier.height(14.dp)) }
                }
                if (albums.isNotEmpty()) {
                    item(key = "alb_hdr") { SectionHeader("Albums") }
                    item(key = "alb_shelf") {
                        LazyRow(
                            contentPadding = PaddingValues(horizontal = 16.dp),
                            horizontalArrangement = Arrangement.spacedBy(12.dp),
                        ) {
                            items(albums, key = { it.id }) { album ->
                                AlbumCard(album, container.imageLoader, onClick = { onNavigate(Destination.Album(album.id)) })
                            }
                        }
                        Spacer(Modifier.height(16.dp))
                    }
                }
                if (artists.isNotEmpty()) {
                    item(key = "art_hdr") { SectionHeader("Artists") }
                    item(key = "art_shelf") {
                        LazyRow(
                            contentPadding = PaddingValues(horizontal = 16.dp),
                            horizontalArrangement = Arrangement.spacedBy(12.dp),
                        ) {
                            items(artists, key = { it.id }) { artist ->
                                ArtistCard(artist, container.imageLoader, onClick = { onNavigate(Destination.Artist(artist.id)) })
                            }
                        }
                        Spacer(Modifier.height(16.dp))
                    }
                }
                if (downloads.isNotEmpty()) {
                    item(key = "dl_hdr") {
                        SectionHeader("Downloaded", eyebrow = formatBytes(downloadsState.storageBytes))
                    }
                    items(downloads, key = { "dl_${it.key}" }) { col ->
                        DownloadedCollectionRow(
                            title = col.title,
                            subtitle = "${col.songs.size} songs · ${col.subtitle}",
                            artworkUrl = col.artworkUrl,
                            container = container,
                            onClick = { onNavigate(Destination.Downloaded(col.key)) },
                            onDelete = { container.downloadStore.removeCollection(col.key) },
                        )
                    }
                }
            }

            LibraryFilter.Playlists -> {
                items(playlists, key = { "plf_${it.id}" }) { pl ->
                    MyPlaylistRow(pl, container) { onNavigate(Destination.MyPlaylist(pl.id)) }
                }
            }

            LibraryFilter.Albums -> {
                items(albums, key = { "albf_${it.id}" }) { album ->
                    AlbumListRow(album, container) { onNavigate(Destination.Album(album.id)) }
                }
            }

            LibraryFilter.Artists -> {
                items(artists, key = { "artf_${it.id}" }) { artist ->
                    ArtistListRow(artist, container) { onNavigate(Destination.Artist(artist.id)) }
                }
            }

            LibraryFilter.Songs -> {
                items(songs, key = { "songf_${it.videoId}" }) { song ->
                    SongRow(
                        song = song,
                        imageLoader = container.imageLoader,
                        isPlaying = song.videoId == currentVideoId,
                        isLiked = song.videoId in likedIds,
                        onClick = {
                            val idx = songs.indexOfFirst { it.videoId == song.videoId }.coerceAtLeast(0)
                            container.playbackController.playSongs(songs, idx)
                        },
                        onMoreClick = { onSongMore(song) },
                    )
                }
            }

            LibraryFilter.Downloaded -> {
                if (downloads.isEmpty()) {
                    item(key = "dl_empty") {
                        Column(
                            modifier = Modifier
                                .fillMaxWidth()
                                .padding(horizontal = 24.dp, vertical = 40.dp),
                            horizontalAlignment = Alignment.CenterHorizontally,
                        ) {
                            Text("No downloads yet", style = MaterialTheme.typography.titleLarge, color = JoshifyColors.TextPrimary)
                            Spacer(Modifier.height(6.dp))
                            Text(
                                "Download any album or playlist to listen offline on your phone.",
                                style = MaterialTheme.typography.bodyMedium,
                                color = JoshifyColors.TextSecondary,
                            )
                        }
                    }
                } else {
                    item(key = "dl_size") {
                        Text(
                            text = "${downloads.size} downloaded · ${formatBytes(downloadsState.storageBytes)} used",
                            style = MaterialTheme.typography.labelMedium,
                            color = JoshifyColors.TextSecondary,
                            modifier = Modifier.padding(horizontal = 16.dp, vertical = 4.dp),
                        )
                    }
                    items(downloads, key = { "dlf_${it.key}" }) { col ->
                        DownloadedCollectionRow(
                            title = col.title,
                            subtitle = "${col.songs.size} songs · ${col.subtitle}",
                            artworkUrl = col.artworkUrl,
                            container = container,
                            onClick = { onNavigate(Destination.Downloaded(col.key)) },
                            onDelete = { container.downloadStore.removeCollection(col.key) },
                        )
                    }
                }
            }
        }
    }
}

@Composable
private fun MyPlaylistRow(
    playlist: MyPlaylistSummary,
    container: AppContainer,
    onClick: () -> Unit,
) {
    Row(
        modifier = Modifier
            .fillMaxWidth()
            .clickable(onClick = onClick)
            .padding(horizontal = 16.dp, vertical = 8.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        MyPlaylistCover(
            playlist = playlist,
            imageLoader = container.imageLoader,
            modifier = Modifier.size(54.dp),
            shape = RoundedCornerShape(10.dp),
        )
        Spacer(Modifier.width(12.dp))
        Column(modifier = Modifier.weight(1f)) {
            Text(
                text = playlist.title,
                style = MaterialTheme.typography.bodyLarge.copy(fontWeight = FontWeight.SemiBold),
                color = JoshifyColors.TextPrimary,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
            )
            Text(
                text = if (playlist.songCount == 1) "1 song" else "${playlist.songCount} songs",
                style = MaterialTheme.typography.bodyMedium,
                color = JoshifyColors.TextSecondary,
            )
        }
    }
}

@Composable
private fun DownloadedCollectionRow(
    title: String,
    subtitle: String,
    artworkUrl: String?,
    container: AppContainer,
    onClick: () -> Unit,
    onDelete: () -> Unit,
) {
    Row(
        modifier = Modifier
            .fillMaxWidth()
            .clickable(onClick = onClick)
            .padding(horizontal = 16.dp, vertical = 8.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        CoverArt(
            url = artworkUrl,
            imageLoader = container.imageLoader,
            modifier = Modifier.size(54.dp),
            shape = RoundedCornerShape(10.dp),
        )
        Spacer(Modifier.width(12.dp))
        Column(modifier = Modifier.weight(1f)) {
            Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                Text(
                    text = title,
                    style = MaterialTheme.typography.bodyLarge.copy(fontWeight = FontWeight.SemiBold),
                    color = JoshifyColors.TextPrimary,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                    modifier = Modifier.weight(1f, fill = false),
                )
                Icon(
                    Icons.Rounded.DownloadDone,
                    contentDescription = "Downloaded",
                    tint = JoshifyColors.Primary,
                    modifier = Modifier.size(16.dp),
                )
            }
            Text(
                text = subtitle,
                style = MaterialTheme.typography.bodyMedium,
                color = JoshifyColors.TextSecondary,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
            )
        }
        IconButton(onClick = onDelete) {
            Icon(Icons.Rounded.DeleteOutline, contentDescription = "Remove download", tint = JoshifyColors.TextSecondary)
        }
    }
}
