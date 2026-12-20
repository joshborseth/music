package app.music.android.ui.theme

import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Typography
import androidx.compose.material3.darkColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.sp

object JoshifyColors {
    val Background = Color(0xFF0B0D12)
    val Surface = Color(0xFF12161F)
    val SurfaceElevated = Color(0xFF1A202C)
    val SurfaceHighlight = Color(0xFF232B3A)
    val Primary = Color(0xFF22D46F)
    val PrimaryLight = Color(0xFF9DF7C0)
    val OnPrimary = Color(0xFF041A0D)
    val TextPrimary = Color(0xFFF3F4F6)
    val TextSecondary = Color(0xFF9CA3AF)
    val TextMuted = Color(0xFF6B7280)
    val Border = Color(0xFF232A38)
    val Heart = Color(0xFFF43F5E)
    val Destructive = Color(0xFFEF4444)
}

private val JoshifyDarkScheme = darkColorScheme(
    primary = JoshifyColors.Primary,
    onPrimary = JoshifyColors.OnPrimary,
    primaryContainer = Color(0xFF0F3B22),
    onPrimaryContainer = JoshifyColors.PrimaryLight,
    secondary = Color(0xFF22D46F),
    onSecondary = JoshifyColors.OnPrimary,
    background = JoshifyColors.Background,
    onBackground = JoshifyColors.TextPrimary,
    surface = JoshifyColors.Surface,
    onSurface = JoshifyColors.TextPrimary,
    surfaceVariant = JoshifyColors.SurfaceElevated,
    onSurfaceVariant = JoshifyColors.TextSecondary,
    outline = JoshifyColors.Border,
    error = JoshifyColors.Destructive,
    onError = Color.White,
)

private val JoshifyTypography = Typography(
    displaySmall = TextStyle(
        fontSize = 32.sp,
        lineHeight = 38.sp,
        fontWeight = FontWeight.Bold,
        letterSpacing = (-0.5).sp,
    ),
    headlineSmall = TextStyle(
        fontSize = 22.sp,
        lineHeight = 28.sp,
        fontWeight = FontWeight.Bold,
        letterSpacing = (-0.3).sp,
    ),
    titleLarge = TextStyle(
        fontSize = 19.sp,
        lineHeight = 24.sp,
        fontWeight = FontWeight.Bold,
    ),
    titleMedium = TextStyle(
        fontSize = 16.sp,
        lineHeight = 22.sp,
        fontWeight = FontWeight.SemiBold,
    ),
    bodyLarge = TextStyle(
        fontSize = 16.sp,
        lineHeight = 22.sp,
        fontWeight = FontWeight.Normal,
    ),
    bodyMedium = TextStyle(
        fontSize = 14.sp,
        lineHeight = 20.sp,
        fontWeight = FontWeight.Normal,
    ),
    labelMedium = TextStyle(
        fontSize = 12.sp,
        lineHeight = 16.sp,
        fontWeight = FontWeight.Medium,
    ),
)

@Composable
fun JoshifyTheme(content: @Composable () -> Unit) {
    MaterialTheme(
        colorScheme = JoshifyDarkScheme,
        typography = JoshifyTypography,
        content = content,
    )
}

fun parseHexColor(hex: String?): Color? {
    if (hex.isNullOrBlank()) return null
    val cleaned = hex.trim().removePrefix("#")
    if (cleaned.length != 6) return null
    val rgb = cleaned.toLongOrNull(16) ?: return null
    return Color(0xFF000000L or rgb)
}

val MOOD_FALLBACK_PALETTE = listOf(
    Color(0xFF1E3A5F),
    Color(0xFF5B21B6),
    Color(0xFF0F766E),
    Color(0xFF9F1239),
    Color(0xFFB45309),
    Color(0xFF1D4ED8),
    Color(0xFF15803D),
    Color(0xFF86198F),
    Color(0xFF0369A1),
    Color(0xFFBE123C),
)
