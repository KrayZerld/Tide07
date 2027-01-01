package com.kray7erld.tide07.ui.theme

import androidx.compose.animation.core.CubicBezierEasing
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Shapes
import androidx.compose.material3.Typography
import androidx.compose.material3.darkColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.ui.text.TextStyle
import androidx.compose.ui.text.font.Font
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.em
import androidx.compose.ui.unit.sp
import com.kray7erld.tide07.R

// Android falls back to system Roboto + Noto Sans CJK; mono uses bundled JetBrains Mono.
val TideSansFamily: FontFamily = FontFamily.SansSerif
val TideMonoFamily: FontFamily = FontFamily(
    Font(R.font.jetbrains_mono_regular, FontWeight.Normal),
    Font(R.font.jetbrains_mono_medium, FontWeight.Medium),
    Font(R.font.jetbrains_mono_semibold, FontWeight.SemiBold),
    Font(R.font.jetbrains_mono_semibold, FontWeight.Bold),
)

/** Unified M3 EmphasizedDecelerate motion curve and durations. */
object TideMotion {
    val EmphasizedDecelerate = CubicBezierEasing(0.05f, 0.7f, 0.1f, 1.0f)
    const val MicroDurationMs = 200
    const val TransitionDurationMs = 300
}

/** Exact M3 shape ladder from Tide07 specification. */
object TideRadii {
    val Control = RoundedCornerShape(8.dp)      // Filter chips, protocol badges
    val Card = RoundedCornerShape(16.dp)        // Standard cards & 56dp FAB
    val Fab = RoundedCornerShape(16.dp)
    val Modal = RoundedCornerShape(24.dp)       // Dialogs
    val SheetTop = RoundedCornerShape(topStart = 24.dp, topEnd = 24.dp)
    val Pill = CircleShape                      // Segmented pill, latency pills, floating nav
}

private val TideColorScheme = darkColorScheme(
    primary = TideColors.Accent,
    onPrimary = TideColors.AccentInk,
    primaryContainer = TideColors.PrimaryContainer,
    onPrimaryContainer = TideColors.OnPrimaryContainer,
    secondary = TideColors.InkSecondary,
    onSecondary = TideColors.Bg,
    secondaryContainer = TideColors.SecondaryContainer,
    onSecondaryContainer = TideColors.OnSecondaryContainer,
    tertiary = TideColors.Success,
    onTertiary = TideColors.Bg,
    background = TideColors.Bg,
    onBackground = TideColors.Ink,
    surface = TideColors.Bg,
    onSurface = TideColors.Ink,
    surfaceVariant = TideColors.SurfaceHigh,
    onSurfaceVariant = TideColors.InkSecondary,
    surfaceContainerLowest = TideColors.SurfaceLowest,
    surfaceContainerLow = TideColors.SurfaceLow,
    surfaceContainer = TideColors.Surface,
    surfaceContainerHigh = TideColors.SurfaceHigh,
    surfaceContainerHighest = TideColors.SurfaceHighest,
    outline = TideColors.Outline,
    outlineVariant = TideColors.Rule,
    error = TideColors.Danger,
    onError = TideColors.Bg,
    errorContainer = TideColors.DangerContainer,
    onErrorContainer = TideColors.DangerInk,
)

private val TideShapes = Shapes(
    extraSmall = RoundedCornerShape(6.dp),
    small = TideRadii.Control,
    medium = TideRadii.Card,
    large = TideRadii.Card,
    extraLarge = TideRadii.Modal,
)

