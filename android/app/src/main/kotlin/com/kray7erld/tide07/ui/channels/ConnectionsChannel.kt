package com.kray7erld.tide07.ui.channels

import androidx.activity.compose.BackHandler
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.animateContentSize
import androidx.compose.animation.core.tween
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.defaultMinSize
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.navigationBars
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.outlined.DeleteSweep
import androidx.compose.material.icons.outlined.Search
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.FilledTonalButton
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateMapOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.window.Dialog
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.compose.LocalLifecycleOwner
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import androidx.lifecycle.repeatOnLifecycle
import com.kray7erld.tide07.ui.components.M3FilterChip
import com.kray7erld.tide07.ui.components.M3SearchField
import com.kray7erld.tide07.ui.model.ConnectionItem
import com.kray7erld.tide07.ui.model.TideFormat
import com.kray7erld.tide07.ui.model.isRuleHost
import com.kray7erld.tide07.ui.model.matchesRoute
import com.kray7erld.tide07.ui.shell.FloatingNavClearance
import com.kray7erld.tide07.ui.state.TideViewModel
import com.kray7erld.tide07.ui.theme.TideEmptyState
import com.kray7erld.tide07.ui.theme.TideMotion
import com.kray7erld.tide07.ui.theme.TideRadii
import com.kray7erld.tide07.ui.theme.TideSignalDot
import com.kray7erld.tide07.ui.theme.TideText
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.withContext

