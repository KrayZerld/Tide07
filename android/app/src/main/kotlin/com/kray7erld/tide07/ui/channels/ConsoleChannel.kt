package com.kray7erld.tide07.ui.channels

import android.content.ClipData
import android.content.ClipboardManager
import android.content.Context
import androidx.compose.animation.animateColorAsState
import androidx.compose.animation.animateContentSize
import androidx.compose.animation.core.animateDpAsState
import androidx.compose.animation.core.animateFloatAsState
import androidx.compose.animation.core.tween
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ExperimentalLayoutApi
import androidx.compose.foundation.layout.FlowRow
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
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.outlined.KeyboardArrowDown
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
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
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.rotate
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.PathEffect
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.StrokeJoin
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.hapticfeedback.HapticFeedbackType
import androidx.compose.ui.platform.LocalContext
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
import com.kray7erld.tide07.ui.components.TidePullRefreshBox
import com.kray7erld.tide07.ui.model.CorePhase
import com.kray7erld.tide07.ui.model.ExitIpInfo
import com.kray7erld.tide07.ui.model.ServiceProbeItem
import com.kray7erld.tide07.ui.model.TideChannel
import com.kray7erld.tide07.ui.model.TideFormat
import com.kray7erld.tide07.ui.model.TrafficState
import com.kray7erld.tide07.ui.model.TunnelMode
import com.kray7erld.tide07.ui.shell.FloatingNavClearance
import com.kray7erld.tide07.ui.state.TideViewModel
import com.kray7erld.tide07.ui.theme.TideMotion
import com.kray7erld.tide07.ui.theme.TideRadii
import com.kray7erld.tide07.ui.theme.TideText
import com.kray7erld.tide07.ui.theme.TideTheme

import kotlin.math.sqrt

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

