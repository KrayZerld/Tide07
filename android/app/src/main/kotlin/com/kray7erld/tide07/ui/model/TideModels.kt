package com.kray7erld.tide07.ui.model

import org.json.JSONArray
import org.json.JSONObject
import java.util.Locale

enum class TideChannel(val code: String, val label: String, val shortLabel: String) {
    CONSOLE("01", "CONSOLE", "控制台"),
    PROXIES("02", "PROXIES", "节点"),
    PROFILES("03", "PROFILES", "订阅"),
    CONNECTIONS("04", "CONNECTIONS", "连接"),
    CONFIGS("05", "CONFIGS", "配置"),
}

enum class CorePhase(val wire: String, val display: String) {
    UNINITIALIZED("uninitialized", "INIT"),
    CORE_READY("coreReady", "IDLE"),
    STANDBY("standby", "STANDBY"),
    STARTING("starting", "CONNECTING"),
    RUNNING("running", "RUNNING"),
    STOPPING("stopping", "STOPPING"),
    FAULTED("faulted", "FAULTED");

    val isLive: Boolean get() = this == STANDBY || this == RUNNING
    val isBusy: Boolean get() = this == STARTING || this == STOPPING

    companion object {
        fun parse(raw: String?): CorePhase =
            entries.firstOrNull { it.wire.equals(raw, ignoreCase = true) } ?: UNINITIALIZED
    }
}

enum class TunnelMode(val wire: String, val label: String) {
    RULE("rule", "RULE"),
    GLOBAL("global", "GLOBAL"),
    DIRECT("direct", "DIRECT");

    companion object {
        fun parse(raw: String?): TunnelMode =
            entries.firstOrNull { it.wire.equals(raw, ignoreCase = true) } ?: RULE
    }
}

data class SubscriptionUserInfo(
    val upload: Long = 0L,
    val download: Long = 0L,
    val total: Long = 0L,
    val expire: Long? = null,
) {
    val used: Long get() = (upload + download).coerceAtLeast(0L)
    val usageFraction: Float
        get() = if (total > 0L) (used.toDouble() / total.toDouble()).toFloat().coerceIn(0f, 1f) else 0f
}

data class ProfileSummary(
    val id: String,
    val name: String,
    val hasUrl: Boolean = false,
    val host: String? = null,
    val updatedAt: Long? = null,
    val warningCount: Int = 0,
    val proxyCount: Int = 0,
    val poolEnabled: Boolean = true,
    val userInfo: SubscriptionUserInfo? = null,
)

enum class ThemeMode(val wire: String, val label: String) {
    SYSTEM("system", "跟随系统"),
    LIGHT("light", "浅色"),
    DARK("dark", "深色");

    companion object {
        fun parse(raw: String?): ThemeMode = entries.firstOrNull { it.wire == raw } ?: SYSTEM
    }
}

data class AppearanceConfig(
    val themeMode: ThemeMode = ThemeMode.SYSTEM,
    val dynamicColor: Boolean = false,
)

data class CoreSettingsDto(
    val proxyMode: TunnelMode = TunnelMode.RULE,
    val ipv6Enabled: Boolean = false,
    val serviceCheckIds: List<String> = emptyList(),
    val directRules: List<String> = emptyList(),
    val proxyRules: List<String> = emptyList(),
    val bypassApps: List<String> = emptyList(),
    val alwaysProxyApps: List<String> = emptyList(),
)

data class GeoStatusDto(
    val mmdbPresent: Boolean = false,
    val mmdbSizeBytes: Long = 0L,
    val mmdbUpdatedAtMs: Long? = null,
    val geositePresent: Boolean = false,
    val geositeSizeBytes: Long = 0L,
    val geositeUpdatedAtMs: Long? = null,
    val rulesetPresent: Boolean = false,
    val rulesetSizeBytes: Long = 0L,
    val rulesetUpdatedAtMs: Long? = null,
    val rulesetRevision: Long? = null,
    val rulesetRuleCount: Int? = null,
    val pendingRestart: Boolean = false,
    val lastUpdatedAt: Long? = null,
)

