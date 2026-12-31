package com.kray7erld.tide07.ui.channels

import android.content.ClipData
import android.content.ClipboardManager
import android.content.Context
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.outlined.DeleteSweep
import androidx.compose.material.icons.outlined.Pause
import androidx.compose.material.icons.outlined.PlayArrow
import androidx.compose.material.icons.outlined.Search
import androidx.compose.material3.Icon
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
import androidx.compose.ui.draw.clip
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
import com.kray7erld.tide07.ui.theme.TideRadii
import com.kray7erld.tide07.ui.theme.TideSignalDot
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
    var searchExpanded by rememberSaveable { mutableStateOf(false) }
    var expandedConnId by remember { mutableStateOf<String?>(null) }
    var logLevelFilter by rememberSaveable { mutableStateOf("ALL") }
    var logPaused by rememberSaveable { mutableStateOf(false) }

    LaunchedEffect(searchQuery, subTab, snapshot.phase) {
        if (subTab != "connections" || !snapshot.phase.isLive) return@LaunchedEffect
        delay(300L)
        viewModel.refreshConnections(query = searchQuery, reset = true)
    }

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
        // Single-Row Toolbar: Tabs + Icon Actions
        Row(
            modifier = Modifier
                .fillMaxWidth()
                .height(48.dp)
                .padding(horizontal = 16.dp),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.SpaceBetween,
        ) {
            Row(horizontalArrangement = Arrangement.spacedBy(18.dp)) {
                TideUnderlineTab(
                    text = "连接",
                    count = connections.totalCount,
                    selected = subTab == "connections",
                    onClick = { subTab = "connections" },
                )
                TideUnderlineTab(
                    text = "日志",
                    count = logs.size,
                    selected = subTab == "logs",
                    onClick = { subTab = "logs" },
                )
            }

            Row(
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(4.dp),
            ) {
                if (subTab == "connections") {
                    Box(
                        modifier = Modifier
                            .size(36.dp)
                            .clip(TideRadii.Control)
                            .background(if (searchExpanded || searchQuery.isNotEmpty()) TideColors.SurfaceAlt else TideColors.Bg)
                            .clickable {
                                if (searchExpanded && searchQuery.isNotEmpty()) searchQuery = ""
                                searchExpanded = !searchExpanded
                            },
                        contentAlignment = Alignment.Center,
                    ) {
                        Icon(
                            imageVector = Icons.Outlined.Search,
                            contentDescription = "搜索",
                            tint = if (searchExpanded || searchQuery.isNotEmpty()) TideColors.Accent else TideColors.InkSecondary,
                            modifier = Modifier.size(19.dp),
                        )
                    }
                    Box(
                        modifier = Modifier
                            .size(36.dp)
                            .clip(TideRadii.Control)
                            .clickable(enabled = snapshot.phase.isLive && connections.items.isNotEmpty()) {
                                viewModel.closeAllConnections()
                            },
                        contentAlignment = Alignment.Center,
                    ) {
                        Icon(
                            imageVector = Icons.Outlined.DeleteSweep,
                            contentDescription = "断开全部",
                            tint = if (snapshot.phase.isLive && connections.items.isNotEmpty()) {
                                TideColors.Danger
                            } else {
                                TideColors.InkMuted.copy(alpha = 0.4f)
                            },
                            modifier = Modifier.size(19.dp),
                        )
                    }
                } else {
                    Box(
                        modifier = Modifier
                            .size(36.dp)
                            .clip(TideRadii.Control)
                            .clickable { logPaused = !logPaused },
                        contentAlignment = Alignment.Center,
                    ) {
                        Icon(
                            imageVector = if (logPaused) Icons.Outlined.PlayArrow else Icons.Outlined.Pause,
                            contentDescription = if (logPaused) "继续" else "暂停",
                            tint = if (logPaused) TideColors.Warning else TideColors.InkSecondary,
                            modifier = Modifier.size(19.dp),
                        )
                    }
                    Box(
                        modifier = Modifier
                            .size(36.dp)
                            .clip(TideRadii.Control)
                            .clickable(enabled = logs.isNotEmpty()) { viewModel.clearLocalLogs() },
                        contentAlignment = Alignment.Center,
                    ) {
                        Icon(
                            imageVector = Icons.Outlined.DeleteSweep,
                            contentDescription = "清空日志",
                            tint = if (logs.isNotEmpty()) TideColors.InkSecondary else TideColors.InkMuted.copy(alpha = 0.4f),
                            modifier = Modifier.size(19.dp),
                        )
                    }
                }
            }
        }
        TideHairline()

        if (subTab == "connections") {
            AnimatedVisibility(visible = searchExpanded || searchQuery.isNotEmpty()) {
                Column(
                    modifier = Modifier
                        .fillMaxWidth()
                        .padding(horizontal = 16.dp, vertical = 4.dp),
                ) {
                    TideUnderlineSearchField(
                        value = searchQuery,
                        onValueChange = { searchQuery = it },
                        placeholder = "搜索域名 / IP / 应用…",
                    )
                }
            }

            // Route Filter Strip (全部 / 代理 / 直连)
            Row(
                modifier = Modifier
                    .fillMaxWidth()
                    .padding(horizontal = 16.dp),
                horizontalArrangement = Arrangement.spacedBy(16.dp),
            ) {
                listOf("ALL" to "全部", "PROXY" to "代理", "DIRECT" to "直连").forEach { (key, label) ->
                    TideUnderlineTab(
                        text = label,
                        selected = routeFilter == key,
                        onClick = { routeFilter = key },
                    )
                }
            }
            TideHairline()

            if (!snapshot.phase.isLive) {
                TideEmptyState(
                    title = "未连接",
                    subtitle = "开启代理后将实时显示连接",
                )
            } else if (filteredConnections.isEmpty()) {
                TideEmptyState(
                    title = "暂无活跃连接",
                    subtitle = if (searchQuery.isNotBlank() || routeFilter != "ALL") "没有匹配项" else "等待网络流量",
                )
            } else {
                LazyColumn(
                    modifier = Modifier.fillMaxSize(),
                    contentPadding = PaddingValues(horizontal = 16.dp, vertical = 4.dp),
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
                        CompactConnectionRow(
                            item = conn,
                            direct = isDirectConnection(conn),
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
                    }
                }
            }
        } else {
            Row(
                modifier = Modifier
                    .fillMaxWidth()
                    .padding(horizontal = 16.dp),
                horizontalArrangement = Arrangement.spacedBy(16.dp),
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
                    subtitle = "引擎运行后自动拉取核心日志",
                )
            } else {
                LazyColumn(
                    modifier = Modifier.fillMaxSize(),
                    contentPadding = PaddingValues(horizontal = 16.dp, vertical = 4.dp),
                ) {
                    items(filteredLogs, key = { it.seq }) { entry ->
                        CompactLogRow(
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
private fun CompactConnectionRow(
    item: ConnectionItem,
    direct: Boolean,
    appLabel: String,
    expanded: Boolean,
    onToggleExpand: () -> Unit,
    onClose: () -> Unit,
    onAddDirect: () -> Unit,
    onAddProxy: () -> Unit,
) {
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
        // Focused 3-Anchor Row: Route Dot + Host + Traffic
        Row(
            modifier = Modifier.fillMaxWidth(),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(9.dp),
        ) {
            TideSignalDot(
                color = if (direct) TideColors.InkMuted else TideColors.BrandSignal,
                size = 6.dp,
                hollow = direct,
            )
            Column(modifier = Modifier.weight(1f)) {
                Text(
                    text = item.host,
                    style = TideText.Mono.copy(
                        fontWeight = FontWeight.Medium,
                        color = TideColors.Ink,
                    ),
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
                if (appLabel.isNotBlank()) {
                    Text(
                        text = appLabel,
                        style = TideText.Caption,
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                    )
                }
            }
            Text(
                text = TideFormat.bytes(totalTraffic),
                style = TideText.Caption.copy(color = TideColors.InkSecondary),
                maxLines = 1,
            )
        }

        // Expandable Details + Actions
        AnimatedVisibility(visible = expanded) {
            Column(
                modifier = Modifier
                    .fillMaxWidth()
                    .padding(start = 15.dp, top = 6.dp),
                verticalArrangement = Arrangement.spacedBy(6.dp),
            ) {
                if (routeLine.isNotBlank()) {
                    Text(
                        text = routeLine,
                        style = TideText.Caption.copy(color = TideColors.InkSecondary),
                        maxLines = 2,
                        overflow = TextOverflow.Ellipsis,
                    )
                }
                Text(
                    text = "${item.network.ifBlank { "tcp" }.uppercase()} :${item.destinationPort.ifBlank { "-" }}  ·  ↓${TideFormat.bytes(item.download)} ↑${TideFormat.bytes(item.upload)}",
                    style = TideText.Caption,
                )
                Row(
                    modifier = Modifier.fillMaxWidth(),
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.SpaceBetween,
                ) {
                    Row(horizontalArrangement = Arrangement.spacedBy(16.dp)) {
                        TideEditorialTrigger(text = "+ 直连", onClick = onAddDirect)
                        TideEditorialTrigger(
                            text = "+ 代理",
                            onClick = onAddProxy,
                            active = true,
                            underlined = false,
                        )
                    }
                    TideEditorialTrigger(text = "断开", onClick = onClose, danger = true)
                }
            }
        }
    }
}

@Composable
private fun CompactLogRow(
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
            .padding(vertical = 8.dp),
        verticalArrangement = Arrangement.spacedBy(2.dp),
    ) {
        Row(
            modifier = Modifier.fillMaxWidth(),
            horizontalArrangement = Arrangement.SpaceBetween,
        ) {
            Text(text = entry.level, style = TideText.Caption.copy(color = levelColor))
            if (entry.time.isNotBlank()) {
                Text(text = entry.time, style = TideText.Caption)
            }
        }
        Text(
            text = entry.payload,
            style = TideText.Mono.copy(color = TideColors.InkSecondary),
            maxLines = 3,
            overflow = TextOverflow.Ellipsis,
        )
    }
}
