package com.kray7erld.tide07.ui.channels

import androidx.compose.animation.core.RepeatMode
import androidx.compose.animation.core.animateFloat
import androidx.compose.animation.core.infiniteRepeatable
import androidx.compose.animation.core.rememberInfiniteTransition
import androidx.compose.animation.core.tween
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.defaultMinSize
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.outlined.NorthEast
import androidx.compose.material.icons.outlined.PowerSettingsNew
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Icon
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.Text
import androidx.compose.material3.rememberModalBottomSheetState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.PathEffect
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.StrokeJoin
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextDecoration
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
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
import com.kray7erld.tide07.ui.theme.TideColors
import com.kray7erld.tide07.ui.theme.TideEditorialTrigger
import com.kray7erld.tide07.ui.theme.TideHairline
import com.kray7erld.tide07.ui.theme.TideRadii
import com.kray7erld.tide07.ui.theme.TideSignalDot
import com.kray7erld.tide07.ui.theme.TideText

@OptIn(ExperimentalMaterial3Api::class)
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
    val probingIp by viewModel.probingExitIp.collectAsStateWithLifecycle()
    val probingServices by viewModel.probingServices.collectAsStateWithLifecycle()
    val busyAction by viewModel.busyAction.collectAsStateWithLifecycle()

    var showDiagnosticsSheet by remember { mutableStateOf(false) }

    val primaryGroup = groups.firstOrNull {
        it.name.equals("PROXY", ignoreCase = true) || it.name == "节点选择"
    } ?: groups.firstOrNull()

    val isRunning = snapshot.phase == CorePhase.RUNNING
    val isStandby = snapshot.phase == CorePhase.STANDBY
    val isFaulted = snapshot.phase == CorePhase.FAULTED
    val isStarting = busyAction == "startVpn" || busyAction == "stopVpn" || snapshot.phase.isBusy
    val faultError = snapshot.lastError?.takeIf { it.isNotBlank() }

    val activeNodeLabel = primaryGroup?.now?.ifBlank { null }
        ?: if (snapshot.profiles.isEmpty()) "先导入订阅" else "选择节点"

    val subLabel = remember(snapshot.poolMode, snapshot.profiles, snapshot.activeProfileId) {
        if (snapshot.poolMode) {
            val cnt = snapshot.profiles.count { it.poolEnabled }
            if (cnt > 0) "聚合 · $cnt" else "聚合 · 空"
        } else {
            snapshot.profiles.firstOrNull { it.id == snapshot.activeProfileId }?.name ?: "未配置"
        }
    }

    Column(
        modifier = Modifier
            .fillMaxSize()
            .background(TideColors.Bg)
            .padding(horizontal = 20.dp, vertical = 18.dp),
        horizontalAlignment = Alignment.CenterHorizontally,
    ) {
        // 01. Compact Active Node Pill (single-tap jump to Proxies)
        Row(
            modifier = Modifier
                .clip(TideRadii.Control)
                .background(TideColors.Surface)
                .border(1.dp, TideColors.Rule, TideRadii.Control)
                .clickable { viewModel.selectChannel(TideChannel.PROXIES) }
                .padding(horizontal = 12.dp, vertical = 7.dp),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(8.dp),
        ) {
            TideSignalDot(
                color = if (isRunning) TideColors.BrandSignal else TideColors.InkMuted,
                size = 6.dp,
                hollow = !isRunning,
            )
            Text(
                text = activeNodeLabel,
                style = TideText.Mono.copy(
                    color = if (isRunning) TideColors.Ink else TideColors.InkSecondary,
                ),
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
            )
            Icon(
                imageVector = Icons.Outlined.NorthEast,
                contentDescription = null,
                tint = TideColors.InkMuted,
                modifier = Modifier.size(12.dp),
            )
        }

        Spacer(Modifier.weight(1f, fill = true).defaultMinSize(minHeight = 20.dp))

        // 02. Hero Focal Power Ring (Primary Visual Anchor)
        HeroPowerOrb(
            isRunning = isRunning,
            isStarting = isStarting,
            isFaulted = isFaulted,
            isStandby = isStandby,
            onClick = {
                when {
                    isRunning || isFaulted -> viewModel.stopVpn()
                    snapshot.profiles.isEmpty() -> {
                        viewModel.toast("请先导入订阅")
                        viewModel.selectChannel(TideChannel.PROFILES)
                    }
                    else -> onRequestStartVpn()
                }
            },
        )

        Spacer(Modifier.height(24.dp))

        // 03. Single Hero Metric Readout (Rate when running, IP or subtle state when idle)
        if (isRunning) {
            Row(
                verticalAlignment = Alignment.Bottom,
                horizontalArrangement = Arrangement.spacedBy(16.dp),
            ) {
                Text(
                    text = "↓ ${TideFormat.rate(traffic.current.down)}",
                    style = TideText.MonoMetric.copy(
                        fontSize = 22.sp,
                        fontWeight = FontWeight.SemiBold,
                        color = TideColors.Ink,
                    ),
                )
                Text(
                    text = "↑ ${TideFormat.rate(traffic.current.up)}",
                    style = TideText.Mono.copy(
                        fontSize = 13.sp,
                        color = TideColors.InkSecondary,
                    ),
                )
            }
        } else if (isStandby) {
            Row(
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(12.dp),
            ) {
                Text(
                    text = "待机内核已就绪",
                    style = TideText.Caption.copy(color = TideColors.Success),
                )
                TideEditorialTrigger(
                    text = "退出待机",
                    onClick = viewModel::stopVpn,
                    enabled = !isStarting,
                )
            }
        } else if (isFaulted && faultError != null) {
            Text(
                text = faultError,
                style = TideText.Caption.copy(color = TideColors.Danger),
                maxLines = 2,
                overflow = TextOverflow.Ellipsis,
            )
        } else {
            Text(
                text = exitIp?.ip?.ifBlank { null } ?: "点击上方按钮开启代理",
                style = TideText.Mono.copy(color = TideColors.InkMuted),
                maxLines = 1,
            )
        }

        Spacer(Modifier.weight(1f, fill = true).defaultMinSize(minHeight = 24.dp))

        // 04. Compact 3-Way Segmented Mode Control (Short Chinese Labels)
        CompactModeSegment(
            current = snapshot.settings.proxyMode,
            onSelect = viewModel::setMode,
        )

        Spacer(Modifier.height(18.dp))

        // 05. Quiet Floating Waveform (No Grid, No Box)
        QuietTideWaveform(
            downHistory = traffic.downHistory,
            upHistory = traffic.upHistory,
            isRunning = isRunning,
            modifier = Modifier
                .fillMaxWidth()
                .height(38.dp),
        )

        Spacer(Modifier.height(14.dp))

        // 06. Two Quiet Footer Anchors (Diagnostics Sheet + Subscription Jump)
        Row(
            modifier = Modifier.fillMaxWidth(),
            horizontalArrangement = Arrangement.spacedBy(16.dp),
        ) {
            val currentIp = exitIp
            val diagSummary = when {
                probingIp || probingServices -> "探测中…"
                currentIp != null && currentIp.ip.isNotBlank() -> {
                    val country = currentIp.country.takeIf { it.isNotBlank() }?.uppercase()
                    if (country != null) "$country · ${currentIp.ip}" else currentIp.ip
                }
                else -> "出口与连通性"
            }
            FooterAnchorCell(
                label = "诊断",
                value = diagSummary,
                onClick = {
                    showDiagnosticsSheet = true
                    if (exitIp == null && !probingIp) {
                        viewModel.probeDiagnostics()
                    }
                },
                modifier = Modifier.weight(1f),
            )
            FooterAnchorCell(
                label = "订阅",
                value = subLabel,
                onClick = { viewModel.selectChannel(TideChannel.PROFILES) },
                modifier = Modifier.weight(1f),
            )
        }
    }

    if (showDiagnosticsSheet) {
        val sheetState = rememberModalBottomSheetState(skipPartiallyExpanded = true)
        ModalBottomSheet(
            onDismissRequest = { showDiagnosticsSheet = false },
            sheetState = sheetState,
            containerColor = TideColors.Bg,
            contentColor = TideColors.Ink,
        ) {
            DiagnosticsSheetContent(
                exitIp = exitIp,
                services = services,
                traffic = traffic,
                snapshot = snapshot,
                probingIp = probingIp,
                probingServices = probingServices,
                onProbeIp = viewModel::probeExitIp,
                onProbeServices = viewModel::probeServices,
            )
        }
    }
}

