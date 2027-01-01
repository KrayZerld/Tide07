package com.kray7erld.tide07.ui.channels

import androidx.compose.animation.animateColorAsState
import androidx.compose.animation.animateContentSize
import androidx.compose.animation.core.Animatable
import androidx.compose.animation.core.Spring
import androidx.compose.animation.core.animateDpAsState
import androidx.compose.animation.core.spring
import androidx.compose.animation.core.tween
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.navigationBars
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.FilledTonalButton
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.pulltorefresh.PullToRefreshBox
import androidx.compose.material3.pulltorefresh.PullToRefreshDefaults
import androidx.compose.material3.pulltorefresh.rememberPullToRefreshState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshotFlow
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.hapticfeedback.HapticFeedbackType
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalHapticFeedback
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.rememberTextMeasurer
import androidx.compose.ui.text.style.TextAlign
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
import com.kray7erld.tide07.ui.model.TrafficState
import com.kray7erld.tide07.ui.model.TunnelMode
import com.kray7erld.tide07.ui.shell.FloatingNavClearance
import com.kray7erld.tide07.ui.state.TideViewModel
import com.kray7erld.tide07.ui.theme.TideColors
import com.kray7erld.tide07.ui.theme.TideMotion
import com.kray7erld.tide07.ui.theme.TideRadii
import com.kray7erld.tide07.ui.theme.TideText
import kotlinx.coroutines.flow.collectLatest
import kotlinx.coroutines.flow.filter

private val LIVE_SERVICE_PLACEHOLDERS = listOf(
    "Google", "GitHub", "YouTube", "ChatGPT", "Claude", "Gemini", "Netflix", "Disney+",
)

private val DEFAULT_SERVICE_PLACEHOLDERS = listOf(
    "Google",
    "GitHub",
    "Gemini",
    "ChatGPT",
    "Muse",
)