data class TrafficSample(
    val up: Long = 0L,
    val down: Long = 0L,
    val upTotal: Long = 0L,
    val downTotal: Long = 0L,
)

data class TrafficState(
    val current: TrafficSample = TrafficSample(),
    val upHistory: List<Long> = emptyList(),
    val downHistory: List<Long> = emptyList(),
)

data class TideSnapshot(
    val connectedToService: Boolean = false,
    val phase: CorePhase = CorePhase.UNINITIALIZED,
    val revision: Long = -1L,
    val lastError: String? = null,
    val appVersion: String = "0.6.0",
    val sdkInt: Int = 0,
    val poolMode: Boolean = false,
    val activeProfileId: String? = null,
    val profiles: List<ProfileSummary> = emptyList(),
    val settings: CoreSettingsDto = CoreSettingsDto(),
    val geo: GeoStatusDto = GeoStatusDto(),
    val sessionActive: Boolean = false,
    val tunGeneration: Long = 0L,
)

data class ProxyNodeItem(
    val name: String,
    val type: String = "",
)

data class ProxyGroupInfo(
    val name: String,
    val type: String = "",
    val now: String = "",
    val all: List<String> = emptyList(),
    val nodeTypes: Map<String, String> = emptyMap(),
)

data class ProxyGroupsResult(val primaryGroupName: String?, val groups: List<ProxyGroupInfo>) {
    fun selectionPath(): List<String> {
        val byName = groups.associateBy { it.name }
        val path = linkedSetOf<String>()
        var name = primaryGroupName
        while (!name.isNullOrBlank() && path.add(name)) name = byName[name]?.now
        return path.toList()
    }
}

enum class DelayEnd { Completed, Cancelled, Failed, Incomplete }

data class DelayTestState(
    val end: DelayEnd? = null,
    val repairing: Boolean = false,
    val requestId: String = "",
    val seq: Long = 0,
    val total: Int = 0,
    val completed: Int = 0,
    val group: String? = null,
    val activeNodes: Set<String> = emptySet(),
    val received: Set<String> = emptySet(),
    val sortSnapshot: Map<String, Int> = emptyMap(),
    val runId: Long? = null,
    val running: Boolean = false,
    val delays: Map<String, Int> = emptyMap(), // -1 timeout, -2 failure, >=0 ms
    val error: String? = null,
) {
    fun finish(reason: DelayEnd) = copy(
        running = false, repairing = false, activeNodes = emptySet(), end = reason,
    )

    fun currentDelay(node: String): Int? = delays[node].takeIf { node in received }

    fun historyLabel(node: String): String? {
        if (node in received) return null
        val ms = sortSnapshot[node] ?: return null
        return when (ms) {
            -1 -> "上次超时"
            -2 -> "上次失败"
            else -> "上次 $ms ms"
        }
    }
}

data class ExitIpInfo(
    val viaTunnel: Boolean = false,
    val ip: String = "",
    val country: String = "",
    val region: String = "",
    val city: String = "",
    val location: String = "",
    val org: String = "",
    val ipType: String = "",
    val purityLevel: String = "",
    val latencyMs: Long? = null,
    val viaProxy: Boolean = false,
)

data class ServiceProbeItem(
    val id: String,
    val name: String,
    val ok: Boolean,
    val status: String = "",
    val region: String = "",
    val statusCode: Int? = null,
    val latencyMs: Long? = null,
    val viaTunnel: Boolean = false,
    val error: String? = null,
)

data class ServiceProbeState(
    val requestId: String = "",
    val runId: Long? = null,
    val seq: Long = 0,
    val targets: List<String> = emptyList(),
    val completed: Int = 0,
    val total: Int = 0,
    val running: Boolean = false,
    val items: Map<String, ServiceProbeItem> = emptyMap(),
    val received: Set<String> = emptySet(),
)

data class ConnectionItem(
    val id: String,
    val host: String,
    val destinationIp: String = "",
    val destinationPort: String = "",
    val network: String = "",
    val rule: String = "",
    val rulePayload: String = "",
    val chains: List<String> = emptyList(),
    val upload: Long = 0L,
    val download: Long = 0L,
    val processPath: String = "",
    val uid: Int? = null,
)

