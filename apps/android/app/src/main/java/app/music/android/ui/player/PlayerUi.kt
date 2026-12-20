package app.music.android.ui.player

import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.slideInVertically
import androidx.compose.animation.slideOutVertically
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.detectHorizontalDragGestures
import androidx.compose.foundation.gestures.detectVerticalDragGestures
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.rounded.QueueMusic
import androidx.compose.material.icons.rounded.ArrowDownward
import androidx.compose.material.icons.rounded.ArrowUpward
import androidx.compose.material.icons.rounded.Bedtime
import androidx.compose.material.icons.rounded.Cast
import androidx.compose.material.icons.rounded.Close
import androidx.compose.material.icons.rounded.Favorite
import androidx.compose.material.icons.rounded.FavoriteBorder
import androidx.compose.material.icons.rounded.KeyboardArrowDown
import androidx.compose.material.icons.rounded.Lyrics
import androidx.compose.material.icons.rounded.MoreHoriz
import androidx.compose.material.icons.rounded.Pause
import androidx.compose.material.icons.rounded.PlayArrow
import androidx.compose.material.icons.rounded.Repeat
import androidx.compose.material.icons.rounded.RepeatOne
import androidx.compose.material.icons.rounded.Shuffle
import androidx.compose.material.icons.rounded.SkipNext
import androidx.compose.material.icons.rounded.SkipPrevious
import androidx.compose.material.icons.rounded.Speaker
import androidx.compose.material.icons.rounded.Tv
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Slider
import androidx.compose.material3.SliderDefaults
import androidx.compose.material3.Surface
import androidx.compose.material3.Switch
import androidx.compose.material3.SwitchDefaults
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.collectAsState
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.text.SpanStyle
import androidx.compose.ui.text.buildAnnotatedString
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.text.withStyle
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import app.music.android.controller.AppContainer
import app.music.android.playback.LyricsSync
import app.music.android.playback.PlaybackModel
import app.music.android.playback.SleepCountdown
import app.music.android.playback.countdownText
import app.music.android.playback.displayText
import app.music.android.playback.formatDuration
import app.music.android.playback.hasNextEntry
import app.music.android.playback.nextMode
import app.music.android.protocol.DeviceKind
import app.music.android.protocol.PlayingFrom
import app.music.android.protocol.RepeatMode
import app.music.android.protocol.Song
import app.music.android.protocol.SongDetails
import app.music.android.protocol.toSong
import app.music.android.ui.components.CoverArt
import app.music.android.ui.theme.JoshifyColors
import app.music.android.ui.theme.parseHexColor

enum class PlayerPanel {
    Artwork,
    Lyrics,
    Queue,
}

