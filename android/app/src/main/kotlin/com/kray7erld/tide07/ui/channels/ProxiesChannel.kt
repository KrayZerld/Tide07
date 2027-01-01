package com.kray7erld.tide07.ui.channels

import androidx.activity.compose.BackHandler
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.animateColorAsState
import androidx.compose.animation.core.tween
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.WindowInsets
import androidx.compose.foundation.layout.defaultMinSize
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.navigationBars
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.layout.windowInsetsPadding
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.grid.GridCells
import androidx.compose.foundation.lazy.grid.LazyVerticalGrid
import androidx.compose.foundation.lazy.grid.items
import androidx.compose.foundation.lazy.grid.rememberLazyGridState
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.itemsIndexed
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Star
import androidx.compose.material.icons.outlined.KeyboardArrowDown
import androidx.compose.material.icons.outlined.Search
import androidx.compose.material.icons.outlined.Speed
import androidx.compose.material.icons.outlined.StarBorder
import androidx.compose.material.icons.outlined.Stop
import androidx.compose.material.icons.outlined.SwapVert
import androidx.compose.material3.BottomSheetDefaults
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.FilledTonalButton
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.LinearProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.material3.rememberModalBottomSheetState
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.derivedStateOf
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.saveable.rememberSaveable
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.hapticfeedback.HapticFeedbackType
import androidx.compose.ui.platform.LocalHapticFeedback
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import com.kray7erld.tide07.ui.components.M3FilterChip
import com.kray7erld.tide07.ui.components.M3SearchField
import com.kray7erld.tide07.ui.components.TidePullRefreshBox
import com.kray7erld.tide07.ui.shell.FloatingNavClearance
import com.kray7erld.tide07.ui.state.TideViewModel
import com.kray7erld.tide07.ui.theme.TideEmptyState
import com.kray7erld.tide07.ui.theme.TideMotion
import com.kray7erld.tide07.ui.theme.TideRadii
import com.kray7erld.tide07.ui.theme.TideSignalDot
import com.kray7erld.tide07.ui.theme.TideText
import com.kray7erld.tide07.ui.theme.TideTheme

private val PREFERRED_COUNTRY_ORDER = listOf(
    "HK", "TW", "JP", "SG", "US", "UK", "KR", "DE", "FR", "NL", "CA", "AU", "MO",
)

private val NORMALIZED_NODE_REGEX = Regex("""^\[([^\]]+)]\s+(([A-Z]{2})\s+(\d+))$""")

private data class ParsedNode(
    val subName: String,
    val country: String,
    val seq: String,
)

private fun parseNormalizedNode(name: String): ParsedNode? {
    val m = NORMALIZED_NODE_REGEX.matchEntire(name.trim()) ?: return null
    return ParsedNode(
        subName = m.groupValues[1],
        country = m.groupValues[3],
        seq = m.groupValues[4],
    )
}

private fun shortProtocolLabel(rawType: String?): String {
    if (rawType.isNullOrBlank()) return "NODE"
    return when (rawType.trim().lowercase()) {
        "shadowsocks" -> "SS"
        "shadowsocksr" -> "SSR"
        "hysteria2" -> "HY2"
        "hysteria" -> "HY"
        "wireguard" -> "WG"
        "socks5" -> "SOCKS"
        "selector" -> "SELECT"
        "urltest" -> "AUTO"
        else -> rawType.trim().uppercase()
    }
}