data class ConnectionsPageState(
    val items: List<ConnectionItem> = emptyList(),
    val total: Int = 0,
    val totalCount: Int = 0,
    val truncated: Boolean = false,
    val loading: Boolean = false,
    val query: String = "",
    // Offset counts raw rows, including duplicate IDs across moving pages.
    val loaded: Int = items.size,
) {
    val hasMore: Boolean get() = loaded in 1 until total

    fun shouldAutoPage(attempts: Int, previousOffset: Int): Boolean =
        hasMore && !loading && attempts < 4 && previousOffset != loaded

    fun orderedLike(previous: ConnectionsPageState): ConnectionsPageState {
        if (previous.items.isEmpty()) return this
        val latest = items.associateByTo(linkedMapOf<String, ConnectionItem>()) { it.id }
        val ordered = previous.items.mapNotNull { latest.remove(it.id) } + latest.values
        return copy(items = ordered)
    }

    fun mergePage(page: ConnectionsPageState): ConnectionsPageState {
        val byId = items.associateByTo(linkedMapOf<String, ConnectionItem>()) { it.id }
        page.items.associateByTo(byId) { it.id }
        return page.copy(items = byId.values.toList(), loaded = loaded + page.items.size)
    }
}

internal fun ConnectionItem.matchesRoute(filter: String): Boolean {
    val direct = chains.any { it.trim().equals("DIRECT", ignoreCase = true) }
    return when (filter) {
        "DIRECT" -> direct
        "PROXY" -> !direct
        else -> true
    }
}

internal fun String.isRuleHost(): Boolean {
    val host = trim().lowercase()
    return host !in setOf("unknown", "null", "undefined", "none", "n/a", "0.0.0.0", "::", "[::]") &&
        host.any { it.isLetterOrDigit() } &&
        host.all { it.isLetterOrDigit() || it in ".-_:[]" }
}

data class LogEntryItem(
    val seq: Long,
    val level: String,
    val payload: String,
    val time: String = "",
)

enum class PerAppProxyMode(val wire: String, val label: String) {
    BYPASS("bypass", "绕过代理"),
    ONLY("only", "始终代理");

    companion object {
        fun parse(raw: String?): PerAppProxyMode =
            entries.firstOrNull { it.wire == raw } ?: BYPASS
    }
}

data class PerAppProxyConfig(
    val mode: PerAppProxyMode = PerAppProxyMode.BYPASS,
    val bypassPackages: Set<String> = emptySet(),
    val onlyPackages: Set<String> = emptySet(),
    val legacyOnlyMode: Boolean = false,
) {
    val activePackages: Set<String>
        get() = when (mode) {
            PerAppProxyMode.BYPASS -> bypassPackages
            PerAppProxyMode.ONLY -> onlyPackages
        }

    fun withPackagesFor(targetMode: PerAppProxyMode, packages: Set<String>): PerAppProxyConfig =
        when (targetMode) {
            PerAppProxyMode.BYPASS -> copy(mode = targetMode, bypassPackages = packages)
            PerAppProxyMode.ONLY -> copy(mode = targetMode, onlyPackages = packages)
        }
}

data class UiToast(
    val message: String,
    val isError: Boolean = false,
    val id: Long = System.nanoTime(),
)

object TideParsers {
    private fun JSONObject.textOrEmpty(key: String): String =
        opt(key)?.takeUnless { it == JSONObject.NULL || it == "null" }?.toString().orEmpty()

