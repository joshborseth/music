@file:OptIn(ExperimentalSerializationApi::class)

package app.music.android.protocol

import kotlinx.serialization.ExperimentalSerializationApi
import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import kotlinx.serialization.json.JsonClassDiscriminator

const val LIKED_PLAYLIST_ID = "liked"
const val MAX_PLAYLIST_TITLE_LENGTH = 100
const val MAX_PLAYLIST_DESCRIPTION_LENGTH = 300
const val MOSAIC_COVER_COUNT = 4
const val MIN_PASSWORD_LENGTH = 8
const val MAX_PASSWORD_LENGTH = 128
const val MAX_INVITE_NAME_LENGTH = 40
const val SIGN_IN_PATH = "/sign-in"
const val JOIN_PATH = "/join"
const val SIGN_OUT_PATH = "/sign-out"
const val SIGNED_IN_PATH = "/signed-in"
const val RPC_PATH = "/rpc"

// ARTWORK

@Serializable
data class Thumbnail(
    val url: String,
    val width: Int,
    val height: Int,
)

typealias Artwork = List<Thumbnail>

/** Pick the smallest thumbnail at least [minWidthPx], or the largest available. */
fun Artwork.bestUrl(minWidthPx: Int = 544): String? {
    if (isEmpty()) return null
    val sorted = sortedBy { it.width }
    return (sorted.firstOrNull { it.width >= minWidthPx } ?: sorted.last()).url
}

// LINKS

@Serializable
data class ArtistLink(
    val maybeId: EffectOption<String> = EffectOption.none(),
    val name: String,
)

@Serializable
data class AlbumLink(
    val id: String,
    val name: String,
)

// SONG & LYRICS

@Serializable
data class Song(
    val videoId: String,
    val title: String,
    val artists: List<ArtistLink>,
    val maybeAlbum: EffectOption<AlbumLink> = EffectOption.none(),
    val maybeDurationSeconds: EffectOption<Double> = EffectOption.none(),
    val artwork: Artwork = emptyList(),
) {
    val artistText: String
        get() = artists.joinToString(", ") { it.name }

    fun toQueueTrack(): QueueTrack = QueueTrack(
        videoId = videoId,
        title = title,
        artists = artistText,
        album = maybeAlbum.value?.name,
        durationSeconds = maybeDurationSeconds.value,
        artworkUrl = artwork.bestUrl(544),
    )
}

fun QueueTrack.toSong(): Song = Song(
    videoId = videoId,
    title = title,
    artists = artists.split(", ").filter { it.isNotBlank() }.map { ArtistLink(EffectOption.none(), it) },
    maybeAlbum = EffectOption.of(album?.let { AlbumLink(id = "", name = it) }),
    maybeDurationSeconds = EffectOption.of(durationSeconds),
    artwork = artworkUrl?.let { listOf(Thumbnail(it, 544, 544)) } ?: emptyList(),
)

@Serializable
data class LyricWord(
    val startSeconds: Double,
    val text: String,
)

@Serializable
data class LyricLine(
    val startSeconds: Double,
    val text: String,
    val words: List<LyricWord> = emptyList(),
)

@Serializable
data class Lyrics(
    val text: String,
    val maybeSource: EffectOption<String> = EffectOption.none(),
    val maybeLines: EffectOption<List<LyricLine>> = EffectOption.none(),
)

@Serializable
data class SongDetails(
    val song: Song,
    val maybeViewCount: EffectOption<Long> = EffectOption.none(),
    val maybeLyrics: EffectOption<Lyrics> = EffectOption.none(),
)

// RADIO

@Serializable
data class RadioStation(
    val playlistId: String,
    val maybeParams: EffectOption<String> = EffectOption.none(),
    val maybeVideoId: EffectOption<String> = EffectOption.none(),
)

// ARTIST & ALBUM

@Serializable
data class ArtistSummary(
    val id: String,
    val name: String,
    val maybeAudience: EffectOption<String> = EffectOption.none(),
    val artwork: Artwork = emptyList(),
)

