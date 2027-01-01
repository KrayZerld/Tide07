package com.kray7erld.tide07.vpn

import org.json.JSONObject

internal data class VpnNotificationContent(
    val title: String,
    val text: String,
    val showStopAction: Boolean,
)

internal class VpnNotificationTracker {
    private var phase: String = "Starting"
    private var mode: String = "RULE"
    private var profileKey: String? = null
    private var profileLabel: String? = null
    private var primaryGroupName: String? = null
    private var selectedNode: String? = null
    private var version = 0L

    @Synchronized fun groupVersion(): Long = version

    fun applySelectionCommand(command: JSONObject): VpnNotificationContent? {
        if (command.optString("cmd") != "selectProxyNode") return null
        val group = command.opt("group") as? String ?: return null
        val node = command.opt("node") as? String ?: return null
        return applySelectProxy(group, node)
    }

    @Synchronized
    fun prepareForStart(snapshot: JSONObject? = null): VpnNotificationContent {
        if (snapshot != null) applyStateJson(snapshot)
        version++
        phase = "Starting"
        selectedNode = null
        primaryGroupName = null
        return renderLocked()
    }

    @Synchronized
    fun markStopping(): VpnNotificationContent {
        phase = "Stopping"
        return renderLocked()
    }

    @Synchronized
    fun current(): VpnNotificationContent = renderLocked()

    @Synchronized
    fun applyStateJson(json: JSONObject): VpnNotificationContent {
        val nextPhase = json.optString("phase").takeIf { it.isNotBlank() }
        if (nextPhase != null) phase = nextPhase

        json.optJSONObject("settings")?.optString("proxyMode")?.takeIf { it.isNotBlank() }?.let { raw ->
            mode = when (raw.lowercase()) {
                "global" -> "GLOBAL"
                "direct" -> "DIRECT"
                else -> "RULE"
            }
        }

        val poolMode = json.optBoolean("poolMode", false)
        val activeId = json.optString("activeProfileId").takeIf { it.isNotBlank() && it != "null" }
        val nextProfileKey = if (poolMode) "pool" else activeId
        if (nextProfileKey != profileKey) {
            version++
            profileKey = nextProfileKey
            selectedNode = null
            primaryGroupName = null
        }

        profileLabel = if (poolMode) {
            "聚合池"
        } else if (activeId != null) {
            findProfileName(json, activeId)
        } else {
            null
        }
        return renderLocked()
    }

    @Synchronized
    fun applyProxyGroupsReply(reply: JSONObject, expectedVersion: Long = groupVersion()): VpnNotificationContent? {
        if (expectedVersion != version) return null
        if (!reply.optBoolean("ok", false)) return null
        val data = reply.optJSONObject("data") ?: return null
        val primary = data.optString("primaryGroupName").takeIf { it.isNotBlank() && it != "null" }
        val groups = data.optJSONArray("groups") ?: return null
        var chosenGroup: String? = primary
        var chosenNow: String? = null
        for (i in 0 until groups.length()) {
            val g = groups.optJSONObject(i) ?: continue
            val name = g.optString("name").takeIf { it.isNotBlank() } ?: continue
            val now = g.optString("now").takeIf { it.isNotBlank() && it != "null" }
            if (primary != null && name == primary) {
                chosenNow = now
                break
            }
            if (chosenGroup == null && now != null) {
                chosenGroup = name
                chosenNow = now
            }
        }
        if (chosenGroup == primaryGroupName && chosenNow == selectedNode) return null
        primaryGroupName = chosenGroup
        selectedNode = chosenNow
        return renderLocked()
    }

    @Synchronized
    fun applySelectProxy(group: String, proxy: String): VpnNotificationContent? {
        if (proxy.isBlank()) return null
        val primary = primaryGroupName
        if (primary != null && group.isNotBlank() && group != primary) return null
        if (primary == null && group.isNotBlank()) primaryGroupName = group
        version++
        if (selectedNode == proxy) return null
        selectedNode = proxy
        return renderLocked()
    }

    private fun findProfileName(json: JSONObject, activeId: String): String? {
        val arr = json.optJSONArray("profiles") ?: return null
        for (i in 0 until arr.length()) {
            val item = arr.optJSONObject(i) ?: continue
            if (item.optString("id") == activeId) {
                return item.optString("name").takeIf { it.isNotBlank() }
            }
        }
        return null
    }

    private fun renderLocked(): VpnNotificationContent {
        val normalizedPhase = phase.lowercase()
        if (normalizedPhase == "starting") {
            return VpnNotificationContent(
                title = "Tide07 · 正在连接",
                text = profileLabel?.let { "$it · 正在建立通道" } ?: "正在建立加密通道",
                showStopAction = true,
            )
        }
        if (normalizedPhase == "stopping") {
            return VpnNotificationContent(
                title = "Tide07 · 正在断开",
                text = "正在关闭通道",
                showStopAction = false,
            )
        }

        val title = "Tide07 · $mode"
        val profile = profileLabel
        val node = selectedNode
        val text = when {
            mode == "DIRECT" -> if (profile != null) "直连模式 · $profile" else "直连模式"
            node != null && profile != null -> "$node · $profile"
            node != null -> node
            profile != null -> "$profile · 已连接"
            else -> "VPN 已连接"
        }
        return VpnNotificationContent(
            title = title,
            text = text,
            showStopAction = true,
        )
    }
}
