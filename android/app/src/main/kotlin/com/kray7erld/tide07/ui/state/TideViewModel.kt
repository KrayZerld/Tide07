package com.kray7erld.tide07.ui.state

import android.app.Application
import androidx.lifecycle.AndroidViewModel
import com.kray7erld.tide07.ipc.TideControlClient
import com.kray7erld.tide07.ui.model.ConnectionsPageState
import com.kray7erld.tide07.ui.model.CorePhase
import com.kray7erld.tide07.ui.model.DelayTestState
import com.kray7erld.tide07.ui.model.ExitIpInfo
import com.kray7erld.tide07.ui.model.LogEntryItem
import com.kray7erld.tide07.ui.model.PerAppProxyConfig
import com.kray7erld.tide07.ui.model.ProxyGroupInfo
import com.kray7erld.tide07.ui.model.ServiceProbeItem
import com.kray7erld.tide07.ui.model.TideChannel
import com.kray7erld.tide07.ui.model.TideParsers
import com.kray7erld.tide07.ui.model.TideSnapshot
import com.kray7erld.tide07.ui.model.TrafficState
import com.kray7erld.tide07.ui.model.TunnelMode
import com.kray7erld.tide07.ui.model.UiToast
import kotlinx.coroutines.flow.MutableSharedFlow
import kotlinx.coroutines.flow.MutableStateFlow
import kotlinx.coroutines.flow.SharedFlow
import kotlinx.coroutines.flow.StateFlow
import kotlinx.coroutines.flow.asSharedFlow
import kotlinx.coroutines.flow.asStateFlow
import kotlinx.coroutines.flow.update
import org.json.JSONArray
import org.json.JSONObject

class TideViewModel(application: Application) : AndroidViewModel(application) {

    private val prefs = TideUiPrefs(application)
    private val client = TideControlClient(application, ::onCoreEvent)

    private val _channel = MutableStateFlow(TideChannel.CONSOLE)
    val channel: StateFlow<TideChannel> = _channel.asStateFlow()

    private val _snapshot = MutableStateFlow(TideSnapshot())
    val snapshot: StateFlow<TideSnapshot> = _snapshot.asStateFlow()

    private val _traffic = MutableStateFlow(TrafficState())
    val traffic: StateFlow<TrafficState> = _traffic.asStateFlow()

    private val _proxyGroups = MutableStateFlow<List<ProxyGroupInfo>>(emptyList())
    val proxyGroups: StateFlow<List<ProxyGroupInfo>> = _proxyGroups.asStateFlow()

    private val _delayState = MutableStateFlow(DelayTestState())
    val delayState: StateFlow<DelayTestState> = _delayState.asStateFlow()

    private val _favoriteNodes = MutableStateFlow(prefs.loadFavoriteNodes())
    val favoriteNodes: StateFlow<Set<String>> = _favoriteNodes.asStateFlow()

    private val _perAppConfig = MutableStateFlow(prefs.loadPerAppConfig())
    val perAppConfig: StateFlow<PerAppProxyConfig> = _perAppConfig.asStateFlow()

    private val _exitIp = MutableStateFlow<ExitIpInfo?>(null)
    val exitIp: StateFlow<ExitIpInfo?> = _exitIp.asStateFlow()

    private val _serviceProbes = MutableStateFlow<List<ServiceProbeItem>>(emptyList())
    val serviceProbes: StateFlow<List<ServiceProbeItem>> = _serviceProbes.asStateFlow()

    private val _probingDiagnostics = MutableStateFlow(false)
    val probingDiagnostics: StateFlow<Boolean> = _probingDiagnostics.asStateFlow()

    private val _probingExitIp = MutableStateFlow(false)
    val probingExitIp: StateFlow<Boolean> = _probingExitIp.asStateFlow()

    private val _probingServices = MutableStateFlow(false)
    val probingServices: StateFlow<Boolean> = _probingServices.asStateFlow()

    private val _connections = MutableStateFlow(ConnectionsPageState())
    val connections: StateFlow<ConnectionsPageState> = _connections.asStateFlow()

    private val _logs = MutableStateFlow<List<LogEntryItem>>(emptyList())
    val logs: StateFlow<List<LogEntryItem>> = _logs.asStateFlow()
    private var latestLogSeq: Long = 0L
    private var logsInFlight: Boolean = false
    private var connRequestGen: Long = 0L

    private val _busyAction = MutableStateFlow<String?>(null)
    val busyAction: StateFlow<String?> = _busyAction.asStateFlow()

    private val _toasts = MutableSharedFlow<UiToast>(extraBufferCapacity = 16)
    val toasts: SharedFlow<UiToast> = _toasts.asSharedFlow()

