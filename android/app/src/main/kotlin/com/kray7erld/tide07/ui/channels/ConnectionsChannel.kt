package com.kray7erld.tide07.ui.channels

import android.content.ClipData
import android.content.ClipboardManager
import android.content.Context
import android.content.pm.PackageManager
import androidx.compose.foundation.background
import androidx.compose.foundation.border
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
import androidx.compose.ui.draw.clip
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import com.kray7erld.tide07.ui.model.ConnectionItem
import com.kray7erld.tide07.ui.model.LogEntryItem
import com.kray7erld.tide07.ui.model.TideFormat
import com.kray7erld.tide07.ui.state.TideViewModel
import com.kray7erld.tide07.ui.theme.TideCard
import com.kray7erld.tide07.ui.theme.TideColors
import com.kray7erld.tide07.ui.theme.TideEmptyState
import com.kray7erld.tide07.ui.theme.TideGhostButton
import com.kray7erld.tide07.ui.theme.TideHairline
import com.kray7erld.tide07.ui.theme.TidePill
import com.kray7erld.tide07.ui.theme.TideRadii
import com.kray7erld.tide07.ui.theme.TideText
import com.kray7erld.tide07.ui.theme.TideTextField
import kotlinx.coroutines.delay

@Composable
fun ConnectionsChannel(viewModel: TideViewModel) {
    val snapshot by viewModel.snapshot.collectAsStateWithLifecycle()
    val connections by viewModel.connections.collectAsStateWithLifecycle()
    val logs by viewModel.logs.collectAsStateWithLifecycle()
    val context = LocalContext.current

    var subTab by rememberSaveable { mutableStateOf("connections") } // connections | logs
    var searchQuery by rememberSaveable { mutableStateOf("") }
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

    Column(modifier = Modifier.fillMaxSize()) {
        // Sub-tab segmented switch
        Row(
            modifier = Modifier
                .fillMaxWidth()
                .padding(horizontal = 14.dp, vertical = 10.dp),
            horizontalArrangement = Arrangement.spacedBy(8.dp),
        ) {
            TidePill(
                text = "CONNECTIONS (${connections.totalCount})",
                selected = subTab == "connections",
                onClick = { subTab = "connections" },
                modifier = Modifier.weight(1f),
            )
            TidePill(
                text = "LOGS (${logs.size})",
                selected = subTab == "logs",
                onClick = { subTab = "logs" },
                modifier = Modifier.weight(1f),
            )
        }

        if (subTab == "connections") {
            // Search & bulk close
            Column(
                modifier = Modifier
                    .fillMaxWidth()
                    .padding(horizontal = 14.dp, vertical = 4.dp),
                verticalArrangement = Arrangement.spacedBy(8.dp),
            ) {
                TideTextField(
                    value = searchQuery,
                    onValueChange = { searchQuery = it },
                    placeholder = "搜索域名 / IP / 规则 / 应用...",
                )
                Row(
                    modifier = Modifier.fillMaxWidth(),
                    horizontalArrangement = Arrangement.SpaceBetween,
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    Text(
                        text = "SHOWING ${connections.items.size} / ${connections.total} (EST ${connections.totalCount})",
                        style = TideText.Caption,
                    )
                    Row(horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                        TideGhostButton(
                            text = "REFRESH",
                            onClick = { viewModel.refreshConnections(searchQuery, reset = true) },
                            enabled = snapshot.phase.isLive,
                            modifier = Modifier.height(28.dp),
                        )
                        TideGhostButton(
                            text = "CLOSE ALL",
                            onClick = viewModel::closeAllConnections,
                            enabled = snapshot.phase.isLive && connections.items.isNotEmpty(),
                            danger = true,
                            modifier = Modifier.height(28.dp),
                        )
                    }
                }
            }

            Spacer(Modifier.height(6.dp))
            TideHairline()

            if (!snapshot.phase.isLive) {
                TideEmptyState(
                    title = "引擎未运行",
                    subtitle = "开启 VPN 后将实时展示活跃连接与分流命中详情",
                )
            } else if (connections.items.isEmpty()) {
                TideEmptyState(
                    title = "暂无活跃连接",
                    subtitle = if (searchQuery.isNotBlank()) "当前筛选条件下没有匹配的连接" else "等待设备产生网络流量",
                )
            } else {
                LazyColumn(
                    modifier = Modifier.fillMaxSize(),
                    contentPadding = PaddingValues(horizontal = 14.dp, vertical = 10.dp),
                    verticalArrangement = Arrangement.spacedBy(8.dp),
                ) {
                    itemsIndexed(connections.items, key = { _, it -> it.id }) { index, conn ->
                        if (index == connections.items.lastIndex &&
                            connections.items.size < connections.total &&
                            !connections.loading
                        ) {
                            LaunchedEffect(connections.items.size) {
                                viewModel.refreshConnections(searchQuery, reset = false)
                            }
                        }
                        ConnectionCard(
                            item = conn,
                            appLabel = resolveAppLabel(conn.processPath),
                            onClose = { viewModel.closeConnection(conn.id) },
                            onAddDirect = { viewModel.addPersonalRule(conn.host, direct = true) },
                            onAddProxy = { viewModel.addPersonalRule(conn.host, direct = false) },
                        )
                    }
                }
            }
        } else {
            // Logs toolbar
            Row(
                modifier = Modifier
                    .fillMaxWidth()
                    .padding(horizontal = 14.dp, vertical = 4.dp),
                horizontalArrangement = Arrangement.spacedBy(6.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                listOf("ALL", "INFO", "WARN", "ERROR").forEach { lvl ->
                    TidePill(
                        text = lvl,
                        selected = logLevelFilter == lvl,
                        onClick = { logLevelFilter = lvl },
                    )
                }
                Spacer(Modifier.weight(1f))
                TideGhostButton(
                    text = if (logPaused) "RESUME" else "PAUSE",
                    onClick = { logPaused = !logPaused },
                    modifier = Modifier.height(28.dp),
                )
            }

            Spacer(Modifier.height(6.dp))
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
                    contentPadding = PaddingValues(horizontal = 14.dp, vertical = 10.dp),
                    verticalArrangement = Arrangement.spacedBy(6.dp),
                ) {
                    items(filteredLogs, key = { it.seq }) { entry ->
                        LogRowCard(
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
private fun ConnectionCard(
    item: ConnectionItem,
    appLabel: String,
    onClose: () -> Unit,
    onAddDirect: () -> Unit,
    onAddProxy: () -> Unit,
) {
    TideCard(padding = 10.dp) {
        Row(
            modifier = Modifier.fillMaxWidth(),
            horizontalArrangement = Arrangement.SpaceBetween,
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Text(
                text = "${item.host}${if (item.destinationPort.isNotBlank()) ":${item.destinationPort}" else ""}",
                style = TideText.Mono.copy(color = TideColors.Ink),
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
                modifier = Modifier.weight(1f),
            )
            Spacer(Modifier.width(8.dp))
            Text(
                text = item.network.uppercase(),
                style = TideText.Caption.copy(color = TideColors.Accent),
            )
        }

        Spacer(Modifier.height(4.dp))
        val routeLine = buildString {
            if (item.chains.isNotEmpty()) append(item.chains.reversed().joinToString(" → "))
            if (item.rule.isNotBlank()) {
                if (isNotEmpty()) append("  |  ")
                append(item.rule)
                if (item.rulePayload.isNotBlank()) append("(${item.rulePayload})")
            }
        }
        if (routeLine.isNotBlank()) {
            Text(
                text = routeLine,
                style = TideText.Caption.copy(color = TideColors.InkSecondary),
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
            )
        }

        Spacer(Modifier.height(4.dp))
        Row(
            modifier = Modifier.fillMaxWidth(),
            horizontalArrangement = Arrangement.SpaceBetween,
        ) {
            Text(
                text = if (appLabel.isNotBlank()) "APP: $appLabel" else item.destinationIp,
                style = TideText.Caption,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
                modifier = Modifier.weight(1f),
            )
            Text(
                text = "↓${TideFormat.bytes(item.download)}  ↑${TideFormat.bytes(item.upload)}",
                style = TideText.Caption,
            )
        }

        Spacer(Modifier.height(8.dp))
        Row(
            modifier = Modifier.fillMaxWidth(),
            horizontalArrangement = Arrangement.spacedBy(6.dp),
        ) {
            TideGhostButton(
                text = "+ DIRECT",
                onClick = onAddDirect,
                modifier = Modifier.height(26.dp),
            )
            TideGhostButton(
                text = "+ PROXY",
                onClick = onAddProxy,
                accent = true,
                modifier = Modifier.height(26.dp),
            )
            Spacer(Modifier.weight(1f))
            TideGhostButton(
                text = "CLOSE",
                onClick = onClose,
                danger = true,
                modifier = Modifier.height(26.dp),
            )
        }
    }
}

@Composable
private fun LogRowCard(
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
            .clip(TideRadii.Control)
            .background(TideColors.Darkroom)
            .border(1.dp, TideColors.Rule, TideRadii.Control)
            .clickable(onClick = onCopy)
            .padding(horizontal = 10.dp, vertical = 7.dp),
    ) {
        Row(
            modifier = Modifier.fillMaxWidth(),
            horizontalArrangement = Arrangement.SpaceBetween,
        ) {
            Text(text = "#${entry.seq}  ${entry.level}", style = TideText.Caption.copy(color = levelColor))
            if (entry.time.isNotBlank()) {
                Text(text = entry.time, style = TideText.Caption)
            }
        }
        Spacer(Modifier.height(3.dp))
        Text(
            text = entry.payload,
            style = TideText.Mono.copy(color = TideColors.InkSecondary),
            maxLines = 4,
            overflow = TextOverflow.Ellipsis,
        )
    }
}
