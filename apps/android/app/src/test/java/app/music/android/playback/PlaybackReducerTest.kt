package app.music.android.playback

import app.music.android.protocol.ArtistLink
import app.music.android.protocol.ClientMessage
import app.music.android.protocol.Device
import app.music.android.protocol.DeviceKind
import app.music.android.protocol.EffectOption
import app.music.android.protocol.LyricLine
import app.music.android.protocol.LyricWord
import app.music.android.protocol.PlayingFrom
import app.music.android.protocol.PlayingFromKind
import app.music.android.protocol.QueueEntry
import app.music.android.protocol.QueueTrack
import app.music.android.protocol.RepeatMode
import app.music.android.protocol.SessionState
import app.music.android.protocol.SleepTimer
import app.music.android.protocol.Song
import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

class PlaybackReducerTest {

    private val phoneId = "phone-1"
    private val tvId = "tv"

    private fun track(id: String, duration: Double = 200.0) = QueueTrack(
        videoId = "vid-$id",
        title = "Song $id",
        artists = "Artist $id",
        album = "Album $id",
        durationSeconds = duration,
        artworkUrl = "https://lh3.googleusercontent.com/$id",
    )

    private fun song(id: String, duration: Double = 200.0) = Song(
        videoId = "vid-$id",
        title = "Song $id",
        artists = listOf(ArtistLink(EffectOption.some("a-$id"), "Artist $id")),
        maybeDurationSeconds = EffectOption.some(duration),
    )

    private fun entry(id: String, autoplay: Boolean = false) = QueueEntry(
        entryId = id,
        track = track(id),
        autoplay = autoplay,
    )

    private fun state(
        activeDeviceId: String? = phoneId,
        queue: List<QueueEntry> = listOf(entry("e0"), entry("e1"), entry("e2")),
        currentEntryId: String? = "e0",
        playing: Boolean = true,
        positionSeconds: Double = 10.0,
        positionAt: Long = 10_000L,
        seekSeq: Int = 1,
        repeat: RepeatMode = RepeatMode.Off,
        shuffle: Boolean = false,
        sleepTimer: SleepTimer? = null,
    ) = SessionState(
        devices = listOf(
            Device(phoneId, "Pixel", DeviceKind.Web, online = true, waking = false),
            Device(tvId, "TV", DeviceKind.Tv, online = true, waking = false, poweredOn = true, volume = 0.5),
        ),
        activeDeviceId = activeDeviceId,
        queue = queue,
        currentEntryId = currentEntryId,
        playing = playing,
        positionSeconds = positionSeconds,
        positionAt = positionAt,
        seekSeq = seekSeq,
        autoplay = true,
        repeat = repeat,
        shuffle = shuffle,
        sleepTimer = sleepTimer,
    )

    private fun connectedModel(initialState: SessionState = state(), nowMs: Long = 10_000L): PlaybackModel {
        val m0 = PlaybackReducer.completeLoadDeviceIdentity(PlaybackModel(nowMs = nowMs), phoneId, "Pixel").model
        val m1 = PlaybackReducer.acquireSessionSocket(m0).model
        return PlaybackReducer.receiveSessionState(m1, initialState, serverNow = nowMs, ack = 1, receivedAtMs = nowMs).model
    }

    @Test
    fun loadsAudioWhenServerNamesPhoneAsActivePlayer() {
        val m0 = PlaybackReducer.completeLoadDeviceIdentity(PlaybackModel(), phoneId, "Pixel").model
        val m1 = PlaybackReducer.acquireSessionSocket(m0).model
        val result = PlaybackReducer.receiveSessionState(m1, state(), serverNow = 10_000L, ack = 1, receivedAtMs = 10_000L)

        val loadCmd = result.commands.filterIsInstance<PlaybackCommand.LoadPhoneAudio>().single()
        assertEquals("e0", loadCmd.entryId)
        assertEquals(10.0, loadCmd.startSeconds, 0.01)
        assertTrue(loadCmd.isPlaying)
        assertEquals("e0", result.model.loadedEntry?.entryId)
    }

    @Test
    fun stopsAudioWhenTransferMovesToTv() {
        val m = connectedModel()
        val result = PlaybackReducer.receiveSessionState(
            m,
            state(activeDeviceId = tvId),
            serverNow = 11_000L,
            ack = 1,
            receivedAtMs = 11_000L,
        )
        assertTrue(result.commands.any { it is PlaybackCommand.StopPhoneAudio })
        assertEquals(PhoneAudio.Idle, result.model.phoneAudio)
    }

