package app.music.android.playback

import app.music.android.protocol.LyricLine
import kotlin.math.floor

/**
 * Timed lyrics row computation kept in step with `apps/web/src/lyrics.ts` and `apps/tv/src/lyrics.rs`.
 */
object LyricsSync {
    const val LYRICS_LEAD_SECONDS = 0.15
    const val MIN_BREAK_SECONDS = 3.0
    const val BREAK_DOTS = 3

    enum class LineState {
        Past,
        Active,
        Next,
    }

    data class SungWord(
        val text: String,
        val isSung: Boolean,
    )

    sealed interface LyricRow {
        val startSeconds: Double

        data class Sung(
            override val startSeconds: Double,
            val text: String,
            val state: LineState,
            val words: List<SungWord>,
        ) : LyricRow

        data class Break(
            override val startSeconds: Double,
            val isActive: Boolean,
            val litDots: Int,
        ) : LyricRow
    }

    fun activeLineIndex(lines: List<LyricLine>, positionSeconds: Double): Int? {
        val at = positionSeconds + LYRICS_LEAD_SECONDS
        val idx = lines.indexOfLast { it.startSeconds <= at }
        return if (idx >= 0) idx else null
    }

    fun lyricRows(lines: List<LyricLine>, positionSeconds: Double): List<LyricRow> {
        val at = positionSeconds + LYRICS_LEAD_SECONDS
        val activeIdx = activeLineIndex(lines, positionSeconds)

        fun breakRow(start: Double, end: Double): LyricRow.Break {
            val length = end - start
            val isActive = length >= MIN_BREAK_SECONDS && at >= start && at < end
            val progress = if (isActive && length > 0) (at - start) / length else 0.0
            val lit = if (isActive) {
                minOf(BREAK_DOTS, floor(progress * (BREAK_DOTS + 1)).toInt())
            } else {
                0
            }
            return LyricRow.Break(startSeconds = start, isActive = isActive, litDots = lit)
        }

        val result = mutableListOf<LyricRow>()
        val first = lines.firstOrNull()
        if (first != null && first.startSeconds >= MIN_BREAK_SECONDS) {
            result += breakRow(0.0, first.startSeconds)
        }

        lines.forEachIndexed { index, line ->
            val endSeconds = lines.getOrNull(index + 1)?.startSeconds ?: Double.POSITIVE_INFINITY
            if (line.text.isEmpty()) {
                val hasSungAfter = lines.drop(index + 1).any { it.text.isNotEmpty() }
                result += if (hasSungAfter) {
                    breakRow(line.startSeconds, endSeconds)
                } else {
                    breakRow(line.startSeconds, line.startSeconds)
                }
            } else {
                val state = when {
                    activeIdx == null -> LineState.Next
                    index < activeIdx -> LineState.Past
                    index == activeIdx -> LineState.Active
                    else -> LineState.Next
                }
                result += LyricRow.Sung(
                    startSeconds = line.startSeconds,
                    text = line.text,
                    state = state,
                    words = line.words.map { word ->
                        SungWord(
                            text = word.text,
                            isSung = state == LineState.Past ||
                                (state == LineState.Active && word.startSeconds <= at),
                        )
                    },
                )
            }
        }
        return result
    }
}
