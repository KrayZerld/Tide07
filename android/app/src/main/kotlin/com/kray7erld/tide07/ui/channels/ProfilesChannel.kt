package com.kray7erld.tide07.ui.channels

import android.content.ClipboardManager
import android.content.Context
import androidx.compose.foundation.background
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.navigationBars
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.outlined.Add
import androidx.compose.material.icons.outlined.ContentPaste
import androidx.compose.material.icons.outlined.MoreHoriz
import androidx.compose.material.icons.outlined.QrCodeScanner
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.FilledTonalButton
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.window.Dialog
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import com.kray7erld.tide07.ui.components.M3FilterChip
import com.kray7erld.tide07.ui.components.M3SearchField
import com.kray7erld.tide07.ui.components.TidePullRefreshBox
import com.kray7erld.tide07.ui.model.ProfileSummary
import com.kray7erld.tide07.ui.model.SubscriptionUserInfo
import com.kray7erld.tide07.ui.model.TideFormat
import com.kray7erld.tide07.ui.shell.FloatingNavClearance
import com.kray7erld.tide07.ui.state.TideViewModel
import com.kray7erld.tide07.ui.theme.TideEmptyState
import com.kray7erld.tide07.ui.theme.TideRadii
import com.kray7erld.tide07.ui.theme.TideSignalDot
import com.kray7erld.tide07.ui.theme.TideText
import com.kray7erld.tide07.ui.theme.TideTheme
import kotlin.math.ceil

