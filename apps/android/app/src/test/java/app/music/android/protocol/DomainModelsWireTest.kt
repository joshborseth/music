package app.music.android.protocol

import kotlinx.serialization.builtins.ListSerializer
import kotlinx.serialization.json.Json
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

/**
 * Verifies Kotlin domain models decode exact Effect RPC v4 JSON payloads
 * captured from the live Joshify server.
 */
class DomainModelsWireTest {

    private val json = Json {
        classDiscriminator = "_tag"
        ignoreUnknownKeys = true
        encodeDefaults = true
        explicitNulls = true
    }

    @Test
    fun decodesGuestAndSignedInViewer() {
        val guest = json.decodeFromString(Viewer.serializer(), """{"_tag":"Guest"}""")
        assertEquals(Viewer.Guest, guest)

        val signedIn = json.decodeFromString(
            Viewer.serializer(),
            """{"_tag":"SignedIn","id":"u1","username":"josh","role":"Admin","isOwner":true}""",
        ) as Viewer.SignedIn
        assertEquals("josh", signedIn.username)
        assertEquals(AccountRole.Admin, signedIn.role)
        assertTrue(signedIn.isOwner)
    }

    @Test
    fun decodesLiveSearchSongPayload() {
        val payload = """
            [
              {
                "videoId": "NOMa56y_Was",
                "title": "End of Line",
                "artists": [{"maybeId": {"_tag": "Some", "value": "UC123"}, "name": "Daft Punk"}],
                "maybeAlbum": {"_tag": "Some", "value": {"id": "MPREb_1", "name": "TRON: Legacy"}},
                "maybeDurationSeconds": {"_tag": "Some", "value": 157},
                "artwork": [
                  {"url": "https://yt3.googleusercontent.com/s=w60", "width": 60, "height": 60},
                  {"url": "https://yt3.googleusercontent.com/s=w544", "width": 544, "height": 544}
                ]
              }
            ]
        """.trimIndent()
        val songs = json.decodeFromString(ListSerializer(Song.serializer()), payload)
        assertEquals(1, songs.size)
        val song = songs.single()
        assertEquals("NOMa56y_Was", song.videoId)
        assertEquals("Daft Punk", song.artistText)
        assertEquals("UC123", song.artists.single().maybeId.value)
        assertEquals("TRON: Legacy", song.maybeAlbum.value?.name)
        assertEquals(157.0, song.maybeDurationSeconds.value!!, 0.01)
        assertEquals("https://yt3.googleusercontent.com/s=w544", song.artwork.bestUrl(544))
    }

    @Test
    fun decodesHomeFeedWithEffectOptions() {
        val payload = """
            {
              "jumpBackIn": [
                {
                  "id": "MPREb_bLVlpgaJMYS",
                  "title": "black british music",
                  "artists": [{"maybeId": {"_tag": "None"}, "name": "Jim Legxacy"}],
                  "maybeKind": {"_tag": "None"},
                  "maybeYear": {"_tag": "Some", "value": "2025"},
                  "artwork": []
                }
              ],
              "recentlyPlayed": [],
              "maybeLastPlayed": {"_tag": "None"},
              "mixes": []
            }
        """.trimIndent()
        val feed = json.decodeFromString(HomeFeed.serializer(), payload)
        assertEquals(1, feed.jumpBackIn.size)
        assertNull(feed.jumpBackIn.single().artists.single().maybeId.value)
        assertEquals("2025", feed.jumpBackIn.single().maybeYear.value)
        assertNull(feed.maybeLastPlayed.value)
    }

    @Test
    fun encodesPlaylistEditWithOptionAndTag() {
        val edit: PlaylistEdit = PlaylistEdit.SetCover(playlistId = "p1", maybeVideoId = EffectOption.none())
        val encoded = json.encodeToString(PlaylistEdit.serializer(), edit)
        assertTrue(encoded.contains(""""_tag":"SetCover""""))
        assertTrue(encoded.contains(""""maybeVideoId":{"_tag":"None"}"""))
    }
}
