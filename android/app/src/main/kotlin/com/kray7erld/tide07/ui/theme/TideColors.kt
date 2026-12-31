package com.kray7erld.tide07.ui.theme

import androidx.compose.ui.graphics.Color

/**
 * Tide07 — Swedish Editorial Darkroom Palette (Nordic Matte Ink).
 * 1:1 mirror of desktop `src/index.css` & `src/shell/styles/tokens.css`.
 */
object TideColors {
    val Bg = Color(0xFF0C0C0B)
    val Darkroom = Color(0xFF090908)
    val Surface = Color(0xFF121210)
    val SurfaceAlt = Color(0xFF181816)
    val Hover = Color(0xFF1D1D1A)
    val Active = Color(0xFF252521)

    val Ink = Color(0xFFF0EFEA)
    val InkSecondary = Color(0xFFA8A69E)
    val InkMuted = Color(0xFF807E76)

    // Hairline structural rules (1.dp)
    val Rule = Color(0x18F0EFEA)        // rgba(240, 239, 234, 0.095)
    val RuleStrong = Color(0x3DF0EFEA)  // rgba(240, 239, 234, 0.24)
    val FloatBg = Color(0xF00E0E0D)
    val FloatBorder = Color(0x24F0EFEA)

    // Brand Identity — Tidal Blue
    // Mirror desktop distinction: --brand-signal (#0284C7) for dots/underlines/active rules,
    // --swiss-accent (#38BDF8) for darkroom legible text & waveform strokes.
    val BrandSignal = Color(0xFF0284C7)
    val BrandSignalSoft = Color(0x240284C7) // 14%
    val BrandSignalRule = Color(0x520284C7) // 32%

    val Accent = Color(0xFF38BDF8)
    val AccentInk = Color(0xFF0F1012)
    val AccentSoft = Color(0x2438BDF8)      // 14%
    val AccentBorder = Color(0x6B38BDF8)    // 42%
    val AccentRule = Color(0x5238BDF8)      // 32%

    // Semantic Status
    val Success = Color(0xFF45C4A5)
    val SuccessSoft = Color(0x2445C4A5)
    val Warning = Color(0xFFF2993A)
    val WarningSoft = Color(0x24F2993A)
    val Danger = Color(0xFFE56B63)
    val DangerSoft = Color(0x24E56B63)
    val DangerInk = Color(0xFFF7B8B3)
}
