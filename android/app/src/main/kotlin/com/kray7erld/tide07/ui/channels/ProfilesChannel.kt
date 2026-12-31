package com.kray7erld.tide07.ui.channels

import android.content.ClipboardManager
import android.content.Context
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.outlined.Add
import androidx.compose.material.icons.outlined.MoreHoriz
import androidx.compose.material.icons.outlined.QrCodeScanner
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import com.kray7erld.tide07.ui.model.ProfileSummary
import com.kray7erld.tide07.ui.model.SubscriptionUserInfo
import com.kray7erld.tide07.ui.model.TideFormat
import com.kray7erld.tide07.ui.state.TideViewModel
import com.kray7erld.tide07.ui.theme.TideColors
import com.kray7erld.tide07.ui.theme.TideEditorialTrigger
import com.kray7erld.tide07.ui.theme.TideEmptyState
import com.kray7erld.tide07.ui.theme.TideHairline
import com.kray7erld.tide07.ui.theme.TideRadii
import com.kray7erld.tide07.ui.theme.TideSignalDot
import com.kray7erld.tide07.ui.theme.TideText
import com.kray7erld.tide07.ui.theme.TideUnderlineSearchField
import kotlin.math.ceil

@Composable
fun ProfilesChannel(
    viewModel: TideViewModel,
    onRequestScanQr: ((String) -> Unit) -> Unit,
) {
    val snapshot by viewModel.snapshot.collectAsStateWithLifecycle()
    val busyAction by viewModel.busyAction.collectAsStateWithLifecycle()
    val context = LocalContext.current

    var showImportDialog by remember { mutableStateOf(false) }
    var urlInput by remember { mutableStateOf("") }
    var nameInput by remember { mutableStateOf("") }
    var pendingDelete by remember { mutableStateOf<ProfileSummary?>(null) }

    Column(
        modifier = Modifier
            .fillMaxSize()
            .background(TideColors.Bg),
    ) {
        // Single-Row Compact Toolbar (Pool Toggle + QR / Add Icons)
        Row(
            modifier = Modifier
                .fillMaxWidth()
                .height(48.dp)
                .padding(horizontal = 16.dp),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.SpaceBetween,
        ) {
            TideEditorialTrigger(
                text = if (snapshot.poolMode) "聚合模式 · 开" else "单订阅模式",
                onClick = { viewModel.setPoolMode(!snapshot.poolMode) },
                enabled = snapshot.profiles.isNotEmpty(),
                active = snapshot.poolMode,
                underlined = false,
            )

            Row(
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(4.dp),
            ) {
                Box(
                    modifier = Modifier
                        .size(36.dp)
                        .clip(TideRadii.Control)
                        .clickable {
                            onRequestScanQr { scanned ->
                                urlInput = scanned.take(4096)
                                showImportDialog = true
                            }
                        },
                    contentAlignment = Alignment.Center,
                ) {
                    Icon(
                        imageVector = Icons.Outlined.QrCodeScanner,
                        contentDescription = "扫码导入",
                        tint = TideColors.InkSecondary,
                        modifier = Modifier.size(19.dp),
                    )
                }
                Box(
                    modifier = Modifier
                        .size(36.dp)
                        .clip(TideRadii.Control)
                        .clickable { showImportDialog = true },
                    contentAlignment = Alignment.Center,
                ) {
                    Icon(
                        imageVector = Icons.Outlined.Add,
                        contentDescription = "添加订阅",
                        tint = TideColors.Ink,
                        modifier = Modifier.size(21.dp),
                    )
                }
            }
        }
        TideHairline()

        if (snapshot.profiles.isEmpty()) {
            Box(
                modifier = Modifier
                    .fillMaxSize()
                    .padding(horizontal = 24.dp),
                contentAlignment = Alignment.Center,
            ) {
                Column(horizontalAlignment = Alignment.CenterHorizontally) {
                    TideEmptyState(
                        title = "暂无订阅",
                        subtitle = "点击右上角 + 或扫码添加订阅",
                    )
                    Row(horizontalArrangement = Arrangement.spacedBy(18.dp)) {
                        TideEditorialTrigger(
                            text = "导入链接",
                            onClick = { showImportDialog = true },
                        )
                        TideEditorialTrigger(
                            text = "扫码导入",
                            onClick = {
                                onRequestScanQr { scanned ->
                                    urlInput = scanned.take(4096)
                                    showImportDialog = true
                                }
                            },
                        )
                    }
                }
            }
        } else {
            LazyColumn(
                modifier = Modifier.fillMaxSize(),
                contentPadding = PaddingValues(horizontal = 16.dp, vertical = 4.dp),
            ) {
                items(snapshot.profiles, key = { it.id }) { profile ->
                    val isActive = profile.id == snapshot.activeProfileId
                    val isRefreshing = busyAction == "refresh:${profile.id}"
                    CompactProfileRow(
                        profile = profile,
                        isActive = isActive,
                        poolMode = snapshot.poolMode,
                        refreshing = isRefreshing,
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

    if (showImportDialog) {
        ImportSubscriptionDialog(
            url = urlInput,
            name = nameInput,
            importing = busyAction == "importSubscription",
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
        AlertDialog(
            onDismissRequest = { pendingDelete = null },
            containerColor = TideColors.Bg,
            shape = TideRadii.Modal,
            title = { Text(text = "删除订阅", style = TideText.Title) },
            text = {
                Text(
                    text = "确认删除「${target.name}」？",
                    style = TideText.BodyMuted,
                )
            },
            confirmButton = {
                TideEditorialTrigger(
                    text = "删除",
                    danger = true,
                    onClick = {
                        viewModel.deleteSubscription(target.id)
                        pendingDelete = null
                    },
                )
            },
            dismissButton = {
                TideEditorialTrigger(
                    text = "取消",
                    underlined = false,
                    onClick = { pendingDelete = null },
                )
            },
        )
    }
}

@Composable
private fun CompactProfileRow(
    profile: ProfileSummary,
    isActive: Boolean,
    poolMode: Boolean,
    refreshing: Boolean,
    onTogglePrimary: () -> Unit,
    onRefresh: () -> Unit,
    onDelete: () -> Unit,
) {
    val highlighted = if (poolMode) profile.poolEnabled else isActive
    val bottomRuleColor = if (!poolMode && isActive) TideColors.BrandSignal else TideColors.Rule
    var menuOpen by remember { mutableStateOf(false) }

    Column(
        modifier = Modifier
            .fillMaxWidth()
            .alpha(if (highlighted) 1f else 0.52f)
            .drawBehind {
                val stroke = 1.dp.toPx()
                drawLine(
                    color = bottomRuleColor,
                    start = Offset(0f, size.height - stroke / 2f),
                    end = Offset(size.width, size.height - stroke / 2f),
                    strokeWidth = stroke,
                )
            }
            .clickable(enabled = !refreshing, onClick = onTogglePrimary)
            .padding(vertical = 16.dp),
        verticalArrangement = Arrangement.spacedBy(10.dp),
    ) {
        // Line 1: Signal Dot + Prominent Name + Overflow Menu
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
                    color = if (highlighted) TideColors.BrandSignal else TideColors.InkMuted,
                    size = 7.dp,
                    hollow = !highlighted,
                )
                Text(
                    text = profile.name,
                    style = TideText.Title.copy(
                        fontSize = 16.sp,
                        fontWeight = if (highlighted) FontWeight.Medium else FontWeight.Normal,
                    ),
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
            }

            Box {
                Box(
                    modifier = Modifier
                        .size(32.dp)
                        .clip(TideRadii.Control)
                        .clickable { menuOpen = true },
                    contentAlignment = Alignment.Center,
                ) {
                    Icon(
                        imageVector = Icons.Outlined.MoreHoriz,
                        contentDescription = "更多操作",
                        tint = TideColors.InkMuted,
                        modifier = Modifier.size(18.dp),
                    )
                }
                DropdownMenu(
                    expanded = menuOpen,
                    onDismissRequest = { menuOpen = false },
                    modifier = Modifier
                        .background(TideColors.Surface)
                        .border(1.dp, TideColors.RuleStrong, TideRadii.Control),
                ) {
                    if (profile.hasUrl) {
                        DropdownMenuItem(
                            text = {
                                Text(
                                    text = if (refreshing) "刷新中…" else "刷新订阅",
                                    style = TideText.Body,
                                )
                            },
                            enabled = !refreshing,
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
                                style = TideText.Body.copy(color = TideColors.Danger),
                            )
                        },
                        enabled = !refreshing,
                        onClick = {
                            menuOpen = false
                            onDelete()
                        },
                    )
                }
            }
        }

        // Line 2: Clean Quota Bar & Two Numbers (or minimal status)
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
                        poolMode && profile.poolEnabled -> "已启用"
                        poolMode -> "已暂停"
                        isActive -> "使用中"
                        else -> "点击切换"
                    },
                )
            }
            Text(text = subtitle, style = TideText.Caption)
        }
    }
}

