package app.music.android.playback

import app.music.android.protocol.ClientMessage
import app.music.android.protocol.DeviceKind
import app.music.android.protocol.Placement
import app.music.android.protocol.PlayerReport
import app.music.android.protocol.PlayingFrom
import app.music.android.protocol.PlayingFromKind
import app.music.android.protocol.QueueEntry
import app.music.android.protocol.RepeatMode
import app.music.android.protocol.SessionProtocol
import app.music.android.protocol.SessionState
import app.music.android.protocol.SleepTimer
import app.music.android.protocol.SleepTimerChoice
import app.music.android.protocol.Song
import app.music.android.protocol.StoppedAt
import kotlin.math.abs

/**
 * Pure local-first playback state machine ported faithfully from
 * `apps/web/src/playback/update.ts`.
 */
object PlaybackReducer {

    private fun isServerJump(message: ClientMessage): Boolean = when (message) {
        is ClientMessage.Seek,
        is ClientMessage.Next,
        is ClientMessage.Previous,
        is ClientMessage.SkipTo,
        is ClientMessage.TrackEnded,
        -> true
        else -> false
    }

    private fun send(message: ClientMessage) = PlaybackCommand.SendToSession(message)

    private fun sendLocalChange(
        model: PlaybackModel,
        message: ClientMessage,
    ): Pair<PlaybackModel, PlaybackCommand.SendLocalChange> {
        val nextChanges = model.localChanges.copy(
            unsent = model.localChanges.unsent + 1,
            ownJumps = if (isServerJump(message)) model.localChanges.ownJumps + 1 else model.localChanges.ownJumps,
        )
        return model.copy(localChanges = nextChanges) to PlaybackCommand.SendLocalChange(message)
    }

    private fun showNotice(model: PlaybackModel, message: String): PlaybackTransition =
        PlaybackTransition(
            model = model.copy(notice = message),
            commands = listOf(PlaybackCommand.WaitBeforeHideNotice(message)),
        )

    private fun prefetchFrom(state: SessionState, entry: QueueEntry): PlaybackCommand.PrefetchSongs =
        PlaybackCommand.PrefetchSongs(
            videoIds = buildList {
                add(entry.track.videoId)
                state.upcomingEntries().take(PREFETCH_COUNT).forEach { add(it.track.videoId) }
            },
        )

    private fun loadEntry(
        model: PlaybackModel,
        state: SessionState,
        entry: QueueEntry,
        seekSeq: Int,
        startSeconds: Double,
        isPlayingSetHere: Boolean,
    ): PlaybackTransition = PlaybackTransition(
        model = model.copy(
            phoneAudio = PhoneAudio.Loaded(
                LoadedEntry(
                    entryId = entry.entryId,
                    seekSeq = seekSeq,
                    isPlaying = state.playing,
                    isBuffering = state.playing,
                    isPlayingSetHere = isPlayingSetHere,
                ),
            ),
            phoneAudioSeconds = startSeconds,
        ),
        commands = listOf(
            PlaybackCommand.LoadPhoneAudio(
                entryId = entry.entryId,
                videoId = entry.track.videoId,
                title = entry.track.title,
                artists = entry.track.artists,
                album = entry.track.album,
                artworkUrl = entry.track.artworkUrl,
                durationSeconds = entry.track.durationSeconds,
                startSeconds = startSeconds,
                isPlaying = state.playing,
            ),
            prefetchFrom(state, entry),
        ),
    )

    private data class PlayingHere(
        val snapshot: SessionSnapshot,
        val loaded: LoadedEntry,
        val index: Int,
    )

    private fun playingHere(model: PlaybackModel): PlayingHere? {
        val snap = model.session ?: return null
        if (!model.isThisDevicePlaying) return null
        val loaded = model.loadedEntry ?: return null
        if (loaded.entryId != snap.state.currentEntryId) return null
        val idx = snap.state.queue.indexOfFirst { it.entryId == loaded.entryId }
        if (idx < 0) return null
        return PlayingHere(snap, loaded, idx)
    }