@Composable
private fun HeroPowerOrb(
    isRunning: Boolean,
    isStarting: Boolean,
    isFaulted: Boolean,
    isStandby: Boolean,
    onClick: () -> Unit,
) {
    val infinite = rememberInfiniteTransition(label = "orbPulse")
    val pulseAlpha by infinite.animateFloat(
        initialValue = 0.55f,
        targetValue = 0.14f,
        animationSpec = infiniteRepeatable(
            animation = tween(durationMillis = 1500),
            repeatMode = RepeatMode.Reverse,
        ),
        label = "orbPulseAlpha",
    )

    val ringColor = when {
        isFaulted -> TideColors.Danger
        isStarting -> TideColors.Warning
        isRunning -> TideColors.BrandSignal
        isStandby -> TideColors.Success.copy(alpha = 0.7f)
        else -> TideColors.RuleStrong
    }
    val innerBg = when {
        isRunning -> TideColors.BrandSignal.copy(alpha = 0.09f)
        isFaulted -> TideColors.DangerSoft
        else -> TideColors.Surface
    }
    val iconTint = when {
        isRunning -> TideColors.Accent
        isFaulted -> TideColors.Danger
        isStarting -> TideColors.Warning
        else -> TideColors.Ink
    }
    val labelText = when {
        isStarting -> "切换中"
        isRunning -> "已连接"
        isFaulted -> "重置"
        else -> "连接"
    }

    Box(
        modifier = Modifier.size(164.dp),
        contentAlignment = Alignment.Center,
    ) {
        // Subtle breathing outer ring when active or transitioning
        if (isRunning || isStarting) {
            Box(
                modifier = Modifier
                    .size(162.dp)
                    .border(1.dp, ringColor.copy(alpha = pulseAlpha), CircleShape),
            )
        }

        Box(
            modifier = Modifier
                .size(138.dp)
                .clip(CircleShape)
                .background(innerBg)
                .border(if (isRunning) 1.5.dp else 1.dp, ringColor, CircleShape)
                .clickable(enabled = !isStarting, onClick = onClick),
            contentAlignment = Alignment.Center,
        ) {
            Column(
                horizontalAlignment = Alignment.CenterHorizontally,
                verticalArrangement = Arrangement.spacedBy(8.dp),
            ) {
                Icon(
                    imageVector = Icons.Outlined.PowerSettingsNew,
                    contentDescription = labelText,
                    tint = iconTint,
                    modifier = Modifier.size(34.dp),
                )
                Text(
                    text = labelText,
                    style = TideText.Mono.copy(
                        fontWeight = FontWeight.Medium,
                        color = if (isRunning) TideColors.Ink else TideColors.InkSecondary,
                    ),
                )
            }
        }
    }
}

