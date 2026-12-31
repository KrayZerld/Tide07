package com.kray7erld.tide07.ui.channels

import androidx.compose.foundation.Canvas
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
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.outlined.PowerSettingsNew
import androidx.compose.material.icons.outlined.Refresh
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.StrokeJoin
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import com.kray7erld.tide07.ui.model.CorePhase
import com.kray7erld.tide07.ui.model.ExitIpInfo
import com.kray7erld.tide07.ui.model.ProxyGroupInfo
import com.kray7erld.tide07.ui.model.ServiceProbeItem
import com.kray7erld.tide07.ui.model.TideChannel
import com.kray7erld.tide07.ui.model.TideFormat
import com.kray7erld.tide07.ui.model.TideSnapshot
import com.kray7erld.tide07.ui.model.TrafficState
import com.kray7erld.tide07.ui.model.TunnelMode
import com.kray7erld.tide07.ui.state.TideViewModel
import com.kray7erld.tide07.ui.theme.TideCard
import com.kray7erld.tide07.ui.theme.TideColors
import com.kray7erld.tide07.ui.theme.TideGhostButton
import com.kray7erld.tide07.ui.theme.TideHairline
import com.kray7erld.tide07.ui.theme.TideRadii
import com.kray7erld.tide07.ui.theme.TideSectionHeader
import com.kray7erld.tide07.ui.theme.TideText

@Composable
fun ConsoleChannel(
    viewModel: TideViewModel,
    onRequestStartVpn: () -> Unit,
) {
    val snapshot by viewModel.snapshot.collectAsStateWithLifecycle()
    val traffic by viewModel.traffic.collectAsStateWithLifecycle()
    val groups by viewModel.proxyGroups.collectAsStateWithLifecycle()
    val exitIp by viewModel.exitIp.collectAsStateWithLifecycle()
    val services by viewModel.serviceProbes.collectAsStateWithLifecycle()
    val probing by viewModel.probingDiagnostics.collectAsStateWithLifecycle()
    val busyAction by viewModel.busyAction.collectAsStateWithLifecycle()

    val primaryGroup = groups.firstOrNull {
        it.name.equals("PROXY", ignoreCase = true) || it.name == "节点选择"
    } ?: groups.firstOrNull()

    LazyColumn(
        modifier = Modifier.fillMaxSize(),
        contentPadding = PaddingValues(horizontal = 14.dp, vertical = 14.dp),
        verticalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        // 01. Minimal Hairline Editorial Engage Bar
        item(key = "engage") {
            EditorialEngageCard(
                snapshot = snapshot,
                primaryGroup = primaryGroup,
                busy = busyAction == "startVpn" || busyAction == "stopVpn" || snapshot.phase.isBusy,
                onEngage = onRequestStartVpn,
                onDisengage = viewModel::stopVpn,
                onOpenProxies = { viewModel.selectChannel(TideChannel.PROXIES) },
                onOpenProfiles = { viewModel.selectChannel(TideChannel.PROFILES) },
            )
        }

        // 02. Three-way Tunnel Mode Switch
        item(key = "mode") {
            ModeSwitchCard(
                current = snapshot.settings.proxyMode,
                onSelect = viewModel::setMode,
            )
        }

        // 03. Live Traffic Oscilloscope + Rates
        item(key = "traffic") {
            TrafficOscilloscopeCard(traffic = traffic)
        }

        // 04. Exit IP & Service Connectivity Grid
        item(key = "diagnostics") {
            DiagnosticsCard(
                exitIp = exitIp,
                services = services,
                probing = probing,
                onProbe = viewModel::probeDiagnostics,
            )
        }
    }
}