@Serializable
enum class ReleaseKind {
    Album,
    Single,
    EP,
}

@Serializable
data class AlbumSummary(
    val id: String,
    val title: String,
    val artists: List<ArtistLink>,
    val maybeKind: EffectOption<ReleaseKind> = EffectOption.none(),
    val maybeYear: EffectOption<String> = EffectOption.none(),
    val artwork: Artwork = emptyList(),
) {
    val artistText: String
        get() = artists.joinToString(", ") { it.name }
}

@Serializable
data class AlbumDetails(
    val album: AlbumSummary,
    val maybeDescription: EffectOption<String> = EffectOption.none(),
    val maybeLengthSummary: EffectOption<String> = EffectOption.none(),
    val tracks: List<Song>,
    val explicitVideoIds: List<String> = emptyList(),
    val maybeRadio: EffectOption<RadioStation> = EffectOption.none(),
)

@Serializable
data class ArtistDetails(
    val artist: ArtistSummary,
    val maybeDescription: EffectOption<String> = EffectOption.none(),
    val topSongs: List<Song> = emptyList(),
    val topSongPlays: Map<String, String> = emptyMap(),
    val maybeAllSongsPlaylistId: EffectOption<String> = EffectOption.none(),
    val albums: List<AlbumSummary> = emptyList(),
    val singles: List<AlbumSummary> = emptyList(),
    val relatedArtists: List<ArtistSummary> = emptyList(),
    val maybeRadio: EffectOption<RadioStation> = EffectOption.none(),
)

// PLAYLIST

@Serializable
data class PlaylistSummary(
    val id: String,
    val title: String,
    val maybeSubtitle: EffectOption<String> = EffectOption.none(),
    val artwork: Artwork = emptyList(),
)

@Serializable
data class PlaylistDetails(
    val playlist: PlaylistSummary,
    val maybeOwner: EffectOption<ArtistLink> = EffectOption.none(),
    val maybeDescription: EffectOption<String> = EffectOption.none(),
    val maybeLengthSummary: EffectOption<String> = EffectOption.none(),
    val tracks: List<Song>,
)

// SEARCH

@Serializable
@JsonClassDiscriminator("_tag")
sealed interface TopResult {
    @Serializable
    @SerialName("Artist")
    data class Artist(
        val artist: ArtistSummary,
        val topSongs: List<Song> = emptyList(),
    ) : TopResult

    @Serializable
    @SerialName("Album")
    data class Album(val album: AlbumSummary) : TopResult

    @Serializable
    @SerialName("Song")
    data class SongResult(val song: Song) : TopResult

    @Serializable
    @SerialName("Playlist")
    data class Playlist(val playlist: PlaylistSummary) : TopResult
}

// MOODS AND GENRES

@Serializable
data class MoodCategory(
    val params: String,
    val title: String,
    val maybeColor: EffectOption<String> = EffectOption.none(),
)

@Serializable
data class MoodGroup(
    val title: String,
    val categories: List<MoodCategory>,
)

@Serializable
data class PlaylistShelf(
    val title: String,
    val playlists: List<PlaylistSummary>,
)

@Serializable
data class MoodDetails(
    val title: String,
    val songs: List<Song> = emptyList(),
    val playlistShelves: List<PlaylistShelf> = emptyList(),
    val albums: List<AlbumSummary> = emptyList(),
)

// MY LIBRARY & PLAYLISTS

@Serializable
data class MyPlaylistSummary(
    val id: String,
    val title: String,
    val isLiked: Boolean,
    val songCount: Int,
    val totalSeconds: Double,
    val covers: List<Artwork> = emptyList(),
    val updatedAt: Long,
    val createdAt: Long,
    val maybePlayedAt: EffectOption<Long> = EffectOption.none(),
    val maybeDescription: EffectOption<String> = EffectOption.none(),
    val maybeCoverVideoId: EffectOption<String> = EffectOption.none(),
)