@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun ConsoleChannel(
    viewModel: TideViewModel,
    onScrollStateChanged: (Boolean) -> Unit = {},
) {
    val cs = MaterialTheme.colorScheme
    val snapshot by viewModel.snapshot.collectAsStateWithLifecycle()
    val traffic by viewModel.traffic.collectAsStateWithLifecycle()
    val groups by viewModel.proxyGroups.collectAsStateWithLifecycle()
    val delayState by viewModel.delayState.collectAsStateWithLifecycle()
    val exitIp by viewModel.exitIp.collectAsStateWithLifecycle()
    val exitStale by viewModel.exitStale.collectAsStateWithLifecycle()
    val services by viewModel.serviceProbes.collectAsStateWithLifecycle()
    val probingIp by viewModel.probingExitIp.collectAsStateWithLifecycle()
    val probingServices = services.running
    val primaryName by viewModel.primaryGroupName.collectAsStateWithLifecycle()
    val tunnelBusy by viewModel.tunnelBusy.collectAsStateWithLifecycle()
    val haptic = LocalHapticFeedback.current

    val scrollState = rememberScrollState()
    val isScrolled by remember { derivedStateOf { scrollState.value > 0 } }
    LaunchedEffect(isScrolled) {
        onScrollStateChanged(isScrolled)
    }

    val pullRefreshState = rememberPullToRefreshState()
    var pulled by remember { mutableStateOf(false) }
    val isRefreshing = pulled && (probingIp || probingServices)
    LaunchedEffect(isRefreshing, pulled) { if (!isRefreshing) pulled = false }
    val maxPullPx = with(LocalDensity.current) { 72.dp.toPx() }
    val bounce = remember { Animatable(0f) }
    LaunchedEffect(pullRefreshState, isRefreshing) {
        snapshotFlow { pullRefreshState.isAnimating }
            .filter { it || isRefreshing || bounce.value > 0f }
            .collectLatest { settling ->
                if (isRefreshing || (settling && bounce.value == 0f)) {
                    bounce.snapTo(pullRefreshState.distanceFraction.coerceIn(0f, 1.5f))
                }
                bounce.animateTo(
                    if (isRefreshing) 0.72f else 0f,
                    spring(dampingRatio = 0.78f, stiffness = Spring.StiffnessMediumLow),
                )
            }
    }

    val primaryGroup = groups.firstOrNull { it.name == primaryName }

    val isRunning = snapshot.phase == CorePhase.RUNNING
    val isStandby = snapshot.phase == CorePhase.STANDBY
    val isFaulted = snapshot.phase == CorePhase.FAULTED
    val isStarting = tunnelBusy || snapshot.phase.isBusy
    val faultError = snapshot.lastError?.takeIf { it.isNotBlank() }

    val activeNodeName = primaryGroup?.now?.ifBlank { null }
    val activeNodeLabel = activeNodeName
        ?: if (snapshot.profiles.isEmpty()) "未导入订阅" else "选择节点"

    val activeNodeDelayMs = activeNodeName?.let(delayState::currentDelay)

    PullToRefreshBox(
        isRefreshing = isRefreshing,
        onRefresh = {
            haptic.performHapticFeedback(HapticFeedbackType.TextHandleMove)
            pulled = true
            viewModel.probeDiagnostics()
        },
        state = pullRefreshState,
        modifier = Modifier
            .fillMaxSize()
            .background(cs.surface),
        indicator = {
            PullToRefreshDefaults.Indicator(
                state = pullRefreshState,
                isRefreshing = isRefreshing,
                containerColor = cs.surfaceContainerHigh,
                color = cs.primary,
                modifier = Modifier.align(Alignment.TopCenter),
            )
        },
    ) {
        Column(
            modifier = Modifier
                .fillMaxSize()
                .graphicsLayer {
                    val pull = pullRefreshState.distanceFraction
                    val dragging = !isRefreshing && !pullRefreshState.isAnimating && pull > 0f
                    translationY = maxPullPx * (if (dragging) pull else bounce.value).coerceIn(0f, 1.5f)
                }
                .verticalScroll(scrollState)
                .windowInsetsPadding(WindowInsets.navigationBars)
                .padding(
                    start = 16.dp,
                    end = 16.dp,
                    top = 8.dp,
                    bottom = FloatingNavClearance + 76.dp,
                ),
            verticalArrangement = Arrangement.spacedBy(12.dp),
        ) {
            // 01. Exit Network Card (36sp Hero IP + compact bottom bar for active node & live rate)
            ExitNetworkCard(
                exitIp = exitIp,
                probingIp = probingIp,
                stale = exitStale,
                nodeLabel = activeNodeLabel,
                delayMs = activeNodeDelayMs,
                historyLabel = activeNodeName?.let(delayState::historyLabel),
                isRunning = isRunning,
                isStarting = isStarting,
                isStandby = isStandby,
                isFaulted = isFaulted,
                faultError = faultError,
                traffic = traffic,
                onNodeClick = { viewModel.selectChannel(TideChannel.PROXIES) },
                onExitStandby = viewModel::stopVpn,
            )

            // 02. Mode Segmented Pill (44dp height, 999dp radius, #171A20 track inset 4dp, 200ms slider)
            ModeSegmentedPill(
                selected = snapshot.settings.proxyMode,
                onSelect = { mode ->
                    haptic.performHapticFeedback(HapticFeedbackType.TextHandleMove)
                    viewModel.setMode(mode)
                },
            )

            // 03. Service Connectivity Card (Collapsed to first row by default, tap card to expand/collapse)
            ServiceConnectivityCard(
                serviceIds = services.targets.ifEmpty {
                    if (snapshot.phase.isLive) LIVE_SERVICE_PLACEHOLDERS else snapshot.settings.serviceCheckIds
                },
                services = services.items,
                received = services.received,
                probingServices = probingServices,
            )
        }
    }
}