    fun parseSnapshot(json: JSONObject): TideSnapshot {
        val settingsObj = json.optJSONObject("settings")
        val settings = if (settingsObj != null) {
            CoreSettingsDto(
                proxyMode = TunnelMode.parse(settingsObj.textOrEmpty("proxyMode")),
                ipv6Enabled = settingsObj.optBoolean("ipv6Enabled", false),
                serviceCheckIds = settingsObj.optJSONArray("serviceCheckIds").toStringList(),
                directRules = settingsObj.optJSONArray("directRules").toStringList(),
                proxyRules = settingsObj.optJSONArray("proxyRules").toStringList(),
                bypassApps = settingsObj.optJSONArray("bypassApps").toStringList(),
                alwaysProxyApps = settingsObj.optJSONArray("alwaysProxyApps").toStringList(),
            )
        } else {
            CoreSettingsDto()
        }

        val profilesArr = json.optJSONArray("profiles")
        val profiles = buildList {
            if (profilesArr != null) {
                for (i in 0 until profilesArr.length()) {
                    val p = profilesArr.optJSONObject(i) ?: continue
                    val ui = p.optJSONObject("userInfo")?.let {
                        SubscriptionUserInfo(
                            upload = it.optLong("upload", 0L),
                            download = it.optLong("download", 0L),
                            total = it.optLong("total", 0L),
                            expire = if (it.has("expire") && !it.isNull("expire")) it.optLong("expire") else null,
                        )
                    }
                    add(
                        ProfileSummary(
                            id = p.textOrEmpty("id"),
                            name = p.textOrEmpty("name"),
                            hasUrl = p.optBoolean("hasUrl", false),
                            host = p.textOrEmpty("host").takeIf { it.isNotBlank() },
                            updatedAt = if (p.has("updatedAt") && !p.isNull("updatedAt")) p.optLong("updatedAt") else null,
                            warningCount = p.optInt("warningCount", 0),
                            proxyCount = p.optInt("proxyCount", 0),
                            poolEnabled = p.optBoolean("enabledInPool", p.optBoolean("poolEnabled", true)),
                            userInfo = ui,
                        )
                    )
                }
            }
        }

        val geoObj = json.optJSONObject("geo")
        val geo = if (geoObj != null) {
            val mmdbObj = geoObj.optJSONObject("mmdb")
            val geositeObj = geoObj.optJSONObject("geosite")
            val rules = geoObj.optJSONObject("ruleset")
            GeoStatusDto(
                mmdbPresent = mmdbObj?.optBoolean("exists", false)
                    ?: geoObj.optBoolean("mmdbPresent", geoObj.optBoolean("countryMmdbExists", false)),
                mmdbSizeBytes = mmdbObj?.optLong("sizeBytes", 0L) ?: 0L,
                mmdbUpdatedAtMs = mmdbObj?.takeIf { it.has("updatedAtMs") && !it.isNull("updatedAtMs") }
                    ?.optLong("updatedAtMs"),
                geositePresent = geositeObj?.optBoolean("exists", false)
                    ?: geoObj.optBoolean("geositePresent", geoObj.optBoolean("geoSiteExists", false)),
                geositeSizeBytes = geositeObj?.optLong("sizeBytes", 0L) ?: 0L,
                geositeUpdatedAtMs = geositeObj?.takeIf { it.has("updatedAtMs") && !it.isNull("updatedAtMs") }
                    ?.optLong("updatedAtMs"),
                rulesetPresent = rules?.optBoolean("exists") == true,
                rulesetSizeBytes = rules?.optLong("sizeBytes") ?: 0L,
                rulesetUpdatedAtMs = rules?.optLong("updatedAtMs", -1)?.takeIf { it >= 0 },
                rulesetRevision = geoObj.optLong("rulesetRevision", -1).takeIf { it >= 0 },
                rulesetRuleCount = geoObj.optInt("rulesetRuleCount", -1).takeIf { it >= 0 },
                pendingRestart = geoObj.optBoolean("pendingRestart", false),
                lastUpdatedAt = if (geoObj.has("lastUpdatedAt") && !geoObj.isNull("lastUpdatedAt")) geoObj.optLong("lastUpdatedAt") else null,
            )
        } else {
            GeoStatusDto()
        }

        val statsObj = json.optJSONObject("stats")
        val interception = json.optJSONObject("activeInterception")
        val appInfo = json.optJSONObject("appInfo")

        return TideSnapshot(
            connectedToService = true,
            phase = CorePhase.parse(json.textOrEmpty("phase")),
            revision = json.optLong("revision", -1L),
            lastError = json.textOrEmpty("lastError").takeIf { it.isNotBlank() && it != "null" },
            appVersion = appInfo?.textOrEmpty("version").takeIf { !it.isNullOrBlank() } ?: "0.6.0",
            sdkInt = json.optInt("sdkInt", 0),
            poolMode = json.optBoolean("poolMode", false),
            activeProfileId = json.textOrEmpty("activeProfileId").takeIf { it.isNotBlank() && it != "null" },
            profiles = profiles,
            settings = settings,
            geo = geo,
            sessionActive = statsObj?.optBoolean("sessionActive", false) ?: false,
            tunGeneration = interception?.optLong("generation", 0L) ?: 0L,
        )
    }

