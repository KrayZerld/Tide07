package com.kray7erld.tide07.ui.channels

import android.content.Context
import android.content.Intent
import android.content.pm.ApplicationInfo
import android.content.pm.PackageManager
import android.net.Uri
import android.os.Build
import android.provider.Settings
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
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
import androidx.compose.foundation.lazy.items
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.outlined.NorthEast
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.Checkbox
import androidx.compose.material3.CheckboxDefaults
import androidx.compose.material3.Icon
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import com.kray7erld.tide07.ui.model.PerAppProxyConfig
import com.kray7erld.tide07.ui.model.PerAppProxyMode
import com.kray7erld.tide07.ui.model.TideFormat
import com.kray7erld.tide07.ui.state.TideViewModel
import com.kray7erld.tide07.ui.theme.TideColors
import com.kray7erld.tide07.ui.theme.TideEditorialTrigger
import com.kray7erld.tide07.ui.theme.TideHairline
import com.kray7erld.tide07.ui.theme.TideInlineSwitch
import com.kray7erld.tide07.ui.theme.TideRadii
import com.kray7erld.tide07.ui.theme.TideText
import com.kray7erld.tide07.ui.theme.TideTextField
import com.kray7erld.tide07.ui.theme.TideUnderlineSearchField
import com.kray7erld.tide07.ui.theme.TideUnderlineTab
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import java.text.SimpleDateFormat
import java.util.Date
import java.util.Locale