@Serializable
data class MyLibrary(
    val playlists: List<MyPlaylistSummary> = emptyList(),
    val likedVideoIds: List<String> = emptyList(),
    val albums: List<AlbumSummary> = emptyList(),
    val artists: List<ArtistSummary> = emptyList(),
    val albumPlayedAt: Map<String, Long> = emptyMap(),
    val artistPlayedAt: Map<String, Long> = emptyMap(),
)

@Serializable
data class LibrarySong(
    val song: Song,
    val addedAt: Long,
)

@Serializable
data class MyPlaylistDetails(
    val playlist: MyPlaylistSummary,
    val songs: List<Song>,
)

@Serializable
@JsonClassDiscriminator("_tag")
sealed interface PlaylistEdit {
    @Serializable
    @SerialName("Create")
    data class Create(val title: String, val songs: List<Song> = emptyList()) : PlaylistEdit

    @Serializable
    @SerialName("Rename")
    data class Rename(val playlistId: String, val title: String) : PlaylistEdit

    @Serializable
    @SerialName("Delete")
    data class Delete(val playlistId: String) : PlaylistEdit

    @Serializable
    @SerialName("AddSongs")
    data class AddSongs(val playlistId: String, val songs: List<Song>) : PlaylistEdit

    @Serializable
    @SerialName("RemoveSong")
    data class RemoveSong(val playlistId: String, val videoId: String) : PlaylistEdit

    @Serializable
    @SerialName("MoveSong")
    data class MoveSong(
        val playlistId: String,
        val videoId: String,
        val maybeBeforeVideoId: EffectOption<String> = EffectOption.none(),
    ) : PlaylistEdit

    @Serializable
    @SerialName("SetDescription")
    data class SetDescription(val playlistId: String, val description: String) : PlaylistEdit

    @Serializable
    @SerialName("SetCover")
    data class SetCover(
        val playlistId: String,
        val maybeVideoId: EffectOption<String> = EffectOption.none(),
    ) : PlaylistEdit

    @Serializable
    @SerialName("SetLiked")
    data class SetLiked(val song: Song, val isLiked: Boolean) : PlaylistEdit

    @Serializable
    @SerialName("SetAlbumSaved")
    data class SetAlbumSaved(val album: AlbumSummary, val isSaved: Boolean) : PlaylistEdit

    @Serializable
    @SerialName("SetArtistFollowed")
    data class SetArtistFollowed(val artist: ArtistSummary, val isFollowed: Boolean) : PlaylistEdit
}

@Serializable
data class PlaylistEditResult(
    val library: MyLibrary,
    val maybePlaylist: EffectOption<MyPlaylistDetails> = EffectOption.none(),
    val alreadyHeldVideoIds: List<String> = emptyList(),
)

// HOME

@Serializable
data class HomeFeed(
    val jumpBackIn: List<AlbumSummary> = emptyList(),
    val recentlyPlayed: List<Song> = emptyList(),
    val maybeLastPlayed: EffectOption<Song> = EffectOption.none(),
    val mixes: List<PlaylistSummary> = emptyList(),
)

// ACCOUNTS

@Serializable
enum class AccountRole {
    Admin,
    Member,
}

@Serializable
@JsonClassDiscriminator("_tag")
sealed interface Viewer {
    @Serializable
    @SerialName("SignedIn")
    data class SignedIn(
        val id: String,
        val username: String,
        val role: AccountRole,
        val isOwner: Boolean,
    ) : Viewer

    @Serializable
    @SerialName("Guest")
    data object Guest : Viewer
}

@Serializable
data class Person(
    val id: String,
    val username: String,
    val role: AccountRole,
    val isOwner: Boolean,
    val createdAt: Long,
    val lastActiveAt: Long? = null,
)

@Serializable
data class Invite(
    val id: String,
    val name: String,
    val role: AccountRole,
    val link: String? = null,
    val createdBy: String,
    val createdAt: Long,
    val expiresAt: Long,
)

@Serializable
data class People(
    val people: List<Person> = emptyList(),
    val invites: List<Invite> = emptyList(),
)

@Serializable
data class CreatedInvite(
    val invite: Invite,
    val people: People,
)