@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun ProxiesChannel(
    viewModel: TideViewModel,
    active: Boolean = true,
    onScrollStateChanged: (Boolean) -> Unit = {},
) {
    val cs = MaterialTheme.colorScheme
    val haptic = LocalHapticFeedback.current
    val snapshot by viewModel.snapshot.collectAsStateWithLifecycle()
    val tunnelBusy by viewModel.tunnelBusy.collectAsStateWithLifecycle()
    val liveGroups by viewModel.proxyGroups.collectAsStateWithLifecycle()
    val cached by viewModel.lastKnownGroups.collectAsStateWithLifecycle()
    val primary by viewModel.primaryGroupName.collectAsStateWithLifecycle()
    val cachedPrimary by viewModel.lastKnownPrimaryGroupName.collectAsStateWithLifecycle()
    val groups = liveGroups.ifEmpty { cached }
    val effectivePrimary = if (liveGroups.isNotEmpty()) primary else (primary ?: cachedPrimary)
    val delayState by viewModel.delayState.collectAsStateWithLifecycle()
    val favorites by viewModel.favoriteNodes.collectAsStateWithLifecycle()

    var selectedGroupName by rememberSaveable { mutableStateOf("") }
    var searchQuery by rememberSaveable { mutableStateOf("") }
    var searchExpanded by rememberSaveable { mutableStateOf(false) }
    var countryFilter by rememberSaveable { mutableStateOf<String?>(null) }
    var favoritesOnly by rememberSaveable { mutableStateOf(false) }
    var sortByDelay by rememberSaveable { mutableStateOf(false) }
    var showGroupSheet by remember { mutableStateOf(false) }

    BackHandler(enabled = active && (searchExpanded || searchQuery.isNotEmpty())) {
        searchQuery = ""
        searchExpanded = false
    }

    val activeProfileName = remember(snapshot.profiles, snapshot.activeProfileId) {
        snapshot.profiles.firstOrNull { it.id == snapshot.activeProfileId }?.name.orEmpty()
    }

    val gridState = rememberLazyGridState()
    val isScrolled by remember {
        derivedStateOf { gridState.firstVisibleItemIndex > 0 || gridState.firstVisibleItemScrollOffset > 0 }
    }

    val groupNameSet = remember(groups) { groups.map { it.name }.toSet() }

    val activeGroup = remember(groups, selectedGroupName, effectivePrimary) {
        groups.firstOrNull { it.name == selectedGroupName } ?: groups.firstOrNull { it.name == effectivePrimary } ?: groups.firstOrNull()
    }

    val availableCountries = remember(activeGroup, groupNameSet) {
        val members = activeGroup?.all.orEmpty()
            .filter { it != activeGroup?.name && !groupNameSet.contains(it) }
        val set = linkedSetOf<String>()
        for (name in members) {
            parseNormalizedNode(name)?.country?.let { set.add(it) }
        }
        set.sortedWith(
            compareBy<String>(
                {
                    val idx = PREFERRED_COUNTRY_ORDER.indexOf(it)
                    if (idx >= 0) idx else Int.MAX_VALUE
                },
                { it },
            ),
        )
    }

    LaunchedEffect(availableCountries, countryFilter) {
        val current = countryFilter
        if (current != null && !availableCountries.contains(current)) {
            countryFilter = null
        }
    }

    val favoriteCountInGroup = remember(activeGroup, groupNameSet, favorites) {
        activeGroup?.all.orEmpty().count {
            it != activeGroup?.name && !groupNameSet.contains(it) && favorites.contains(it)
        }
    }

    val partitions = remember(
        activeGroup,
        groupNameSet,
        searchQuery,
        countryFilter,
        favoritesOnly,
        favorites,
    ) {
        val raw = activeGroup?.all.orEmpty().filter { it != activeGroup?.name }
        val q = searchQuery.trim()
        val activeCountry = countryFilter

        val subGroups = raw.filter { name ->
            if (!groupNameSet.contains(name)) return@filter false
            if (activeCountry != null || favoritesOnly) return@filter false
            q.isEmpty() || name.contains(q, ignoreCase = true)
        }

        val regularNodes = raw.filter { name ->
            if (groupNameSet.contains(name)) return@filter false
            if (favoritesOnly && !favorites.contains(name)) return@filter false
            if (activeCountry != null && parseNormalizedNode(name)?.country != activeCountry) {
                return@filter false
            }
            q.isEmpty() || name.contains(q, ignoreCase = true)
        }

        val favNodes = regularNodes.filter { favorites.contains(it) }
        val otherNodes = regularNodes.filter { !favorites.contains(it) }

        Triple(subGroups, favNodes, otherNodes)
    }

    val delays = when {
        !sortByDelay -> null
        delayState.running -> delayState.sortSnapshot
        else -> delayState.delays
    }
    val filteredMembers = remember(partitions, delays) {
        val (subGroups, favNodes, otherNodes) = partitions
        fun sortList(list: List<String>): List<String> {
            if (delays == null) return list
            return list.sortedBy { node ->
                val ms = delays[node]
                when {
                    ms == null -> Int.MAX_VALUE - 1
                    ms <= 0 -> Int.MAX_VALUE
                    else -> ms
                }
            }
        }

        subGroups + sortList(favNodes) + sortList(otherNodes)
    }

    LaunchedEffect(activeGroup?.name, searchQuery, countryFilter, favoritesOnly, sortByDelay) {
        gridState.scrollToItem(0)
    }
    val empty = filteredMembers.isEmpty()
    LaunchedEffect(isScrolled, empty) { onScrollStateChanged(!empty && isScrolled) }

    Column(
        modifier = Modifier
            .fillMaxSize()
            .background(cs.surface),
    ) {
        // Layer 1: Group Selector + Quick Actions (48dp touch targets)
        Row(
            modifier = Modifier
                .fillMaxWidth()
                .padding(start = 16.dp, end = 8.dp, top = 4.dp, bottom = 4.dp),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.SpaceBetween,
        ) {
            Surface(
                onClick = { showGroupSheet = true },
                enabled = groups.isNotEmpty(),
                modifier = Modifier.weight(1f, fill = false),
                shape = TideRadii.Control,
                color = cs.surfaceContainer,
                tonalElevation = 0.dp,
            ) {
                Row(
                    modifier = Modifier
                        .defaultMinSize(minHeight = 40.dp)
                        .padding(horizontal = 12.dp, vertical = 8.dp),
                    verticalAlignment = Alignment.CenterVertically,
                    horizontalArrangement = Arrangement.spacedBy(6.dp),
                ) {
                    Text(
                        text = activeGroup?.name ?: "代理节点",
                        modifier = Modifier.weight(1f, fill = false),
                        style = TideText.TitleMedium.copy(color = cs.onSurface),
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                    )
                    if (groups.size > 1) {
                        Icon(
                            imageVector = Icons.Outlined.KeyboardArrowDown,
                            contentDescription = "切换策略组",
                            tint = cs.onSurfaceVariant,
                            modifier = Modifier.size(18.dp),
                        )
                    }
                }
            }

            Row(verticalAlignment = Alignment.CenterVertically) {
                IconButton(
                    onClick = {
                        if (searchExpanded && searchQuery.isNotEmpty()) {
                            searchQuery = ""
                        }
                        searchExpanded = !searchExpanded
                    },
                    modifier = Modifier.size(48.dp),
                ) {
                    Icon(
                        imageVector = Icons.Outlined.Search,
                        contentDescription = "搜索",
                        tint = if (searchExpanded || searchQuery.isNotEmpty()) cs.primary else cs.onSurfaceVariant,
                        modifier = Modifier.size(21.dp),
                    )
                }

                IconButton(
                    onClick = { sortByDelay = !sortByDelay },
                    modifier = Modifier.size(48.dp),
                ) {
                    Icon(
                        imageVector = Icons.Outlined.SwapVert,
                        contentDescription = "按延迟排序",
                        tint = if (sortByDelay) cs.primary else cs.onSurfaceVariant,
                        modifier = Modifier.size(21.dp),
                    )
                }

                IconButton(
                    enabled = delayState.running || snapshot.profiles.isNotEmpty(),
                    onClick = {
                        haptic.performHapticFeedback(HapticFeedbackType.TextHandleMove)
                        if (delayState.running) viewModel.cancelDelayTest()
                        else viewModel.startDelayTest(activeGroup?.name)
                    },
                    modifier = Modifier.size(48.dp),
                ) {
                    Icon(
                        imageVector = if (delayState.running) Icons.Outlined.Stop else Icons.Outlined.Speed,
                        contentDescription = if (delayState.running) "停止测速" else "批量测速",
                        tint = if (delayState.running) cs.error else cs.onSurfaceVariant,
                        modifier = Modifier.size(21.dp),
                    )
                }
            }
        }

        // Collapsible Search Input (#1F242C, 8dp radius, borderless)
        AnimatedVisibility(visible = searchExpanded || searchQuery.isNotEmpty()) {
            Box(
                modifier = Modifier
                    .fillMaxWidth()
                    .padding(horizontal = 16.dp)
                    .padding(bottom = 8.dp),
            ) {
                M3SearchField(
                    value = searchQuery,
                    onValueChange = { searchQuery = it },
                    placeholder = "筛选节点 (${filteredMembers.size})",
                )
            }
        }

        // Layer 2: Horizontal Filter Chips (8dp radius, #1F242C idle / #0F293A selected)
        if (activeGroup != null) {
            LazyRow(
                contentPadding = PaddingValues(horizontal = 16.dp, vertical = 4.dp),
                horizontalArrangement = Arrangement.spacedBy(8.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                item(key = "country_all") {
                    M3FilterChip(
                        label = "全部",
                        selected = countryFilter == null && !favoritesOnly,
                        onClick = {
                            countryFilter = null
                            favoritesOnly = false
                        },
                    )
                }
                item(key = "country_fav") {
                    M3FilterChip(
                        label = if (favoriteCountInGroup > 0) "★ $favoriteCountInGroup" else "★ 收藏",
                        selected = favoritesOnly,
                        onClick = { favoritesOnly = !favoritesOnly },
                    )
                }
                items(availableCountries, key = { it }) { code ->
                    val selected = countryFilter == code
                    M3FilterChip(
                        label = code,
                        selected = selected,
                        onClick = { countryFilter = if (selected) null else code },
                    )
                }
            }
        }

        if (delayState.running) {
            Column(
                modifier = Modifier
                    .fillMaxWidth()
                    .padding(horizontal = 16.dp, vertical = 4.dp),
                verticalArrangement = Arrangement.spacedBy(4.dp),
            ) {
                Row(
                    modifier = Modifier.fillMaxWidth(),
                    horizontalArrangement = Arrangement.SpaceBetween,
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    Text("测速中", style = TideText.LabelMedium, color = cs.primary)
                    Text(
                        "${delayState.completed} / ${delayState.total}",
                        style = TideText.MonoCaption,
                        color = cs.primary,
                    )
                }
                LinearProgressIndicator(
                    progress = { delayState.completed.toFloat() / delayState.total.coerceAtLeast(1) },
                    modifier = Modifier
                        .fillMaxWidth()
                        .height(2.dp)
                        .clip(TideRadii.Pill),
                    color = cs.primary,
                    trackColor = cs.surfaceContainerHigh,
                )
            }
        } else {
            Spacer(Modifier.height(4.dp))
        }

        // Body: 2-Column Borderless Tonal Node Cards (with unified physical pull-to-refresh for delay test)
        TidePullRefreshBox(
            onRefresh = {
                if (snapshot.profiles.isNotEmpty() && !delayState.running) {
                    viewModel.startDelayTest(activeGroup?.name)
                }
            },
            enabled = snapshot.profiles.isNotEmpty() && !delayState.running,
            modifier = Modifier
                .weight(1f)
                .fillMaxWidth(),
        ) {
            Column(modifier = Modifier.fillMaxSize()) {
                if (!snapshot.phase.isLive && groups.isNotEmpty()) {
                    Text(
                        text = "未连接 · 选择节点或测速将启动待机",
                        style = TideText.LabelMedium,
                        color = cs.onSurfaceVariant,
                        modifier = Modifier.padding(horizontal = 16.dp, vertical = 4.dp),
                    )
                }
                if (!snapshot.phase.isLive && groups.isEmpty()) {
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
                                title = "策略组未加载",
                                subtitle = if (snapshot.profiles.isEmpty()) {
                                    "请先导入订阅"
                                } else {
                                    "进入待机模式即可离线浏览并测速"
                                },
                            )
                            if (snapshot.profiles.isNotEmpty()) {
                                FilledTonalButton(
                                    onClick = { viewModel.startStandby() },
                                    enabled = !tunnelBusy && !snapshot.phase.isBusy,
                                    shape = TideRadii.Pill,
                                    colors = ButtonDefaults.filledTonalButtonColors(
                                        containerColor = cs.primaryContainer,
                                        contentColor = cs.onPrimaryContainer,
                                    ),
                                ) {
                                    Text(
                                        text = "加载节点",
                                        style = TideText.LabelMedium.copy(color = cs.onPrimaryContainer),
                                    )
                                }
                            }
                        }
                    }
                } else if (filteredMembers.isEmpty()) {
                    Box(
                        modifier = Modifier
                            .fillMaxSize()
                            .windowInsetsPadding(WindowInsets.navigationBars)
                            .padding(bottom = FloatingNavClearance),
                        contentAlignment = Alignment.Center,
                    ) {
                        TideEmptyState(
                            title = "没有匹配节点",
                            subtitle = "尝试切换地区或清空筛选",
                        )
                    }
                } else {
                    LazyVerticalGrid(
                        columns = GridCells.Fixed(2),
                        state = gridState,
                        modifier = Modifier
                            .fillMaxSize()
                            .windowInsetsPadding(WindowInsets.navigationBars),
                        contentPadding = PaddingValues(
                            start = 16.dp,
                            end = 16.dp,
                            top = 6.dp,
                            bottom = FloatingNavClearance + 16.dp,
                        ),
                        horizontalArrangement = Arrangement.spacedBy(10.dp),
                        verticalArrangement = Arrangement.spacedBy(10.dp),
                    ) {
                        items(filteredMembers, key = { "${activeGroup?.name}:$it" }) { node ->
                            val isSelected = activeGroup?.now == node
                            val isSubGroup = groupNameSet.contains(node)
                            val isBuiltinDirect = node.equals("DIRECT", ignoreCase = true)
                            val delayMs = delayState.currentDelay(node)
                            val rawType = activeGroup?.nodeTypes?.get(node)
                            val isFav = !isSubGroup && !isBuiltinDirect && favorites.contains(node)

                            NodeGridCard(
                                name = node,
                                rawType = rawType,
                                isSubGroup = isSubGroup,
                                isBuiltinDirect = isBuiltinDirect,
                                fallbackSubSource = activeProfileName,
                                delayMs = delayMs,
                                progress = when {
                                    isSubGroup || isBuiltinDirect || node == "REJECT" || delayMs != null -> null
                                    node in delayState.activeNodes -> "测速中…"
                                    else -> delayState.historyLabel(node) ?: "排队中".takeIf {
                                        delayState.running && (delayState.group == null || delayState.group == activeGroup?.name)
                                    }
                                },
                                selected = isSelected,
                                favorite = isFav,
                                onSelect = {
                                    haptic.performHapticFeedback(HapticFeedbackType.TextHandleMove)
                                    activeGroup?.let { viewModel.selectProxyNode(it.name, node) }
                                },
                                onToggleFavorite = { viewModel.toggleFavoriteNode(node) },
                            )
                        }
                    }
                }
            }
        }
    }

    if (showGroupSheet && groups.isNotEmpty()) {
        val sheetState = rememberModalBottomSheetState(skipPartiallyExpanded = true)
        ModalBottomSheet(
            onDismissRequest = { showGroupSheet = false },
            sheetState = sheetState,
            shape = TideRadii.SheetTop,
            tonalElevation = 0.dp,
            dragHandle = { BottomSheetDefaults.DragHandle(color = cs.outlineVariant) },
            containerColor = cs.surfaceContainer,
            contentColor = cs.onSurface,
        ) {
            Column(
                modifier = Modifier
                    .fillMaxWidth()
                    .padding(bottom = 24.dp),
            ) {
                Text(
                    text = "策略组",
                    style = TideText.TitleMedium.copy(color = cs.onSurface),
                    modifier = Modifier.padding(horizontal = 20.dp, vertical = 8.dp),
                )
                Spacer(Modifier.height(4.dp))
                LazyColumn {
                    itemsIndexed(groups, key = { _, g -> g.name }) { idx, g ->
                        val active = g.name == activeGroup?.name
                        Row(
                            modifier = Modifier
                                .fillMaxWidth()
                                .defaultMinSize(minHeight = 56.dp)
                                .background(if (active) cs.primaryContainer else cs.surfaceContainer)
                                .clickable {
                                    selectedGroupName = g.name
                                    showGroupSheet = false
                                }
                                .padding(horizontal = 20.dp, vertical = 10.dp),
                            verticalAlignment = Alignment.CenterVertically,
                            horizontalArrangement = Arrangement.SpaceBetween,
                        ) {
                            Row(
                                verticalAlignment = Alignment.CenterVertically,
                                horizontalArrangement = Arrangement.spacedBy(10.dp),
                                modifier = Modifier.weight(1f),
                            ) {
                                TideSignalDot(
                                    color = if (active) cs.primary else cs.onSurfaceVariant,
                                    size = 7.dp,
                                    hollow = !active,
                                )
                                Column(verticalArrangement = Arrangement.spacedBy(2.dp)) {
                                    Text(
                                        text = g.name,
                                        style = TideText.TitleMedium.copy(
                                            color = if (active) cs.onPrimaryContainer else cs.onSurface,
                                        ),
                                        maxLines = 1,
                                        overflow = TextOverflow.Ellipsis,
                                    )
                                    if (g.now.isNotBlank()) {
                                        Text(
                                            text = g.now,
                                            style = TideText.LabelMedium.copy(
                                                color = if (active) cs.onPrimaryContainer.copy(alpha = 0.8f) else cs.onSurfaceVariant,
                                            ),
                                            maxLines = 1,
                                            overflow = TextOverflow.Ellipsis,
                                        )
                                    }
                                }
                            }
                            Spacer(Modifier.width(8.dp))
                            Surface(
                                shape = TideRadii.Pill,
                                color = if (active) cs.primary else cs.surfaceContainerHigh,
                                tonalElevation = 0.dp,
                            ) {
                                Text(
                                    text = "${g.all.size}",
                                    style = TideText.MonoMetric.copy(
                                        color = if (active) cs.onPrimary else cs.onSurfaceVariant,
                                    ),
                                    modifier = Modifier.padding(horizontal = 10.dp, vertical = 3.dp),
                                )
                            }
                        }
                        if (idx < groups.lastIndex) {
                            HorizontalDivider(thickness = 1.dp, color = cs.outlineVariant)
                        }
                    }
                }
            }
        }
    }
}