@Composable
fun ConfigsChannel(viewModel: TideViewModel) {
    val snapshot by viewModel.snapshot.collectAsStateWithLifecycle()
    val perAppConfig by viewModel.perAppConfig.collectAsStateWithLifecycle()
    val busyAction by viewModel.busyAction.collectAsStateWithLifecycle()
    val context = LocalContext.current

    var showRulesDialog by rememberSaveable { mutableStateOf(false) }
    var showPerAppDialog by rememberSaveable { mutableStateOf(false) }
    var pendingPerAppMode by remember { mutableStateOf<PerAppProxyMode?>(null) }

    LazyColumn(
        modifier = Modifier
            .fillMaxSize()
            .background(TideColors.Bg),
        contentPadding = PaddingValues(horizontal = 18.dp, vertical = 12.dp),
    ) {
        // 01. Network
        item(key = "routing") {
            SectionTitle(title = "网络")
            Row(
                modifier = Modifier
                    .fillMaxWidth()
                    .defaultMinSize(minHeight = 50.dp)
                    .padding(vertical = 8.dp),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.SpaceBetween,
            ) {
                Text(text = "IPv6 隧道", style = TideText.Body)
                TideInlineSwitch(
                    checked = snapshot.settings.ipv6Enabled,
                    onCheckedChange = viewModel::setIpv6,
                )
            }
            TideHairline()

            val ruleCount = snapshot.settings.directRules.size + snapshot.settings.proxyRules.size
            SimpleNavRow(
                title = "个人分流规则",
                value = if (ruleCount > 0) "$ruleCount 条" else "未配置",
                onClick = { showRulesDialog = true },
            )
            TideHairline()
            Spacer(Modifier.height(16.dp))
        }

        // 02. Per-App Proxy
        item(key = "per_app") {
            SectionTitle(title = "分应用代理")
            Row(
                modifier = Modifier.fillMaxWidth(),
                horizontalArrangement = Arrangement.spacedBy(18.dp),
            ) {
                PerAppProxyMode.entries.forEach { mode ->
                    val shortLabel = when (mode) {
                        PerAppProxyMode.ALL -> "全部"
                        PerAppProxyMode.BYPASS -> "绕过所选"
                        PerAppProxyMode.ONLY -> "仅代理所选"
                    }
                    TideUnderlineTab(
                        text = shortLabel,
                        selected = perAppConfig.mode == mode,
                        onClick = {
                            if (mode == PerAppProxyMode.ONLY && perAppConfig.packages.isEmpty()) {
                                pendingPerAppMode = PerAppProxyMode.ONLY
                                showPerAppDialog = true
                            } else {
                                viewModel.updatePerAppConfig(perAppConfig.copy(mode = mode))
                                viewModel.toast("重连 VPN 后生效")
                            }
                        },
                    )
                }
            }
            TideHairline()
            if (perAppConfig.mode != PerAppProxyMode.ALL) {
                SimpleNavRow(
                    title = "应用名单",
                    value = "已选 ${perAppConfig.packages.size} 个",
                    onClick = { showPerAppDialog = true },
                )
                TideHairline()
            }
            Spacer(Modifier.height(16.dp))
        }

        // 03. Geo Resources
        item(key = "geo") {
            val updating = busyAction == "checkAndUpdateGeo"
            Row(
                modifier = Modifier
                    .fillMaxWidth()
                    .padding(bottom = 6.dp),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.SpaceBetween,
            ) {
                Text(
                    text = if (snapshot.geo.pendingRestart) "路由数据 · 重启生效" else "路由数据",
                    style = TideText.Caption,
                )
                TideEditorialTrigger(
                    text = if (updating) "更新中…" else "更新",
                    onClick = viewModel::checkAndUpdateGeo,
                    enabled = !updating,
                )
            }
            TideHairline()
            GeoAssetRow(
                fileName = "Country.mmdb",
                present = snapshot.geo.mmdbPresent,
                sizeBytes = snapshot.geo.mmdbSizeBytes,
                updatedAtMs = snapshot.geo.mmdbUpdatedAtMs ?: snapshot.geo.lastUpdatedAt,
            )
            TideHairline()
            GeoAssetRow(
                fileName = "GeoSite.dat",
                present = snapshot.geo.geositePresent,
                sizeBytes = snapshot.geo.geositeSizeBytes,
                updatedAtMs = snapshot.geo.geositeUpdatedAtMs ?: snapshot.geo.lastUpdatedAt,
            )
            TideHairline()
            Spacer(Modifier.height(16.dp))
        }

        // 04. Android System
        item(key = "system") {
            SectionTitle(title = "系统")
            SimpleNavRow(
                title = "电池优化设置",
                value = "",
                onClick = { openBatteryOptimizationSettings(context) },
            )
            TideHairline()
            SimpleNavRow(
                title = "系统 VPN 设置",
                value = "",
                onClick = { openVpnSettings(context) },
            )
            TideHairline()
            SimpleNavRow(
                title = "通知管理",
                value = "",
                onClick = { openNotificationSettings(context) },
            )
            TideHairline()
        }
    }

    if (showRulesDialog) {
        PersonalRulesDialog(
            initialDirect = snapshot.settings.directRules,
            initialProxy = snapshot.settings.proxyRules,
            onDismiss = { showRulesDialog = false },
            onSave = { direct, proxy ->
                viewModel.setPersonalRules(direct, proxy)
                showRulesDialog = false
            },
        )
    }

    if (showPerAppDialog) {
        val editingConfig = pendingPerAppMode?.let { perAppConfig.copy(mode = it) } ?: perAppConfig
        PerAppSelectorDialog(
            config = editingConfig,
            onDismiss = {
                pendingPerAppMode = null
                showPerAppDialog = false
            },
            onSave = { updated ->
                viewModel.updatePerAppConfig(updated)
                pendingPerAppMode = null
                showPerAppDialog = false
                viewModel.toast("已保存 ${updated.packages.size} 个应用，重连生效")
            },
        )
    }
}

@Composable
private fun SectionTitle(title: String) {
    Text(
        text = title,
        style = TideText.Caption,
        modifier = Modifier.padding(bottom = 8.dp),
    )
    TideHairline()
}