    private fun moveHere(
        model: PlaybackModel,
        here: PlayingHere,
        entry: QueueEntry,
        message: ClientMessage,
        isPlaying: Boolean = here.snapshot.state.playing,
    ): PlaybackTransition {
        val nextState = here.snapshot.state.copy(
            currentEntryId = entry.entryId,
            playing = isPlaying,
            positionSeconds = 0.0,
            positionAt = model.nowMs + here.snapshot.clockOffsetMs,
        )
        val (sentModel, sentCmd) = sendLocalChange(model, message)
        val moved = loadEntry(
            model = sentModel.copy(
                session = here.snapshot.copy(state = nextState),
                scrubSeconds = null,
            ),
            state = nextState,
            entry = entry,
            seekSeq = here.loaded.seekSeq,
            startSeconds = 0.0,
            isPlayingSetHere = here.loaded.isPlayingSetHere || isPlaying != here.snapshot.state.playing,
        )
        return PlaybackTransition(moved.model, moved.commands + sentCmd)
    }

    private fun reconcilePhoneAudio(model: PlaybackModel): PlaybackTransition {
        if (model.phoneAudio is PhoneAudio.Unavailable) return PlaybackTransition(model)
        val loaded = model.loadedEntry
        val snap = model.session
        val entry = if (snap != null && model.isThisDevicePlaying) snap.state.currentEntry() else null

        if (snap == null || entry == null) {
            return if (loaded != null) {
                PlaybackTransition(
                    model = model.copy(phoneAudio = PhoneAudio.Idle),
                    commands = listOf(PlaybackCommand.StopPhoneAudio),
                )
            } else {
                PlaybackTransition(model)
            }
        }

        val state = snap.state
        val target = snap.sessionPosition(model.nowMs)
        val prefetch = prefetchFrom(state, entry)

        if (loaded == null || loaded.entryId != entry.entryId) {
            return loadEntry(
                model = model,
                state = state,
                entry = entry,
                seekSeq = state.seekSeq,
                startSeconds = target,
                isPlayingSetHere = false,
            )
        }

        val isNewSeek = loaded.seekSeq != state.seekSeq
        val isPlayingChanged = loaded.isPlaying != state.playing
        if (!isNewSeek && !isPlayingChanged) {
            return PlaybackTransition(model, listOf(prefetch))
        }
        val needsJump = isNewSeek && abs(model.phoneAudioSeconds - target) > SEEK_TOLERANCE_SECONDS
        val commands = buildList {
            if (needsJump) add(PlaybackCommand.SeekPhoneAudio(target))
            if (isPlayingChanged) add(PlaybackCommand.SetPhoneAudioPlaying(state.playing))
            add(prefetch)
        }
        return PlaybackTransition(
            model = model.copy(
                phoneAudio = PhoneAudio.Loaded(
                    loaded.copy(seekSeq = state.seekSeq, isPlaying = state.playing),
                ),
                phoneAudioSeconds = if (needsJump) target else model.phoneAudioSeconds,
            ),
            commands = commands,
        )
    }

    // SESSION LIFECYCLE

    fun completeLoadDeviceIdentity(
        model: PlaybackModel,
        deviceId: String,
        deviceName: String,
    ): PlaybackTransition = PlaybackTransition(
        model = model.copy(
            identity = DeviceIdentity(deviceId, deviceName),
            connection = Connection.Connecting,
        ),
    )

    private fun playerReport(model: PlaybackModel): PlayerReport? {
        if (!model.isThisDevicePlaying) return null
        val loaded = model.loadedEntry ?: return null
        return PlayerReport(
            entryId = loaded.entryId,
            positionSeconds = model.phoneAudioSeconds,
            playing = loaded.isPlaying,
            playingSetHere = loaded.isPlayingSetHere,
            seekSeq = loaded.seekSeq,
        )
    }

    private fun offlineHandOver(model: PlaybackModel, deviceId: String): List<ClientMessage>? {
        val here = playingHere(model) ?: return null
        if (!here.loaded.isPlaying) return null
        return listOf(
            ClientMessage.Transfer(deviceId),
            ClientMessage.PlayQueue(
                tracks = here.snapshot.state.queue.map { it.track },
                startIndex = here.index,
                playingFrom = here.snapshot.state.playingFrom,
                shuffle = false,
            ),
            ClientMessage.Seek(positionSeconds = model.phoneAudioSeconds),
        )
    }

