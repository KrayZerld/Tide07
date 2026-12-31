package com.kray7erld.tide07.ui.channels

import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.defaultMinSize
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.outlined.NorthEast
import androidx.compose.material.icons.outlined.Refresh
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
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
import com.kray7erld.tide07.ui.theme.TideEditorialSectionHeader
import com.kray7erld.tide07.ui.theme.TideEditorialTrigger
import com.kray7erld.tide07.ui.theme.TideHairline
import com.kray7erld.tide07.ui.theme.TidePageHeader
import com.kray7erld.tide07.ui.theme.TideSignalDot
import com.kray7erld.tide07.ui.theme.TideText
import com.kray7erld.tide07.ui.theme.TideUnderlineTab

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

    val primaryGroup = groups.firstOrNull {
        it.name.equals("PROXY", ignoreCase = true) || it.name == "节点选择"
    } ?: groups.firstOrNull()

    val isRunning = snapshot.phase == CorePhase.RUNNING
    val isStarting = busyAction == "startVpn" || busyAction == "stopVpn" || snapshot.phase.isBusy

    LazyColumn(
        modifier = Modifier
            .fillMaxSize()
            .background(TideColors.Bg),
        contentPadding = PaddingValues(horizontal = 18.dp, vertical = 18.dp),
    ) {
        // 00. Editorial Page Header + Frameless Mode Selector
        item(key = "header") {
            TidePageHeader(
                eyebrow = "01 · CONSOLE",
                title = "控制台",
            )
            ModeSelectorStrip(
                current = snapshot.settings.proxyMode,
                onSelect = viewModel::setMode,
            )
            TideHairline()
        }

        // 01. Hero Egress Display (IP + Engage Bar + Single-Stroke Tide Curve)
        item(key = "hero") {
            EditorialHeroSpread(
                snapshot = snapshot,
                exitIp = exitIp,
                traffic = traffic,
                isRunning = isRunning,
                isStarting = isStarting,
                probingIp = probingIp,
                onProbeIp = viewModel::probeExitIp,
                onEngage = {
                    if (snapshot.profiles.isEmpty()) {
                        viewModel.toast("请先在 03 PROFILES 导入订阅")
                        viewModel.selectChannel(TideChannel.PROFILES)
                    } else {
                        onRequestStartVpn()
                    }
                },
                onDisengage = viewModel::stopVpn,
            )
            TideHairline()
        }

        // 02. Editorial Specifications Table (Frameless Hairline Rows)
        item(key = "specs") {
            EditorialSpecifications(
                snapshot = snapshot,
                traffic = traffic,
                primaryGroup = primaryGroup,
                isRunning = isRunning,
                onOpenProxies = { viewModel.selectChannel(TideChannel.PROXIES) },
                onOpenProfiles = { viewModel.selectChannel(TideChannel.PROFILES) },
                onOpenConfigs = { viewModel.selectChannel(TideChannel.CONFIGS) },
            )
            TideHairline()
        }

        // 03. Frameless Service Connectivity Index
        item(key = "services") {
            EditorialServiceIndex(
                services = services,
                probing = probingServices,
                disabled = isStarting,
                onProbe = viewModel::probeServices,
            )
        }
    }
}