    init {
        client.connect()
    }

    fun selectChannel(next: TideChannel) {
        _channel.value = next
        when (next) {
            TideChannel.PROXIES -> if (_snapshot.value.phase.isLive) refreshProxyGroups()
            TideChannel.CONNECTIONS -> if (_snapshot.value.phase.isLive) refreshConnections(reset = true)
            else -> Unit
        }
    }

    fun refreshSnapshot() {
        client.getSnapshotJson { reply -> handleReply("snapshot", reply) }
    }

    fun startVpn() {
        val ipv6 = _snapshot.value.settings.ipv6Enabled
        val tunPlanJson = prefs.buildTunPlanJson(enableIpv6 = ipv6)
        if (tunPlanJson == null) {
            toast("「仅代理所选应用」模式至少需要选择 1 个应用", isError = true)
            return
        }
        _busyAction.value = "startVpn"
        client.startVpn(tunPlanJson) { reply ->
            _busyAction.value = null
            if (handleReply("startVpn", reply)) {
                toast("VPN 隧道已启动")
                refreshProxyGroups()
            }
        }
    }

    fun stopVpn() {
        _busyAction.value = "stopVpn"
        client.stopVpn { reply ->
            _busyAction.value = null
            if (handleReply("stopVpn", reply)) {
                toast("VPN 已断开")
            }
        }
    }

    fun startStandby(onReady: (() -> Unit)? = null) {
        _busyAction.value = "startStandby"
        client.startStandby { reply ->
            _busyAction.value = null
            if (handleReply("startStandby", reply)) {
                refreshProxyGroups()
                onReady?.invoke()
            }
        }
    }

    fun setMode(mode: TunnelMode) {
        dispatch("setMode", JSONObject().put("mode", mode.wire)) { _, ok ->
            if (ok) toast("路由模式已切换为 ${mode.label}")
        }
    }

    fun setIpv6(enabled: Boolean) {
        dispatch("setIpv6", JSONObject().put("enabled", enabled))
    }

    fun importSubscription(url: String, name: String? = null, onDone: (Boolean) -> Unit = {}) {
        val trimmedUrl = url.trim()
        if (trimmedUrl.isEmpty()) {
            toast("请输入有效的订阅链接", isError = true)
            onDone(false)
            return
        }
        val payload = JSONObject().put("url", trimmedUrl)
        name?.trim()?.takeIf { it.isNotEmpty() }?.let { payload.put("name", it) }
        _busyAction.value = "importSubscription"
        dispatch("importSubscription", payload) { _, ok ->
            _busyAction.value = null
            if (ok) toast("订阅已导入并加密保存")
            onDone(ok)
        }
    }

    fun refreshSubscription(id: String) {
        _busyAction.value = "refresh:$id"
        dispatch("refreshSubscription", JSONObject().put("id", id)) { _, ok ->
            _busyAction.value = null
            if (ok) toast("订阅已刷新")
        }
    }

    fun deleteSubscription(id: String) {
        dispatch("deleteSubscription", JSONObject().put("id", id)) { _, ok ->
            if (ok) toast("订阅已删除")
        }
    }

    fun selectProfile(id: String) {
        dispatch("selectProfile", JSONObject().put("id", id)) { _, ok ->
            if (ok) {
                toast("已切换活跃订阅")
                if (_snapshot.value.phase.isLive) refreshProxyGroups()
            }
        }
    }

    fun setPoolMode(enabled: Boolean) {
        dispatch("setPoolMode", JSONObject().put("enabled", enabled)) { _, ok ->
            if (ok) {
                toast(if (enabled) "已开启聚合节点池" else "已关闭聚合节点池")
                if (_snapshot.value.phase.isLive) refreshProxyGroups()
            }
        }
    }

    fun setProfilePoolEnabled(id: String, enabled: Boolean) {
        dispatch("setProfilePoolEnabled", JSONObject().put("id", id).put("enabled", enabled))
    }

    fun refreshProxyGroups() {
        dispatch("getProxyGroups") { data, ok ->
            if (ok && data is JSONObject) {
                _proxyGroups.value = TideParsers.parseProxyGroups(data)
            }
        }
    }

    fun selectProxyNode(group: String, node: String) {
        dispatch("selectProxyNode", JSONObject().put("group", group).put("node", node)) { _, ok ->
            if (ok) {
                _proxyGroups.update { list ->
                    list.map { if (it.name == group) it.copy(now = node) else it }
                }
            }
        }
    }

    fun toggleFavoriteNode(nodeName: String) {
        _favoriteNodes.value = prefs.toggleFavoriteNode(nodeName)
    }

