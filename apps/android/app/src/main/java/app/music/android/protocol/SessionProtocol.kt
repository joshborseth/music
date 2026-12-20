@file:OptIn(ExperimentalSerializationApi::class)

package app.music.android.protocol

import java.net.URLEncoder
import java.nio.charset.StandardCharsets
import kotlinx.serialization.ExperimentalSerializationApi
import kotlinx.serialization.SerialName
import kotlinx.serialization.Serializable
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonClassDiscriminator

/**
 * Exact Kotlin mirror of `packages/shared/src/session.ts`: the WebSocket playback
 * session protocol spoken at `/session` by the server, web app, TV app, and Android app.
 */
object SessionProtocol {
    const val SESSION_PATH = "/session"
    const val RESYNC_REPORT_PATH = "/session/resync"
    const val MAX_SLEEP_MINUTES = 24 * 60

    val json: Json = Json {
        classDiscriminator = "_tag"
        ignoreUnknownKeys = true
        encodeDefaults = true
        explicitNulls = true
    }

    fun encodeClientMessage(message: ClientMessage): String =
        json.encodeToString(ClientMessage.serializer(), message)

    fun decodeClientMessage(text: String): ClientMessage =
        json.decodeFromString(ClientMessage.serializer(), text)

    fun encodeServerMessage(message: ServerMessage): String =
        json.encodeToString(ServerMessage.serializer(), message)

    fun decodeServerMessage(text: String): ServerMessage =
        json.decodeFromString(ServerMessage.serializer(), text)

    fun songRadioPlaylistId(videoId: String): String = "RDAMVM$videoId"

    fun isRadioPlaylistId(playlistId: String): Boolean = playlistId.startsWith("RD")

    fun audioPath(videoId: String): String =
        "/audio/${URLEncoder.encode(videoId, StandardCharsets.UTF_8.name()).replace("+", "%20")}"

    /** The position a session is at right now, by the server's clock. */
    fun positionAt(state: SessionState, serverNow: Long): Double =
        if (state.playing) {
            state.positionSeconds + maxOf(0L, serverNow - state.positionAt) / 1000.0
        } else {
            state.positionSeconds
        }

    /**
     * The queue index that plays after [index] when that song ends by itself,
     * in a queue of [length]. Null at the end of the queue with repeat off.
     */
    fun followingIndex(length: Int, index: Int, repeat: RepeatMode): Int? {
        if (index < 0 || index >= length) return null
        if (repeat == RepeatMode.One) return index
        if (index + 1 < length) return index + 1
        return if (repeat == RepeatMode.All) 0 else null
    }

    /**
     * The sleep timer stops the music when the song playing ends, so nothing
     * follows it without a gap: the player lets it end (`TrackEnded`).
     */
    fun stopsAfterSong(state: SessionState): Boolean = state.sleepTimer is SleepTimer.EndOfSong

    /**
     * The queue index Next goes to from [index]. Next always moves on, even
     * with repeat one, and starts over after the last song unless repeat is off.
     */
    fun skipIndex(length: Int, index: Int, repeat: RepeatMode): Int? =
        followingIndex(length, index, if (repeat == RepeatMode.One) RepeatMode.All else repeat)

    /**
     * The queue after `MoveEntry`, or null when the move changes nothing or can't be made.
     * Matches `moveEntry` in `packages/shared/src/session.ts`.
     */
    fun moveEntry(
        queue: List<QueueEntry>,
        currentEntryId: String?,
        entryId: String,
        beforeEntryId: String?,
    ): List<QueueEntry>? {
        fun indexIn(entries: List<QueueEntry>, id: String?): Int =
            if (id == null) -1 else entries.indexOfFirst { it.entryId == id }

        val after = indexIn(queue, currentEntryId) + 1
        val from = indexIn(queue, entryId)
        val moving = queue.getOrNull(from)
        if (from < after || moving == null) return null

        val rest = queue.filter { it.entryId != entryId }
        val firstAutoplay = rest.withIndex().indexOfFirst { (idx, entry) -> idx >= after && entry.autoplay }
        val autoplayStart = if (firstAutoplay == -1) rest.size else firstAutoplay
        val lowest = if (moving.autoplay) autoplayStart else after
        val highest = if (moving.autoplay) rest.size else autoplayStart
        val before = indexIn(rest, beforeEntryId)
        if (beforeEntryId != null && before == -1) return null

        val rawTarget = if (beforeEntryId == null) highest else before
        val to = rawTarget.coerceIn(lowest, highest)
        if (to == from) return null

        return buildList(queue.size) {
            addAll(rest.subList(0, to))
            add(moving)
            addAll(rest.subList(to, rest.size))
        }
    }