@Composable
private fun ExitNetworkCard(
    exitIp: ExitIpInfo?,
    probingIp: Boolean,
    stale: Boolean,
    nodeLabel: String,
    delayMs: Int?,
    historyLabel: String?,
    isRunning: Boolean,
    isStarting: Boolean,
    isStandby: Boolean,
    isFaulted: Boolean,
    faultError: String?,
    traffic: TrafficState,
    onNodeClick: () -> Unit,
    onExitStandby: () -> Unit,
) {
    val cs = MaterialTheme.colorScheme
    val ipText = exitIp?.ip?.ifBlank { null } ?: if (probingIp) "探测中…" else "—"

    val metaText = when {
        probingIp && exitIp != null -> "刷新中…"
        stale -> "上次探测结果"
        exitIp == null -> null
        exitIp.viaTunnel -> "代理出口"
        exitIp.viaProxy -> "待机代理"
        else -> "本机直连"
    }

    Surface(
        modifier = Modifier.fillMaxWidth(),
        shape = TideRadii.Card,
        color = cs.surfaceContainer,
        tonalElevation = 0.dp,
    ) {
        Column(
            modifier = Modifier
                .fillMaxWidth()
                .padding(16.dp),
            verticalArrangement = Arrangement.spacedBy(14.dp),
        ) {
            // Prominent IP Hero Region (36sp display, 14dp/10dp breathing room, display-only)
            Column(
                modifier = Modifier
                    .fillMaxWidth()
                    .padding(top = 14.dp, bottom = 10.dp),
                verticalArrangement = Arrangement.spacedBy(8.dp),
            ) {
                BoxWithConstraints(Modifier.fillMaxWidth()) {
                    val compact = ipText.length > 16
                    val style = if (compact) TideText.IpDisplayCompact.copy(fontSize = 22.sp, lineHeight = 28.sp)
                        else TideText.IpDisplay.copy(fontSize = 36.sp, lineHeight = 42.sp)
                    val measurer = rememberTextMeasurer()
                    val width = constraints.maxWidth
                    val (display, size) = remember(ipText, width, style, measurer) {
                        fun measure(value: String) = measurer.measure(value, style, softWrap = false).size.width
                        val split = compact && measure(ipText) > width
                        val value = if (split) ipText.chunked((ipText.length + 1) / 2).joinToString("\n") else ipText
                        val scale = ((width - 2).coerceAtLeast(1).toFloat() / measure(value).coerceAtLeast(1)).coerceAtMost(1f)
                        value to style.fontSize * scale
                    }
                    Text(
                        text = display,
                        style = style.copy(fontSize = size, lineHeight = size * 1.2f),
                        color = if (exitIp?.ip?.isNotBlank() == true) cs.onSurface else cs.onSurfaceVariant,
                        maxLines = 2,
                        softWrap = false,
                    )
                }

                when {
                    isFaulted && faultError != null -> {
                        Text(
                            text = faultError,
                            style = TideText.LabelMedium.copy(color = TideColors.Danger),
                            maxLines = 2,
                            overflow = TextOverflow.Ellipsis,
                        )
                    }
                    !metaText.isNullOrBlank() -> {
                        Text(
                            text = metaText,
                            style = TideText.BodyMuted,
                            maxLines = 1,
                            overflow = TextOverflow.Ellipsis,
                        )
                    }
                    else -> {
                        Text(
                            text = "下拉页面探测出口网络与服务连通性",
                            style = TideText.LabelMedium.copy(color = cs.onSurfaceVariant),
                        )
                    }
                }
            }

            HorizontalDivider(thickness = 1.dp, color = cs.outlineVariant)

            val sample = traffic.current
            val rate = if (isRunning || sample.downTotal > 0L || sample.upTotal > 0L) {
                val down = if (isRunning) TideFormat.rate(sample.down) else TideFormat.bytes(sample.downTotal)
                val up = if (isRunning) TideFormat.rate(sample.up) else TideFormat.bytes(sample.upTotal)
                "↓$down ↑$up"
            } else null
            val node: @Composable (Modifier) -> Unit = { modifier ->
                Row(
                    modifier = modifier
                        .clip(TideRadii.Control)
                        .clickable(onClick = onNodeClick)
                        .padding(vertical = 2.dp),
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(8.dp),
                ) {
                    Text(
                        text = nodeLabel,
                        style = TideText.MonoMetric.copy(
                            color = cs.onSurface,
                            fontWeight = FontWeight.Medium,
                        ),
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                        modifier = Modifier.weight(1f, fill = false),
                    )
                    CompactLatencyPill(delayMs, historyLabel)
                }
            }
            BoxWithConstraints(Modifier.fillMaxWidth()) {
                val rateStyle = TideText.Caption.copy(color = cs.onSurfaceVariant)
                if (rate != null && maxWidth < 280.dp * LocalDensity.current.fontScale) {
                    Column(verticalArrangement = Arrangement.spacedBy(4.dp)) {
                        node(Modifier.fillMaxWidth())
                        Text(text = rate, style = rateStyle, modifier = Modifier.align(Alignment.End))
                    }
                } else {
                    Row(
                        modifier = Modifier.fillMaxWidth(),
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.SpaceBetween,
                    ) {
                        node(Modifier.weight(1f))
                        if (rate != null) {
                            Spacer(Modifier.width(8.dp))
                            Text(
                                text = rate,
                                style = rateStyle,
                                modifier = Modifier.weight(0.85f, fill = false),
                                textAlign = TextAlign.End,
                                maxLines = 2,
                                overflow = TextOverflow.Ellipsis,
                            )
                        }
                    }
                }
            }

            if (isStandby) {
                Row(
                    modifier = Modifier.fillMaxWidth(),
                    horizontalArrangement = Arrangement.End,
                ) {
                    FilledTonalButton(
                        onClick = onExitStandby,
                        enabled = !isStarting,
                        shape = TideRadii.Pill,
                        contentPadding = PaddingValues(horizontal = 14.dp, vertical = 6.dp),
                        colors = ButtonDefaults.filledTonalButtonColors(
                            containerColor = cs.surfaceContainerHigh,
                            contentColor = cs.onSurface,
                        ),
                    ) {
                        Text(text = "退出待机", style = TideText.LabelMedium.copy(color = cs.onSurface))
                    }
                }
            }

            if (isStarting) {
                LinearProgressIndicator(
                    modifier = Modifier
                        .fillMaxWidth()
                        .height(2.dp)
                        .clip(TideRadii.Pill),
                    color = cs.primary,
                    trackColor = cs.surfaceContainerHigh,
                )
            }
        }
    }
}

