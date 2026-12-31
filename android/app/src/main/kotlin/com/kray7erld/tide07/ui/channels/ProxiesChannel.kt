package com.kray7erld.tide07.ui.channels

import androidx.compose.animation.AnimatedVisibility
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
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
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.grid.GridCells
import androidx.compose.foundation.lazy.grid.LazyVerticalGrid
import androidx.compose.foundation.lazy.grid.items
import androidx.compose.foundation.lazy.items
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Star
import androidx.compose.material.icons.outlined.KeyboardArrowDown
import androidx.compose.material.icons.outlined.Layers
import androidx.compose.material.icons.outlined.Search
import androidx.compose.material.icons.outlined.Speed
import androidx.compose.material.icons.outlined.StarBorder
import androidx.compose.material.icons.outlined.Stop
import androidx.compose.material.icons.outlined.SwapVert
import androidx.compose.material3.ExperimentalMaterial3Api
import androidx.compose.material3.Icon
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.Text
import androidx.compose.material3.rememberModalBottomSheetState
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
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextDecoration
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import com.kray7erld.tide07.ui.state.TideViewModel
import com.kray7erld.tide07.ui.theme.TideColors
import com.kray7erld.tide07.ui.theme.TideEditorialTrigger
import com.kray7erld.tide07.ui.theme.TideEmptyState
import com.kray7erld.tide07.ui.theme.TideHairline
import com.kray7erld.tide07.ui.theme.TideIndeterminateRule
import com.kray7erld.tide07.ui.theme.TideRadii
import com.kray7erld.tide07.ui.theme.TideSheetDragHandle
import com.kray7erld.tide07.ui.theme.TideSignalDot
import com.kray7erld.tide07.ui.theme.TideText
import com.kray7erld.tide07.ui.theme.TideUnderlineSearchField
import com.kray7erld.tide07.ui.theme.TideUnderlineTab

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

private fun formatTileDelay(ms: Int?): String = when {
    ms == null -> "—"
    ms == -2 -> "FAIL"
    ms <= 0 -> "TIMEOUT"
    else -> "${ms}ms"
}

