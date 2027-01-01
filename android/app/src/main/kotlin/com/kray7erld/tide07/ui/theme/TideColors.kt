package com.kray7erld.tide07.ui.theme

import androidx.compose.runtime.Immutable
import androidx.compose.ui.graphics.Color

/**
 * Theme-adaptive semantic status colors (latency tiers, service probes, quota warnings).
 * Always independent of Material You wallpaper dynamic colors so status tiers stay unmistakable.
 */
@Immutable
data class TideSemanticColors(
    val success: Color,
    val successContainer: Color,
    val warning: Color,
    val warningContainer: Color,
)

/**
 * Tide07 — Restrained Material 3 Dark & Light Brand Palettes.
 * Dark: Cool charcoal surface ladder + #38BDF8 tidal primary.
 * Light: Neutral paper light surface ladder + #0369A1 tidal primary (aligned with desktop tokens.css).
 * UI screens should consume MaterialTheme.colorScheme for neutral/primary/error roles,
 * and TideTheme.semantic for Success / Warning semantic status pairs.
 */
object TideColors {
    // ── Dark Palette (Cool Charcoal) ─────────────────────────────────────────
    val SurfaceLowest = Color(0xFF090B0E)
    val Bg = Color(0xFF0D0F12)              // surface / background
    val SurfaceLow = Color(0xFF12151A)      // surfaceContainerLow
    val Surface = Color(0xFF171A20)         // surfaceContainer
    val SurfaceHigh = Color(0xFF1F242C)     // surfaceContainerHigh
    val SurfaceHighest = Color(0xFF262C36)  // surfaceContainerHighest

    val Ink = Color(0xFFF1F5F9)             // onSurface
    val InkSecondary = Color(0xFF94A3B8)    // onSurfaceVariant

    val Outline = Color(0xFF3B4352)         // outline
    val Rule = Color(0xFF262B35)            // outlineVariant

    val Accent = Color(0xFF38BDF8)          // primary
    val AccentInk = Color(0xFF06131A)       // onPrimary (>10:1 on #38BDF8)
    val PrimaryContainer = Color(0xFF0F293A)
    val OnPrimaryContainer = Color(0xFFBAE6FD)

    val SecondaryContainer = Color(0xFF1F242C)
    val OnSecondaryContainer = Color(0xFFF1F5F9)

    val Success = Color(0xFF34D399)         // < 80 ms / ok
    val SuccessContainer = Color(0xFF0F2922)
    val Warning = Color(0xFFFBBF24)         // 80–200 ms / restricted
    val WarningContainer = Color(0xFF29210E)
    val Danger = Color(0xFFF87171)
    val DangerContainer = Color(0xFF2B1416)

    // ── Light Palette (Neutral Paper Light) ──────────────────────────────────
    val LightSurfaceLowest = Color(0xFFFFFFFF)
    val LightBg = Color(0xFFF6F7F9)             // surface / background
    val LightSurfaceLow = Color(0xFFF0F3F7)     // surfaceContainerLow (inner cells / pills)
    val LightSurface = Color(0xFFFFFFFF)        // surfaceContainer (primary cards / floating nav)
    val LightSurfaceHigh = Color(0xFFE7ECF2)    // surfaceContainerHigh (inputs / secondary chips)
    val LightSurfaceHighest = Color(0xFFDCE3EC) // surfaceContainerHighest

    val LightInk = Color(0xFF111827)            // onSurface
    val LightInkSecondary = Color(0xFF526071)   // onSurfaceVariant

    val LightOutline = Color(0xFFB8C4D2)        // outline
    val LightRule = Color(0xFFE2E8F0)           // outlineVariant

    val LightAccent = Color(0xFF0369A1)         // primary (matches desktop --swiss-accent, 5.9:1 with white)
    val LightAccentInk = Color(0xFFFFFFFF)      // onPrimary
    val LightPrimaryContainer = Color(0xFFE0F2FE)
    val LightOnPrimaryContainer = Color(0xFF0C4A6E)

    val LightSecondaryContainer = Color(0xFFE7ECF2)
    val LightOnSecondaryContainer = Color(0xFF1E293B)

    val LightSuccess = Color(0xFF047857)        // < 80 ms / ok (4.87:1 on #E2F6EE, WCAG AA)
    val LightSuccessContainer = Color(0xFFE2F6EE)
    val LightWarning = Color(0xFFB45309)        // 80–200 ms / restricted
    val LightWarningContainer = Color(0xFFFEF3C7)
    val LightDanger = Color(0xFFDC2626)
    val LightDangerContainer = Color(0xFFFEE2E2)
    val LightOnDangerContainer = Color(0xFF991B1B)

    val DarkSemantic = TideSemanticColors(
        success = Success,
        successContainer = SuccessContainer,
        warning = Warning,
        warningContainer = WarningContainer,
    )

    val LightSemantic = TideSemanticColors(
        success = LightSuccess,
        successContainer = LightSuccessContainer,
        warning = LightWarning,
        warningContainer = LightWarningContainer,
    )
}
