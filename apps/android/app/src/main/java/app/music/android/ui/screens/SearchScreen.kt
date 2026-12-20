package app.music.android.ui.screens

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
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.KeyboardActions
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.Clear
import androidx.compose.material.icons.rounded.PlayArrow
import androidx.compose.material.icons.rounded.Search
import androidx.compose.material3.FilterChip
import androidx.compose.material3.FilterChipDefaults
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.OutlinedTextFieldDefaults
import androidx.compose.material3.Surface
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
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalSoftwareKeyboardController
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.ImeAction
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import app.music.android.controller.AppContainer
import app.music.android.playback.PlayOrder
import app.music.android.protocol.AlbumSummary
import app.music.android.protocol.ArtistSummary
import app.music.android.protocol.PlayingFrom
import app.music.android.protocol.PlayingFromKind
import app.music.android.protocol.PlaylistSummary
import app.music.android.protocol.Song
import app.music.android.protocol.TopResult
import app.music.android.protocol.bestUrl
import app.music.android.ui.components.CenteredLoading
import app.music.android.ui.components.CoverArt
import app.music.android.ui.components.ErrorBanner
import app.music.android.ui.components.SectionHeader
import app.music.android.ui.components.SongRow
import app.music.android.ui.navigation.Destination
import app.music.android.ui.theme.JoshifyColors
import app.music.android.ui.theme.MOOD_FALLBACK_PALETTE
import app.music.android.ui.theme.parseHexColor
import kotlinx.coroutines.async
import kotlinx.coroutines.coroutineScope
import kotlinx.coroutines.delay

enum class SearchFilter(val label: String) {
    Top("Top"),
    Songs("Songs"),
    Artists("Artists"),
    Albums("Albums"),
    Playlists("Playlists"),
}