    fun acquireSessionSocket(model: PlaybackModel): PlaybackTransition {
        val identity = model.identity ?: return PlaybackTransition(model)
        val connected = model.copy(
            connection = Connection.Connected,
            localChanges = model.localChanges.copy(untilAck = 0, ownJumps = 0),
            queueEdits = emptyList(),
        )
        val handOver = if (model.isOfflineSession) offlineHandOver(model, identity.deviceId) else null
        return if (handOver == null) {
            PlaybackTransition(
                model = connected.copy(isOfflineSession = false),
                commands = listOf(
                    send(
                        ClientMessage.Hello(
                            deviceId = identity.deviceId,
                            name = identity.deviceName,
                            kind = DeviceKind.Web,
                            player = if (model.isOfflineSession) null else playerReport(model),
                        ),
                    ),
                ),
            )
        } else {
            val allMessages = listOf(
                ClientMessage.Hello(
                    deviceId = identity.deviceId,
                    name = identity.deviceName,
                    kind = DeviceKind.Web,
                    player = null,
                ),
            ) + handOver
            PlaybackTransition(
                model = connected.copy(
                    localChanges = connected.localChanges.copy(untilAck = handOver.size + 1),
                ),
                commands = listOf(PlaybackCommand.SendHandOver(allMessages)),
            )
        }
    }

    fun loseSessionSocket(model: PlaybackModel): PlaybackTransition = PlaybackTransition(
        model = model.copy(connection = Connection.Disconnected),
        commands = listOf(PlaybackCommand.WaitBeforeReconnect),
    )

    fun closeSessionSocket(model: PlaybackModel): PlaybackTransition =
        if (model.connection == Connection.Connected) loseSessionSocket(model) else PlaybackTransition(model)

    fun completeWaitBeforeReconnect(model: PlaybackModel): PlaybackTransition =
        if (model.connection == Connection.Disconnected) {
            PlaybackTransition(model.copy(connection = Connection.Connecting))
        } else {
            PlaybackTransition(model)
        }

    fun hideApp(model: PlaybackModel, atMs: Long): PlaybackTransition =
        PlaybackTransition(model.copy(hiddenAtMs = atMs))

    fun returnToApp(model: PlaybackModel, atMs: Long): PlaybackTransition {
        val hiddenForMs = model.hiddenAtMs?.let { maxOf(0L, atMs - it) } ?: 0L
        val shown = model.copy(hiddenAtMs = null, nowMs = atMs)
        val wasAsleep = hiddenForMs >= TRUST_SOCKET_HIDDEN_MS
        val isPlayingHere = model.isThisDevicePlaying && model.isPlaying

        return when (model.connection) {
            Connection.WaitingForIdentity, Connection.Connecting -> PlaybackTransition(shown)
            Connection.Disconnected -> PlaybackTransition(
                model = shown.copy(connection = Connection.Connecting),
                commands = listOf(PlaybackCommand.ReconnectFreshSocket(shown.socketGeneration)),
            )
            Connection.Connected -> if (wasAsleep && !isPlayingHere) {
                val nextGen = shown.socketGeneration + 1
                PlaybackTransition(
                    model = shown.copy(connection = Connection.Connecting, socketGeneration = nextGen),
                    commands = listOf(PlaybackCommand.ReconnectFreshSocket(nextGen)),
                )
            } else {
                PlaybackTransition(shown)
            }
        }
    }

    private data class KeptLocal(
        val state: SessionState,
        val phoneAudio: PhoneAudio,
        val localChanges: LocalChanges,
    )

    private fun keepLocalChanges(
        model: PlaybackModel,
        state: SessionState,
        serverNow: Long,
        ack: Int,
    ): KeptLocal {
        val local = model.localChanges
        val isServerBehind = local.unsent > 0 || ack < local.untilAck
        if (model.isOfflineSession && isServerBehind) {
            val keptState = model.session?.state?.copy(devices = state.devices) ?: state
            return KeptLocal(keptState, model.phoneAudio, local)
        }
        val isStillPlayer = model.myDeviceId != null && state.activeDeviceId == model.myDeviceId
        val loaded = model.loadedEntry ?: return KeptLocal(state, model.phoneAudio, local)

        if (isServerBehind && isStillPlayer) {
            val isEntryKept = state.queue.any { it.entryId == loaded.entryId }
            val withPlaying = state.copy(playing = model.isPlaying)
            val keptState = if (isEntryKept) {
                withPlaying.copy(
                    currentEntryId = loaded.entryId,
                    positionSeconds = model.phoneAudioSeconds,
                    positionAt = serverNow,
                    seekSeq = loaded.seekSeq,
                )
            } else {
                withPlaying
            }
            return KeptLocal(keptState, model.phoneAudio, local)
        }

        val isOnlyOwnJumps =
            state.currentEntryId == loaded.entryId &&
                state.seekSeq == loaded.seekSeq + local.ownJumps
        val updatedAudio = PhoneAudio.Loaded(
            loaded.copy(
                seekSeq = if (isOnlyOwnJumps) state.seekSeq else loaded.seekSeq,
                isPlayingSetHere = false,
            ),
        )
        return KeptLocal(state, updatedAudio, local.copy(ownJumps = 0))
    }

