package com.kray7erld.tide07.ui.channels

import android.content.Context
import android.content.Intent
import android.content.pm.ApplicationInfo
import android.content.pm.PackageManager
import android.graphics.Bitmap
import android.graphics.Canvas
import android.net.Uri
import android.os.Build
import android.os.PowerManager
import android.provider.Settings
import android.util.LruCache
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.animation.animateColorAsState
import androidx.compose.animation.core.animateDpAsState
import androidx.compose.animation.core.tween
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.interaction.MutableInteractionSource
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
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
import androidx.compose.foundation.layout.offset
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.selection.selectable
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.foundation.verticalScroll
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.outlined.ChevronRight
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.Checkbox
import androidx.compose.material3.CheckboxDefaults
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.FilledTonalButton
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.Surface
import androidx.compose.material3.Switch
import androidx.compose.material3.SwitchDefaults
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.material3.rememberModalBottomSheetState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.produceState
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.Saver
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.ImageBitmap
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.hapticfeedback.HapticFeedbackType
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalHapticFeedback
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.window.Dialog
import androidx.lifecycle.Lifecycle
import androidx.lifecycle.LifecycleEventObserver
import androidx.lifecycle.compose.LocalLifecycleOwner
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import com.kray7erld.tide07.ui.components.M3FilterChip
import com.kray7erld.tide07.ui.components.M3SearchField
import com.kray7erld.tide07.ui.model.PerAppProxyConfig
import com.kray7erld.tide07.ui.model.PerAppProxyMode
import com.kray7erld.tide07.ui.model.ThemeMode
import com.kray7erld.tide07.ui.model.TideFormat
import com.kray7erld.tide07.ui.shell.FloatingNavClearance
import com.kray7erld.tide07.ui.state.AppUpdateInfo
import com.kray7erld.tide07.ui.state.TideViewModel
import com.kray7erld.tide07.ui.theme.TideMotion
import com.kray7erld.tide07.ui.theme.TideRadii
import com.kray7erld.tide07.ui.theme.TideText
import com.kray7erld.tide07.ui.theme.TideTheme
import java.text.SimpleDateFormat
import java.util.Date
import java.util.Locale
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext

