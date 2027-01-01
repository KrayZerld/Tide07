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
        val mode = PerAppProxyMode.parse(prefs.getString(KEY_PER_APP_MODE, PerAppProxyMode.ALL.wire))
        val packages = prefs.getStringSet(KEY_PER_APP_PACKAGES, emptySet())?.toSet() ?: emptySet()
        return PerAppProxyConfig(mode = mode, packages = packages)
    }

    fun savePerAppConfig(config: PerAppProxyConfig) {
        prefs.edit()
            .putString(KEY_PER_APP_MODE, config.mode.wire)
            .putStringSet(KEY_PER_APP_PACKAGES, config.packages)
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

    /** Returns null when ONLY mode has an empty package allowlist (refuse to widen to all apps). */
    fun buildTunPlanJson(enableIpv6: Boolean): String? {
        val cfg = loadPerAppConfig()
        val sorted = cfg.packages.filter { it.isNotBlank() }.sorted()
        val plan = when (cfg.mode) {
            PerAppProxyMode.ALL -> TunPlan(enableIpv6 = enableIpv6)
            PerAppProxyMode.BYPASS -> TunPlan(enableIpv6 = enableIpv6, disallowedPackages = sorted)
            PerAppProxyMode.ONLY -> {
                if (sorted.isEmpty()) return null
                TunPlan(enableIpv6 = enableIpv6, allowedPackages = sorted)
            }
        }
        return plan.toJson()
    }

    companion object {
        private const val PREFS_NAME = "tide07_ui_prefs"
        private const val KEY_FAVORITES = "favorite_nodes"
        private const val KEY_PER_APP_MODE = "per_app_mode"
        private const val KEY_PER_APP_PACKAGES = "per_app_packages"
        private const val KEY_THEME_MODE = "theme_mode"
        private const val KEY_DYNAMIC_COLOR = "dynamic_color"
    }
}