    fun startDelayTest(group: String? = null) {
        val invokeTest = {
            val payload = JSONObject().put("timeoutMs", 2500)
            group?.takeIf { it.isNotBlank() }?.let { payload.put("group", it) }
            // Reset runId before dispatch so early batches from the new run are not rejected.
            _delayState.update { it.copy(runId = null, running = true, error = null) }
            dispatch("startDelayTest", payload) { data, ok ->
                if (ok && data is JSONObject) {
                    val runId = data.optLong("runId", -1L).takeIf { it > 0 }
                    _delayState.update { st ->
                        if (runId != null && st.runId == runId && !st.running) st
                        else st.copy(runId = runId ?: st.runId, running = true, error = null)
                    }
                } else {
                    _delayState.update { it.copy(running = false) }
                }
            }
        }
        if (_snapshot.value.phase.isLive) {
            invokeTest()
        } else {
            startStandby { invokeTest() }
        }
    }

    fun cancelDelayTest() {
        val payload = JSONObject()
        _delayState.value.runId?.let { payload.put("runId", it) }
        dispatch("cancelDelayTest", payload) { _, ok ->
            if (ok) _delayState.update { it.copy(running = false) }
        }
    }

    fun probeExitIp() {
        if (_probingExitIp.value) return
        _probingExitIp.value = true
        _probingDiagnostics.value = true
        dispatch("probeExitIp") { data, ok ->
            if (ok && data is JSONObject) {
                _exitIp.value = TideParsers.parseExitIp(data)
            }
            _probingExitIp.value = false
            _probingDiagnostics.value = _probingServices.value
        }
    }

    fun probeServices() {
        if (_probingServices.value) return
        _probingServices.value = true
        _probingDiagnostics.value = true
        dispatch("probeServices") { data, ok ->
            if (ok) {
                _serviceProbes.value = TideParsers.parseServiceProbes(data)
            }
            _probingServices.value = false
            _probingDiagnostics.value = _probingExitIp.value
        }
    }

    fun probeDiagnostics() {
        probeExitIp()
        probeServices()
    }

    fun refreshConnections(query: String = _connections.value.query, reset: Boolean = true) {
        val offset = if (reset) 0 else _connections.value.items.size
        val gen = ++connRequestGen
        _connections.update { it.copy(loading = true, query = query) }
        val payload = JSONObject()
            .put("offset", offset)
            .put("limit", 50)
            .put("query", query)
        dispatch("getConnections", payload) { data, ok ->
            if (gen != connRequestGen) return@dispatch
            if (ok && data is JSONObject) {
                val page = TideParsers.parseConnectionsPage(data, query)
                _connections.update { current ->
                    if (reset) page
                    else page.copy(items = (current.items + page.items).distinctBy { it.id })
                }
            } else {
                _connections.update { it.copy(loading = false) }
            }
        }
    }

    fun closeConnection(id: String) {
        dispatch("closeConnection", JSONObject().put("id", id)) { _, ok ->
            if (ok) {
                _connections.update { st -> st.copy(items = st.items.filterNot { it.id == id }) }
            }
        }
    }

    fun closeAllConnections() {
        dispatch("closeAllConnections") { _, ok ->
            if (ok) {
                _connections.update { it.copy(items = emptyList(), total = 0, totalCount = 0) }
                toast("已断开全部活跃连接")
            }
        }
    }

    fun fetchLogs(reset: Boolean = false) {
        if (logsInFlight && !reset) return
        logsInFlight = true
        val payload = JSONObject().put("limit", 100)
        if (!reset && latestLogSeq > 0L) {
            payload.put("after", latestLogSeq)
        }
        dispatch("getLogs", payload) { data, ok ->
            logsInFlight = false
            if (ok && data is JSONObject) {
                val (items, _) = TideParsers.parseLogs(data)
                val maxReceived = items.maxOfOrNull { it.seq } ?: 0L
                if (maxReceived > latestLogSeq) latestLogSeq = maxReceived
                _logs.update { existing ->
                    val merged = if (reset) items else (existing + items)
                    merged.distinctBy { it.seq }.sortedBy { it.seq }.takeLast(300)
                }
            }
        }
    }

    fun clearLocalLogs() {
        _logs.value = emptyList()
    }

    fun setPersonalRules(directRules: List<String>, proxyRules: List<String>) {
        val payload = JSONObject()
            .put("directRules", JSONArray(directRules))
            .put("proxyRules", JSONArray(proxyRules))
        dispatch("setPersonalRules", payload) { _, ok ->
            if (ok) toast("个人分流规则已更新")
        }
    }

