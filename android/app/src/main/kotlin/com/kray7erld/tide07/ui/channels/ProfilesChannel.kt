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
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Checkbox
import androidx.compose.material3.CheckboxDefaults
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import com.kray7erld.tide07.ui.model.ProfileSummary
import com.kray7erld.tide07.ui.model.TideFormat
import com.kray7erld.tide07.ui.state.TideViewModel
import com.kray7erld.tide07.ui.theme.TideCard
import com.kray7erld.tide07.ui.theme.TideColors
import com.kray7erld.tide07.ui.theme.TideEmptyState
import com.kray7erld.tide07.ui.theme.TideGhostButton
import com.kray7erld.tide07.ui.theme.TideHairline
import com.kray7erld.tide07.ui.theme.TidePrimaryButton
import com.kray7erld.tide07.ui.theme.TideRadii
import com.kray7erld.tide07.ui.theme.TideSectionHeader
import com.kray7erld.tide07.ui.theme.TideSwitch
import com.kray7erld.tide07.ui.theme.TideText
import com.kray7erld.tide07.ui.theme.TideTextField
import java.text.SimpleDateFormat
import java.util.Date
import java.util.Locale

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

    LazyColumn(
        modifier = Modifier.fillMaxSize(),
        contentPadding = PaddingValues(horizontal = 14.dp, vertical = 14.dp),
        verticalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        // Actions + Pool toggle
        item(key = "header_actions") {
            TideCard {
                TideSectionHeader(index = "03", title = "SUBSCRIPTION VAULT")
                Spacer(Modifier.height(10.dp))
                Row(
                    modifier = Modifier.fillMaxWidth(),
                    horizontalArrangement = Arrangement.spacedBy(8.dp),
                ) {
                    TidePrimaryButton(
                        text = "+ IMPORT URL",
                        onClick = { showImportDialog = true },
                        modifier = Modifier.weight(1f),
                    )
                    TideGhostButton(
                        text = "SCAN QR",
                        onClick = {
                            onRequestScanQr { scanned ->
                                urlInput = scanned
                                showImportDialog = true
                            }
                        },
                        accent = true,
                        modifier = Modifier.weight(1f),
                    )
                }
                Spacer(Modifier.height(12.dp))
                TideHairline()
                Spacer(Modifier.height(10.dp))
                Row(
                    modifier = Modifier.fillMaxWidth(),
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.SpaceBetween,
                ) {
                    Column(modifier = Modifier.weight(1f)) {
                        Text(text = "聚合节点池（POOL）", style = TideText.Body)
                        Text(
                            text = "合并多个勾选订阅的节点并保留统一分流规则",
                            style = TideText.Caption,
                        )
                    }
                    Spacer(Modifier.width(12.dp))
                    TideSwitch(
                        checked = snapshot.poolMode,
                        onCheckedChange = viewModel::setPoolMode,
                        enabled = snapshot.profiles.isNotEmpty(),
                    )
                }
            }
        }

        if (snapshot.profiles.isEmpty()) {
            item(key = "empty") {
                TideEmptyState(
                    title = "暂无订阅配置",
                    subtitle = "点击上方 IMPORT URL 或 SCAN QR 添加订阅，密钥将通过 Android Keystore 加密存储",
                )
            }
        } else {
            items(snapshot.profiles, key = { it.id }) { profile ->
                val isActive = profile.id == snapshot.activeProfileId
                val isRefreshing = busyAction == "refresh:${profile.id}"
                ProfileCard(
                    profile = profile,
                    isActive = isActive,
                    poolMode = snapshot.poolMode,
                    refreshing = isRefreshing,
                    onSelect = { viewModel.selectProfile(profile.id) },
                    onTogglePool = { enabled -> viewModel.setProfilePoolEnabled(profile.id, enabled) },
                    onRefresh = { viewModel.refreshSubscription(profile.id) },
                    onDelete = { pendingDelete = profile },
                )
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
            containerColor = TideColors.Surface,
            shape = TideRadii.Modal,
            title = { Text(text = "删除订阅", style = TideText.Title) },
            text = {
                Text(
                    text = "确认删除「${target.name}」及其 Keystore 加密链接？运行中删除最后一个有效订阅将被保护拦截。",
                    style = TideText.BodyMuted,
                )
            },
            confirmButton = {
                TideGhostButton(
                    text = "DELETE",
                    danger = true,
                    onClick = {
                        viewModel.deleteSubscription(target.id)
                        pendingDelete = null
                    },
                )
            },
            dismissButton = {
                TideGhostButton(
                    text = "CANCEL",
                    onClick = { pendingDelete = null },
                )
            },
        )
    }
}