    /**
     * The queue after `ClearUpcoming`, or null when there is nothing to clear.
     * Matches `clearUpcoming` in `packages/shared/src/session.ts`.
     */
    fun clearUpcoming(
        queue: List<QueueEntry>,
        currentEntryId: String?,
    ): List<QueueEntry>? {
        val after = (if (currentEntryId == null) -1 else queue.indexOfFirst { it.entryId == currentEntryId }) + 1
        val kept = queue.filterIndexed { index, entry -> index < after || entry.autoplay }
        return if (kept.size == queue.size) null else kept
    }
}

@Serializable
data class QueueTrack(
    val videoId: String,
    val title: String,
    val artists: String,
    val album: String? = null,
    val durationSeconds: Double? = null,
    val artworkUrl: String? = null,
)

@Serializable
data class QueueEntry(
    val entryId: String,
    val track: QueueTrack,
    val autoplay: Boolean,
)

@Serializable
enum class DeviceKind {
    Web,
    Tv,
}

@Serializable
data class Device(
    val id: String,
    val name: String,
    val kind: DeviceKind,
    val online: Boolean,
    val waking: Boolean,
    val poweredOn: Boolean? = null,
    val volume: Double? = null,
)

@Serializable
enum class RepeatMode {
    Off,
    All,
    One,
}

@Serializable
@JsonClassDiscriminator("_tag")
sealed interface SleepTimer {
    @Serializable
    @SerialName("At")
    data class At(val endsAt: Long) : SleepTimer

    @Serializable
    @SerialName("EndOfSong")
    data object EndOfSong : SleepTimer
}

@Serializable
enum class PlayingFromKind {
    Album,
    Playlist,
    MyPlaylist,
    Artist,
    Mix,
    Radio,
    Search,
}

@Serializable
data class PlayingFrom(
    val kind: PlayingFromKind,
    val title: String,
    val id: String,
)

@Serializable
data class SessionState(
    val devices: List<Device>,
    val activeDeviceId: String? = null,
    val queue: List<QueueEntry>,
    val currentEntryId: String? = null,
    val playing: Boolean,
    val positionSeconds: Double,
    val positionAt: Long,
    val seekSeq: Int,
    val autoplay: Boolean,
    val repeat: RepeatMode,
    val shuffle: Boolean,
    val sleepTimer: SleepTimer? = null,
    val playingFrom: PlayingFrom? = null,
    val soundCheck: Boolean = true,
)

@Serializable
data class PlayerReport(
    val entryId: String,
    val positionSeconds: Double,
    val playing: Boolean,
    val playingSetHere: Boolean,
    val seekSeq: Int,
)

@Serializable
enum class Placement {
    Next,
    Last,
}

@Serializable
data class StoppedAt(
    val entryId: String,
    val positionSeconds: Double,
    val seekSeq: Int,
)

@Serializable
@JsonClassDiscriminator("_tag")
sealed interface SleepTimerChoice {
    @Serializable
    @SerialName("Minutes")
    data class Minutes(val minutes: Int) : SleepTimerChoice

    @Serializable
    @SerialName("EndOfSong")
    data object EndOfSong : SleepTimerChoice
}

@Serializable
@JsonClassDiscriminator("_tag")
sealed interface ClientMessage {
    @Serializable
    @SerialName("Hello")
    data class Hello(
        val deviceId: String,
        val name: String,
        val kind: DeviceKind,
        val player: PlayerReport? = null,
    ) : ClientMessage