    fun parseTraffic(json: JSONObject): TrafficSample {
        return TrafficSample(
            up = json.optLong("up", json.optLong("upBytesPerSec", 0L)),
            down = json.optLong("down", json.optLong("downBytesPerSec", 0L)),
            upTotal = json.optLong("upTotal", json.optLong("uploadTotal", 0L)),
            downTotal = json.optLong("downTotal", json.optLong("downloadTotal", 0L)),
        )
    }

    fun proxyGroupsResult(data: JSONObject) = ProxyGroupsResult(
        data.textOrEmpty("primaryGroupName").takeUnless { it.isBlank() || it == "null" },
        parseProxyGroups(data),
    )

    fun parseProxyGroups(data: JSONObject): List<ProxyGroupInfo> {
        val groupsArr = data.optJSONArray("groups") ?: return emptyList()
        val nodeTypes = mutableMapOf<String, String>()
        val nodesArr = data.optJSONArray("nodes")
        if (nodesArr != null) {
            for (i in 0 until nodesArr.length()) {
                val item = nodesArr.optJSONObject(i) ?: continue
                val key = item.textOrEmpty("name")
                val t = item.textOrEmpty("type")
                if (key.isNotBlank() && t.isNotBlank()) nodeTypes[key] = t
            }
        }
        val proxiesObj = data.optJSONObject("proxies")
        if (proxiesObj != null) {
            val keys = proxiesObj.keys()
            while (keys.hasNext()) {
                val key = keys.next()
                val item = proxiesObj.optJSONObject(key)
                val t = item?.textOrEmpty("type").orEmpty()
                if (t.isNotBlank()) nodeTypes[key] = t
            }
        }
        return buildList {
            for (i in 0 until groupsArr.length()) {
                val g = groupsArr.optJSONObject(i) ?: continue
                val name = g.textOrEmpty("name")
                if (name.isBlank()) continue
                add(
                    ProxyGroupInfo(
                        name = name,
                        type = g.textOrEmpty("type"),
                        now = g.textOrEmpty("now"),
                        all = g.optJSONArray("all").toStringList(),
                        nodeTypes = nodeTypes,
                    )
                )
            }
        }
    }

    fun parseConnectionsPage(data: JSONObject, query: String): ConnectionsPageState {
        val arr = data.optJSONArray("items")
        val items = buildList {
            if (arr != null) {
                for (i in 0 until arr.length()) {
                    val obj = arr.optJSONObject(i) ?: continue
                    val meta = obj.optJSONObject("metadata") ?: obj
                    val host = meta.textOrEmpty("host").ifBlank { meta.textOrEmpty("destinationIP") }
                    add(
                        ConnectionItem(
                            id = obj.textOrEmpty("id"),
                            host = host.ifBlank { "unknown" },
                            destinationIp = meta.textOrEmpty("destinationIP"),
                            destinationPort = meta.textOrEmpty("destinationPort"),
                            network = meta.textOrEmpty("network"),
                            rule = obj.textOrEmpty("rule"),
                            rulePayload = obj.textOrEmpty("rulePayload"),
                            chains = obj.optJSONArray("chains").toStringList(),
                            upload = obj.optLong("upload", 0L),
                            download = obj.optLong("download", 0L),
                            processPath = meta.textOrEmpty("processPath").ifBlank { meta.textOrEmpty("process") },
                            uid = if (meta.has("uid") && !meta.isNull("uid")) meta.optInt("uid", -1).takeIf { it >= 0 } else null,
                        )
                    )
                }
            }
        }
        return ConnectionsPageState(
            items = items,
            total = data.optInt("total", items.size),
            totalCount = data.optInt("totalCount", items.size),
            truncated = data.optBoolean("truncated", false),
            loading = false,
            query = query,
        )
    }