@Composable
fun ConsoleChannel(
    viewModel: TideViewModel,
    onScrollStateChanged: (Boolean) -> Unit = {},
) {
    val cs = MaterialTheme.colorScheme
    val snapshot by viewModel.snapshot.collectAsStateWithLifecycle()
    val traffic by viewModel.traffic.collectAsStateWithLifecycle()
    val liveGroups by viewModel.proxyGroups.collectAsStateWithLifecycle()
    val cachedGroups by viewModel.lastKnownGroups.collectAsStateWithLifecycle()
    val groups = liveGroups.ifEmpty { cachedGroups }
    val exitIp by viewModel.exitIp.collectAsStateWithLifecycle()
    val exitStale by viewModel.exitStale.collectAsStateWithLifecycle()
    val services by viewModel.serviceProbes.collectAsStateWithLifecycle()
    val probingIp by viewModel.probingExitIp.collectAsStateWithLifecycle()
    val probingServices = services.running
    val primaryName by viewModel.primaryGroupName.collectAsStateWithLifecycle()
    val cachedPrimaryName by viewModel.lastKnownPrimaryGroupName.collectAsStateWithLifecycle()
    val effectivePrimaryName = if (liveGroups.isNotEmpty()) primaryName else (primaryName ?: cachedPrimaryName)
    val haptic = LocalHapticFeedback.current
    val context = LocalContext.current

    val scrollState = rememberScrollState()
    val isScrolled by remember { derivedStateOf { scrollState.value > 0 } }
    LaunchedEffect(isScrolled) {
        onScrollStateChanged(isScrolled)
    }

    val primaryGroup = groups.firstOrNull { it.name == effectivePrimaryName } ?: groups.firstOrNull()

    val isRunning = snapshot.phase == CorePhase.RUNNING
    val isFaulted = snapshot.phase == CorePhase.FAULTED
    val faultError = snapshot.lastError?.takeIf { it.isNotBlank() }

    val activeNodeName = primaryGroup?.now?.ifBlank { null }
    val activeNodeLabel = activeNodeName
        ?: if (snapshot.profiles.isEmpty()) "未导入订阅" else "选择节点"

    TidePullRefreshBox(
        onRefresh = { viewModel.probeDiagnostics() },
        modifier = Modifier
            .fillMaxSize()
            .background(cs.surface),
    ) {
        Column(
            modifier = Modifier
                .fillMaxSize()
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
            // 01. Exit Network Card (fixed IPv4-relative height IP hero + fixed 2-line metadata + single-line node/rate bar)
            ExitNetworkCard(
                exitIp = exitIp,
                probingIp = probingIp,
                stale = exitStale,
                nodeLabel = activeNodeLabel,
                isRunning = isRunning,
                isFaulted = isFaulted,
                faultError = faultError,
                traffic = traffic,
                onCopyIp = { ip ->
                    val cm = context.getSystemService(Context.CLIPBOARD_SERVICE) as? ClipboardManager
                    cm?.setPrimaryClip(ClipData.newPlainText("tide07-exit-ip", ip))
                    haptic.performHapticFeedback(HapticFeedbackType.TextHandleMove)
                    viewModel.toast("已复制出口 IP")
                },
                onNodeClick = { viewModel.selectChannel(TideChannel.PROXIES) },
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
    isRunning: Boolean,
    isFaulted: Boolean,
    faultError: String?,
    traffic: TrafficState,
    onCopyIp: (String) -> Unit,
    onNodeClick: () -> Unit,
) {
    val cs = MaterialTheme.colorScheme
    val rawIp = exitIp?.ip?.trim()?.ifBlank { null }
    val ipText = rawIp ?: if (probingIp) "探测中…" else "—"
    val isIpv6 = rawIp != null && (rawIp.contains(':') || rawIp.length > 16)
    val density = LocalDensity.current
    val ipBoxHeight = with(density) { TideText.IpHero.lineHeight.toDp() }
    val metaLineHeight = with(density) { TideText.LabelMedium.lineHeight.toDp() }
    val nodeBarHeight = with(density) { 24.sp.toDp() }

    val channelMeta = when {
        probingIp && exitIp != null -> "刷新中…"
        probingIp -> "探测中…"
        stale -> "上次探测"
        exitIp == null -> "未探测"
        exitIp.viaTunnel -> "代理出口"
        exitIp.viaProxy -> "待机代理"
        else -> "本机直连"
    }
    val locationPart = exitIp?.location?.ifBlank { exitIp.country }?.ifBlank { null } ?: "—"
    val primaryMetaLine = "$locationPart · $channelMeta"

    val ipTypeLabel = when (exitIp?.ipType?.trim()?.lowercase()) {
        "residential" -> "住宅"
        "isp" -> "ISP"
        "datacenter" -> "机房"
        "vpn" -> "VPN"
        "proxy" -> "代理"
        else -> null
    }
    val purityLabel = when (exitIp?.purityLevel?.trim()?.lowercase()) {
        "clean" -> "纯净"
        "good" -> "良好"
        "normal" -> "一般"
        "moderate" -> "一般"
        "risky" -> "风险"
        "flagged" -> "高风险"
        else -> null
    }
    val secondaryMetaLine = listOfNotNull(
        exitIp?.org?.trim()?.ifBlank { null },
        ipTypeLabel,
        purityLabel,
    ).joinToString(" · ").ifBlank { "—" }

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
            // Prominent IP Hero Region (fixed IPv4-relative height; IPv6 scales/wraps inside same height; tap IP to copy)
            Column(
                modifier = Modifier
                    .fillMaxWidth()
                    .padding(top = 10.dp, bottom = 2.dp),
                verticalArrangement = Arrangement.spacedBy(6.dp),
            ) {
                BoxWithConstraints(
                    modifier = Modifier
                        .fillMaxWidth()
                        .height(ipBoxHeight)
                        .clip(TideRadii.Control)
                        .then(
                            if (rawIp != null) Modifier.clickable { onCopyIp(rawIp) }
                            else Modifier,
                        ),
                    contentAlignment = Alignment.CenterStart,
                ) {
                    val baseStyle = if (isIpv6) TideText.IpHeroCompact else TideText.IpHero
                    val measurer = rememberTextMeasurer()
                    val width = constraints.maxWidth
                    val (display, fontSize, lineHeight) = remember(ipText, isIpv6, width, baseStyle, measurer) {
                        fun measureWidth(value: String) =
                            measurer.measure(value, baseStyle, softWrap = false).size.width
                        val split = isIpv6 && measureWidth(ipText) > width
                        val value = if (split) {
                            val mid = ipText.length / 2
                            val colonIdx = ipText.indexOf(':', mid).takeIf { it in 1 until ipText.lastIndex }
                                ?: ipText.lastIndexOf(':', mid).takeIf { it in 1 until ipText.lastIndex }
                            if (colonIdx != null) {
                                ipText.substring(0, colonIdx + 1) + "\n" + ipText.substring(colonIdx + 1)
                            } else {
                                ipText.chunked((ipText.length + 1) / 2).joinToString("\n")
                            }
                        } else {
                            ipText
                        }
                        val maxLineW = value.lines().maxOf { measureWidth(it) }.coerceAtLeast(1)
                        val scale = ((width - 2).coerceAtLeast(1).toFloat() / maxLineW).coerceAtMost(1f)
                        val scaledFont = baseStyle.fontSize * scale
                        val scaledLine = if (split) (scaledFont * 1.15f) else (baseStyle.lineHeight * scale)
                        Triple(value, scaledFont, scaledLine)
                    }
                    Text(
                        text = display,
                        style = baseStyle.copy(fontSize = fontSize, lineHeight = lineHeight),
                        color = if (rawIp != null) cs.onSurface else cs.onSurfaceVariant,
                        maxLines = if (isIpv6) 2 else 1,
                        softWrap = false,
                        overflow = TextOverflow.Clip,
                    )
                }

                // Fixed 2-line IP metadata block for stable card height
                Column(verticalArrangement = Arrangement.spacedBy(4.dp)) {
                    Box(
                        modifier = Modifier
                            .fillMaxWidth()
                            .height(metaLineHeight),
                        contentAlignment = Alignment.CenterStart,
                    ) {
                        Text(
                            text = if (isFaulted && faultError != null) faultError else primaryMetaLine,
                            style = TideText.LabelMedium.copy(
                                color = if (isFaulted && faultError != null) cs.error else cs.onSurfaceVariant,
                            ),
                            maxLines = 1,
                            overflow = TextOverflow.Ellipsis,
                        )
                    }
                    Box(
                        modifier = Modifier
                            .fillMaxWidth()
                            .height(metaLineHeight),
                        contentAlignment = Alignment.CenterStart,
                    ) {
                        Text(
                            text = secondaryMetaLine,
                            style = TideText.LabelMedium.copy(
                                fontWeight = FontWeight.Normal,
                                color = cs.onSurfaceVariant,
                            ),
                            maxLines = 1,
                            overflow = TextOverflow.Ellipsis,
                        )
                    }
                }
            }

            HorizontalDivider(thickness = 1.dp, color = cs.outlineVariant)

            QuietTideWaveform(
                downHistory = traffic.downHistory,
                upHistory = traffic.upHistory,
                isRunning = isRunning,
                modifier = Modifier
                    .fillMaxWidth()
                    .height(46.dp),
            )

            val sample = traffic.current
            val rate = if (isRunning || sample.downTotal > 0L || sample.upTotal > 0L) {
                val down = if (isRunning) TideFormat.rate(sample.down) else TideFormat.bytes(sample.downTotal)
                val up = if (isRunning) TideFormat.rate(sample.up) else TideFormat.bytes(sample.upTotal)
                "↓$down ↑$up"
            } else {
                null
            }

            Row(
                modifier = Modifier
                    .fillMaxWidth()
                    .height(nodeBarHeight),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.SpaceBetween,
            ) {
                Box(
                    modifier = Modifier
                        .weight(1f)
                        .fillMaxHeight()
                        .clip(TideRadii.Control)
                        .clickable(onClick = onNodeClick),
                    contentAlignment = Alignment.CenterStart,
                ) {
                    Text(
                        text = nodeLabel,
                        style = TideText.MonoMetric.copy(
                            color = cs.onSurface,
                            fontWeight = FontWeight.Medium,
                        ),
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                    )
                }
                if (rate != null) {
                    Spacer(Modifier.width(10.dp))
                    Text(
                        text = rate,
                        style = TideText.MonoCaption.copy(color = cs.onSurfaceVariant),
                        textAlign = TextAlign.End,
                        maxLines = 1,
                        softWrap = false,
                    )
                }
            }
        }
    }
}

private const val WAVEFORM_SLOTS = 36
private const val WAVEFORM_MIN_CEILING = 4096f

@Composable
private fun QuietTideWaveform(
    downHistory: List<Long>,
    upHistory: List<Long>,
    isRunning: Boolean,
    modifier: Modifier = Modifier,
) {
    val cs = MaterialTheme.colorScheme
    val windowDown = remember(downHistory) { downHistory.takeLast(WAVEFORM_SLOTS) }
    val windowUp = remember(upHistory) { upHistory.takeLast(WAVEFORM_SLOTS) }
    val targetMax = remember(windowDown, windowUp) {
        maxOf(
            windowDown.maxOrNull() ?: 0L,
            windowUp.maxOrNull() ?: 0L,
        ).toFloat().coerceAtLeast(WAVEFORM_MIN_CEILING)
    }
    val animatedMax by animateFloatAsState(
        targetValue = targetMax,
        animationSpec = tween(
            durationMillis = 420,
            easing = TideMotion.EmphasizedDecelerate,
        ),
        label = "tideWaveMax",
    )
    val activeProgress by animateFloatAsState(
        targetValue = if (isRunning) 1f else 0f,
        animationSpec = tween(
            durationMillis = 280,
            easing = TideMotion.EmphasizedDecelerate,
        ),
        label = "tideWaveActive",
    )

    val upColor = cs.onSurfaceVariant.copy(alpha = 0.42f * activeProgress)
    val primaryColor = cs.primary

    Canvas(modifier = modifier) {
        val w = size.width
        val h = size.height
        val padTop = 4.dp.toPx()
        val padBottom = 4.dp.toPx()
        val padEnd = 3.dp.toPx()
        val baseY = h - padBottom
        val usableH = (h - padTop - padBottom).coerceAtLeast(1f)
        val drawW = (w - padEnd).coerceAtLeast(1f)
        val stepX = drawW / (WAVEFORM_SLOTS - 1)
        val ceiling = animatedMax.coerceAtLeast(WAVEFORM_MIN_CEILING)

        fun sampleOffsets(samples: List<Long>): List<Offset> {
            return List(WAVEFORM_SLOTS) { i ->
                val idx = samples.size - WAVEFORM_SLOTS + i
                val raw = if (idx >= 0) samples[idx] else 0L
                val normalized = (raw.toFloat() / ceiling).coerceIn(0f, 1f)
                val curved = sqrt(normalized) * activeProgress
                Offset(i * stepX, baseY - curved * usableH)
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

        val upPts = sampleOffsets(windowUp)
        val downPts = sampleOffsets(windowDown)
        val downPath = buildSmoothPath(downPts)

        if (activeProgress > 0.01f && downPts.isNotEmpty()) {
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
                        primaryColor.copy(alpha = 0.14f * activeProgress),
                        Color.Transparent,
                    ),
                    startY = padTop,
                    endY = baseY,
                ),
            )
            drawPath(
                path = buildSmoothPath(upPts),
                color = upColor,
                style = Stroke(
                    width = 1.dp.toPx(),
                    cap = StrokeCap.Round,
                    join = StrokeJoin.Round,
                    pathEffect = PathEffect.dashPathEffect(floatArrayOf(5f, 9f), 0f),
                ),
            )
        }

        drawPath(
            path = downPath,
            color = primaryColor,
            style = Stroke(
                width = 1.5.dp.toPx(),
                cap = StrokeCap.Round,
                join = StrokeJoin.Round,
            ),
        )

        if (downPts.isNotEmpty()) {
            drawCircle(
                color = primaryColor,
                radius = 2.4.dp.toPx(),
                center = downPts.last(),
            )
        }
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
    val arrowRotation by animateFloatAsState(
        targetValue = if (expanded) 180f else 0f,
        animationSpec = tween(
            durationMillis = TideMotion.MicroDurationMs,
            easing = TideMotion.EmphasizedDecelerate,
        ),
        label = "serviceExpandArrow",
    )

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
            Row(
                modifier = Modifier.fillMaxWidth(),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.SpaceBetween,
            ) {
                Text(
                    text = "服务连通性",
                    style = TideText.TitleMedium.copy(color = cs.onSurface),
                )
                if (allEntries.size > 2) {
                    Row(
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.spacedBy(4.dp),
                    ) {
                        Text(
                            text = "${visibleEntries.size}/${allEntries.size}",
                            style = TideText.MonoCaption.copy(color = cs.onSurfaceVariant),
                        )
                        Icon(
                            imageVector = Icons.Outlined.KeyboardArrowDown,
                            contentDescription = if (expanded) "收起" else "展开",
                            tint = cs.onSurfaceVariant,
                            modifier = Modifier
                                .size(18.dp)
                                .rotate(arrowRotation),
                        )
                    }
                }
            }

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
    val semantic = TideTheme.semantic
    val item = (entry as? ServiceDisplayEntry.Probed)?.item
    val isRestricted = item != null && (item.status == "originals-only" || item.status == "restricted")
    val isUnreachable = item != null && !item.ok && !isRestricted

    val (pillFg, pillBg, valueText) = when {
        item == null -> Triple(cs.onSurfaceVariant, cs.surfaceContainerHigh, if (probing) "探测中…" else "—")
        probing -> Triple(cs.onSurfaceVariant, cs.surfaceContainerHigh,
            item.latencyMs?.let { "$it ms · 探测中…" } ?: "探测中…")
        isRestricted -> Triple(semantic.warning, semantic.warningContainer, "受限")
        item.ok && item.latencyMs != null -> {
            val ms = item.latencyMs
            when {
                ms < 80 -> Triple(semantic.success, semantic.successContainer, "${ms} ms")
                ms <= 200 -> Triple(semantic.warning, semantic.warningContainer, "${ms} ms")
                else -> Triple(cs.error, cs.errorContainer, "${ms} ms")
            }
        }
        item.ok -> Triple(semantic.success, semantic.successContainer, "可用")
        else -> Triple(cs.error, cs.errorContainer, "不可达")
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
                    style = TideText.MonoCaption.copy(color = pillFg, fontWeight = FontWeight.Medium),
                    modifier = Modifier.padding(horizontal = 7.dp, vertical = 2.dp),
                    maxLines = 1,
                )
            }
        }
    }
}