    @Serializable
    @SerialName("PlayQueue")
    data class PlayQueue(
        val tracks: List<QueueTrack>,
        val startIndex: Int,
        val playingFrom: PlayingFrom? = null,
        val shuffle: Boolean? = null,
    ) : ClientMessage

    @Serializable
    @SerialName("Enqueue")
    data class Enqueue(
        val tracks: List<QueueTrack>,
        val placement: Placement,
    ) : ClientMessage

    @Serializable
    @SerialName("RemoveEntry")
    data class RemoveEntry(val entryId: String) : ClientMessage

    @Serializable
    @SerialName("MoveEntry")
    data class MoveEntry(
        val entryId: String,
        val beforeEntryId: String? = null,
    ) : ClientMessage

    @Serializable
    @SerialName("ClearUpcoming")
    data object ClearUpcoming : ClientMessage

    @Serializable
    @SerialName("Resume")
    data object Resume : ClientMessage

    @Serializable
    @SerialName("Pause")
    data class Pause(val at: StoppedAt? = null) : ClientMessage

    @Serializable
    @SerialName("Seek")
    data class Seek(val positionSeconds: Double) : ClientMessage

    @Serializable
    @SerialName("SkipTo")
    data class SkipTo(val entryId: String) : ClientMessage

    @Serializable
    @SerialName("Next")
    data object Next : ClientMessage

    @Serializable
    @SerialName("Previous")
    data object Previous : ClientMessage

    @Serializable
    @SerialName("SetAutoplay")
    data class SetAutoplay(val enabled: Boolean) : ClientMessage

    @Serializable
    @SerialName("SetRepeat")
    data class SetRepeat(val mode: RepeatMode) : ClientMessage

    @Serializable
    @SerialName("SetShuffle")
    data class SetShuffle(val enabled: Boolean) : ClientMessage

    @Serializable
    @SerialName("SetSoundCheck")
    data class SetSoundCheck(val enabled: Boolean) : ClientMessage

    @Serializable
    @SerialName("SetSleepTimer")
    data class SetSleepTimer(val timer: SleepTimerChoice? = null) : ClientMessage

    @Serializable
    @SerialName("Transfer")
    data class Transfer(val deviceId: String) : ClientMessage

    @Serializable
    @SerialName("Wake")
    data class Wake(val deviceId: String) : ClientMessage

    @Serializable
    @SerialName("Progress")
    data class Progress(
        val entryId: String,
        val positionSeconds: Double,
        val playing: Boolean,
    ) : ClientMessage

    @Serializable
    @SerialName("Advanced")
    data class Advanced(val fromEntryId: String) : ClientMessage

    @Serializable
    @SerialName("TrackEnded")
    data class TrackEnded(val entryId: String) : ClientMessage

    @Serializable
    @SerialName("TrackFailed")
    data class TrackFailed(
        val entryId: String,
        val message: String,
    ) : ClientMessage

    @Serializable
    @SerialName("Volume")
    data class Volume(val level: Double? = null) : ClientMessage

    @Serializable
    @SerialName("SetDeviceVolume")
    data class SetDeviceVolume(
        val deviceId: String,
        val level: Double,
    ) : ClientMessage
}

@Serializable
@JsonClassDiscriminator("_tag")
sealed interface ServerMessage {
    @Serializable
    @SerialName("State")
    data class State(
        val state: SessionState,
        val serverNow: Long,
        val utcOffsetMinutes: Int,
        val ack: Int,
    ) : ServerMessage

    @Serializable
    @SerialName("Notice")
    data class Notice(val message: String) : ServerMessage

    @Serializable
    @SerialName("SetVolume")
    data class SetVolume(val level: Double) : ServerMessage
}

@Serializable
data class ResyncReport(
    val hiddenForMs: Long,
    val socketMs: Long? = null,
    val stateMs: Long,
    val host: String,
)
