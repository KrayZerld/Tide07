package com.kray7erld.tide07.ui.state

import android.app.Application
import android.net.Uri
import android.provider.DocumentsContract
import androidx.lifecycle.AndroidViewModel
import com.kray7erld.tide07.ipc.TideControlClient
import java.io.File
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import com.kray7erld.tide07.ui.model.AppearanceConfig
import com.kray7erld.tide07.ui.model.ConnectionsPageState
import com.kray7erld.tide07.ui.model.DelayEnd
import com.kray7erld.tide07.ui.model.DelayTestState
import com.kray7erld.tide07.ui.model.ExitIpInfo
import com.kray7erld.tide07.ui.model.LogEntryItem
import com.kray7erld.tide07.ui.model.PerAppProxyConfig
import com.kray7erld.tide07.ui.model.PerAppProxyMode
import com.kray7erld.tide07.ui.model.ProxyGroupInfo
import com.kray7erld.tide07.ui.model.ServiceProbeState
import com.kray7erld.tide07.ui.model.ProxyGroupsResult
import com.kray7erld.tide07.ui.model.CorePhase
import com.kray7erld.tide07.ui.model.CoreSettingsDto
import androidx.lifecycle.viewModelScope
import kotlinx.coroutines.Job
import kotlinx.coroutines.currentCoroutineContext
import kotlinx.coroutines.ensureActive
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.suspendCancellableCoroutine
import java.util.UUID
import kotlin.coroutines.resume
import com.kray7erld.tide07.ui.model.ThemeMode
import com.kray7erld.tide07.ui.model.TideChannel
import com.kray7erld.tide07.ui.model.TideFormat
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
    private var uiForeground = false
    private var lastSentStreamDemand: Pair<Boolean, Boolean>? = null
    private var streamDemandSeq = 0L
    private var activeBypassPackages: Set<String> = emptySet()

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

    private val _appearance = MutableStateFlow(prefs.loadAppearanceConfig())
    val appearance: StateFlow<AppearanceConfig> = _appearance.asStateFlow()

    private val _exitIp = MutableStateFlow<ExitIpInfo?>(null)
    val exitIp: StateFlow<ExitIpInfo?> = _exitIp.asStateFlow()

    private val _serviceProbes = MutableStateFlow(ServiceProbeState())
    val serviceProbes = _serviceProbes.asStateFlow()

    private val _exitStale = MutableStateFlow(false)
    val exitStale = _exitStale.asStateFlow()
    private val _probingExitIp = MutableStateFlow(false)
    val probingExitIp: StateFlow<Boolean> = _probingExitIp.asStateFlow()

    private val _connections = MutableStateFlow(ConnectionsPageState())
    val connections: StateFlow<ConnectionsPageState> = _connections.asStateFlow()

    private val _logs = MutableStateFlow<List<LogEntryItem>>(emptyList())
    val logs: StateFlow<List<LogEntryItem>> = _logs.asStateFlow()
    private var latestLogSeq: Long = 0L
    private var logsInFlight: Boolean = false
    private var connRequestGen: Long = 0L

    private val _tunnelBusy = MutableStateFlow(false)
    val tunnelBusy = _tunnelBusy.asStateFlow()
    private val _importingProfile = MutableStateFlow(false)
    val importingProfile = _importingProfile.asStateFlow()
    private val _updatingGeo = MutableStateFlow(false)
    val updatingGeo = _updatingGeo.asStateFlow()
    private val _exportingLogs = MutableStateFlow(false)
    val exportingLogs = _exportingLogs.asStateFlow()
    private val _checkingUpdate = MutableStateFlow(false)
    val checkingUpdate = _checkingUpdate.asStateFlow()
    private val _appUpdate = MutableStateFlow<AppUpdateInfo?>(null)
    val appUpdate = _appUpdate.asStateFlow()
    private val _savingPerApp = MutableStateFlow(false)
    val savingPerApp = _savingPerApp.asStateFlow()
    private val _profileActions = MutableStateFlow<Map<String, String>>(emptyMap())
    val profileActions = _profileActions.asStateFlow()
    private val _queuedProfileRefreshes = MutableStateFlow<Set<String>>(emptySet())
    val queuedProfileRefreshes = _queuedProfileRefreshes.asStateFlow()
    private var batchProfileRefreshJob: Job? = null
    private val pendingCommands = mutableSetOf<String>()
    private val probes = ProbeVersion()
    private var groupGeneration = 0L
    private var liveSession = 0L

    private val _lastKnownGroups = MutableStateFlow<List<ProxyGroupInfo>>(emptyList())
    val lastKnownGroups = _lastKnownGroups.asStateFlow()
    private val _lastKnownPrimaryGroupName = MutableStateFlow<String?>(null)
    val lastKnownPrimaryGroupName = _lastKnownPrimaryGroupName.asStateFlow()
    private val _primaryGroupName = MutableStateFlow<String?>(null)
    val primaryGroupName = _primaryGroupName.asStateFlow()
    private val _standbyStarting = MutableStateFlow(false)
    val standbyStarting = _standbyStarting.asStateFlow()
    private val intents = LifecycleIntents()
    private var afterStandby: (() -> Unit)? = null
    private var awaitingBaseline = false
    private var selecting = false
    private var pendingSelection: Pair<String, String>? = null
    private var diagnosticsJob: Job? = null
    private var delayTimeout: Job? = null
    private var route: DiagnosticRoute? = null

    private fun invalidateRoute() {
        route = null
        probes.invalidate()
        diagnosticsJob?.cancel()
        val old = _serviceProbes.value
        if (old.running && old.runId != null) cancelServices(old.runId)
        _serviceProbes.value = ServiceProbeState()
        _probingExitIp.value = false
        _exitStale.value = _exitIp.value != null
    }

    private fun cancelServices(runId: Long) {
        client.dispatchCommand(JSONObject().put("cmd", "cancelServiceProbe").put("runId", runId)) {}
    }

    private val _toasts = MutableSharedFlow<UiToast>(extraBufferCapacity = 16)
    val toasts: SharedFlow<UiToast> = _toasts.asSharedFlow()

    init {
        client.connect()
    }

    fun selectChannel(next: TideChannel) {
        _channel.value = next
        if (next == TideChannel.PROXIES) refreshProxyGroups()
        syncStreamDemand()
    }

    fun setUiForeground(foreground: Boolean) {
        if (uiForeground == foreground) return
        uiForeground = foreground
        syncStreamDemand()
    }

    private fun syncStreamDemand(force: Boolean = false) {
        val wantTraffic = uiForeground && _channel.value == TideChannel.CONSOLE
        val wantConnections = uiForeground && _channel.value == TideChannel.CONNECTIONS
        val next = wantTraffic to wantConnections
        val prev = lastSentStreamDemand
        if (!force && prev == next) return
        if (wantTraffic && prev?.first == false) {
            _traffic.update { st -> st.copy(upHistory = emptyList(), downHistory = emptyList()) }
        }
        lastSentStreamDemand = next
        val seq = ++streamDemandSeq
        client.dispatchCommand(
            JSONObject()
                .put("cmd", "setStreamDemand")
                .put("traffic", wantTraffic)
                .put("connections", wantConnections)
                .put("seq", seq),
        ) {}
    }

    fun refreshSnapshot() {
        client.getSnapshotJson { reply -> handleReply("snapshot", reply) }
    }

    fun startVpn() {
        if (!intents.requestVpn(_standbyStarting.value)) return
        if (_tunnelBusy.value || _snapshot.value.phase == CorePhase.RUNNING) return
        val currentPerApp = prefs.loadPerAppConfig()
        val plan = prefs.buildTunPlanJson(enableIpv6 = _snapshot.value.settings.ipv6Enabled)
        if (plan == null) {
            toast("旧版仅代理名单为空，请在设置页重新保存分应用名单", isError = true)
            return
        }
        beginLifecycle()
        client.startVpn(plan) { reply ->
            if (handleReply("startVpn", reply)) {
                activeBypassPackages = if (currentPerApp.legacyOnlyMode) emptySet() else currentPerApp.bypassPackages
                toast("VPN 隧道已启动")
            }
            finishLifecycle()
        }
    }

    fun stopVpn() {
        batchProfileRefreshJob?.cancel()
        pendingSelection = null
        afterStandby = null
        if (!intents.requestStop(_tunnelBusy.value)) return
        beginLifecycle()
        client.stopVpn { reply ->
            if (handleReply("stopVpn", reply)) {
                toast("VPN 已断开")
            }
            finishLifecycle(stopping = true)
        }
    }

    fun startStandby(onReady: (() -> Unit)? = null) {
        if (intents.pendingStop) return
        if (_standbyStarting.value) {
            if (onReady != null) afterStandby = onReady
            return
        }
        if (_tunnelBusy.value || _snapshot.value.phase != CorePhase.CORE_READY) return
        intents.consumeStandby()
        afterStandby = onReady
        _standbyStarting.value = true
        beginLifecycle()
        client.startStandby { reply ->
            if (!handleReply("startStandby", reply)) afterStandby = null
            finishLifecycle()
        }
    }

    private fun beginLifecycle() {
        _tunnelBusy.value = true
        invalidateRoute()
    }

    // Binder 回复和 state 分属两个队列，先通过同一 revision gate 补读快照。
    private fun finishLifecycle(stopping: Boolean = false) {
        client.getSnapshotJson { reply ->
            _tunnelBusy.value = false
            _standbyStarting.value = false
            val action = afterStandby
            afterStandby = null
            if (!handleReply("snapshot", reply)) {
                intents.snapshotFailed()
                awaitingBaseline = true
                ++groupGeneration
                invalidateRoute()
                client.retryBaseline()
                return@getSnapshotJson
            }
            // A failed stop with a successful readback is no longer in flight.
            if (stopping) intents.stopCompleted()
            when (intents.takeNext()) {
                LifecycleIntents.Next.STOP -> stopVpn()
                LifecycleIntents.Next.VPN -> startVpn()
                LifecycleIntents.Next.IDLE -> if (_snapshot.value.phase.isLive) {
                    refreshProxyGroups()
                    action?.invoke()
                } else scheduleDiagnostics()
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
        if (!_importingProfile.compareAndSet(false, true)) return
        dispatch("importSubscription", payload) { _, ok ->
            _importingProfile.value = false
            if (ok) toast("订阅已导入并加密保存")
            onDone(ok)
        }
    }

    fun refreshSubscription(id: String) {
        dispatch("refreshSubscription", JSONObject().put("id", id)) { _, ok ->
            if (ok) toast("订阅已刷新")
        }
    }

    fun refreshAllSubscriptions() {
        if (batchProfileRefreshJob?.isCompleted == false || intents.pendingStop || _tunnelBusy.value) return
        val phase = _snapshot.value.phase
        if (!phase.isLive && phase != CorePhase.CORE_READY) return
        val targets = _snapshot.value.profiles.filter { it.hasUrl }
        if (targets.isEmpty()) {
            if (_snapshot.value.profiles.isNotEmpty()) toast("暂无可刷新的在线订阅")
            return
        }
        val ids = targets.map { it.id }
        _queuedProfileRefreshes.value = ids.toSet()
        batchProfileRefreshJob = viewModelScope.launch {
            try {
                val counts = refreshBatch(ids) { id ->
                    _queuedProfileRefreshes.update { it - id }
                    if (id in _profileActions.value) return@refreshBatch RefreshResult.SKIPPED
                    suspendCancellableCoroutine { cont ->
                        var conflict = false
                        dispatch(
                            cmd = "refreshSubscription",
                            params = JSONObject().put("id", id),
                            silentError = true,
                            onConflict = { conflict = true },
                        ) { _, ok ->
                            if (cont.isActive) cont.resume(when {
                                ok -> RefreshResult.SUCCESS
                                conflict -> RefreshResult.CONFLICT
                                else -> RefreshResult.FAILED
                            })
                        }
                    }
                }
                toast(
                    "已更新 ${counts.succeeded} 个，失败 ${counts.failed} 个，跳过 ${counts.skipped} 个",
                    isError = counts.failed > 0,
                )
            } finally {
                _queuedProfileRefreshes.value = emptySet()
            }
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
            }
        }
    }

    fun setPoolMode(enabled: Boolean) {
        dispatch("setPoolMode", JSONObject().put("enabled", enabled)) { _, ok ->
            if (ok) {
                toast(if (enabled) "已开启聚合节点池" else "已关闭聚合节点池")
            }
        }
    }

    fun setProfilePoolEnabled(id: String, enabled: Boolean) {
        dispatch("setProfilePoolEnabled", JSONObject().put("id", id).put("enabled", enabled))
    }

    fun refreshProxyGroups() = loadGroups(1)

    private fun loadGroups(retries: Int) {
        if (awaitingBaseline || !_snapshot.value.phase.isLive || _tunnelBusy.value) return
        val generation = ++groupGeneration
        dispatch("getProxyGroups") { data, ok ->
            if (generation != groupGeneration || !_snapshot.value.phase.isLive) return@dispatch
            val parsed = if (ok && data is JSONObject) TideParsers.proxyGroupsResult(data) else null
            if (parsed != null && parsed.groups.isNotEmpty()) {
                _primaryGroupName.value = parsed.primaryGroupName
                _proxyGroups.value = parsed.groups
                _lastKnownPrimaryGroupName.value = parsed.primaryGroupName
                _lastKnownGroups.value = parsed.groups
                if (!selecting) scheduleDiagnostics()
            } else if (retries > 0 && _proxyGroups.value.isEmpty()) {
                viewModelScope.launch {
                    delay(800)
                    if (generation == groupGeneration) loadGroups(retries - 1)
                }
            }
        }
    }

    fun selectProxyNode(group: String, node: String) {
        if (!_snapshot.value.phase.isLive || _standbyStarting.value) {
            startStandby { selectProxyNode(group, node) }
            return
        }
        pendingSelection = group to node
        drainSelection()
    }

    private fun drainSelection() {
        if (selecting || _tunnelBusy.value) return
        val (group, node) = pendingSelection ?: return
        pendingSelection = null
        selecting = true
        // 选择 RPC 和批次回调可能交错，先撤销旧出口的结果接收权。
        if (route?.selection?.contains(group) == true && _proxyGroups.value.any { it.name == group && it.now != node }) {
            invalidateRoute()
        }
        val session = liveSession
        dispatch("selectProxyNode", JSONObject().put("group", group).put("node", node)) { _, ok ->
            if (session != liveSession) return@dispatch
            selecting = false
            if (ok && _snapshot.value.phase.isLive) {
                if (_proxyGroups.value.isEmpty()) refreshProxyGroups()
                else {
                    ++groupGeneration
                    _proxyGroups.update { list ->
                        list.map { if (it.name == group) it.copy(now = node) else it }
                    }
                    _lastKnownPrimaryGroupName.value = _primaryGroupName.value
                    _lastKnownGroups.value = _proxyGroups.value
                }
            }
            if (pendingSelection == null) scheduleDiagnostics(debounce = true)
            drainSelection()
        }
    }

    fun toggleFavoriteNode(nodeName: String) {
        _favoriteNodes.value = prefs.toggleFavoriteNode(nodeName)
    }

    fun setThemeMode(mode: ThemeMode) {
        val updated = _appearance.value.copy(themeMode = mode)
        prefs.saveAppearanceConfig(updated)
        _appearance.value = updated
    }

    fun setDynamicColor(enabled: Boolean) {
        val updated = _appearance.value.copy(dynamicColor = enabled)
        prefs.saveAppearanceConfig(updated)
        _appearance.value = updated
    }

    fun startDelayTest(group: String? = null) {
        if (_delayState.value.running) return
        if (!_snapshot.value.phase.isLive || _standbyStarting.value) {
            startStandby { startDelayTest(group) }
            return
        }
        val request = UUID.randomUUID().toString()
        val history = _delayState.value.delays
        _delayState.value = DelayTestState(
            requestId = request, running = true, group = group, delays = history, sortSnapshot = history,
        )
        val payload = delayRequest(request, group, android.os.SystemClock.elapsedRealtimeNanos())
        watchDelay(request, 20_000L)
        dispatch("startDelayTest", payload) { data, ok ->
            val st = _delayState.value
            val reply = data as? JSONObject
            val id = reply?.optLong("runId") ?: 0L
            if (request != st.requestId || !st.running) {
                if (id > 0 && id != st.runId) cancelDelay(id)
                return@dispatch
            }
            if (!ok || id <= 0 || reply?.optString("requestId") != request || (st.runId != null && st.runId != id)) {
                endDelay(DelayEnd.Failed)
                return@dispatch
            }
            if (st.repairing) return@dispatch
            val total = reply.optInt("total")
            _delayState.value = st.copy(runId = id, total = total)
            watchDelay(request, 10_000L + ((total + 2L) / 3) * 6000L)
        }
    }

    private fun watchDelay(request: String, budget: Long) {
        delayTimeout?.cancel()
        delayTimeout = viewModelScope.launch {
            delay(budget)
            if (_delayState.value.requestId == request && _delayState.value.running) endDelay(DelayEnd.Incomplete)
        }
    }

    private fun cancelDelay(id: Long) {
        dispatch("cancelDelayTest", JSONObject().put("runId", id))
    }

    fun cancelDelayTest() = endDelay(DelayEnd.Cancelled)

    private fun endDelay(reason: DelayEnd) {
        val st = _delayState.value
        if (!st.running) return
        delayTimeout?.cancel()
        _delayState.value = st.finish(reason)
        st.runId?.let(::cancelDelay)
    }

    private fun recoverDelays(run: DelayTestState) {
        val id = run.runId ?: return
        val results = mutableMapOf<String, Int>()
        fun fetch() {
            val payload = JSONObject().put("runId", id).put("offset", results.size)
            dispatch("getDelayResults", payload) { data, ok ->
                val current = _delayState.value
                if (!current.repairing || current.requestId != run.requestId || current.runId != id) return@dispatch
                val page = if (ok && data is JSONObject) TideParsers.delayPage(data, id, results.size, run.completed) else null
                if (page == null || page.keys.any { it in results }) {
                    endDelay(DelayEnd.Incomplete)
                    toast("测速结果不完整，请重新测速", isError = true)
                    return@dispatch
                }
                results.putAll(page)
                if (results.size < run.completed) fetch()
                else {
                    delayTimeout?.cancel()
                    val end = if (results.size == current.total) DelayEnd.Completed else DelayEnd.Incomplete
                    _delayState.value = current.finish(end).copy(
                        delays = current.delays + results, received = results.keys.toSet(),
                    )
                }
            }
        }
        fetch()
    }

    fun probeDiagnostics() {
        if (_snapshot.value.phase.isLive && _proxyGroups.value.isEmpty()) refreshProxyGroups()
        else scheduleDiagnostics(force = true)
    }

    private fun scheduleDiagnostics(force: Boolean = false, debounce: Boolean = false) {
        val snap = _snapshot.value
        if (awaitingBaseline || selecting || _tunnelBusy.value || (snap.phase != CorePhase.CORE_READY && !snap.phase.isLive)) return
        val groups = ProxyGroupsResult(_primaryGroupName.value, _proxyGroups.value)
        if (snap.phase.isLive && groups.groups.isEmpty()) return
        val next = DiagnosticRoute(snap.phase, snap.tunGeneration, snap.activeProfileId, snap.poolMode,
            snap.settings.proxyMode, groups.primaryGroupName, groups.selectionPath())
        if (!force && next == route) return
        invalidateRoute()
        route = next
        val version = probes.current
        val request = UUID.randomUUID().toString()
        _probingExitIp.value = true
        _serviceProbes.value = ServiceProbeState(requestId = request, running = true)
        diagnosticsJob = viewModelScope.launch {
            if (debounce) {
                delay(350)
                if (selecting) {
                    invalidateRoute()
                    return@launch
                }
            }
            if (!probes.accepts(version)) return@launch
            dispatch("probeExitIp") { data, ok ->
                if (!probes.accepts(version)) return@dispatch
                if (ok && data is JSONObject) {
                    val info = TideParsers.parseExitIp(data)
                    if (info.viaProxy == snap.phase.isLive && info.viaTunnel == (snap.phase == CorePhase.RUNNING)) {
                        _exitIp.value = info
                        _exitStale.value = false
                    }
                }
                _probingExitIp.value = false
            }
            val probe = JSONObject().put("requestId", request)
                .put("issuedAtNanos", android.os.SystemClock.elapsedRealtimeNanos())
            dispatch("startServiceProbe", probe) { data, ok ->
                val reply = data as? JSONObject
                val id = reply?.optLong("runId") ?: 0L
                val st = _serviceProbes.value
                if (!probes.accepts(version) || request != st.requestId || !st.running) {
                    if (id > 0 && id != st.runId) cancelServices(id)
                    return@dispatch
                }
                if (!ok || id <= 0 || reply?.optString("requestId") != request || (st.runId != null && st.runId != id)) {
                    _serviceProbes.value = st.copy(running = false)
                    return@dispatch
                }
                val targets = with(TideParsers) { reply.optJSONArray("targets").toStringList() }
                _serviceProbes.value = st.copy(runId = id, targets = targets, total = reply.optInt("total"))
            }
            delay(30_000)
            if (probes.accepts(version)) {
                probes.invalidate()
                _probingExitIp.value = false
                val st = _serviceProbes.value
                if (st.running) st.runId?.let(::cancelServices)
                _serviceProbes.value = st.copy(running = false)
            }
        }
    }

    fun refreshConnections(query: String, append: Boolean = false) {
        if (!_snapshot.value.phase.isLive) return
        val current = _connections.value
        if (append && (current.query != query || !current.hasMore)) return
        if (current.query == query && current.loading) return
        val base = if (current.query == query) current else ConnectionsPageState(query = query)
        val gen = ++connRequestGen
        _connections.value = base.copy(loading = true)
        val target = if (append) base.loaded + 50 else maxOf(50, base.loaded)

        // Publish a complete refreshed window atomically. Omit IDs that disappeared.
        fun fetch(window: ConnectionsPageState) {
            val limit = minOf(200, target - window.loaded)
            val payload = JSONObject().put("offset", window.loaded).put("limit", limit).put("query", query)
            dispatch("getConnections", payload) { data, ok ->
                if (gen != connRequestGen) return@dispatch
                if (!ok || data !is JSONObject) {
                    _connections.update { it.copy(loading = false) }
                    return@dispatch
                }
                val page = TideParsers.parseConnectionsPage(data, query)
                val merged = window.mergePage(page)
                if (page.items.isNotEmpty() && merged.loaded < target && merged.hasMore) {
                    fetch(merged)
                } else {
                    _connections.value = if (append) merged else merged.orderedLike(base)
                }
            }
        }
        fetch(if (append) base else ConnectionsPageState(query = query))
    }

    fun closeConnection(id: String) {
        dispatch("closeConnection", JSONObject().put("id", id)) { _, ok ->
            if (ok) {
                ++connRequestGen
                _connections.update { st ->
                    st.copy(items = st.items.filterNot { it.id == id }, loading = false)
                }
                refreshConnections(_connections.value.query)
            }
        }
    }

    fun closeAllConnections() {
        dispatch("closeAllConnections") { _, ok ->
            if (ok) {
                ++connRequestGen
                _connections.value = ConnectionsPageState(query = _connections.value.query)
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

    fun setBypassApps(packages: Set<String>, onDone: (Boolean) -> Unit = {}) {
        val cleanedBypass = packages.map { it.trim() }.filter { it.isNotEmpty() }.toSet()
        val trimmedAlways = _snapshot.value.settings.alwaysProxyApps.toSet() - cleanedBypass
        savePerAppRouting(cleanedBypass, trimmedAlways, PerAppProxyMode.BYPASS, onDone)
    }

    fun setAlwaysProxyApps(packages: Set<String>, onDone: (Boolean) -> Unit = {}) {
        val cleanedAlways = packages.map { it.trim() }.filter { it.isNotEmpty() }.toSet()
        val baseBypass = _snapshot.value.settings.bypassApps.ifEmpty { _perAppConfig.value.bypassPackages.toList() }.toSet()
        val trimmedBypass = baseBypass - cleanedAlways
        savePerAppRouting(trimmedBypass, cleanedAlways, PerAppProxyMode.ONLY, onDone)
    }

    private fun savePerAppRouting(
        bypass: Set<String>,
        alwaysProxy: Set<String>,
        editedMode: PerAppProxyMode,
        onDone: (Boolean) -> Unit,
    ) {
        if (!_savingPerApp.compareAndSet(false, true)) {
            onDone(false)
            return
        }
        val payload = JSONObject()
            .put("bypassApps", JSONArray(bypass.sorted()))
            .put("alwaysProxyApps", JSONArray(alwaysProxy.sorted()))
        dispatch("setPerAppRouting", payload) { _, ok ->
            _savingPerApp.value = false
            if (ok) {
                val updated = PerAppProxyConfig(
                    mode = editedMode,
                    bypassPackages = bypass,
                    onlyPackages = alwaysProxy,
                    legacyOnlyMode = false,
                )
                prefs.savePerAppConfig(updated)
                _perAppConfig.value = updated
                when (editedMode) {
                    PerAppProxyMode.BYPASS -> {
                        toast("已保存 ${bypass.size} 个绕过应用（重连 VPN 后生效）")
                    }
                    PerAppProxyMode.ONLY -> {
                        val blockedByActiveTun = _snapshot.value.phase == CorePhase.RUNNING &&
                            activeBypassPackages.any { it in alwaysProxy }
                        if (blockedByActiveTun) {
                            toast("已保存 ${alwaysProxy.size} 个始终代理应用（部分应用当前在绕过名单，重连 VPN 后生效）")
                        } else {
                            toast("已保存 ${alwaysProxy.size} 个始终代理应用（已即时生效）")
                        }
                    }
                }
            }
            onDone(ok)
        }
    }

    fun checkAppUpdate() {
        if (!_checkingUpdate.compareAndSet(false, true)) return
        dispatch("checkAppUpdate") { data, ok ->
            _checkingUpdate.value = false
            if (!ok || data !is JSONObject) return@dispatch
            val info = AppUpdateInfo(
                currentVersion = data.optString("currentVersion", ""),
                latestVersion = data.optString("latestVersion", ""),
                hasUpdate = data.optBoolean("hasUpdate", false),
                releaseUrl = data.optString("releaseUrl", ""),
                publishedAt = data.optString("publishedAt").takeIf { it.isNotBlank() && it != "null" },
            )
            if (info.hasUpdate && info.latestVersion.isNotBlank()) {
                _appUpdate.value = info
            } else {
                _appUpdate.value = null
                val ver = info.currentVersion.ifBlank { _snapshot.value.appVersion }
                toast(if (ver.isNotBlank()) "已是最新版本 (v$ver)" else "已是最新版本")
            }
        }
    }

    fun dismissAppUpdate() {
        _appUpdate.value = null
    }

    fun exportLogsToUri(uri: Uri) {
        if (!_exportingLogs.compareAndSet(false, true)) return
        client.dispatchCommand(JSONObject().put("cmd", "flushLogs")) { reply ->
            viewModelScope.launch {
                try {
                    val exportedBytes = withContext(Dispatchers.IO) {
                        val app = getApplication<Application>()
                        val logsDir = File(app.noBackupFilesDir, "data/logs").canonicalFile
                        val files = resolveLogFilesForExport(reply, logsDir)
                        if (files.isEmpty()) return@withContext 0L
                        var total = 0L
                        val out = app.contentResolver.openOutputStream(uri, "wt")
                            ?: error("无法打开目标文件")
                        out.use { output ->
                            val buf = ByteArray(16 * 1024)
                            var lastByte = -1
                            for (file in files) {
                                if (!file.isFile || file.length() <= 0L) continue
                                if (total > 0L && lastByte != '\n'.code) {
                                    output.write('\n'.code)
                                    total += 1L
                                    lastByte = '\n'.code
                                }
                                file.inputStream().use { input ->
                                    while (true) {
                                        val n = input.read(buf)
                                        if (n <= 0) break
                                        output.write(buf, 0, n)
                                        total += n
                                        lastByte = buf[n - 1].toInt() and 0xFF
                                    }
                                }
                            }
                            output.flush()
                        }
                        total
                    }
                    if (exportedBytes <= 0L) {
                        withContext(Dispatchers.IO) {
                            runCatching {
                                DocumentsContract.deleteDocument(
                                    getApplication<Application>().contentResolver,
                                    uri,
                                )
                            }
                        }
                        toast("暂无可导出的运行日志", isError = true)
                    } else {
                        toast("日志已导出 (${TideFormat.bytes(exportedBytes)})")
                    }
                } catch (err: Exception) {
                    toast("导出日志失败: ${err.message ?: "写入异常"}", isError = true)
                } finally {
                    _exportingLogs.value = false
                }
            }
        }
    }

    private fun resolveLogFilesForExport(reply: String, logsDir: File): List<File> {
        val fromCore = runCatching {
            val json = JSONObject(reply)
            if (!json.optBoolean("ok")) return@runCatching emptyList<File>()
            val arr = json.optJSONObject("data")?.optJSONArray("files") ?: return@runCatching emptyList<File>()
            buildList {
                for (i in 0 until arr.length()) {
                    val path = arr.optString(i).trim()
                    if (path.isEmpty()) continue
                    val candidate = File(path).canonicalFile
                    if (candidate.parentFile == logsDir && candidate.isFile && candidate.length() > 0L) {
                        add(candidate)
                    }
                }
            }
        }.getOrDefault(emptyList())
        if (fromCore.isNotEmpty()) return fromCore
        return listOf("tide07.log.2", "tide07.log.1", "tide07.log")
            .map { File(logsDir, it) }
            .filter { it.isFile && it.length() > 0L }
    }

    private val _savingRules = MutableStateFlow(false)
    val savingRules = _savingRules.asStateFlow()
    private val queuedRules = RuleAdditions()

    fun setPersonalRules(directRules: List<String>, proxyRules: List<String>, onDone: (Boolean) -> Unit) {
        if (!_savingRules.compareAndSet(false, true)) {
            toast("规则正在保存，请稍后重试", isError = true)
            onDone(false)
            return
        }
        val payload = JSONObject()
            .put("directRules", JSONArray(directRules))
            .put("proxyRules", JSONArray(proxyRules))
        dispatch("setPersonalRules", payload) { _, ok ->
            _savingRules.value = false
            if (ok) toast("个人分流规则已更新")
            onDone(ok)
            drainRules()
        }
    }

    fun addPersonalRule(domainOrRule: String, direct: Boolean) {
        val cleaned = domainOrRule.trim()
        if (cleaned.isEmpty()) return
        queuedRules.add(cleaned, direct)
        drainRules()
    }

    private fun drainRules() {
        if (_savingRules.value) return
        val next = queuedRules.next(_snapshot.value.settings) ?: return
        setPersonalRules(next.directRules, next.proxyRules) {}
    }

    fun checkAndUpdateGeo() {
        if (!_updatingGeo.compareAndSet(false, true)) return
        dispatch("checkAndUpdateGeo") { _, ok ->
            _updatingGeo.value = false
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
        silentError: Boolean = false,
        onConflict: () -> Unit = {},
        onResult: (data: Any?, ok: Boolean) -> Unit = { _, _ -> },
    ) {
        // UI calls and TideControlClient callbacks are serialized on the main looper.
        val profileId = when (cmd) {
            "refreshSubscription", "deleteSubscription", "selectProfile", "setProfilePoolEnabled" ->
                params.getString("id")
            else -> null
        }
        val exclusive = cmd in EXCLUSIVE_COMMANDS
        if (profileId != null && profileId in _profileActions.value) {
            onResult(null, false)
            return
        }
        if (exclusive && !pendingCommands.add(cmd)) {
            onResult(null, false)
            return
        }
        if (profileId != null) _profileActions.update { it + (profileId to cmd) }
        val req = JSONObject(params.toString()).put("cmd", cmd)
        client.dispatchCommand(
            req, publishSnapshot = cmd == "setPersonalRules",
        ) { reply ->
            val parsed = runCatching { JSONObject(reply) }.getOrNull()
            val ok = parsed?.optBoolean("ok", false) == true
            if (!ok && !silentError && cmd !in setOf("probeExitIp", "startServiceProbe")) {
                val err = parsed?.optString("error").orEmpty().ifBlank { "命令 $cmd 执行失败" }
                toast(err, isError = true)
            }
            if (exclusive) pendingCommands.remove(cmd)
            if (profileId != null) _profileActions.update { it - profileId }
            // 只让客户端的 revision gate 发布配置，避免晚到的状态倒退。
            if (ok && cmd in CONFIG_CHANGES) {
                val revision = parsed?.optJSONObject("data")?.optLong("revision", -1) ?: -1L
                if (revision > _snapshot.value.revision) refreshSnapshot()
            }
            if (!ok && parsed?.optString("code") == "CONFLICT") onConflict()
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
            "session_ready" -> {
                syncStreamDemand(force = true)
            }
            "state" -> {
                val json = runCatching { JSONObject(payloadJson) }.getOrNull() ?: return
                val previous = _snapshot.value
                val next = TideParsers.parseSnapshot(json)
                val resumed = awaitingBaseline
                awaitingBaseline = false
                if (!resumed && previous == next) return
                _snapshot.value = next
                if ((!previous.connectedToService && next.connectedToService) || resumed) {
                    syncStreamDemand(force = true)
                }
                val profileChanged = previous.activeProfileId != next.activeProfileId ||
                    previous.poolMode != next.poolMode || previous.profiles != next.profiles
                val transition = previous.phase != next.phase || previous.tunGeneration != next.tunGeneration ||
                    previous.sessionActive != next.sessionActive
                val reloaded = next.phase.isLive && (next.settings != previous.settings || next.geo != previous.geo)
                if (transition && !next.phase.isLive) batchProfileRefreshJob?.cancel()
                if (transition || profileChanged || reloaded) {
                    invalidateRoute()
                    clearGroups(clearCache = profileChanged)
                    ++connRequestGen
                    _connections.value = ConnectionsPageState()
                    latestLogSeq = 0L
                }
                if (intents.pendingStop && !_tunnelBusy.value) {
                    if (next.phase == CorePhase.CORE_READY) intents.stopCompleted()
                    else stopVpn()
                    return
                }
                if (intents.shouldAutoStart(next)) {
                    startStandby()
                    return
                }
                if (next.phase.isLive && (resumed || transition || profileChanged || reloaded)) refreshProxyGroups()
                else scheduleDiagnostics()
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
                if (!_snapshot.value.phase.isLive) return
                val json = runCatching { JSONObject(payloadJson) }.getOrNull() ?: return
                val previous = _delayState.value
                val next = TideParsers.mergeDelay(previous, json)
                _delayState.value = next
                if (!next.running) delayTimeout?.cancel()
                if (next.repairing && !previous.repairing) {
                    watchDelay(next.requestId, 20_000L)
                    recoverDelays(next)
                }
            }
            "service_probe_batch" -> {
                val json = runCatching { JSONObject(payloadJson) }.getOrNull() ?: return
                val current = route ?: return
                if (json.optBoolean("viaProxy") != current.phase.isLive ||
                    json.optBoolean("viaTunnel") != (current.phase == CorePhase.RUNNING)) return
                _serviceProbes.update { TideParsers.mergeService(it, json) }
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

    private fun clearGroups(clearCache: Boolean) {
        ++liveSession
        ++groupGeneration
        selecting = false
        pendingSelection = null
        delayTimeout?.cancel()
        _delayState.value = DelayTestState()
        _primaryGroupName.value = null
        _proxyGroups.value = emptyList()
        if (clearCache) {
            _lastKnownPrimaryGroupName.value = null
            _lastKnownGroups.value = emptyList()
            afterStandby = null
        }
    }

    override fun onCleared() {
        invalidateRoute()
        if (_delayState.value.running) cancelDelayTest()
        super.onCleared()
        client.close()
    }

    companion object {
        private val CONFIG_CHANGES = setOf(
            "importSubscription", "refreshSubscription", "deleteSubscription", "selectProfile",
            "setPoolMode", "setProfilePoolEnabled", "setMode", "setPersonalRules", "setIpv6",
        )
        private val EXCLUSIVE_COMMANDS = setOf(
            "setMode", "setPoolMode", "selectProfile",
            "setIpv6", "closeAllConnections",
        )
        private const val MAX_TRAFFIC_POINTS = 60
    }
}

internal enum class RefreshResult { SUCCESS, FAILED, CONFLICT, SKIPPED }

data class AppUpdateInfo(
    val currentVersion: String,
    val latestVersion: String,
    val hasUpdate: Boolean,
    val releaseUrl: String,
    val publishedAt: String? = null,
)

internal data class RefreshCounts(val succeeded: Int, val failed: Int, val skipped: Int)

internal suspend fun refreshBatch(
    ids: List<String>,
    pause: suspend (Long) -> Unit = { delay(it) },
    refresh: suspend (String) -> RefreshResult,
): RefreshCounts {
    var succeeded = 0
    var failed = 0
    var skipped = 0
    for (id in ids) {
        currentCoroutineContext().ensureActive()
        var retries = 0
        var result = refresh(id)
        while (result == RefreshResult.CONFLICT && retries < 3) {
            pause(100L shl retries++)
            result = refresh(id)
        }
        when (result) {
            RefreshResult.SUCCESS -> succeeded++
            RefreshResult.SKIPPED -> skipped++
            else -> failed++
        }
    }
    return RefreshCounts(succeeded, failed, skipped)
}

// Keep intentions, not full snapshots: every edit builds on the last acknowledged write.
internal class RuleAdditions {
    private val pending = ArrayDeque<Pair<String, Boolean>>()

    fun add(rule: String, direct: Boolean) = pending.addLast(rule to direct)

    fun next(confirmed: CoreSettingsDto): CoreSettingsDto? {
        val (rule, direct) = pending.removeFirstOrNull() ?: return null
        return if (direct) confirmed.copy(directRules = (confirmed.directRules + rule).distinct())
        else confirmed.copy(proxyRules = (confirmed.proxyRules + rule).distinct())
    }
}

internal fun delayRequest(request: String, group: String?, issuedAtNanos: Long): JSONObject =
    JSONObject().put("timeoutMs", 2500).put("requestId", request).put("group", group)
        .put("issuedAtNanos", issuedAtNanos)

internal class LifecycleIntents {
    private var autoStandbyConsumed = false
    private var pendingVpnStart = false
    var pendingStop = false
        private set

    enum class Next { STOP, VPN, IDLE }

    fun consumeStandby() { autoStandbyConsumed = true }

    fun shouldAutoStart(snapshot: TideSnapshot): Boolean {
        if (autoStandbyConsumed || snapshot.phase == CorePhase.UNINITIALIZED) return false
        consumeStandby()
        return snapshot.phase == CorePhase.CORE_READY && snapshot.canStandby()
    }

    fun requestVpn(standbyStarting: Boolean): Boolean {
        if (pendingStop) return false
        consumeStandby()
        pendingVpnStart = standbyStarting
        return !standbyStarting
    }

    fun requestStop(busy: Boolean): Boolean {
        consumeStandby()
        pendingVpnStart = false
        pendingStop = true
        return !busy
    }

    fun stopCompleted() { pendingStop = false }

    // A queued stop survives reconnect. Starting VPN requires a fresh user intent.
    fun snapshotFailed() { pendingVpnStart = false }

    fun takeNext(): Next {
        val next = when {
            pendingStop -> Next.STOP
            pendingVpnStart -> Next.VPN
            else -> Next.IDLE
        }
        pendingStop = false
        pendingVpnStart = false
        return next
    }
}

internal fun TideSnapshot.canStandby(): Boolean =
    profiles.any { it.id.isNotBlank() && if (poolMode) it.poolEnabled else it.id == activeProfileId }

private data class DiagnosticRoute(
    val phase: CorePhase,
    val generation: Long,
    val profile: String?,
    val pool: Boolean,
    val mode: TunnelMode,
    val primary: String?,
    val selection: List<String>,
)

internal class ProbeVersion {
    var current = 0L
        private set

    fun invalidate() { current++ }
    fun accepts(version: Long) = current == version
}