    fun addPersonalRule(domainOrRule: String, direct: Boolean) {
        val cleaned = domainOrRule.trim()
        if (cleaned.isEmpty()) return
        val current = _snapshot.value.settings
        val nextDirect = if (direct) (current.directRules + cleaned).distinct() else current.directRules
        val nextProxy = if (!direct) (current.proxyRules + cleaned).distinct() else current.proxyRules
        setPersonalRules(nextDirect, nextProxy)
    }

    fun checkAndUpdateGeo() {
        _busyAction.value = "checkAndUpdateGeo"
        dispatch("checkAndUpdateGeo") { _, ok ->
            _busyAction.value = null
            if (ok) toast("Geo 路由数据库检查更新完成")
        }
    }

    fun updatePerAppConfig(config: PerAppProxyConfig) {
        prefs.savePerAppConfig(config)
        _perAppConfig.value = config
    }

    fun toast(message: String, isError: Boolean = false) {
        _toasts.tryEmit(UiToast(message = message, isError = isError))
    }

    private fun dispatch(
        cmd: String,
        params: JSONObject = JSONObject(),
        onResult: (data: Any?, ok: Boolean) -> Unit = { _, _ -> },
    ) {
        val req = JSONObject(params.toString()).put("cmd", cmd)
        client.dispatchCommand(req.toString()) { reply ->
            val parsed = runCatching { JSONObject(reply) }.getOrNull()
            val ok = parsed?.optBoolean("ok", false) == true
            if (!ok) {
                val err = parsed?.optString("error").orEmpty().ifBlank { "命令 $cmd 执行失败" }
                toast(err, isError = true)
            }
            onResult(parsed?.opt("data"), ok)
        }
    }

    private fun handleReply(action: String, reply: String): Boolean {
        val parsed = runCatching { JSONObject(reply) }.getOrNull()
        val ok = parsed?.optBoolean("ok", false) == true
        if (!ok) {
            val err = parsed?.optString("error").orEmpty().ifBlank { "$action 失败" }
            toast(err, isError = true)
        }
        return ok
    }

    private fun onCoreEvent(topic: String, payloadJson: String) {
        when (topic) {
            "state" -> {
                val json = runCatching { JSONObject(payloadJson) }.getOrNull() ?: return
                val prevPhase = _snapshot.value.phase
                val next = TideParsers.parseSnapshot(json)
                _snapshot.value = next
                if (!prevPhase.isLive && next.phase.isLive) {
                    refreshProxyGroups()
                } else if (prevPhase.isLive && !next.phase.isLive) {
                    _delayState.update { it.copy(running = false, runId = null) }
                    latestLogSeq = 0L
                }
            }
            "traffic" -> {
                val json = runCatching { JSONObject(payloadJson) }.getOrNull() ?: return
                val sample = TideParsers.parseTraffic(json)
                _traffic.update { st ->
                    st.copy(
                        current = sample,
                        upHistory = (st.upHistory + sample.up).takeLast(MAX_TRAFFIC_POINTS),
                        downHistory = (st.downHistory + sample.down).takeLast(MAX_TRAFFIC_POINTS),
                    )
                }
            }
            "delay_batch" -> {
                val json = runCatching { JSONObject(payloadJson) }.getOrNull() ?: return
                val runId = json.optLong("runId", -1L)
                val done = json.optBoolean("done", false)
                val error = json.optString("error").takeIf { it.isNotBlank() && it != "null" }
                val items = json.optJSONArray("items")
                _delayState.update { st ->
                    if (st.runId != null && runId > 0L && runId != st.runId) return@update st
                    val nextMap = st.delays.toMutableMap()
                    if (items != null) {
                        for (i in 0 until items.length()) {
                            val item = items.optJSONObject(i) ?: continue
                            val name = item.optString("name")
                            if (name.isNotBlank()) {
                                val delayVal = if (item.has("delayMs")) {
                                    item.optInt("delayMs", -2)
                                } else {
                                    item.optInt("value", -2)
                                }
                                nextMap[name] = delayVal
                            }
                        }
                    }
                    st.copy(
                        runId = if (runId > 0L) runId else st.runId,
                        running = !done,
                        delays = nextMap,
                        error = error,
                    )
                }
            }
            "error" -> {
                val msg = runCatching { JSONObject(payloadJson).optString("error") }
                    .getOrNull()
                    .orEmpty()
                    .ifBlank { payloadJson }
                toast(msg, isError = true)
            }
        }
    }

    override fun onCleared() {
        super.onCleared()
        client.close()
    }

    companion object {
        private const val MAX_TRAFFIC_POINTS = 60
    }
}
