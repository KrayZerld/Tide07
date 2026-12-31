package com.kray7erld.tide07.ui.channels

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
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
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.outlined.NorthEast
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
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.PathEffect
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.StrokeJoin
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.hapticfeedback.HapticFeedbackType
import androidx.compose.ui.platform.LocalHapticFeedback
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextDecoration
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import com.kray7erld.tide07.ui.model.CorePhase
import com.kray7erld.tide07.ui.model.ExitIpInfo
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
import com.kray7erld.tide07.ui.theme.TideIndeterminateRule
import com.kray7erld.tide07.ui.theme.TideRadii
import com.kray7erld.tide07.ui.theme.TideSheetDragHandle
import com.kray7erld.tide07.ui.theme.TideSignalDot
import com.kray7erld.tide07.ui.theme.TideText
import com.kray7erld.tide07.ui.theme.TideUnderlineTab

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
    val haptic = LocalHapticFeedback.current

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
        ?: if (snapshot.profiles.isEmpty()) "未导入订阅" else "选择节点"

    val subLabel = remember(snapshot.poolMode, snapshot.profiles, snapshot.activeProfileId) {
        if (snapshot.poolMode) {
            val cnt = snapshot.profiles.count { it.poolEnabled }
            if (cnt > 0) "聚合 · $cnt" else "聚合 · 空"
        } else {
            snapshot.profiles.firstOrNull { it.id == snapshot.activeProfileId }?.name ?: "未配置"
        }
    }

    val peakRate = remember(traffic.downHistory, traffic.upHistory) {
        maxOf(
            traffic.downHistory.maxOrNull() ?: 0L,
            traffic.upHistory.maxOrNull() ?: 0L,
        )
    }

    val statusDotColor = when {
        !snapshot.connectedToService -> TideColors.InkMuted
        isFaulted -> TideColors.Danger
        isStarting -> TideColors.Warning
        isRunning -> TideColors.BrandSignal
        isStandby -> TideColors.Success
        else -> TideColors.InkMuted
    }
    val statusLabel = when {
        !snapshot.connectedToService -> "服务连接中"
        isStarting -> "切换中"
        isRunning -> "运行中"
        isStandby -> "待机"
        isFaulted -> "异常"
        else -> "未连接"
    }

    Column(
        modifier = Modifier
            .fillMaxSize()
            .background(TideColors.Bg)
            .verticalScroll(rememberScrollState())
            .padding(horizontal = 20.dp, vertical = 18.dp),
    ) {
        // 01. Top Editorial Strip: Status Signal + Mode Tabs
        Row(
            modifier = Modifier.fillMaxWidth(),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.SpaceBetween,
        ) {
            Row(
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(8.dp),
            ) {
                TideSignalDot(
                    color = statusDotColor,
                    size = 6.dp,
                    hollow = !isRunning && !isStandby && !isFaulted && !isStarting,
                    pulsing = isRunning || isStarting,
                )
                Text(
                    text = statusLabel,
                    style = TideText.Caption.copy(
                        color = when {
                            isFaulted -> TideColors.Danger
                            isRunning -> TideColors.InkSecondary
                            isStandby -> TideColors.Success
                            else -> TideColors.InkMuted
                        },
                    ),
                )
            }

            Row(horizontalArrangement = Arrangement.spacedBy(14.dp)) {
                TunnelMode.entries.forEach { mode ->
                    val label = when (mode) {
                        TunnelMode.RULE -> "规则"
                        TunnelMode.GLOBAL -> "全局"
                        TunnelMode.DIRECT -> "直连"
                    }
                    TideUnderlineTab(
                        text = label,
                        selected = snapshot.settings.proxyMode == mode,
                        onClick = {
                            haptic.performHapticFeedback(HapticFeedbackType.TextHandleMove)
                            viewModel.setMode(mode)
                        },
                    )
                }
            }
        }

        Spacer(Modifier.height(26.dp))

        // 02. Editorial Hero Display (Rate when running, clickable Exit IP when idle)
        if (isRunning) {
            Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                Text(
                    text = "↓ ${TideFormat.rate(traffic.current.down)}",
                    style = TideText.IpDisplay.copy(
                        fontSize = 32.sp,
                        lineHeight = 36.sp,
                    ),
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
                Row(
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(12.dp),
                ) {
                    Text(
                        text = "↑ ${TideFormat.rate(traffic.current.up)}",
                        style = TideText.Mono.copy(color = TideColors.InkSecondary),
                    )
                    if (peakRate > 0L) {
                        Text(text = "·", style = TideText.Caption.copy(color = TideColors.RuleStrong))
                        Text(
                            text = "峰值 ${TideFormat.rate(peakRate)}",
                            style = TideText.Caption,
                        )
                    }
                }
            }
        } else {
            val ipText = exitIp?.ip?.ifBlank { null }
            Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                val primaryText = when {
                    ipText != null -> ipText
                    probingIp -> "探测中…"
                    else -> "—"
                }
                Row(
                    modifier = Modifier
                        .fillMaxWidth()
                        .clickable(enabled = !probingIp) { viewModel.probeExitIp() }
                        .padding(vertical = 2.dp),
                    verticalAlignment = Alignment.Bottom,
                    horizontalArrangement = Arrangement.spacedBy(10.dp),
                ) {
                    Text(
                        text = primaryText,
                        style = if (primaryText.length > 16) TideText.IpDisplayCompact else TideText.IpDisplay,
                        color = if (ipText != null) TideColors.Ink else TideColors.InkMuted,
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                        modifier = Modifier.weight(1f, fill = false),
                    )
                    val cc = exitIp?.country?.takeIf { it.isNotBlank() }?.uppercase()
                    if (cc != null) {
                        Text(
                            text = "/ $cc",
                            style = TideText.Caption.copy(
                                color = TideColors.InkMuted,
                                letterSpacing = 1.4.sp,
                            ),
                            modifier = Modifier.padding(bottom = 4.dp),
                        )
                    }
                }

                when {
                    isFaulted && faultError != null -> {
                        Text(
                            text = faultError,
                            style = TideText.Caption.copy(color = TideColors.Danger),
                            maxLines = 2,
                            overflow = TextOverflow.Ellipsis,
                        )
                    }
                    isStandby -> {
                        Row(
                            verticalAlignment = Alignment.CenterVertically,
                            horizontalArrangement = Arrangement.spacedBy(12.dp),
                        ) {
                            Text(
                                text = "待机内核就绪",
                                style = TideText.Caption.copy(color = TideColors.Success),
                            )
                            TideEditorialTrigger(
                                text = "退出待机",
                                onClick = viewModel::stopVpn,
                                enabled = !isStarting,
                            )
                        }
                    }
                    else -> {
                        val subCaption = exitIp?.let { info ->
                            listOfNotNull(
                                info.org.takeIf { it.isNotBlank() },
                                info.latencyMs?.let { "${it}ms" },
                                if (info.viaTunnel) "代理出口" else "本机直连",
                            ).joinToString(" · ")
                        }?.takeIf { it.isNotBlank() }
                            ?: if (snapshot.profiles.isEmpty()) "请先导入订阅" else "点击下方开启隧道"
                        Text(
                            text = subCaption,
                            style = TideText.Caption,
                            maxLines = 1,
                            overflow = TextOverflow.Ellipsis,
                        )
                    }
                }
            }
        }

        Spacer(Modifier.height(28.dp))

        // 03. Frameless Hairline Editorial Engage Bar (Desktop 1:1 Mobile Translation)
        EditorialEngageBar(
            isRunning = isRunning,
            isStarting = isStarting,
            isFaulted = isFaulted,
            onClick = {
                haptic.performHapticFeedback(HapticFeedbackType.TextHandleMove)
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

        // 04. Quiet Floating Tidal Waveform
        QuietTideWaveform(
            downHistory = traffic.downHistory,
            upHistory = traffic.upHistory,
            isRunning = isRunning,
            modifier = Modifier
                .fillMaxWidth()
                .height(48.dp),
        )

        Spacer(Modifier.height(22.dp))

        // 05. Frameless 1px Editorial Specification Index
        val currentIp = exitIp
        val diagSummary = when {
            probingIp || probingServices -> "探测中…"
            currentIp != null && currentIp.ip.isNotBlank() -> {
                val cc = currentIp.country.takeIf { it.isNotBlank() }?.uppercase()
                val lat = currentIp.latencyMs?.let { "${it}ms" }
                listOfNotNull(cc, currentIp.ip, lat).joinToString(" · ")
            }
            else -> "出口与连通性"
        }

        TideHairline()
        EditorialIndexRow(
            label = "节点",
            value = activeNodeLabel,
            valueHighlighted = isRunning,
            onClick = { viewModel.selectChannel(TideChannel.PROXIES) },
        )
        TideHairline()
        EditorialIndexRow(
            label = "订阅",
            value = subLabel,
            onClick = { viewModel.selectChannel(TideChannel.PROFILES) },
        )
        TideHairline()
        EditorialIndexRow(
            label = "诊断",
            value = diagSummary,
            onClick = {
                showDiagnosticsSheet = true
                if (exitIp == null && !probingIp) {
                    viewModel.probeDiagnostics()
                }
            },
        )
        TideHairline()
    }

    if (showDiagnosticsSheet) {
        val sheetState = rememberModalBottomSheetState(skipPartiallyExpanded = true)
        ModalBottomSheet(
            onDismissRequest = { showDiagnosticsSheet = false },
            sheetState = sheetState,
            shape = TideRadii.SheetTop,
            dragHandle = { TideSheetDragHandle() },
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
private fun EditorialEngageBar(
    isRunning: Boolean,
    isStarting: Boolean,
    isFaulted: Boolean,
    onClick: () -> Unit,
) {
    val ruleColor = when {
        isFaulted -> TideColors.Danger.copy(alpha = 0.55f)
        isRunning -> TideColors.BrandSignalRule
        else -> TideColors.RuleStrong
    }
    val bgColor = when {
        isFaulted -> TideColors.Danger.copy(alpha = 0.06f)
        isRunning -> TideColors.BrandSignal.copy(alpha = 0.055f)
        else -> Color.Transparent
    }
    val actionLabel = when {
        isStarting -> "切换中"
        isRunning -> "断开隧道"
        isFaulted -> "重置连接"
        else -> "开启隧道"
    }
    val stateCode = when {
        isStarting -> "WAIT"
        isRunning -> "ON"
        isFaulted -> "ERR"
        else -> "OFF"
    }
    val dotColor = when {
        isFaulted -> TideColors.Danger
        isStarting -> TideColors.Warning
        isRunning -> TideColors.BrandSignal
        else -> TideColors.InkMuted
    }

    Column(modifier = Modifier.fillMaxWidth()) {
        TideHairline(color = ruleColor)
        Row(
            modifier = Modifier
                .fillMaxWidth()
                .height(58.dp)
                .background(bgColor)
                .clickable(enabled = !isStarting, onClick = onClick)
                .padding(horizontal = 2.dp),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(14.dp),
        ) {
            Text(
                text = actionLabel,
                style = TideText.Body.copy(
                    fontSize = 14.sp,
                    fontWeight = FontWeight.Medium,
                    color = when {
                        isFaulted -> TideColors.Danger
                        isStarting -> TideColors.InkSecondary
                        else -> TideColors.Ink
                    },
                ),
                maxLines = 1,
            )

            // Signature desktop horizontal hairline bridge
            Box(
                modifier = Modifier
                    .weight(1f)
                    .height(1.dp)
                    .background(if (isRunning) TideColors.BrandSignalRule else TideColors.Rule),
            )

            Row(
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(8.dp),
            ) {
                Text(
                    text = stateCode,
                    style = TideText.EditorialAction.copy(
                        fontWeight = if (isRunning) FontWeight.Medium else FontWeight.Normal,
                        color = when {
                            isFaulted -> TideColors.Danger
                            isRunning -> TideColors.Ink
                            else -> TideColors.InkMuted
                        },
                    ),
                )
                TideSignalDot(
                    color = dotColor,
                    size = 8.dp,
                    hollow = !isRunning && !isStarting && !isFaulted,
                    pulsing = isStarting,
                )
            }
        }
        if (isStarting) {
            TideIndeterminateRule(color = TideColors.Warning, trackColor = ruleColor)
        } else {
            TideHairline(color = ruleColor)
        }
    }
}

@Composable
private fun EditorialIndexRow(
    label: String,
    value: String,
    onClick: () -> Unit,
    valueHighlighted: Boolean = false,
) {
    Row(
        modifier = Modifier
            .fillMaxWidth()
            .defaultMinSize(minHeight = 50.dp)
            .clickable(onClick = onClick)
            .padding(vertical = 12.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.SpaceBetween,
    ) {
        Text(
            text = label,
            style = TideText.Caption,
        )
        Spacer(Modifier.width(16.dp))
        Row(
            modifier = Modifier.weight(1f),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.End,
        ) {
            Text(
                text = value,
                style = TideText.Mono.copy(
                    color = if (valueHighlighted) TideColors.Ink else TideColors.InkSecondary,
                ),
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
                modifier = Modifier.weight(1f, fill = false),
            )
            Spacer(Modifier.width(6.dp))
            Icon(
                imageVector = Icons.Outlined.NorthEast,
                contentDescription = null,
                tint = TideColors.InkMuted,
                modifier = Modifier.size(12.dp),
            )
        }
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
        val downPath = buildSmoothPath(downPts)

        if (isRunning && downPts.isNotEmpty()) {
            val fillPath = Path().apply {
                addPath(downPath)
                lineTo(downPts.last().x, baseY)
                lineTo(downPts.first().x, baseY)
                close()
            }
            drawPath(
                path = fillPath,
                brush = Brush.verticalGradient(
                    colors = listOf(
                        TideColors.Accent.copy(alpha = 0.10f),
                        Color.Transparent,
                    ),
                    startY = padTop,
                    endY = baseY,
                ),
            )
        }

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
            path = downPath,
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
