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
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import com.kray7erld.tide07.ui.model.PerAppProxyConfig
import com.kray7erld.tide07.ui.model.PerAppProxyMode
import com.kray7erld.tide07.ui.state.TideViewModel
import com.kray7erld.tide07.ui.theme.TideCard
import com.kray7erld.tide07.ui.theme.TideColors
import com.kray7erld.tide07.ui.theme.TideGhostButton
import com.kray7erld.tide07.ui.theme.TideHairline
import com.kray7erld.tide07.ui.theme.TidePill
import com.kray7erld.tide07.ui.theme.TidePrimaryButton
import com.kray7erld.tide07.ui.theme.TideRadii
import com.kray7erld.tide07.ui.theme.TideSectionHeader
import com.kray7erld.tide07.ui.theme.TideSwitch
import com.kray7erld.tide07.ui.theme.TideText
import com.kray7erld.tide07.ui.theme.TideTextField
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext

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
        modifier = Modifier.fillMaxSize(),
        contentPadding = PaddingValues(horizontal = 14.dp, vertical = 14.dp),
        verticalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        // 01. Network & Routing
        item(key = "routing") {
            TideCard {
                TideSectionHeader(index = "01", title = "NETWORK & ROUTING")
                Spacer(Modifier.height(10.dp))
                Row(
                    modifier = Modifier.fillMaxWidth(),
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.SpaceBetween,
                ) {
                    Column(modifier = Modifier.weight(1f)) {
                        Text(text = "启用 IPv6 隧道", style = TideText.Body)
                        Text(text = "为 TUN 接口分配 IPv6 路由与 DNS 解析", style = TideText.Caption)
                    }
                    Spacer(Modifier.width(12.dp))
                    TideSwitch(
                        checked = snapshot.settings.ipv6Enabled,
                        onCheckedChange = viewModel::setIpv6,
                    )
                }

                Spacer(Modifier.height(10.dp))
                TideHairline()
                Spacer(Modifier.height(10.dp))

                Row(
                    modifier = Modifier.fillMaxWidth(),
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.SpaceBetween,
                ) {
                    Column(modifier = Modifier.weight(1f)) {
                        Text(text = "个人分流规则", style = TideText.Body)
                        Text(
                            text = "直连 ${snapshot.settings.directRules.size} 条 · 代理 ${snapshot.settings.proxyRules.size} 条",
                            style = TideText.Caption,
                        )
                    }
                    TideGhostButton(
                        text = "EDIT RULES",
                        onClick = { showRulesDialog = true },
                        modifier = Modifier.height(30.dp),
                    )
                }
            }
        }

        // 02. Per-App Proxy (TunPlan)
        item(key = "per_app") {
            TideCard {
                TideSectionHeader(index = "02", title = "PER-APP PROXY (TUN)")
                Spacer(Modifier.height(10.dp))
                Row(
                    modifier = Modifier.fillMaxWidth(),
                    horizontalArrangement = Arrangement.spacedBy(6.dp),
                ) {
                    PerAppProxyMode.entries.forEach { mode ->
                        TidePill(
                            text = mode.label,
                            selected = perAppConfig.mode == mode,
                            onClick = {
                                if (mode == PerAppProxyMode.ONLY && perAppConfig.packages.isEmpty()) {
                                    pendingPerAppMode = PerAppProxyMode.ONLY
                                    showPerAppDialog = true
                                } else {
                                    viewModel.updatePerAppConfig(perAppConfig.copy(mode = mode))
                                    viewModel.toast("分应用模式已设为「${mode.label}」，重连 VPN 后生效")
                                }
                            },
                            modifier = Modifier.weight(1f),
                        )
                    }
                }
                if (perAppConfig.mode != PerAppProxyMode.ALL) {
                    Spacer(Modifier.height(10.dp))
                    Row(
                        modifier = Modifier.fillMaxWidth(),
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.SpaceBetween,
                    ) {
                        Text(
                            text = "已选择 ${perAppConfig.packages.size} 个应用（重连隧道生效）",
                            style = TideText.Caption,
                        )
                        TideGhostButton(
                            text = "SELECT APPS",
                            onClick = { showPerAppDialog = true },
                            accent = true,
                            modifier = Modifier.height(30.dp),
                        )
                    }
                }
            }
        }

        // 03. Geo Database Assets
        item(key = "geo") {
            TideCard {
                TideSectionHeader(index = "03", title = "GEO ROUTING ASSETS")
                Spacer(Modifier.height(10.dp))
                Row(
                    modifier = Modifier.fillMaxWidth(),
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.SpaceBetween,
                ) {
                    Column(modifier = Modifier.weight(1f)) {
                        val mmdb = if (snapshot.geo.mmdbPresent) "READY" else "MISSING"
                        val gs = if (snapshot.geo.geositePresent) "READY" else "MISSING"
                        Text(
                            text = "Country.mmdb: $mmdb · GeoSite.dat: $gs",
                            style = TideText.Mono,
                        )
                        if (snapshot.geo.pendingRestart) {
                            Text(
                                text = "已下载新版本，重启隧道后生效",
                                style = TideText.Caption.copy(color = TideColors.Warning),
                            )
                        }
                    }
                    Spacer(Modifier.width(8.dp))
                    TideGhostButton(
                        text = if (busyAction == "checkAndUpdateGeo") "UPDATING..." else "UPDATE GEO",
                        onClick = viewModel::checkAndUpdateGeo,
                        enabled = busyAction != "checkAndUpdateGeo",
                        accent = true,
                        modifier = Modifier.height(30.dp),
                    )
                }
            }
        }

        // 04. Android Keep-Alive & System Permissions
        item(key = "system") {
            TideCard {
                TideSectionHeader(index = "04", title = "ANDROID SYSTEM & KEEP-ALIVE")
                Spacer(Modifier.height(8.dp))
                Text(
                    text = "建议开启“不受电池限制”或在最近任务锁定 Tide07，避免系统一键清理撤权；同时可在下拉通知栏添加「Tide07」快捷开关磁贴。",
                    style = TideText.BodyMuted,
                )
                Spacer(Modifier.height(10.dp))
                Row(
                    modifier = Modifier.fillMaxWidth(),
                    horizontalArrangement = Arrangement.spacedBy(8.dp),
                ) {
                    TideGhostButton(
                        text = "电池优化设置",
                        onClick = { openBatteryOptimizationSettings(context) },
                        modifier = Modifier.weight(1f).height(32.dp),
                    )
                    TideGhostButton(
                        text = "系统 VPN 设置",
                        onClick = { openVpnSettings(context) },
                        modifier = Modifier.weight(1f).height(32.dp),
                    )
                }
                Spacer(Modifier.height(8.dp))
                TideGhostButton(
                    text = "前台服务通知管理",
                    onClick = { openNotificationSettings(context) },
                    modifier = Modifier.fillMaxWidth().height(32.dp),
                )
            }
        }

        // 05. Colophon
        item(key = "colophon") {
            TideCard(backgroundColor = TideColors.Darkroom) {
                TideSectionHeader(index = "05", title = "COLOPHON")
                Spacer(Modifier.height(8.dp))
                Text(text = "TIDE / 07 · ANDROID", style = TideText.Masthead)
                Spacer(Modifier.height(4.dp))
                Text(
                    text = "Version ${snapshot.appVersion} · SDK ${snapshot.sdkInt.takeIf { it > 0 } ?: Build.VERSION.SDK_INT} · Dual-Process (:vpn) · arm64-v8a 16KB",
                    style = TideText.Caption,
                )
                Spacer(Modifier.height(4.dp))
                Text(
                    text = "Core: tide07-core (Rust) + Concord C ABI · UI: Jetpack Compose Darkroom Swiss",
                    style = TideText.Caption,
                )
            }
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
                viewModel.toast("已保存 ${updated.packages.size} 个应用规则，重连 VPN 后生效")
            },
        )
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
        containerColor = TideColors.Surface,
        shape = TideRadii.Modal,
        title = { Text(text = "个人分流规则（每行一条域名）", style = TideText.Title) },
        text = {
            Column(verticalArrangement = Arrangement.spacedBy(10.dp)) {
                Text(text = "DIRECT RULES（直连白名单）", style = TideText.Caption)
                TideTextField(
                    value = directText,
                    onValueChange = { directText = it },
                    placeholder = "example.cn",
                    singleLine = false,
                    modifier = Modifier.height(92.dp),
                )
                Text(text = "PROXY RULES（强制代理）", style = TideText.Caption)
                TideTextField(
                    value = proxyText,
                    onValueChange = { proxyText = it },
                    placeholder = "openai.com",
                    singleLine = false,
                    modifier = Modifier.height(92.dp),
                )
            }
        },
        confirmButton = {
            TidePrimaryButton(
                text = "SAVE",
                onClick = {
                    val d = directText.lines().map { it.trim() }.filter { it.isNotEmpty() }.distinct()
                    val p = proxyText.lines().map { it.trim() }.filter { it.isNotEmpty() }.distinct()
                    onSave(d, p)
                },
            )
        },
        dismissButton = {
            TideGhostButton(text = "CANCEL", onClick = onDismiss)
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
        }.sortedWith(compareByDescending<InstalledAppEntry> { selected.contains(it.packageName) }.thenBy { it.label.lowercase() })
    }

    AlertDialog(
        onDismissRequest = onDismiss,
        containerColor = TideColors.Surface,
        shape = TideRadii.Modal,
        title = {
            Text(
                text = "${config.mode.label}（已选 ${selected.size}）",
                style = TideText.Title,
            )
        },
        text = {
            Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
                TideTextField(
                    value = search,
                    onValueChange = { search = it },
                    placeholder = "搜索应用名或包名...",
                )
                Row(
                    modifier = Modifier.fillMaxWidth(),
                    horizontalArrangement = Arrangement.SpaceBetween,
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    TidePill(
                        text = if (showSystem) "隐藏系统应用" else "显示系统应用",
                        selected = showSystem,
                        onClick = { showSystem = !showSystem },
                    )
                    TideGhostButton(
                        text = "清空",
                        onClick = { selected = emptySet() },
                        modifier = Modifier.height(28.dp),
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
                                    checkedColor = TideColors.Accent,
                                    checkmarkColor = TideColors.AccentInk,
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
            TidePrimaryButton(
                text = "SAVE",
                enabled = allowSave,
                onClick = { onSave(config.copy(packages = selected)) },
            )
        },
        dismissButton = {
            TideGhostButton(text = "CANCEL", onClick = onDismiss)
        },
    )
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
