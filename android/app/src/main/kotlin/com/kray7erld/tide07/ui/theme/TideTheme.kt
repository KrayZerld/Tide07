package com.kray7erld.tide07.ui.theme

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
import androidx.compose.ui.unit.sp
import com.kray7erld.tide07.R

// Offline sans hook: drop inter_*.ttf into res/font/ to bind custom Sans FontFamily.
val TideSansFamily: FontFamily = FontFamily.SansSerif
val TideMonoFamily: FontFamily = FontFamily(
    Font(R.font.jetbrains_mono_regular, FontWeight.Normal),
    Font(R.font.jetbrains_mono_medium, FontWeight.Medium),
    Font(R.font.jetbrains_mono_semibold, FontWeight.SemiBold),
    Font(R.font.jetbrains_mono_semibold, FontWeight.Bold),
)

object TideRadii {
    val Control = RoundedCornerShape(3.dp)
    val Card = RoundedCornerShape(4.dp)
    val Modal = RoundedCornerShape(6.dp)
    val SheetTop = RoundedCornerShape(topStart = 6.dp, topEnd = 6.dp)
}

private val TideColorScheme = darkColorScheme(
    primary = TideColors.Accent,
    onPrimary = TideColors.AccentInk,
    primaryContainer = TideColors.AccentSoft,
    onPrimaryContainer = TideColors.Accent,
    secondary = TideColors.InkSecondary,
    onSecondary = TideColors.Bg,
    background = TideColors.Bg,
    onBackground = TideColors.Ink,
    surface = TideColors.Surface,
    onSurface = TideColors.Ink,
    surfaceVariant = TideColors.SurfaceAlt,
    onSurfaceVariant = TideColors.InkSecondary,
    outline = TideColors.Rule,
    outlineVariant = TideColors.RuleStrong,
    error = TideColors.Danger,
    onError = TideColors.Bg,
    errorContainer = TideColors.DangerSoft,
    onErrorContainer = TideColors.DangerInk,
)

private val TideShapes = Shapes(
    extraSmall = TideRadii.Control,
    small = TideRadii.Control,
    medium = TideRadii.Card,
    large = TideRadii.Modal,
    extraLarge = TideRadii.Modal,
)

object TideText {
    val Masthead = TextStyle(
        fontFamily = TideMonoFamily,
        fontWeight = FontWeight.SemiBold,
        fontSize = 13.sp,
        letterSpacing = 2.0.sp,
        fontFeatureSettings = "tnum",
        color = TideColors.Ink,
    )
    val Eyebrow = TextStyle(
        fontFamily = TideMonoFamily,
        fontWeight = FontWeight.Medium,
        fontSize = 10.sp,
        letterSpacing = 2.0.sp,
        fontFeatureSettings = "tnum",
        color = TideColors.InkMuted,
    )
    val PageTitle = TextStyle(
        fontFamily = TideSansFamily,
        fontWeight = FontWeight.Medium,
        fontSize = 20.sp,
        lineHeight = 26.sp,
        letterSpacing = (-0.3).sp,
        color = TideColors.Ink,
    )
    val IpDisplay = TextStyle(
        fontFamily = TideMonoFamily,
        fontWeight = FontWeight.SemiBold,
        fontSize = 30.sp,
        lineHeight = 34.sp,
        letterSpacing = (-0.8).sp,
        fontFeatureSettings = "tnum",
        color = TideColors.Ink,
    )
    val IpDisplayCompact = TextStyle(
        fontFamily = TideMonoFamily,
        fontWeight = FontWeight.SemiBold,
        fontSize = 21.sp,
        lineHeight = 26.sp,
        letterSpacing = (-0.4).sp,
        fontFeatureSettings = "tnum",
        color = TideColors.Ink,
    )
    val SectionLabel = TextStyle(
        fontFamily = TideMonoFamily,
        fontWeight = FontWeight.Medium,
        fontSize = 11.sp,
        letterSpacing = 1.4.sp,
        fontFeatureSettings = "tnum",
        color = TideColors.InkMuted,
    )
    val EditorialAction = TextStyle(
        fontFamily = TideMonoFamily,
        fontWeight = FontWeight.Medium,
        fontSize = 11.sp,
        letterSpacing = 1.4.sp,
        fontFeatureSettings = "tnum",
        color = TideColors.InkSecondary,
    )
    val SpecKey = TextStyle(
        fontFamily = TideMonoFamily,
        fontWeight = FontWeight.Normal,
        fontSize = 10.sp,
        letterSpacing = 1.6.sp,
        fontFeatureSettings = "tnum",
        color = TideColors.InkMuted,
    )
    val SpecValue = TextStyle(
        fontFamily = TideMonoFamily,
        fontWeight = FontWeight.Normal,
        fontSize = 12.sp,
        lineHeight = 17.sp,
        fontFeatureSettings = "tnum",
        color = TideColors.InkSecondary,
    )
    val NodeCountry = TextStyle(
        fontFamily = TideMonoFamily,
        fontWeight = FontWeight.SemiBold,
        fontSize = 15.sp,
        lineHeight = 18.sp,
        letterSpacing = 1.4.sp,
        fontFeatureSettings = "tnum",
        color = TideColors.Ink,
    )
    val NodeSeq = TextStyle(
        fontFamily = TideMonoFamily,
        fontWeight = FontWeight.Normal,
        fontSize = 13.sp,
        lineHeight = 18.sp,
        letterSpacing = 0.5.sp,
        fontFeatureSettings = "tnum",
        color = TideColors.InkMuted,
    )
    val Title = TextStyle(
        fontFamily = TideSansFamily,
        fontWeight = FontWeight.Medium,
        fontSize = 15.sp,
        lineHeight = 20.sp,
        color = TideColors.Ink,
    )
    val Body = TextStyle(
        fontFamily = TideSansFamily,
        fontWeight = FontWeight.Normal,
        fontSize = 13.5.sp,
        lineHeight = 19.sp,
        color = TideColors.Ink,
    )
    val BodyMuted = TextStyle(
        fontFamily = TideSansFamily,
        fontWeight = FontWeight.Normal,
        fontSize = 12.sp,
        lineHeight = 17.sp,
        color = TideColors.InkSecondary,
    )
    val Mono = TextStyle(
        fontFamily = TideMonoFamily,
        fontWeight = FontWeight.Normal,
        fontSize = 12.sp,
        lineHeight = 17.sp,
        fontFeatureSettings = "tnum",
        color = TideColors.Ink,
    )
    val MonoMetric = TextStyle(
        fontFamily = TideMonoFamily,
        fontWeight = FontWeight.Medium,
        fontSize = 18.sp,
        lineHeight = 22.sp,
        fontFeatureSettings = "tnum",
        color = TideColors.Ink,
    )
    val Caption = TextStyle(
        fontFamily = TideMonoFamily,
        fontWeight = FontWeight.Normal,
        fontSize = 10.5.sp,
        letterSpacing = 0.4.sp,
        fontFeatureSettings = "tnum",
        color = TideColors.InkMuted,
    )
    val NavLabel = TextStyle(
        fontFamily = TideSansFamily,
        fontWeight = FontWeight.Normal,
        fontSize = 10.sp,
        lineHeight = 12.sp,
        letterSpacing = 0.2.sp,
        color = TideColors.InkMuted,
    )
}

private val TideTypography = Typography(
    titleMedium = TideText.Title,
    bodyMedium = TideText.Body,
    bodySmall = TideText.BodyMuted,
    labelMedium = TideText.SectionLabel,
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
