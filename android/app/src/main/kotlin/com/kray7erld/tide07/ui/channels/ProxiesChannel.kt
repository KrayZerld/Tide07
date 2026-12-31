package com.kray7erld.tide07.ui.channels

import androidx.compose.foundation.background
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
import androidx.compose.foundation.lazy.items
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Star
import androidx.compose.material.icons.outlined.Layers
import androidx.compose.material.icons.outlined.StarBorder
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
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextDecoration
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import com.kray7erld.tide07.ui.state.TideViewModel
import com.kray7erld.tide07.ui.theme.TideColors
import com.kray7erld.tide07.ui.theme.TideEditorialTrigger
import com.kray7erld.tide07.ui.theme.TideEmptyState
import com.kray7erld.tide07.ui.theme.TideHairline
import com.kray7erld.tide07.ui.theme.TidePageHeader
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

private fun formatEditorialDelay(ms: Int?): String = when {
    ms == null -> "—"
    ms == -2 -> "FAIL"
    ms <= 0 -> "TIMEOUT"
    else -> "${ms}ms"
}

@Composable
fun ProxiesChannel(viewModel: TideViewModel) {
    val snapshot by viewModel.snapshot.collectAsStateWithLifecycle()
    val groups by viewModel.proxyGroups.collectAsStateWithLifecycle()
    val delayState by viewModel.delayState.collectAsStateWithLifecycle()
    val favorites by viewModel.favoriteNodes.collectAsStateWithLifecycle()

    var selectedGroupName by rememberSaveable { mutableStateOf("") }
    var searchQuery by rememberSaveable { mutableStateOf("") }
    var countryFilter by rememberSaveable { mutableStateOf<String?>(null) }
    var favoritesOnly by rememberSaveable { mutableStateOf(false) }
    var sortByDelay by rememberSaveable { mutableStateOf(false) }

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

        val subGroups = raw.filter { name ->
            if (!groupNameSet.contains(name)) return@filter false
            if (countryFilter != null || favoritesOnly) return@filter false
            q.isEmpty() || name.contains(q, ignoreCase = true)
        }

        val regularNodes = raw.filter { name ->
            if (groupNameSet.contains(name)) return@filter false
            if (favoritesOnly && !favorites.contains(name)) return@filter false
            if (countryFilter != null && parseNormalizedNode(name)?.country != countryFilter) {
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
        // Editorial Page Header + Right Triggers (ORDER / TEST ALL)
        Column(
            modifier = Modifier
                .fillMaxWidth()
                .padding(horizontal = 18.dp)
                .padding(top = 18.dp),
        ) {
            TidePageHeader(
                eyebrow = "02 · PROXIES",
                title = "代理节点",
                trailing = {
                    Row(
                        verticalAlignment = Alignment.CenterVertically,
                        horizontalArrangement = Arrangement.spacedBy(14.dp),
                    ) {
                        TideEditorialTrigger(
                            text = if (sortByDelay) "BY DELAY" else "ORDER",
                            onClick = { sortByDelay = !sortByDelay },
                            active = sortByDelay,
                            underlined = false,
                        )
                        if (delayState.running) {
                            Row(
                                verticalAlignment = Alignment.CenterVertically,
                                horizontalArrangement = Arrangement.spacedBy(5.dp),
                            ) {
                                TideSignalDot(
                                    color = TideColors.Danger,
                                    size = 6.dp,
                                    pulsing = true,
                                )
                                TideEditorialTrigger(
                                    text = "STOP",
                                    onClick = viewModel::cancelDelayTest,
                                    danger = true,
                                )
                            }
                        } else {
                            TideEditorialTrigger(
                                text = "TEST ALL",
                                onClick = { viewModel.startDelayTest(activeGroup?.name) },
                                enabled = snapshot.profiles.isNotEmpty(),
                            )
                        }
                    }
                },
            )
        }

        // Frameless Group Underline Tabs
        if (groups.isNotEmpty()) {
            LazyRow(
                contentPadding = PaddingValues(horizontal = 18.dp),
                horizontalArrangement = Arrangement.spacedBy(18.dp),
            ) {
                items(groups, key = { it.name }) { group ->
                    TideUnderlineTab(
                        text = group.name,
                        count = group.all.size,
                        selected = activeGroup?.name == group.name,
                        onClick = { selectedGroupName = group.name },
                    )
                }
            }
            TideHairline()
        }

        // Frameless Search Field + Country Index Tabs
        Column(
            modifier = Modifier
                .fillMaxWidth()
                .padding(horizontal = 18.dp, vertical = 4.dp),
        ) {
            TideUnderlineSearchField(
                value = searchQuery,
                onValueChange = { searchQuery = it },
                placeholder = "筛选节点 (${filteredMembers.size})",
            )
        }

        if (activeGroup != null) {
            LazyRow(
                contentPadding = PaddingValues(horizontal = 18.dp),
                horizontalArrangement = Arrangement.spacedBy(16.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                item(key = "country_all") {
                    TideUnderlineTab(
                        text = "ALL",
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
            TideHairline()
        }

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
                            "请先在 03 PROFILES 导入订阅"
                        } else {
                            "进入 Standby 离线模式即可浏览节点并测速"
                        },
                    )
                    if (snapshot.profiles.isNotEmpty()) {
                        TideEditorialTrigger(
                            text = "ENTER STANDBY & LOAD",
                            onClick = { viewModel.startStandby() },
                        )
                    }
                }
            }
        } else if (filteredMembers.isEmpty()) {
            TideEmptyState(
                title = "未匹配到符合筛选条件的节点",
                subtitle = "尝试清空搜索词或切换地区/收藏筛选",
            )
        } else {
            LazyColumn(
                modifier = Modifier.fillMaxSize(),
                contentPadding = PaddingValues(horizontal = 18.dp, vertical = 4.dp),
            ) {
                items(filteredMembers, key = { "${activeGroup?.name}:$it" }) { node ->
                    val isSelected = activeGroup?.now == node
                    val isSubGroup = groupNameSet.contains(node)
                    val isBuiltinDirect = node.equals("DIRECT", ignoreCase = true)
                    val delayMs = delayState.delays[node]
                    val rawType = activeGroup?.nodeTypes?.get(node)
                    val isFav = !isSubGroup && !isBuiltinDirect && favorites.contains(node)

                    EditorialNodeRow(
                        name = node,
                        rawType = rawType,
                        isSubGroup = isSubGroup,
                        isBuiltinDirect = isBuiltinDirect,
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
}

@Composable
private fun EditorialNodeRow(
    name: String,
    rawType: String?,
    isSubGroup: Boolean,
    isBuiltinDirect: Boolean,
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
    val isTimeoutOrFail = delayMs != null && delayMs <= 0
    val delayColor = when {
        delayMs == null -> TideColors.InkMuted
        delayMs <= 0 -> TideColors.InkMuted
        delayMs < 180 -> TideColors.Ink
        delayMs < 400 -> TideColors.Warning
        else -> TideColors.Danger
    }
    val bottomRuleColor = if (selected) TideColors.BrandSignal else TideColors.Rule

    Row(
        modifier = Modifier
            .fillMaxWidth()
            .defaultMinSize(minHeight = 58.dp)
            .drawBehind {
                val stroke = 1.dp.toPx()
                drawLine(
                    color = bottomRuleColor,
                    start = Offset(0f, size.height - stroke / 2f),
                    end = Offset(size.width, size.height - stroke / 2f),
                    strokeWidth = stroke,
                )
            }
            .clickable(onClick = onSelect)
            .padding(vertical = 11.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        // Left: Node Title + Caption
        Column(
            modifier = Modifier.weight(1f),
            verticalArrangement = Arrangement.spacedBy(4.dp),
        ) {
            Row(
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(8.dp),
            ) {
                if (isSubGroup) {
                    Icon(
                        imageVector = Icons.Outlined.Layers,
                        contentDescription = null,
                        tint = TideColors.InkMuted,
                        modifier = Modifier.size(14.dp),
                    )
                } else if (selected) {
                    TideSignalDot(color = TideColors.BrandSignal, size = 6.dp)
                }

                if (parsed != null) {
                    Row(
                        verticalAlignment = Alignment.Bottom,
                        horizontalArrangement = Arrangement.spacedBy(8.dp),
                    ) {
                        Text(
                            text = parsed.country,
                            style = TideText.NodeCountry.copy(
                                fontWeight = if (selected) FontWeight.SemiBold else FontWeight.Medium,
                            ),
                        )
                        Text(
                            text = parsed.seq,
                            style = TideText.NodeSeq.copy(
                                color = if (selected) TideColors.InkSecondary else TideColors.InkMuted,
                            ),
                        )
                    }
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

            // Subtitle: Protocol · Subscription
            Row(
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.spacedBy(6.dp),
            ) {
                Text(
                    text = protoLabel,
                    style = TideText.Caption,
                )
                if (parsed != null) {
                    Text(
                        text = "·",
                        style = TideText.Caption.copy(color = TideColors.RuleStrong),
                    )
                    Text(
                        text = parsed.subName,
                        style = TideText.Caption,
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                    )
                }
            }
        }

        Spacer(Modifier.width(10.dp))

        // Right: Delay + Brand-Signal Star
        Text(
            text = formatEditorialDelay(delayMs),
            style = TideText.Mono.copy(
                color = delayColor,
                textDecoration = if (isTimeoutOrFail) TextDecoration.LineThrough else TextDecoration.None,
            ),
            maxLines = 1,
        )

        if (!isSubGroup && !isBuiltinDirect) {
            Spacer(Modifier.width(6.dp))
            Box(
                modifier = Modifier
                    .size(36.dp)
                    .clickable(onClick = onToggleFavorite),
                contentAlignment = Alignment.Center,
            ) {
                Icon(
                    imageVector = if (favorite) Icons.Filled.Star else Icons.Outlined.StarBorder,
                    contentDescription = if (favorite) "Unfavorite" else "Favorite",
                    tint = if (favorite) TideColors.BrandSignal else TideColors.InkMuted.copy(alpha = 0.7f),
                    modifier = Modifier.size(16.dp),
                )
            }
        }
    }
}