@Composable
fun ProfilesChannel(
    viewModel: TideViewModel,
    onRequestScanQr: ((String) -> Unit) -> Unit,
    onScrollStateChanged: (Boolean) -> Unit = {},
) {
    val cs = MaterialTheme.colorScheme
    val snapshot by viewModel.snapshot.collectAsStateWithLifecycle()
    val importing by viewModel.importingProfile.collectAsStateWithLifecycle()
    val profileActions by viewModel.profileActions.collectAsStateWithLifecycle()
    val queuedRefreshes by viewModel.queuedProfileRefreshes.collectAsStateWithLifecycle()
    val context = LocalContext.current

    var showImportDialog by remember { mutableStateOf(false) }
    var urlInput by remember { mutableStateOf("") }
    var nameInput by remember { mutableStateOf("") }
    var pendingDelete by remember { mutableStateOf<ProfileSummary?>(null) }

    val listState = rememberLazyListState()
    val isScrolled by remember {
        derivedStateOf { listState.firstVisibleItemIndex > 0 || listState.firstVisibleItemScrollOffset > 0 }
    }
    LaunchedEffect(isScrolled, snapshot.profiles.isEmpty()) {
        onScrollStateChanged(snapshot.profiles.isNotEmpty() && isScrolled)
    }

    Column(
        modifier = Modifier
            .fillMaxSize()
            .background(cs.surface),
    ) {
        // Toolbar: Pool Mode Chip + QR / Add Actions (48dp touch targets)
        Row(
            modifier = Modifier
                .fillMaxWidth()
                .padding(start = 16.dp, end = 8.dp, top = 4.dp, bottom = 4.dp),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.SpaceBetween,
        ) {
            M3FilterChip(
                label = if (snapshot.poolMode) "聚合模式 · 开" else "单订阅模式",
                selected = snapshot.poolMode,
                onClick = {
                    if (snapshot.profiles.isNotEmpty()) {
                        viewModel.setPoolMode(!snapshot.poolMode)
                    }
                },
            )

            Row(verticalAlignment = Alignment.CenterVertically) {
                IconButton(
                    onClick = {
                        onRequestScanQr { scanned ->
                            urlInput = scanned.take(4096)
                            showImportDialog = true
                        }
                    },
                    modifier = Modifier.size(48.dp),
                ) {
                    Icon(
                        imageVector = Icons.Outlined.QrCodeScanner,
                        contentDescription = "扫码导入",
                        tint = cs.onSurfaceVariant,
                        modifier = Modifier.size(21.dp),
                    )
                }
                IconButton(
                    onClick = { showImportDialog = true },
                    modifier = Modifier.size(48.dp),
                ) {
                    Icon(
                        imageVector = Icons.Outlined.Add,
                        contentDescription = "添加订阅",
                        tint = cs.primary,
                        modifier = Modifier.size(23.dp),
                    )
                }
            }
        }

        if (snapshot.profiles.isEmpty()) {
            Box(
                modifier = Modifier
                    .fillMaxSize()
                    .windowInsetsPadding(WindowInsets.navigationBars)
                    .padding(horizontal = 24.dp)
                    .padding(bottom = FloatingNavClearance),
                contentAlignment = Alignment.Center,
            ) {
                Column(
                    horizontalAlignment = Alignment.CenterHorizontally,
                    verticalArrangement = Arrangement.spacedBy(12.dp),
                ) {
                    TideEmptyState(
                        title = "暂无订阅",
                        subtitle = "点击右上角 + 或扫码添加订阅",
                    )
                    Row(horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                        FilledTonalButton(
                            onClick = { showImportDialog = true },
                            shape = TideRadii.Pill,
                            colors = ButtonDefaults.filledTonalButtonColors(
                                containerColor = cs.primaryContainer,
                                contentColor = cs.onPrimaryContainer,
                            ),
                        ) {
                            Text(
                                text = "导入链接",
                                style = TideText.LabelMedium.copy(color = cs.onPrimaryContainer),
                            )
                        }
                        FilledTonalButton(
                            onClick = {
                                onRequestScanQr { scanned ->
                                    urlInput = scanned.take(4096)
                                    showImportDialog = true
                                }
                            },
                            shape = TideRadii.Pill,
                            colors = ButtonDefaults.filledTonalButtonColors(
                                containerColor = cs.surfaceContainerHigh,
                                contentColor = cs.onSurface,
                            ),
                        ) {
                            Text(
                                text = "扫码导入",
                                style = TideText.LabelMedium.copy(color = cs.onSurface),
                            )
                        }
                    }
                }
            }
        } else {
            TidePullRefreshBox(
                onRefresh = { viewModel.refreshAllSubscriptions() },
                enabled = snapshot.profiles.any { it.hasUrl },
                modifier = Modifier
                    .weight(1f)
                    .fillMaxWidth(),
            ) {
                LazyColumn(
                    state = listState,
                    modifier = Modifier
                        .fillMaxSize()
                        .windowInsetsPadding(WindowInsets.navigationBars),
                    contentPadding = PaddingValues(
                        start = 16.dp,
                        end = 16.dp,
                        top = 8.dp,
                        bottom = FloatingNavClearance + 16.dp,
                    ),
                    verticalArrangement = Arrangement.spacedBy(12.dp),
                ) {
                    items(snapshot.profiles, key = { it.id }) { profile ->
                        val isActive = profile.id == snapshot.activeProfileId
                        val action = profileActions[profile.id]
                        val queued = profile.id in queuedRefreshes
                        ProfileTonalCard(
                            profile = profile,
                            isActive = isActive,
                            poolMode = snapshot.poolMode,
                            refreshing = action == "refreshSubscription",
                            queued = queued,
                            busy = action != null || queued,
                            onTogglePrimary = {
                                if (snapshot.poolMode) {
                                    viewModel.setProfilePoolEnabled(profile.id, !profile.poolEnabled)
                                } else if (!isActive) {
                                    viewModel.selectProfile(profile.id)
                                }
                            },
                            onRefresh = { viewModel.refreshSubscription(profile.id) },
                            onDelete = { pendingDelete = profile },
                        )
                    }
                }
            }
        }
    }

    if (showImportDialog) {
        ImportSubscriptionDialog(
            url = urlInput,
            name = nameInput,
            importing = importing,
            onUrlChange = { urlInput = it },
            onNameChange = { nameInput = it },
            onPasteClipboard = {
                val cm = context.getSystemService(Context.CLIPBOARD_SERVICE) as? ClipboardManager
                val clip = cm?.primaryClip?.getItemAt(0)?.coerceToText(context)?.toString()?.trim()?.take(4096).orEmpty()
                if (clip.isNotBlank()) {
                    urlInput = clip
                } else {
                    viewModel.toast("剪贴板为空", isError = true)
                }
            },
            onScanQr = {
                onRequestScanQr { scanned -> urlInput = scanned.take(4096) }
            },
            onDismiss = {
                urlInput = ""
                nameInput = ""
                showImportDialog = false
            },
            onConfirm = {
                viewModel.importSubscription(urlInput, nameInput) { ok ->
                    if (ok) {
                        urlInput = ""
                        nameInput = ""
                        showImportDialog = false
                    }
                }
            },
        )
    }

    pendingDelete?.let { target ->
        Dialog(onDismissRequest = { pendingDelete = null }) {
            Surface(
                modifier = Modifier.fillMaxWidth(),
                shape = TideRadii.Modal,
                color = cs.surfaceContainer,
                tonalElevation = 0.dp,
            ) {
                Column(
                    modifier = Modifier.padding(20.dp),
                    verticalArrangement = Arrangement.spacedBy(16.dp),
                ) {
                    Text(
                        text = "删除订阅",
                        style = TideText.TitleMedium.copy(color = cs.onSurface),
                    )
                    Text(
                        text = "确认删除「${target.name}」？",
                        style = TideText.BodyMedium.copy(color = cs.onSurfaceVariant),
                    )
                    Row(
                        modifier = Modifier.fillMaxWidth(),
                        horizontalArrangement = Arrangement.spacedBy(8.dp, Alignment.End),
                    ) {
                        TextButton(onClick = { pendingDelete = null }) {
                            Text(text = "取消", style = TideText.LabelMedium.copy(color = cs.onSurfaceVariant))
                        }
                        FilledTonalButton(
                            onClick = {
                                viewModel.deleteSubscription(target.id)
                                pendingDelete = null
                            },
                            shape = TideRadii.Pill,
                            colors = ButtonDefaults.filledTonalButtonColors(
                                containerColor = cs.errorContainer,
                                contentColor = cs.error,
                            ),
                        ) {
                            Text(text = "删除", style = TideText.LabelMedium.copy(color = cs.error))
                        }
                    }
                }
            }
        }
    }
}