    fun completeSendLocalChange(model: PlaybackModel, seq: Int?): PlaybackTransition =
        PlaybackTransition(
            model.copy(
                localChanges = model.localChanges.copy(
                    unsent = maxOf(0, model.localChanges.unsent - 1),
                    untilAck = if (seq != null) maxOf(model.localChanges.untilAck, seq) else model.localChanges.untilAck,
                ),
            ),
        )

    private fun applyQueueEdit(state: SessionState, edit: QueueEdit): SessionState? {
        val nextQueue = when (edit) {
            is QueueEdit.Move -> SessionProtocol.moveEntry(
                state.queue,
                state.currentEntryId,
                edit.entryId,
                edit.beforeEntryId,
            )
            is QueueEdit.ClearUpcoming -> SessionProtocol.clearUpcoming(
                state.queue,
                state.currentEntryId,
            )
        } ?: return null
        return state.copy(queue = nextQueue)
    }

    private fun applyQueueEdits(state: SessionState, edits: List<QueueEdit>): SessionState =
        edits.fold(state) { acc, edit -> applyQueueEdit(acc, edit) ?: acc }

    fun receiveSessionState(
        model: PlaybackModel,
        state: SessionState,
        serverNow: Long,
        ack: Int,
        receivedAtMs: Long,
    ): PlaybackTransition {
        val kept = keepLocalChanges(model, state, serverNow, ack)
        val isStillOffline = model.isOfflineSession &&
            (model.localChanges.unsent > 0 || ack < model.localChanges.untilAck)
        val remainingEdits = model.queueEdits.filter { edit ->
            val seq = edit.seq
            seq == null || seq > ack
        }
        return reconcilePhoneAudio(
            model.copy(
                session = SessionSnapshot(
                    state = applyQueueEdits(kept.state, remainingEdits),
                    clockOffsetMs = serverNow - receivedAtMs,
                ),
                phoneAudio = kept.phoneAudio,
                localChanges = kept.localChanges,
                queueEdits = remainingEdits,
                isOfflineSession = isStillOffline,
                nowMs = receivedAtMs,
            ),
        )
    }

    // QUEUE EDITS

    private fun editQueue(
        model: PlaybackModel,
        edit: QueueEdit,
        command: PlaybackCommand,
    ): PlaybackTransition {
        val snap = model.session ?: return PlaybackTransition(model)
        val editedState = applyQueueEdit(snap.state, edit) ?: return PlaybackTransition(model)
        return PlaybackTransition(
            model = model.copy(
                session = snap.copy(state = editedState),
                queueEdits = model.queueEdits + edit,
            ),
            commands = listOf(command),
        )
    }

    fun moveQueueEntry(
        model: PlaybackModel,
        entryId: String,
        beforeEntryId: String?,
    ): PlaybackTransition = editQueue(
        model = model,
        edit = QueueEdit.Move(entryId = entryId, beforeEntryId = beforeEntryId, seq = null),
        command = PlaybackCommand.SendQueueMove(ClientMessage.MoveEntry(entryId, beforeEntryId)),
    )

    fun clearUpcoming(model: PlaybackModel): PlaybackTransition = editQueue(
        model = model,
        edit = QueueEdit.ClearUpcoming(seq = null),
        command = PlaybackCommand.SendQueueClear,
    )

    private fun completeSendQueueEdit(
        model: PlaybackModel,
        predicate: (QueueEdit) -> Boolean,
        seq: Int?,
    ): PlaybackTransition {
        val idx = model.queueEdits.indexOfFirst { predicate(it) && it.seq == null }
        if (idx < 0) return PlaybackTransition(model)
        val nextEdits = if (seq == null) {
            model.queueEdits.filterIndexed { i, _ -> i != idx }
        } else {
            model.queueEdits.mapIndexed { i, edit ->
                if (i != idx) edit else when (edit) {
                    is QueueEdit.Move -> edit.copy(seq = seq)
                    is QueueEdit.ClearUpcoming -> edit.copy(seq = seq)
                }
            }
        }
        return PlaybackTransition(model.copy(queueEdits = nextEdits))
    }

    fun completeSendQueueMove(model: PlaybackModel, entryId: String, seq: Int?): PlaybackTransition =
        completeSendQueueEdit(model, { it is QueueEdit.Move && it.entryId == entryId }, seq)