@Composable
private fun CompactModeSegment(
    current: TunnelMode,
    onSelect: (TunnelMode) -> Unit,
) {
    Row(
        modifier = Modifier
            .fillMaxWidth()
            .clip(TideRadii.Card)
            .background(TideColors.Surface)
            .border(1.dp, TideColors.Rule, TideRadii.Card),
    ) {
        TunnelMode.entries.forEach { mode ->
            val selected = mode == current
            val label = when (mode) {
                TunnelMode.RULE -> "规则"
                TunnelMode.GLOBAL -> "全局"
                TunnelMode.DIRECT -> "直连"
            }
            Box(
                modifier = Modifier
                    .weight(1f)
                    .height(40.dp)
                    .background(if (selected) TideColors.SurfaceAlt else Color.Transparent)
                    .drawBehind {
                        if (selected) {
                            val stroke = 1.5.dp.toPx()
                            drawLine(
                                color = TideColors.BrandSignal,
                                start = Offset(size.width * 0.2f, size.height - stroke / 2f),
                                end = Offset(size.width * 0.8f, size.height - stroke / 2f),
                                strokeWidth = stroke,
                            )
                        }
                    }
                    .clickable { onSelect(mode) },
                contentAlignment = Alignment.Center,
            ) {
                Text(
                    text = label,
                    style = TideText.Body.copy(
                        fontSize = 13.sp,
                        fontWeight = if (selected) FontWeight.Medium else FontWeight.Normal,
                        color = if (selected) TideColors.Ink else TideColors.InkMuted,
                    ),
                )
            }
        }
    }
}

