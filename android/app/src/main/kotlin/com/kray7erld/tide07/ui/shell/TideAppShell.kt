package com.kray7erld.tide07.ui.shell

import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.navigationBars
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBars
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.material.icons.Icons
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
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.unit.dp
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
import com.kray7erld.tide07.ui.theme.TideStatusBadge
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
                onModeBadgeClick = { viewModel.selectChannel(TideChannel.CONSOLE) },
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
                enter = fadeIn(),
                exit = fadeOut(),
                modifier = Modifier
                    .align(Alignment.BottomCenter)
                    .padding(horizontal = 14.dp, vertical = 12.dp),
            ) {
                activeToast?.let { toast ->
                    TideToastBar(toast = toast)
                }
            }
        }
    }
}

@Composable
private fun TideMasthead(
    snapshot: TideSnapshot,
    onModeBadgeClick: () -> Unit,
) {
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
                .padding(horizontal = 14.dp),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.SpaceBetween,
        ) {
            Row(verticalAlignment = Alignment.CenterVertically) {
                Text(text = "TIDE", style = TideText.Masthead)
                Text(
                    text = " / ",
                    style = TideText.Masthead.copy(color = TideColors.InkMuted),
                )
                Text(
                    text = "07",
                    style = TideText.Masthead.copy(color = TideColors.Accent),
                )
            }

            Row(
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(8.dp),
            ) {
                val dotColor = phaseDotColor(snapshot.phase, snapshot.connectedToService)
                TideStatusBadge(
                    label = if (snapshot.connectedToService) snapshot.phase.display else "BINDING",
                    dotColor = dotColor,
                    textColor = if (snapshot.phase == CorePhase.RUNNING) TideColors.Accent else TideColors.InkSecondary,
                )
                Box(
                    modifier = Modifier
                        .clip(TideRadii.Control)
                        .background(TideColors.SurfaceAlt)
                        .border(1.dp, TideColors.Rule, TideRadii.Control)
                        .clickable(onClick = onModeBadgeClick)
                        .padding(horizontal = 8.dp, vertical = 4.dp),
                ) {
                    Text(
                        text = snapshot.settings.proxyMode.label,
                        style = TideText.Caption.copy(color = TideColors.Ink),
                    )
                }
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
                .height(58.dp)
                .padding(horizontal = 4.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            TideChannel.entries.forEach { item ->
                val isSelected = item == selected
                val tint = if (isSelected) TideColors.Accent else TideColors.InkMuted
                Column(
                    modifier = Modifier
                        .weight(1f)
                        .clip(TideRadii.Control)
                        .clickable { onSelect(item) }
                        .padding(vertical = 6.dp),
                    horizontalAlignment = Alignment.CenterHorizontally,
                    verticalArrangement = Arrangement.Center,
                ) {
                    Icon(
                        imageVector = channelIcon(item),
                        contentDescription = item.label,
                        tint = tint,
                        modifier = Modifier.size(19.dp),
                    )
                    Spacer(Modifier.height(3.dp))
                    Text(
                        text = "${item.code} ${item.shortLabel}",
                        style = TideText.Caption.copy(
                            color = if (isSelected) TideColors.Ink else TideColors.InkMuted,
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
    val border = if (toast.isError) TideColors.Danger.copy(alpha = 0.55f) else TideColors.AccentBorder
    val dot = if (toast.isError) TideColors.Danger else TideColors.Accent
    Row(
        modifier = Modifier
            .fillMaxWidth()
            .clip(TideRadii.Modal)
            .background(TideColors.FloatBg)
            .border(1.dp, border, TideRadii.Modal)
            .padding(horizontal = 12.dp, vertical = 10.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Box(
            modifier = Modifier
                .size(6.dp)
                .clip(CircleShape)
                .background(dot),
        )
        Spacer(Modifier.width(8.dp))
        Text(
            text = toast.message,
            style = TideText.Body.copy(color = if (toast.isError) TideColors.DangerInk else TideColors.Ink),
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
    phase == CorePhase.RUNNING -> TideColors.Accent
    phase == CorePhase.STANDBY -> TideColors.Success
    phase == CorePhase.STARTING || phase == CorePhase.STOPPING -> TideColors.Warning
    phase == CorePhase.FAULTED -> TideColors.Danger
    else -> TideColors.InkSecondary
}