@Composable
fun ConnectionsChannel(
    viewModel: TideViewModel,
    active: Boolean = true,
    onScrollStateChanged: (Boolean) -> Unit = {},
) {
    val cs = MaterialTheme.colorScheme
    val snapshot by viewModel.snapshot.collectAsStateWithLifecycle()
    val connections by viewModel.connections.collectAsStateWithLifecycle()
    val context = LocalContext.current

    var routeFilter by rememberSaveable { mutableStateOf("ALL") } // ALL | PROXY | DIRECT
    var searchQuery by rememberSaveable { mutableStateOf("") }
    var searchExpanded by rememberSaveable { mutableStateOf(false) }
    var expandedConnId by remember { mutableStateOf<String?>(null) }
    var confirmCloseAll by remember { mutableStateOf(false) }

    BackHandler(enabled = active && (searchExpanded || searchQuery.isNotEmpty())) {
        searchQuery = ""
        searchExpanded = false
    }

    val connListState = rememberLazyListState()
    val isScrolled by remember {
        derivedStateOf {
            connListState.firstVisibleItemIndex > 0 || connListState.firstVisibleItemScrollOffset > 0
        }
    }
    val live = snapshot.phase.isLive
    LaunchedEffect(searchQuery, routeFilter) {
        connListState.scrollToItem(0)
        expandedConnId = null
    }
    val lifecycle = LocalLifecycleOwner.current.lifecycle
    LaunchedEffect(lifecycle, searchQuery, live, active) {
        if (!active || !live) return@LaunchedEffect
        lifecycle.repeatOnLifecycle(Lifecycle.State.STARTED) {
            if (searchQuery != connections.query) delay(300L)
            while (true) {
                viewModel.refreshConnections(searchQuery)
                delay(2500L)
            }
        }
    }

    val resolvedApps = remember { mutableStateMapOf<String, ResolvedAppInfo>() }
    val appCacheOrder = remember { ArrayDeque<String>() }

    fun appCacheKey(conn: ConnectionItem): String = "${conn.uid ?: -1}:${conn.processPath.trim()}"

    fun fallbackAppInfo(conn: ConnectionItem): ResolvedAppInfo {
        val rawPath = conn.processPath.trim()
        val uid = conn.uid
        return when {
            rawPath.isNotEmpty() -> {
                val base = rawPath.substringAfterLast('/').substringAfterLast('\\').ifBlank { rawPath }
                ResolvedAppInfo(label = base, packageName = rawPath.takeIf { it.contains('.') }, uid = uid)
            }
            uid == 0 -> ResolvedAppInfo(label = "系统内核", packageName = null, uid = 0)
            uid == 1000 -> ResolvedAppInfo(label = "Android 系统", packageName = "android", uid = 1000)
            uid != null -> ResolvedAppInfo(label = "UID $uid", packageName = null, uid = uid)
            else -> ResolvedAppInfo(label = "未知应用", packageName = null, uid = null)
        }
    }

    val currentQuery = connections.query == searchQuery
    val filteredConnections = remember(connections.items, routeFilter, currentQuery) {
        if (!currentQuery) emptyList() else connections.items.filter { it.matchesRoute(routeFilter) }
    }

    // Resolve PackageManager labels asynchronously off the main thread with bounded cache.
    LaunchedEffect(filteredConnections, active) {
        if (!active || filteredConnections.isEmpty()) return@LaunchedEffect
        val pending = linkedMapOf<String, Pair<String, Int?>>()
        for (conn in filteredConnections) {
            val key = appCacheKey(conn)
            if (key !in resolvedApps && key !in pending) {
                pending[key] = conn.processPath.trim() to conn.uid
            }
        }
        if (pending.isEmpty()) return@LaunchedEffect
        val pm = context.packageManager
        val batch = withContext(Dispatchers.IO) {
            fun labelForPackage(pkg: String): String? = runCatching {
                val ai = pm.getApplicationInfo(pkg, 0)
                pm.getApplicationLabel(ai).toString().takeIf { it.isNotBlank() }
            }.getOrNull()

            buildMap<String, ResolvedAppInfo>(pending.size) {
                for ((key, pair) in pending) {
                    val (rawPath, uid) = pair
                    val info = when {
                        rawPath.isNotEmpty() -> {
                            val label = labelForPackage(rawPath)
                            if (label != null) {
                                ResolvedAppInfo(label = label, packageName = rawPath, uid = uid)
                            } else {
                                val base = rawPath.substringAfterLast('/').substringAfterLast('\\').ifBlank { rawPath }
                                ResolvedAppInfo(label = base, packageName = rawPath.takeIf { it.contains('.') }, uid = uid)
                            }
                        }
                        uid != null -> {
                            val pkgs = runCatching { pm.getPackagesForUid(uid)?.filter { it.isNotBlank() } }.getOrNull().orEmpty()
                            val firstPkg = pkgs.firstOrNull()
                            val label = firstPkg?.let { labelForPackage(it) }
                            when {
                                pkgs.size > 1 && label != null ->
                                    ResolvedAppInfo(label = "$label 等 ${pkgs.size} 个应用", packageName = firstPkg, uid = uid)
                                label != null -> ResolvedAppInfo(label = label, packageName = firstPkg, uid = uid)
                                firstPkg != null -> ResolvedAppInfo(label = firstPkg, packageName = firstPkg, uid = uid)
                                uid == 0 -> ResolvedAppInfo(label = "系统内核", packageName = null, uid = 0)
                                uid == 1000 -> ResolvedAppInfo(label = "Android 系统", packageName = "android", uid = 1000)
                                else -> ResolvedAppInfo(label = "UID $uid", packageName = null, uid = uid)
                            }
                        }
                        else -> ResolvedAppInfo(label = "未知应用", packageName = null, uid = null)
                    }
                    put(key, info)
                }
            }
        }
        for ((key, info) in batch) {
            if (key !in resolvedApps) {
                while (appCacheOrder.size >= 256) {
                    val evicted = appCacheOrder.removeFirstOrNull() ?: break
                    resolvedApps.remove(evicted)
                }
                appCacheOrder.addLast(key)
            }
            resolvedApps[key] = info
        }
    }

    val empty = !live || filteredConnections.isEmpty()
    LaunchedEffect(isScrolled, empty) { onScrollStateChanged(!empty && isScrolled) }

    val canPage = active && live && currentQuery && connections.hasMore
    val tail = filteredConnections.lastOrNull()?.id
    var autoPages by remember(searchQuery, routeFilter, live, tail) { mutableStateOf(0) }
    var attempted by remember(searchQuery, routeFilter, live, tail) { mutableStateOf(-1) }
    val atEnd by remember(tail) {
        derivedStateOf {
            tail != null && connListState.layoutInfo.visibleItemsInfo.lastOrNull()?.key == tail
        }
    }
    val needPage = canPage && (empty || atEnd)
    LaunchedEffect(lifecycle, searchQuery, needPage, connections.loaded, connections.loading, routeFilter, tail) {
        lifecycle.repeatOnLifecycle(Lifecycle.State.STARTED) {
            if (needPage && connections.shouldAutoPage(autoPages, attempted)) {
                attempted = connections.loaded
                autoPages++
                viewModel.refreshConnections(searchQuery, append = true)
            }
        }
    }

    Column(
        modifier = Modifier
            .fillMaxSize()
            .background(cs.surface),
    ) {
        // Unified Single-Row Toolbar: Route Filter Chips (left) + Search / Close All (right)
        Row(
            modifier = Modifier
                .fillMaxWidth()
                .padding(start = 16.dp, end = 8.dp, top = 4.dp, bottom = 4.dp),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.SpaceBetween,
        ) {
            Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                listOf("ALL" to "全部", "PROXY" to "代理", "DIRECT" to "直连").forEach { (key, label) ->
                    M3FilterChip(
                        label = label,
                        selected = routeFilter == key,
                        onClick = { routeFilter = key },
                    )
                }
            }

            Row(verticalAlignment = Alignment.CenterVertically) {
                IconButton(
                    onClick = {
                        if (searchExpanded && searchQuery.isNotEmpty()) searchQuery = ""
                        searchExpanded = !searchExpanded
                    },
                    modifier = Modifier.size(48.dp),
                ) {
                    Icon(
                        imageVector = Icons.Outlined.Search,
                        contentDescription = "搜索",
                        tint = if (searchExpanded || searchQuery.isNotEmpty()) cs.primary else cs.onSurfaceVariant,
                        modifier = Modifier.size(21.dp),
                    )
                }
                IconButton(
                    enabled = snapshot.phase.isLive && connections.items.isNotEmpty(),
                    onClick = { confirmCloseAll = true },
                    modifier = Modifier.size(48.dp),
                ) {
                    Icon(
                        imageVector = Icons.Outlined.DeleteSweep,
                        contentDescription = "断开全部",
                        tint = if (snapshot.phase.isLive && connections.items.isNotEmpty()) {
                            cs.error
                        } else {
                            cs.onSurfaceVariant.copy(alpha = 0.4f)
                        },
                        modifier = Modifier.size(21.dp),
                    )
                }
            }
        }

        AnimatedVisibility(visible = searchExpanded || searchQuery.isNotEmpty()) {
            Box(
                modifier = Modifier
                    .fillMaxWidth()
                    .padding(horizontal = 16.dp)
                    .padding(bottom = 8.dp),
            ) {
                M3SearchField(
                    value = searchQuery,
                    onValueChange = { searchQuery = it },
                    placeholder = "搜索域名 / IP / 应用…",
                )
            }
        }

        Spacer(Modifier.height(4.dp))

        if (!snapshot.phase.isLive) {
            Box(
                modifier = Modifier
                    .fillMaxSize()
                    .windowInsetsPadding(WindowInsets.navigationBars)
                    .padding(bottom = FloatingNavClearance),
                contentAlignment = Alignment.Center,
            ) {
                TideEmptyState(
                    title = "未连接",
                    subtitle = "开启代理后将实时显示连接",
                )
            }
        } else if (filteredConnections.isEmpty()) {
            Box(
                modifier = Modifier
                    .fillMaxSize()
                    .windowInsetsPadding(WindowInsets.navigationBars)
                    .padding(bottom = FloatingNavClearance),
                contentAlignment = Alignment.Center,
            ) {
                Column(horizontalAlignment = Alignment.CenterHorizontally) {
                    TideEmptyState(
                        title = "暂无活跃连接",
                        subtitle = if (searchQuery.isNotBlank() || routeFilter != "ALL") "没有匹配项" else "等待网络流量",
                    )
                    if (canPage) {
                        FilledTonalButton(
                            enabled = !connections.loading,
                            onClick = { viewModel.refreshConnections(searchQuery, append = true) },
                        ) { Text("继续加载") }
                    }
                }
            }
        } else {
            LazyColumn(
                state = connListState,
                modifier = Modifier
                    .fillMaxSize()
                    .windowInsetsPadding(WindowInsets.navigationBars),
                contentPadding = PaddingValues(
                    start = 16.dp,
                    end = 16.dp,
                    top = 6.dp,
                    bottom = FloatingNavClearance + 16.dp,
                ),
                verticalArrangement = Arrangement.spacedBy(10.dp),
            ) {
                items(filteredConnections, key = { it.id }) { conn ->
                    val isExpanded = expandedConnId == conn.id
                    ConnectionTonalCard(
                        item = conn,
                        direct = conn.matchesRoute("DIRECT"),
                        appInfo = resolvedApps[appCacheKey(conn)] ?: fallbackAppInfo(conn),
                        expanded = isExpanded,
                        onToggleExpand = { expandedConnId = if (isExpanded) null else conn.id },
                        onClose = {
                            expandedConnId = null
                            viewModel.closeConnection(conn.id)
                        },
                        onAddDirect = { viewModel.addPersonalRule(conn.host, direct = true) },
                        onAddProxy = { viewModel.addPersonalRule(conn.host, direct = false) },
                    )
                }
                if (canPage && !connections.loading && !connections.shouldAutoPage(autoPages, attempted)) {
                    item {
                        Box(Modifier.fillMaxWidth(), contentAlignment = Alignment.Center) {
                            FilledTonalButton(onClick = {
                                viewModel.refreshConnections(searchQuery, append = true)
                            }) { Text("继续加载") }
                        }
                    }
                }
            }
        }
    }

    if (confirmCloseAll) {
        Dialog(onDismissRequest = { confirmCloseAll = false }) {
            Surface(
                modifier = Modifier.fillMaxWidth(),
                shape = TideRadii.Modal,
                color = cs.surfaceContainer,
                tonalElevation = 0.dp,
            ) {
                Column(
                    modifier = Modifier.padding(20.dp),
                    verticalArrangement = Arrangement.spacedBy(16.dp),
                ) {
                    Text(
                        text = "断开全部连接",
                        style = TideText.TitleMedium.copy(color = cs.onSurface),
                    )
                    Text(
                        text = "确认关闭当前全部活跃连接？正在进行的下载或长连接可能会中断。",
                        style = TideText.BodyMedium.copy(color = cs.onSurfaceVariant),
                    )
                    Row(
                        modifier = Modifier.fillMaxWidth(),
                        horizontalArrangement = Arrangement.spacedBy(8.dp, Alignment.End),
                    ) {
                        TextButton(onClick = { confirmCloseAll = false }) {
                            Text(text = "取消", style = TideText.LabelMedium.copy(color = cs.onSurfaceVariant))
                        }
                        FilledTonalButton(
                            onClick = {
                                confirmCloseAll = false
                                expandedConnId = null
                                viewModel.closeAllConnections()
                            },
                            shape = TideRadii.Pill,
                            colors = ButtonDefaults.filledTonalButtonColors(
                                containerColor = cs.errorContainer,
                                contentColor = cs.error,
                            ),
                        ) {
                            Text(text = "断开全部", style = TideText.LabelMedium.copy(color = cs.error))
                        }
                    }
                }
            }
        }
    }
}