@Composable
private fun FooterAnchorCell(
    label: String,
    value: String,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
) {
    Column(
        modifier = modifier
            .drawBehind {
                val stroke = 1.dp.toPx()
                drawLine(
                    color = TideColors.Rule,
                    start = Offset(0f, size.height - stroke / 2f),
                    end = Offset(size.width, size.height - stroke / 2f),
                    strokeWidth = stroke,
                )
            }
            .clickable(onClick = onClick)
            .padding(vertical = 8.dp),
        verticalArrangement = Arrangement.spacedBy(3.dp),
    ) {
        Row(
            modifier = Modifier.fillMaxWidth(),
            horizontalArrangement = Arrangement.SpaceBetween,
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Text(text = label, style = TideText.Caption)
            Icon(
                imageVector = Icons.Outlined.NorthEast,
                contentDescription = null,
                tint = TideColors.InkMuted,
                modifier = Modifier.size(11.dp),
            )
        }
        Text(
            text = value,
            style = TideText.Mono.copy(color = TideColors.Ink),
            maxLines = 1,
            overflow = TextOverflow.Ellipsis,
        )
    }
}

@Composable
private fun QuietTideWaveform(
    downHistory: List<Long>,
    upHistory: List<Long>,
    isRunning: Boolean,
    modifier: Modifier = Modifier,
) {
    Canvas(modifier = modifier) {
        val w = size.width
        val h = size.height
        val padTop = 4.dp.toPx()
        val padBottom = 3.dp.toPx()
        val baseY = h - padBottom
        val usableH = (h - padTop - padBottom).coerceAtLeast(1f)

        drawLine(
            color = TideColors.Rule,
            start = Offset(0f, baseY),
            end = Offset(w, baseY),
            strokeWidth = 1.dp.toPx(),
        )

        val slots = 36
        val stepX = w / (slots - 1).coerceAtLeast(1)
        val maxVal = maxOf(
            downHistory.maxOrNull() ?: 0L,
            upHistory.maxOrNull() ?: 0L,
            1024L,
        ).toFloat()

        fun sampleOffsets(samples: List<Long>): List<Offset> {
            return List(slots) { i ->
                val offsetIdx = samples.size - slots + i
                val raw = if (offsetIdx >= 0 && isRunning) samples[offsetIdx] else 0L
                val ratio = (raw.toFloat() / maxVal).coerceIn(0f, 1f)
                Offset(i * stepX, baseY - ratio * usableH)
            }
        }

        fun buildSmoothPath(points: List<Offset>): Path {
            val path = Path()
            if (points.isEmpty()) return path
            path.moveTo(points[0].x, points[0].y)
            for (i in 0 until points.size - 1) {
                val p0 = points[i]
                val p1 = points[i + 1]
                val midX = (p0.x + p1.x) / 2f
                path.cubicTo(midX, p0.y, midX, p1.y, p1.x, p1.y)
            }
            return path
        }

        val upPts = sampleOffsets(upHistory)
        val downPts = sampleOffsets(downHistory)

        drawPath(
            path = buildSmoothPath(upPts),
            color = if (isRunning) TideColors.InkSecondary.copy(alpha = 0.35f) else TideColors.Rule,
            style = Stroke(
                width = 1.dp.toPx(),
                cap = StrokeCap.Round,
                join = StrokeJoin.Round,
                pathEffect = PathEffect.dashPathEffect(floatArrayOf(5f, 9f), 0f),
            ),
        )

        drawPath(
            path = buildSmoothPath(downPts),
            color = if (isRunning) TideColors.Accent else TideColors.InkMuted.copy(alpha = 0.28f),
            style = Stroke(
                width = 1.4.dp.toPx(),
                cap = StrokeCap.Round,
                join = StrokeJoin.Round,
            ),
        )

        if (isRunning && downPts.isNotEmpty()) {
            drawCircle(
                color = TideColors.Accent,
                radius = 2.4.dp.toPx(),
                center = downPts.last(),
            )
        }
    }
}