@Composable
fun ConfigsChannel(
    viewModel: TideViewModel,
    onScrollStateChanged: (Boolean) -> Unit = {},
) {
    val cs = MaterialTheme.colorScheme
    val haptic = LocalHapticFeedback.current
    val snapshot by viewModel.snapshot.collectAsStateWithLifecycle()
    val savingRules by viewModel.savingRules.collectAsStateWithLifecycle()
    val savingPerApp by viewModel.savingPerApp.collectAsStateWithLifecycle()
    val perAppConfig by viewModel.perAppConfig.collectAsStateWithLifecycle()
    val appearance by viewModel.appearance.collectAsStateWithLifecycle()
    val updating by viewModel.updatingGeo.collectAsStateWithLifecycle()
    val exportingLogs by viewModel.exportingLogs.collectAsStateWithLifecycle()
    val checkingUpdate by viewModel.checkingUpdate.collectAsStateWithLifecycle()
    val appUpdate by viewModel.appUpdate.collectAsStateWithLifecycle()
    val context = LocalContext.current
    val lifecycleOwner = LocalLifecycleOwner.current
    var batteryUnrestricted by remember(context) {
        mutableStateOf(context.isBatteryOptimizationIgnored())
    }
    DisposableEffect(lifecycleOwner, context) {
        val observer = LifecycleEventObserver { _, event ->
            if (event == Lifecycle.Event.ON_RESUME) {
                batteryUnrestricted = context.isBatteryOptimizationIgnored()
            }
        }
        lifecycleOwner.lifecycle.addObserver(observer)
        onDispose { lifecycleOwner.lifecycle.removeObserver(observer) }
    }
    val currentVersion = remember(context, snapshot.appVersion) {
        snapshot.appVersion.ifBlank {
            runCatching {
                context.packageManager.getPackageInfo(context.packageName, 0).versionName.orEmpty()
            }.getOrDefault("")
        }
    }
    val exportLogsLauncher = rememberLauncherForActivityResult(
        contract = ActivityResultContracts.CreateDocument("text/plain"),
    ) { uri ->
        if (uri != null) viewModel.exportLogsToUri(uri)
    }

    var showRulesDialog by rememberSaveable { mutableStateOf(false) }
    var showPerAppDialog by rememberSaveable { mutableStateOf(false) }
    var activePerAppTab by rememberSaveable { mutableStateOf(PerAppProxyMode.BYPASS) }

    val listState = rememberLazyListState()
    val isScrolled by remember {
        derivedStateOf { listState.firstVisibleItemIndex > 0 || listState.firstVisibleItemScrollOffset > 0 }
    }
    LaunchedEffect(isScrolled) {
        onScrollStateChanged(isScrolled)
    }

    LazyColumn(
        state = listState,
        modifier = Modifier
            .fillMaxSize()
            .background(cs.surface)
            .windowInsetsPadding(WindowInsets.navigationBars),
        contentPadding = PaddingValues(
            start = 16.dp,
            end = 16.dp,
            top = 8.dp,
            bottom = FloatingNavClearance + 16.dp,
        ),
        verticalArrangement = Arrangement.spacedBy(12.dp),
    ) {
        // 01. Network Group
        item(key = "routing") {
            ConfigSectionCard(title = "网络") {
                Row(
                    modifier = Modifier
                        .fillMaxWidth()
                        .defaultMinSize(minHeight = 56.dp)
                        .padding(horizontal = 16.dp, vertical = 8.dp),
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.SpaceBetween,
                ) {
                    Text(text = "IPv6 隧道", style = TideText.BodyMedium.copy(color = cs.onSurface))
                    Switch(
                        checked = snapshot.settings.ipv6Enabled,
                        onCheckedChange = {
                            haptic.performHapticFeedback(HapticFeedbackType.TextHandleMove)
                            viewModel.setIpv6(it)
                        },
                        colors = SwitchDefaults.colors(
                            checkedThumbColor = cs.onPrimary,
                            checkedTrackColor = cs.primary,
                            checkedBorderColor = Color.Transparent,
                            uncheckedThumbColor = cs.onSurfaceVariant,
                            uncheckedTrackColor = cs.surfaceContainerHigh,
                            uncheckedBorderColor = Color.Transparent,
                        ),
                    )
                }

                HorizontalDivider(
                    modifier = Modifier.padding(horizontal = 16.dp),
                    thickness = 1.dp,
                    color = cs.outlineVariant,
                )

                val ruleCount = snapshot.settings.directRules.size + snapshot.settings.proxyRules.size
                ConfigNavRow(
                    title = "个人分流规则",
                    value = if (ruleCount > 0) "$ruleCount 条" else "未配置",
                    onClick = { if (!savingRules) showRulesDialog = true },
                )
            }
        }

        // 02. Per-App Proxy Group (Both bypass and always-proxy lists are active simultaneously)
        item(key = "per_app") {
            ConfigSectionCard(title = "分应用代理") {
                Box(
                    modifier = Modifier
                        .fillMaxWidth()
                        .padding(horizontal = 16.dp, vertical = 12.dp),
                ) {
                    PerAppSegmentedPill(
                        selected = activePerAppTab,
                        onSelect = { mode ->
                            if (mode == activePerAppTab) return@PerAppSegmentedPill
                            haptic.performHapticFeedback(HapticFeedbackType.TextHandleMove)
                            activePerAppTab = mode
                        },
                    )
                }

                HorizontalDivider(
                    modifier = Modifier.padding(horizontal = 16.dp),
                    thickness = 1.dp,
                    color = cs.outlineVariant,
                )
                val activeBypass = snapshot.settings.bypassApps.ifEmpty {
                    perAppConfig.bypassPackages.toList()
                }
                val activeCount = when (activePerAppTab) {
                    PerAppProxyMode.BYPASS -> activeBypass.size
                    PerAppProxyMode.ONLY -> snapshot.settings.alwaysProxyApps.size
                }
                ConfigNavRow(
                    title = "应用名单",
                    value = when {
                        savingPerApp -> "保存中…"
                        activeCount > 0 -> "已选 $activeCount 个"
                        else -> "未配置"
                    },
                    onClick = { if (!savingPerApp) showPerAppDialog = true },
                )
                if (perAppConfig.legacyOnlyMode) {
                    HorizontalDivider(
                        modifier = Modifier.padding(horizontal = 16.dp),
                        thickness = 1.dp,
                        color = cs.outlineVariant,
                    )
                    Text(
                        text = "当前兼容旧版「仅代理所选」白名单，保存任一名单后将切换为双名单规则",
                        style = TideText.LabelMedium.copy(color = cs.onSurfaceVariant),
                        modifier = Modifier.padding(horizontal = 16.dp, vertical = 10.dp),
                    )
                }
            }
        }

        // 03. Geo Resources Group
        item(key = "geo") {
            ConfigSectionCard(
                title = if (snapshot.geo.pendingRestart) "路由数据 · 重启生效" else "路由数据",
                trailing = {
                    FilledTonalButton(
                        onClick = viewModel::checkAndUpdateGeo,
                        enabled = !updating,
                        shape = TideRadii.Pill,
                        contentPadding = PaddingValues(horizontal = 14.dp, vertical = 4.dp),
                        colors = ButtonDefaults.filledTonalButtonColors(
                            containerColor = cs.primaryContainer,
                            contentColor = cs.onPrimaryContainer,
                        ),
                    ) {
                        Text(
                            text = if (updating) "更新中…" else "更新",
                            style = TideText.LabelMedium.copy(color = cs.onPrimaryContainer),
                        )
                    }
                },
            ) {
                GeoAssetRow(
                    fileName = "Country.mmdb",
                    present = snapshot.geo.mmdbPresent,
                    sizeBytes = snapshot.geo.mmdbSizeBytes,
                    updatedAtMs = snapshot.geo.mmdbUpdatedAtMs ?: snapshot.geo.lastUpdatedAt,
                )
                HorizontalDivider(
                    modifier = Modifier.padding(horizontal = 16.dp),
                    thickness = 1.dp,
                    color = cs.outlineVariant,
                )
                GeoAssetRow(
                    fileName = "GeoSite.dat",
                    present = snapshot.geo.geositePresent,
                    sizeBytes = snapshot.geo.geositeSizeBytes,
                    updatedAtMs = snapshot.geo.geositeUpdatedAtMs ?: snapshot.geo.lastUpdatedAt,
                )
                HorizontalDivider(Modifier.padding(horizontal = 16.dp), thickness = 1.dp, color = cs.outlineVariant)
                val geo = snapshot.geo
                GeoAssetRow(
                    fileName = "ruleset.yaml",
                    present = geo.rulesetPresent,
                    sizeBytes = geo.rulesetSizeBytes,
                    updatedAtMs = geo.rulesetUpdatedAtMs,
                    detail = if (geo.rulesetRevision != null && geo.rulesetRuleCount != null) {
                        "r${geo.rulesetRevision} · ${geo.rulesetRuleCount} 条"
                    } else "规则信息不可用",
                )
            }
        }

        // 04. Appearance Group
        item(key = "appearance") {
            ConfigSectionCard(title = "外观") {
                Box(
                    modifier = Modifier
                        .fillMaxWidth()
                        .padding(horizontal = 16.dp, vertical = 12.dp),
                ) {
                    ThemeModeSegmentedPill(
                        selected = appearance.themeMode,
                        onSelect = { mode ->
                            haptic.performHapticFeedback(HapticFeedbackType.TextHandleMove)
                            viewModel.setThemeMode(mode)
                        },
                    )
                }

                if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.S) {
                    HorizontalDivider(
                        modifier = Modifier.padding(horizontal = 16.dp),
                        thickness = 1.dp,
                        color = cs.outlineVariant,
                    )
                    Row(
                        modifier = Modifier
                            .fillMaxWidth()
                            .defaultMinSize(minHeight = 56.dp)
                            .padding(horizontal = 16.dp, vertical = 8.dp),
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.SpaceBetween,
                    ) {
                        Column(modifier = Modifier.weight(1f).padding(end = 12.dp)) {
                            Text(
                                text = "壁纸动态取色",
                                style = TideText.BodyMedium.copy(color = cs.onSurface),
                            )
                            Text(
                                text = "使用 Material You 系统配色方案",
                                style = TideText.LabelMedium.copy(color = cs.onSurfaceVariant),
                            )
                        }
                        Switch(
                            checked = appearance.dynamicColor,
                            onCheckedChange = {
                                haptic.performHapticFeedback(HapticFeedbackType.TextHandleMove)
                                viewModel.setDynamicColor(it)
                            },
                            colors = SwitchDefaults.colors(
                                checkedThumbColor = cs.onPrimary,
                                checkedTrackColor = cs.primary,
                                checkedBorderColor = Color.Transparent,
                                uncheckedThumbColor = cs.onSurfaceVariant,
                                uncheckedTrackColor = cs.surfaceContainerHigh,
                                uncheckedBorderColor = Color.Transparent,
                            ),
                        )
                    }
                }
            }
        }

        // 05. Android System Group
        item(key = "system") {
            ConfigSectionCard(title = "系统") {
                ConfigNavRow(
                    title = "电池优化设置",
                    value = if (batteryUnrestricted) "不受限制" else "未豁免",
                    onClick = {
                        if (batteryUnrestricted) {
                            openAppDetailsSettings(context)
                        } else {
                            requestIgnoreBatteryOptimization(context)
                        }
                    },
                )
                HorizontalDivider(
                    modifier = Modifier.padding(horizontal = 16.dp),
                    thickness = 1.dp,
                    color = cs.outlineVariant,
                )
                ConfigNavRow(
                    title = "系统 VPN 设置",
                    value = "",
                    onClick = { openVpnSettings(context) },
                )
                HorizontalDivider(
                    modifier = Modifier.padding(horizontal = 16.dp),
                    thickness = 1.dp,
                    color = cs.outlineVariant,
                )
                ConfigNavRow(
                    title = "通知管理",
                    value = "",
                    onClick = { openNotificationSettings(context) },
                )
                HorizontalDivider(
                    modifier = Modifier.padding(horizontal = 16.dp),
                    thickness = 1.dp,
                    color = cs.outlineVariant,
                )
                ConfigNavRow(
                    title = "导出日志",
                    value = if (exportingLogs) "导出中…" else "",
                    onClick = {
                        if (!exportingLogs) {
                            val stamp = SimpleDateFormat("yyyyMMdd-HHmmss", Locale.US).format(Date())
                            exportLogsLauncher.launch("tide07-android-$stamp.log")
                        }
                    },
                )
                HorizontalDivider(
                    modifier = Modifier.padding(horizontal = 16.dp),
                    thickness = 1.dp,
                    color = cs.outlineVariant,
                )
                ConfigNavRow(
                    title = "检查更新",
                    value = when {
                        checkingUpdate -> "检查中…"
                        appUpdate?.hasUpdate == true -> "发现 v${appUpdate!!.latestVersion}"
                        currentVersion.isNotBlank() -> "v$currentVersion"
                        else -> ""
                    },
                    onClick = {
                        if (!checkingUpdate) viewModel.checkAppUpdate()
                    },
                )
            }
        }
    }

    if (showRulesDialog) {
        PersonalRulesDialog(
            saving = savingRules,
            initialDirect = snapshot.settings.directRules,
            initialProxy = snapshot.settings.proxyRules,
            onDismiss = { showRulesDialog = false },
            onSave = { direct, proxy ->
                viewModel.setPersonalRules(direct, proxy) { ok -> if (ok) showRulesDialog = false }
            },
        )
    }

    if (showPerAppDialog) {
        val currentBypass = snapshot.settings.bypassApps.ifEmpty {
            perAppConfig.bypassPackages.toList()
        }.toSet()
        val currentSelection = when (activePerAppTab) {
            PerAppProxyMode.BYPASS -> currentBypass
            PerAppProxyMode.ONLY -> snapshot.settings.alwaysProxyApps.toSet()
        }
        PerAppSelectorSheet(
            mode = activePerAppTab,
            initialSelected = currentSelection,
            saving = savingPerApp,
            onDismiss = { if (!savingPerApp) showPerAppDialog = false },
            onSave = { updated ->
                when (activePerAppTab) {
                    PerAppProxyMode.BYPASS -> {
                        viewModel.setBypassApps(updated) { ok ->
                            if (ok) showPerAppDialog = false
                        }
                    }
                    PerAppProxyMode.ONLY -> {
                        viewModel.setAlwaysProxyApps(updated) { ok ->
                            if (ok) showPerAppDialog = false
                        }
                    }
                }
            },
        )
    }

    val updateInfo = appUpdate
    if (updateInfo != null && updateInfo.hasUpdate) {
        AppUpdateDialog(
            info = updateInfo,
            onDismiss = viewModel::dismissAppUpdate,
            onOpenRelease = { url ->
                viewModel.dismissAppUpdate()
                runCatching {
                    context.startActivity(
                        Intent(Intent.ACTION_VIEW, Uri.parse(url))
                            .addFlags(Intent.FLAG_ACTIVITY_NEW_TASK),
                    )
                }.onFailure {
                    viewModel.toast("无法打开浏览器", isError = true)
                }
            },
        )
    }
}

