package com.kray7erld.tide07.ui.channels

import android.content.ClipData
import android.content.ClipboardManager
import android.content.Context
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import com.kray7erld.tide07.ui.model.ConnectionItem
import com.kray7erld.tide07.ui.model.LogEntryItem
import com.kray7erld.tide07.ui.model.TideFormat
import com.kray7erld.tide07.ui.state.TideViewModel
import com.kray7erld.tide07.ui.theme.TideColors
import com.kray7erld.tide07.ui.theme.TideEditorialTrigger
import com.kray7erld.tide07.ui.theme.TideEmptyState
import com.kray7erld.tide07.ui.theme.TideHairline
import com.kray7erld.tide07.ui.theme.TidePageHeader
import com.kray7erld.tide07.ui.theme.TideText
import com.kray7erld.tide07.ui.theme.TideUnderlineSearchField
import com.kray7erld.tide07.ui.theme.TideUnderlineTab
import kotlinx.coroutines.delay

private fun isDirectConnection(item: ConnectionItem): Boolean {
    return item.chains.any { it.trim().equals("DIRECT", ignoreCase = true) }
}

@Composable
fun ConnectionsChannel(viewModel: TideViewModel) {
    val snapshot by viewModel.snapshot.collectAsStateWithLifecycle()
    val connections by viewModel.connections.collectAsStateWithLifecycle()
    val logs by viewModel.logs.collectAsStateWithLifecycle()
    val context = LocalContext.current

    var subTab by rememberSaveable { mutableStateOf("connections") } // connections | logs
    var routeFilter by rememberSaveable { mutableStateOf("ALL") } // ALL | PROXY | DIRECT
    var searchQuery by rememberSaveable { mutableStateOf("") }
    var expandedConnId by remember { mutableStateOf<String?>(null) }
    var logLevelFilter by rememberSaveable { mutableStateOf("ALL") }
    var logPaused by rememberSaveable { mutableStateOf(false) }

    // Debounced search query for connections
    LaunchedEffect(searchQuery, subTab, snapshot.phase) {
        if (subTab != "connections" || !snapshot.phase.isLive) return@LaunchedEffect
        delay(300L)
        viewModel.refreshConnections(query = searchQuery, reset = true)
    }

    // Periodic refresh while active on this channel (do not clobber scrolled pagination)
    LaunchedEffect(subTab, snapshot.phase, logPaused) {
        if (!snapshot.phase.isLive) return@LaunchedEffect
        while (true) {
            if (subTab == "connections") {
                if (connections.items.size <= 50) {
                    viewModel.refreshConnections(query = searchQuery, reset = true)
                }
            } else if (!logPaused) {
                viewModel.fetchLogs(reset = false)
            }
            delay(2500L)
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

    val filteredConnections = remember(connections.items, routeFilter) {
        when (routeFilter) {
            "DIRECT" -> connections.items.filter { isDirectConnection(it) }
            "PROXY" -> connections.items.filter { !isDirectConnection(it) }
            else -> connections.items
        }
    }

    Column(
        modifier = Modifier
            .fillMaxSize()
            .background(TideColors.Bg),
    ) {
        // Editorial Page Header + Global Right Actions
        Column(
            modifier = Modifier
                .fillMaxWidth()
                .padding(horizontal = 18.dp)
                .padding(top = 18.dp),
        ) {
            TidePageHeader(
                eyebrow = "04 · CONNECTIONS",
                title = "连接",
                trailing = {
                    Row(
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.spacedBy(14.dp),
                    ) {
                        if (subTab == "connections") {
                            TideEditorialTrigger(
                                text = "REFRESH",
                                onClick = { viewModel.refreshConnections(searchQuery, reset = true) },
                                enabled = snapshot.phase.isLive,
                            )
                            TideEditorialTrigger(
                                text = "CLOSE ALL",
                                onClick = viewModel::closeAllConnections,
                                enabled = snapshot.phase.isLive && connections.items.isNotEmpty(),
                                danger = true,
                            )
                        } else {
                            TideEditorialTrigger(
                                text = if (logPaused) "PAUSED" else "PAUSE",
                                onClick = { logPaused = !logPaused },
                                active = logPaused,
                                underlined = false,
                            )
                            TideEditorialTrigger(
                                text = "CLEAR",
                                onClick = viewModel::clearLocalLogs,
                                enabled = logs.isNotEmpty(),
                            )
                        }
                    }
                },
            )
        }

        // Primary Sub-Tab Underline Switch (CONNECTIONS / LOGS)
        Row(
            modifier = Modifier
                .fillMaxWidth()
                .padding(horizontal = 18.dp),
            horizontalArrangement = Arrangement.spacedBy(20.dp),
        ) {
            TideUnderlineTab(
                text = "CONNECTIONS",
                count = connections.totalCount,
                selected = subTab == "connections",
                onClick = { subTab = "connections" },
            )
            TideUnderlineTab(
                text = "LOGS",
                count = logs.size,
                selected = subTab == "logs",
                onClick = { subTab = "logs" },
            )
        }
        TideHairline()

        if (subTab == "connections") {
            // Search + Route Filter Sub-bar (ALL / PROXY / DIRECT)
            Column(
                modifier = Modifier
                    .fillMaxWidth()
                    .padding(horizontal = 18.dp),
            ) {
                TideUnderlineSearchField(
                    value = searchQuery,
                    onValueChange = { searchQuery = it },
                    placeholder = "过滤域名 / IP / 规则 / 应用…",
                )
                Row(
                    modifier = Modifier.fillMaxWidth(),
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.SpaceBetween,
                ) {
                    Row(horizontalArrangement = Arrangement.spacedBy(16.dp)) {
                        listOf("ALL", "PROXY", "DIRECT").forEach { filter ->
                            TideUnderlineTab(
                                text = filter,
                                selected = routeFilter == filter,
                                onClick = { routeFilter = filter },
                            )
                        }
                    }
                    Text(
                        text = "${filteredConnections.size} / ${connections.total}",
                        style = TideText.Caption,
                    )
                }
            }
            TideHairline()

            if (!snapshot.phase.isLive) {
                TideEmptyState(
                    title = "引擎未运行",
                    subtitle = "开启 VPN 后将实时展示活跃连接与分流命中详情",
                )
            } else if (filteredConnections.isEmpty()) {
                TideEmptyState(
                    title = "暂无活跃连接",
                    subtitle = if (searchQuery.isNotBlank() || routeFilter != "ALL") {
                        "当前筛选条件下没有匹配的连接"
                    } else {
                        "等待设备产生网络流量"
                    },
                )
            } else {
                LazyColumn(
                    modifier = Modifier.fillMaxSize(),
                    contentPadding = PaddingValues(horizontal = 18.dp, vertical = 4.dp),
                ) {
                    itemsIndexed(filteredConnections, key = { _, it -> it.id }) { index, conn ->
                        if (routeFilter == "ALL" &&
                            index == filteredConnections.lastIndex &&
                            connections.items.size < connections.total &&
                            !connections.loading
                        ) {
                            LaunchedEffect(connections.items.size) {
                                viewModel.refreshConnections(searchQuery, reset = false)
                            }
                        }
                        val isExpanded = expandedConnId == conn.id
                        EditorialConnectionRow(
                            item = conn,
                            appLabel = resolveAppLabel(conn.processPath),
                            expanded = isExpanded,
                            onToggleExpand = {
                                expandedConnId = if (isExpanded) null else conn.id
                            },
                            onClose = {
                                expandedConnId = null
                                viewModel.closeConnection(conn.id)
                            },
                            onAddDirect = {
                                viewModel.addPersonalRule(conn.host, direct = true)
                            },
                            onAddProxy = {
                                viewModel.addPersonalRule(conn.host, direct = false)
                            },
                        )
                    }
                }
            }
        } else {
            // Logs Level Filter Underline Tabs
            Row(
                modifier = Modifier
                    .fillMaxWidth()
                    .padding(horizontal = 18.dp),
                horizontalArrangement = Arrangement.spacedBy(16.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                listOf("ALL", "INFO", "WARN", "ERROR").forEach { lvl ->
                    TideUnderlineTab(
                        text = lvl,
                        selected = logLevelFilter == lvl,
                        onClick = { logLevelFilter = lvl },
                    )
                }
            }
            TideHairline()

            val filteredLogs = remember(logs, logLevelFilter) {
                if (logLevelFilter == "ALL") logs.asReversed()
                else logs.filter { it.level.startsWith(logLevelFilter.take(4)) }.asReversed()
            }

            if (filteredLogs.isEmpty()) {
                TideEmptyState(
                    title = "暂无日志",
                    subtitle = "引擎运行后将增量拉取 Concord 核心日志（有界 300 条）",
                )
            } else {
                LazyColumn(
                    modifier = Modifier.fillMaxSize(),
                    contentPadding = PaddingValues(horizontal = 18.dp, vertical = 4.dp),
                ) {
                    items(filteredLogs, key = { it.seq }) { entry ->
                        EditorialLogRow(
                            entry = entry,
                            onCopy = {
                                val cm = context.getSystemService(Context.CLIPBOARD_SERVICE) as? ClipboardManager
                                cm?.setPrimaryClip(ClipData.newPlainText("tide07-log", entry.payload))
                                viewModel.toast("已复制日志")
                            },
                        )
                    }
                }
            }
        }
    }
}

@Composable
private fun EditorialConnectionRow(
    item: ConnectionItem,
    appLabel: String,
    expanded: Boolean,
    onToggleExpand: () -> Unit,
    onClose: () -> Unit,
    onAddDirect: () -> Unit,
    onAddProxy: () -> Unit,
) {
    val targetText = if (item.destinationPort.isNotBlank()) {
        "${item.host}:${item.destinationPort}"
    } else {
        item.host
    }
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
            .drawBehind {
                val stroke = 1.dp.toPx()
                drawLine(
                    color = if (expanded) TideColors.RuleStrong else TideColors.Rule,
                    start = Offset(0f, size.height - stroke / 2f),
                    end = Offset(size.width, size.height - stroke / 2f),
                    strokeWidth = stroke,
                )
            }
            .clickable(onClick = onToggleExpand)
            .padding(vertical = 11.dp),
        verticalArrangement = Arrangement.spacedBy(4.dp),
    ) {
        // Line 1: NET + target + / app
        Row(
            modifier = Modifier.fillMaxWidth(),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(7.dp),
        ) {
            Text(
                text = item.network.ifBlank { "tcp" }.uppercase(),
                style = TideText.Caption,
            )
            Text(
                text = targetText,
                style = TideText.Mono.copy(
                    fontWeight = FontWeight.Medium,
                    color = TideColors.Ink,
                ),
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
                modifier = Modifier.weight(1f, fill = false),
            )
            if (appLabel.isNotBlank()) {
                Text(
                    text = "/ $appLabel",
                    style = TideText.Caption.copy(color = TideColors.Accent),
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
            }
        }

        // Line 2: chains · rule + traffic totals
        Row(
            modifier = Modifier.fillMaxWidth(),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.SpaceBetween,
        ) {
            Text(
                text = routeLine.ifBlank { item.destinationIp.ifBlank { "—" } },
                style = TideText.Caption.copy(color = TideColors.InkSecondary),
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
                modifier = Modifier.weight(1f),
            )
            Spacer(Modifier.width(10.dp))
            Text(
                text = "↓${TideFormat.bytes(item.download)} · ↑${TideFormat.bytes(item.upload)}",
                style = TideText.Caption,
                maxLines = 1,
            )
        }

        // Expandable Frameless Action Bar (keeps list density high by default)
        AnimatedVisibility(visible = expanded) {
            Row(
                modifier = Modifier
                    .fillMaxWidth()
                    .padding(top = 6.dp),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.SpaceBetween,
            ) {
                Row(horizontalArrangement = Arrangement.spacedBy(16.dp)) {
                    TideEditorialTrigger(
                        text = "+ DIRECT",
                        onClick = onAddDirect,
                    )
                    TideEditorialTrigger(
                        text = "+ PROXY",
                        onClick = onAddProxy,
                        active = true,
                        underlined = false,
                    )
                }
                TideEditorialTrigger(
                    text = "CLOSE",
                    onClick = onClose,
                    danger = true,
                )
            }
        }
    }
}

@Composable
private fun EditorialLogRow(
    entry: LogEntryItem,
    onCopy: () -> Unit,
) {
    val levelColor = when {
        entry.level.startsWith("ERR") -> TideColors.Danger
        entry.level.startsWith("WARN") -> TideColors.Warning
        else -> TideColors.Accent
    }
    Column(
        modifier = Modifier
            .fillMaxWidth()
            .drawBehind {
                val stroke = 1.dp.toPx()
                drawLine(
                    color = TideColors.Rule,
                    start = Offset(0f, size.height - stroke / 2f),
                    end = Offset(size.width, size.height - stroke / 2f),
                    strokeWidth = stroke,
                )
            }
            .clickable(onClick = onCopy)
            .padding(vertical = 9.dp),
        verticalArrangement = Arrangement.spacedBy(3.dp),
    ) {
        Row(
            modifier = Modifier.fillMaxWidth(),
            horizontalArrangement = Arrangement.SpaceBetween,
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Text(
                text = "#${entry.seq}  ${entry.level}",
                style = TideText.Caption.copy(color = levelColor),
            )
            if (entry.time.isNotBlank()) {
                Text(text = entry.time, style = TideText.Caption)
            }
        }
        Text(
            text = entry.payload,
            style = TideText.Mono.copy(color = TideColors.InkSecondary),
            maxLines = 4,
            overflow = TextOverflow.Ellipsis,
        )
    }
}
