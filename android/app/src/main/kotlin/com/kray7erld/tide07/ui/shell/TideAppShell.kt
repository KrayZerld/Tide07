package com.kray7erld.tide07.ui.shell

import android.content.ClipData
import android.content.ClipboardManager
import android.content.Context
import android.os.Build
import androidx.activity.compose.BackHandler
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.animateColorAsState
import androidx.compose.animation.core.tween
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.slideInVertically
import androidx.compose.animation.slideOutVertically
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.defaultMinSize
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.navigationBars
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBars
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.foundation.pager.HorizontalPager
import androidx.compose.foundation.pager.rememberPagerState
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.automirrored.filled.ReceiptLong
import androidx.compose.material.icons.automirrored.outlined.ReceiptLong
import androidx.compose.material.icons.filled.Dns
import androidx.compose.material.icons.filled.Link
import androidx.compose.material.icons.filled.PowerSettingsNew
import androidx.compose.material.icons.filled.Tune
import androidx.compose.material.icons.outlined.Close
import androidx.compose.material.icons.outlined.ContentCopy
import androidx.compose.material.icons.outlined.Dns
import androidx.compose.material.icons.outlined.Link
import androidx.compose.material.icons.outlined.PowerSettingsNew
import androidx.compose.material.icons.outlined.Tune
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateMapOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshotFlow
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.hapticfeedback.HapticFeedbackType
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalHapticFeedback
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.window.Dialog
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import com.kray7erld.tide07.ui.channels.ConfigsChannel
import com.kray7erld.tide07.ui.channels.ConnectionsChannel
import com.kray7erld.tide07.ui.channels.ConsoleChannel
import com.kray7erld.tide07.ui.channels.ProfilesChannel
import com.kray7erld.tide07.ui.channels.ProxiesChannel
import com.kray7erld.tide07.ui.model.CorePhase
import com.kray7erld.tide07.ui.model.TideChannel
import com.kray7erld.tide07.ui.model.TideSnapshot
import com.kray7erld.tide07.ui.model.UiToast
import com.kray7erld.tide07.ui.state.TideViewModel
import com.kray7erld.tide07.ui.theme.TideBorders
import com.kray7erld.tide07.ui.theme.TideMotion
import com.kray7erld.tide07.ui.theme.TideRadii
import com.kray7erld.tide07.ui.theme.TideSignalDot
import com.kray7erld.tide07.ui.theme.TideText
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.distinctUntilChanged

/** Clearance needed at the bottom of scrollable screens to clear the 64dp floating pill nav + 16dp gap. */
val FloatingNavClearance = 96.dp

