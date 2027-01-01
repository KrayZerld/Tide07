package com.kray7erld.tide07.ui.theme

import android.os.Build
import androidx.compose.animation.core.CubicBezierEasing
import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.isSystemInDarkTheme
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Shapes
import androidx.compose.material3.Typography
import androidx.compose.material3.darkColorScheme
import androidx.compose.material3.dynamicDarkColorScheme
import androidx.compose.material3.dynamicLightColorScheme
import androidx.compose.material3.lightColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.ReadOnlyComposable
import androidx.compose.runtime.staticCompositionLocalOf
import androidx.compose.ui.platform.LocalContext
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

/** Unified M3 shape ladder. */
object TideRadii {
    val Control = RoundedCornerShape(8.dp)      // Filter chips, inputs, badges
    val Card = RoundedCornerShape(16.dp)        // Standard cards & 56dp FAB
    val Fab = Card
    val Modal = RoundedCornerShape(24.dp)       // Dialogs
    val SheetTop = RoundedCornerShape(topStart = 24.dp, topEnd = 24.dp)
    val Pill = CircleShape                      // Segmented pill, latency pills, floating nav
}

/** Shared hairline borders for floating surfaces, automatically synced to active colorScheme. */
object TideBorders {
    @Composable
    @ReadOnlyComposable
    fun float(): BorderStroke = BorderStroke(1.dp, MaterialTheme.colorScheme.outlineVariant.copy(alpha = 0.7f))
}

val LocalTideSemanticColors = staticCompositionLocalOf { TideColors.DarkSemantic }

private val TideDarkColorScheme = darkColorScheme(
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
    onErrorContainer = TideColors.Danger,
)

private val TideLightColorScheme = lightColorScheme(
    primary = TideColors.LightAccent,
    onPrimary = TideColors.LightAccentInk,
    primaryContainer = TideColors.LightPrimaryContainer,
    onPrimaryContainer = TideColors.LightOnPrimaryContainer,
    secondary = TideColors.LightInkSecondary,
    onSecondary = TideColors.LightAccentInk,
    secondaryContainer = TideColors.LightSecondaryContainer,
    onSecondaryContainer = TideColors.LightOnSecondaryContainer,
    tertiary = TideColors.LightSuccess,
    onTertiary = TideColors.LightAccentInk,
    background = TideColors.LightBg,
    onBackground = TideColors.LightInk,
    surface = TideColors.LightBg,
    onSurface = TideColors.LightInk,
    surfaceVariant = TideColors.LightSurfaceHigh,
    onSurfaceVariant = TideColors.LightInkSecondary,
    surfaceContainerLowest = TideColors.LightSurfaceLowest,
    surfaceContainerLow = TideColors.LightSurfaceLow,
    surfaceContainer = TideColors.LightSurface,
    surfaceContainerHigh = TideColors.LightSurfaceHigh,
    surfaceContainerHighest = TideColors.LightSurfaceHighest,
    outline = TideColors.LightOutline,
    outlineVariant = TideColors.LightRule,
    error = TideColors.LightDanger,
    onError = TideColors.LightAccentInk,
    errorContainer = TideColors.LightDangerContainer,
    onErrorContainer = TideColors.LightOnDangerContainer,
)

private val TideShapes = Shapes(
    extraSmall = TideRadii.Control,
    small = TideRadii.Control,
    medium = TideRadii.Card,
    large = TideRadii.Card,
    extraLarge = TideRadii.Modal,
)

object TideText {
    // Sans-serif scale — Chinese & general UI copy (color inherits LocalContentColor unless overridden)
    val HeadlineSmall = TextStyle(
        fontFamily = TideSansFamily,
        fontWeight = FontWeight.SemiBold,
        fontSize = 24.sp,
        lineHeight = 32.sp,
        letterSpacing = (-0.02).em,
    )
    val TitleMedium = TextStyle(
        fontFamily = TideSansFamily,
        fontWeight = FontWeight.SemiBold,
        fontSize = 16.sp,
        lineHeight = 22.sp,
        letterSpacing = 0.sp,
    )
    val BodyMedium = TextStyle(
        fontFamily = TideSansFamily,
        fontWeight = FontWeight.Normal,
        fontSize = 14.sp,
        lineHeight = 20.sp,
        letterSpacing = 0.sp,
    )
    val LabelMedium = TextStyle(
        fontFamily = TideSansFamily,
        fontWeight = FontWeight.Medium,
        fontSize = 12.sp,
        lineHeight = 16.sp,
        letterSpacing = 0.02.em,
    )
    val NavLabel = TextStyle(
        fontFamily = TideSansFamily,
        fontWeight = FontWeight.Medium,
        fontSize = 11.sp,
        lineHeight = 14.sp,
        letterSpacing = 0.02.em,
    )

    // Monospace scale (JetBrains Mono + tnum) — IPs, hosts, latencies, rates, counts, technical labels
    val IpHero = TextStyle(
        fontFamily = TideMonoFamily,
        fontWeight = FontWeight.SemiBold,
        fontSize = 36.sp,
        lineHeight = 42.sp,
        letterSpacing = (-0.02).em,
        fontFeatureSettings = "tnum",
    )
    val IpHeroCompact = TextStyle(
        fontFamily = TideMonoFamily,
        fontWeight = FontWeight.SemiBold,
        fontSize = 17.sp,
        lineHeight = 20.sp,
        letterSpacing = (-0.01).em,
        fontFeatureSettings = "tnum",
    )
    val MonoMetric = TextStyle(
        fontFamily = TideMonoFamily,
        fontWeight = FontWeight.Medium,
        fontSize = 13.sp,
        lineHeight = 18.sp,
        letterSpacing = 0.sp,
        fontFeatureSettings = "tnum",
    )
    val MonoCaption = TextStyle(
        fontFamily = TideMonoFamily,
        fontWeight = FontWeight.Normal,
        fontSize = 11.sp,
        lineHeight = 16.sp,
        fontFeatureSettings = "tnum",
    )
    val Eyebrow = TextStyle(
        fontFamily = TideMonoFamily,
        fontWeight = FontWeight.Medium,
        fontSize = 11.sp,
        lineHeight = 14.sp,
        letterSpacing = 0.08.em,
        fontFeatureSettings = "tnum",
    )
}

private val TideTypography = Typography(
    headlineSmall = TideText.HeadlineSmall,
    titleMedium = TideText.TitleMedium,
    bodyMedium = TideText.BodyMedium,
    bodySmall = TideText.LabelMedium,
    labelLarge = TideText.LabelMedium,
    labelMedium = TideText.LabelMedium,
    labelSmall = TideText.MonoCaption,
)

object TideTheme {
    val semantic: TideSemanticColors
        @Composable
        @ReadOnlyComposable
        get() = LocalTideSemanticColors.current
}

@Composable
fun TideTheme(
    darkTheme: Boolean = isSystemInDarkTheme(),
    dynamicColor: Boolean = false,
    content: @Composable () -> Unit,
) {
    val colorScheme = when {
        dynamicColor && Build.VERSION.SDK_INT >= Build.VERSION_CODES.S -> {
            val context = LocalContext.current
            if (darkTheme) dynamicDarkColorScheme(context) else dynamicLightColorScheme(context)
        }
        darkTheme -> TideDarkColorScheme
        else -> TideLightColorScheme
    }
    val semantic = if (darkTheme) TideColors.DarkSemantic else TideColors.LightSemantic

    CompositionLocalProvider(LocalTideSemanticColors provides semantic) {
        MaterialTheme(
            colorScheme = colorScheme,
            shapes = TideShapes,
            typography = TideTypography,
            content = content,
        )
    }
}
