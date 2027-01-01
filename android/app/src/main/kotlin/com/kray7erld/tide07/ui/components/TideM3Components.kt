package com.kray7erld.tide07.ui.components

import androidx.compose.animation.animateColorAsState
import androidx.compose.animation.core.animate
import androidx.compose.animation.core.tween
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.defaultMinSize
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.outlined.Close
import androidx.compose.material.icons.outlined.Search
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.hapticfeedback.HapticFeedbackType
import androidx.compose.ui.input.nestedscroll.NestedScrollConnection
import androidx.compose.ui.input.nestedscroll.NestedScrollSource
import androidx.compose.ui.input.nestedscroll.nestedScroll
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.platform.LocalHapticFeedback
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Velocity
import androidx.compose.ui.unit.dp
import com.kray7erld.tide07.ui.theme.TideMotion
import com.kray7erld.tide07.ui.theme.TideRadii
import com.kray7erld.tide07.ui.theme.TideText
import kotlinx.coroutines.Job
import kotlinx.coroutines.launch

@Composable
internal fun M3FilterChip(
    label: String,
    selected: Boolean,
    onClick: () -> Unit,
) {
    val cs = MaterialTheme.colorScheme
    val bg by animateColorAsState(
        targetValue = if (selected) cs.primaryContainer else cs.surfaceContainerHigh,
        animationSpec = tween(TideMotion.MicroDurationMs, easing = TideMotion.EmphasizedDecelerate),
        label = "chipBg",
    )
    val fg by animateColorAsState(
        targetValue = if (selected) cs.onPrimaryContainer else cs.onSurfaceVariant,
        animationSpec = tween(TideMotion.MicroDurationMs, easing = TideMotion.EmphasizedDecelerate),
        label = "chipFg",
    )

    Surface(
        onClick = onClick,
        modifier = Modifier.semantics { this.selected = selected },
        shape = TideRadii.Control,
        color = bg,
        tonalElevation = 0.dp,
    ) {
        Text(
            text = label,
            style = TideText.LabelMedium.copy(
                color = fg,
                fontWeight = if (selected) FontWeight.SemiBold else FontWeight.Medium,
            ),
            modifier = Modifier.padding(horizontal = 12.dp, vertical = 8.dp),
            maxLines = 1,
        )
    }
}

