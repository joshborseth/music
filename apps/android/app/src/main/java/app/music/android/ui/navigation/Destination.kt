package app.music.android.ui.navigation

import app.music.android.protocol.PlayingFrom
import app.music.android.protocol.PlayingFromKind
import app.music.android.protocol.Song

enum class RootTab(val label: String) {
    Home("Home"),
    Search("Search"),
    Library("Library"),
}

sealed interface Destination {
    data class Album(val albumId: String) : Destination
    data class Playlist(val playlistId: String) : Destination
    data class MyPlaylist(val playlistId: String) : Destination
    data class Artist(val artistId: String) : Destination
    data class Mood(val params: String, val title: String, val colorHex: String? = null) : Destination
    data class Downloaded(val key: String) : Destination
    data object Account : Destination
}

sealed interface ActiveSheet {
    data class SongActions(val song: Song) : ActiveSheet
    data object Devices : ActiveSheet
    data object SleepTimer : ActiveSheet
    data class AddToPlaylist(val songs: List<Song>, val title: String) : ActiveSheet
    data class NewPlaylist(val initialSongs: List<Song> = emptyList()) : ActiveSheet
}

fun PlayingFrom.toDestination(): Destination? = when (kind) {
    PlayingFromKind.Album -> Destination.Album(id)
    PlayingFromKind.Playlist, PlayingFromKind.Mix, PlayingFromKind.Radio -> Destination.Playlist(id)
    PlayingFromKind.MyPlaylist -> Destination.MyPlaylist(id)
    PlayingFromKind.Artist -> Destination.Artist(id)
    PlayingFromKind.Search -> null
}