object TideText {
    val HeadlineSmall = TextStyle(
        fontFamily = TideSansFamily,
        fontWeight = FontWeight.SemiBold,
        fontSize = 24.sp,
        lineHeight = 32.sp,
        letterSpacing = (-0.02).em,
        color = TideColors.Ink,
    )
    val TitleMedium = TextStyle(
        fontFamily = TideSansFamily,
        fontWeight = FontWeight.SemiBold,
        fontSize = 16.sp,
        lineHeight = 22.sp,
        letterSpacing = 0.sp,
        color = TideColors.Ink,
    )
    val BodyMedium = TextStyle(
        fontFamily = TideSansFamily,
        fontWeight = FontWeight.Normal,
        fontSize = 14.sp,
        lineHeight = 20.sp,
        letterSpacing = 0.sp,
        color = TideColors.Ink,
    )
    val LabelMedium = TextStyle(
        fontFamily = TideSansFamily,
        fontWeight = FontWeight.Medium,
        fontSize = 12.sp,
        lineHeight = 16.sp,
        letterSpacing = 0.02.em,
        color = TideColors.InkSecondary,
    )
    val MonoMetric = TextStyle(
        fontFamily = TideMonoFamily,
        fontWeight = FontWeight.Medium,
        fontSize = 13.sp,
        lineHeight = 18.sp,
        letterSpacing = 0.sp,
        fontFeatureSettings = "tnum",
        color = TideColors.Ink,
    )

    // Semantic aliases preserved for unmigrated channels & shell helpers
    val Masthead = HeadlineSmall
    val PageTitle = HeadlineSmall
    val Title = TitleMedium
    val Body = BodyMedium
    val BodyMuted = BodyMedium.copy(
        fontSize = 12.5.sp,
        lineHeight = 18.sp,
        color = TideColors.InkSecondary,
    )
    val SectionLabel = LabelMedium
    val EditorialAction = LabelMedium
    val NavLabel = LabelMedium.copy(fontSize = 11.sp, lineHeight = 14.sp)
    val Eyebrow = TextStyle(
        fontFamily = TideMonoFamily,
        fontWeight = FontWeight.Medium,
        fontSize = 10.5.sp,
        lineHeight = 14.sp,
        letterSpacing = 0.08.em,
        fontFeatureSettings = "tnum",
        color = TideColors.InkSecondary,
    )
    val IpDisplay = TextStyle(
        fontFamily = TideMonoFamily,
        fontWeight = FontWeight.SemiBold,
        fontSize = 22.sp,
        lineHeight = 28.sp,
        letterSpacing = (-0.02).em,
        fontFeatureSettings = "tnum",
        color = TideColors.Ink,
    )
    val IpDisplayCompact = TextStyle(
        fontFamily = TideMonoFamily,
        fontWeight = FontWeight.SemiBold,
        fontSize = 17.sp,
        lineHeight = 22.sp,
        letterSpacing = (-0.01).em,
        fontFeatureSettings = "tnum",
        color = TideColors.Ink,
    )
    val SpecKey = Eyebrow
    val SpecValue = MonoMetric.copy(color = TideColors.InkSecondary)
    val NodeCountry = TextStyle(
        fontFamily = TideMonoFamily,
        fontWeight = FontWeight.SemiBold,
        fontSize = 15.sp,
        lineHeight = 18.sp,
        letterSpacing = 0.04.em,
        fontFeatureSettings = "tnum",
        color = TideColors.Ink,
    )
    val NodeSeq = TextStyle(
        fontFamily = TideMonoFamily,
        fontWeight = FontWeight.Normal,
        fontSize = 13.sp,
        lineHeight = 18.sp,
        fontFeatureSettings = "tnum",
        color = TideColors.InkSecondary,
    )
    val Mono = MonoMetric.copy(fontWeight = FontWeight.Normal)
    val Caption = TextStyle(
        fontFamily = TideMonoFamily,
        fontWeight = FontWeight.Normal,
        fontSize = 11.5.sp,
        lineHeight = 16.sp,
        fontFeatureSettings = "tnum",
        color = TideColors.InkSecondary,
    )
}

private val TideTypography = Typography(
    headlineSmall = TideText.HeadlineSmall,
    titleMedium = TideText.TitleMedium,
    bodyMedium = TideText.BodyMedium,
    bodySmall = TideText.BodyMuted,
    labelLarge = TideText.LabelMedium,
    labelMedium = TideText.LabelMedium,
    labelSmall = TideText.Caption,
)

@Composable
fun TideTheme(content: @Composable () -> Unit) {
    MaterialTheme(
        colorScheme = TideColorScheme,
        shapes = TideShapes,
        typography = TideTypography,
        content = content,
    )
}