    fun completeSendQueueClear(model: PlaybackModel, seq: Int?): PlaybackTransition =
        completeSendQueueEdit(model, { it is QueueEdit.ClearUpcoming }, seq)

    fun receiveNotice(model: PlaybackModel, message: String): PlaybackTransition =
        showNotice(model, message)

    fun dismissNotice(model: PlaybackModel, message: String? = null): PlaybackTransition =
        if (message == null || model.notice == message) {
            PlaybackTransition(model.copy(notice = null))
        } else {
            PlaybackTransition(model)
        }

    // PHONE AUDIO EVENTS

    private fun loadedIfCurrent(model: PlaybackModel, entryId: String): LoadedEntry? =
        model.loadedEntry?.takeIf { it.entryId == entryId }

    fun updatePhoneAudioTime(
        model: PlaybackModel,
        entryId: String,
        seconds: Double,
        atMs: Long,
    ): PlaybackTransition {
        val loaded = loadedIfCurrent(model, entryId) ?: return PlaybackTransition(model)
        val baseModel = model.copy(phoneAudioSeconds = seconds, nowMs = atMs)
        val commands = mutableListOf<PlaybackCommand>()
        var nextModel = baseModel
        if (atMs - model.lastProgressAtMs >= PROGRESS_INTERVAL_MS && model.isThisDevicePlaying) {
            nextModel = baseModel.copy(lastProgressAtMs = atMs)
            commands += send(
                ClientMessage.Progress(
                    entryId = loaded.entryId,
                    positionSeconds = seconds,
                    playing = model.isPlaying,
                ),
            )
        }
        val sleepResult = stopForSleepTimer(nextModel)
        return PlaybackTransition(sleepResult.model, commands + sleepResult.commands)
    }

    fun changePhoneAudioBuffering(
        model: PlaybackModel,
        entryId: String,
        isBuffering: Boolean,
    ): PlaybackTransition {
        val loaded = loadedIfCurrent(model, entryId) ?: return PlaybackTransition(model)
        return PlaybackTransition(
            model.copy(phoneAudio = PhoneAudio.Loaded(loaded.copy(isBuffering = isBuffering))),
        )
    }

    private fun withOptimisticSession(
        model: PlaybackModel,
        transform: (SessionState, SessionSnapshot) -> SessionState,
    ): PlaybackModel {
        val snap = model.session ?: return model
        return model.copy(session = snap.copy(state = transform(snap.state, snap)))
    }

    private fun withoutSleepTimer(model: PlaybackModel): PlaybackModel =
        withOptimisticSession(model) { state, _ -> state.copy(sleepTimer = null) }

    private fun isSleepTimeDue(model: PlaybackModel): Boolean {
        val snap = model.session ?: return false
        val timer = snap.state.sleepTimer as? SleepTimer.At ?: return false
        return model.nowMs + snap.clockOffsetMs >= timer.endsAt
    }

    fun stopForSleepTimer(model: PlaybackModel): PlaybackTransition {
        if (!isSleepTimeDue(model)) return PlaybackTransition(model)
        val isPlayingHere = playingHere(model) != null && model.loadedEntry?.isPlaying == true
        if (!isPlayingHere) return PlaybackTransition(model)
        val paused = setPlaying(model, false)
        return PlaybackTransition(withoutSleepTimer(paused.model), paused.commands)
    }

    fun tickClock(model: PlaybackModel, nowMs: Long): PlaybackTransition =
        stopForSleepTimer(model.copy(nowMs = nowMs))

    fun setSleepTimer(model: PlaybackModel, timer: SleepTimerChoice?): PlaybackTransition =
        PlaybackTransition(model, listOf(send(ClientMessage.SetSleepTimer(timer))))

    fun endPhoneAudio(model: PlaybackModel, entryId: String): PlaybackTransition {
        if (loadedIfCurrent(model, entryId) == null) return PlaybackTransition(model)
        val here = playingHere(model)
        val next = here?.snapshot?.state?.followingEntry()
        if (model.session?.state?.let(SessionProtocol::stopsAfterSong) == true) {
            val stopped = if (here != null && next != null) {
                moveHere(model, here, next, ClientMessage.TrackEnded(entryId), isPlaying = false)
            } else {
                stopAtQueueEnd(model, entryId)
            }
            return PlaybackTransition(withoutSleepTimer(stopped.model), stopped.commands)
        }
        return if (here != null && next != null) {
            moveHere(model, here, next, ClientMessage.Advanced(entryId))
        } else {
            stopAtQueueEnd(model, entryId)
        }
    }