@Composable
private fun NodeGridCard(
    name: String,
    rawType: String?,
    isSubGroup: Boolean,
    isBuiltinDirect: Boolean,
    fallbackSubSource: String,
    delayMs: Int?,
    progress: String?,
    selected: Boolean,
    favorite: Boolean,
    onSelect: () -> Unit,
    onToggleFavorite: () -> Unit,
) {
    val cs = MaterialTheme.colorScheme
    val parsed = remember(name, isSubGroup) {
        if (isSubGroup) null else parseNormalizedNode(name)
    }
    val isBuiltin = isBuiltinDirect || name.equals("REJECT", ignoreCase = true)
    val displayTitle = if (parsed != null) "${parsed.country} ${parsed.seq}" else name
    val protoLabel = if (isSubGroup) "GROUP" else shortProtocolLabel(rawType)
    val subSource = parsed?.subName?.ifBlank { null } ?: fallbackSubSource.ifBlank { null }
    val subtitle = if (!isSubGroup && !isBuiltin && subSource != null) {
        "$protoLabel · $subSource"
    } else {
        protoLabel
    }

    val cardBg by animateColorAsState(
        targetValue = if (selected) cs.primaryContainer else cs.surfaceContainer,
        animationSpec = tween(TideMotion.MicroDurationMs, easing = TideMotion.EmphasizedDecelerate),
        label = "nodeCardBg",
    )

    Surface(
        onClick = onSelect,
        modifier = Modifier
            .fillMaxWidth()
            .heightIn(min = 86.dp),
        shape = TideRadii.Card,
        color = cardBg,
        tonalElevation = 0.dp,
    ) {
        Column(
            modifier = Modifier
                .fillMaxSize()
                .padding(start = 14.dp, end = 10.dp, top = 12.dp, bottom = 10.dp),
            verticalArrangement = Arrangement.SpaceBetween,
        ) {
            // Top Row: Node Name + Protocol/Source
            Column(
                modifier = Modifier.fillMaxWidth(),
                verticalArrangement = Arrangement.spacedBy(2.dp),
            ) {
                Text(
                    text = displayTitle,
                    style = TideText.TitleMedium.copy(
                        color = if (selected) cs.onPrimaryContainer else cs.onSurface,
                    ),
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
                Text(
                    text = subtitle,
                    style = TideText.LabelMedium.copy(
                        color = if (selected) cs.onPrimaryContainer.copy(alpha = 0.78f) else cs.onSurfaceVariant,
                    ),
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
            }

            // Bottom Row: Latency Pill + Favorite Star
            Row(
                modifier = Modifier.fillMaxWidth(),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.SpaceBetween,
            ) {
                NodeLatencyPill(
                    delayMs = delayMs,
                    activeNode = selected,
                    progress = progress,
                )

                if (!isSubGroup && !isBuiltinDirect) {
                    Box(
                        modifier = Modifier
                            .size(32.dp)
                            .clip(TideRadii.Control)
                            .clickable(onClick = onToggleFavorite),
                        contentAlignment = Alignment.Center,
                    ) {
                        Icon(
                            imageVector = if (favorite) Icons.Filled.Star else Icons.Outlined.StarBorder,
                            contentDescription = "收藏",
                            tint = if (favorite) cs.primary else cs.onSurfaceVariant.copy(alpha = 0.6f),
                            modifier = Modifier.size(16.dp),
                        )
                    }
                }
            }
        }
    }
}

@Composable
private fun NodeLatencyPill(
    delayMs: Int?,
    activeNode: Boolean,
    progress: String?,
) {
    val cs = MaterialTheme.colorScheme
    val semantic = TideTheme.semantic
    val (fg, bg, text) = if (progress != null) {
        Triple(cs.onSurfaceVariant, cs.surfaceContainerHigh, progress)
    } else if (activeNode) {
        val label = when {
            delayMs == null -> "当前"
            delayMs <= 0 -> "超时"
            else -> "${delayMs} ms"
        }
        Triple(cs.onPrimary, cs.primary, label)
    } else {
        when {
            delayMs == null -> Triple(cs.onSurfaceVariant, cs.surfaceContainerHigh, "—")
            delayMs <= 0 -> Triple(cs.error, cs.errorContainer, "超时")
            delayMs < 80 -> Triple(semantic.success, semantic.successContainer, "${delayMs} ms")
            delayMs <= 200 -> Triple(semantic.warning, semantic.warningContainer, "${delayMs} ms")
            else -> Triple(cs.error, cs.errorContainer, "${delayMs} ms")
        }
    }

    Surface(
        shape = TideRadii.Pill,
        color = bg,
        tonalElevation = 0.dp,
    ) {
        Text(
            text = text,
            style = TideText.MonoCaption.copy(
                color = fg,
                fontWeight = if (activeNode) FontWeight.SemiBold else FontWeight.Medium,
            ),
            modifier = Modifier.padding(horizontal = 9.dp, vertical = 3.dp),
            maxLines = 1,
        )
    }
}