@Composable
private fun ProfileTonalCard(
    profile: ProfileSummary,
    isActive: Boolean,
    poolMode: Boolean,
    refreshing: Boolean,
    queued: Boolean,
    busy: Boolean,
    onTogglePrimary: () -> Unit,
    onRefresh: () -> Unit,
    onDelete: () -> Unit,
) {
    val cs = MaterialTheme.colorScheme
    val highlighted = if (poolMode) profile.poolEnabled else isActive
    var menuOpen by remember { mutableStateOf(false) }

    Surface(
        onClick = onTogglePrimary,
        enabled = !busy,
        modifier = Modifier.fillMaxWidth(),
        shape = TideRadii.Card,
        color = if (highlighted) cs.surfaceContainer else cs.surfaceContainerLow,
        tonalElevation = 0.dp,
    ) {
        Column(modifier = Modifier.fillMaxWidth()) {
            if (refreshing) {
                LinearProgressIndicator(
                    modifier = Modifier
                        .fillMaxWidth()
                        .height(2.dp),
                    color = cs.primary,
                    trackColor = cs.surfaceContainerHigh,
                )
            }
            Column(
                modifier = Modifier
                    .fillMaxWidth()
                    .padding(start = 16.dp, end = 8.dp, top = if (refreshing) 10.dp else 12.dp, bottom = 16.dp),
                verticalArrangement = Arrangement.spacedBy(10.dp),
            ) {
                Row(
                    modifier = Modifier.fillMaxWidth(),
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.SpaceBetween,
                ) {
                    Row(
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.spacedBy(10.dp),
                        modifier = Modifier.weight(1f),
                    ) {
                        TideSignalDot(
                            color = if (highlighted) cs.primary else cs.onSurfaceVariant,
                            size = 7.dp,
                            hollow = !highlighted,
                        )
                        Text(
                            text = profile.name,
                            style = TideText.TitleMedium.copy(color = cs.onSurface),
                            maxLines = 1,
                            overflow = TextOverflow.Ellipsis,
                            modifier = Modifier.weight(1f, fill = false),
                        )
                        if (refreshing || queued) {
                            Text(
                                text = if (refreshing) "刷新中…" else "等待刷新",
                                style = TideText.LabelMedium.copy(
                                    color = if (refreshing) cs.primary else cs.onSurfaceVariant,
                                ),
                                maxLines = 1,
                            )
                        }
                    }

                Box {
                    IconButton(
                        onClick = { menuOpen = true },
                        enabled = !busy,
                        modifier = Modifier.size(48.dp),
                    ) {
                        Icon(
                            imageVector = Icons.Outlined.MoreHoriz,
                            contentDescription = "更多操作",
                            tint = cs.onSurfaceVariant,
                            modifier = Modifier.size(20.dp),
                        )
                    }
                    DropdownMenu(
                        expanded = menuOpen,
                        onDismissRequest = { menuOpen = false },
                        modifier = Modifier.background(cs.surfaceContainerHigh),
                    ) {
                        if (profile.hasUrl) {
                            DropdownMenuItem(
                                text = {
                                    Text(
                                        text = if (refreshing) "刷新中…" else "刷新订阅",
                                        style = TideText.BodyMedium.copy(color = cs.onSurface),
                                    )
                                },
                                enabled = !busy,
                                onClick = {
                                    menuOpen = false
                                    onRefresh()
                                },
                            )
                        }
                        DropdownMenuItem(
                            text = {
                                Text(
                                    text = "删除订阅",
                                    style = TideText.BodyMedium.copy(color = cs.error),
                                )
                            },
                            enabled = !busy,
                            onClick = {
                                menuOpen = false
                                onDelete()
                            },
                        )
                    }
                }
            }

            Column(
                modifier = Modifier
                    .fillMaxWidth()
                    .padding(end = 8.dp),
            ) {
                val info = profile.userInfo
                if (info != null && (info.total > 0L || info.used > 0L)) {
                    CompactQuotaStrip(info = info)
                } else {
                    val subtitle = buildString {
                        if (profile.proxyCount > 0) append("${profile.proxyCount} 节点")
                        if (isNotEmpty()) append(" · ")
                        append(
                            when {
                                refreshing -> "刷新中…"
                                queued -> "等待刷新"
                                poolMode && profile.poolEnabled -> "已启用"
                                poolMode -> "已暂停"
                                isActive -> "使用中"
                                else -> "点击切换"
                            },
                        )
                    }
                    Text(
                        text = subtitle,
                        style = TideText.LabelMedium.copy(color = cs.onSurfaceVariant),
                    )
                }
            }
        }
        }
    }
}