    private fun stopAtQueueEnd(model: PlaybackModel, entryId: String): PlaybackTransition {
        val (sentModel, sentCmd) = sendLocalChange(model, ClientMessage.TrackEnded(entryId))
        val updatedSession = withOptimisticSession(sentModel) { state, snap ->
            state.copy(
                playing = false,
                positionSeconds = 0.0,
                positionAt = model.nowMs + snap.clockOffsetMs,
            )
        }
        val nextAudio = when (val audio = updatedSession.phoneAudio) {
            is PhoneAudio.Loaded -> PhoneAudio.Loaded(
                audio.entry.copy(isPlaying = false, isBuffering = false, isPlayingSetHere = true),
            )
            else -> audio
        }
        return PlaybackTransition(
            model = updatedSession.copy(phoneAudio = nextAudio, phoneAudioSeconds = 0.0),
            commands = listOf(
                PlaybackCommand.SetPhoneAudioPlaying(false),
                PlaybackCommand.SeekPhoneAudio(0.0),
                sentCmd,
            ),
        )
    }

    fun failPhoneAudio(model: PlaybackModel, entryId: String, error: String): PlaybackTransition {
        if (loadedIfCurrent(model, entryId) == null) return PlaybackTransition(model)
        if (model.isOfflineSession) {
            val here = playingHere(model)
            val nextIdx = here?.let {
                SessionProtocol.followingIndex(it.snapshot.state.queue.size, it.index, RepeatMode.Off)
            }
            val next = nextIdx?.let { here.snapshot.state.queue.getOrNull(it) }
            return if (here != null && next != null) {
                moveHere(model, here, next, ClientMessage.Advanced(entryId))
            } else {
                stopAtQueueEnd(model, entryId)
            }
        }
        return PlaybackTransition(
            model = model.copy(phoneAudio = PhoneAudio.Idle),
            commands = listOf(send(ClientMessage.TrackFailed(entryId, error))),
        )
    }

    fun followPhoneAudio(
        model: PlaybackModel,
        entryId: String,
        isNowPlaying: Boolean,
    ): PlaybackTransition {
        val loaded = loadedIfCurrent(model, entryId) ?: return PlaybackTransition(model)
        val followed = withPlayingSession(model, isNowPlaying).copy(
            phoneAudio = PhoneAudio.Loaded(loaded.copy(isPlaying = isNowPlaying, isPlayingSetHere = true)),
        )
        if (!model.isThisDevicePlaying) return PlaybackTransition(followed)
        val (sentModel, sentCmd) = sendLocalChange(followed, playingMessage(model, isNowPlaying))
        return PlaybackTransition(sentModel, listOf(sentCmd))
    }

    // CONTROLS

    private fun withPlayingSession(model: PlaybackModel, nextIsPlaying: Boolean): PlaybackModel =
        withOptimisticSession(model) { state, snap ->
            state.copy(
                playing = nextIsPlaying,
                positionSeconds = model.playbackPositionSeconds,
                positionAt = model.nowMs + snap.clockOffsetMs,
            )
        }

    private fun playingMessage(model: PlaybackModel, nextIsPlaying: Boolean): ClientMessage {
        if (nextIsPlaying) return ClientMessage.Resume
        val here = playingHere(model) ?: return ClientMessage.Pause(at = null)
        return ClientMessage.Pause(
            at = StoppedAt(
                entryId = here.loaded.entryId,
                positionSeconds = model.phoneAudioSeconds,
                seekSeq = here.loaded.seekSeq,
            ),
        )
    }

    fun setPlaying(model: PlaybackModel, nextIsPlaying: Boolean): PlaybackTransition {
        val optimistic = withPlayingSession(model, nextIsPlaying)
        val message = playingMessage(model, nextIsPlaying)
        val loaded = model.loadedEntry
            ?: return PlaybackTransition(optimistic, listOf(send(message)))
        val (sentModel, sentCmd) = sendLocalChange(optimistic, message)
        return PlaybackTransition(
            model = sentModel.copy(
                phoneAudio = PhoneAudio.Loaded(loaded.copy(isPlaying = nextIsPlaying, isPlayingSetHere = true)),
            ),
            commands = listOf(
                PlaybackCommand.SetPhoneAudioPlaying(nextIsPlaying),
                sentCmd,
            ),
        )
    }