    fun parseLogs(data: JSONObject): Pair<List<LogEntryItem>, Long> {
        val arr = data.optJSONArray("items")
        val latestSeq = data.optLong("latestSeq", 0L)
        val items = buildList {
            if (arr != null) {
                for (i in 0 until arr.length()) {
                    val row = arr.optJSONObject(i) ?: continue
                    val seq = row.optLong("seq", 0L)
                    val entry = row.optJSONObject("entry")
                    if (entry != null) {
                        add(
                            LogEntryItem(
                                seq = seq,
                                level = entry.textOrEmpty("type").ifBlank { entry.textOrEmpty("level").ifBlank { "info" } }.uppercase(Locale.US),
                                payload = entry.textOrEmpty("payload").ifBlank { entry.textOrEmpty("message") },
                                time = entry.textOrEmpty("time"),
                            )
                        )
                    } else {
                        add(
                            LogEntryItem(
                                seq = seq,
                                level = row.textOrEmpty("level").ifBlank { "INFO" }.uppercase(Locale.US),
                                payload = row.textOrEmpty("entry"),
                            )
                        )
                    }
                }
            }
        }
        return items to latestSeq
    }

    fun parseExitIp(data: JSONObject): ExitIpInfo {
        val info = data.optJSONObject("info") ?: data
        val org = info.textOrEmpty("asnOrg")
            .ifBlank { info.textOrEmpty("org") }
            .ifBlank { info.textOrEmpty("isp") }
        val country = info.textOrEmpty("country").ifBlank { info.textOrEmpty("countryCode") }
        val region = info.textOrEmpty("region")
        val city = info.textOrEmpty("city")
        val location = info.textOrEmpty("location").ifBlank {
            listOf(country, region, city)
                .filter { it.isNotBlank() }
                .distinct()
                .joinToString(" · ")
        }
        return ExitIpInfo(
            viaProxy = data.optBoolean("viaProxy", false),
            viaTunnel = data.optBoolean("viaTunnel", false),
            ip = info.textOrEmpty("ip"),
            country = country,
            region = region,
            city = city,
            location = location,
            org = org,
            ipType = info.textOrEmpty("ipType"),
            purityLevel = info.textOrEmpty("purityLevel"),
            latencyMs = if (info.has("latencyMs") && !info.isNull("latencyMs")) info.optLong("latencyMs") else null,
        )
    }

    fun parseServiceProbes(data: Any?): List<ServiceProbeItem> {
        val arr = when (data) {
            is JSONArray -> data
            is JSONObject -> data.optJSONArray("items") ?: data.optJSONArray("results")
            else -> null
        } ?: return emptyList()
        return buildList {
            for (i in 0 until arr.length()) {
                val obj = arr.optJSONObject(i) ?: continue
                val status = obj.textOrEmpty("status")
                val ok = if (obj.has("ok")) {
                    obj.optBoolean("ok", false)
                } else if (obj.has("reachable")) {
                    obj.optBoolean("reachable", false)
                } else {
                    status.equals("available", ignoreCase = true) ||
                        status.equals("originals-only", ignoreCase = true)
                }
                val err = obj.textOrEmpty("error")
                    .ifBlank { obj.textOrEmpty("detail") }
                    .takeIf { it.isNotBlank() && it != "null" }
                add(
                    ServiceProbeItem(
                        id = obj.textOrEmpty("id"),
                        name = obj.textOrEmpty("name").ifBlank { obj.textOrEmpty("id") },
                        ok = ok,
                        status = status,
                        region = obj.textOrEmpty("region"),
                        statusCode = if (obj.has("statusCode") && !obj.isNull("statusCode")) obj.optInt("statusCode") else null,
                        latencyMs = if (obj.has("latencyMs") && !obj.isNull("latencyMs")) obj.optLong("latencyMs") else null,
                        viaTunnel = obj.optBoolean("viaTunnel", false),
                        error = err,
                    )
                )
            }
        }
    }

    private fun JSONObject.matchesBatch(request: String, run: Long?, seq: Long, completed: Int): Boolean =
        request.isNotBlank() && textOrEmpty("requestId") == request &&
            optLong("runId") > 0 && (run == null || optLong("runId") == run) &&
            optLong("seq") > seq && optInt("completed") in completed..optInt("total")

