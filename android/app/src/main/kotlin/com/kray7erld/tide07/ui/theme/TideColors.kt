package com.kray7erld.tide07.ui.theme

import androidx.compose.ui.graphics.Color

/**
 * Tide07 — Restrained Material 3 Dark Palette (Specification Exact Tokens).
 * Strict high-contrast cool charcoal ladder + fixed #38BDF8 tidal primary.
 * Semantic status colors (green/amber/red) are strictly limited to latency pills and status dots.
 */
object TideColors {
    // M3 Neutral Cool Charcoal Surface Ladder
    val SurfaceLowest = Color(0xFF090B0E)
    val Bg = Color(0xFF0D0F12)              // surface / background
    val SurfaceLow = Color(0xFF12151A)      // surfaceContainerLow (secondary groups, scrolled top bar)
    val Surface = Color(0xFF171A20)         // surfaceContainer (hero card, segmented track, floating nav, dialog)
    val SurfaceHigh = Color(0xFF1F242C)     // surfaceContainerHigh (chips, idle latency pill, disconnected FAB)
    val SurfaceHighest = Color(0xFF262C36)  // surfaceContainerHighest

    // Legacy aliases for unmigrated channels
    val Darkroom = SurfaceLowest
    val SurfaceAlt = SurfaceHigh
    val Hover = SurfaceHighest
    val Active = Color(0xFF2E3542)

    // Neutral Cool Ink
    val Ink = Color(0xFFF1F5F9)             // onSurface
    val InkSecondary = Color(0xFF94A3B8)    // onSurfaceVariant
    val InkMuted = Color(0xFF64748B)

    // Borders & Hairlines
    val Outline = Color(0xFF3B4352)         // outline
    val Rule = Color(0xFF262B35)            // outlineVariant (1dp dividers, floating nav & chip borders)
    val RuleStrong = Color(0xFF333A47)
    val FloatBg = Color(0xF5171A20)
    val FloatBorder = Color(0xFF262B35)

    // Fixed Tidal Blue Primary Tokens
    val BrandSignal = Color(0xFF38BDF8)
    val BrandSignalSoft = Color(0x2638BDF8)
    val BrandSignalRule = Color(0x5238BDF8)

    val Accent = Color(0xFF38BDF8)          // primary (connected FAB, active pill, waveform stroke)
    val AccentInk = Color(0xFF06131A)       // onPrimary (>10:1 on #38BDF8)
    val PrimaryContainer = Color(0xFF0F293A)// active node highlight, bottom nav selected pill
    val OnPrimaryContainer = Color(0xFFBAE6FD)

    val SecondaryContainer = Color(0xFF1F242C)
    val OnSecondaryContainer = Color(0xFFF1F5F9)

    val AccentSoft = Color(0x2638BDF8)
    val AccentBorder = Color(0x6638BDF8)
    val AccentRule = Color(0x5238BDF8)

    // Semantic Status Pairs (strictly for latency pills & status dots)
    val Success = Color(0xFF34D399)         // < 80 ms / ok
    val SuccessSoft = Color(0x2434D399)
    val SuccessContainer = Color(0xFF0F2922)
    val OnSuccessContainer = Color(0xFF34D399)

    val Warning = Color(0xFFFBBF24)         // 80–200 ms / restricted
    val WarningSoft = Color(0x24FBBF24)
    val WarningContainer = Color(0xFF29210E)
    val OnWarningContainer = Color(0xFFFBBF24)

    val Danger = Color(0xFFF87171)          // timeout / offline / error
    val DangerSoft = Color(0x24F87171)
    val DangerContainer = Color(0xFF2B1416)
    val DangerInk = Color(0xFFF87171)
}