@Composable
private fun ProfileCard(
    profile: ProfileSummary,
    isActive: Boolean,
    poolMode: Boolean,
    refreshing: Boolean,
    onSelect: () -> Unit,
    onTogglePool: (Boolean) -> Unit,
    onRefresh: () -> Unit,
    onDelete: () -> Unit,
) {
    val border = if (isActive && !poolMode) TideColors.AccentBorder else TideColors.Rule
    TideCard(borderColor = border) {
        Row(
            modifier = Modifier
                .fillMaxWidth()
                .clickable(onClick = onSelect),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.SpaceBetween,
        ) {
            Column(modifier = Modifier.weight(1f)) {
                Row(verticalAlignment = Alignment.CenterVertically) {
                    Text(
                        text = profile.name,
                        style = TideText.Title.copy(
                            color = if (isActive && !poolMode) TideColors.Accent else TideColors.Ink,
                        ),
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                    )
                    if (isActive && !poolMode) {
                        Spacer(Modifier.width(8.dp))
                        Text(
                            text = "ACTIVE",
                            style = TideText.Caption.copy(color = TideColors.Accent),
                        )
                    }
                }
                Spacer(Modifier.height(3.dp))
                val meta = buildString {
                    if (profile.proxyCount > 0) append("${profile.proxyCount} nodes")
                    profile.host?.let {
                        if (isNotEmpty()) append(" · ")
                        append(it)
                    }
                    profile.updatedAt?.let {
                        if (isNotEmpty()) append(" · ")
                        append(formatDateShort(it))
                    }
                    if (isEmpty()) append(if (profile.hasUrl) "KEYSTORE SECURED" else "LOCAL PROFILE")
                }
                Text(text = meta, style = TideText.Caption, maxLines = 1, overflow = TextOverflow.Ellipsis)
            }

            if (poolMode) {
                Checkbox(
                    checked = profile.poolEnabled,
                    onCheckedChange = onTogglePool,
                    colors = CheckboxDefaults.colors(
                        checkedColor = TideColors.Accent,
                        checkmarkColor = TideColors.AccentInk,
                        uncheckedColor = TideColors.InkMuted,
                    ),
                )
            }
        }

        profile.userInfo?.takeIf { it.total > 0L }?.let { info ->
            Spacer(Modifier.height(10.dp))
            LinearProgressIndicator(
                progress = { info.usageFraction },
                modifier = Modifier
                    .fillMaxWidth()
                    .height(3.dp)
                    .clip(TideRadii.Control),
                color = if (info.usageFraction > 0.85f) TideColors.Warning else TideColors.Accent,
                trackColor = TideColors.SurfaceAlt,
            )
            Spacer(Modifier.height(5.dp))
            Row(
                modifier = Modifier.fillMaxWidth(),
                horizontalArrangement = Arrangement.SpaceBetween,
            ) {
                Text(
                    text = "${TideFormat.bytes(info.used)} / ${TideFormat.bytes(info.total)}",
                    style = TideText.Caption,
                )
                val expireText = info.expire?.takeIf { it > 0L }?.let { "EXP ${formatDateShort(it)}" } ?: "NO EXPIRE"
                Text(text = expireText, style = TideText.Caption)
            }
        }

        Spacer(Modifier.height(10.dp))
        Row(
            modifier = Modifier.fillMaxWidth(),
            horizontalArrangement = Arrangement.spacedBy(8.dp),
        ) {
            if (!isActive && !poolMode) {
                TideGhostButton(
                    text = "USE",
                    onClick = onSelect,
                    accent = true,
                    modifier = Modifier.height(30.dp),
                )
            }
            if (profile.hasUrl) {
                TideGhostButton(
                    text = if (refreshing) "SYNCING..." else "REFRESH",
                    onClick = onRefresh,
                    enabled = !refreshing,
                    modifier = Modifier.height(30.dp),
                )
            }
            Spacer(Modifier.weight(1f))
            TideGhostButton(
                text = "DELETE",
                onClick = onDelete,
                danger = true,
                modifier = Modifier.height(30.dp),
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
        containerColor = TideColors.Surface,
        shape = TideRadii.Modal,
        title = { Text(text = "导入订阅", style = TideText.Title) },
        text = {
            Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
                Text(text = "SUBSCRIPTION URL", style = TideText.Caption)
                TideTextField(
                    value = url,
                    onValueChange = onUrlChange,
                    placeholder = "https://...",
                )
                Row(horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    TideGhostButton(
                        text = "粘贴剪贴板",
                        onClick = onPasteClipboard,
                        modifier = Modifier.weight(1f).height(32.dp),
                    )
                    TideGhostButton(
                        text = "扫码填入",
                        onClick = onScanQr,
                        accent = true,
                        modifier = Modifier.weight(1f).height(32.dp),
                    )
                }
                Text(text = "CUSTOM NAME (OPTIONAL)", style = TideText.Caption)
                TideTextField(
                    value = name,
                    onValueChange = onNameChange,
                    placeholder = "留空则自动识别名称",
                )
            }
        },
        confirmButton = {
            TidePrimaryButton(
                text = if (importing) "IMPORTING..." else "IMPORT",
                enabled = !importing && url.isNotBlank(),
                onClick = onConfirm,
            )
        },
        dismissButton = {
            TideGhostButton(
                text = "CANCEL",
                enabled = !importing,
                onClick = onDismiss,
            )
        },
    )
}

private fun formatDateShort(unixSeconds: Long): String {
    val millis = if (unixSeconds > 1_000_000_000_000L) unixSeconds else unixSeconds * 1000L
    return SimpleDateFormat("yyyy-MM-dd", Locale.US).format(Date(millis))
}