@Composable
private fun ModeSelectorStrip(
    current: TunnelMode,
    onSelect: (TunnelMode) -> Unit,
) {
    Row(
        modifier = Modifier.fillMaxWidth(),
        horizontalArrangement = Arrangement.spacedBy(20.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        TunnelMode.entries.forEach { mode ->
            val label = when (mode) {
                TunnelMode.RULE -> "RULE · 规则"
                TunnelMode.GLOBAL -> "GLOBAL · 全局"
                TunnelMode.DIRECT -> "DIRECT · 直连"
            }
            TideUnderlineTab(
                text = label,
                selected = mode == current,
                onClick = { onSelect(mode) },
            )
        }
    }
}

@Composable
private fun EditorialHeroSpread(
    snapshot: TideSnapshot,
    exitIp: ExitIpInfo?,
    traffic: TrafficState,
    isRunning: Boolean,
    isStarting: Boolean,
    probingIp: Boolean,
    onProbeIp: () -> Unit,
    onEngage: () -> Unit,
    onDisengage: () -> Unit,
) {
    val isFaulted = snapshot.phase == CorePhase.FAULTED
    val isStandby = snapshot.phase == CorePhase.STANDBY

    Column(
        modifier = Modifier
            .fillMaxWidth()
            .padding(vertical = 22.dp),
        verticalArrangement = Arrangement.spacedBy(18.dp),
    ) {
        // Eyebrow row: EGRESS status + transport mode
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
                    color = when {
                        isRunning -> TideColors.BrandSignal
                        isFaulted -> TideColors.Danger
                        isStarting -> TideColors.Warning
                        isStandby -> TideColors.Success
                        else -> TideColors.InkMuted
                    },
                    size = 6.dp,
                    hollow = !isRunning && !isFaulted && !isStarting && !isStandby,
                    pulsing = isRunning || isStarting,
                )
                Text(
                    text = when {
                        isRunning -> "EGRESS · ENGAGED"
                        isStarting -> "EGRESS · TRANSITIONING"
                        isFaulted -> "EGRESS · ERROR"
                        isStandby -> "EGRESS · STANDBY"
                        else -> "EGRESS · STANDBY"
                    },
                    style = TideText.Eyebrow.copy(
                        color = if (isRunning) TideColors.InkSecondary else TideColors.InkMuted,
                    ),
                )
            }
            Text(
                text = if (isRunning) "TUN ACTIVE" else "DIRECT",
                style = TideText.Eyebrow,
            )
        }

        // Oversized Light-Weight Editorial IP Display (tap to probe)
        Column(verticalArrangement = Arrangement.spacedBy(6.dp)) {
            Row(
                modifier = Modifier
                    .fillMaxWidth()
                    .clickable(enabled = !isStarting && !probingIp, onClick = onProbeIp),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(10.dp),
            ) {
                val ipText = when {
                    probingIp && exitIp == null -> "PROBING…"
                    exitIp != null && exitIp.ip.isNotBlank() -> exitIp.ip
                    else -> "TAP TO PROBE IP"
                }
                val ipStyle = if (ipText.length > 16) TideText.IpDisplayCompact else TideText.IpDisplay
                val ipColor = when {
                    exitIp != null && exitIp.ip.isNotBlank() -> TideColors.Ink
                    probingIp -> TideColors.InkSecondary
                    else -> TideColors.InkMuted
                }
                Text(
                    text = ipText,
                    style = ipStyle.copy(color = ipColor),
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                    modifier = Modifier.weight(1f, fill = false),
                )
                val countryCode = exitIp?.country?.takeIf { it.isNotBlank() }
                if (countryCode != null) {
                    Text(
                        text = "/ ${countryCode.uppercase()}",
                        style = TideText.EditorialAction.copy(color = TideColors.InkMuted),
                    )
                }
                Icon(
                    imageVector = Icons.Outlined.Refresh,
                    contentDescription = "Probe Exit IP",
                    tint = if (probingIp) TideColors.Accent else TideColors.InkMuted,
                    modifier = Modifier.size(16.dp),
                )
            }

            // Quiet Editorial Caption Line
            val caption = buildString {
                if (exitIp != null) {
                    val loc = listOf(exitIp.country, exitIp.region, exitIp.city)
                        .filter { it.isNotBlank() }
                        .distinct()
                        .joinToString(" · ")
                    if (loc.isNotBlank()) append(loc)
                    if (exitIp.org.isNotBlank()) {
                        if (isNotEmpty()) append(" — ")
                        append(exitIp.org)
                    }
                    exitIp.latencyMs?.let {
                        if (isNotEmpty()) append(" · ")
                        append("${it}ms")
                    }
                    if (!exitIp.viaTunnel) {
                        if (isNotEmpty()) append(" · ")
                        append("本机直连")
                    }
                } else {
                    append(if (isRunning) "点击上方探测当前出口节点信息" else "本机直连网络 · 点击上方探测 IP")
                }
            }
            Text(
                text = caption,
                style = TideText.BodyMuted,
                maxLines = 2,
                overflow = TextOverflow.Ellipsis,
            )

            if (isFaulted && !snapshot.lastError.isNullOrBlank()) {
                Text(
                    text = snapshot.lastError,
                    style = TideText.Caption.copy(color = TideColors.Danger),
                    maxLines = 2,
                    overflow = TextOverflow.Ellipsis,
                )
            }
        }

        // Minimal Hairline Editorial Engage Bar (No Heavy Box, No Glow)
        Column {
            val ruleColor = when {
                isRunning -> TideColors.BrandSignalRule
                isFaulted -> TideColors.Danger.copy(alpha = 0.55f)
                else -> TideColors.Rule
            }
            val bgTint = if (isRunning) TideColors.BrandSignal.copy(alpha = 0.04f) else Color.Transparent

            Row(
                modifier = Modifier
                    .fillMaxWidth()
                    .defaultMinSize(minHeight = 52.dp)
                    .background(bgTint)
                    .drawBehind {
                        val stroke = 1.dp.toPx()
                        drawLine(ruleColor, Offset(0f, stroke / 2f), Offset(size.width, stroke / 2f), stroke)
                        drawLine(
                            ruleColor,
                            Offset(0f, size.height - stroke / 2f),
                            Offset(size.width, size.height - stroke / 2f),
                            stroke,
                        )
                    }
                    .clickable(enabled = !isStarting) {
                        when {
                            isRunning || isFaulted -> onDisengage()
                            else -> onEngage()
                        }
                    }
                    .padding(horizontal = 2.dp, vertical = 14.dp),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(14.dp),
            ) {
                Text(
                    text = when {
                        isStarting -> "TRANSITIONING"
                        isRunning -> "DISENGAGE TUNNEL"
                        isFaulted -> "RESET ENGINE"
                        else -> "ENGAGE TUNNEL"
                    },
                    style = TideText.EditorialAction.copy(
                        fontWeight = FontWeight.Medium,
                        color = if (isFaulted) TideColors.Danger else TideColors.Ink,
                    ),
                )
                Box(
                    modifier = Modifier
                        .weight(1f)
                        .height(1.dp)
                        .background(TideColors.Rule),
                )
                Row(
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(8.dp),
                ) {
                    Text(
                        text = when {
                            isStarting -> "WAIT"
                            isRunning -> "ON"
                            isFaulted -> "ERR"
                            else -> "OFF"
                        },
                        style = TideText.EditorialAction.copy(
                            color = when {
                                isRunning -> TideColors.Ink
                                isFaulted -> TideColors.Danger
                                else -> TideColors.InkMuted
                            },
                        ),
                    )
                    TideSignalDot(
                        color = when {
                            isStarting -> TideColors.Warning
                            isRunning -> TideColors.BrandSignal
                            isFaulted -> TideColors.Danger
                            else -> TideColors.InkMuted
                        },
                        size = 8.dp,
                        hollow = !isRunning && !isStarting && !isFaulted,
                        pulsing = isStarting,
                    )
                }
            }

            if (isStandby) {
                Row(
                    modifier = Modifier
                        .fillMaxWidth()
                        .padding(top = 8.dp),
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.SpaceBetween,
                ) {
                    Text(
                        text = "待机内核已就绪（支持离线测速）",
                        style = TideText.Caption.copy(color = TideColors.Success),
                    )
                    TideEditorialTrigger(
                        text = "EXIT STANDBY",
                        onClick = onDisengage,
                        enabled = !isStarting,
                    )
                }
            }
        }

        // Frameless Single-Stroke Tidal Curve in Negative Space
        Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
            val peakRate = maxOf(
                traffic.downHistory.maxOrNull() ?: 0L,
                traffic.upHistory.maxOrNull() ?: 0L,
                1024L,
            )
            Row(
                modifier = Modifier.fillMaxWidth(),
                verticalAlignment = Alignment.Bottom,
                horizontalArrangement = Arrangement.SpaceBetween,
            ) {
                Row(
                    verticalAlignment = Alignment.Bottom,
                    horizontalArrangement = Arrangement.spacedBy(16.dp),
                ) {
                    Row(verticalAlignment = Alignment.CenterVertically) {
                        Text(
                            text = "↓ ",
                            style = TideText.Caption.copy(color = TideColors.Accent),
                        )
                        Text(
                            text = TideFormat.rate(traffic.current.down),
                            style = TideText.Mono.copy(
                                fontWeight = FontWeight.Medium,
                                color = TideColors.Ink,
                            ),
                        )
                    }
                    Row(verticalAlignment = Alignment.CenterVertically) {
                        Text(
                            text = "↑ ",
                            style = TideText.Caption.copy(color = TideColors.InkMuted),
                        )
                        Text(
                            text = TideFormat.rate(traffic.current.up),
                            style = TideText.Mono.copy(color = TideColors.InkSecondary),
                        )
                    }
                }
                Text(
                    text = if (isRunning) "PEAK ${TideFormat.rate(peakRate)}" else "TIDE IDLE",
                    style = TideText.Eyebrow,
                )
            }

            EditorialTideLineCanvas(
                downHistory = traffic.downHistory,
                upHistory = traffic.upHistory,
                isRunning = isRunning,
                modifier = Modifier
                    .fillMaxWidth()
                    .height(54.dp),
            )
        }
    }
}