@Composable
fun MiniPlayerBar(
    container: AppContainer,
    model: PlaybackModel,
    onOpenFullPlayer: () -> Unit,
    modifier: Modifier = Modifier,
) {
    val entry = model.currentEntry ?: return
    val track = entry.track
    val duration = track.durationSeconds ?: 0.0
    val progress = if (duration > 0.0) {
        (model.displayedPositionSeconds / duration).toFloat().coerceIn(0f, 1f)
    } else {
        0f
    }
    val output = model.playbackOutput
    val isBuffering = model.loadedEntry?.isBuffering == true && model.isPlaying

    Surface(
        color = JoshifyColors.SurfaceElevated,
        shape = RoundedCornerShape(16.dp),
        shadowElevation = 8.dp,
        modifier = modifier
            .fillMaxWidth()
            .padding(horizontal = 10.dp, vertical = 6.dp)
            .clickable(onClick = onOpenFullPlayer),
    ) {
        Column {
            Row(
                modifier = Modifier
                    .fillMaxWidth()
                    .padding(start = 10.dp, end = 6.dp, top = 8.dp, bottom = 8.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                CoverArt(
                    url = track.artworkUrl,
                    imageLoader = container.imageLoader,
                    modifier = Modifier.size(44.dp),
                    shape = RoundedCornerShape(9.dp),
                )
                Spacer(Modifier.width(11.dp))
                Column(modifier = Modifier.weight(1f)) {
                    Text(
                        text = track.title,
                        style = MaterialTheme.typography.bodyMedium.copy(fontWeight = FontWeight.SemiBold),
                        color = JoshifyColors.TextPrimary,
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                    )
                    if (output != null) {
                        Row(
                            verticalAlignment = Alignment.CenterVertically,
                            horizontalArrangement = Arrangement.spacedBy(4.dp),
                        ) {
                            Icon(
                                imageVector = if (output.device.kind == DeviceKind.Tv) Icons.Rounded.Tv else Icons.Rounded.Speaker,
                                contentDescription = null,
                                tint = JoshifyColors.Primary,
                                modifier = Modifier.size(13.dp),
                            )
                            Text(
                                text = output.displayText(),
                                style = MaterialTheme.typography.labelMedium,
                                color = JoshifyColors.Primary,
                                maxLines = 1,
                                overflow = TextOverflow.Ellipsis,
                            )
                        }
                    } else {
                        Text(
                            text = track.artists,
                            style = MaterialTheme.typography.labelMedium,
                            color = JoshifyColors.TextSecondary,
                            maxLines = 1,
                            overflow = TextOverflow.Ellipsis,
                        )
                    }
                }

                IconButton(onClick = { container.playbackController.togglePlayback() }) {
                    if (isBuffering) {
                        CircularProgressIndicator(
                            color = JoshifyColors.Primary,
                            strokeWidth = 2.dp,
                            modifier = Modifier.size(22.dp),
                        )
                    } else {
                        Icon(
                            imageVector = if (model.isPlaying) Icons.Rounded.Pause else Icons.Rounded.PlayArrow,
                            contentDescription = if (model.isPlaying) "Pause" else "Play",
                            tint = JoshifyColors.TextPrimary,
                            modifier = Modifier.size(28.dp),
                        )
                    }
                }
                IconButton(
                    onClick = { container.playbackController.skipToNext() },
                    enabled = model.session?.state?.hasNextEntry() == true,
                ) {
                    Icon(
                        imageVector = Icons.Rounded.SkipNext,
                        contentDescription = "Next",
                        tint = if (model.session?.state?.hasNextEntry() == true) {
                            JoshifyColors.TextPrimary
                        } else {
                            JoshifyColors.TextMuted
                        },
                    )
                }
            }

            LinearProgressIndicator(
                progress = { progress },
                color = JoshifyColors.Primary,
                trackColor = Color.White.copy(alpha = 0.08f),
                modifier = Modifier
                    .fillMaxWidth()
                    .height(2.5.dp),
            )
        }
    }
}

@Composable
fun FullPlayerOverlay(
    visible: Boolean,
    container: AppContainer,
    model: PlaybackModel,
    onDismiss: () -> Unit,
    onOpenDevices: () -> Unit,
    onOpenSleepTimer: () -> Unit,
    onOpenSongActions: (Song) -> Unit,
    onOpenPlayingFrom: (PlayingFrom) -> Unit,
) {
    AnimatedVisibility(
        visible = visible && model.currentEntry != null,
        enter = slideInVertically(initialOffsetY = { it }),
        exit = slideOutVertically(targetOffsetY = { it }),
    ) {
        val entry = model.currentEntry ?: return@AnimatedVisibility
        val track = entry.track
        val state = model.session?.state ?: return@AnimatedVisibility
        val libraryState by container.libraryState.collectAsState()
        val isLiked = track.videoId in libraryState.library.likedVideoIds

        var panel by remember { mutableStateOf(PlayerPanel.Artwork) }
        var backdropColor by remember { mutableStateOf(Color(0xFF141B26)) }
        var songDetails by remember(track.videoId) { mutableStateOf<SongDetails?>(null) }

        LaunchedEffect(track.artworkUrl) {
            val url = track.artworkUrl
            if (url.isNullOrBlank()) {
                backdropColor = Color(0xFF141B26)
            } else {
                runCatching { container.rpcClient.getArtworkBackdrop(url) }
                    .onSuccess { hex -> backdropColor = parseHexColor(hex) ?: Color(0xFF141B26) }
            }
        }

        LaunchedEffect(track.videoId, panel) {
            if (panel == PlayerPanel.Lyrics && songDetails == null) {
                runCatching { container.rpcClient.getSong(track.videoId) }
                    .onSuccess { songDetails = it }
            }
        }

        var verticalDrag by remember { mutableFloatStateOf(0f) }

        Box(
            modifier = Modifier
                .fillMaxSize()
                .background(
                    Brush.verticalGradient(
                        colors = listOf(
                            backdropColor,
                            backdropColor.copy(alpha = 0.65f),
                            JoshifyColors.Background,
                        ),
                    ),
                )
                .statusBarsPadding()
                .navigationBarsPadding(),
        ) {
            Column(
                modifier = Modifier
                    .fillMaxSize()
                    .padding(horizontal = 20.dp),
            ) {
                // Header bar (drag down to dismiss)
                Row(
                    modifier = Modifier
                        .fillMaxWidth()
                        .pointerInput(Unit) {
                            detectVerticalDragGestures(
                                onDragEnd = {
                                    if (verticalDrag > 90f) onDismiss()
                                    verticalDrag = 0f
                                },
                                onVerticalDrag = { _, dragAmount ->
                                    if (dragAmount > 0) verticalDrag += dragAmount
                                },
                            )
                        }
                        .padding(vertical = 8.dp),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    IconButton(onClick = onDismiss) {
                        Icon(
                            Icons.Rounded.KeyboardArrowDown,
                            contentDescription = "Close player",
                            tint = Color.White,
                            modifier = Modifier.size(30.dp),
                        )
                    }

                    Column(
                        modifier = Modifier
                            .weight(1f)
                            .clickable(enabled = state.playingFrom != null) {
                                state.playingFrom?.let {
                                    onDismiss()
                                    onOpenPlayingFrom(it)
                                }
                            },
                        horizontalAlignment = Alignment.CenterHorizontally,
                    ) {
                        state.playingFrom?.let { from ->
                            Text(
                                text = "PLAYING FROM ${from.kind.name.uppercase()}",
                                fontSize = 10.sp,
                                fontWeight = FontWeight.SemiBold,
                                color = Color.White.copy(alpha = 0.68f),
                                letterSpacing = 0.8.sp,
                            )
                            Text(
                                text = from.title,
                                style = MaterialTheme.typography.bodyMedium.copy(fontWeight = FontWeight.SemiBold),
                                color = Color.White,
                                maxLines = 1,
                                overflow = TextOverflow.Ellipsis,
                            )
                        } ?: Text(
                            text = "NOW PLAYING",
                            fontSize = 11.sp,
                            fontWeight = FontWeight.SemiBold,
                            color = Color.White.copy(alpha = 0.68f),
                            letterSpacing = 0.8.sp,
                        )
                    }

                    // Sleep timer button with countdown badge
                    val countdown = model.sleepCountdown
                    if (countdown != null) {
                        Surface(
                            color = JoshifyColors.Primary.copy(alpha = 0.22f),
                            shape = RoundedCornerShape(16.dp),
                            modifier = Modifier.clickable(onClick = onOpenSleepTimer),
                        ) {
                            Row(
                                modifier = Modifier.padding(horizontal = 10.dp, vertical = 6.dp),
                                verticalAlignment = Alignment.CenterVertically,
                                horizontalArrangement = Arrangement.spacedBy(4.dp),
                            ) {
                                Icon(
                                    Icons.Rounded.Bedtime,
                                    contentDescription = "Sleep timer",
                                    tint = JoshifyColors.PrimaryLight,
                                    modifier = Modifier.size(16.dp),
                                )
                                Text(
                                    text = when (countdown) {
                                        is SleepCountdown.EndOfSong -> "End"
                                        is SleepCountdown.Remaining -> countdownText(countdown.seconds)
                                    },
                                    style = MaterialTheme.typography.labelMedium,
                                    color = JoshifyColors.PrimaryLight,
                                )
                            }
                        }
                    } else {
                        IconButton(onClick = onOpenSleepTimer) {
                            Icon(
                                Icons.Rounded.Bedtime,
                                contentDescription = "Sleep timer",
                                tint = Color.White.copy(alpha = 0.85f),
                            )
                        }
                    }
                }

                // Main content area: Artwork / Lyrics / Queue
                Box(
                    modifier = Modifier
                        .weight(1f)
                        .fillMaxWidth(),
                ) {
                    when (panel) {
                        PlayerPanel.Artwork -> {
                            ArtworkCenterPanel(
                                container = container,
                                model = model,
                                isLiked = isLiked,
                                onSwipeNext = { container.playbackController.skipToNext() },
                                onSwipePrevious = { container.playbackController.skipToPrevious() },
                                onToggleLike = { container.toggleLike(track.toSong()) },
                                onMore = { onOpenSongActions(track.toSong()) },
                            )
                        }
                        PlayerPanel.Lyrics -> {
                            LyricsPanel(
                                songDetails = songDetails,
                                positionSeconds = model.displayedPositionSeconds,
                                onSeekTo = { container.playbackController.seekTo(it) },
                            )
                        }
                        PlayerPanel.Queue -> {
                            QueuePanel(
                                container = container,
                                model = model,
                            )
                        }
                    }
                }

                // Seek bar + Transport controls (always visible in Artwork & Lyrics, compact in Queue)
                val duration = (track.durationSeconds ?: 0.0).coerceAtLeast(0.0)
                val pos = model.displayedPositionSeconds.coerceIn(0.0, if (duration > 0) duration else Double.MAX_VALUE)

                Column(modifier = Modifier.fillMaxWidth()) {
                    Slider(
                        value = if (duration > 0) (pos / duration).toFloat().coerceIn(0f, 1f) else 0f,
                        onValueChange = { frac ->
                            if (duration > 0) container.playbackController.scrub(frac * duration)
                        },
                        onValueChangeFinished = {
                            model.scrubSeconds?.let { container.playbackController.seekTo(it) }
                        },
                        colors = SliderDefaults.colors(
                            thumbColor = Color.White,
                            activeTrackColor = Color.White,
                            inactiveTrackColor = Color.White.copy(alpha = 0.22f),
                        ),
                        modifier = Modifier.fillMaxWidth(),
                    )
                    Row(
                        modifier = Modifier
                            .fillMaxWidth()
                            .padding(horizontal = 4.dp),
                        horizontalArrangement = Arrangement.SpaceBetween,
                    ) {
                        Text(
                            text = formatDuration(pos),
                            style = MaterialTheme.typography.labelMedium,
                            color = Color.White.copy(alpha = 0.7f),
                        )
                        Text(
                            text = formatDuration(track.durationSeconds),
                            style = MaterialTheme.typography.labelMedium,
                            color = Color.White.copy(alpha = 0.7f),
                        )
                    }

                    Spacer(Modifier.height(6.dp))

                    // Transport row
                    Row(
                        modifier = Modifier.fillMaxWidth(),
                        horizontalArrangement = Arrangement.SpaceBetween,
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        IconButton(onClick = { container.playbackController.setShuffle(!state.shuffle) }) {
                            Icon(
                                Icons.Rounded.Shuffle,
                                contentDescription = "Shuffle",
                                tint = if (state.shuffle) JoshifyColors.Primary else Color.White.copy(alpha = 0.65f),
                            )
                        }

                        IconButton(
                            onClick = { container.playbackController.skipToPrevious() },
                            modifier = Modifier.size(48.dp),
                        ) {
                            Icon(
                                Icons.Rounded.SkipPrevious,
                                contentDescription = "Previous",
                                tint = Color.White,
                                modifier = Modifier.size(36.dp),
                            )
                        }

                        val isBuffering = model.loadedEntry?.isBuffering == true && model.isPlaying
                        Surface(
                            color = Color.White,
                            shape = CircleShape,
                            modifier = Modifier
                                .size(66.dp)
                                .clickable { container.playbackController.togglePlayback() },
                        ) {
                            Box(contentAlignment = Alignment.Center) {
                                if (isBuffering) {
                                    CircularProgressIndicator(
                                        color = JoshifyColors.Background,
                                        strokeWidth = 3.dp,
                                        modifier = Modifier.size(28.dp),
                                    )
                                } else {
                                    Icon(
                                        imageVector = if (model.isPlaying) Icons.Rounded.Pause else Icons.Rounded.PlayArrow,
                                        contentDescription = if (model.isPlaying) "Pause" else "Play",
                                        tint = JoshifyColors.Background,
                                        modifier = Modifier.size(38.dp),
                                    )
                                }
                            }
                        }

                        IconButton(
                            onClick = { container.playbackController.skipToNext() },
                            enabled = state.hasNextEntry(),
                            modifier = Modifier.size(48.dp),
                        ) {
                            Icon(
                                Icons.Rounded.SkipNext,
                                contentDescription = "Next",
                                tint = if (state.hasNextEntry()) Color.White else Color.White.copy(alpha = 0.35f),
                                modifier = Modifier.size(36.dp),
                            )
                        }

                        IconButton(onClick = { container.playbackController.setRepeat(state.repeat.nextMode()) }) {
                            Icon(
                                imageVector = if (state.repeat == RepeatMode.One) Icons.Rounded.RepeatOne else Icons.Rounded.Repeat,
                                contentDescription = "Repeat",
                                tint = if (state.repeat != RepeatMode.Off) JoshifyColors.Primary else Color.White.copy(alpha = 0.65f),
                            )
                        }
                    }

                    Spacer(Modifier.height(10.dp))

                    // Bottom bar: Lyrics | Devices pill | Queue
                    Row(
                        modifier = Modifier
                            .fillMaxWidth()
                            .padding(bottom = 12.dp),
                        horizontalArrangement = Arrangement.SpaceBetween,
                        verticalAlignment = Alignment.CenterVertically,
                    ) {
                        IconButton(onClick = {
                            panel = if (panel == PlayerPanel.Lyrics) PlayerPanel.Artwork else PlayerPanel.Lyrics
                        }) {
                            Icon(
                                Icons.Rounded.Lyrics,
                                contentDescription = "Lyrics",
                                tint = if (panel == PlayerPanel.Lyrics) JoshifyColors.Primary else Color.White.copy(alpha = 0.72f),
                            )
                        }

                        val output = model.playbackOutput
                        Surface(
                            color = if (output != null) JoshifyColors.Primary.copy(alpha = 0.2f) else Color.White.copy(alpha = 0.1f),
                            shape = RoundedCornerShape(20.dp),
                            modifier = Modifier.clickable(onClick = onOpenDevices),
                        ) {
                            Row(
                                modifier = Modifier.padding(horizontal = 14.dp, vertical = 8.dp),
                                verticalAlignment = Alignment.CenterVertically,
                                horizontalArrangement = Arrangement.spacedBy(6.dp),
                            ) {
                                Icon(
                                    imageVector = when {
                                        output?.device?.kind == DeviceKind.Tv -> Icons.Rounded.Tv
                                        output != null -> Icons.Rounded.Speaker
                                        else -> Icons.Rounded.Cast
                                    },
                                    contentDescription = "Devices",
                                    tint = if (output != null) JoshifyColors.PrimaryLight else Color.White,
                                    modifier = Modifier.size(18.dp),
                                )
                                Text(
                                    text = output?.displayText() ?: model.identity?.deviceName ?: "This Phone",
                                    style = MaterialTheme.typography.labelMedium.copy(fontWeight = FontWeight.SemiBold),
                                    color = if (output != null) JoshifyColors.PrimaryLight else Color.White,
                                )
                            }
                        }

                        IconButton(onClick = {
                            panel = if (panel == PlayerPanel.Queue) PlayerPanel.Artwork else PlayerPanel.Queue
                        }) {
                            Icon(
                                Icons.AutoMirrored.Rounded.QueueMusic,
                                contentDescription = "Queue",
                                tint = if (panel == PlayerPanel.Queue) JoshifyColors.Primary else Color.White.copy(alpha = 0.72f),
                            )
                        }
                    }
                }
            }
        }
    }
}

@Composable
private fun ArtworkCenterPanel(
    container: AppContainer,
    model: PlaybackModel,
    isLiked: Boolean,
    onSwipeNext: () -> Unit,
    onSwipePrevious: () -> Unit,
    onToggleLike: () -> Unit,
    onMore: () -> Unit,
) {
    val track = model.currentEntry?.track ?: return
    var dragTotal by remember { mutableFloatStateOf(0f) }

    Column(
        modifier = Modifier.fillMaxSize(),
        verticalArrangement = Arrangement.SpaceEvenly,
    ) {
        Box(
            modifier = Modifier
                .fillMaxWidth()
                .weight(1f)
                .padding(vertical = 12.dp)
                .pointerInput(track.videoId) {
                    detectHorizontalDragGestures(
                        onDragEnd = {
                            if (dragTotal < -90f) onSwipeNext()
                            else if (dragTotal > 90f) onSwipePrevious()
                            dragTotal = 0f
                        },
                        onHorizontalDrag = { _, delta -> dragTotal += delta },
                    )
                },
            contentAlignment = Alignment.Center,
        ) {
            CoverArt(
                url = track.artworkUrl,
                imageLoader = container.imageLoader,
                modifier = Modifier
                    .fillMaxWidth(0.88f)
                    .aspectRatio(1f),
                shape = RoundedCornerShape(18.dp),
            )
        }

        Row(
            modifier = Modifier
                .fillMaxWidth()
                .padding(vertical = 8.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Column(modifier = Modifier.weight(1f)) {
                Text(
                    text = track.title,
                    style = MaterialTheme.typography.headlineSmall,
                    color = Color.White,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
                Text(
                    text = track.artists,
                    style = MaterialTheme.typography.titleMedium.copy(fontWeight = FontWeight.Normal),
                    color = Color.White.copy(alpha = 0.74f),
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
            }
            IconButton(onClick = onToggleLike) {
                Icon(
                    imageVector = if (isLiked) Icons.Rounded.Favorite else Icons.Rounded.FavoriteBorder,
                    contentDescription = if (isLiked) "Unlike" else "Like",
                    tint = if (isLiked) JoshifyColors.Heart else Color.White.copy(alpha = 0.78f),
                )
            }
            IconButton(onClick = onMore) {
                Icon(
                    Icons.Rounded.MoreHoriz,
                    contentDescription = "More",
                    tint = Color.White.copy(alpha = 0.78f),
                )
            }
        }
    }
}

@Composable
private fun LyricsPanel(
    songDetails: SongDetails?,
    positionSeconds: Double,
    onSeekTo: (Double) -> Unit,
) {
    val lyrics = songDetails?.maybeLyrics?.value
    if (songDetails == null) {
        Box(modifier = Modifier.fillMaxSize(), contentAlignment = Alignment.Center) {
            CircularProgressIndicator(color = Color.White)
        }
        return
    }
    if (lyrics == null) {
        Box(modifier = Modifier.fillMaxSize(), contentAlignment = Alignment.Center) {
            Text(
                text = "No lyrics available for this song.",
                style = MaterialTheme.typography.bodyLarge,
                color = Color.White.copy(alpha = 0.65f),
            )
        }
        return
    }

    val timedLines = lyrics.maybeLines.value
    if (timedLines.isNullOrEmpty()) {
        LazyColumn(
            modifier = Modifier.fillMaxSize(),
            contentPadding = PaddingValues(vertical = 20.dp),
        ) {
            item {
                Text(
                    text = lyrics.text,
                    style = MaterialTheme.typography.titleLarge.copy(lineHeight = 30.sp),
                    color = Color.White.copy(alpha = 0.9f),
                )
            }
        }
        return
    }

    val rows = remember(timedLines, positionSeconds) {
        LyricsSync.lyricRows(timedLines, positionSeconds)
    }
    val activeIdx = rows.indexOfFirst { row ->
        (row is LyricsSync.LyricRow.Sung && row.state == LyricsSync.LineState.Active) ||
            (row is LyricsSync.LyricRow.Break && row.isActive)
    }
    val listState = rememberLazyListState()

    LaunchedEffect(activeIdx) {
        if (activeIdx >= 0) {
            listState.animateScrollToItem((activeIdx - 2).coerceAtLeast(0))
        }
    }

    LazyColumn(
        state = listState,
        modifier = Modifier.fillMaxSize(),
        contentPadding = PaddingValues(vertical = 24.dp),
        verticalArrangement = Arrangement.spacedBy(14.dp),
    ) {
        itemsIndexed(rows) { _, row ->
            when (row) {
                is LyricsSync.LyricRow.Break -> {
                    if (row.isActive) {
                        Row(
                            horizontalArrangement = Arrangement.spacedBy(8.dp),
                            modifier = Modifier.padding(vertical = 8.dp),
                        ) {
                            repeat(LyricsSync.BREAK_DOTS) { dot ->
                                val lit = dot < row.litDots
                                Box(
                                    modifier = Modifier
                                        .size(10.dp)
                                        .clip(CircleShape)
                                        .background(if (lit) Color.White else Color.White.copy(alpha = 0.25f)),
                                )
                            }
                        }
                    }
                }
                is LyricsSync.LyricRow.Sung -> {
                    val alpha = when (row.state) {
                        LyricsSync.LineState.Active -> 1f
                        LyricsSync.LineState.Past -> 0.42f
                        LyricsSync.LineState.Next -> 0.56f
                    }
                    if (row.words.isNotEmpty() && row.state == LyricsSync.LineState.Active) {
                        val styled = buildAnnotatedString {
                            row.words.forEach { w ->
                                withStyle(
                                    SpanStyle(
                                        color = if (w.isSung) Color.White else Color.White.copy(alpha = 0.42f),
                                        fontWeight = FontWeight.Bold,
                                    ),
                                ) {
                                    append(w.text)
                                }
                            }
                        }
                        Text(
                            text = styled,
                            fontSize = 24.sp,
                            lineHeight = 32.sp,
                            modifier = Modifier
                                .fillMaxWidth()
                                .clickable { onSeekTo(row.startSeconds) },
                        )
                    } else {
                        Text(
                            text = row.text,
                            fontSize = if (row.state == LyricsSync.LineState.Active) 24.sp else 20.sp,
                            lineHeight = 30.sp,
                            fontWeight = if (row.state == LyricsSync.LineState.Active) FontWeight.Bold else FontWeight.SemiBold,
                            color = Color.White.copy(alpha = alpha),
                            modifier = Modifier
                                .fillMaxWidth()
                                .clickable { onSeekTo(row.startSeconds) },
                        )
                    }
                }
            }
        }
    }
}

@Composable
private fun QueuePanel(
    container: AppContainer,
    model: PlaybackModel,
) {
    val state = model.session?.state ?: return
    val upcoming = model.upcomingEntries
    val userQueued = upcoming.filterNot { it.autoplay }
    val autoplayQueued = upcoming.filter { it.autoplay }

    LazyColumn(
        modifier = Modifier.fillMaxSize(),
        contentPadding = PaddingValues(vertical = 8.dp),
    ) {
        item(key = "q_header") {
            Row(
                modifier = Modifier
                    .fillMaxWidth()
                    .padding(vertical = 6.dp),
                horizontalArrangement = Arrangement.SpaceBetween,
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Text(
                    text = "Playing Next",
                    style = MaterialTheme.typography.titleLarge,
                    color = Color.White,
                )
                if (userQueued.isNotEmpty()) {
                    TextButton(onClick = { container.playbackController.clearUpcoming() }) {
                        Text("Clear", color = JoshifyColors.PrimaryLight)
                    }
                }
            }
        }

        itemsIndexed(userQueued, key = { _, e -> e.entryId }) { index, entry ->
            QueueEntryRow(
                entryTitle = entry.track.title,
                entryArtist = entry.track.artists,
                artworkUrl = entry.track.artworkUrl,
                imageLoader = container.imageLoader,
                canMoveUp = index > 0,
                canMoveDown = index < userQueued.lastIndex,
                onTap = { container.playbackController.clickQueueEntry(entry.entryId) },
                onMoveUp = {
                    val prev = userQueued[index - 1]
                    container.playbackController.moveQueueEntry(entry.entryId, prev.entryId)
                },
                onMoveDown = {
                    val targetBefore = userQueued.getOrNull(index + 2)?.entryId
                    container.playbackController.moveQueueEntry(entry.entryId, targetBefore)
                },
                onRemove = { container.playbackController.removeEntry(entry.entryId) },
            )
        }

        item(key = "autoplay_toggle") {
            Row(
                modifier = Modifier
                    .fillMaxWidth()
                    .padding(top = 14.dp, bottom = 6.dp),
                horizontalArrangement = Arrangement.SpaceBetween,
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Column {
                    Text(
                        text = "Autoplay",
                        style = MaterialTheme.typography.titleMedium,
                        color = Color.White,
                    )
                    Text(
                        text = "Similar songs when your queue ends",
                        style = MaterialTheme.typography.labelMedium,
                        color = Color.White.copy(alpha = 0.6f),
                    )
                }
                Switch(
                    checked = state.autoplay,
                    onCheckedChange = { container.playbackController.setAutoplay(it) },
                    colors = SwitchDefaults.colors(checkedTrackColor = JoshifyColors.Primary),
                )
            }
        }

        itemsIndexed(autoplayQueued, key = { _, e -> "ap_${e.entryId}" }) { index, entry ->
            QueueEntryRow(
                entryTitle = entry.track.title,
                entryArtist = entry.track.artists,
                artworkUrl = entry.track.artworkUrl,
                imageLoader = container.imageLoader,
                canMoveUp = index > 0,
                canMoveDown = index < autoplayQueued.lastIndex,
                onTap = { container.playbackController.clickQueueEntry(entry.entryId) },
                onMoveUp = {
                    val prev = autoplayQueued[index - 1]
                    container.playbackController.moveQueueEntry(entry.entryId, prev.entryId)
                },
                onMoveDown = {
                    val targetBefore = autoplayQueued.getOrNull(index + 2)?.entryId
                    container.playbackController.moveQueueEntry(entry.entryId, targetBefore)
                },
                onRemove = { container.playbackController.removeEntry(entry.entryId) },
            )
        }
    }
}

@Composable
private fun QueueEntryRow(
    entryTitle: String,
    entryArtist: String,
    artworkUrl: String?,
    imageLoader: coil3.ImageLoader,
    canMoveUp: Boolean,
    canMoveDown: Boolean,
    onTap: () -> Unit,
    onMoveUp: () -> Unit,
    onMoveDown: () -> Unit,
    onRemove: () -> Unit,
) {
    Row(
        modifier = Modifier
            .fillMaxWidth()
            .clickable(onClick = onTap)
            .padding(vertical = 7.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        CoverArt(
            url = artworkUrl,
            imageLoader = imageLoader,
            modifier = Modifier.size(44.dp),
            shape = RoundedCornerShape(8.dp),
        )
        Spacer(Modifier.width(10.dp))
        Column(modifier = Modifier.weight(1f)) {
            Text(
                entryTitle,
                style = MaterialTheme.typography.bodyMedium.copy(fontWeight = FontWeight.SemiBold),
                color = Color.White,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
            )
            Text(
                entryArtist,
                style = MaterialTheme.typography.labelMedium,
                color = Color.White.copy(alpha = 0.65f),
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
            )
        }
        if (canMoveUp) {
            IconButton(onClick = onMoveUp, modifier = Modifier.size(34.dp)) {
                Icon(Icons.Rounded.ArrowUpward, contentDescription = "Move up", tint = Color.White.copy(alpha = 0.7f), modifier = Modifier.size(18.dp))
            }
        }
        if (canMoveDown) {
            IconButton(onClick = onMoveDown, modifier = Modifier.size(34.dp)) {
                Icon(Icons.Rounded.ArrowDownward, contentDescription = "Move down", tint = Color.White.copy(alpha = 0.7f), modifier = Modifier.size(18.dp))
            }
        }
        IconButton(onClick = onRemove, modifier = Modifier.size(34.dp)) {
            Icon(Icons.Rounded.Close, contentDescription = "Remove", tint = Color.White.copy(alpha = 0.6f), modifier = Modifier.size(18.dp))
        }
    }
}
