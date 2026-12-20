package app.music.android.playback

import app.music.android.protocol.ClientMessage
import app.music.android.protocol.Device
import app.music.android.protocol.DeviceKind
import app.music.android.protocol.PlayingFrom
import app.music.android.protocol.QueueEntry
import app.music.android.protocol.QueueTrack
import app.music.android.protocol.RepeatMode
import app.music.android.protocol.SessionProtocol
import app.music.android.protocol.SessionState
import app.music.android.protocol.SleepTimer

const val PREFETCH_COUNT = 5
const val SEEK_TOLERANCE_SECONDS = 1.5
const val SKIP_SECONDS = 15.0
const val PROGRESS_INTERVAL_MS = 1_000L
const val RESTART_THRESHOLD_SECONDS = 3.0
const val TRUST_SOCKET_HIDDEN_MS = 2_000L

val SLEEP_TIMER_MINUTES = listOf(5, 15, 30, 45, 60)

enum class Connection {
    WaitingForIdentity,
    Connecting,
    Connected,
    Disconnected,
}

data class DeviceIdentity(
    val deviceId: String,
    val deviceName: String,
)

data class SessionSnapshot(
    val state: SessionState,
    val clockOffsetMs: Long,
)

data class LoadedEntry(
    val entryId: String,
    val seekSeq: Int,
    val isPlaying: Boolean,
    val isBuffering: Boolean,
    val isPlayingSetHere: Boolean,
)

/**
 * Tracks changes this phone made locally as the active player before the server
 * acknowledged them (`ack`). Mirrors `LocalChanges` in `apps/web/src/playback/domain.ts`.
 */
data class LocalChanges(
    val unsent: Int = 0,
    val untilAck: Int = 0,
    val ownJumps: Int = 0,
)

sealed interface QueueEdit {
    val seq: Int?

    data class Move(
        val entryId: String,
        val beforeEntryId: String?,
        override val seq: Int? = null,
    ) : QueueEdit

    data class ClearUpcoming(
        override val seq: Int? = null,
    ) : QueueEdit
}

sealed interface PhoneAudio {
    data object Unavailable : PhoneAudio
    data object Idle : PhoneAudio
    data class Loaded(val entry: LoadedEntry) : PhoneAudio
}

enum class PlayOrder(val shuffleValue: Boolean?) {
    KeepShuffle(null),
    InOrder(false),
    Shuffled(true),
}

enum class MediaKey {
    Play,
    Pause,
    NextTrack,
    PreviousTrack,
}

enum class DeviceStatus {
    Playing,
    Paused,
    Reconnecting,
    TurningOn,
    Ready,
    Closed,
    Off,
}

data class Output(
    val device: Device,
    val status: DeviceStatus,
)

sealed interface SleepCountdown {
    data class Remaining(val seconds: Int) : SleepCountdown
    data object EndOfSong : SleepCountdown
}

sealed interface PlaybackCommand {
    data class SendToSession(val message: ClientMessage) : PlaybackCommand
    data class SendLocalChange(val message: ClientMessage) : PlaybackCommand
    data class SendHandOver(val messages: List<ClientMessage>) : PlaybackCommand
    data class SendQueueMove(val message: ClientMessage.MoveEntry) : PlaybackCommand
    data object SendQueueClear : PlaybackCommand
    data class LoadPhoneAudio(
        val entryId: String,
        val videoId: String,
        val title: String,
        val artists: String,
        val album: String?,
        val artworkUrl: String?,
        val durationSeconds: Double?,
        val startSeconds: Double,
        val isPlaying: Boolean,
    ) : PlaybackCommand
    data class SetPhoneAudioPlaying(val isPlaying: Boolean) : PlaybackCommand
    data class SeekPhoneAudio(val seconds: Double) : PlaybackCommand
    data object StopPhoneAudio : PlaybackCommand
    data class PrefetchSongs(val videoIds: List<String>) : PlaybackCommand
    data class WaitBeforeHideNotice(val message: String) : PlaybackCommand
    data object WaitBeforeReconnect : PlaybackCommand
    data class ReconnectFreshSocket(val generation: Int) : PlaybackCommand
}