@Composable
private fun CompactLatencyPill(delayMs: Int?, historyLabel: String?) {
    val cs = MaterialTheme.colorScheme
    val (fg, bg, text) = when {
        delayMs == null -> Triple(cs.onSurfaceVariant, cs.surfaceContainerHigh, historyLabel ?: "—")
        delayMs <= 0 -> Triple(TideColors.Danger, TideColors.DangerContainer, "超时")
        delayMs < 80 -> Triple(TideColors.Success, TideColors.SuccessContainer, "${delayMs} ms")
        delayMs <= 200 -> Triple(TideColors.Warning, TideColors.WarningContainer, "${delayMs} ms")
        else -> Triple(TideColors.Danger, TideColors.DangerContainer, "${delayMs} ms")
    }

    Surface(
        shape = TideRadii.Pill,
        color = bg,
        tonalElevation = 0.dp,
    ) {
        Text(
            text = text,
            style = TideText.Caption.copy(color = fg, fontWeight = FontWeight.Medium),
            modifier = Modifier.padding(horizontal = 8.dp, vertical = 2.dp),
            maxLines = 1,
        )
    }
}

/**
 * Mode Segmented Pill:
 * 44dp height, 999dp radius, #171A20 track inset 4dp,
 * active pill #38BDF8 with #06131A text and 200ms EmphasizedDecelerate slider transition.
 */