@Composable
private fun ConfigSectionCard(
    title: String,
    trailing: (@Composable () -> Unit)? = null,
    content: @Composable () -> Unit,
) {
    val cs = MaterialTheme.colorScheme
    Column(verticalArrangement = Arrangement.spacedBy(8.dp)) {
        Row(
            modifier = Modifier
                .fillMaxWidth()
                .padding(horizontal = 4.dp),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.SpaceBetween,
        ) {
            Text(
                text = title,
                style = TideText.LabelMedium.copy(color = cs.onSurfaceVariant),
            )
            trailing?.invoke()
        }
        Surface(
            modifier = Modifier.fillMaxWidth(),
            shape = TideRadii.Card,
            color = cs.surfaceContainer,
            tonalElevation = 0.dp,
        ) {
            Column(modifier = Modifier.fillMaxWidth()) {
                content()
            }
        }
    }
}

@Composable
private fun ThemeModeSegmentedPill(
    selected: ThemeMode,
    onSelect: (ThemeMode) -> Unit,
) {
    val cs = MaterialTheme.colorScheme
    val modes = ThemeMode.entries
    val selectedIndex = modes.indexOf(selected).coerceAtLeast(0)

    Surface(
        modifier = Modifier
            .fillMaxWidth()
            .height(48.dp),
        shape = TideRadii.Pill,
        color = cs.surfaceContainerLow,
        tonalElevation = 0.dp,
    ) {
        BoxWithConstraints(
            modifier = Modifier
                .fillMaxSize()
                .padding(3.dp),
        ) {
            val segW = maxWidth / modes.size
            val offsetX by animateDpAsState(
                targetValue = segW * selectedIndex,
                animationSpec = tween(TideMotion.MicroDurationMs, easing = TideMotion.EmphasizedDecelerate),
                label = "themeModeSlider",
            )
            Box(
                modifier = Modifier
                    .offset(x = offsetX)
                    .width(segW)
                    .fillMaxHeight()
                    .clip(TideRadii.Pill)
                    .background(cs.primary),
            )
            Row(modifier = Modifier.fillMaxSize()) {
                modes.forEach { mode ->
                    val active = mode == selected
                    val textColor by animateColorAsState(
                        targetValue = if (active) cs.onPrimary else cs.onSurfaceVariant,
                        animationSpec = tween(TideMotion.MicroDurationMs, easing = TideMotion.EmphasizedDecelerate),
                        label = "themeModeText",
                    )
                    Box(
                        modifier = Modifier
                            .weight(1f)
                            .fillMaxHeight()
                            .clip(TideRadii.Pill)
                            .selectable(
                                selected = active,
                                role = Role.Tab,
                                interactionSource = remember { MutableInteractionSource() },
                                indication = null,
                            ) { onSelect(mode) }
                            .padding(horizontal = 6.dp),
                        contentAlignment = Alignment.Center,
                    ) {
                        Text(
                            text = mode.label,
                            style = TideText.LabelMedium.copy(
                                color = textColor,
                                fontWeight = if (active) FontWeight.SemiBold else FontWeight.Medium,
                            ),
                            maxLines = 1,
                            overflow = TextOverflow.Ellipsis,
                        )
                    }
                }
            }
        }
    }
}