@Composable
private fun CompactQuotaStrip(info: SubscriptionUserInfo) {
    val cs = MaterialTheme.colorScheme
    val semantic = TideTheme.semantic
    val hasTotal = info.total > 0L
    val pct = if (hasTotal) ((info.used.toDouble() / info.total.toDouble()) * 100.0).toInt().coerceIn(0, 100) else 0
    val barColor = when {
        pct >= 98 -> cs.error
        pct >= 85 -> semantic.warning
        else -> cs.primary
    }
    val expireInfo = formatExpireLabel(info.expire)

    Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
        if (hasTotal) {
            Box(
                modifier = Modifier
                    .fillMaxWidth()
                    .height(4.dp)
                    .clip(TideRadii.Pill)
                    .background(cs.surfaceContainerHigh),
            ) {
                Box(
                    modifier = Modifier
                        .fillMaxWidth(fraction = info.usageFraction.coerceAtLeast(0.02f))
                        .fillMaxHeight()
                        .clip(TideRadii.Pill)
                        .background(barColor),
                )
            }
        }
        Row(
            modifier = Modifier.fillMaxWidth(),
            horizontalArrangement = Arrangement.SpaceBetween,
            verticalAlignment = Alignment.CenterVertically,
        ) {
            Text(
                text = if (hasTotal) {
                    "${TideFormat.bytes(info.used)} / ${TideFormat.bytes(info.total)}"
                } else {
                    "已用 ${TideFormat.bytes(info.used)}"
                },
                style = TideText.MonoMetric.copy(color = cs.onSurfaceVariant),
            )
            Text(
                text = expireInfo.first,
                style = TideText.MonoMetric.copy(
                    color = when (expireInfo.second) {
                        2 -> cs.error
                        1 -> semantic.warning
                        else -> cs.onSurfaceVariant
                    },
                ),
            )
        }
    }
}