@Composable
private fun ModeSegmentedPill(
    selected: TunnelMode,
    onSelect: (TunnelMode) -> Unit,
) {
    val cs = MaterialTheme.colorScheme
    val modes = TunnelMode.entries
    val selectedIndex = modes.indexOf(selected).coerceAtLeast(0)

    Surface(
        modifier = Modifier
            .fillMaxWidth()
            .height(44.dp),
        shape = TideRadii.Pill,
        color = cs.surfaceContainer,
        tonalElevation = 0.dp,
    ) {
        BoxWithConstraints(
            modifier = Modifier
                .fillMaxSize()
                .padding(4.dp),
        ) {
            val segmentWidth = maxWidth / modes.size
            val sliderOffset by animateDpAsState(
                targetValue = segmentWidth * selectedIndex,
                animationSpec = tween(
                    durationMillis = TideMotion.MicroDurationMs,
                    easing = TideMotion.EmphasizedDecelerate,
                ),
                label = "modePillSlider",
            )

            Box(
                modifier = Modifier
                    .offset(x = sliderOffset)
                    .width(segmentWidth)
                    .fillMaxHeight()
                    .clip(TideRadii.Pill)
                    .background(cs.primary),
            )

            Row(modifier = Modifier.fillMaxSize()) {
                modes.forEach { mode ->
                    val isActive = mode == selected
                    val label = when (mode) {
                        TunnelMode.RULE -> "规则"
                        TunnelMode.GLOBAL -> "全局"
                        TunnelMode.DIRECT -> "直连"
                    }
                    val textColor by animateColorAsState(
                        targetValue = if (isActive) cs.onPrimary else cs.onSurfaceVariant,
                        animationSpec = tween(
                            durationMillis = TideMotion.MicroDurationMs,
                            easing = TideMotion.EmphasizedDecelerate,
                        ),
                        label = "modeTextColor",
                    )

                    Box(
                        modifier = Modifier
                            .weight(1f)
                            .fillMaxHeight()
                            .clip(TideRadii.Pill)
                            .selectable(
                                selected = isActive,
                                role = Role.Tab,
                                interactionSource = remember { MutableInteractionSource() },
                                indication = null,
                            ) { onSelect(mode) },
                        contentAlignment = Alignment.Center,
                    ) {
                        Text(
                            text = label,
                            style = TideText.LabelMedium.copy(
                                color = textColor,
                                fontWeight = if (isActive) FontWeight.SemiBold else FontWeight.Medium,
                            ),
                            maxLines = 1,
                        )
                    }
                }
            }
        }
    }
}

private sealed interface ServiceDisplayEntry {
    val name: String
    data class Probed(val item: ServiceProbeItem) : ServiceDisplayEntry {
        override val name: String get() = item.name
    }
    data class Placeholder(override val name: String) : ServiceDisplayEntry
}