@Composable
private fun EditorialEngageCard(
    snapshot: TideSnapshot,
    primaryGroup: ProxyGroupInfo?,
    busy: Boolean,
    onEngage: () -> Unit,
    onDisengage: () -> Unit,
    onOpenProxies: () -> Unit,
    onOpenProfiles: () -> Unit,
) {
    val isRunning = snapshot.phase == CorePhase.RUNNING
    val isFaulted = snapshot.phase == CorePhase.FAULTED
    val hasProfiles = snapshot.profiles.isNotEmpty()
    val borderColor = when {
        isRunning -> TideColors.AccentRule
        isFaulted -> TideColors.Danger.copy(alpha = 0.55f)
        else -> TideColors.Rule
    }
    val activeProfileName = snapshot.profiles.firstOrNull { it.id == snapshot.activeProfileId }?.name

    Column(
        modifier = Modifier
            .fillMaxWidth()
            .clip(TideRadii.Card)
            .background(TideColors.Surface)
            .border(1.dp, borderColor, TideRadii.Card),
    ) {
        // Engage interactive strip
        Row(
            modifier = Modifier
                .fillMaxWidth()
                .clickable(enabled = !busy && (isRunning || isFaulted || hasProfiles)) {
                    when {
                        isRunning || isFaulted -> onDisengage()
                        else -> onEngage()
                    }
                }
                .background(if (isRunning) TideColors.Accent.copy(alpha = 0.045f) else TideColors.Surface)
                .padding(horizontal = 14.dp, vertical = 16.dp),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.SpaceBetween,
        ) {
            Column(modifier = Modifier.weight(1f)) {
                Text(
                    text = when {
                        busy -> "TRANSITIONING..."
                        isRunning -> "TUNNEL ENGAGED"
                        isFaulted -> "ENGINE FAULTED"
                        snapshot.phase == CorePhase.STANDBY -> "STANDBY READY"
                        !hasProfiles -> "NO SUBSCRIPTION"
                        else -> "TUNNEL DISENGAGED"
                    },
                    style = TideText.SectionLabel.copy(
                        color = when {
                            isRunning -> TideColors.Accent
                            isFaulted -> TideColors.Danger
                            else -> TideColors.InkMuted
                        },
                    ),
                )
                Spacer(Modifier.height(4.dp))
                Text(
                    text = when {
                        isRunning -> "点击断开代理隧道"
                        isFaulted -> "点击清理异常状态并恢复"
                        !hasProfiles -> "请先在 03 PROFILES 导入订阅"
                        else -> "点击接管设备流量（TUN）"
                    },
                    style = TideText.Title,
                )
            }

            Box(
                modifier = Modifier
                    .size(44.dp)
                    .clip(TideRadii.Control)
                    .background(if (isRunning) TideColors.AccentSoft else TideColors.SurfaceAlt)
                    .border(
                        width = 1.dp,
                        color = if (isRunning) TideColors.AccentBorder else TideColors.RuleStrong,
                        shape = TideRadii.Control,
                    ),
                contentAlignment = Alignment.Center,
            ) {
                Icon(
                    imageVector = Icons.Outlined.PowerSettingsNew,
                    contentDescription = "Toggle VPN",
                    tint = if (isRunning) TideColors.Accent else TideColors.Ink,
                    modifier = Modifier.size(22.dp),
                )
            }
        }

        if (snapshot.phase == CorePhase.STANDBY) {
            TideHairline()
            Row(
                modifier = Modifier
                    .fillMaxWidth()
                    .padding(horizontal = 14.dp, vertical = 8.dp),
                horizontalArrangement = Arrangement.SpaceBetween,
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Text(
                    text = "待机内核已就绪（离线测速）",
                    style = TideText.Caption.copy(color = TideColors.Success),
                )
                TideGhostButton(
                    text = "EXIT STANDBY",
                    onClick = onDisengage,
                    enabled = !busy,
                    modifier = Modifier.height(26.dp),
                )
            }
        }

        TideHairline()

        // Active Profile & Active Node Footer
        Row(
            modifier = Modifier
                .fillMaxWidth()
                .padding(horizontal = 14.dp, vertical = 10.dp),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.SpaceBetween,
        ) {
            Column(
                modifier = Modifier
                    .weight(1f)
                    .clickable(onClick = onOpenProfiles),
            ) {
                Text(text = "PROFILE", style = TideText.Caption)
                Spacer(Modifier.height(2.dp))
                Text(
                    text = when {
                        snapshot.poolMode -> "POOL (${snapshot.profiles.count { it.poolEnabled }})"
                        activeProfileName != null -> activeProfileName
                        else -> "未选择"
                    },
                    style = TideText.Mono,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
            }

            Spacer(Modifier.width(12.dp))

            Column(
                modifier = Modifier
                    .weight(1f)
                    .clickable(onClick = onOpenProxies),
                horizontalAlignment = Alignment.End,
            ) {
                Text(text = primaryGroup?.name ?: "OUTBOUND", style = TideText.Caption)
                Spacer(Modifier.height(2.dp))
                Text(
                    text = primaryGroup?.now?.ifBlank { "--" } ?: "--",
                    style = TideText.Mono.copy(color = if (isRunning) TideColors.Accent else TideColors.InkSecondary),
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
            }
        }

        if (isFaulted && !snapshot.lastError.isNullOrBlank()) {
            TideHairline(color = TideColors.Danger.copy(alpha = 0.35f))
            Text(
                text = snapshot.lastError,
                style = TideText.Caption.copy(color = TideColors.DangerInk),
                modifier = Modifier.padding(horizontal = 14.dp, vertical = 8.dp),
                maxLines = 2,
                overflow = TextOverflow.Ellipsis,
            )
        }
    }
}

@Composable
private fun ModeSwitchCard(
    current: TunnelMode,
    onSelect: (TunnelMode) -> Unit,
) {
    TideCard {
        TideSectionHeader(index = "01", title = "ROUTING MODE")
        Spacer(Modifier.height(10.dp))
        Row(
            modifier = Modifier.fillMaxWidth(),
            horizontalArrangement = Arrangement.spacedBy(8.dp),
        ) {
            TunnelMode.entries.forEach { mode ->
                val selected = mode == current
                Box(
                    modifier = Modifier
                        .weight(1f)
                        .clip(TideRadii.Control)
                        .background(if (selected) TideColors.AccentSoft else TideColors.SurfaceAlt)
                        .border(
                            width = 1.dp,
                            color = if (selected) TideColors.AccentBorder else TideColors.Rule,
                            shape = TideRadii.Control,
                        )
                        .clickable { onSelect(mode) }
                        .padding(vertical = 9.dp),
                    contentAlignment = Alignment.Center,
                ) {
                    Text(
                        text = mode.label,
                        style = TideText.Mono.copy(
                            color = if (selected) TideColors.Accent else TideColors.InkSecondary,
                        ),
                    )
                }
            }
        }
    }
}

@Composable
private fun TrafficOscilloscopeCard(traffic: TrafficState) {
    TideCard {
        TideSectionHeader(
            index = "02",
            title = "TRAFFIC TELEMETRY",
            trailing = {
                Text(
                    text = "TOTAL ↓${TideFormat.bytes(traffic.current.downTotal)}  ↑${TideFormat.bytes(traffic.current.upTotal)}",
                    style = TideText.Caption,
                )
            },
        )
        Spacer(Modifier.height(10.dp))
        Row(
            modifier = Modifier.fillMaxWidth(),
            horizontalArrangement = Arrangement.SpaceBetween,
        ) {
            Column {
                Text(text = "DOWNLINK", style = TideText.Caption.copy(color = TideColors.Accent))
                Text(
                    text = TideFormat.rate(traffic.current.down),
                    style = TideText.MonoMetric.copy(color = TideColors.Accent),
                )
            }
            Column(horizontalAlignment = Alignment.End) {
                Text(text = "UPLINK", style = TideText.Caption)
                Text(
                    text = TideFormat.rate(traffic.current.up),
                    style = TideText.MonoMetric,
                )
            }
        }
        Spacer(Modifier.height(10.dp))
        TrafficWaveformCanvas(
            downHistory = traffic.downHistory,
            upHistory = traffic.upHistory,
            modifier = Modifier
                .fillMaxWidth()
                .height(64.dp)
                .clip(TideRadii.Control)
                .background(TideColors.Darkroom)
                .border(1.dp, TideColors.Rule, TideRadii.Control),
        )
    }
}

@Composable
private fun TrafficWaveformCanvas(
    downHistory: List<Long>,
    upHistory: List<Long>,
    modifier: Modifier = Modifier,
) {
    Canvas(modifier = modifier) {
        val w = size.width
        val h = size.height
        val gridColor = TideColors.Rule
        // Hairline horizontal reference lines
        drawLine(gridColor, Offset(0f, h * 0.5f), Offset(w, h * 0.5f), strokeWidth = 1f)
        drawLine(gridColor, Offset(0f, h * 0.25f), Offset(w, h * 0.25f), strokeWidth = 1f)
        drawLine(gridColor, Offset(0f, h * 0.75f), Offset(w, h * 0.75f), strokeWidth = 1f)

        val maxVal = maxOf(
            downHistory.maxOrNull() ?: 0L,
            upHistory.maxOrNull() ?: 0L,
            1024L,
        ).toFloat()

        fun drawSeries(samples: List<Long>, color: androidx.compose.ui.graphics.Color, strokeWidth: Float) {
            if (samples.size < 2) return
            val stepX = w / (samples.size - 1).coerceAtLeast(1)
            val path = Path()
            samples.forEachIndexed { idx, value ->
                val x = idx * stepX
                val ratio = (value.toFloat() / maxVal).coerceIn(0f, 1f)
                val y = h - 4f - ratio * (h - 8f)
                if (idx == 0) path.moveTo(x, y) else path.lineTo(x, y)
            }
            drawPath(
                path = path,
                color = color,
                style = Stroke(width = strokeWidth, cap = StrokeCap.Round, join = StrokeJoin.Round),
            )
        }

        drawSeries(upHistory, TideColors.InkSecondary.copy(alpha = 0.65f), 1.5f)
        drawSeries(downHistory, TideColors.Accent, 2.2f)
    }
}

@Composable
private fun DiagnosticsCard(
    exitIp: ExitIpInfo?,
    services: List<ServiceProbeItem>,
    probing: Boolean,
    onProbe: () -> Unit,
) {
    TideCard {
        TideSectionHeader(
            index = "03",
            title = "EXIT IP & SERVICES",
            trailing = {
                TideGhostButton(
                    text = if (probing) "PROBING..." else "PROBE",
                    onClick = onProbe,
                    enabled = !probing,
                    accent = true,
                    modifier = Modifier.height(28.dp),
                )
            },
        )
        Spacer(Modifier.height(10.dp))

        // Exit IP Summary Box
        Column(
            modifier = Modifier
                .fillMaxWidth()
                .clip(TideRadii.Control)
                .background(TideColors.Darkroom)
                .border(1.dp, TideColors.Rule, TideRadii.Control)
                .padding(10.dp),
        ) {
            Row(
                modifier = Modifier.fillMaxWidth(),
                horizontalArrangement = Arrangement.SpaceBetween,
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Text(
                    text = exitIp?.ip?.ifBlank { "--.--.--.--" } ?: "点击 PROBE 探测出口 IP",
                    style = TideText.Mono.copy(color = TideColors.Ink),
                )
                if (exitIp != null) {
                    Text(
                        text = if (exitIp.viaTunnel) "TUNNEL" else "DIRECT",
                        style = TideText.Caption.copy(
                            color = if (exitIp.viaTunnel) TideColors.Accent else TideColors.Warning,
                        ),
                    )
                }
            }
            if (exitIp != null) {
                val loc = listOf(exitIp.country, exitIp.region, exitIp.city)
                    .filter { it.isNotBlank() }
                    .joinToString(" · ")
                val meta = buildString {
                    if (loc.isNotBlank()) append(loc)
                    if (exitIp.org.isNotBlank()) {
                        if (isNotEmpty()) append("  |  ")
                        append(exitIp.org)
                    }
                    exitIp.latencyMs?.let {
                        if (isNotEmpty()) append("  ·  ")
                        append("${it}ms")
                    }
                }
                if (meta.isNotBlank()) {
                    Spacer(Modifier.height(4.dp))
                    Text(
                        text = meta,
                        style = TideText.Caption,
                        maxLines = 2,
                        overflow = TextOverflow.Ellipsis,
                    )
                }
            }
        }

        if (services.isNotEmpty()) {
            Spacer(Modifier.height(10.dp))
            val rows = services.chunked(2)
            Column(verticalArrangement = Arrangement.spacedBy(6.dp)) {
                rows.forEach { pair ->
                    Row(
                        modifier = Modifier.fillMaxWidth(),
                        horizontalArrangement = Arrangement.spacedBy(6.dp),
                    ) {
                        pair.forEach { item ->
                            ServiceProbeTile(item = item, modifier = Modifier.weight(1f))
                        }
                        if (pair.size == 1) {
                            Spacer(Modifier.weight(1f))
                        }
                    }
                }
            }
        }
    }
}

@Composable
private fun ServiceProbeTile(
    item: ServiceProbeItem,
    modifier: Modifier = Modifier,
) {
    val dotColor = when {
        item.ok -> TideColors.Success
        item.status == "originals-only" || item.status == "restricted" -> TideColors.Warning
        else -> TideColors.Danger
    }
    Row(
        modifier = modifier
            .clip(TideRadii.Control)
            .background(TideColors.SurfaceAlt)
            .border(1.dp, TideColors.Rule, TideRadii.Control)
            .padding(horizontal = 9.dp, vertical = 7.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.SpaceBetween,
    ) {
        Row(
            verticalAlignment = Alignment.CenterVertically,
            modifier = Modifier.weight(1f),
        ) {
            Box(
                modifier = Modifier
                    .size(6.dp)
                    .clip(CircleShape)
                    .background(dotColor),
            )
            Spacer(Modifier.width(6.dp))
            Text(
                text = item.name,
                style = TideText.Caption.copy(color = TideColors.Ink),
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
            )
        }
        val rightLabel = buildString {
            if (item.region.isNotBlank()) append(item.region.uppercase())
            item.latencyMs?.let {
                if (isNotEmpty()) append(" ")
                append("${it}ms")
            }
            if (isEmpty()) append(if (item.ok) "OK" else "FAIL")
        }
        Text(
            text = rightLabel,
            style = TideText.Caption.copy(color = if (item.ok) TideColors.InkSecondary else TideColors.DangerInk),
            maxLines = 1,
        )
    }
}