@Composable
private fun EditorialTideLineCanvas(
    downHistory: List<Long>,
    upHistory: List<Long>,
    isRunning: Boolean,
    modifier: Modifier = Modifier,
) {
    Canvas(modifier = modifier) {
        val w = size.width
        val h = size.height
        val padTop = 6.dp.toPx()
        val padBottom = 4.dp.toPx()
        val baseY = h - padBottom
        val usableH = (h - padTop - padBottom).coerceAtLeast(1f)

        // Single bottom baseline only (frameless)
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
            color = if (isRunning) TideColors.InkSecondary.copy(alpha = 0.42f) else TideColors.Rule,
            style = Stroke(
                width = 1.dp.toPx(),
                cap = StrokeCap.Round,
                join = StrokeJoin.Round,
                pathEffect = PathEffect.dashPathEffect(floatArrayOf(6f, 10f), 0f),
            ),
        )

        drawPath(
            path = buildSmoothPath(downPts),
            color = if (isRunning) TideColors.Accent else TideColors.InkMuted.copy(alpha = 0.35f),
            style = Stroke(
                width = 1.5.dp.toPx(),
                cap = StrokeCap.Round,
                join = StrokeJoin.Round,
            ),
        )

        if (isRunning && downPts.isNotEmpty()) {
            val last = downPts.last()
            drawCircle(
                color = TideColors.Accent,
                radius = 2.6.dp.toPx(),
                center = last,
            )
        }
    }
}

