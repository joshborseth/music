package app.music.android.ui.components

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.rounded.Favorite
import androidx.compose.material.icons.rounded.GraphicEq
import androidx.compose.material.icons.rounded.MoreVert
import androidx.compose.material.icons.rounded.MusicNote
import androidx.compose.material.icons.rounded.Person
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Shape
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import app.music.android.playback.formatDuration
import app.music.android.protocol.AlbumSummary
import app.music.android.protocol.ArtistSummary
import app.music.android.protocol.Artwork
import app.music.android.protocol.MyPlaylistSummary
import app.music.android.protocol.PlaylistSummary
import app.music.android.protocol.Song
import app.music.android.protocol.bestUrl
import app.music.android.ui.theme.JoshifyColors
import coil3.ImageLoader
import coil3.compose.SubcomposeAsyncImage

/**
 * Joshify's monoline J with equalizer bars, matching `branding/logo-mark.svg`.
 */
@Composable
fun JoshifyLogoMark(
    modifier: Modifier = Modifier.size(44.dp),
) {
    Canvas(modifier = modifier) {
        val sx = size.width / 64f
        val sy = size.height / 64f
        val scale = minOf(sx, sy)
        val dx = (size.width - 64f * scale) / 2f
        val dy = (size.height - 64f * scale) / 2f

        val brush = Brush.verticalGradient(
            colors = listOf(JoshifyColors.PrimaryLight, JoshifyColors.Primary),
            startY = dy + 10f * scale,
            endY = dy + 54f * scale,
        )

        // J stem
        drawLine(
            brush = brush,
            start = Offset(dx + 43f * scale, dy + 14.5f * scale),
            end = Offset(dx + 43f * scale, dy + 38.5f * scale),
            strokeWidth = 9.5f * scale,
            cap = StrokeCap.Round,
        )
        // J bottom arc (center 32, 38.5, radius 11)
        drawArc(
            brush = brush,
            startAngle = 0f,
            sweepAngle = 180f,
            useCenter = false,
            topLeft = Offset(dx + 21f * scale, dy + 27.5f * scale),
            size = Size(22f * scale, 22f * scale),
            style = Stroke(width = 9.5f * scale, cap = StrokeCap.Round),
        )
        // Three equalizer bars
        val bars = listOf(
            Triple(19.5f, 26.5f, 21f),
            Triple(25.5f, 26.5f, 14.5f),
            Triple(31.5f, 26.5f, 18.5f),
        )
        for ((x, y1, y2) in bars) {
            drawLine(
                brush = brush,
                start = Offset(dx + x * scale, dy + y1 * scale),
                end = Offset(dx + x * scale, dy + y2 * scale),
                strokeWidth = 4.25f * scale,
                cap = StrokeCap.Round,
            )
        }
    }
}

@Composable
fun CoverArt(
    url: String?,
    imageLoader: ImageLoader,
    modifier: Modifier = Modifier,
    shape: Shape = RoundedCornerShape(10.dp),
    isArtist: Boolean = false,
) {
    Box(
        modifier = modifier
            .clip(shape)
            .background(JoshifyColors.SurfaceElevated),
        contentAlignment = Alignment.Center,
    ) {
        if (url.isNullOrBlank()) {
            Icon(
                imageVector = if (isArtist) Icons.Rounded.Person else Icons.Rounded.MusicNote,
                contentDescription = null,
                tint = JoshifyColors.TextMuted,
                modifier = Modifier.size(28.dp),
            )
        } else {
            SubcomposeAsyncImage(
                model = url,
                imageLoader = imageLoader,
                contentDescription = null,
                contentScale = ContentScale.Crop,
                modifier = Modifier.fillMaxSize(),
                error = {
                    Box(
                        modifier = Modifier
                            .fillMaxSize()
                            .background(JoshifyColors.SurfaceElevated),
                        contentAlignment = Alignment.Center,
                    ) {
                        Icon(
                            imageVector = if (isArtist) Icons.Rounded.Person else Icons.Rounded.MusicNote,
                            contentDescription = null,
                            tint = JoshifyColors.TextMuted,
                            modifier = Modifier.size(28.dp),
                        )
                    }
                },
            )
        }
    }
}

@Composable
fun MyPlaylistCover(
    playlist: MyPlaylistSummary,
    imageLoader: ImageLoader,
    modifier: Modifier = Modifier,
    shape: Shape = RoundedCornerShape(10.dp),
) {
    if (playlist.isLiked) {
        Box(
            modifier = modifier
                .clip(shape)
                .background(
                    Brush.linearGradient(
                        listOf(Color(0xFFEC4899), Color(0xFFF43F5E), Color(0xFF9F1239)),
                    ),
                ),
            contentAlignment = Alignment.Center,
        ) {
            Icon(
                imageVector = Icons.Rounded.Favorite,
                contentDescription = null,
                tint = Color.White,
                modifier = Modifier.fillMaxSize(0.45f),
            )
        }
        return
    }
    val urls = playlist.covers.mapNotNull { it.bestUrl(300) }
    if (urls.size < 4) {
        CoverArt(urls.firstOrNull(), imageLoader, modifier = modifier, shape = shape)
        return
    }
    Column(modifier = modifier.clip(shape)) {
        Row(modifier = Modifier.weight(1f)) {
            CoverArt(urls[0], imageLoader, modifier = Modifier.weight(1f).fillMaxSize(), shape = RoundedCornerShape(0.dp))
            CoverArt(urls[1], imageLoader, modifier = Modifier.weight(1f).fillMaxSize(), shape = RoundedCornerShape(0.dp))
        }
        Row(modifier = Modifier.weight(1f)) {
            CoverArt(urls[2], imageLoader, modifier = Modifier.weight(1f).fillMaxSize(), shape = RoundedCornerShape(0.dp))
            CoverArt(urls[3], imageLoader, modifier = Modifier.weight(1f).fillMaxSize(), shape = RoundedCornerShape(0.dp))
        }
    }
}