@Composable
private fun PerAppSegmentedPill(
    selected: PerAppProxyMode,
    onSelect: (PerAppProxyMode) -> Unit,
) {
    val cs = MaterialTheme.colorScheme
    val modes = PerAppProxyMode.entries
    val selectedIndex = modes.indexOf(selected).coerceAtLeast(0)

    Surface(
        modifier = Modifier
            .fillMaxWidth()
            .height(48.dp),
        shape = TideRadii.Pill,
        color = cs.surfaceContainerLow,
        tonalElevation = 0.dp,
    ) {
        BoxWithConstraints(
            modifier = Modifier
                .fillMaxSize()
                .padding(3.dp),
        ) {
            val segW = maxWidth / modes.size
            val offsetX by animateDpAsState(
                targetValue = segW * selectedIndex,
                animationSpec = tween(TideMotion.MicroDurationMs, easing = TideMotion.EmphasizedDecelerate),
                label = "perAppSlider",
            )
            Box(
                modifier = Modifier
                    .offset(x = offsetX)
                    .width(segW)
                    .fillMaxHeight()
                    .clip(TideRadii.Pill)
                    .background(cs.primary),
            )
            Row(modifier = Modifier.fillMaxSize()) {
                modes.forEach { mode ->
                    val active = mode == selected
                    val shortLabel = mode.label
                    val textColor by animateColorAsState(
                        targetValue = if (active) cs.onPrimary else cs.onSurfaceVariant,
                        animationSpec = tween(TideMotion.MicroDurationMs, easing = TideMotion.EmphasizedDecelerate),
                        label = "perAppText",
                    )
                    Box(
                        modifier = Modifier
                            .weight(1f)
                            .fillMaxHeight()
                            .clip(TideRadii.Pill)
                            .selectable(
                                selected = active,
                                role = Role.Tab,
                                interactionSource = remember { MutableInteractionSource() },
                                indication = null,
                            ) { onSelect(mode) }
                            .padding(horizontal = 6.dp),
                        contentAlignment = Alignment.Center,
                    ) {
                        Text(
                            text = shortLabel,
                            style = TideText.LabelMedium.copy(
                                color = textColor,
                                fontWeight = if (active) FontWeight.SemiBold else FontWeight.Medium,
                            ),
                            maxLines = 1,
                            overflow = TextOverflow.Ellipsis,
                        )
                    }
                }
            }
        }
    }
}