@Composable
private fun ServiceConnectivityCard(
    serviceIds: List<String>,
    services: Map<String, ServiceProbeItem>,
    received: Set<String>,
    probingServices: Boolean,
) {
    val cs = MaterialTheme.colorScheme
    var expanded by rememberSaveable { mutableStateOf(false) }

    val allEntries: List<ServiceDisplayEntry> = remember(services, serviceIds) {
        serviceIds.ifEmpty { DEFAULT_SERVICE_PLACEHOLDERS }.map { id ->
            services[id]?.let { ServiceDisplayEntry.Probed(it) }
                ?: ServiceDisplayEntry.Placeholder(
                    (DEFAULT_SERVICE_PLACEHOLDERS + LIVE_SERVICE_PLACEHOLDERS).firstOrNull { it.equals(id, true) }
                        ?: if (id == "disney-plus") "Disney+" else id,
                )
        }
    }
    val visibleEntries = if (expanded) allEntries else allEntries.take(2)

    Surface(
        onClick = { expanded = !expanded },
        modifier = Modifier
            .fillMaxWidth()
            .animateContentSize(
                animationSpec = tween(
                    durationMillis = TideMotion.TransitionDurationMs,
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
                .padding(16.dp),
            verticalArrangement = Arrangement.spacedBy(12.dp),
        ) {
            Text(
                text = if (probingServices) "服务连通性 · 探测中" else "服务连通性",
                style = TideText.TitleMedium.copy(color = cs.onSurface),
            )

            val rows = visibleEntries.chunked(2)
            Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                rows.forEach { pair ->
                    Row(
                        modifier = Modifier.fillMaxWidth(),
                        horizontalArrangement = Arrangement.spacedBy(8.dp),
                    ) {
                        pair.forEach { entry ->
                            ServiceCell(
                                entry = entry,
                                probing = probingServices && (entry !is ServiceDisplayEntry.Probed || entry.item.id !in received),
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

@OptIn(ExperimentalLayoutApi::class)
@Composable
private fun ServiceCell(
    entry: ServiceDisplayEntry,
    probing: Boolean,
    modifier: Modifier = Modifier,
) {
    val cs = MaterialTheme.colorScheme
    val item = (entry as? ServiceDisplayEntry.Probed)?.item
    val isRestricted = item != null && (item.status == "originals-only" || item.status == "restricted")
    val isUnreachable = item != null && !item.ok && !isRestricted

    val (pillFg, pillBg, valueText) = when {
        item == null -> Triple(cs.onSurfaceVariant, cs.surfaceContainerHigh, if (probing) "探测中…" else "—")
        probing -> Triple(cs.onSurfaceVariant, cs.surfaceContainerHigh,
            item.latencyMs?.let { "$it ms · 探测中…" } ?: "探测中…")
        isRestricted -> Triple(TideColors.Warning, TideColors.WarningContainer, "受限")
        item.ok && item.latencyMs != null -> {
            val ms = item.latencyMs
            when {
                ms < 80 -> Triple(TideColors.Success, TideColors.SuccessContainer, "${ms} ms")
                ms <= 200 -> Triple(TideColors.Warning, TideColors.WarningContainer, "${ms} ms")
                else -> Triple(TideColors.Danger, TideColors.DangerContainer, "${ms} ms")
            }
        }
        item.ok -> Triple(TideColors.Success, TideColors.SuccessContainer, "可用")
        else -> Triple(TideColors.Danger, TideColors.DangerContainer, "不可达")
    }

    Surface(
        modifier = modifier,
        shape = TideRadii.Control,
        color = cs.surfaceContainerLow,
        tonalElevation = 0.dp,
    ) {
        FlowRow(
            modifier = Modifier.fillMaxWidth().padding(horizontal = 10.dp, vertical = 9.dp),
            horizontalArrangement = Arrangement.SpaceBetween,
            verticalArrangement = Arrangement.spacedBy(4.dp),
        ) {
            Text(
                text = entry.name,
                style = TideText.MonoMetric.copy(
                    color = if (isUnreachable) cs.onSurfaceVariant else cs.onSurface,
                    textDecoration = if (isUnreachable) TextDecoration.LineThrough else TextDecoration.None,
                ),
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
                modifier = Modifier.align(Alignment.CenterVertically).padding(end = 4.dp),
            )
            Surface(
                modifier = Modifier.align(Alignment.CenterVertically),
                shape = TideRadii.Pill,
                color = pillBg,
                tonalElevation = 0.dp,
            ) {
                Text(
                    text = valueText,
                    style = TideText.Caption.copy(color = pillFg, fontWeight = FontWeight.Medium),
                    modifier = Modifier.padding(horizontal = 7.dp, vertical = 2.dp),
                    maxLines = 1,
                )
            }
        }
    }
}