    @Test
    fun localFirstPauseKeepsOwnStateOverStaleServerAck() {
        val m = connectedModel()
        val paused = PlaybackReducer.pressMediaKey(m, MediaKey.Pause)
        assertFalse(paused.model.isPlaying)
        assertTrue(paused.commands.any { it is PlaybackCommand.SetPhoneAudioPlaying && !it.isPlaying })
        val sentMsg = paused.commands.filterIsInstance<PlaybackCommand.SendLocalChange>().single().message
        assertTrue(sentMsg is ClientMessage.Pause && sentMsg.at != null)

        // Simulate message went out as seq=2
        val ackedSend = PlaybackReducer.completeSendLocalChange(paused.model, seq = 2).model

        // Stale server state with ack=1 still says playing=true: phone keeps paused!
        val stale = PlaybackReducer.receiveSessionState(
            ackedSend,
            state(playing = true, positionSeconds = 12.0),
            serverNow = 12_000L,
            ack = 1,
            receivedAtMs = 12_000L,
        )
        assertFalse(stale.model.isPlaying)
        assertFalse(stale.commands.any { it is PlaybackCommand.SetPhoneAudioPlaying })

        // Confirming server state with ack=2 agrees with paused
        val confirmed = PlaybackReducer.receiveSessionState(
            stale.model,
            state(playing = false, positionSeconds = 10.0),
            serverNow = 12_500L,
            ack = 2,
            receivedAtMs = 12_500L,
        )
        assertFalse(confirmed.model.isPlaying)
        assertFalse(confirmed.model.loadedEntry!!.isPlayingSetHere)
    }

    @Test
    fun localFirstNextTracksOwnJumpsWithoutReSeekingWhenAckArrives() {
        val m = connectedModel()
        val skipped = PlaybackReducer.skipToNext(m)
        assertEquals("e1", skipped.model.currentEntry?.entryId)
        assertEquals(1, skipped.model.localChanges.ownJumps)

        val afterSend = PlaybackReducer.completeSendLocalChange(skipped.model, seq = 2).model
        // Advance playback to 5s on e1 before server ack arrives
        val playing = PlaybackReducer.updatePhoneAudioTime(afterSend, "e1", 5.0, 15_000L).model

        // Server ack=2 arrives with seekSeq=2 (1 + ownJumps=1) anchored at 0s -> phone must NOT seek back to 0!
        val confirmed = PlaybackReducer.receiveSessionState(
            playing,
            state(currentEntryId = "e1", positionSeconds = 0.0, positionAt = 11_000L, seekSeq = 2),
            serverNow = 15_000L,
            ack = 2,
            receivedAtMs = 15_000L,
        )
        assertFalse(confirmed.commands.any { it is PlaybackCommand.SeekPhoneAudio })
        assertEquals(2, confirmed.model.loadedEntry?.seekSeq)
        assertEquals(0, confirmed.model.localChanges.ownJumps)
    }

    @Test
    fun trackEndAdvancesImmediatelyAndSendsAdvanced() {
        val m = connectedModel()
        val ended = PlaybackReducer.endPhoneAudio(m, "e0")
        assertEquals("e1", ended.model.currentEntry?.entryId)
        val cmd = ended.commands.filterIsInstance<PlaybackCommand.SendLocalChange>().single()
        assertEquals(ClientMessage.Advanced("e0"), cmd.message)
    }

    @Test
    fun sleepTimerAtPausesPhoneLocallyWhenTimeComes() {
        val m = connectedModel(
            state(sleepTimer = SleepTimer.At(endsAt = 15_000L)),
            nowMs = 10_000L,
        )
        val before = PlaybackReducer.tickClock(m, 14_999L)
        assertTrue(before.model.isPlaying)

        val atDue = PlaybackReducer.tickClock(before.model, 15_000L)
        assertFalse(atDue.model.isPlaying)
        assertNull(atDue.model.session?.state?.sleepTimer)
        assertTrue(atDue.commands.any { it is PlaybackCommand.SetPhoneAudioPlaying && !it.isPlaying })
    }

    @Test
    fun sleepTimerEndOfSongLoadsNextSongPaused() {
        val m = connectedModel(state(sleepTimer = SleepTimer.EndOfSong))
        val ended = PlaybackReducer.endPhoneAudio(m, "e0")
        assertEquals("e1", ended.model.currentEntry?.entryId)
        assertFalse(ended.model.isPlaying)
        assertNull(ended.model.session?.state?.sleepTimer)
        val cmd = ended.commands.filterIsInstance<PlaybackCommand.SendLocalChange>().single()
        assertEquals(ClientMessage.TrackEnded("e0"), cmd.message)
    }

    @Test
    fun previousRestartsAfterThresholdOrGoesBackBeforeIt() {
        val m = connectedModel(state(currentEntryId = "e1", positionSeconds = 1.0))
        val early = PlaybackReducer.skipToPrevious(m)
        assertEquals("e0", early.model.currentEntry?.entryId)

        val later = PlaybackReducer.updatePhoneAudioTime(m, "e1", 12.0, 20_000L).model
        val restarted = PlaybackReducer.skipToPrevious(later)
        assertEquals("e1", restarted.model.currentEntry?.entryId)
        assertEquals(0.0, restarted.model.phoneAudioSeconds, 0.01)
    }

