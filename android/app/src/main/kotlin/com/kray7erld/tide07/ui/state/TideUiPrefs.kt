package com.kray7erld.tide07.ui.state

import android.content.Context
import com.kray7erld.tide07.ui.model.AppearanceConfig
import com.kray7erld.tide07.ui.model.PerAppProxyConfig
import com.kray7erld.tide07.ui.model.PerAppProxyMode
import com.kray7erld.tide07.ui.model.ThemeMode
import com.kray7erld.tide07.vpn.TunPlan

/**
 * Lightweight UI-only preferences (favorites & per-app TUN plan selection).
 * Never stores subscription URLs, credentials, or core domain files.
 */
class TideUiPrefs(context: Context) {
    private val prefs = context.applicationContext.getSharedPreferences(PREFS_NAME, Context.MODE_PRIVATE)

    fun loadFavoriteNodes(): Set<String> =
        prefs.getStringSet(KEY_FAVORITES, emptySet())?.toSet() ?: emptySet()

    fun toggleFavoriteNode(nodeName: String): Set<String> {
        val next = loadFavoriteNodes().toMutableSet()
        if (!next.add(nodeName)) next.remove(nodeName)
        prefs.edit().putStringSet(KEY_FAVORITES, next).apply()
        return next
    }

    fun loadPerAppConfig(): PerAppProxyConfig {
        val rawMode = prefs.getString(KEY_PER_APP_MODE, PerAppProxyMode.BYPASS.wire)
        val mode = PerAppProxyMode.parse(rawMode)
        val hasSplit = prefs.contains(KEY_PER_APP_BYPASS_PACKAGES) || prefs.contains(KEY_PER_APP_ONLY_PACKAGES)
        if (hasSplit) {
            val bypass = prefs.getStringSet(KEY_PER_APP_BYPASS_PACKAGES, emptySet())?.toSet() ?: emptySet()
            val only = prefs.getStringSet(KEY_PER_APP_ONLY_PACKAGES, emptySet())?.toSet() ?: emptySet()
            return PerAppProxyConfig(mode = mode, bypassPackages = bypass, onlyPackages = only)
        }
        val legacy = prefs.getStringSet(KEY_PER_APP_PACKAGES, emptySet())?.toSet() ?: emptySet()
        return when (rawMode) {
            PerAppProxyMode.BYPASS.wire -> PerAppProxyConfig(mode = PerAppProxyMode.BYPASS, bypassPackages = legacy)
            PerAppProxyMode.ONLY.wire -> PerAppProxyConfig(
                mode = PerAppProxyMode.ONLY,
                onlyPackages = legacy,
                legacyOnlyMode = true,
            )
            else -> PerAppProxyConfig(mode = PerAppProxyMode.BYPASS)
        }
    }

    fun savePerAppConfig(config: PerAppProxyConfig) {
        prefs.edit()
            .putString(KEY_PER_APP_MODE, config.mode.wire)
            .putStringSet(KEY_PER_APP_BYPASS_PACKAGES, config.bypassPackages)
            .putStringSet(KEY_PER_APP_ONLY_PACKAGES, config.onlyPackages)
            .remove(KEY_PER_APP_PACKAGES)
            .apply()
    }

    fun loadAppearanceConfig(): AppearanceConfig {
        val mode = ThemeMode.parse(prefs.getString(KEY_THEME_MODE, ThemeMode.SYSTEM.wire))
        val dynamicColor = prefs.getBoolean(KEY_DYNAMIC_COLOR, false)
        return AppearanceConfig(themeMode = mode, dynamicColor = dynamicColor)
    }

    fun saveAppearanceConfig(config: AppearanceConfig) {
        prefs.edit()
            .putString(KEY_THEME_MODE, config.themeMode.wire)
            .putBoolean(KEY_DYNAMIC_COLOR, config.dynamicColor)
            .apply()
    }

    /**
     * Builds the TUN plan for Android VpnService.
     * - Legacy v0.6.0 ONLY allowlist configs preserve `allowedPackages` (returning null if empty)
     *   until the user explicitly saves under the new dual-list model so upgrades never silently widen VPN scope.
     * - Under the dual-list model, bypass apps are excluded at the TUN layer while always-proxy apps
     *   enter TUN and are forced through PROXY via Concord PROCESS-NAME rules.
     */
    fun buildTunPlanJson(enableIpv6: Boolean): String? {
        val cfg = loadPerAppConfig()
        if (cfg.legacyOnlyMode) {
            val allowed = cfg.onlyPackages.filter { it.isNotBlank() }.sorted()
            if (allowed.isEmpty()) return null
            return TunPlan(enableIpv6 = enableIpv6, allowedPackages = allowed).toJson()
        }
        val bypass = cfg.bypassPackages.filter { it.isNotBlank() }.sorted()
        return TunPlan(enableIpv6 = enableIpv6, disallowedPackages = bypass).toJson()
    }

    companion object {
        private const val PREFS_NAME = "tide07_ui_prefs"
        private const val KEY_FAVORITES = "favorite_nodes"
        private const val KEY_PER_APP_MODE = "per_app_mode"
        private const val KEY_PER_APP_PACKAGES = "per_app_packages"
        private const val KEY_PER_APP_BYPASS_PACKAGES = "per_app_bypass_packages"
        private const val KEY_PER_APP_ONLY_PACKAGES = "per_app_only_packages"
        private const val KEY_THEME_MODE = "theme_mode"
        private const val KEY_DYNAMIC_COLOR = "dynamic_color"
    }
}