private data class ResolvedAppInfo(
    val label: String,
    val packageName: String?,
    val uid: Int?,
)

@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun ConnectionTonalCard(
    item: ConnectionItem,
    direct: Boolean,
    appInfo: ResolvedAppInfo,
    expanded: Boolean,
    onToggleExpand: () -> Unit,
    onClose: () -> Unit,
    onAddDirect: () -> Unit,
    onAddProxy: () -> Unit,
) {
    val cs = MaterialTheme.colorScheme
    val totalTraffic = item.download + item.upload
    val routeLine = buildString {
        if (item.chains.isNotEmpty()) append(item.chains.reversed().joinToString(" → "))
        if (item.rule.isNotBlank()) {
            if (isNotEmpty()) append(" · ")
            append(item.rule)
            if (item.rulePayload.isNotBlank()) append("(${item.rulePayload})")
        }
    }

    Surface(
        onClick = onToggleExpand,
        modifier = Modifier
            .fillMaxWidth()
            .animateContentSize(
                animationSpec = tween(
                    durationMillis = TideMotion.MicroDurationMs,
                    easing = TideMotion.EmphasizedDecelerate,
                ),
            ),
        shape = TideRadii.Card,
        color = cs.surfaceContainer,
        tonalElevation = 0.dp,
    ) {
        Column(
            modifier = Modifier
                .fillMaxWidth()
                .padding(horizontal = 14.dp, vertical = 12.dp),
            verticalArrangement = Arrangement.spacedBy(10.dp),
        ) {
            Row(
                modifier = Modifier
                    .fillMaxWidth()
                    .defaultMinSize(minHeight = 40.dp),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(10.dp),
            ) {
                TideSignalDot(
                    color = if (direct) cs.onSurfaceVariant else cs.primary,
                    size = 7.dp,
                    hollow = direct,
                )
                Column(
                    modifier = Modifier.weight(1f),
                    verticalArrangement = Arrangement.spacedBy(4.dp),
                ) {
                    Text(
                        text = item.host,
                        style = TideText.MonoMetric.copy(color = cs.onSurface),
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                    )
                    Surface(
                        shape = TideRadii.Control,
                        color = cs.surfaceContainerHigh,
                        tonalElevation = 0.dp,
                    ) {
                        Text(
                            text = appInfo.label,
                            style = TideText.LabelMedium.copy(color = cs.onSurfaceVariant),
                            maxLines = 1,
                            overflow = TextOverflow.Ellipsis,
                            modifier = Modifier.padding(horizontal = 6.dp, vertical = 1.dp),
                        )
                    }
                }
                Surface(
                    shape = TideRadii.Pill,
                    color = cs.surfaceContainerHigh,
                    tonalElevation = 0.dp,
                ) {
                    Text(
                        text = TideFormat.bytes(totalTraffic),
                        style = TideText.MonoMetric.copy(color = cs.onSurfaceVariant),
                        modifier = Modifier.padding(horizontal = 10.dp, vertical = 4.dp),
                        maxLines = 1,
                    )
                }
            }

            AnimatedVisibility(visible = expanded) {
                Column(
                    modifier = Modifier.fillMaxWidth(),
                    verticalArrangement = Arrangement.spacedBy(8.dp),
                ) {
                    HorizontalDivider(thickness = 1.dp, color = cs.outlineVariant)
                    Text(text = item.host, style = TideText.MonoMetric.copy(color = cs.onSurface))
                    val appDetailSuffix = listOfNotNull(
                        appInfo.packageName?.takeIf { it != appInfo.label },
                        appInfo.uid?.let { "UID $it" },
                    ).joinToString(" · ")
                    Text(
                        text = if (appDetailSuffix.isNotEmpty()) {
                            "应用：${appInfo.label} ($appDetailSuffix)"
                        } else {
                            "应用：${appInfo.label}"
                        },
                        style = TideText.LabelMedium.copy(color = cs.onSurfaceVariant),
                        maxLines = 2,
                        overflow = TextOverflow.Ellipsis,
                    )
                    val validHost = item.host.isRuleHost()
                    if (routeLine.isNotBlank()) {
                        Text(
                            text = routeLine,
                            style = TideText.LabelMedium.copy(color = cs.onSurfaceVariant),
                            maxLines = 2,
                            overflow = TextOverflow.Ellipsis,
                        )
                    }
                    Text(
                        text = "${item.network.ifBlank { "tcp" }.uppercase()} :${item.destinationPort.ifBlank { "-" }}  ·  ↓${TideFormat.bytes(item.download)}  ↑${TideFormat.bytes(item.upload)}",
                        style = TideText.MonoMetric.copy(color = cs.onSurfaceVariant),
                    )
                    FlowRow(
                        modifier = Modifier.fillMaxWidth(),
                        horizontalArrangement = Arrangement.spacedBy(8.dp),
                    ) {
                        FilledTonalButton(
                            enabled = validHost,
                            onClick = onAddDirect,
                            shape = TideRadii.Pill,
                            contentPadding = PaddingValues(horizontal = 12.dp, vertical = 4.dp),
                            colors = ButtonDefaults.filledTonalButtonColors(
                                containerColor = cs.surfaceContainerHigh,
                                contentColor = cs.onSurface,
                            ),
                        ) {
                            Text(text = "+ 直连", style = TideText.LabelMedium)
                        }
                        FilledTonalButton(
                            enabled = validHost,
                            onClick = onAddProxy,
                            shape = TideRadii.Pill,
                            contentPadding = PaddingValues(horizontal = 12.dp, vertical = 4.dp),
                            colors = ButtonDefaults.filledTonalButtonColors(
                                containerColor = cs.primaryContainer,
                                contentColor = cs.onPrimaryContainer,
                            ),
                        ) {
                            Text(text = "+ 代理", style = TideText.LabelMedium)
                        }
                        FilledTonalButton(
                            onClick = onClose,
                            shape = TideRadii.Pill,
                            contentPadding = PaddingValues(horizontal = 12.dp, vertical = 4.dp),
                            colors = ButtonDefaults.filledTonalButtonColors(
                                containerColor = cs.errorContainer,
                                contentColor = cs.error,
                            ),
                        ) {
                            Text(text = "断开", style = TideText.LabelMedium.copy(color = cs.error))
                        }
                    }
                }
            }
        }
    }
}
