package app.music.android.protocol

import java.io.File
import kotlinx.serialization.Serializable
import kotlinx.serialization.json.Json
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class SessionProtocolTest {

    private fun fixturesDir(): File {
        val candidates = listOf(
            File("../../../fixtures/session"),
            File("../../fixtures/session"),
            File("../fixtures/session"),
            File("fixtures/session"),
        )
        return candidates.first { it.isDirectory }
    }

    @Test
    fun decodesAllSharedSessionFixtures() {
        val dir = fixturesDir()
        val files = dir.listFiles { file -> file.extension == "json" }?.sortedBy { it.name }.orEmpty()
        assertTrue("Expected shared session fixtures in ${dir.absolutePath}", files.size >= 25)

        for (file in files) {
            val raw = file.readText()
            when {
                file.name.startsWith("client-") -> {
                    val decoded = SessionProtocol.decodeClientMessage(raw)
                    val reencoded = SessionProtocol.encodeClientMessage(decoded)
                    val roundTripped = SessionProtocol.decodeClientMessage(reencoded)
                    assertEquals("Round-trip mismatch for ${file.name}", decoded, roundTripped)
                }
                file.name.startsWith("server-") -> {
                    val decoded = SessionProtocol.decodeServerMessage(raw)
                    val reencoded = SessionProtocol.encodeServerMessage(decoded)
                    val roundTripped = SessionProtocol.decodeServerMessage(reencoded)
                    assertEquals("Round-trip mismatch for ${file.name}", decoded, roundTripped)
                }
            }
        }
    }

    @Test
    fun followingIndexAndSkipIndexMatchSharedRules() {
        assertEquals(1, SessionProtocol.followingIndex(3, 0, RepeatMode.Off))
        assertNull(SessionProtocol.followingIndex(3, 2, RepeatMode.Off))
        assertEquals(0, SessionProtocol.followingIndex(3, 2, RepeatMode.All))
        assertEquals(1, SessionProtocol.followingIndex(3, 1, RepeatMode.One))

        assertEquals(2, SessionProtocol.skipIndex(3, 1, RepeatMode.One))
        assertEquals(0, SessionProtocol.skipIndex(3, 2, RepeatMode.One))
        assertNull(SessionProtocol.skipIndex(3, 2, RepeatMode.Off))
    }

    @Test
    fun moveEntryRespectsCurrentAndAutoplayBoundary() {
        fun entry(id: String, autoplay: Boolean = false) = QueueEntry(
            entryId = id,
            track = QueueTrack(videoId = "v-$id", title = id, artists = "A"),
            autoplay = autoplay,
        )

        val queue = listOf(
            entry("e0"),
            entry("e1"),
            entry("e2"),
            entry("e3", autoplay = true),
            entry("e4", autoplay = true),
        )

        // Cannot move current entry
        assertNull(SessionProtocol.moveEntry(queue, "e0", "e0", "e2"))

        // Move user song e2 before e1
        val movedUser = SessionProtocol.moveEntry(queue, "e0", "e2", "e1")!!
        assertEquals(listOf("e0", "e2", "e1", "e3", "e4"), movedUser.map { it.entryId })

        // User song cannot cross into autoplay section (clamps to end of user section)
        val clampedUser = SessionProtocol.moveEntry(queue, "e0", "e1", "e4")!!
        assertEquals(listOf("e0", "e2", "e1", "e3", "e4"), clampedUser.map { it.entryId })

        // Autoplay song cannot cross ahead of user songs (clamps to start of autoplay section)
        val clampedAuto = SessionProtocol.moveEntry(queue, "e0", "e4", "e1")!!
        assertEquals(listOf("e0", "e1", "e2", "e4", "e3"), clampedAuto.map { it.entryId })
    }

    @Test
    fun clearUpcomingDropsUserQueuedSongsAndKeepsAutoplay() {
        fun entry(id: String, autoplay: Boolean = false) = QueueEntry(
            entryId = id,
            track = QueueTrack(videoId = "v-$id", title = id, artists = "A"),
            autoplay = autoplay,
        )

        val queue = listOf(
            entry("e0"),
            entry("e1"),
            entry("e2"),
            entry("e3", autoplay = true),
        )
        val cleared = SessionProtocol.clearUpcoming(queue, "e0")!!
        assertEquals(listOf("e0", "e3"), cleared.map { it.entryId })
        assertNull(SessionProtocol.clearUpcoming(cleared, "e0"))
    }

    @Serializable
    private data class OptionSample(
        val text: EffectOption<String> = EffectOption.none(),
    )

    @Test
    fun effectOptionSerializerHandlesNoneAndSome() {
        val json = Json { ignoreUnknownKeys = true; encodeDefaults = true }
        val none = json.decodeFromString(OptionSample.serializer(), """{"text":{"_tag":"None"}}""")
        assertNull(none.text.value)
        val some = json.decodeFromString(OptionSample.serializer(), """{"text":{"_tag":"Some","value":"hello"}}""")
        assertEquals("hello", some.text.value)
        assertEquals("""{"text":{"_tag":"None"}}""", json.encodeToString(OptionSample.serializer(), OptionSample(EffectOption.none())))
        assertEquals("""{"text":{"_tag":"Some","value":"world"}}""", json.encodeToString(OptionSample.serializer(), OptionSample(EffectOption.some("world"))))
    }
}