    fun togglePlayback(model: PlaybackModel): PlaybackTransition =
        setPlaying(model, !model.isPlaying)

    fun seekTo(model: PlaybackModel, seconds: Double): PlaybackTransition {
        val entry = model.currentEntry ?: return PlaybackTransition(model)
        val duration = entry.track.durationSeconds ?: Double.POSITIVE_INFINITY
        val upper = maxOf(0.0, duration - 1.0)
        val target = seconds.coerceIn(0.0, upper)
        val optimistic = withOptimisticSession(model) { state, snap ->
            state.copy(
                positionSeconds = target,
                positionAt = model.nowMs + snap.clockOffsetMs,
            )
        }.copy(phoneAudioSeconds = target, scrubSeconds = null)
        val seekMsg = ClientMessage.Seek(target)
        if (model.loadedEntry == null) {
            return PlaybackTransition(optimistic, listOf(send(seekMsg)))
        }
        val (sentModel, sentCmd) = sendLocalChange(optimistic, seekMsg)
        return PlaybackTransition(
            model = sentModel,
            commands = listOf(PlaybackCommand.SeekPhoneAudio(target), sentCmd),
        )
    }

    fun skipBy(model: PlaybackModel, deltaSeconds: Double): PlaybackTransition {
        if (model.session == null) return PlaybackTransition(model)
        return seekTo(model, model.displayedPositionSeconds + deltaSeconds)
    }

    fun scrub(model: PlaybackModel, seconds: Double): PlaybackTransition =
        PlaybackTransition(model.copy(scrubSeconds = seconds))

    fun cancelScrub(model: PlaybackModel): PlaybackTransition =
        PlaybackTransition(model.copy(scrubSeconds = null))

    fun skipToNext(model: PlaybackModel): PlaybackTransition {
        val here = playingHere(model)
        val next = here?.snapshot?.state?.skippedToEntry()
        return if (here != null && next != null) {
            moveHere(model, here, next, ClientMessage.Next)
        } else {
            PlaybackTransition(model, listOf(send(ClientMessage.Next)))
        }
    }

    fun skipToPrevious(model: PlaybackModel): PlaybackTransition {
        val here = playingHere(model)
            ?: return PlaybackTransition(model, listOf(send(ClientMessage.Previous)))
        val state = here.snapshot.state
        val previous = if (here.index == 0 && state.repeat != RepeatMode.Off) {
            state.queue.lastOrNull()
        } else {
            state.queue.getOrNull(here.index - 1)
        }
        val position = if (state.playing) {
            model.phoneAudioSeconds
        } else {
            here.snapshot.sessionPosition(model.nowMs)
        }
        if (position > RESTART_THRESHOLD_SECONDS || previous == null) {
            return seekTo(model, 0.0)
        }
        val message: ClientMessage = if (state.playing) {
            ClientMessage.SkipTo(previous.entryId)
        } else {
            ClientMessage.Previous
        }
        return moveHere(model, here, previous, message)
    }

    fun clickQueueEntry(model: PlaybackModel, entryId: String): PlaybackTransition {
        val here = playingHere(model)
        val target = here?.snapshot?.state?.queue?.firstOrNull { it.entryId == entryId }
        return if (here != null && target != null) {
            moveHere(model, here, target, ClientMessage.SkipTo(entryId), isPlaying = true)
        } else {
            PlaybackTransition(model, listOf(send(ClientMessage.SkipTo(entryId))))
        }
    }

    fun pressMediaKey(model: PlaybackModel, key: MediaKey): PlaybackTransition = when (key) {
        MediaKey.Play -> setPlaying(model, true)
        MediaKey.Pause -> setPlaying(model, false)
        MediaKey.NextTrack -> skipToNext(model)
        MediaKey.PreviousTrack -> skipToPrevious(model)
    }

    private fun isServerOutOfReach(model: PlaybackModel): Boolean =
        (model.connection == Connection.Connecting || model.connection == Connection.Disconnected) &&
            model.phoneAudio !is PhoneAudio.Unavailable