data class PlaybackModel(
    val identity: DeviceIdentity? = null,
    val connection: Connection = Connection.WaitingForIdentity,
    val socketGeneration: Int = 0,
    val hiddenAtMs: Long? = null,
    val session: SessionSnapshot? = null,
    val phoneAudio: PhoneAudio = PhoneAudio.Idle,
    val phoneAudioSeconds: Double = 0.0,
    val lastProgressAtMs: Long = 0L,
    val nowMs: Long = 0L,
    val notice: String? = null,
    val scrubSeconds: Double? = null,
    val localChanges: LocalChanges = LocalChanges(),
    val queueEdits: List<QueueEdit> = emptyList(),
    val isOfflineSession: Boolean = false,
) {
    val myDeviceId: String? get() = identity?.deviceId

    val isThisDevicePlaying: Boolean
        get() = session != null && myDeviceId != null && session.state.activeDeviceId == myDeviceId

    val isPlaying: Boolean
        get() = session?.state?.playing == true

    val loadedEntry: LoadedEntry?
        get() = (phoneAudio as? PhoneAudio.Loaded)?.entry

    val currentEntry: QueueEntry?
        get() = session?.state?.currentEntry()

    val upcomingEntries: List<QueueEntry>
        get() = session?.state?.upcomingEntries().orEmpty()

    val playbackOutput: Output?
        get() = session?.state?.playbackOutput(myDeviceId)

    val displayedPositionSeconds: Double
        get() = scrubSeconds ?: playbackPositionSeconds

    val playbackPositionSeconds: Double
        get() {
            val snap = session ?: return 0.0
            val loaded = loadedEntry
            return if (loaded != null && loaded.entryId == snap.state.currentEntryId) {
                phoneAudioSeconds
            } else {
                snap.sessionPosition(nowMs)
            }
        }

    val sleepCountdown: SleepCountdown?
        get() = session?.sleepCountdown(nowMs)
}

data class PlaybackTransition(
    val model: PlaybackModel,
    val commands: List<PlaybackCommand> = emptyList(),
)

// PURE HELPERS

fun SessionState.currentIndex(): Int {
    val id = currentEntryId ?: return -1
    return queue.indexOfFirst { it.entryId == id }
}

fun SessionState.currentEntry(): QueueEntry? {
    val id = currentEntryId ?: return null
    return queue.firstOrNull { it.entryId == id }
}

fun SessionState.upcomingEntries(): List<QueueEntry> {
    val idx = currentIndex()
    return if (idx < 0) queue else queue.drop(idx + 1)
}

fun SessionState.followingEntry(): QueueEntry? {
    val nextIdx = SessionProtocol.followingIndex(queue.size, currentIndex(), repeat) ?: return null
    return queue.getOrNull(nextIdx)
}

fun SessionState.skippedToEntry(): QueueEntry? {
    val nextIdx = SessionProtocol.skipIndex(queue.size, currentIndex(), repeat) ?: return null
    return queue.getOrNull(nextIdx)
}

fun SessionState.hasNextEntry(): Boolean = skippedToEntry() != null

fun RepeatMode.nextMode(): RepeatMode = when (this) {
    RepeatMode.Off -> RepeatMode.All
    RepeatMode.All -> RepeatMode.One
    RepeatMode.One -> RepeatMode.Off
}

fun SessionState.activeDevice(): Device? =
    activeDeviceId?.let { id -> devices.firstOrNull { it.id == id } }

fun SessionState.deviceStatus(device: Device): DeviceStatus {
    val isPlayer = activeDeviceId == device.id
    val hasSong = currentEntryId != null
    return when {
        device.waking -> DeviceStatus.TurningOn
        isPlayer && device.online && hasSong -> if (playing) DeviceStatus.Playing else DeviceStatus.Paused
        isPlayer && hasSong && playing -> DeviceStatus.Reconnecting
        device.online -> DeviceStatus.Ready
        device.poweredOn == false -> DeviceStatus.Off
        else -> DeviceStatus.Closed
    }
}

fun SessionState.playbackOutput(myDeviceId: String?): Output? {
    val active = activeDevice() ?: return null
    if (active.id == myDeviceId) return null
    val status = deviceStatus(active)
    return if (active.online || status == DeviceStatus.TurningOn || status == DeviceStatus.Reconnecting) {
        Output(active, status)
    } else {
        null
    }
}

fun deviceStatusText(device: Device, status: DeviceStatus): String = when (status) {
    DeviceStatus.Playing -> "Playing"
    DeviceStatus.Paused -> "Paused"
    DeviceStatus.Reconnecting -> "Reconnecting…"
    DeviceStatus.TurningOn -> if (device.kind == DeviceKind.Tv) "Turning on and opening Joshify…" else "Waking…"
    DeviceStatus.Ready -> if (device.kind == DeviceKind.Tv) "Joshify is open" else "Connected"
    DeviceStatus.Off -> "Off"
    DeviceStatus.Closed -> when {
        device.kind != DeviceKind.Tv -> "Not connected"
        device.poweredOn == true -> "On · Joshify isn't open"
        else -> "Joshify isn't open"
    }
}