@Composable
private fun EditorialSpecifications(
    snapshot: TideSnapshot,
    traffic: TrafficState,
    primaryGroup: ProxyGroupInfo?,
    isRunning: Boolean,
    onOpenProxies: () -> Unit,
    onOpenProfiles: () -> Unit,
    onOpenConfigs: () -> Unit,
) {
    val activeProfileName = snapshot.profiles.firstOrNull { it.id == snapshot.activeProfileId }?.name
    val enabledPoolCount = snapshot.profiles.count { it.poolEnabled }

    val routeText = when {
        primaryGroup != null && primaryGroup.now.isNotBlank() -> "${primaryGroup.name} → ${primaryGroup.now}"
        isRunning -> "已连接"
        else -> "未连接"
    }

    val subText = when {
        snapshot.poolMode -> if (enabledPoolCount > 0) "聚合池 · $enabledPoolCount 条订阅" else "聚合池 · 未启用"
        activeProfileName != null -> activeProfileName
        else -> "未配置"
    }

    val geoText = when {
        snapshot.geo.mmdbPresent && snapshot.geo.geositePresent -> "MMDB · GeoSite Ready"
        !snapshot.geo.mmdbPresent -> "缺 MMDB"
        else -> "缺 GeoSite"
    }

    Column(
        modifier = Modifier
            .fillMaxWidth()
            .padding(vertical = 20.dp),
    ) {
        TideEditorialSectionHeader(eyebrow = "SPECIFICATIONS · 运行参数")
        Spacer(Modifier.height(12.dp))
        TideHairline()

        SpecRow(
            label = "ROUTE",
            value = routeText,
            valueColor = if (isRunning) TideColors.Ink else TideColors.InkSecondary,
            onClick = onOpenProxies,
        )
        TideHairline()
        SpecRow(
            label = "TRAFFIC",
            value = "↓ ${TideFormat.bytes(traffic.current.downTotal)} · ↑ ${TideFormat.bytes(traffic.current.upTotal)}",
        )
        TideHairline()
        SpecRow(
            label = "SUBSCRIPTION",
            value = subText,
            valueColor = TideColors.Ink,
            onClick = onOpenProfiles,
        )
        TideHairline()
        SpecRow(
            label = "ROUTING ASSETS",
            value = if (snapshot.geo.pendingRestart) "$geoText (待重启)" else geoText,
            valueColor = if (snapshot.geo.mmdbPresent && snapshot.geo.geositePresent) {
                TideColors.InkSecondary
            } else {
                TideColors.Warning
            },
            onClick = onOpenConfigs,
        )
    }
}