@Composable
private fun DiagnosticsSheetContent(
    exitIp: ExitIpInfo?,
    services: List<ServiceProbeItem>,
    traffic: TrafficState,
    snapshot: TideSnapshot,
    probingIp: Boolean,
    probingServices: Boolean,
    onProbeIp: () -> Unit,
    onProbeServices: () -> Unit,
) {
    Column(
        modifier = Modifier
            .fillMaxWidth()
            .padding(horizontal = 20.dp)
            .padding(bottom = 28.dp),
        verticalArrangement = Arrangement.spacedBy(16.dp),
    ) {
        // Exit IP Block
        Row(
            modifier = Modifier.fillMaxWidth(),
            horizontalArrangement = Arrangement.SpaceBetween,
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Text(text = "出口网络", style = TideText.Title)
            TideEditorialTrigger(
                text = if (probingIp) "探测中…" else "刷新 IP",
                onClick = onProbeIp,
                enabled = !probingIp,
            )
        }

        Column(verticalArrangement = Arrangement.spacedBy(4.dp)) {
            val ipText = exitIp?.ip?.ifBlank { null } ?: if (probingIp) "探测中…" else "—"
            Text(
                text = ipText,
                style = if (ipText.length > 16) TideText.IpDisplayCompact else TideText.IpDisplay,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
            )
            if (exitIp != null) {
                val meta = listOfNotNull(
                    listOf(exitIp.country, exitIp.region, exitIp.city)
                        .filter { it.isNotBlank() }
                        .distinct()
                        .joinToString(" · ")
                        .takeIf { it.isNotBlank() },
                    exitIp.org.takeIf { it.isNotBlank() },
                    exitIp.latencyMs?.let { "${it}ms" },
                    if (exitIp.viaTunnel) "代理出口" else "本机直连",
                ).joinToString("  ·  ")
                if (meta.isNotBlank()) {
                    Text(text = meta, style = TideText.BodyMuted)
                }
            }
        }

        TideHairline()

        // Session Totals & Geo Summary
        Row(
            modifier = Modifier.fillMaxWidth(),
            horizontalArrangement = Arrangement.SpaceBetween,
        ) {
            Text(
                text = "本次流量  ↓ ${TideFormat.bytes(traffic.current.downTotal)}  ↑ ${TideFormat.bytes(traffic.current.upTotal)}",
                style = TideText.Caption,
            )
            Text(
                text = if (snapshot.geo.mmdbPresent && snapshot.geo.geositePresent) "Geo 就绪" else "Geo 缺失",
                style = TideText.Caption.copy(
                    color = if (snapshot.geo.mmdbPresent && snapshot.geo.geositePresent) {
                        TideColors.InkSecondary
                    } else {
                        TideColors.Warning
                    },
                ),
            )
        }

        TideHairline()

        // Service Connectivity
        Row(
            modifier = Modifier.fillMaxWidth(),
            horizontalArrangement = Arrangement.SpaceBetween,
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Text(text = "常用服务连通性", style = TideText.Title)
            TideEditorialTrigger(
                text = if (probingServices) "探测中…" else "全部探测",
                onClick = onProbeServices,
                enabled = !probingServices,
            )
        }

        if (services.isEmpty()) {
            Text(
                text = if (probingServices) "正在探测…" else "点击右上角开始探测",
                style = TideText.Caption,
            )
        } else {
            val rows = services.chunked(2)
            Column(verticalArrangement = Arrangement.spacedBy(2.dp)) {
                rows.forEach { pair ->
                    Row(
                        modifier = Modifier.fillMaxWidth(),
                        horizontalArrangement = Arrangement.spacedBy(20.dp),
                    ) {
                        pair.forEach { item ->
                            ServiceSheetCell(item = item, modifier = Modifier.weight(1f))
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
private fun ServiceSheetCell(
    item: ServiceProbeItem,
    modifier: Modifier = Modifier,
) {
    val isRestricted = !item.ok && (item.status == "originals-only" || item.status == "restricted")
    val isUnreachable = !item.ok && !isRestricted
    val valueText = when {
        item.ok && item.latencyMs != null -> "${item.latencyMs}ms"
        item.ok -> "可用"
        isRestricted -> "受限"
        else -> "不可达"
    }
    Row(
        modifier = modifier
            .drawBehind {
                val stroke = 1.dp.toPx()
                drawLine(
                    color = TideColors.Rule,
                    start = Offset(0f, size.height - stroke / 2f),
                    end = Offset(size.width, size.height - stroke / 2f),
                    strokeWidth = stroke,
                )
            }
            .padding(vertical = 8.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.SpaceBetween,
    ) {
        Text(
            text = item.name,
            style = TideText.Mono.copy(
                color = if (isUnreachable) TideColors.InkMuted else TideColors.InkSecondary,
                textDecoration = if (isUnreachable) TextDecoration.LineThrough else TextDecoration.None,
            ),
            maxLines = 1,
            overflow = TextOverflow.Ellipsis,
            modifier = Modifier.weight(1f),
        )
        Spacer(Modifier.width(8.dp))
        Text(
            text = valueText,
            style = TideText.Caption.copy(
                color = when {
                    item.ok -> TideColors.Ink
                    isRestricted -> TideColors.Warning
                    else -> TideColors.InkMuted
                },
            ),
        )
    }
}
