package com.kray7erld.tide07.ui.channels

import android.content.ClipboardManager
import android.content.Context
import androidx.compose.foundation.background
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
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.outlined.DeleteOutline
import androidx.compose.material.icons.outlined.Refresh
import androidx.compose.material3.AlertDialog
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
import com.kray7erld.tide07.ui.theme.TidePageHeader
import com.kray7erld.tide07.ui.theme.TideRadii
import com.kray7erld.tide07.ui.theme.TideSignalDot
import com.kray7erld.tide07.ui.theme.TideText
import com.kray7erld.tide07.ui.theme.TideUnderlineSearchField
import java.text.SimpleDateFormat
import java.util.Date
import java.util.Locale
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
        // Editorial Header + Frameless Right Triggers (POOL / QR / + ADD)
        Column(
            modifier = Modifier
                .fillMaxWidth()
                .padding(horizontal = 18.dp)
                .padding(top = 18.dp),
        ) {
            TidePageHeader(
                eyebrow = "03 · PROFILES",
                title = "订阅配置",
                trailing = {
                    Row(
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.spacedBy(14.dp),
                    ) {
                        TideEditorialTrigger(
                            text = "POOL",
                            onClick = { viewModel.setPoolMode(!snapshot.poolMode) },
                            enabled = snapshot.profiles.isNotEmpty(),
                            active = snapshot.poolMode,
                            underlined = false,
                        )
                        TideEditorialTrigger(
                            text = "QR",
                            onClick = {
                                onRequestScanQr { scanned ->
                                    urlInput = scanned.take(4096)
                                    showImportDialog = true
                                }
                            },
                        )
                        TideEditorialTrigger(
                            text = "+ ADD",
                            onClick = { showImportDialog = true },
                        )
                    }
                },
            )
        }

        if (snapshot.profiles.isEmpty()) {
            Box(
                modifier = Modifier
                    .fillMaxSize()
                    .padding(horizontal = 24.dp),
                contentAlignment = Alignment.Center,
            ) {
                Column(horizontalAlignment = Alignment.CenterHorizontally) {
                    TideEmptyState(
                        title = "暂无已保存订阅",
                        subtitle = "添加 Clash YAML 订阅链接后，密钥将通过 Android Keystore 加密存储",
                    )
                    Row(horizontalArrangement = Arrangement.spacedBy(18.dp)) {
                        TideEditorialTrigger(
                            text = "+ IMPORT URL",
                            onClick = { showImportDialog = true },
                        )
                        TideEditorialTrigger(
                            text = "SCAN QR",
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
                contentPadding = PaddingValues(horizontal = 18.dp, vertical = 4.dp),
            ) {
                itemsIndexed(snapshot.profiles, key = { _, item -> item.id }) { index, profile ->
                    val isActive = profile.id == snapshot.activeProfileId
                    val isRefreshing = busyAction == "refresh:${profile.id}"
                    EditorialProfileRow(
                        index = index,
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
                    text = "确认删除「${target.name}」及其 Keystore 加密链接？运行中删除最后一个有效订阅将被保护拦截。",
                    style = TideText.BodyMuted,
                )
            },
            confirmButton = {
                TideEditorialTrigger(
                    text = "DELETE",
                    danger = true,
                    onClick = {
                        viewModel.deleteSubscription(target.id)
                        pendingDelete = null
                    },
                )
            },
            dismissButton = {
                TideEditorialTrigger(
                    text = "CANCEL",
                    underlined = false,
                    onClick = { pendingDelete = null },
                )
            },
        )
    }
}

@Composable
private fun EditorialProfileRow(
    index: Int,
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
    val idxLabel = String.format(Locale.US, "%02d", index + 1)

    Column(
        modifier = Modifier
            .fillMaxWidth()
            .alpha(if (highlighted) 1f else 0.56f)
            .drawBehind {
                val stroke = 1.dp.toPx()
                drawLine(
                    color = bottomRuleColor,
                    start = Offset(0f, size.height - stroke / 2f),
                    end = Offset(size.width, size.height - stroke / 2f),
                    strokeWidth = stroke,
                )
            }
            .padding(vertical = 18.dp),
        verticalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        // Top Meta Row + Lightweight Icon Actions
        Row(
            modifier = Modifier.fillMaxWidth(),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.SpaceBetween,
        ) {
            Row(
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(7.dp),
                modifier = Modifier.weight(1f),
            ) {
                TideSignalDot(
                    color = if (highlighted) TideColors.BrandSignal else TideColors.InkMuted,
                    size = 6.dp,
                    hollow = !highlighted,
                )
                Text(text = idxLabel, style = TideText.Eyebrow)
                Text(text = "/", style = TideText.Caption.copy(color = TideColors.RuleStrong))
                val updatedText = profile.updatedAt?.let { formatDateTimeShort(it) }
                    ?: if (profile.hasUrl) "KEYSTORE" else "LOCAL"
                Text(
                    text = updatedText,
                    style = TideText.Caption,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
                if (!poolMode && isActive) {
                    Text(text = "/", style = TideText.Caption.copy(color = TideColors.RuleStrong))
                    Text(
                        text = "ACTIVE",
                        style = TideText.Caption.copy(
                            color = TideColors.Ink,
                            fontWeight = FontWeight.Medium,
                        ),
                    )
                } else if (profile.proxyCount > 0) {
                    Text(text = "·", style = TideText.Caption.copy(color = TideColors.RuleStrong))
                    Text(
                        text = "${profile.proxyCount} NODES",
                        style = TideText.Caption,
                        maxLines = 1,
                    )
                }
            }

            Row(
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(4.dp),
            ) {
                if (profile.hasUrl) {
                    Box(
                        modifier = Modifier
                            .size(34.dp)
                            .clickable(enabled = !refreshing, onClick = onRefresh),
                        contentAlignment = Alignment.Center,
                    ) {
                        Icon(
                            imageVector = Icons.Outlined.Refresh,
                            contentDescription = "Refresh",
                            tint = if (refreshing) TideColors.Accent else TideColors.InkMuted,
                            modifier = Modifier.size(16.dp),
                        )
                    }
                }
                Box(
                    modifier = Modifier
                        .size(34.dp)
                        .clickable(enabled = !refreshing, onClick = onDelete),
                    contentAlignment = Alignment.Center,
                ) {
                    Icon(
                        imageVector = Icons.Outlined.DeleteOutline,
                        contentDescription = "Delete",
                        tint = TideColors.InkMuted,
                        modifier = Modifier.size(16.dp),
                    )
                }
            }
        }

        // Clickable Title + Quota Body
        Column(
            modifier = Modifier
                .fillMaxWidth()
                .clickable(enabled = !refreshing, onClick = onTogglePrimary),
            verticalArrangement = Arrangement.spacedBy(10.dp),
        ) {
            Text(
                text = profile.name,
                style = TideText.PageTitle.copy(fontSize = 18.sp),
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
            )

            val info = profile.userInfo
            if (info != null && (info.total > 0L || info.used > 0L)) {
                EditorialQuotaStrip(info = info)
            } else {
                Text(
                    text = when {
                        poolMode && profile.poolEnabled -> "已纳入聚合节点池 · 点击暂停"
                        poolMode -> "已暂停 · 点击重新纳入聚合池"
                        isActive -> "当前活跃订阅"
                        else -> "点击切换为此订阅"
                    },
                    style = TideText.Caption,
                )
            }
        }
    }
}

@Composable
private fun EditorialQuotaStrip(info: SubscriptionUserInfo) {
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
                    .height(1.5.dp)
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
                    "${TideFormat.bytes(info.used)} / ${TideFormat.bytes(info.total)} · $pct%"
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
        title = {
            Column(verticalArrangement = Arrangement.spacedBy(4.dp)) {
                Text(text = "ADD PROFILE", style = TideText.Eyebrow)
                Text(text = "导入订阅", style = TideText.Title)
            }
        },
        text = {
            Column(verticalArrangement = Arrangement.spacedBy(12.dp)) {
                Text(
                    text = "粘贴 Clash YAML 订阅链接（自动识别名称，聚合模式下立即汇入节点池）",
                    style = TideText.BodyMuted,
                )
                TideUnderlineSearchField(
                    value = url,
                    onValueChange = onUrlChange,
                    placeholder = "https://example.com/subscribe?token=...",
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
                TideHairline()
                TideUnderlineSearchField(
                    value = name,
                    onValueChange = onNameChange,
                    placeholder = "自定义名称（可选，留空自动识别）",
                )
            }
        },
        confirmButton = {
            TideEditorialTrigger(
                text = if (importing) "校验中…" else "验证并添加",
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

private fun formatDateTimeShort(unix: Long): String {
    val millis = if (unix > 1_000_000_000_000L) unix else unix * 1000L
    return SimpleDateFormat("yyyy-MM-dd HH:mm", Locale.US).format(Date(millis))
}

// Returns (label, severity: 0=normal, 1=soon, 2=expired)
private fun formatExpireLabel(expireSec: Long?): Pair<String, Int> {
    if (expireSec == null || expireSec <= 0L) return "无限期" to 0
    val expireMs = if (expireSec > 1_000_000_000_000L) expireSec else expireSec * 1000L
    val diffDays = ceil((expireMs - System.currentTimeMillis()) / 86_400_000.0).toInt()
    return when {
        diffDays <= 0 -> "已到期" to 2
        diffDays <= 7 -> "剩余 $diffDays 天" to 1
        else -> "剩余 $diffDays 天" to 0
    }
}