fun Output.displayText(): String = when (status) {
    DeviceStatus.Paused -> "Paused on ${device.name}"
    DeviceStatus.Reconnecting -> "Reconnecting to ${device.name}…"
    DeviceStatus.TurningOn -> "Turning on ${device.name}…"
    else -> "Playing on ${device.name}"
}

fun SessionSnapshot.sessionPosition(nowMs: Long): Double =
    SessionProtocol.positionAt(state, nowMs + clockOffsetMs)

fun SessionSnapshot.sleepCountdown(nowMs: Long): SleepCountdown? {
    val timer = state.sleepTimer ?: return null
    return when (timer) {
        is SleepTimer.EndOfSong -> SleepCountdown.EndOfSong
        is SleepTimer.At -> {
            val remainingMs = timer.endsAt - (nowMs + clockOffsetMs)
            val secs = kotlin.math.ceil(remainingMs / 1000.0).toInt().coerceAtLeast(0)
            SleepCountdown.Remaining(secs)
        }
    }
}

fun countdownText(seconds: Int): String {
    val clamped = seconds.coerceAtLeast(0)
    val hours = clamped / 3600
    val minutes = (clamped % 3600) / 60
    val rest = (clamped % 60).toString().padStart(2, '0')
    return if (hours > 0) {
        "$hours:${minutes.toString().padStart(2, '0')}:$rest"
    } else {
        "$minutes:$rest"
    }
}

fun formatDuration(seconds: Double?): String {
    if (seconds == null || seconds.isNaN() || seconds < 0) return "--:--"
    val total = seconds.toInt()
    val hours = total / 3600
    val mins = (total % 3600) / 60
    val secs = (total % 60).toString().padStart(2, '0')
    return if (hours > 0) "$hours:${mins.toString().padStart(2, '0')}:$secs" else "$mins:$secs"
}

/** Mulberry32 deterministic shuffle matching `seededShuffle` in `apps/web/src/playback/domain.ts`. */
fun <T> seededShuffle(items: List<T>, seed: Long): List<T> {
    var state = seed.toInt().toUInt()
    fun next(): Double {
        state += 0x6d2b79f5u
        var mixed = state
        mixed = (mixed xor (mixed shr 15)) * (mixed or 1u)
        mixed = mixed xor (mixed + ((mixed xor (mixed shr 7)) * (mixed or 61u)))
        return (mixed xor (mixed shr 14)).toDouble() / 4294967296.0
    }
    val shuffled = items.toMutableList()
    for (index in shuffled.lastIndex downTo 1) {
        val other = (next() * (index + 1)).toInt()
        val tmp = shuffled[index]
        shuffled[index] = shuffled[other]
        shuffled[other] = tmp
    }
    return shuffled
}

fun offlineSessionState(
    previous: SessionState?,
    deviceId: String,
    tracks: List<QueueTrack>,
    startIndex: Int,
    shuffle: Boolean,
    playingFrom: PlayingFrom?,
    serverNow: Long,
): SessionState {
    val seekSeq = (previous?.seekSeq ?: 0) + 1
    val start = if (tracks.isEmpty()) 0 else startIndex.coerceIn(0, tracks.lastIndex)
    val ordered = if (shuffle && tracks.isNotEmpty()) {
        val rest = tracks.subList(0, start) + tracks.subList(start + 1, tracks.size)
        listOf(tracks[start]) + seededShuffle(rest, serverNow + seekSeq)
    } else {
        tracks
    }
    val queue = ordered.mapIndexed { index, track ->
        QueueEntry(
            entryId = "local-$seekSeq-$index",
            track = track,
            autoplay = false,
        )
    }
    val currentIndex = if (shuffle) 0 else start
    return SessionState(
        devices = previous?.devices.orEmpty(),
        activeDeviceId = deviceId,
        queue = queue,
        currentEntryId = queue.getOrNull(currentIndex)?.entryId,
        playing = queue.isNotEmpty(),
        positionSeconds = 0.0,
        positionAt = serverNow,
        seekSeq = seekSeq,
        autoplay = previous?.autoplay ?: false,
        repeat = previous?.repeat ?: RepeatMode.Off,
        shuffle = shuffle,
        sleepTimer = previous?.sleepTimer,
        playingFrom = playingFrom,
        soundCheck = previous?.soundCheck ?: true,
    )
}