@Composable
private fun ConfigNavRow(
    title: String,
    value: String,
    onClick: () -> Unit,
) {
    val cs = MaterialTheme.colorScheme
    Row(
        modifier = Modifier
            .fillMaxWidth()
            .defaultMinSize(minHeight = 56.dp)
            .clickable(onClick = onClick)
            .padding(horizontal = 16.dp, vertical = 12.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.SpaceBetween,
    ) {
        Text(text = title, style = TideText.BodyMedium.copy(color = cs.onSurface))
        Row(
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(6.dp),
        ) {
            if (value.isNotBlank()) {
                Text(
                    text = value,
                    style = TideText.MonoMetric.copy(color = cs.onSurfaceVariant),
                )
            }
            Icon(
                imageVector = Icons.Outlined.ChevronRight,
                contentDescription = null,
                tint = cs.onSurfaceVariant,
                modifier = Modifier.size(18.dp),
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
    detail: String? = null,
) {
    val cs = MaterialTheme.colorScheme
    val semantic = TideTheme.semantic
    Row(
        modifier = Modifier
            .fillMaxWidth()
            .defaultMinSize(minHeight = 54.dp)
            .padding(horizontal = 16.dp, vertical = 12.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.SpaceBetween,
    ) {
        Column {
            Text(fileName, style = TideText.MonoMetric.copy(color = cs.onSurface))
            if (present && detail != null) Text(detail, style = TideText.MonoCaption.copy(color = cs.onSurfaceVariant))
        }
        Spacer(Modifier.width(12.dp))
        if (!present) {
            Surface(
                shape = TideRadii.Pill,
                color = semantic.warningContainer,
                tonalElevation = 0.dp,
            ) {
                Text(
                    text = "缺失",
                    style = TideText.LabelMedium.copy(color = semantic.warning),
                    modifier = Modifier.padding(horizontal = 10.dp, vertical = 3.dp),
                )
            }
        } else {
            val statusLabel = if (sizeBytes > 0L) TideFormat.bytes(sizeBytes) else "就绪"
            val timePart = updatedAtMs?.takeIf { it > 0L }?.let { " · ${formatGeoTime(it)}" }.orEmpty()
            Text(
                text = "$statusLabel$timePart",
                style = TideText.MonoMetric.copy(color = cs.onSurfaceVariant),
            )
        }
    }
}

@Composable
private fun PersonalRulesDialog(
    saving: Boolean,
    initialDirect: List<String>,
    initialProxy: List<String>,
    onDismiss: () -> Unit,
    onSave: (List<String>, List<String>) -> Unit,
) {
    val cs = MaterialTheme.colorScheme
    var directText by rememberSaveable { mutableStateOf(initialDirect.joinToString("\n")) }
    var proxyText by rememberSaveable { mutableStateOf(initialProxy.joinToString("\n")) }

    Dialog(onDismissRequest = { if (!saving) onDismiss() }) {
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
                    text = "个人分流规则",
                    style = TideText.TitleMedium.copy(color = cs.onSurface),
                )

                Column(
                    modifier = Modifier.weight(1f, fill = false).verticalScroll(rememberScrollState()),
                    verticalArrangement = Arrangement.spacedBy(12.dp),
                ) {
                    Text(
                        text = "始终直连（每行一条）",
                        style = TideText.LabelMedium.copy(color = cs.onSurfaceVariant),
                    )
                    M3MultiLineField(
                        value = directText,
                        enabled = !saving,
                        onValueChange = { directText = it },
                        placeholder = "company.internal\n192.168.50.0/24",
                        modifier = Modifier.height(96.dp),
                    )

                    Text(
                        text = "始终代理（每行一条）",
                        style = TideText.LabelMedium.copy(color = cs.onSurfaceVariant),
                    )
                    M3MultiLineField(
                        value = proxyText,
                        enabled = !saving,
                        onValueChange = { proxyText = it },
                        placeholder = "example.org\nopenai.com",
                        modifier = Modifier.height(96.dp),
                    )
                }

                Row(
                    modifier = Modifier.fillMaxWidth(),
                    horizontalArrangement = Arrangement.spacedBy(8.dp, Alignment.End),
                ) {
                    TextButton(enabled = !saving, onClick = onDismiss) {
                        Text(text = "取消", style = TideText.LabelMedium.copy(color = cs.onSurfaceVariant))
                    }
                    FilledTonalButton(
                        enabled = !saving,
                        onClick = {
                            val d = directText.lines().map { it.trim() }.filter { it.isNotEmpty() }.distinct()
                            val p = proxyText.lines().map { it.trim() }.filter { it.isNotEmpty() }.distinct()
                            onSave(d, p)
                        },
                        shape = TideRadii.Pill,
                        colors = ButtonDefaults.filledTonalButtonColors(
                            containerColor = cs.primary,
                            contentColor = cs.onPrimary,
                        ),
                    ) {
                        Text(
                            text = "保存",
                            style = TideText.LabelMedium.copy(
                                color = cs.onPrimary,
                                fontWeight = FontWeight.SemiBold,
                            ),
                        )
                    }
                }
            }
        }
    }
}

@Composable
private fun M3MultiLineField(
    enabled: Boolean,
    value: String,
    onValueChange: (String) -> Unit,
    placeholder: String,
    modifier: Modifier = Modifier,
) {
    val cs = MaterialTheme.colorScheme
    Surface(
        modifier = modifier.fillMaxWidth(),
        shape = TideRadii.Control,
        color = cs.surfaceContainerHigh,
        tonalElevation = 0.dp,
    ) {
        Box(
            modifier = Modifier
                .fillMaxSize()
                .padding(12.dp),
        ) {
            if (value.isEmpty()) {
                Text(
                    text = placeholder,
                    style = TideText.MonoMetric.copy(
                        fontWeight = FontWeight.Normal,
                        color = cs.onSurfaceVariant.copy(alpha = 0.65f),
                    ),
                )
            }
            BasicTextField(
                enabled = enabled,
                value = value,
                onValueChange = onValueChange,
                textStyle = TideText.MonoMetric.copy(
                    fontWeight = FontWeight.Normal,
                    color = cs.onSurface,
                ),
                cursorBrush = SolidColor(cs.primary),
                modifier = Modifier.fillMaxSize(),
            )
        }
    }
}

private data class InstalledAppEntry(
    val packageName: String,
    val label: String,
    val isSystemComponent: Boolean,
)

private object PerAppCatalogCache {
    @Volatile
    var apps: List<InstalledAppEntry>? = null
    val icons = LruCache<String, ImageBitmap>(160)
}

private fun Context.selectableApps(): List<ApplicationInfo> {
    val installed = if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.TIRAMISU) {
        packageManager.getInstalledApplications(PackageManager.ApplicationInfoFlags.of(0))
    } else {
        @Suppress("DEPRECATION")
        packageManager.getInstalledApplications(0)
    }
    return installed.filter { it.packageName != packageName }
}

private fun Context.loadInstalledAppCatalog(): List<InstalledAppEntry> {
    val pm = packageManager
    return selectableApps().asSequence()
        .map { info ->
            val isSystemFlag = (info.flags and ApplicationInfo.FLAG_SYSTEM) != 0
            val launchable = !isSystemFlag || pm.getLaunchIntentForPackage(info.packageName) != null
            InstalledAppEntry(
                packageName = info.packageName,
                label = runCatching { pm.getApplicationLabel(info).toString() }
                    .getOrDefault(info.packageName),
                isSystemComponent = isSystemFlag && !launchable,
            )
        }
        .sortedBy { it.label.lowercase() }
        .toList()
}

private fun Context.loadScaledAppIcon(packageName: String, sizePx: Int): ImageBitmap? {
    PerAppCatalogCache.icons.get(packageName)?.let { return it }
    return runCatching {
        val drawable = packageManager.getApplicationIcon(packageName)
        val dim = sizePx.coerceAtLeast(32)
        val bitmap = Bitmap.createBitmap(dim, dim, Bitmap.Config.ARGB_8888)
        val canvas = Canvas(bitmap)
        drawable.setBounds(0, 0, dim, dim)
        drawable.draw(canvas)
        bitmap.asImageBitmap().also { PerAppCatalogCache.icons.put(packageName, it) }
    }.getOrNull()
}

@Composable
private fun AppIconThumb(packageName: String, modifier: Modifier = Modifier) {
    val cs = MaterialTheme.colorScheme
    val context = LocalContext.current
    val sizePx = with(LocalDensity.current) { 36.dp.roundToPx() }
    val cached = remember(packageName) { PerAppCatalogCache.icons.get(packageName) }
    val icon by produceState<ImageBitmap?>(initialValue = cached, packageName, sizePx) {
        if (value == null) {
            value = withContext(Dispatchers.IO) {
                context.loadScaledAppIcon(packageName, sizePx)
            }
        }
    }
    Box(
        modifier = modifier
            .size(36.dp)
            .clip(TideRadii.Control)
            .background(cs.surfaceContainerHigh),
        contentAlignment = Alignment.Center,
    ) {
        val bmp = icon
        if (bmp != null) {
            Image(
                bitmap = bmp,
                contentDescription = null,
                modifier = Modifier.fillMaxSize(),
            )
        }
    }
}

@OptIn(ExperimentalMaterial3Api::class)
@Composable
private fun PerAppSelectorSheet(
    mode: PerAppProxyMode,
    initialSelected: Set<String>,
    saving: Boolean,
    onDismiss: () -> Unit,
    onSave: (Set<String>) -> Unit,
) {
    val cs = MaterialTheme.colorScheme
    val context = LocalContext.current
    var apps by remember { mutableStateOf(PerAppCatalogCache.apps.orEmpty()) }
    var search by rememberSaveable { mutableStateOf("") }
    var showSystemComponents by rememberSaveable { mutableStateOf(false) }
    var selected by rememberSaveable(
        stateSaver = Saver<Set<String>, ArrayList<String>>(
            save = { ArrayList(it) },
            restore = { it.toSet() },
        ),
    ) { mutableStateOf(initialSelected) }
    // Lock pinned ordering to the initial selection when opened so toggling never jumps rows.
    val initialPinned = remember { initialSelected }
    var loaded by remember { mutableStateOf(PerAppCatalogCache.apps != null) }

    LaunchedEffect(Unit) {
        val fresh = withContext(Dispatchers.IO) { context.loadInstalledAppCatalog() }
        PerAppCatalogCache.apps = fresh
        apps = fresh
        val valid = fresh.mapTo(HashSet(fresh.size)) { it.packageName }
        selected = selected.intersect(valid)
        loaded = true
    }

    val visible = remember(apps, search, showSystemComponents, initialPinned) {
        val q = search.trim()
        apps.filter { app ->
            val matchSys = showSystemComponents || !app.isSystemComponent ||
                initialPinned.contains(app.packageName)
            val matchQuery = q.isEmpty() ||
                app.label.contains(q, ignoreCase = true) ||
                app.packageName.contains(q, ignoreCase = true)
            matchSys && matchQuery
        }.sortedWith(
            compareByDescending<InstalledAppEntry> { initialPinned.contains(it.packageName) }
                .thenBy { it.label.lowercase() },
        )
    }

    val allowSave = loaded && !saving
    val sheetState = rememberModalBottomSheetState(skipPartiallyExpanded = true)

    ModalBottomSheet(
        onDismissRequest = onDismiss,
        sheetState = sheetState,
        containerColor = cs.surfaceContainer,
        tonalElevation = 0.dp,
    ) {
        Column(
            modifier = Modifier
                .fillMaxWidth()
                .fillMaxHeight(0.82f)
                .navigationBarsPadding()
                .imePadding()
                .padding(horizontal = 20.dp)
                .padding(bottom = 16.dp),
            verticalArrangement = Arrangement.spacedBy(10.dp),
        ) {
            Text(
                text = "${mode.label}（${selected.size}）",
                style = TideText.TitleMedium.copy(color = cs.onSurface),
            )

            M3SearchField(
                value = search,
                onValueChange = { search = it },
                placeholder = "搜索应用名或包名…",
            )

            Row(
                modifier = Modifier.fillMaxWidth(),
                horizontalArrangement = Arrangement.SpaceBetween,
                verticalAlignment = Alignment.CenterVertically,
            ) {
                M3FilterChip(
                    label = if (showSystemComponents) "隐藏系统组件" else "显示系统组件",
                    selected = showSystemComponents,
                    onClick = { showSystemComponents = !showSystemComponents },
                )
                TextButton(
                    onClick = { selected = emptySet() },
                    enabled = selected.isNotEmpty(),
                ) {
                    Text(
                        text = "清空",
                        style = TideText.LabelMedium.copy(
                            color = if (selected.isNotEmpty()) cs.primary else cs.onSurfaceVariant.copy(alpha = 0.4f),
                        ),
                    )
                }
            }

            val appListState = rememberLazyListState()
            LaunchedEffect(search, showSystemComponents) { appListState.scrollToItem(0) }

            if (!loaded) {
                Box(
                    modifier = Modifier
                        .weight(1f)
                        .fillMaxWidth(),
                    contentAlignment = Alignment.Center,
                ) {
                    CircularProgressIndicator(
                        modifier = Modifier.size(24.dp),
                        strokeWidth = 2.2.dp,
                        color = cs.primary,
                    )
                }
            } else {
                LazyColumn(
                    state = appListState,
                    modifier = Modifier
                        .weight(1f)
                        .fillMaxWidth(),
                    verticalArrangement = Arrangement.spacedBy(6.dp),
                ) {
                    items(visible, key = { it.packageName }) { app ->
                        val checked = selected.contains(app.packageName)
                        Row(
                            modifier = Modifier
                                .fillMaxWidth()
                                .clip(TideRadii.Control)
                                .background(cs.surfaceContainerLow)
                                .clickable {
                                    selected = if (checked) selected - app.packageName else selected + app.packageName
                                }
                                .padding(start = 10.dp, end = 6.dp, top = 8.dp, bottom = 8.dp),
                            verticalAlignment = Alignment.CenterVertically,
                            horizontalArrangement = Arrangement.spacedBy(12.dp),
                        ) {
                            AppIconThumb(packageName = app.packageName)
                            Column(modifier = Modifier.weight(1f)) {
                                Text(
                                    text = app.label,
                                    style = TideText.BodyMedium.copy(color = cs.onSurface),
                                    maxLines = 1,
                                    overflow = TextOverflow.Ellipsis,
                                )
                                Text(
                                    text = app.packageName,
                                    style = TideText.MonoCaption.copy(color = cs.onSurfaceVariant),
                                    maxLines = 1,
                                    overflow = TextOverflow.Ellipsis,
                                )
                            }
                            Checkbox(
                                checked = checked,
                                onCheckedChange = {
                                    selected = if (it) selected + app.packageName else selected - app.packageName
                                },
                                colors = CheckboxDefaults.colors(
                                    checkedColor = cs.primary,
                                    checkmarkColor = cs.onPrimary,
                                    uncheckedColor = cs.onSurfaceVariant,
                                ),
                            )
                        }
                    }
                }
            }

            Row(
                modifier = Modifier.fillMaxWidth(),
                horizontalArrangement = Arrangement.spacedBy(8.dp, Alignment.End),
            ) {
                TextButton(onClick = onDismiss) {
                    Text(text = "取消", style = TideText.LabelMedium.copy(color = cs.onSurfaceVariant))
                }
                FilledTonalButton(
                    onClick = { if (allowSave) onSave(selected) },
                    enabled = allowSave,
                    shape = TideRadii.Pill,
                    colors = ButtonDefaults.filledTonalButtonColors(
                        containerColor = cs.primary,
                        contentColor = cs.onPrimary,
                        disabledContainerColor = cs.surfaceContainerHigh,
                        disabledContentColor = cs.onSurfaceVariant,
                    ),
                ) {
                    Text(
                        text = "保存",
                        style = TideText.LabelMedium.copy(
                            color = if (allowSave) cs.onPrimary else cs.onSurfaceVariant,
                            fontWeight = FontWeight.SemiBold,
                        ),
                    )
                }
            }
        }
    }
}

@Composable
private fun AppUpdateDialog(
    info: AppUpdateInfo,
    onDismiss: () -> Unit,
    onOpenRelease: (String) -> Unit,
) {
    val cs = MaterialTheme.colorScheme
    Dialog(onDismissRequest = onDismiss) {
        Surface(
            modifier = Modifier.fillMaxWidth(),
            shape = TideRadii.Modal,
            color = cs.surfaceContainer,
            tonalElevation = 0.dp,
        ) {
            Column(
                modifier = Modifier.padding(20.dp),
                verticalArrangement = Arrangement.spacedBy(12.dp),
            ) {
                Text(
                    text = "发现新版本 v${info.latestVersion}",
                    style = TideText.TitleMedium.copy(color = cs.onSurface),
                )
                Text(
                    text = "当前版本 v${info.currentVersion}，是否前往 GitHub Release 页面下载最新版 APK？",
                    style = TideText.BodyMedium.copy(color = cs.onSurfaceVariant),
                )
                Row(
                    modifier = Modifier.fillMaxWidth(),
                    horizontalArrangement = Arrangement.spacedBy(8.dp, Alignment.End),
                ) {
                    TextButton(onClick = onDismiss) {
                        Text(text = "稍后", style = TideText.LabelMedium.copy(color = cs.onSurfaceVariant))
                    }
                    FilledTonalButton(
                        onClick = { onOpenRelease(info.releaseUrl) },
                        shape = TideRadii.Pill,
                        colors = ButtonDefaults.filledTonalButtonColors(
                            containerColor = cs.primary,
                            contentColor = cs.onPrimary,
                        ),
                    ) {
                        Text(
                            text = "前往下载",
                            style = TideText.LabelMedium.copy(
                                color = cs.onPrimary,
                                fontWeight = FontWeight.SemiBold,
                            ),
                        )
                    }
                }
            }
        }
    }
}

private fun formatGeoTime(unix: Long): String {
    val millis = if (unix > 1_000_000_000_000L) unix else unix * 1000L
    return SimpleDateFormat("MM-dd HH:mm", Locale.US).format(Date(millis))
}

private fun Context.isBatteryOptimizationIgnored(): Boolean {
    val pm = getSystemService(PowerManager::class.java) ?: return false
    return runCatching { pm.isIgnoringBatteryOptimizations(packageName) }.getOrDefault(false)
}

private fun openAppDetailsSettings(context: Context) {
    val intent = Intent(Settings.ACTION_APPLICATION_DETAILS_SETTINGS).apply {
        data = Uri.fromParts("package", context.packageName, null)
        addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
    }
    runCatching { context.startActivity(intent) }
}

@android.annotation.SuppressLint("BatteryLife")
private fun requestIgnoreBatteryOptimization(context: Context) {
    val intent = Intent(Settings.ACTION_REQUEST_IGNORE_BATTERY_OPTIMIZATIONS).apply {
        data = Uri.fromParts("package", context.packageName, null)
        addFlags(Intent.FLAG_ACTIVITY_NEW_TASK)
    }
    runCatching { context.startActivity(intent) }.onFailure {
        openAppDetailsSettings(context)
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