@Composable
private fun SimpleNavRow(
    title: String,
    value: String,
    onClick: () -> Unit,
) {
    Row(
        modifier = Modifier
            .fillMaxWidth()
            .defaultMinSize(minHeight = 50.dp)
            .clickable(onClick = onClick)
            .padding(vertical = 10.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.SpaceBetween,
    ) {
        Text(text = title, style = TideText.Body)
        Row(
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(6.dp),
        ) {
            if (value.isNotBlank()) {
                Text(text = value, style = TideText.Caption.copy(color = TideColors.InkSecondary))
            }
            Icon(
                imageVector = Icons.Outlined.NorthEast,
                contentDescription = null,
                tint = TideColors.InkMuted,
                modifier = Modifier.size(13.dp),
            )
        }
    }
}

@Composable
private fun GeoAssetRow(
    fileName: String,
    present: Boolean,
    sizeBytes: Long,
    updatedAtMs: Long?,
) {
    Row(
        modifier = Modifier
            .fillMaxWidth()
            .defaultMinSize(minHeight = 48.dp)
            .padding(vertical = 10.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.SpaceBetween,
    ) {
        Text(
            text = fileName,
            style = TideText.Mono.copy(fontWeight = FontWeight.Medium, color = TideColors.Ink),
        )
        Spacer(Modifier.width(12.dp))
        Row(
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(6.dp),
        ) {
            val statusLabel = when {
                !present -> "缺失"
                sizeBytes > 0L -> TideFormat.bytes(sizeBytes)
                else -> "就绪"
            }
            Text(
                text = statusLabel,
                style = TideText.Mono.copy(
                    color = if (present) TideColors.InkSecondary else TideColors.Warning,
                ),
            )
            if (present && updatedAtMs != null && updatedAtMs > 0L) {
                Text(text = "·", style = TideText.Caption.copy(color = TideColors.RuleStrong))
                Text(text = formatGeoTime(updatedAtMs), style = TideText.Caption)
            }
        }
    }
}

@Composable
private fun PersonalRulesDialog(
    initialDirect: List<String>,
    initialProxy: List<String>,
    onDismiss: () -> Unit,
    onSave: (List<String>, List<String>) -> Unit,
) {
    var directText by rememberSaveable { mutableStateOf(initialDirect.joinToString("\n")) }
    var proxyText by rememberSaveable { mutableStateOf(initialProxy.joinToString("\n")) }

    AlertDialog(
        onDismissRequest = onDismiss,
        containerColor = TideColors.Bg,
        shape = TideRadii.Modal,
        title = { Text(text = "个人分流规则", style = TideText.Title) },
        text = {
            Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
                Text(text = "始终直连（每行一条）", style = TideText.Caption)
                TideTextField(
                    value = directText,
                    onValueChange = { directText = it },
                    placeholder = "company.internal\n192.168.50.0/24",
                    singleLine = false,
                    modifier = Modifier.height(92.dp),
                )
                Text(text = "始终代理（每行一条）", style = TideText.Caption)
                TideTextField(
                    value = proxyText,
                    onValueChange = { proxyText = it },
                    placeholder = "example.org\nopenai.com",
                    singleLine = false,
                    modifier = Modifier.height(92.dp),
                )
            }
        },
        confirmButton = {
            TideEditorialTrigger(
                text = "保存",
                active = true,
                underlined = false,
                onClick = {
                    val d = directText.lines().map { it.trim() }.filter { it.isNotEmpty() }.distinct()
                    val p = proxyText.lines().map { it.trim() }.filter { it.isNotEmpty() }.distinct()
                    onSave(d, p)
                },
            )
        },
        dismissButton = {
            TideEditorialTrigger(text = "取消", underlined = false, onClick = onDismiss)
        },
    )
}

private data class InstalledAppEntry(
    val packageName: String,
    val label: String,
    val isSystem: Boolean,
)

@Composable
private fun PerAppSelectorDialog(
    config: PerAppProxyConfig,
    onDismiss: () -> Unit,
    onSave: (PerAppProxyConfig) -> Unit,
) {
    val context = LocalContext.current
    var apps by remember { mutableStateOf<List<InstalledAppEntry>>(emptyList()) }
    var search by rememberSaveable { mutableStateOf("") }
    var showSystem by rememberSaveable { mutableStateOf(false) }
    var selected by remember { mutableStateOf(config.packages) }

    LaunchedEffect(Unit) {
        apps = withContext(Dispatchers.IO) {
            val pm = context.packageManager
            val selfPkg = context.packageName
            val list = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
                pm.getInstalledApplications(PackageManager.ApplicationInfoFlags.of(0))
            } else {
                @Suppress("DEPRECATION")
                pm.getInstalledApplications(0)
            }
            list.asSequence()
                .filter { it.packageName != selfPkg }
                .map { info ->
                    InstalledAppEntry(
                        packageName = info.packageName,
                        label = runCatching { pm.getApplicationLabel(info).toString() }.getOrDefault(info.packageName),
                        isSystem = (info.flags and ApplicationInfo.FLAG_SYSTEM) != 0,
                    )
                }
                .sortedBy { it.label.lowercase() }
                .toList()
        }
    }

    val visible = remember(apps, search, showSystem, selected) {
        val q = search.trim()
        apps.filter { app ->
            val matchSys = showSystem || !app.isSystem || selected.contains(app.packageName)
            val matchQuery = q.isEmpty() ||
                app.label.contains(q, ignoreCase = true) ||
                app.packageName.contains(q, ignoreCase = true)
            matchSys && matchQuery
        }.sortedWith(
            compareByDescending<InstalledAppEntry> { selected.contains(it.packageName) }
                .thenBy { it.label.lowercase() },
        )
    }

    AlertDialog(
        onDismissRequest = onDismiss,
        containerColor = TideColors.Bg,
        shape = TideRadii.Modal,
        title = { Text(text = "${config.mode.label}（${selected.size}）", style = TideText.Title) },
        text = {
            Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                TideUnderlineSearchField(
                    value = search,
                    onValueChange = { search = it },
                    placeholder = "搜索应用…",
                )
                Row(
                    modifier = Modifier.fillMaxWidth(),
                    horizontalArrangement = Arrangement.SpaceBetween,
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    TideEditorialTrigger(
                        text = if (showSystem) "隐藏系统" else "显示系统",
                        active = showSystem,
                        underlined = false,
                        onClick = { showSystem = !showSystem },
                    )
                    TideEditorialTrigger(
                        text = "清空",
                        onClick = { selected = emptySet() },
                        enabled = selected.isNotEmpty(),
                    )
                }
                LazyColumn(
                    modifier = Modifier
                        .fillMaxWidth()
                        .height(300.dp)
                        .clip(TideRadii.Control)
                        .background(TideColors.Darkroom)
                        .border(1.dp, TideColors.Rule, TideRadii.Control),
                ) {
                    items(visible, key = { it.packageName }) { app ->
                        val checked = selected.contains(app.packageName)
                        Row(
                            modifier = Modifier
                                .fillMaxWidth()
                                .clickable {
                                    selected = if (checked) selected - app.packageName else selected + app.packageName
                                }
                                .padding(horizontal = 10.dp, vertical = 6.dp),
                            verticalAlignment = Alignment.CenterVertically,
                        ) {
                            Checkbox(
                                checked = checked,
                                onCheckedChange = {
                                    selected = if (it) selected + app.packageName else selected - app.packageName
                                },
                                colors = CheckboxDefaults.colors(
                                    checkedColor = TideColors.BrandSignal,
                                    checkmarkColor = TideColors.Ink,
                                    uncheckedColor = TideColors.InkMuted,
                                ),
                            )
                            Column(modifier = Modifier.weight(1f)) {
                                Text(
                                    text = app.label,
                                    style = TideText.Body,
                                    maxLines = 1,
                                    overflow = TextOverflow.Ellipsis,
                                )
                                Text(
                                    text = app.packageName,
                                    style = TideText.Caption,
                                    maxLines = 1,
                                    overflow = TextOverflow.Ellipsis,
                                )
                            }
                        }
                    }
                }
            }
        },
        confirmButton = {
            val allowSave = config.mode != PerAppProxyMode.ONLY || selected.isNotEmpty()
            TideEditorialTrigger(
                text = "保存",
                enabled = allowSave,
                active = allowSave,
                underlined = false,
                onClick = { onSave(config.copy(packages = selected)) },
            )
        },
        dismissButton = {
            TideEditorialTrigger(text = "取消", underlined = false, onClick = onDismiss)
        },
    )
}

private fun formatGeoTime(unix: Long): String {
    val millis = if (unix > 1_000_000_000_000L) unix else unix * 1000L
    return SimpleDateFormat("MM-dd HH:mm", Locale.US).format(Date(millis))
}

private fun openBatteryOptimizationSettings(context: Context) {
    val intent = Intent(Settings.ACTION_IGNORE_BATTERY_OPTIMIZATION_SETTINGS)
        .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
    runCatching { context.startActivity(intent) }.onFailure {
        val fallback = Intent(Settings.ACTION_APPLICATION_DETAILS_SETTINGS).apply {
            data = Uri.fromParts("package", context.packageName, null)
            addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
        }
        runCatching { context.startActivity(fallback) }
    }
}

private fun openVpnSettings(context: Context) {
    val intent = Intent(Settings.ACTION_VPN_SETTINGS).addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
    runCatching { context.startActivity(intent) }
}

private fun openNotificationSettings(context: Context) {
    val intent = Intent(Settings.ACTION_APP_NOTIFICATION_SETTINGS).apply {
        putExtra(Settings.EXTRA_APP_PACKAGE, context.packageName)
        addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
    }
    runCatching { context.startActivity(intent) }
}