    fun playSongs(
        model: PlaybackModel,
        songs: List<Song>,
        startIndex: Int,
        playingFrom: PlayingFrom? = null,
        order: PlayOrder = PlayOrder.KeepShuffle,
    ): PlaybackTransition {
        if (songs.isEmpty()) return PlaybackTransition(model)
        val shuffle = order.shuffleValue
        if (isServerOutOfReach(model)) {
            val deviceId = model.myDeviceId ?: return PlaybackTransition(model)
            val clockOffset = model.session?.clockOffsetMs ?: 0L
            val prevState = model.session?.state
            val state = offlineSessionState(
                previous = prevState,
                deviceId = deviceId,
                tracks = songs.map { it.toQueueTrack() },
                startIndex = startIndex,
                shuffle = shuffle ?: (prevState?.shuffle ?: false),
                playingFrom = playingFrom,
                serverNow = model.nowMs + clockOffset,
            )
            return reconcilePhoneAudio(
                model.copy(
                    session = SessionSnapshot(state, clockOffset),
                    isOfflineSession = true,
                    scrubSeconds = null,
                ),
            )
        }
        val nextModel = if (shuffle == null) {
            model
        } else {
            withOptimisticSession(model) { state, _ -> state.copy(shuffle = shuffle) }
        }
        return PlaybackTransition(
            model = nextModel,
            commands = listOf(
                send(
                    ClientMessage.PlayQueue(
                        tracks = songs.map { it.toQueueTrack() },
                        startIndex = startIndex,
                        playingFrom = playingFrom,
                        shuffle = shuffle,
                    ),
                ),
            ),
        )
    }

    fun startRadio(model: PlaybackModel, song: Song): PlaybackTransition {
        val play = playSongs(
            model = model,
            songs = listOf(song),
            startIndex = 0,
            playingFrom = PlayingFrom(
                kind = PlayingFromKind.Radio,
                title = song.title,
                id = SessionProtocol.songRadioPlaylistId(song.videoId),
            ),
            order = PlayOrder.InOrder,
        )
        return if (model.session?.state?.autoplay == false) {
            PlaybackTransition(play.model, play.commands + send(ClientMessage.SetAutoplay(true)))
        } else {
            play
        }
    }

    fun playStationRadio(
        model: PlaybackModel,
        songs: List<Song>,
        playingFrom: PlayingFrom,
    ): PlaybackTransition {
        val play = playSongs(model, songs, 0, playingFrom, PlayOrder.InOrder)
        return if (model.session?.state?.autoplay == false) {
            PlaybackTransition(play.model, play.commands + send(ClientMessage.SetAutoplay(true)))
        } else {
            play
        }
    }

    fun enqueueSongs(
        model: PlaybackModel,
        songs: List<Song>,
        placement: Placement,
    ): PlaybackTransition {
        if (songs.isEmpty()) return PlaybackTransition(model)
        val notice = showNotice(
            model,
            if (placement == Placement.Next) "Playing next" else "Added to queue",
        )
        return PlaybackTransition(
            model = notice.model,
            commands = listOf(send(ClientMessage.Enqueue(songs.map { it.toQueueTrack() }, placement))) + notice.commands,
        )
    }

    fun removeEntry(model: PlaybackModel, entryId: String): PlaybackTransition =
        PlaybackTransition(model, listOf(send(ClientMessage.RemoveEntry(entryId))))

    fun transferToDevice(model: PlaybackModel, deviceId: String): PlaybackTransition =
        PlaybackTransition(model, listOf(send(ClientMessage.Transfer(deviceId))))

    fun wakeDevice(model: PlaybackModel, deviceId: String): PlaybackTransition =
        PlaybackTransition(model, listOf(send(ClientMessage.Wake(deviceId))))

    fun setDeviceVolume(model: PlaybackModel, deviceId: String, level: Double): PlaybackTransition =
        PlaybackTransition(model, listOf(send(ClientMessage.SetDeviceVolume(deviceId, level.coerceIn(0.0, 1.0)))))

    fun setAutoplay(model: PlaybackModel, enabled: Boolean): PlaybackTransition =
        PlaybackTransition(model, listOf(send(ClientMessage.SetAutoplay(enabled))))

    fun setRepeat(model: PlaybackModel, mode: RepeatMode): PlaybackTransition =
        PlaybackTransition(model, listOf(send(ClientMessage.SetRepeat(mode))))

    fun setShuffle(model: PlaybackModel, enabled: Boolean): PlaybackTransition =
        if (model.session?.state?.shuffle == enabled) {
            PlaybackTransition(model)
        } else {
            PlaybackTransition(model, listOf(send(ClientMessage.SetShuffle(enabled))))
        }

    fun setSoundCheck(model: PlaybackModel, enabled: Boolean): PlaybackTransition =
        PlaybackTransition(model, listOf(send(ClientMessage.SetSoundCheck(enabled))))
}