@Composable
private fun SpecRow(
    label: String,
    value: String,
    valueColor: Color = TideColors.InkSecondary,
    onClick: (() -> Unit)? = null,
) {
    Row(
        modifier = Modifier
            .fillMaxWidth()
            .defaultMinSize(minHeight = 44.dp)
            .then(if (onClick != null) Modifier.clickable(onClick = onClick) else Modifier)
            .padding(vertical = 11.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.SpaceBetween,
    ) {
        Text(
            text = label,
            style = TideText.SpecKey,
        )
        Spacer(Modifier.width(16.dp))
        Row(
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(4.dp),
            modifier = Modifier.weight(1f, fill = false),
        ) {
            Text(
                text = value,
                style = TideText.SpecValue.copy(color = valueColor),
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
            )
            if (onClick != null) {
                Icon(
                    imageVector = Icons.Outlined.NorthEast,
                    contentDescription = null,
                    tint = TideColors.InkMuted,
                    modifier = Modifier.size(12.dp),
                )
            }
        }
    }
}

@Composable
private fun EditorialServiceIndex(
    services: List<ServiceProbeItem>,
    probing: Boolean,
    disabled: Boolean,
    onProbe: () -> Unit,
) {
    Column(
        modifier = Modifier
            .fillMaxWidth()
            .padding(top = 20.dp, bottom = 12.dp),
        verticalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        TideEditorialSectionHeader(
            eyebrow = "INDEX · SERVICE CONNECTIVITY",
            trailing = {
                TideEditorialTrigger(
                    text = if (probing) "PROBING" else "PROBE ALL",
                    onClick = onProbe,
                    enabled = !disabled && !probing,
                )
            },
        )

        if (services.isEmpty()) {
            Text(
                text = if (probing) "正在探测常用服务连通性…" else "点击右上角 PROBE ALL 探测常用服务连通性",
                style = TideText.Caption,
                modifier = Modifier.padding(vertical = 6.dp),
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
                            ServiceIndexCell(
                                item = item,
                                modifier = Modifier.weight(1f),
                            )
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
private fun ServiceIndexCell(
    item: ServiceProbeItem,
    modifier: Modifier = Modifier,
) {
    val isRestricted = !item.ok && (item.status == "originals-only" || item.status == "restricted")
    val isUnreachable = !item.ok && !isRestricted

    val nameColor = if (isUnreachable) TideColors.InkMuted else TideColors.InkSecondary
    val valueColor = when {
        item.ok -> TideColors.Ink
        isRestricted -> TideColors.Warning
        else -> TideColors.InkMuted
    }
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
            .padding(vertical = 9.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.SpaceBetween,
    ) {
        Text(
            text = item.name,
            style = TideText.Mono.copy(
                color = nameColor,
                textDecoration = if (isUnreachable) TextDecoration.LineThrough else TextDecoration.None,
            ),
            maxLines = 1,
            overflow = TextOverflow.Ellipsis,
            modifier = Modifier.weight(1f),
        )
        Spacer(Modifier.width(8.dp))
        Text(
            text = valueText,
            style = TideText.Caption.copy(color = valueColor),
            maxLines = 1,
        )
    }
}