@Composable
private fun CompactQuotaStrip(info: SubscriptionUserInfo) {
    val hasTotal = info.total > 0L
    val pct = if (hasTotal) ((info.used.toDouble() / info.total.toDouble()) * 100.0).toInt().coerceIn(0, 100) else 0
    val barColor = when {
        pct >= 98 -> TideColors.Danger
        pct >= 85 -> TideColors.Warning
        else -> TideColors.BrandSignal
    }
    val expireInfo = formatExpireLabel(info.expire)

    Column(verticalArrangement = Arrangement.spacedBy(6.dp)) {
        if (hasTotal) {
            Box(
                modifier = Modifier
                    .fillMaxWidth()
                    .height(2.dp)
                    .background(TideColors.Rule),
            ) {
                Box(
                    modifier = Modifier
                        .fillMaxWidth(fraction = info.usageFraction.coerceAtLeast(0.02f))
                        .fillMaxHeight()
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
                style = TideText.Caption.copy(color = TideColors.InkSecondary),
            )
            Text(
                text = expireInfo.first,
                style = TideText.Caption.copy(
                    color = when (expireInfo.second) {
                        2 -> TideColors.Danger
                        1 -> TideColors.Warning
                        else -> TideColors.InkMuted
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
    AlertDialog(
        onDismissRequest = { if (!importing) onDismiss() },
        containerColor = TideColors.Bg,
        shape = TideRadii.Modal,
        title = { Text(text = "导入订阅", style = TideText.Title) },
        text = {
            Column(verticalArrangement = Arrangement.spacedBy(12.dp)) {
                TideUnderlineSearchField(
                    value = url,
                    onValueChange = onUrlChange,
                    placeholder = "https://...",
                )
                Row(
                    modifier = Modifier.fillMaxWidth(),
                    horizontalArrangement = Arrangement.spacedBy(16.dp),
                ) {
                    TideEditorialTrigger(
                        text = "粘贴剪贴板",
                        onClick = onPasteClipboard,
                        enabled = !importing,
                    )
                    TideEditorialTrigger(
                        text = "扫码填入",
                        onClick = onScanQr,
                        enabled = !importing,
                    )
                }
                TideUnderlineSearchField(
                    value = name,
                    onValueChange = onNameChange,
                    placeholder = "名称（可选）",
                )
            }
        },
        confirmButton = {
            TideEditorialTrigger(
                text = if (importing) "校验中…" else "添加",
                enabled = !importing && url.isNotBlank(),
                active = !importing && url.isNotBlank(),
                onClick = onConfirm,
            )
        },
        dismissButton = {
            TideEditorialTrigger(
                text = "取消",
                enabled = !importing,
                underlined = false,
                onClick = onDismiss,
            )
        },
    )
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