@Composable
internal fun M3SearchField(
    value: String,
    onValueChange: (String) -> Unit,
    placeholder: String,
    modifier: Modifier = Modifier,
    showLeadingSearch: Boolean = true,
    enabled: Boolean = true,
) {
    val cs = MaterialTheme.colorScheme
    Surface(
        modifier = modifier.fillMaxWidth(),
        shape = TideRadii.Control,
        color = cs.surfaceContainerHigh,
        tonalElevation = 0.dp,
    ) {
        Row(
            modifier = Modifier
                .fillMaxWidth()
                .defaultMinSize(minHeight = 44.dp)
                .padding(start = 12.dp, end = 4.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            if (showLeadingSearch) {
                Icon(
                    imageVector = Icons.Outlined.Search,
                    contentDescription = null,
                    tint = cs.onSurfaceVariant,
                    modifier = Modifier.size(18.dp),
                )
                Spacer(Modifier.width(8.dp))
            }
            Box(
                modifier = Modifier
                    .weight(1f)
                    .padding(vertical = 10.dp),
            ) {
                if (value.isEmpty()) {
                    Text(
                        text = placeholder,
                        style = TideText.BodyMedium.copy(color = cs.onSurfaceVariant),
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                    )
                }
                BasicTextField(
                    enabled = enabled,
                    value = value,
                    onValueChange = onValueChange,
                    singleLine = true,
                    textStyle = TideText.BodyMedium.copy(color = cs.onSurface),
                    cursorBrush = SolidColor(cs.primary),
                    modifier = Modifier.fillMaxWidth(),
                )
            }
            if (value.isNotEmpty()) {
                IconButton(
                    enabled = enabled,
                    onClick = { onValueChange("") },
                    modifier = Modifier.size(40.dp),
                ) {
                    Icon(
                        imageVector = Icons.Outlined.Close,
                        contentDescription = "清空",
                        tint = cs.onSurfaceVariant,
                        modifier = Modifier.size(16.dp),
                    )
                }
            }
        }
    }
}

/**
 * Unified minimalist physical pull-to-refresh container:
 * - Pure NestedScrollConnection (no Material spinner, no stuck-threshold state).
 * - Rubber-band damped vertical translation following the finger at native frame rate.
 * - Crisp haptic tick when crossing the trigger threshold.
 * - Fixed 280ms decelerated snap-back on release without lingering; async data updates inline as queued items arrive.
 */
@Composable
internal fun TidePullRefreshBox(
    onRefresh: () -> Unit,
    modifier: Modifier = Modifier,
    enabled: Boolean = true,
    content: @Composable BoxScope.() -> Unit,
) {
    val haptic = LocalHapticFeedback.current
    val scope = rememberCoroutineScope()
    val density = LocalDensity.current
    val thresholdPx = with(density) { 72.dp.toPx() }
    val maxPullPx = with(density) { 64.dp.toPx() }
    val latestEnabled by rememberUpdatedState(enabled)
    val latestOnRefresh by rememberUpdatedState(onRefresh)

    var pullPx by remember { mutableFloatStateOf(0f) }

    LaunchedEffect(enabled) {
        if (!enabled && pullPx > 0f) {
            val start = pullPx
            animate(
                initialValue = start,
                targetValue = 0f,
                animationSpec = tween(
                    durationMillis = 220,
                    easing = TideMotion.EmphasizedDecelerate,
                ),
            ) { value, _ ->
                pullPx = value
            }
        }
    }

    val connection = remember(thresholdPx, maxPullPx, scope, haptic) {
        var settleJob: Job? = null
        var thresholdHapticFired = false

        object : NestedScrollConnection {
            override fun onPreScroll(available: Offset, source: NestedScrollSource): Offset {
                if (source != NestedScrollSource.UserInput) return Offset.Zero
                if (available.y < 0f && pullPx > 0f) {
                    settleJob?.cancel()
                    settleJob = null
                    val next = (pullPx + available.y * 0.55f).coerceAtLeast(0f)
                    if (next < thresholdPx) thresholdHapticFired = false
                    val consumedY = (next - pullPx) / 0.55f
                    pullPx = next
                    return Offset(0f, consumedY)
                }
                return Offset.Zero
            }

            override fun onPostScroll(
                consumed: Offset,
                available: Offset,
                source: NestedScrollSource,
            ): Offset {
                if (source != NestedScrollSource.UserInput) return Offset.Zero
                if (!latestEnabled && pullPx <= 0f) return Offset.Zero
                if (available.y > 0f) {
                    settleJob?.cancel()
                    settleJob = null
                    val next = (pullPx + available.y * 0.55f).coerceAtMost(thresholdPx * 2.5f)
                    if (latestEnabled && !thresholdHapticFired && next >= thresholdPx) {
                        thresholdHapticFired = true
                        haptic.performHapticFeedback(HapticFeedbackType.TextHandleMove)
                    }
                    pullPx = next
                    return Offset(0f, available.y)
                }
                return Offset.Zero
            }

            override suspend fun onPreFling(available: Velocity): Velocity {
                if (pullPx <= 0f) return Velocity.Zero
                val start = pullPx
                val shouldTrigger = latestEnabled && start >= thresholdPx
                thresholdHapticFired = false
                settleJob?.cancel()
                settleJob = scope.launch {
                    animate(
                        initialValue = start,
                        targetValue = 0f,
                        animationSpec = tween(
                            durationMillis = 280,
                            easing = TideMotion.EmphasizedDecelerate,
                        ),
                    ) { value, _ ->
                        pullPx = value
                    }
                }
                if (shouldTrigger) {
                    latestOnRefresh()
                }
                return if (available.y > 0f) Velocity(0f, available.y) else Velocity.Zero
            }
        }
    }

    Box(
        modifier = modifier.nestedScroll(connection),
    ) {
        Box(
            modifier = Modifier
                .fillMaxSize()
                .graphicsLayer {
                    val f = (pullPx / thresholdPx).coerceAtLeast(0f)
                    val damped = if (f <= 1f) f else 1f + (f - 1f) * 0.28f
                    translationY = maxPullPx * damped.coerceIn(0f, 1.45f)
                },
            content = content,
        )
    }
}