@Composable
fun SongRow(
    song: Song,
    imageLoader: ImageLoader,
    isPlaying: Boolean,
    isLiked: Boolean,
    onClick: () -> Unit,
    onMoreClick: () -> Unit,
    modifier: Modifier = Modifier,
    trackNumber: Int? = null,
    isExplicit: Boolean = false,
    subtitleOverride: String? = null,
    showCover: Boolean = true,
) {
    Row(
        modifier = modifier
            .fillMaxWidth()
            .clickable(onClick = onClick)
            .padding(horizontal = 16.dp, vertical = 9.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        if (trackNumber != null) {
            Box(
                modifier = Modifier.width(30.dp),
                contentAlignment = Alignment.CenterStart,
            ) {
                if (isPlaying) {
                    Icon(
                        imageVector = Icons.Rounded.GraphicEq,
                        contentDescription = "Playing",
                        tint = JoshifyColors.Primary,
                        modifier = Modifier.size(18.dp),
                    )
                } else {
                    Text(
                        text = trackNumber.toString(),
                        style = MaterialTheme.typography.bodyMedium,
                        color = JoshifyColors.TextMuted,
                    )
                }
            }
        } else if (showCover) {
            Box(modifier = Modifier.size(48.dp)) {
                CoverArt(
                    url = song.artwork.bestUrl(180),
                    imageLoader = imageLoader,
                    modifier = Modifier.fillMaxSize(),
                    shape = RoundedCornerShape(8.dp),
                )
                if (isPlaying) {
                    Box(
                        modifier = Modifier
                            .fillMaxSize()
                            .clip(RoundedCornerShape(8.dp))
                            .background(Color.Black.copy(alpha = 0.55f)),
                        contentAlignment = Alignment.Center,
                    ) {
                        Icon(
                            imageVector = Icons.Rounded.GraphicEq,
                            contentDescription = "Playing",
                            tint = JoshifyColors.Primary,
                            modifier = Modifier.size(22.dp),
                        )
                    }
                }
            }
            Spacer(Modifier.width(12.dp))
        }

        Column(modifier = Modifier.weight(1f)) {
            Row(verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                Text(
                    text = song.title,
                    style = MaterialTheme.typography.bodyLarge.copy(fontWeight = FontWeight.Medium),
                    color = if (isPlaying) JoshifyColors.Primary else JoshifyColors.TextPrimary,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                    modifier = Modifier.weight(1f, fill = false),
                )
                if (isExplicit) {
                    Box(
                        modifier = Modifier
                            .clip(RoundedCornerShape(3.dp))
                            .background(JoshifyColors.SurfaceHighlight)
                            .padding(horizontal = 4.dp, vertical = 1.dp),
                    ) {
                        Text(
                            text = "E",
                            fontSize = 10.sp,
                            fontWeight = FontWeight.Bold,
                            color = JoshifyColors.TextSecondary,
                        )
                    }
                }
            }
            val sub = subtitleOverride ?: buildString {
                append(song.artistText)
                song.maybeDurationSeconds.value?.let { dur ->
                    if (isNotEmpty()) append(" · ")
                    append(formatDuration(dur))
                }
            }
            Text(
                text = sub,
                style = MaterialTheme.typography.bodyMedium,
                color = JoshifyColors.TextSecondary,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
            )
        }

        if (isLiked) {
            Icon(
                imageVector = Icons.Rounded.Favorite,
                contentDescription = "Liked",
                tint = JoshifyColors.Heart,
                modifier = Modifier
                    .padding(horizontal = 4.dp)
                    .size(16.dp),
            )
        }

        IconButton(onClick = onMoreClick) {
            Icon(
                imageVector = Icons.Rounded.MoreVert,
                contentDescription = "More options",
                tint = JoshifyColors.TextSecondary,
            )
        }
    }
}

@Composable
fun AlbumCard(
    album: AlbumSummary,
    imageLoader: ImageLoader,
    onClick: () -> Unit,
    width: Dp = 152.dp,
) {
    Column(
        modifier = Modifier
            .width(width)
            .clickable(onClick = onClick),
    ) {
        CoverArt(
            url = album.artwork.bestUrl(360),
            imageLoader = imageLoader,
            modifier = Modifier
                .fillMaxWidth()
                .aspectRatio(1f),
            shape = RoundedCornerShape(12.dp),
        )
        Spacer(Modifier.height(8.dp))
        Text(
            text = album.title,
            style = MaterialTheme.typography.bodyMedium.copy(fontWeight = FontWeight.SemiBold),
            color = JoshifyColors.TextPrimary,
            maxLines = 1,
            overflow = TextOverflow.Ellipsis,
        )
        val sub = buildString {
            append(album.artistText)
            if (isEmpty() && album.maybeYear.value != null) append(album.maybeYear.value)
        }
        if (sub.isNotBlank()) {
            Text(
                text = sub,
                style = MaterialTheme.typography.labelMedium,
                color = JoshifyColors.TextSecondary,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
            )
        }
    }
}

@Composable
fun PlaylistCard(
    playlist: PlaylistSummary,
    imageLoader: ImageLoader,
    onClick: () -> Unit,
    width: Dp = 152.dp,
) {
    Column(
        modifier = Modifier
            .width(width)
            .clickable(onClick = onClick),
    ) {
        CoverArt(
            url = playlist.artwork.bestUrl(360),
            imageLoader = imageLoader,
            modifier = Modifier
                .fillMaxWidth()
                .aspectRatio(1f),
            shape = RoundedCornerShape(12.dp),
        )
        Spacer(Modifier.height(8.dp))
        Text(
            text = playlist.title,
            style = MaterialTheme.typography.bodyMedium.copy(fontWeight = FontWeight.SemiBold),
            color = JoshifyColors.TextPrimary,
            maxLines = 1,
            overflow = TextOverflow.Ellipsis,
        )
        playlist.maybeSubtitle.value?.takeIf { it.isNotBlank() }?.let { sub ->
            Text(
                text = sub,
                style = MaterialTheme.typography.labelMedium,
                color = JoshifyColors.TextSecondary,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
            )
        }
    }
}

@Composable
fun ArtistCard(
    artist: ArtistSummary,
    imageLoader: ImageLoader,
    onClick: () -> Unit,
    width: Dp = 128.dp,
) {
    Column(
        modifier = Modifier
            .width(width)
            .clickable(onClick = onClick),
        horizontalAlignment = Alignment.CenterHorizontally,
    ) {
        CoverArt(
            url = artist.artwork.bestUrl(300),
            imageLoader = imageLoader,
            modifier = Modifier
                .fillMaxWidth()
                .aspectRatio(1f),
            shape = CircleShape,
            isArtist = true,
        )
        Spacer(Modifier.height(8.dp))
        Text(
            text = artist.name,
            style = MaterialTheme.typography.bodyMedium.copy(fontWeight = FontWeight.SemiBold),
            color = JoshifyColors.TextPrimary,
            maxLines = 1,
            overflow = TextOverflow.Ellipsis,
        )
    }
}

@Composable
fun SectionHeader(
    title: String,
    eyebrow: String? = null,
    actionLabel: String? = null,
    onAction: (() -> Unit)? = null,
) {
    Row(
        modifier = Modifier
            .fillMaxWidth()
            .padding(horizontal = 16.dp, vertical = 6.dp),
        horizontalArrangement = Arrangement.SpaceBetween,
        verticalAlignment = Alignment.Bottom,
    ) {
        Column(modifier = Modifier.weight(1f)) {
            if (!eyebrow.isNullOrBlank()) {
                Text(
                    text = eyebrow.uppercase(),
                    style = MaterialTheme.typography.labelMedium,
                    color = JoshifyColors.TextSecondary,
                )
            }
            Text(
                text = title,
                style = MaterialTheme.typography.headlineSmall,
                color = JoshifyColors.TextPrimary,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
            )
        }
        if (actionLabel != null && onAction != null) {
            TextButton(onClick = onAction) {
                Text(actionLabel, color = JoshifyColors.Primary)
            }
        }
    }
}

@Composable
fun CenteredLoading(modifier: Modifier = Modifier.fillMaxSize()) {
    Box(modifier = modifier, contentAlignment = Alignment.Center) {
        CircularProgressIndicator(color = JoshifyColors.Primary)
    }
}

@Composable
fun ErrorBanner(
    message: String,
    onRetry: (() -> Unit)? = null,
    modifier: Modifier = Modifier,
) {
    Column(
        modifier = modifier
            .fillMaxWidth()
            .padding(24.dp),
        horizontalAlignment = Alignment.CenterHorizontally,
        verticalArrangement = Arrangement.spacedBy(8.dp),
    ) {
        Text(
            text = message,
            style = MaterialTheme.typography.bodyMedium,
            color = JoshifyColors.TextSecondary,
        )
        if (onRetry != null) {
            TextButton(onClick = onRetry) {
                Text("Try again", color = JoshifyColors.Primary)
            }
        }
    }
}

fun formatBytes(bytes: Long): String {
    if (bytes < 1024L) return "$bytes B"
    val kb = bytes / 1024.0
    if (kb < 1024.0) return "%.0f KB".format(kb)
    val mb = kb / 1024.0
    if (mb < 1024.0) return "%.1f MB".format(mb)
    return "%.2f GB".format(mb / 1024.0)
}