    fun mergeDelay(st: DelayTestState, batch: JSONObject): DelayTestState {
        if (!st.running || st.repairing || !batch.matchesBatch(st.requestId, st.runId, st.seq, st.completed)) return st
        val changes = mutableMapOf<String, Int>()
        val rows = batch.optJSONArray("items")
        if (rows != null) for (i in 0 until rows.length()) {
            val item = rows.optJSONObject(i) ?: continue
            val name = item.textOrEmpty("name")
            if (name.isNotBlank()) changes[name] = item.optInt("delayMs", -2)
        }
        val done = batch.optBoolean("done") || batch.optBoolean("cancelled")
        val received = st.received + changes.keys
        val repair = done && !batch.optBoolean("cancelled") && received.size < batch.optInt("completed")
        return st.copy(
            runId = batch.optLong("runId"), seq = batch.optLong("seq"),
            total = batch.optInt("total"), completed = batch.optInt("completed"),
            activeNodes = if (done) emptySet() else batch.optJSONArray("active").toStringList().toSet(),
            delays = st.delays + changes, received = received,
            running = !done || repair, repairing = repair,
            end = when {
                !done || repair -> null
                batch.optBoolean("cancelled") -> DelayEnd.Cancelled
                received.size < batch.optInt("total") -> DelayEnd.Incomplete
                else -> DelayEnd.Completed
            },
        )
    }

    fun delayPage(page: JSONObject, run: Long, offset: Int, total: Int): Map<String, Int>? {
        if (page.optLong("runId") != run || page.optInt("offset", -1) != offset ||
            page.optInt("total") != total) return null
        val rows = page.optJSONArray("items") ?: return null
        if (rows.length() !in 1..(total - offset)) return null
        val result = mutableMapOf<String, Int>()
        for (i in 0 until rows.length()) {
            val row = rows.optJSONObject(i) ?: return null
            val name = row.textOrEmpty("name")
            if (name.isBlank() || name in result) return null
            result[name] = row.optInt("delayMs", -2)
        }
        return result
    }

    fun mergeService(st: ServiceProbeState, batch: JSONObject): ServiceProbeState {
        if (!st.running || !batch.matchesBatch(st.requestId, st.runId, st.seq, st.completed)) return st
        val targets = batch.optJSONArray("targets").toStringList().ifEmpty { st.targets }
        val rows = parseServiceProbes(batch).associateBy { it.id }
        val done = batch.optBoolean("done") || batch.optBoolean("cancelled")
        return st.copy(
            runId = batch.optLong("runId"), seq = batch.optLong("seq"),
            targets = targets, completed = batch.optInt("completed"), total = batch.optInt("total"),
            items = (st.items + rows).filterKeys { it in targets }, received = st.received + rows.keys,
            running = !done,
        )
    }

    fun JSONArray?.toStringList(): List<String> {
        if (this == null) return emptyList()
        return buildList(length()) {
            for (i in 0 until length()) {
                val v = opt(i)?.takeUnless { it == JSONObject.NULL || it == "null" }?.toString().orEmpty()
                if (v.isNotBlank()) add(v)
            }
        }
    }
}

object TideFormat {
    fun bytes(value: Long): String {
        val v = value.coerceAtLeast(0L).toDouble()
        return when {
            v >= 1024.0 * 1024.0 * 1024.0 -> String.format(Locale.US, "%.2f GB", v / (1024.0 * 1024.0 * 1024.0))
            v >= 1024.0 * 1024.0 -> String.format(Locale.US, "%.1f MB", v / (1024.0 * 1024.0))
            v >= 1024.0 -> String.format(Locale.US, "%.1f KB", v / 1024.0)
            else -> "${value.coerceAtLeast(0L)} B"
        }
    }

    fun rate(bytesPerSec: Long): String = "${bytes(bytesPerSec)}/s"

    fun delay(ms: Int?): String = when {
        ms == null -> "--"
        ms == -1 -> "TIMEOUT"
        ms < 0 -> "ERR"
        else -> "${ms}ms"
    }
}