    @Test
    fun optimisticQueueMoveAndClearSurviveStaleServerState() {
        val m = connectedModel(
            state(queue = listOf(entry("e0"), entry("e1"), entry("e2"), entry("e3", autoplay = true))),
        )
        val moved = PlaybackReducer.moveQueueEntry(m, "e2", "e1")
        assertEquals(listOf("e0", "e2", "e1", "e3"), moved.model.session!!.state.queue.map { it.entryId })
        val afterMoveSent = PlaybackReducer.completeSendQueueMove(moved.model, "e2", seq = 2).model

        // Stale server state (ack=1) still has old order -> optimistic move re-applied!
        val stale = PlaybackReducer.receiveSessionState(
            afterMoveSent,
            state(queue = listOf(entry("e0"), entry("e1"), entry("e2"), entry("e3", autoplay = true))),
            serverNow = 11_000L,
            ack = 1,
            receivedAtMs = 11_000L,
        )
        assertEquals(listOf("e0", "e2", "e1", "e3"), stale.model.session!!.state.queue.map { it.entryId })

        val cleared = PlaybackReducer.clearUpcoming(stale.model)
        assertEquals(listOf("e0", "e3"), cleared.model.session!!.state.queue.map { it.entryId })
    }

    @Test
    fun offlinePlayCreatesLocalSessionAndHandsOverOnReconnect() {
        val m0 = PlaybackReducer.completeLoadDeviceIdentity(PlaybackModel(nowMs = 5_000L), phoneId, "Pixel").model
        // Still Connecting -> server out of reach
        val offline = PlaybackReducer.playSongs(
            m0,
            songs = listOf(song("a"), song("b")),
            startIndex = 0,
            playingFrom = PlayingFrom(PlayingFromKind.Album, "My Album", "alb-1"),
            order = PlayOrder.InOrder,
        )
        assertTrue(offline.model.isOfflineSession)
        assertEquals(2, offline.model.session?.state?.queue?.size)
        assertTrue(offline.commands.any { it is PlaybackCommand.LoadPhoneAudio })

        // Reconnect hands the offline queue over atomically
        val reconnected = PlaybackReducer.acquireSessionSocket(offline.model)
        val handOver = reconnected.commands.filterIsInstance<PlaybackCommand.SendHandOver>().single()
        assertEquals(4, handOver.messages.size) // Hello, Transfer, PlayQueue, Seek
        assertTrue(handOver.messages[0] is ClientMessage.Hello)
        assertTrue(handOver.messages[1] is ClientMessage.Transfer)
        assertTrue(handOver.messages[2] is ClientMessage.PlayQueue)
        assertTrue(handOver.messages[3] is ClientMessage.Seek)
        assertEquals(4, reconnected.model.localChanges.untilAck)
    }

    @Test
    fun reconnectHelloCarriesPlayerReport() {
        val m = connectedModel()
        val advanced = PlaybackReducer.updatePhoneAudioTime(m, "e0", 42.5, 25_000L).model
        val lost = PlaybackReducer.loseSessionSocket(advanced).model
        val reconnected = PlaybackReducer.acquireSessionSocket(lost)
        val hello = reconnected.commands.filterIsInstance<PlaybackCommand.SendToSession>().single().message as ClientMessage.Hello
        val player = hello.player!!
        assertEquals("e0", player.entryId)
        assertEquals(42.5, player.positionSeconds, 0.01)
        assertTrue(player.playing)
    }

    @Test
    fun lyricsSyncMatchesLeadTimeBreaksAndWordHighlight() {
        val lines = listOf(
            LyricLine(
                startSeconds = 6.0,
                text = "Hello world",
                words = listOf(
                    LyricWord(6.0, "Hello "),
                    LyricWord(7.0, "world"),
                ),
            ),
            LyricLine(startSeconds = 10.0, text = ""),
            LyricLine(startSeconds = 16.0, text = "Second line"),
        )

        // At t=3.0 -> intro break is active (0..6s, 50%+ progress -> 2 lit dots)
        val introRows = LyricsSync.lyricRows(lines, 3.0)
        val intro = introRows.first() as LyricsSync.LyricRow.Break
        assertTrue(intro.isActive)
        assertEquals(2, intro.litDots)

        // At t=6.5 -> first line active, first word sung, second not yet
        val midRows = LyricsSync.lyricRows(lines, 6.5)
        val sung = midRows[1] as LyricsSync.LyricRow.Sung
        assertEquals(LyricsSync.LineState.Active, sung.state)
        assertTrue(sung.words[0].isSung)
        assertFalse(sung.words[1].isSung)
    }
}