@OptIn(ExperimentalMaterial3Api::class)
@Composable
fun ProxiesChannel(viewModel: TideViewModel) {
    val snapshot by viewModel.snapshot.collectAsStateWithLifecycle()
    val groups by viewModel.proxyGroups.collectAsStateWithLifecycle()
    val delayState by viewModel.delayState.collectAsStateWithLifecycle()
    val favorites by viewModel.favoriteNodes.collectAsStateWithLifecycle()

    var selectedGroupName by rememberSaveable { mutableStateOf("") }
    var searchQuery by rememberSaveable { mutableStateOf("") }
    var searchExpanded by rememberSaveable { mutableStateOf(false) }
    var countryFilter by rememberSaveable { mutableStateOf<String?>(null) }
    var favoritesOnly by rememberSaveable { mutableStateOf(false) }
    var sortByDelay by rememberSaveable { mutableStateOf(false) }
    var showGroupSheet by remember { mutableStateOf(false) }

    LaunchedEffect(snapshot.phase) {
        if (snapshot.phase.isLive && groups.isEmpty()) {
            viewModel.refreshProxyGroups()
        }
    }

    val groupNameSet = remember(groups) { groups.map { it.name }.toSet() }

    val activeGroup = remember(groups, selectedGroupName) {
        groups.firstOrNull { it.name == selectedGroupName } ?: groups.firstOrNull()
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

    val filteredMembers = remember(
        activeGroup,
        groupNameSet,
        searchQuery,
        countryFilter,
        favoritesOnly,
        sortByDelay,
        favorites,
        delayState.delays,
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

        fun sortList(list: List<String>): List<String> {
            if (!sortByDelay) return list
            return list.sortedBy { node ->
                val ms = delayState.delays[node]
                when {
                    ms == null -> Int.MAX_VALUE - 1
                    ms <= 0 -> Int.MAX_VALUE
                    else -> ms
                }
            }
        }

        subGroups + sortList(favNodes) + sortList(otherNodes)
    }

    Column(
        modifier = Modifier
            .fillMaxSize()
            .background(TideColors.Bg),
    ) {
        // Layer 1: Compact Single-Row Toolbar (Group Selector + Icon Actions)
        Row(
            modifier = Modifier
                .fillMaxWidth()
                .height(48.dp)
                .padding(horizontal = 16.dp),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.SpaceBetween,
        ) {
            Row(
                modifier = Modifier
                    .clip(TideRadii.Control)
                    .clickable(enabled = groups.isNotEmpty()) { showGroupSheet = true }
                    .padding(vertical = 6.dp, horizontal = 2.dp),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(4.dp),
            ) {
                Text(
                    text = activeGroup?.name ?: "代理节点",
                    style = TideText.Title,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
                if (groups.size > 1) {
                    Icon(
                        imageVector = Icons.Outlined.KeyboardArrowDown,
                        contentDescription = "Switch Group",
                        tint = TideColors.InkMuted,
                        modifier = Modifier.size(18.dp),
                    )
                }
            }

            Row(
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(4.dp),
            ) {
                // Collapsible Search Toggle
                ToolbarIconAction(
                    active = searchExpanded || searchQuery.isNotEmpty(),
                    onClick = {
                        if (searchExpanded && searchQuery.isNotEmpty()) {
                            searchQuery = ""
                        }
                        searchExpanded = !searchExpanded
                    },
                ) {
                    Icon(
                        imageVector = Icons.Outlined.Search,
                        contentDescription = "搜索",
                        tint = if (searchExpanded || searchQuery.isNotEmpty()) TideColors.Accent else TideColors.InkSecondary,
                        modifier = Modifier.size(19.dp),
                    )
                }

                // Sort by Delay Toggle
                ToolbarIconAction(
                    active = sortByDelay,
                    onClick = { sortByDelay = !sortByDelay },
                ) {
                    Icon(
                        imageVector = Icons.Outlined.SwapVert,
                        contentDescription = "按延迟排序",
                        tint = if (sortByDelay) TideColors.Accent else TideColors.InkSecondary,
                        modifier = Modifier.size(19.dp),
                    )
                }

                // Delay Test / Stop
                ToolbarIconAction(
                    active = delayState.running,
                    enabled = delayState.running || snapshot.profiles.isNotEmpty(),
                    onClick = {
                        if (delayState.running) viewModel.cancelDelayTest()
                        else viewModel.startDelayTest(activeGroup?.name)
                    },
                ) {
                    if (delayState.running) {
                        Icon(
                            imageVector = Icons.Outlined.Stop,
                            contentDescription = "停止测速",
                            tint = TideColors.Danger,
                            modifier = Modifier.size(19.dp),
                        )
                    } else {
                        Icon(
                            imageVector = Icons.Outlined.Speed,
                            contentDescription = "测速",
                            tint = TideColors.InkSecondary,
                            modifier = Modifier.size(19.dp),
                        )
                    }
                }
            }
        }

        // Collapsible Search Input
        AnimatedVisibility(visible = searchExpanded || searchQuery.isNotEmpty()) {
            Column(
                modifier = Modifier
                    .fillMaxWidth()
                    .padding(horizontal = 16.dp)
                    .padding(bottom = 6.dp),
            ) {
                TideUnderlineSearchField(
                    value = searchQuery,
                    onValueChange = { searchQuery = it },
                    placeholder = "筛选节点 (${filteredMembers.size})",
                )
            }
        }

        // Layer 2: Single Country Filter Strip
        if (activeGroup != null) {
            LazyRow(
                contentPadding = PaddingValues(horizontal = 16.dp),
                horizontalArrangement = Arrangement.spacedBy(16.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                item(key = "country_all") {
                    TideUnderlineTab(
                        text = "全部",
                        selected = countryFilter == null && !favoritesOnly,
                        onClick = {
                            countryFilter = null
                            favoritesOnly = false
                        },
                    )
                }
                item(key = "country_fav") {
                    TideUnderlineTab(
                        text = if (favoriteCountInGroup > 0) "★ $favoriteCountInGroup" else "★",
                        selected = favoritesOnly,
                        onClick = { favoritesOnly = !favoritesOnly },
                    )
                }
                items(availableCountries, key = { it }) { code ->
                    val selected = countryFilter == code
                    TideUnderlineTab(
                        text = code,
                        selected = selected,
                        onClick = { countryFilter = if (selected) null else code },
                    )
                }
            }
            if (delayState.running) {
                TideIndeterminateRule()
            } else {
                TideHairline()
            }
        } else if (delayState.running) {
            TideIndeterminateRule()
        }

        // Body: 2-Column Swiss Precision Node Grid
        if (!snapshot.phase.isLive && groups.isEmpty()) {
            Box(
                modifier = Modifier
                    .fillMaxSize()
                    .padding(horizontal = 24.dp),
                contentAlignment = Alignment.Center,
            ) {
                Column(horizontalAlignment = Alignment.CenterHorizontally) {
                    TideEmptyState(
                        title = "策略组未加载",
                        subtitle = if (snapshot.profiles.isEmpty()) {
                            "请先导入订阅"
                        } else {
                            "进入待机模式即可离线浏览并测速"
                        },
                    )
                    if (snapshot.profiles.isNotEmpty()) {
                        TideEditorialTrigger(
                            text = "加载节点",
                            onClick = { viewModel.startStandby() },
                        )
                    }
                }
            }
        } else if (filteredMembers.isEmpty()) {
            TideEmptyState(
                title = "没有匹配节点",
                subtitle = "尝试切换地区或清空筛选",
            )
        } else {
            LazyVerticalGrid(
                columns = GridCells.Fixed(2),
                modifier = Modifier.fillMaxSize(),
                contentPadding = PaddingValues(16.dp),
                horizontalArrangement = Arrangement.spacedBy(10.dp),
                verticalArrangement = Arrangement.spacedBy(10.dp),
            ) {
                items(filteredMembers, key = { "${activeGroup?.name}:$it" }) { node ->
                    val isSelected = activeGroup?.now == node
                    val isSubGroup = groupNameSet.contains(node)
                    val isBuiltinDirect = node.equals("DIRECT", ignoreCase = true)
                    val delayMs = delayState.delays[node]
                    val rawType = activeGroup?.nodeTypes?.get(node)
                    val isFav = !isSubGroup && !isBuiltinDirect && favorites.contains(node)

                    PrecisionNodeTile(
                        name = node,
                        rawType = rawType,
                        isSubGroup = isSubGroup,
                        isBuiltinDirect = isBuiltinDirect,
                        showSubSource = snapshot.poolMode,
                        delayMs = delayMs,
                        selected = isSelected,
                        favorite = isFav,
                        onSelect = {
                            activeGroup?.let { viewModel.selectProxyNode(it.name, node) }
                        },
                        onToggleFavorite = { viewModel.toggleFavoriteNode(node) },
                    )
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
            dragHandle = { TideSheetDragHandle() },
            containerColor = TideColors.Bg,
            contentColor = TideColors.Ink,
        ) {
            Column(
                modifier = Modifier
                    .fillMaxWidth()
                    .padding(horizontal = 20.dp)
                    .padding(bottom = 24.dp),
            ) {
                Text(text = "策略组", style = TideText.Title)
                Spacer(Modifier.height(12.dp))
                TideHairline()
                LazyColumn {
                    items(groups, key = { it.name }) { g ->
                        val active = g.name == activeGroup?.name
                        Row(
                            modifier = Modifier
                                .fillMaxWidth()
                                .defaultMinSize(minHeight = 50.dp)
                                .clickable {
                                    selectedGroupName = g.name
                                    showGroupSheet = false
                                }
                                .padding(vertical = 10.dp),
                            verticalAlignment = Alignment.CenterVertically,
                            horizontalArrangement = Arrangement.SpaceBetween,
                        ) {
                            Row(
                                verticalAlignment = Alignment.CenterVertically,
                                horizontalArrangement = Arrangement.spacedBy(8.dp),
                                modifier = Modifier.weight(1f),
                            ) {
                                TideSignalDot(
                                    color = if (active) TideColors.BrandSignal else TideColors.InkMuted,
                                    size = 6.dp,
                                    hollow = !active,
                                )
                                Column {
                                    Text(
                                        text = g.name,
                                        style = TideText.Body.copy(
                                            fontWeight = if (active) FontWeight.Medium else FontWeight.Normal,
                                        ),
                                        maxLines = 1,
                                        overflow = TextOverflow.Ellipsis,
                                    )
                                    if (g.now.isNotBlank()) {
                                        Text(
                                            text = g.now,
                                            style = TideText.Caption,
                                            maxLines = 1,
                                            overflow = TextOverflow.Ellipsis,
                                        )
                                    }
                                }
                            }
                            Spacer(Modifier.width(8.dp))
                            Text(text = "${g.all.size}", style = TideText.Caption)
                        }
                        TideHairline()
                    }
                }
            }
        }
    }
}

@Composable
private fun ToolbarIconAction(
    active: Boolean,
    enabled: Boolean = true,
    onClick: () -> Unit,
    content: @Composable () -> Unit,
) {
    Box(
        modifier = Modifier
            .size(36.dp)
            .clip(TideRadii.Control)
            .background(if (active) TideColors.SurfaceAlt else TideColors.Bg)
            .clickable(enabled = enabled, onClick = onClick),
        contentAlignment = Alignment.Center,
    ) {
        content()
    }
}

@Composable
private fun PrecisionNodeTile(
    name: String,
    rawType: String?,
    isSubGroup: Boolean,
    isBuiltinDirect: Boolean,
    showSubSource: Boolean,
    delayMs: Int?,
    selected: Boolean,
    favorite: Boolean,
    onSelect: () -> Unit,
    onToggleFavorite: () -> Unit,
) {
    val parsed = remember(name, isSubGroup) {
        if (isSubGroup) null else parseNormalizedNode(name)
    }
    val protoLabel = if (isSubGroup) "GROUP" else shortProtocolLabel(rawType)
    val metaLabel = if (showSubSource && parsed != null && parsed.subName.isNotBlank()) {
        "$protoLabel · ${parsed.subName}"
    } else {
        protoLabel
    }
    val isTimeoutOrFail = delayMs != null && delayMs <= 0
    val delayColor = when {
        delayMs == null -> TideColors.InkMuted
        delayMs <= 0 -> TideColors.InkMuted
        delayMs < 180 -> TideColors.Ink
        delayMs < 400 -> TideColors.Warning
        else -> TideColors.Danger
    }

    val bgColor = if (selected) TideColors.BrandSignal.copy(alpha = 0.08f) else TideColors.Surface
    val borderColor = if (selected) TideColors.BrandSignal else TideColors.Rule

    Column(
        modifier = Modifier
            .fillMaxWidth()
            .height(76.dp)
            .clip(TideRadii.Card)
            .background(bgColor)
            .border(if (selected) 1.5.dp else 1.dp, borderColor, TideRadii.Card)
            .clickable(onClick = onSelect)
            .padding(horizontal = 12.dp, vertical = 10.dp),
        verticalArrangement = Arrangement.SpaceBetween,
    ) {
        // Top Row: Prominent Country/Seq + Delay
        Row(
            modifier = Modifier.fillMaxWidth(),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.SpaceBetween,
        ) {
            Row(
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(5.dp),
                modifier = Modifier.weight(1f),
            ) {
                if (isSubGroup) {
                    Icon(
                        imageVector = Icons.Outlined.Layers,
                        contentDescription = null,
                        tint = TideColors.InkMuted,
                        modifier = Modifier.size(13.dp),
                    )
                } else if (selected) {
                    TideSignalDot(color = TideColors.BrandSignal, size = 6.dp)
                }

                if (parsed != null) {
                    Text(
                        text = "${parsed.country} ${parsed.seq}",
                        style = TideText.NodeCountry.copy(
                            fontSize = 15.sp,
                            fontWeight = if (selected) FontWeight.SemiBold else FontWeight.Medium,
                        ),
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                    )
                } else {
                    Text(
                        text = name,
                        style = TideText.Mono.copy(
                            fontWeight = if (selected) FontWeight.SemiBold else FontWeight.Medium,
                            color = TideColors.Ink,
                        ),
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                    )
                }
            }

            Spacer(Modifier.width(4.dp))

            Text(
                text = formatTileDelay(delayMs),
                style = TideText.Caption.copy(
                    color = delayColor,
                    textDecoration = if (isTimeoutOrFail) TextDecoration.LineThrough else TextDecoration.None,
                ),
                maxLines = 1,
            )
        }

        // Bottom Row: Protocol (+ Source in Pool Mode) + Compact Star
        Row(
            modifier = Modifier.fillMaxWidth(),
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.SpaceBetween,
        ) {
            Text(
                text = metaLabel,
                style = TideText.Caption,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
                modifier = Modifier.weight(1f),
            )

            if (!isSubGroup && !isBuiltinDirect) {
                Box(
                    modifier = Modifier
                        .size(32.dp)
                        .clip(TideRadii.Control)
                        .clickable(onClick = onToggleFavorite),
                    contentAlignment = Alignment.CenterEnd,
                ) {
                    Icon(
                        imageVector = if (favorite) Icons.Filled.Star else Icons.Outlined.StarBorder,
                        contentDescription = "收藏",
                        tint = if (favorite) TideColors.BrandSignal else TideColors.InkMuted.copy(alpha = 0.55f),
                        modifier = Modifier.size(14.dp),
                    )
                }
            }
        }
    }
}