@Composable
fun TideAppShell(
    viewModel: TideViewModel,
    onRequestStartVpn: () -> Unit,
    onRequestScanQr: ((String) -> Unit) -> Unit = {},
) {
    val cs = MaterialTheme.colorScheme
    val haptic = LocalHapticFeedback.current
    val channel by viewModel.channel.collectAsStateWithLifecycle()
    val snapshot by viewModel.snapshot.collectAsStateWithLifecycle()
    val tunnelBusy by viewModel.tunnelBusy.collectAsStateWithLifecycle()

    var activeToast by remember { mutableStateOf<UiToast?>(null) }
    var colophonOpen by remember { mutableStateOf(false) }
    val scrolledByChannel = remember { mutableStateMapOf<TideChannel, Boolean>() }

    LaunchedEffect(viewModel) {
        viewModel.toasts.collect { toast ->
            activeToast = toast
        }
    }
    LaunchedEffect(activeToast?.id) {
        if (activeToast != null) {
            delay(2800L)
            activeToast = null
        }
    }

    val isRunning = snapshot.phase == CorePhase.RUNNING
    val isFaulted = snapshot.phase == CorePhase.FAULTED
    val standbyStarting by viewModel.standbyStarting.collectAsStateWithLifecycle()
    val isStarting = (tunnelBusy || snapshot.phase.isBusy) && !standbyStarting

    val channels = TideChannel.entries
    val pagerState = rememberPagerState(
        initialPage = channel.ordinal,
        pageCount = { channels.size },
    )
    LaunchedEffect(channel) {
        val targetPage = channel.ordinal
        if (pagerState.currentPage != targetPage) {
            pagerState.animateScrollToPage(
                page = targetPage,
                animationSpec = tween(
                    durationMillis = TideMotion.TransitionDurationMs,
                    easing = TideMotion.EmphasizedDecelerate,
                ),
            )
        }
    }
    LaunchedEffect(pagerState) {
        snapshotFlow { pagerState.settledPage }
            .distinctUntilChanged()
            .collect { page ->
                val settled = channels.getOrNull(page)
                if (settled != null && settled != viewModel.channel.value) {
                    viewModel.selectChannel(settled)
                }
            }
    }

    BackHandler(enabled = channel != TideChannel.CONSOLE) {
        viewModel.selectChannel(TideChannel.CONSOLE)
    }

    Box(
        modifier = Modifier
            .fillMaxSize()
            .background(cs.surface),
    ) {
        Column(modifier = Modifier.fillMaxSize()) {
            TideTopAppBar(
                scrolled = scrolledByChannel[channel] == true,
                onBrandClick = { colophonOpen = true },
            )

            Box(
                modifier = Modifier
                    .weight(1f)
                    .fillMaxWidth(),
            ) {
                HorizontalPager(
                    state = pagerState,
                    beyondViewportPageCount = 1,
                    modifier = Modifier.fillMaxSize(),
                ) { page ->
                    val current = channels[page]
                    val isActivePage = pagerState.settledPage == page
                    when (current) {
                        TideChannel.CONSOLE -> ConsoleChannel(
                            viewModel = viewModel,
                            onScrollStateChanged = { scrolledByChannel[current] = it },
                        )
                        TideChannel.PROXIES -> ProxiesChannel(
                            viewModel = viewModel,
                            active = isActivePage,
                            onScrollStateChanged = { scrolledByChannel[current] = it },
                        )
                        TideChannel.PROFILES -> ProfilesChannel(
                            viewModel = viewModel,
                            onRequestScanQr = onRequestScanQr,
                            onScrollStateChanged = { scrolledByChannel[current] = it },
                        )
                        TideChannel.CONNECTIONS -> ConnectionsChannel(
                            viewModel = viewModel,
                            active = isActivePage,
                            onScrollStateChanged = { scrolledByChannel[current] = it },
                        )
                        TideChannel.CONFIGS -> ConfigsChannel(
                            viewModel = viewModel,
                            onScrollStateChanged = { scrolledByChannel[current] = it },
                        )
                    }
                }
            }
        }

        // Primary Tunnel Toggle FAB (Console only: 56x56dp, 16dp radius, 16dp above floating pill nav & 16dp right)
        AnimatedVisibility(
            visible = channel == TideChannel.CONSOLE,
            enter = fadeIn(tween(TideMotion.MicroDurationMs, easing = TideMotion.EmphasizedDecelerate)),
            exit = fadeOut(tween(150)),
            modifier = Modifier
                .align(Alignment.BottomEnd)
                .windowInsetsPadding(WindowInsets.navigationBars)
                .padding(end = 16.dp, bottom = FloatingNavClearance),
        ) {
            TidePrimaryFab(
                isRunning = isRunning,
                isStarting = isStarting,
                isFaulted = isFaulted,
                onClick = {
                    haptic.performHapticFeedback(HapticFeedbackType.LongPress)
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
        }

        // Toast Overlay (positioned cleanly above floating pill nav)
        AnimatedVisibility(
            visible = activeToast != null,
            enter = fadeIn(tween(TideMotion.MicroDurationMs, easing = TideMotion.EmphasizedDecelerate)) +
                slideInVertically(tween(TideMotion.MicroDurationMs, easing = TideMotion.EmphasizedDecelerate)) { it / 3 },
            exit = fadeOut(tween(150)) + slideOutVertically(tween(160)) { it / 3 },
            modifier = Modifier
                .align(Alignment.BottomCenter)
                .windowInsetsPadding(WindowInsets.navigationBars)
                .padding(
                    start = 16.dp,
                    end = if (channel == TideChannel.CONSOLE) 84.dp else 16.dp,
                    bottom = FloatingNavClearance,
                ),
        ) {
            activeToast?.let { toast ->
                TideToastBar(toast = toast)
            }
        }

        // Floating Pill Bottom Navigation (16dp above gesture bar, 16dp horizontal margins, 64dp height, 999dp radius)
        FloatingPillNavigationBar(
            selected = channel,
            onSelect = { target ->
                if (target != channel) {
                    haptic.performHapticFeedback(HapticFeedbackType.TextHandleMove)
                    viewModel.selectChannel(target)
                }
            },
            modifier = Modifier
                .align(Alignment.BottomCenter)
                .windowInsetsPadding(WindowInsets.navigationBars)
                .padding(horizontal = 16.dp, vertical = 16.dp),
        )
    }

    if (colophonOpen) {
        TideColophonDialog(
            snapshot = snapshot,
            onCopy = { label ->
                viewModel.toast("已复制 $label")
            },
            onDismiss = { colophonOpen = false },
        )
    }
}

@Composable
private fun TideTopAppBar(
    scrolled: Boolean,
    onBrandClick: () -> Unit,
) {
    val cs = MaterialTheme.colorScheme
    val barBg by animateColorAsState(
        targetValue = if (scrolled) cs.surfaceContainerLow else cs.surface,
        animationSpec = tween(
            durationMillis = TideMotion.MicroDurationMs,
            easing = TideMotion.EmphasizedDecelerate,
        ),
        label = "topBarBg",
    )

    Row(
        modifier = Modifier
            .fillMaxWidth()
            .background(barBg)
            .windowInsetsPadding(WindowInsets.statusBars)
            .padding(top = 12.dp, bottom = 6.dp)
            .defaultMinSize(minHeight = 52.dp)
            .padding(horizontal = 16.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Row(
            modifier = Modifier
                .clip(TideRadii.Control)
                .clickable(onClick = onBrandClick)
                .padding(vertical = 4.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Text(
                text = "Tide",
                style = TideText.HeadlineSmall.copy(color = cs.onSurface),
            )
            Text(
                text = " / ",
                style = TideText.HeadlineSmall.copy(color = cs.onSurfaceVariant),
            )
            Text(
                text = "07",
                style = TideText.HeadlineSmall.copy(color = cs.primary),
            )
        }
    }
}

@Composable
private fun TidePrimaryFab(
    isRunning: Boolean,
    isStarting: Boolean,
    isFaulted: Boolean,
    onClick: () -> Unit,
) {
    val cs = MaterialTheme.colorScheme
    val containerColor by animateColorAsState(
        targetValue = when {
            isFaulted -> cs.errorContainer
            isRunning -> cs.primary
            else -> cs.surfaceContainerHigh
        },
        animationSpec = tween(
            durationMillis = TideMotion.MicroDurationMs,
            easing = TideMotion.EmphasizedDecelerate,
        ),
        label = "fabBg",
    )
    val contentColor by animateColorAsState(
        targetValue = when {
            isFaulted -> cs.error
            isRunning -> cs.onPrimary
            else -> cs.onSurface
        },
        animationSpec = tween(
            durationMillis = TideMotion.MicroDurationMs,
            easing = TideMotion.EmphasizedDecelerate,
        ),
        label = "fabFg",
    )

    Surface(
        onClick = onClick,
        enabled = !isStarting,
        shape = TideRadii.Fab,
        color = containerColor,
        tonalElevation = 0.dp,
        shadowElevation = 6.dp,
        modifier = Modifier.size(56.dp),
    ) {
        Box(contentAlignment = Alignment.Center) {
            if (isStarting) {
                CircularProgressIndicator(
                    modifier = Modifier.size(22.dp),
                    strokeWidth = 2.2.dp,
                    color = contentColor,
                )
            } else {
                Icon(
                    imageVector = Icons.Outlined.PowerSettingsNew,
                    contentDescription = when {
                        isFaulted -> "重置连接"
                        isRunning -> "断开隧道"
                        else -> "开启隧道"
                    },
                    tint = contentColor,
                    modifier = Modifier.size(24.dp),
                )
            }
        }
    }
}

@Composable
private fun FloatingPillNavigationBar(
    selected: TideChannel,
    onSelect: (TideChannel) -> Unit,
    modifier: Modifier = Modifier,
) {
    val cs = MaterialTheme.colorScheme
    Surface(
        modifier = modifier
            .fillMaxWidth()
            .height(64.dp),
        shape = TideRadii.Pill,
        color = cs.surfaceContainer,
        border = TideBorders.float(),
        tonalElevation = 0.dp,
        shadowElevation = 8.dp,
    ) {
        Row(
            modifier = Modifier
                .fillMaxSize()
                .padding(horizontal = 8.dp),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.SpaceEvenly,
        ) {
            TideChannel.entries.forEach { item ->
                val isSelected = item == selected
                val indicatorBg by animateColorAsState(
                    targetValue = if (isSelected) cs.primaryContainer else Color.Transparent,
                    animationSpec = tween(
                        durationMillis = TideMotion.MicroDurationMs,
                        easing = TideMotion.EmphasizedDecelerate,
                    ),
                    label = "navPillIndicator",
                )
                val iconTint by animateColorAsState(
                    targetValue = if (isSelected) cs.onPrimaryContainer else cs.onSurfaceVariant,
                    animationSpec = tween(
                        durationMillis = TideMotion.MicroDurationMs,
                        easing = TideMotion.EmphasizedDecelerate,
                    ),
                    label = "navIconTint",
                )
                val labelColor by animateColorAsState(
                    targetValue = if (isSelected) cs.onSurface else cs.onSurfaceVariant,
                    animationSpec = tween(
                        durationMillis = TideMotion.MicroDurationMs,
                        easing = TideMotion.EmphasizedDecelerate,
                    ),
                    label = "navLabelColor",
                )

                Column(
                    modifier = Modifier
                        .weight(1f)
                        .fillMaxHeight()
                        .defaultMinSize(minWidth = 48.dp, minHeight = 48.dp)
                        .selectable(
                            selected = isSelected,
                            role = Role.Tab,
                            interactionSource = remember { MutableInteractionSource() },
                            indication = null,
                        ) { onSelect(item) },
                    horizontalAlignment = Alignment.CenterHorizontally,
                    verticalArrangement = Arrangement.Center,
                ) {
                    Box(
                        modifier = Modifier
                            .width(46.dp)
                            .height(28.dp)
                            .clip(TideRadii.Pill)
                            .background(indicatorBg),
                        contentAlignment = Alignment.Center,
                    ) {
                        Icon(
                            imageVector = channelIcon(item, selected = isSelected),
                            contentDescription = item.shortLabel,
                            tint = iconTint,
                            modifier = Modifier.size(20.dp),
                        )
                    }
                    Spacer(Modifier.height(2.dp))
                    Text(
                        text = item.shortLabel,
                        style = TideText.NavLabel.copy(
                            color = labelColor,
                            fontWeight = if (isSelected) FontWeight.SemiBold else FontWeight.Medium,
                        ),
                        maxLines = 1,
                    )
                }
            }
        }
    }
}

@Composable
private fun TideToastBar(toast: UiToast) {
    val cs = MaterialTheme.colorScheme
    val dotColor = if (toast.isError) cs.error else cs.primary

    Surface(
        modifier = Modifier.fillMaxWidth(),
        shape = TideRadii.Card,
        color = cs.surfaceContainer,
        border = TideBorders.float(),
        tonalElevation = 0.dp,
        shadowElevation = 6.dp,
    ) {
        Row(
            modifier = Modifier.padding(horizontal = 16.dp, vertical = 12.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            TideSignalDot(color = dotColor, size = 7.dp)
            Spacer(Modifier.width(10.dp))
            Text(
                text = toast.message,
                style = TideText.BodyMedium.copy(color = cs.onSurface),
            )
        }
    }
}

@Composable
private fun TideColophonDialog(
    snapshot: TideSnapshot,
    onCopy: (label: String) -> Unit,
    onDismiss: () -> Unit,
) {
    val cs = MaterialTheme.colorScheme
    val context = LocalContext.current
    fun copyText(label: String, value: String) {
        val cm = context.getSystemService(Context.CLIPBOARD_SERVICE) as? ClipboardManager
        cm?.setPrimaryClip(ClipData.newPlainText("tide07-$label", value))
        onCopy(label)
    }

    Dialog(onDismissRequest = onDismiss) {
        Surface(
            modifier = Modifier.fillMaxWidth().navigationBarsPadding().imePadding(),
            shape = TideRadii.Modal,
            color = cs.surfaceContainer,
            tonalElevation = 0.dp,
        ) {
            Column(
                modifier = Modifier
                    .fillMaxWidth()
                    .padding(20.dp),
                verticalArrangement = Arrangement.spacedBy(12.dp),
            ) {
                Row(
                    modifier = Modifier.fillMaxWidth(),
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.SpaceBetween,
                ) {
                    Text(
                        text = "TIDE / 07 · COLOPHON",
                        style = TideText.Eyebrow.copy(color = cs.primary),
                    )
                    IconButton(
                        onClick = onDismiss,
                        modifier = Modifier.size(48.dp),
                    ) {
                        Icon(
                            imageVector = Icons.Outlined.Close,
                            contentDescription = "关闭",
                            tint = cs.onSurfaceVariant,
                            modifier = Modifier.size(18.dp),
                        )
                    }
                }

                Column(
                    modifier = Modifier.weight(1f, fill = false).verticalScroll(rememberScrollState()),
                    verticalArrangement = Arrangement.spacedBy(12.dp),
                ) {
                    Column(verticalArrangement = Arrangement.spacedBy(6.dp)) {
                        Row(
                            verticalAlignment = Alignment.CenterVertically,
                            horizontalArrangement = Arrangement.spacedBy(8.dp),
                        ) {
                            Text(text = "Tide07", style = TideText.HeadlineSmall.copy(color = cs.onSurface))
                            ColophonBadge("v${snapshot.appVersion}")
                            ColophonBadge("GPL-3.0")
                        }
                        Text(
                            text = "Minimalist Portable Concord Proxy Client",
                            style = TideText.LabelMedium.copy(color = cs.onSurfaceVariant),
                        )
                        Text(
                            text = "KrayZerld & Geminyan & Whispyrm",
                            style = TideText.MonoMetric.copy(color = cs.onSurfaceVariant),
                        )
                    }

                    Surface(
                        shape = TideRadii.Control,
                        color = cs.surfaceContainerLow,
                        tonalElevation = 0.dp,
                    ) {
                        Column(
                            modifier = Modifier
                                .fillMaxWidth()
                                .padding(horizontal = 12.dp, vertical = 10.dp),
                            verticalArrangement = Arrangement.spacedBy(4.dp),
                        ) {
                            val sdk = snapshot.sdkInt.takeIf { it > 0 } ?: Build.VERSION.SDK_INT
                            Text(
                                text = "ANDROID SDK $sdk · :vpn · ARM64-V8A",
                                style = TideText.MonoCaption,
                            )
                            Text(
                                text = "CORE: tide07-core (Rust) + Concord",
                                style = TideText.MonoCaption,
                            )
                        }
                    }
                }

                Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                    ColophonCopyRow(
                        label = "HOMEPAGE",
                        value = "krayzerld.github.io",
                        onClick = { copyText("HOMEPAGE", "https://krayzerld.github.io/") },
                    )
                    ColophonCopyRow(
                        label = "EMAIL",
                        value = "Kray7erld@gmail.com",
                        onClick = { copyText("EMAIL", "Kray7erld@gmail.com") },
                    )
                }
            }
        }
    }
}

@Composable
private fun ColophonBadge(text: String) {
    val cs = MaterialTheme.colorScheme
    Surface(
        shape = TideRadii.Control,
        color = cs.surfaceContainerHigh,
        tonalElevation = 0.dp,
    ) {
        Text(
            text = text,
            style = TideText.MonoCaption.copy(color = cs.onSurfaceVariant),
            modifier = Modifier.padding(horizontal = 8.dp, vertical = 3.dp),
        )
    }
}

@Composable
private fun ColophonCopyRow(
    label: String,
    value: String,
    onClick: () -> Unit,
) {
    val cs = MaterialTheme.colorScheme
    Surface(
        shape = TideRadii.Control,
        color = cs.surfaceContainerLow,
        tonalElevation = 0.dp,
        onClick = onClick,
    ) {
        Row(
            modifier = Modifier
                .fillMaxWidth()
                .defaultMinSize(minHeight = 48.dp)
                .padding(horizontal = 12.dp, vertical = 10.dp),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.SpaceBetween,
        ) {
            Column(
                modifier = Modifier.weight(1f),
                verticalArrangement = Arrangement.spacedBy(2.dp),
            ) {
                Text(text = label, style = TideText.Eyebrow)
                Text(
                    text = value,
                    style = TideText.MonoMetric.copy(color = cs.onSurface),
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
            }
            Spacer(Modifier.width(8.dp))
            Icon(
                imageVector = Icons.Outlined.ContentCopy,
                contentDescription = "复制",
                tint = cs.onSurfaceVariant,
                modifier = Modifier.size(16.dp),
            )
        }
    }
}

private fun channelIcon(channel: TideChannel, selected: Boolean): ImageVector = when (channel) {
    TideChannel.CONSOLE -> if (selected) Icons.Filled.PowerSettingsNew else Icons.Outlined.PowerSettingsNew
    TideChannel.PROXIES -> if (selected) Icons.Filled.Dns else Icons.Outlined.Dns
    TideChannel.PROFILES -> if (selected) Icons.Filled.Link else Icons.Outlined.Link
    TideChannel.CONNECTIONS -> if (selected) Icons.AutoMirrored.Filled.ReceiptLong else Icons.AutoMirrored.Outlined.ReceiptLong
    TideChannel.CONFIGS -> if (selected) Icons.Filled.Tune else Icons.Outlined.Tune
}
