package app.music.android.ui.screens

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
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.items
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.AccountCircle
import androidx.compose.material.icons.rounded.Refresh
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.unit.dp
import app.music.android.controller.AppContainer
import app.music.android.playback.PlayOrder
import app.music.android.protocol.PlayingFrom
import app.music.android.protocol.PlayingFromKind
import app.music.android.protocol.SessionProtocol
import app.music.android.protocol.Song
import app.music.android.ui.components.AlbumCard
import app.music.android.ui.components.CenteredLoading
import app.music.android.ui.components.ErrorBanner
import app.music.android.ui.components.JoshifyLogoMark
import app.music.android.ui.components.PlaylistCard
import app.music.android.ui.components.SectionHeader
import app.music.android.ui.components.SongRow
import app.music.android.ui.navigation.Destination
import app.music.android.ui.theme.JoshifyColors

@Composable
fun HomeScreen(
    container: AppContainer,
    bottomPadding: PaddingValues,
    onNavigate: (Destination) -> Unit,
    onSongMore: (Song) -> Unit,
) {
    val homeState by container.homeState.collectAsState()
    val libraryState by container.libraryState.collectAsState()
    val playback by container.playbackController.model.collectAsState()
    val currentVideoId = playback.currentEntry?.track?.videoId
    val likedIds = libraryState.library.likedVideoIds.toSet()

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
                Row(
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(10.dp),
                ) {
                    JoshifyLogoMark(modifier = Modifier.size(30.dp))
                    Text(
                        text = "Home",
                        style = MaterialTheme.typography.displaySmall,
                        color = JoshifyColors.TextPrimary,
                    )
                }
                Row {
                    IconButton(onClick = { container.refreshHome() }) {
                        Icon(
                            imageVector = Icons.Rounded.Refresh,
                            contentDescription = "Refresh",
                            tint = JoshifyColors.TextSecondary,
                        )
                    }
                    IconButton(onClick = { onNavigate(Destination.Account) }) {
                        Icon(
                            imageVector = Icons.Rounded.AccountCircle,
                            contentDescription = "Account",
                            tint = JoshifyColors.TextPrimary,
                        )
                    }
                }
            }
        }

        if (homeState.loading && homeState.feed == null) {
            item(key = "loading") {
                CenteredLoading(modifier = Modifier.fillMaxWidth().height(260.dp))
            }
            return@LazyColumn
        }

        if (homeState.error != null && homeState.feed == null) {
            item(key = "error") {
                ErrorBanner(message = homeState.error!!, onRetry = { container.refreshHome() })
            }
            return@LazyColumn
        }

        val feed = homeState.feed

        if (feed != null && feed.jumpBackIn.isNotEmpty()) {
            item(key = "jump_header") {
                SectionHeader("Jump Back In")
            }
            item(key = "jump_shelf") {
                LazyRow(
                    contentPadding = PaddingValues(horizontal = 16.dp),
                    horizontalArrangement = Arrangement.spacedBy(12.dp),
                ) {
                    items(feed.jumpBackIn, key = { it.id }) { album ->
                        AlbumCard(
                            album = album,
                            imageLoader = container.imageLoader,
                            onClick = { onNavigate(Destination.Album(album.id)) },
                        )
                    }
                }
                Spacer(Modifier.height(16.dp))
            }
        }

        if (feed != null && feed.recentlyPlayed.isNotEmpty()) {
            item(key = "recent_header") {
                SectionHeader("Recently Played")
            }
            items(feed.recentlyPlayed.take(10), key = { "recent_${it.videoId}" }) { song ->
                SongRow(
                    song = song,
                    imageLoader = container.imageLoader,
                    isPlaying = song.videoId == currentVideoId,
                    isLiked = song.videoId in likedIds,
                    onClick = {
                        container.playbackController.playSongs(
                            songs = feed.recentlyPlayed,
                            startIndex = feed.recentlyPlayed.indexOfFirst { it.videoId == song.videoId }.coerceAtLeast(0),
                            order = PlayOrder.KeepShuffle,
                        )
                    },
                    onMoreClick = { onSongMore(song) },
                )
            }
            item { Spacer(Modifier.height(14.dp)) }
        }

        if (feed != null && feed.mixes.isNotEmpty()) {
            item(key = "mixes_header") {
                SectionHeader("Made For You")
            }
            item(key = "mixes_shelf") {
                LazyRow(
                    contentPadding = PaddingValues(horizontal = 16.dp),
                    horizontalArrangement = Arrangement.spacedBy(12.dp),
                ) {
                    items(feed.mixes, key = { it.id }) { mix ->
                        PlaylistCard(
                            playlist = mix,
                            imageLoader = container.imageLoader,
                            onClick = { onNavigate(Destination.Playlist(mix.id)) },
                        )
                    }
                }
                Spacer(Modifier.height(16.dp))
            }
        }

        if (homeState.newReleases.isNotEmpty()) {
            item(key = "releases_header") {
                SectionHeader("New Releases", eyebrow = "From artists you follow")
            }
            item(key = "releases_shelf") {
                LazyRow(
                    contentPadding = PaddingValues(horizontal = 16.dp),
                    horizontalArrangement = Arrangement.spacedBy(12.dp),
                ) {
                    items(homeState.newReleases, key = { it.id }) { album ->
                        AlbumCard(
                            album = album,
                            imageLoader = container.imageLoader,
                            onClick = { onNavigate(Destination.Album(album.id)) },
                        )
                    }
                }
                Spacer(Modifier.height(16.dp))
            }
        }

        val lastPlayed = feed?.maybeLastPlayed?.value
        if (lastPlayed != null && homeState.moreLikeSongs.isNotEmpty()) {
            item(key = "more_like_header") {
                SectionHeader(title = lastPlayed.title, eyebrow = "More like")
            }
            items(homeState.moreLikeSongs.take(8), key = { "more_${it.videoId}" }) { song ->
                SongRow(
                    song = song,
                    imageLoader = container.imageLoader,
                    isPlaying = song.videoId == currentVideoId,
                    isLiked = song.videoId in likedIds,
                    onClick = {
                        val idx = homeState.moreLikeSongs.indexOfFirst { it.videoId == song.videoId }.coerceAtLeast(0)
                        container.playbackController.playSongs(
                            songs = homeState.moreLikeSongs,
                            startIndex = idx,
                            playingFrom = PlayingFrom(
                                kind = PlayingFromKind.Radio,
                                title = lastPlayed.title,
                                id = SessionProtocol.songRadioPlaylistId(lastPlayed.videoId),
                            ),
                            order = PlayOrder.InOrder,
                        )
                    },
                    onMoreClick = { onSongMore(song) },
                )
            }
        }

        if (feed != null && feed.jumpBackIn.isEmpty() && feed.recentlyPlayed.isEmpty() && feed.mixes.isEmpty()) {
            item(key = "empty") {
                Column(
                    modifier = Modifier
                        .fillMaxWidth()
                        .padding(horizontal = 24.dp, vertical = 48.dp),
                    horizontalAlignment = Alignment.CenterHorizontally,
                ) {
                    Text(
                        text = "Your listening shows up here",
                        style = MaterialTheme.typography.titleLarge,
                        color = JoshifyColors.TextPrimary,
                    )
                    Spacer(Modifier.height(6.dp))
                    Text(
                        text = "Search for any song, artist, or album to start playing on your phone or TV.",
                        style = MaterialTheme.typography.bodyMedium,
                        color = JoshifyColors.TextSecondary,
                    )
                }
            }
        }
    }
}