@Composable
private fun ImportSubscriptionDialog(
    url: String,
    name: String,
    importing: Boolean,
    onUrlChange: (String) -> Unit,
    onNameChange: (String) -> Unit,
    onPasteClipboard: () -> Unit,
    onScanQr: () -> Unit,
    onDismiss: () -> Unit,
    onConfirm: () -> Unit,
) {
    val cs = MaterialTheme.colorScheme
    Dialog(onDismissRequest = { if (!importing) onDismiss() }) {
        Surface(
            modifier = Modifier.fillMaxWidth().navigationBarsPadding().imePadding(),
            shape = TideRadii.Modal,
            color = cs.surfaceContainer,
            tonalElevation = 0.dp,
        ) {
            Column(
                modifier = Modifier.padding(20.dp),
                verticalArrangement = Arrangement.spacedBy(12.dp),
            ) {
                Text(
                    text = "导入订阅",
                    style = TideText.TitleMedium.copy(color = cs.onSurface),
                )

                Column(
                    modifier = Modifier.weight(1f, fill = false).verticalScroll(rememberScrollState()),
                    verticalArrangement = Arrangement.spacedBy(12.dp),
                ) {
                    M3SearchField(
                        value = url,
                        enabled = !importing,
                        onValueChange = onUrlChange,
                        placeholder = "订阅链接 https://...",
                        showLeadingSearch = false,
                    )

                    Row(
                        modifier = Modifier.fillMaxWidth(),
                        horizontalArrangement = Arrangement.spacedBy(8.dp),
                    ) {
                        FilledTonalButton(
                            onClick = onPasteClipboard,
                            enabled = !importing,
                            shape = TideRadii.Control,
                            contentPadding = PaddingValues(horizontal = 12.dp, vertical = 6.dp),
                            colors = ButtonDefaults.filledTonalButtonColors(
                                containerColor = cs.surfaceContainerHigh,
                                contentColor = cs.onSurface,
                            ),
                        ) {
                            Icon(
                                imageVector = Icons.Outlined.ContentPaste,
                                contentDescription = null,
                                modifier = Modifier.size(15.dp),
                            )
                            Spacer(Modifier.width(6.dp))
                            Text(text = "粘贴剪贴板", style = TideText.LabelMedium.copy(color = cs.onSurface))
                        }
                        FilledTonalButton(
                            onClick = onScanQr,
                            enabled = !importing,
                            shape = TideRadii.Control,
                            contentPadding = PaddingValues(horizontal = 12.dp, vertical = 6.dp),
                            colors = ButtonDefaults.filledTonalButtonColors(
                                containerColor = cs.surfaceContainerHigh,
                                contentColor = cs.onSurface,
                            ),
                        ) {
                            Icon(
                                imageVector = Icons.Outlined.QrCodeScanner,
                                contentDescription = null,
                                modifier = Modifier.size(15.dp),
                            )
                            Spacer(Modifier.width(6.dp))
                            Text(text = "扫码填入", style = TideText.LabelMedium.copy(color = cs.onSurface))
                        }
                    }

                    M3SearchField(
                        value = name,
                        enabled = !importing,
                        onValueChange = onNameChange,
                        placeholder = "名称（可选）",
                        showLeadingSearch = false,
                    )

                    Spacer(Modifier.height(4.dp))
                }

                Row(
                    modifier = Modifier.fillMaxWidth(),
                    horizontalArrangement = Arrangement.spacedBy(8.dp, Alignment.End),
                ) {
                    TextButton(
                        onClick = onDismiss,
                        enabled = !importing,
                    ) {
                        Text(text = "取消", style = TideText.LabelMedium.copy(color = cs.onSurfaceVariant))
                    }
                    FilledTonalButton(
                        onClick = onConfirm,
                        enabled = !importing && url.isNotBlank(),
                        shape = TideRadii.Pill,
                        colors = ButtonDefaults.filledTonalButtonColors(
                            containerColor = cs.primary,
                            contentColor = cs.onPrimary,
                            disabledContainerColor = cs.surfaceContainerHigh,
                            disabledContentColor = cs.onSurfaceVariant,
                        ),
                    ) {
                        Text(
                            text = if (importing) "校验中…" else "添加",
                            style = TideText.LabelMedium.copy(
                                color = if (!importing && url.isNotBlank()) cs.onPrimary else cs.onSurfaceVariant,
                                fontWeight = FontWeight.SemiBold,
                            ),
                        )
                    }
                }
            }
        }
    }
}

private fun formatExpireLabel(expireSec: Long?): Pair<String, Int> {
    if (expireSec == null || expireSec <= 0L) return "无限期" to 0
    val expireMs = if (expireSec > 1_000_000_000_000L) expireSec else expireSec * 1000L
    val diffDays = ceil((expireMs - System.currentTimeMillis()) / 86_400_000.0).toInt()
    return when {
        diffDays <= 0 -> "已到期" to 2
        diffDays <= 7 -> "余 $diffDays 天" to 1
        else -> "余 $diffDays 天" to 0
    }
}
