package com.kray7erld.tide07.ui.shell

import android.content.ClipData
import android.content.ClipboardManager
import android.content.Context
import android.os.Build
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.core.tween
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.animation.slideInVertically
import androidx.compose.animation.slideOutVertically
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.navigationBars
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBars
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.outlined.Close
import androidx.compose.material.icons.outlined.Dns
import androidx.compose.material.icons.outlined.Link
import androidx.compose.material.icons.outlined.PowerSettingsNew
import androidx.compose.material.icons.outlined.ReceiptLong
import androidx.compose.material.icons.outlined.Tune
import androidx.compose.material3.Icon
import androidx.compose.material3.Scaffold
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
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
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.platform.LocalContext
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
import com.kray7erld.tide07.ui.theme.TideColors
import com.kray7erld.tide07.ui.theme.TideHairline
import com.kray7erld.tide07.ui.theme.TideRadii
import com.kray7erld.tide07.ui.theme.TideSignalDot
import com.kray7erld.tide07.ui.theme.TideText
import kotlinx.coroutines.delay

@Composable
fun TideAppShell(
    viewModel: TideViewModel,
    onRequestStartVpn: () -> Unit,
    onRequestScanQr: ((String) -> Unit) -> Unit = {},
) {
    val channel by viewModel.channel.collectAsStateWithLifecycle()
    val snapshot by viewModel.snapshot.collectAsStateWithLifecycle()
    var activeToast by remember { mutableStateOf<UiToast?>(null) }
    var colophonOpen by remember { mutableStateOf(false) }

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

    Scaffold(
        containerColor = TideColors.Bg,
        contentColor = TideColors.Ink,
        topBar = {
            TideMasthead(
                snapshot = snapshot,
                colophonOpen = colophonOpen,
                onBrandClick = { colophonOpen = true },
            )
        },
        bottomBar = {
            TideBottomNavigation(
                selected = channel,
                onSelect = viewModel::selectChannel,
            )
        },
    ) { innerPadding ->
        Box(
            modifier = Modifier
                .fillMaxSize()
                .padding(innerPadding),
        ) {
            when (channel) {
                TideChannel.CONSOLE -> ConsoleChannel(
                    viewModel = viewModel,
                    onRequestStartVpn = onRequestStartVpn,
                )
                TideChannel.PROXIES -> ProxiesChannel(viewModel = viewModel)
                TideChannel.PROFILES -> ProfilesChannel(
                    viewModel = viewModel,
                    onRequestScanQr = onRequestScanQr,
                )
                TideChannel.CONNECTIONS -> ConnectionsChannel(viewModel = viewModel)
                TideChannel.CONFIGS -> ConfigsChannel(viewModel = viewModel)
            }

            AnimatedVisibility(
                visible = activeToast != null,
                enter = fadeIn(tween(180)) + slideInVertically(tween(200)) { it / 3 },
                exit = fadeOut(tween(140)) + slideOutVertically(tween(160)) { it / 3 },
                modifier = Modifier
                    .align(Alignment.BottomCenter)
                    .padding(horizontal = 16.dp, vertical = 12.dp),
            ) {
                activeToast?.let { toast ->
                    TideToastBar(toast = toast)
                }
            }
        }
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
private fun TideMasthead(
    snapshot: TideSnapshot,
    colophonOpen: Boolean,
    onBrandClick: () -> Unit,
) {
    val dotColor = phaseDotColor(snapshot.phase, snapshot.connectedToService)
    val isPulsing = snapshot.connectedToService &&
        (snapshot.phase == CorePhase.RUNNING || snapshot.phase.isBusy)
    val isHollow = !snapshot.connectedToService ||
        snapshot.phase == CorePhase.CORE_READY ||
        snapshot.phase == CorePhase.UNINITIALIZED

    Column(
        modifier = Modifier
            .fillMaxWidth()
            .background(TideColors.Bg)
            .windowInsetsPadding(WindowInsets.statusBars),
    ) {
        Row(
            modifier = Modifier
                .fillMaxWidth()
                .height(48.dp)
                .padding(horizontal = 16.dp),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.SpaceBetween,
        ) {
            // Left: Brand Lockup (click -> Colophon)
            Row(
                modifier = Modifier
                    .fillMaxHeight()
                    .clickable(onClick = onBrandClick)
                    .drawBehind {
                        if (colophonOpen) {
                            val strokePx = 1.5.dp.toPx()
                            drawLine(
                                color = TideColors.BrandSignal,
                                start = Offset(0f, size.height - strokePx / 2f),
                                end = Offset(size.width, size.height - strokePx / 2f),
                                strokeWidth = strokePx,
                            )
                        }
                    }
                    .padding(end = 8.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                Text(text = "TIDE", style = TideText.Masthead)
                Text(
                    text = " / ",
                    style = TideText.Masthead.copy(color = TideColors.InkMuted),
                )
                Text(
                    text = "07",
                    style = TideText.Masthead.copy(color = TideColors.BrandSignal),
                )
            }

            // Right: Restrained Frameless Status Signal
            Row(
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(7.dp),
            ) {
                TideSignalDot(
                    color = dotColor,
                    size = 6.dp,
                    hollow = isHollow,
                    pulsing = isPulsing,
                )
                Text(
                    text = if (snapshot.connectedToService) snapshot.phase.display else "BINDING",
                    style = TideText.Eyebrow.copy(
                        color = when {
                            !snapshot.connectedToService -> TideColors.InkMuted
                            snapshot.phase == CorePhase.RUNNING -> TideColors.InkSecondary
                            snapshot.phase == CorePhase.FAULTED -> TideColors.Danger
                            snapshot.phase == CorePhase.STANDBY -> TideColors.Success
                            else -> TideColors.InkMuted
                        },
                    ),
                )
            }
        }
        TideHairline()
    }
}

@Composable
private fun TideBottomNavigation(
    selected: TideChannel,
    onSelect: (TideChannel) -> Unit,
) {
    Column(
        modifier = Modifier
            .fillMaxWidth()
            .background(TideColors.Darkroom)
            .windowInsetsPadding(WindowInsets.navigationBars),
    ) {
        TideHairline()
        Row(
            modifier = Modifier
                .fillMaxWidth()
                .height(58.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            TideChannel.entries.forEach { item ->
                val isSelected = item == selected
                val tint = if (isSelected) TideColors.Ink else TideColors.InkMuted
                Column(
                    modifier = Modifier
                        .weight(1f)
                        .fillMaxHeight()
                        .clickable { onSelect(item) }
                        .drawBehind {
                            if (isSelected) {
                                val strokePx = 1.5.dp.toPx()
                                drawLine(
                                    color = TideColors.BrandSignal,
                                    start = Offset(size.width * 0.2f, strokePx / 2f),
                                    end = Offset(size.width * 0.8f, strokePx / 2f),
                                    strokeWidth = strokePx,
                                )
                            }
                        },
                    horizontalAlignment = Alignment.CenterHorizontally,
                    verticalArrangement = Arrangement.Center,
                ) {
                    Icon(
                        imageVector = channelIcon(item),
                        contentDescription = item.label,
                        tint = tint,
                        modifier = Modifier.size(18.dp),
                    )
                    Spacer(Modifier.height(4.dp))
                    Row(
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.spacedBy(3.dp),
                    ) {
                        Text(
                            text = item.code,
                            style = TideText.Caption.copy(
                                color = if (isSelected) TideColors.Accent else TideColors.InkMuted,
                            ),
                            maxLines = 1,
                        )
                        Text(
                            text = item.shortLabel,
                            style = TideText.Caption.copy(
                                fontWeight = if (isSelected) FontWeight.Medium else FontWeight.Normal,
                                color = if (isSelected) TideColors.Ink else TideColors.InkMuted,
                            ),
                            maxLines = 1,
                        )
                    }
                }
            }
        }
    }
}

@Composable
private fun TideToastBar(toast: UiToast) {
    val border = if (toast.isError) TideColors.Danger.copy(alpha = 0.55f) else TideColors.RuleStrong
    val dot = if (toast.isError) TideColors.Danger else TideColors.BrandSignal
    Row(
        modifier = Modifier
            .fillMaxWidth()
            .clip(TideRadii.Card)
            .background(TideColors.FloatBg)
            .border(1.dp, border, TideRadii.Card)
            .padding(horizontal = 14.dp, vertical = 11.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        TideSignalDot(color = dot, size = 6.dp)
        Spacer(Modifier.width(10.dp))
        Text(
            text = toast.message,
            style = TideText.Body.copy(
                color = if (toast.isError) TideColors.DangerInk else TideColors.Ink,
            ),
        )
    }
}

@Composable
private fun TideColophonDialog(
    snapshot: TideSnapshot,
    onCopy: (label: String) -> Unit,
    onDismiss: () -> Unit,
) {
    val context = LocalContext.current
    fun copyText(label: String, value: String) {
        val cm = context.getSystemService(Context.CLIPBOARD_SERVICE) as? ClipboardManager
        cm?.setPrimaryClip(ClipData.newPlainText("tide07-$label", value))
        onCopy(label)
    }

    Dialog(onDismissRequest = onDismiss) {
        Column(
            modifier = Modifier
                .fillMaxWidth()
                .clip(TideRadii.Modal)
                .background(TideColors.Bg)
                .border(1.dp, TideColors.RuleStrong, TideRadii.Modal),
        ) {
            // Header
            Row(
                modifier = Modifier
                    .fillMaxWidth()
                    .padding(horizontal = 16.dp, vertical = 12.dp),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.SpaceBetween,
            ) {
                Text(
                    text = "TIDE / 07 · ABOUT · COLOPHON",
                    style = TideText.Eyebrow,
                )
                Box(
                    modifier = Modifier
                        .size(28.dp)
                        .clip(TideRadii.Control)
                        .clickable(onClick = onDismiss),
                    contentAlignment = Alignment.Center,
                ) {
                    Icon(
                        imageVector = Icons.Outlined.Close,
                        contentDescription = "Close",
                        tint = TideColors.InkSecondary,
                        modifier = Modifier.size(16.dp),
                    )
                }
            }
            TideHairline()

            // Identity Body
            Column(
                modifier = Modifier
                    .fillMaxWidth()
                    .padding(horizontal = 16.dp, vertical = 18.dp),
                verticalArrangement = Arrangement.spacedBy(10.dp),
            ) {
                Row(
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(8.dp),
                ) {
                    Text(text = "Tide07", style = TideText.PageTitle)
                    ColophonBadge("v${snapshot.appVersion}")
                    ColophonBadge("GPL-3.0")
                }
                Text(
                    text = "Minimalist Portable Concord Proxy Client",
                    style = TideText.BodyMuted,
                )
                Text(
                    text = "KrayZerld & Geminyan & Whispyrm",
                    style = TideText.Mono.copy(color = TideColors.InkSecondary),
                )

                Spacer(Modifier.height(4.dp))
                TideHairline()
                Spacer(Modifier.height(2.dp))

                val sdk = snapshot.sdkInt.takeIf { it > 0 } ?: Build.VERSION.SDK_INT
                Text(
                    text = "ANDROID SDK $sdk · DUAL-PROCESS (:vpn) · ARM64-V8A",
                    style = TideText.Caption,
                )
                Text(
                    text = "CORE: tide07-core (Rust) + Concord C ABI",
                    style = TideText.Caption,
                )
            }

            TideHairline()

            // 2-Column Copy Strip
            Row(modifier = Modifier.fillMaxWidth()) {
                ColophonCopyCell(
                    label = "HOMEPAGE",
                    value = "krayzerld.github.io",
                    onClick = { copyText("HOMEPAGE", "https://krayzerld.github.io/") },
                    modifier = Modifier.weight(1f),
                )
                Box(
                    modifier = Modifier
                        .width(1.dp)
                        .height(54.dp)
                        .background(TideColors.Rule),
                )
                ColophonCopyCell(
                    label = "EMAIL",
                    value = "Kray7erld@gmail.com",
                    onClick = { copyText("EMAIL", "Kray7erld@gmail.com") },
                    modifier = Modifier.weight(1f),
                )
            }
        }
    }
}

@Composable
private fun ColophonBadge(text: String) {
    Box(
        modifier = Modifier
            .clip(TideRadii.Control)
            .background(TideColors.Surface)
            .border(1.dp, TideColors.Rule, TideRadii.Control)
            .padding(horizontal = 6.dp, vertical = 2.dp),
    ) {
        Text(text = text, style = TideText.Caption.copy(color = TideColors.InkSecondary))
    }
}

@Composable
private fun ColophonCopyCell(
    label: String,
    value: String,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
) {
    Column(
        modifier = modifier
            .clickable(onClick = onClick)
            .padding(horizontal = 14.dp, vertical = 10.dp),
        verticalArrangement = Arrangement.spacedBy(2.dp),
    ) {
        Text(text = label, style = TideText.Eyebrow)
        Text(
            text = value,
            style = TideText.Caption.copy(color = TideColors.Ink),
            maxLines = 1,
            overflow = TextOverflow.Ellipsis,
        )
    }
}

private fun channelIcon(channel: TideChannel): ImageVector = when (channel) {
    TideChannel.CONSOLE -> Icons.Outlined.PowerSettingsNew
    TideChannel.PROXIES -> Icons.Outlined.Dns
    TideChannel.PROFILES -> Icons.Outlined.Link
    TideChannel.CONNECTIONS -> Icons.Outlined.ReceiptLong
    TideChannel.CONFIGS -> Icons.Outlined.Tune
}

fun phaseDotColor(phase: CorePhase, connected: Boolean): Color = when {
    !connected -> TideColors.InkMuted
    phase == CorePhase.RUNNING -> TideColors.BrandSignal
    phase == CorePhase.STANDBY -> TideColors.Success
    phase == CorePhase.STARTING || phase == CorePhase.STOPPING -> TideColors.Warning
    phase == CorePhase.FAULTED -> TideColors.Danger
    else -> TideColors.InkMuted
}
