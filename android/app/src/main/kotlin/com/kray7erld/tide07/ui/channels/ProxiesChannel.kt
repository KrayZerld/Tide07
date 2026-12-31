package com.kray7erld.tide07.ui.channels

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
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.lazy.LazyColumn
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.items
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.filled.Star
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
import androidx.compose.ui.draw.clip
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.lifecycle.compose.collectAsStateWithLifecycle
import com.kray7erld.tide07.ui.model.TideFormat
import com.kray7erld.tide07.ui.state.TideViewModel
import com.kray7erld.tide07.ui.theme.TideColors
import com.kray7erld.tide07.ui.theme.TideEmptyState
import com.kray7erld.tide07.ui.theme.TideGhostButton
import com.kray7erld.tide07.ui.theme.TideHairline
import com.kray7erld.tide07.ui.theme.TidePill
import com.kray7erld.tide07.ui.theme.TideRadii
import com.kray7erld.tide07.ui.theme.TideText
import com.kray7erld.tide07.ui.theme.TideTextField

@Composable
fun ProxiesChannel(viewModel: TideViewModel) {
    val snapshot by viewModel.snapshot.collectAsStateWithLifecycle()
    val groups by viewModel.proxyGroups.collectAsStateWithLifecycle()
    val delayState by viewModel.delayState.collectAsStateWithLifecycle()
    val favorites by viewModel.favoriteNodes.collectAsStateWithLifecycle()

    var selectedGroupName by rememberSaveable { mutableStateOf("") }
    var searchQuery by rememberSaveable { mutableStateOf("") }
    var favoritesOnly by rememberSaveable { mutableStateOf(false) }
    var sortByDelay by rememberSaveable { mutableStateOf(false) }

    LaunchedEffect(snapshot.phase) {
        if (snapshot.phase.isLive && groups.isEmpty()) {
            viewModel.refreshProxyGroups()
        }
    }

    val activeGroup = remember(groups, selectedGroupName) {
        groups.firstOrNull { it.name == selectedGroupName } ?: groups.firstOrNull()
    }

    val filteredNodes = remember(activeGroup, searchQuery, favoritesOnly, sortByDelay, favorites, delayState.delays) {
        val raw = activeGroup?.all.orEmpty()
        val q = searchQuery.trim()
        val filtered = raw.filter { node ->
            val matchQuery = q.isEmpty() || node.contains(q, ignoreCase = true)
            val matchFav = !favoritesOnly || favorites.contains(node)
            matchQuery && matchFav
        }
        if (sortByDelay) {
            filtered.sortedBy { node ->
                val ms = delayState.delays[node]
                when {
                    ms == null -> Int.MAX_VALUE - 1
                    ms < 0 -> Int.MAX_VALUE
                    else -> ms
                }
            }
        } else {
            filtered
        }
    }

    Column(modifier = Modifier.fillMaxSize()) {
        // Group pills
        if (groups.isNotEmpty()) {
            LazyRow(
                contentPadding = PaddingValues(horizontal = 14.dp, vertical = 10.dp),
                horizontalArrangement = Arrangement.spacedBy(8.dp),
            ) {
                items(groups, key = { it.name }) { group ->
                    TidePill(
                        text = "${group.name} (${group.all.size})",
                        selected = activeGroup?.name == group.name,
                        onClick = { selectedGroupName = group.name },
                    )
                }
            }
        }

        // Filter + Delay Test Bar
        Column(
            modifier = Modifier
                .fillMaxWidth()
                .padding(horizontal = 14.dp, vertical = 6.dp),
            verticalArrangement = Arrangement.spacedBy(8.dp),
        ) {
            TideTextField(
                value = searchQuery,
                onValueChange = { searchQuery = it },
                placeholder = "筛选节点名称...",
            )
            Row(
                modifier = Modifier.fillMaxWidth(),
                horizontalArrangement = Arrangement.spacedBy(8.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                TidePill(
                    text = if (favoritesOnly) "★ 仅收藏" else "☆ 收藏",
                    selected = favoritesOnly,
                    onClick = { favoritesOnly = !favoritesOnly },
                )
                TidePill(
                    text = if (sortByDelay) "按延迟 ↑" else "默认排序",
                    selected = sortByDelay,
                    onClick = { sortByDelay = !sortByDelay },
                )
                Spacer(Modifier.weight(1f))
                if (delayState.running) {
                    TideGhostButton(
                        text = "CANCEL",
                        onClick = viewModel::cancelDelayTest,
                        danger = true,
                        modifier = Modifier.height(30.dp),
                    )
                } else {
                    TideGhostButton(
                        text = "DELAY TEST",
                        onClick = { viewModel.startDelayTest(activeGroup?.name) },
                        accent = true,
                        enabled = snapshot.profiles.isNotEmpty(),
                        modifier = Modifier.height(30.dp),
                    )
                }
            }
        }

        TideHairline()

        if (!snapshot.phase.isLive && groups.isEmpty()) {
            Box(
                modifier = Modifier
                    .fillMaxSize()
                    .padding(16.dp),
                contentAlignment = Alignment.Center,
            ) {
                Column(horizontalAlignment = Alignment.CenterHorizontally) {
                    TideEmptyState(
                        title = "策略组未加载",
                        subtitle = if (snapshot.profiles.isEmpty()) {
                            "请先在 03 PROFILES 导入订阅"
                        } else {
                            "点击下方按钮进入 Standby 离线加载节点并测速"
                        },
                    )
                    if (snapshot.profiles.isNotEmpty()) {
                        TideGhostButton(
                            text = "ENTER STANDBY & LOAD",
                            onClick = { viewModel.startStandby() },
                            accent = true,
                        )
                    }
                }
            }
        } else if (filteredNodes.isEmpty()) {
            TideEmptyState(
                title = "没有匹配的节点",
                subtitle = "尝试清空搜索词或取消收藏筛选",
            )
        } else {
            LazyColumn(
                modifier = Modifier.fillMaxSize(),
                contentPadding = PaddingValues(horizontal = 14.dp, vertical = 10.dp),
                verticalArrangement = Arrangement.spacedBy(8.dp),
            ) {
                items(filteredNodes, key = { "${activeGroup?.name}:$it" }) { node ->
                    val isSelected = activeGroup?.now == node
                    val delayMs = delayState.delays[node]
                    val nodeType = activeGroup?.nodeTypes?.get(node).orEmpty()
                    val isFav = favorites.contains(node)
                    ProxyNodeCard(
                        name = node,
                        type = nodeType,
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
private fun ProxyNodeCard(
    name: String,
    type: String,
    delayMs: Int?,
    selected: Boolean,
    favorite: Boolean,
    onSelect: () -> Unit,
    onToggleFavorite: () -> Unit,
) {
    val borderColor = if (selected) TideColors.AccentBorder else TideColors.Rule
    val bgColor = if (selected) TideColors.Accent.copy(alpha = 0.06f) else TideColors.Surface
    val delayColor = when {
        delayMs == null -> TideColors.InkMuted
        delayMs < 0 -> TideColors.Danger
        delayMs < 150 -> TideColors.Success
        delayMs < 400 -> TideColors.Warning
        else -> TideColors.Danger
    }

    Row(
        modifier = Modifier
            .fillMaxWidth()
            .clip(TideRadii.Card)
            .background(bgColor)
            .border(1.dp, borderColor, TideRadii.Card)
            .clickable(onClick = onSelect)
            .padding(horizontal = 12.dp, vertical = 11.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        if (selected) {
            Box(
                modifier = Modifier
                    .width(2.5.dp)
                    .height(26.dp)
                    .background(TideColors.Accent),
            )
            Spacer(Modifier.width(10.dp))
        }

        Column(modifier = Modifier.weight(1f)) {
            Text(
                text = name,
                style = TideText.Body.copy(color = if (selected) TideColors.Accent else TideColors.Ink),
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
            )
            if (type.isNotBlank()) {
                Spacer(Modifier.height(2.dp))
                Text(
                    text = type.uppercase(),
                    style = TideText.Caption,
                )
            }
        }

        Spacer(Modifier.width(8.dp))

        Text(
            text = TideFormat.delay(delayMs),
            style = TideText.Mono.copy(color = delayColor),
        )

        Spacer(Modifier.width(10.dp))

        Icon(
            imageVector = if (favorite) Icons.Filled.Star else Icons.Outlined.StarBorder,
            contentDescription = "Favorite",
            tint = if (favorite) TideColors.Warning else TideColors.InkMuted,
            modifier = Modifier
                .size(20.dp)
                .clickable(onClick = onToggleFavorite),
        )
    }
}