@Composable
fun SearchScreen(
    container: AppContainer,
    bottomPadding: PaddingValues,
    onNavigate: (Destination) -> Unit,
    onSongMore: (Song) -> Unit,
) {
    val keyboard = LocalSoftwareKeyboardController.current
    val moodGroups by container.moodGroups.collectAsState()
    val libraryState by container.libraryState.collectAsState()
    val playback by container.playbackController.model.collectAsState()
    val currentVideoId = playback.currentEntry?.track?.videoId
    val likedIds = libraryState.library.likedVideoIds.toSet()

    var query by remember { mutableStateOf("") }
    var submittedQuery by remember { mutableStateOf("") }
    var filter by remember { mutableStateOf(SearchFilter.Top) }
    var suggestions by remember { mutableStateOf<List<String>>(emptyList()) }
    var showSuggestions by remember { mutableStateOf(false) }

    var loading by remember { mutableStateOf(false) }
    var error by remember { mutableStateOf<String?>(null) }
    var topResult by remember { mutableStateOf<TopResult?>(null) }
    var songs by remember { mutableStateOf<List<Song>>(emptyList()) }
    var artists by remember { mutableStateOf<List<ArtistSummary>>(emptyList()) }
    var albums by remember { mutableStateOf<List<AlbumSummary>>(emptyList()) }
    var playlists by remember { mutableStateOf<List<PlaylistSummary>>(emptyList()) }

    // Debounced autocomplete suggestions + auto-search
    LaunchedEffect(query) {
        val trimmed = query.trim()
        if (trimmed.isEmpty()) {
            suggestions = emptyList()
            submittedQuery = ""
            showSuggestions = false
            return@LaunchedEffect
        }
        delay(220L)
        runCatching { container.rpcClient.searchSuggestions(trimmed) }
            .onSuccess { suggestions = it }
        delay(200L)
        submittedQuery = trimmed
    }

    LaunchedEffect(submittedQuery, filter) {
        val q = submittedQuery.trim()
        if (q.isEmpty()) return@LaunchedEffect
        loading = true
        error = null
        runCatching {
            coroutineScope {
                when (filter) {
                    SearchFilter.Top -> {
                        val topD = async { runCatching { container.rpcClient.searchTopResult(q) }.getOrNull() }
                        val songsD = async { container.rpcClient.searchSongs(q) }
                        val artistsD = async { runCatching { container.rpcClient.searchArtists(q) }.getOrDefault(emptyList()) }
                        val albumsD = async { runCatching { container.rpcClient.searchAlbums(q) }.getOrDefault(emptyList()) }
                        topResult = topD.await()
                        songs = songsD.await()
                        artists = artistsD.await()
                        albums = albumsD.await()
                    }
                    SearchFilter.Songs -> songs = container.rpcClient.searchSongs(q)
                    SearchFilter.Artists -> artists = container.rpcClient.searchArtists(q)
                    SearchFilter.Albums -> albums = container.rpcClient.searchAlbums(q)
                    SearchFilter.Playlists -> playlists = container.rpcClient.searchPlaylists(q)
                }
            }
        }.onFailure { err ->
            error = err.message ?: "Search failed"
        }
        loading = false
    }

    LazyColumn(
        modifier = Modifier
            .fillMaxSize()
            .statusBarsPadding(),
        contentPadding = PaddingValues(bottom = bottomPadding.calculateBottomPadding() + 24.dp),
    ) {
        item(key = "title") {
            Text(
                text = "Search",
                style = MaterialTheme.typography.displaySmall,
                color = JoshifyColors.TextPrimary,
                modifier = Modifier.padding(horizontal = 16.dp, vertical = 14.dp),
            )
        }

        item(key = "search_bar") {
            OutlinedTextField(
                value = query,
                onValueChange = {
                    query = it
                    showSuggestions = it.isNotBlank()
                },
                placeholder = { Text("Songs, artists, albums, playlists", color = JoshifyColors.TextMuted) },
                leadingIcon = {
                    Icon(Icons.Rounded.Search, contentDescription = null, tint = JoshifyColors.TextSecondary)
                },
                trailingIcon = {
                    if (query.isNotEmpty()) {
                        IconButton(onClick = {
                            query = ""
                            submittedQuery = ""
                            suggestions = emptyList()
                            showSuggestions = false
                        }) {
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
                keyboardOptions = KeyboardOptions(imeAction = ImeAction.Search),
                keyboardActions = KeyboardActions(onSearch = {
                    submittedQuery = query.trim()
                    showSuggestions = false
                    keyboard?.hide()
                }),
                modifier = Modifier
                    .fillMaxWidth()
                    .padding(horizontal = 16.dp),
            )
        }

        if (showSuggestions && suggestions.isNotEmpty() && submittedQuery != query.trim()) {
            items(suggestions.take(5), key = { "sug_$it" }) { suggestion ->
                Row(
                    modifier = Modifier
                        .fillMaxWidth()
                        .clickable {
                            query = suggestion
                            submittedQuery = suggestion
                            showSuggestions = false
                            keyboard?.hide()
                        }
                        .padding(horizontal = 20.dp, vertical = 11.dp),
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(12.dp),
                ) {
                    Icon(
                        Icons.Rounded.Search,
                        contentDescription = null,
                        tint = JoshifyColors.TextMuted,
                        modifier = Modifier.size(18.dp),
                    )
                    Text(suggestion, color = JoshifyColors.TextPrimary, style = MaterialTheme.typography.bodyLarge)
                }
            }
        }

        if (submittedQuery.isNotEmpty()) {
            item(key = "filter_chips") {
                LazyRow(
                    contentPadding = PaddingValues(horizontal = 16.dp, vertical = 12.dp),
                    horizontalArrangement = Arrangement.spacedBy(8.dp),
                ) {
                    items(SearchFilter.entries) { item ->
                        FilterChip(
                            selected = filter == item,
                            onClick = { filter = item; showSuggestions = false },
                            label = { Text(item.label) },
                            colors = FilterChipDefaults.filterChipColors(
                                selectedContainerColor = JoshifyColors.Primary,
                                selectedLabelColor = JoshifyColors.OnPrimary,
                            ),
                        )
                    }
                }
            }

            if (loading) {
                item(key = "loading") {
                    CenteredLoading(modifier = Modifier.fillMaxWidth().height(200.dp))
                }
                return@LazyColumn
            }

            if (error != null) {
                item(key = "error") {
                    ErrorBanner(message = error!!, onRetry = { submittedQuery = query.trim() })
                }
                return@LazyColumn
            }

            when (filter) {
                SearchFilter.Top -> {
                    topResult?.let { top ->
                        item(key = "top_result") {
                            TopResultCard(
                                topResult = top,
                                container = container,
                                onNavigate = onNavigate,
                                onPlaySong = { song ->
                                    container.playbackController.playSongs(
                                        songs = listOf(song),
                                        startIndex = 0,
                                        playingFrom = PlayingFrom(PlayingFromKind.Search, submittedQuery, submittedQuery),
                                        order = PlayOrder.KeepShuffle,
                                    )
                                },
                            )
                            Spacer(Modifier.height(12.dp))
                        }
                    }

                    val shownSongs = (topResult as? TopResult.Artist)?.topSongs?.takeIf { it.isNotEmpty() } ?: songs
                    if (shownSongs.isNotEmpty()) {
                        item(key = "top_songs_hdr") { SectionHeader("Songs") }
                        items(shownSongs.take(10), key = { "s_${it.videoId}" }) { song ->
                            SongRow(
                                song = song,
                                imageLoader = container.imageLoader,
                                isPlaying = song.videoId == currentVideoId,
                                isLiked = song.videoId in likedIds,
                                onClick = {
                                    val idx = shownSongs.indexOfFirst { it.videoId == song.videoId }.coerceAtLeast(0)
                                    container.playbackController.playSongs(
                                        songs = shownSongs,
                                        startIndex = idx,
                                        playingFrom = PlayingFrom(PlayingFromKind.Search, submittedQuery, submittedQuery),
                                    )
                                },
                                onMoreClick = { onSongMore(song) },
                            )
                        }
                    }

                    if (albums.isNotEmpty()) {
                        item(key = "top_albums_hdr") {
                            Spacer(Modifier.height(10.dp))
                            SectionHeader("Albums")
                        }
                        items(albums.take(6), key = { "alb_${it.id}" }) { album ->
                            AlbumListRow(album, container) { onNavigate(Destination.Album(album.id)) }
                        }
                    }

                    if (artists.isNotEmpty()) {
                        item(key = "top_artists_hdr") {
                            Spacer(Modifier.height(10.dp))
                            SectionHeader("Artists")
                        }
                        items(artists.take(5), key = { "art_${it.id}" }) { artist ->
                            ArtistListRow(artist, container) { onNavigate(Destination.Artist(artist.id)) }
                        }
                    }
                }

                SearchFilter.Songs -> {
                    items(songs, key = { "sf_${it.videoId}" }) { song ->
                        SongRow(
                            song = song,
                            imageLoader = container.imageLoader,
                            isPlaying = song.videoId == currentVideoId,
                            isLiked = song.videoId in likedIds,
                            onClick = {
                                val idx = songs.indexOfFirst { it.videoId == song.videoId }.coerceAtLeast(0)
                                container.playbackController.playSongs(
                                    songs = songs,
                                    startIndex = idx,
                                    playingFrom = PlayingFrom(PlayingFromKind.Search, submittedQuery, submittedQuery),
                                )
                            },
                            onMoreClick = { onSongMore(song) },
                        )
                    }
                }

                SearchFilter.Artists -> {
                    items(artists, key = { "af_${it.id}" }) { artist ->
                        ArtistListRow(artist, container) { onNavigate(Destination.Artist(artist.id)) }
                    }
                }

                SearchFilter.Albums -> {
                    items(albums, key = { "alf_${it.id}" }) { album ->
                        AlbumListRow(album, container) { onNavigate(Destination.Album(album.id)) }
                    }
                }

                SearchFilter.Playlists -> {
                    items(playlists, key = { "pf_${it.id}" }) { playlist ->
                        PlaylistListRow(playlist, container) { onNavigate(Destination.Playlist(playlist.id)) }
                    }
                }
            }
        } else {
            // Empty search: Moods & Genres browse grid
            item { Spacer(Modifier.height(16.dp)) }
            moodGroups.forEach { group ->
                item(key = "mg_${group.title}") {
                    SectionHeader(group.title)
                }
                val rows = group.categories.chunked(2)
                items(rows.size, key = { "mgr_${group.title}_$it" }) { rowIdx ->
                    val pair = rows[rowIdx]
                    Row(
                        modifier = Modifier
                            .fillMaxWidth()
                            .padding(horizontal = 16.dp, vertical = 5.dp),
                        horizontalArrangement = Arrangement.spacedBy(10.dp),
                    ) {
                        pair.forEachIndexed { colIdx, cat ->
                            val fallback = MOOD_FALLBACK_PALETTE[(rowIdx * 2 + colIdx) % MOOD_FALLBACK_PALETTE.size]
                            val tileColor = parseHexColor(cat.maybeColor.value) ?: fallback
                            Box(
                                modifier = Modifier
                                    .weight(1f)
                                    .height(74.dp)
                                    .clip(RoundedCornerShape(14.dp))
                                    .background(
                                        Brush.linearGradient(
                                            listOf(tileColor, tileColor.copy(alpha = 0.72f)),
                                        ),
                                    )
                                    .clickable {
                                        onNavigate(Destination.Mood(cat.params, cat.title, cat.maybeColor.value))
                                    }
                                    .padding(14.dp),
                                contentAlignment = Alignment.BottomStart,
                            ) {
                                Text(
                                    text = cat.title,
                                    style = MaterialTheme.typography.titleMedium.copy(fontWeight = FontWeight.Bold),
                                    color = Color.White,
                                    maxLines = 2,
                                    overflow = TextOverflow.Ellipsis,
                                )
                            }
                        }
                        if (pair.size == 1) Spacer(Modifier.weight(1f))
                    }
                }
                item { Spacer(Modifier.height(14.dp)) }
            }
        }
    }
}

@Composable
private fun TopResultCard(
    topResult: TopResult,
    container: AppContainer,
    onNavigate: (Destination) -> Unit,
    onPlaySong: (Song) -> Unit,
) {
    Surface(
        color = JoshifyColors.SurfaceElevated,
        shape = RoundedCornerShape(16.dp),
        modifier = Modifier
            .fillMaxWidth()
            .padding(horizontal = 16.dp)
            .clickable {
                when (topResult) {
                    is TopResult.Artist -> onNavigate(Destination.Artist(topResult.artist.id))
                    is TopResult.Album -> onNavigate(Destination.Album(topResult.album.id))
                    is TopResult.Playlist -> onNavigate(Destination.Playlist(topResult.playlist.id))
                    is TopResult.SongResult -> onPlaySong(topResult.song)
                }
            },
    ) {
        Row(
            modifier = Modifier.padding(14.dp),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(14.dp),
        ) {
            val (artUrl, title, subtitle, isArtist) = when (topResult) {
                is TopResult.Artist -> Quad(
                    topResult.artist.artwork.bestUrl(300),
                    topResult.artist.name,
                    topResult.artist.maybeAudience.value ?: "Artist",
                    true,
                )
                is TopResult.Album -> Quad(
                    topResult.album.artwork.bestUrl(300),
                    topResult.album.title,
                    "Album · ${topResult.album.artistText}",
                    false,
                )
                is TopResult.Playlist -> Quad(
                    topResult.playlist.artwork.bestUrl(300),
                    topResult.playlist.title,
                    topResult.playlist.maybeSubtitle.value ?: "Playlist",
                    false,
                )
                is TopResult.SongResult -> Quad(
                    topResult.song.artwork.bestUrl(300),
                    topResult.song.title,
                    "Song · ${topResult.song.artistText}",
                    false,
                )
            }
            CoverArt(
                url = artUrl,
                imageLoader = container.imageLoader,
                modifier = Modifier.size(64.dp),
                shape = if (isArtist) CircleShape else RoundedCornerShape(12.dp),
                isArtist = isArtist,
            )
            Column(modifier = Modifier.weight(1f)) {
                Text(
                    text = "TOP RESULT",
                    style = MaterialTheme.typography.labelMedium,
                    color = JoshifyColors.Primary,
                )
                Text(
                    text = title,
                    style = MaterialTheme.typography.titleLarge,
                    color = JoshifyColors.TextPrimary,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
                Text(
                    text = subtitle,
                    style = MaterialTheme.typography.bodyMedium,
                    color = JoshifyColors.TextSecondary,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
            }
            if (topResult is TopResult.SongResult) {
                Box(
                    modifier = Modifier
                        .size(40.dp)
                        .clip(CircleShape)
                        .background(JoshifyColors.Primary),
                    contentAlignment = Alignment.Center,
                ) {
                    Icon(Icons.Rounded.PlayArrow, contentDescription = "Play", tint = JoshifyColors.OnPrimary)
                }
            }
        }
    }
}

private data class Quad<A, B, C, D>(val a: A, val b: B, val c: C, val d: D)

@Composable
fun AlbumListRow(
    album: AlbumSummary,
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
        CoverArt(
            url = album.artwork.bestUrl(180),
            imageLoader = container.imageLoader,
            modifier = Modifier.size(52.dp),
            shape = RoundedCornerShape(8.dp),
        )
        Spacer(Modifier.width(12.dp))
        Column(modifier = Modifier.weight(1f)) {
            Text(
                album.title,
                style = MaterialTheme.typography.bodyLarge.copy(fontWeight = FontWeight.Medium),
                color = JoshifyColors.TextPrimary,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
            )
            val sub = listOfNotNull(album.artistText.takeIf { it.isNotBlank() }, album.maybeYear.value).joinToString(" · ")
            if (sub.isNotBlank()) {
                Text(
                    sub,
                    style = MaterialTheme.typography.bodyMedium,
                    color = JoshifyColors.TextSecondary,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
            }
        }
    }
}

@Composable
fun ArtistListRow(
    artist: ArtistSummary,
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
        CoverArt(
            url = artist.artwork.bestUrl(180),
            imageLoader = container.imageLoader,
            modifier = Modifier.size(52.dp),
            shape = CircleShape,
            isArtist = true,
        )
        Spacer(Modifier.width(12.dp))
        Column(modifier = Modifier.weight(1f)) {
            Text(
                artist.name,
                style = MaterialTheme.typography.bodyLarge.copy(fontWeight = FontWeight.Medium),
                color = JoshifyColors.TextPrimary,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
            )
            artist.maybeAudience.value?.let {
                Text(
                    it,
                    style = MaterialTheme.typography.bodyMedium,
                    color = JoshifyColors.TextSecondary,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
            }
        }
    }
}

@Composable
fun PlaylistListRow(
    playlist: PlaylistSummary,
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
        CoverArt(
            url = playlist.artwork.bestUrl(180),
            imageLoader = container.imageLoader,
            modifier = Modifier.size(52.dp),
            shape = RoundedCornerShape(8.dp),
        )
        Spacer(Modifier.width(12.dp))
        Column(modifier = Modifier.weight(1f)) {
            Text(
                playlist.title,
                style = MaterialTheme.typography.bodyLarge.copy(fontWeight = FontWeight.Medium),
                color = JoshifyColors.TextPrimary,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
            )
            playlist.maybeSubtitle.value?.let {
                Text(
                    it,
                    style = MaterialTheme.typography.bodyMedium,
                    color = JoshifyColors.TextSecondary,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
            }
        }
    }
}
