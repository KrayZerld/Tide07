package com.kray7erld.tide07.ui.channels

import androidx.compose.animation.AnimatedVisibility
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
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
import androidx.compose.foundation.lazy.itemsIndexed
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
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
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
import com.kray7erld.tide07.ui.theme.TideColors
import com.kray7erld.tide07.ui.theme.TideEmptyState
import com.kray7erld.tide07.ui.theme.TideRadii
import com.kray7erld.tide07.ui.theme.TideSignalDot
import com.kray7erld.tide07.ui.theme.TideText
import kotlinx.coroutines.delay

@Composable
fun ConnectionsChannel(
    viewModel: TideViewModel,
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
    LaunchedEffect(lifecycle, searchQuery, live) {
        if (!live) return@LaunchedEffect
        lifecycle.repeatOnLifecycle(Lifecycle.State.STARTED) {
            if (searchQuery != connections.query) delay(300L)
            while (true) {
                viewModel.refreshConnections(searchQuery)
                delay(2500L)
            }
        }
    }

    val appLabelCache = remember { mutableMapOf<String, String>() }
    fun resolveAppLabel(pkg: String): String {
        if (pkg.isBlank()) return ""
        return appLabelCache.getOrPut(pkg) {
            runCatching {
                val pm = context.packageManager
                val ai = pm.getApplicationInfo(pkg, 0)
                pm.getApplicationLabel(ai).toString()
            }.getOrDefault(pkg)
        }
    }

    val currentQuery = connections.query == searchQuery
    val filteredConnections = remember(connections.items, routeFilter, currentQuery) {
        if (!currentQuery) emptyList() else connections.items.filter { it.matchesRoute(routeFilter) }
    }
    val empty = !live || filteredConnections.isEmpty()
    LaunchedEffect(isScrolled, empty) { onScrollStateChanged(!empty && isScrolled) }

    val canPage = live && currentQuery && connections.hasMore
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
                    onClick = { viewModel.closeAllConnections() },
                    modifier = Modifier.size(48.dp),
                ) {
                    Icon(
                        imageVector = Icons.Outlined.DeleteSweep,
                        contentDescription = "断开全部",
                        tint = if (snapshot.phase.isLive && connections.items.isNotEmpty()) {
                            TideColors.Danger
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
        HorizontalDivider(thickness = 1.dp, color = cs.outlineVariant)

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
                contentPadding = PaddingValues(bottom = FloatingNavClearance + 16.dp),
            ) {
                itemsIndexed(filteredConnections, key = { _, it -> it.id }) { index, conn ->
                    val isExpanded = expandedConnId == conn.id
                    FullWidthConnectionRow(
                        item = conn,
                        direct = conn.matchesRoute("DIRECT"),
                        appLabel = resolveAppLabel(conn.processPath),
                        expanded = isExpanded,
                        onToggleExpand = { expandedConnId = if (isExpanded) null else conn.id },
                        onClose = {
                            expandedConnId = null
                            viewModel.closeConnection(conn.id)
                        },
                        onAddDirect = { viewModel.addPersonalRule(conn.host, direct = true) },
                        onAddProxy = { viewModel.addPersonalRule(conn.host, direct = false) },
                    )
                    if (index < filteredConnections.lastIndex) {
                        HorizontalDivider(thickness = 1.dp, color = cs.outlineVariant)
                    }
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
}

@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun FullWidthConnectionRow(
    item: ConnectionItem,
    direct: Boolean,
    appLabel: String,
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

    Column(
        modifier = Modifier
            .fillMaxWidth()
            .background(if (expanded) cs.surfaceContainerLow else cs.surface)
            .clickable(onClick = onToggleExpand)
            .padding(horizontal = 16.dp, vertical = 12.dp),
        verticalArrangement = Arrangement.spacedBy(8.dp),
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
                verticalArrangement = Arrangement.spacedBy(2.dp),
            ) {
                Text(
                    text = item.host,
                    style = TideText.MonoMetric.copy(color = cs.onSurface),
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
                if (appLabel.isNotBlank()) {
                    Text(
                        text = appLabel,
                        style = TideText.LabelMedium.copy(color = cs.onSurfaceVariant),
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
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
            Surface(
                modifier = Modifier.fillMaxWidth(),
                shape = TideRadii.Control,
                color = cs.surfaceContainer,
                tonalElevation = 0.dp,
            ) {
                Column(
                    modifier = Modifier.padding(12.dp),
                    verticalArrangement = Arrangement.spacedBy(8.dp),
                ) {
                    Text(text = item.host, style = TideText.MonoMetric.copy(color = cs.onSurface))
                    val validHost = item.host.isRuleHost()
                    if (routeLine.isNotBlank()) {
                        Text(
                            text = routeLine,
                            style = TideText.BodyMuted,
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
                                containerColor = TideColors.DangerContainer,
                                contentColor = TideColors.Danger,
                            ),
                        ) {
                            Text(text = "断开", style = TideText.LabelMedium.copy(color = TideColors.Danger))
                        }
                    }
                }
            }
        }
    }
}
