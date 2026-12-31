package com.kray7erld.tide07.ui.theme

import androidx.compose.animation.core.LinearEasing
import androidx.compose.animation.core.RepeatMode
import androidx.compose.animation.core.animateFloat
import androidx.compose.animation.core.infiniteRepeatable
import androidx.compose.animation.core.rememberInfiniteTransition
import androidx.compose.animation.core.tween
import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.RowScope
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.defaultMinSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.material.icons.Icons
import androidx.compose.material.icons.outlined.Close
import androidx.compose.material.icons.outlined.Search
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.Icon
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Surface
import androidx.compose.material3.Switch
import androidx.compose.material3.SwitchDefaults
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.alpha
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.drawBehind
import androidx.compose.ui.focus.onFocusChanged
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.graphics.vector.ImageVector
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextDecoration
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import androidx.compose.ui.window.Dialog

@Composable
fun TideCard(
    modifier: Modifier = Modifier,
    borderColor: Color = TideColors.Rule,
    backgroundColor: Color = TideColors.Surface,
    padding: Dp = 12.dp,
    content: @Composable ColumnScope.() -> Unit,
) {
    Surface(
        modifier = modifier.fillMaxWidth(),
        shape = TideRadii.Card,
        color = backgroundColor,
        border = BorderStroke(1.dp, borderColor),
    ) {
        Column(modifier = Modifier.padding(padding), content = content)
    }
}

@Composable
fun TideSectionHeader(
    index: String,
    title: String,
    modifier: Modifier = Modifier,
    trailing: (@Composable () -> Unit)? = null,
) {
    Row(
        modifier = modifier.fillMaxWidth(),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.SpaceBetween,
    ) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            Text(
                text = index,
                style = TideText.SectionLabel.copy(color = TideColors.Accent),
            )
            Spacer(Modifier.width(8.dp))
            Text(
                text = title,
                style = TideText.SectionLabel,
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
            )
        }
        trailing?.invoke()
    }
}

@Composable
fun TideHairline(
    modifier: Modifier = Modifier,
    color: Color = TideColors.Rule,
) {
    HorizontalDivider(modifier = modifier, thickness = 1.dp, color = color)
}

@Composable
fun TidePrimaryButton(
    text: String,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
    enabled: Boolean = true,
) {
    Button(
        onClick = onClick,
        enabled = enabled,
        modifier = modifier.height(38.dp),
        shape = TideRadii.Control,
        contentPadding = PaddingValues(horizontal = 14.dp, vertical = 0.dp),
        colors = ButtonDefaults.buttonColors(
            containerColor = TideColors.Accent,
            contentColor = TideColors.AccentInk,
            disabledContainerColor = TideColors.Active,
            disabledContentColor = TideColors.InkMuted,
        ),
    ) {
        Text(
            text = text,
            style = TideText.Mono.copy(color = if (enabled) TideColors.AccentInk else TideColors.InkMuted),
            maxLines = 1,
        )
    }
}

@Composable
fun TideGhostButton(
    text: String,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
    enabled: Boolean = true,
    accent: Boolean = false,
    danger: Boolean = false,
) {
    val border = when {
        !enabled -> TideColors.Rule
        danger -> TideColors.Danger.copy(alpha = 0.45f)
        accent -> TideColors.AccentBorder
        else -> TideColors.RuleStrong
    }
    val fg = when {
        !enabled -> TideColors.InkMuted
        danger -> TideColors.Danger
        accent -> TideColors.Accent
        else -> TideColors.Ink
    }
    val bg = when {
        !enabled -> Color.Transparent
        danger -> TideColors.DangerSoft
        accent -> TideColors.AccentSoft
        else -> TideColors.SurfaceAlt
    }
    OutlinedButton(
        onClick = onClick,
        enabled = enabled,
        modifier = modifier.height(36.dp),
        shape = TideRadii.Control,
        border = BorderStroke(1.dp, border),
        contentPadding = PaddingValues(horizontal = 12.dp, vertical = 0.dp),
        colors = ButtonDefaults.outlinedButtonColors(
            containerColor = bg,
            contentColor = fg,
            disabledContentColor = TideColors.InkMuted,
        ),
    ) {
        Text(
            text = text,
            style = TideText.Mono.copy(color = fg),
            maxLines = 1,
            overflow = TextOverflow.Ellipsis,
        )
    }
}

@Composable
fun TidePill(
    text: String,
    selected: Boolean,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
) {
    val bg = if (selected) TideColors.AccentSoft else TideColors.SurfaceAlt
    val border = if (selected) TideColors.AccentBorder else TideColors.Rule
    val fg = if (selected) TideColors.Accent else TideColors.InkSecondary
    Box(
        modifier = modifier
            .clip(TideRadii.Control)
            .background(bg)
            .border(1.dp, border, TideRadii.Control)
            .clickable(onClick = onClick)
            .padding(horizontal = 10.dp, vertical = 6.dp),
        contentAlignment = Alignment.Center,
    ) {
        Text(
            text = text,
            style = TideText.Caption.copy(color = fg),
            maxLines = 1,
            overflow = TextOverflow.Ellipsis,
        )
    }
}

@Composable
fun TideStatusBadge(
    label: String,
    dotColor: Color,
    modifier: Modifier = Modifier,
    textColor: Color = TideColors.InkSecondary,
) {
    Row(
        modifier = modifier
            .clip(TideRadii.Control)
            .background(TideColors.SurfaceAlt)
            .border(1.dp, TideColors.Rule, TideRadii.Control)
            .padding(horizontal = 8.dp, vertical = 4.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Box(
            modifier = Modifier
                .size(6.dp)
                .clip(CircleShape)
                .background(dotColor),
        )
        Spacer(Modifier.width(6.dp))
        Text(
            text = label,
            style = TideText.Caption.copy(color = textColor),
            maxLines = 1,
        )
    }
}

@Composable
fun TideTextField(
    value: String,
    onValueChange: (String) -> Unit,
    placeholder: String,
    modifier: Modifier = Modifier,
    singleLine: Boolean = true,
) {
    Box(
        modifier = modifier
            .fillMaxWidth()
            .clip(TideRadii.Control)
            .background(TideColors.Darkroom)
            .border(1.dp, TideColors.RuleStrong, TideRadii.Control)
            .padding(horizontal = 10.dp, vertical = 9.dp),
    ) {
        if (value.isEmpty()) {
            Text(
                text = placeholder,
                style = TideText.Mono.copy(color = TideColors.InkMuted),
                maxLines = if (singleLine) 1 else Int.MAX_VALUE,
            )
        }
        BasicTextField(
            value = value,
            onValueChange = onValueChange,
            singleLine = singleLine,
            textStyle = TideText.Mono.copy(color = TideColors.Ink),
            cursorBrush = SolidColor(TideColors.Accent),
            modifier = Modifier.fillMaxWidth(),
        )
    }
}

@Composable
fun TideSwitch(
    checked: Boolean,
    onCheckedChange: (Boolean) -> Unit,
    modifier: Modifier = Modifier,
    enabled: Boolean = true,
) {
    Switch(
        checked = checked,
        onCheckedChange = onCheckedChange,
        enabled = enabled,
        modifier = modifier,
        colors = SwitchDefaults.colors(
            checkedThumbColor = TideColors.AccentInk,
            checkedTrackColor = TideColors.Accent,
            uncheckedThumbColor = TideColors.InkSecondary,
            uncheckedTrackColor = TideColors.SurfaceAlt,
            uncheckedBorderColor = TideColors.RuleStrong,
        ),
    )
}

@Composable
fun TideEmptyState(
    title: String,
    subtitle: String,
    modifier: Modifier = Modifier,
) {
    Column(
        modifier = modifier
            .fillMaxWidth()
            .padding(vertical = 32.dp, horizontal = 16.dp),
        horizontalAlignment = Alignment.CenterHorizontally,
    ) {
        Text(text = title, style = TideText.Title.copy(color = TideColors.InkSecondary))
        Spacer(Modifier.height(6.dp))
        Text(text = subtitle, style = TideText.BodyMuted)
    }
}

// =========================================================================
// Swedish Editorial Darkroom Primitives (Frameless Hairline Grammar)
// =========================================================================

@Composable
fun TideSignalDot(
    color: Color,
    modifier: Modifier = Modifier,
    size: Dp = 6.dp,
    hollow: Boolean = false,
    pulsing: Boolean = false,
) {
    val alpha = if (pulsing) {
        val transition = rememberInfiniteTransition(label = "signalPulse")
        val animated by transition.animateFloat(
            initialValue = 1f,
            targetValue = 0.4f,
            animationSpec = infiniteRepeatable(
                animation = tween(durationMillis = 900),
                repeatMode = RepeatMode.Reverse,
            ),
            label = "signalPulseAlpha",
        )
        animated
    } else {
        1f
    }
    Box(
        modifier = modifier
            .size(size)
            .alpha(alpha)
            .clip(CircleShape)
            .then(
                if (hollow) {
                    Modifier.border(1.dp, color, CircleShape)
                } else {
                    Modifier.background(color)
                },
            ),
    )
}

@Composable
fun TidePageHeader(
    eyebrow: String,
    title: String,
    modifier: Modifier = Modifier,
    trailing: (@Composable () -> Unit)? = null,
) {
    Column(modifier = modifier.fillMaxWidth()) {
        Row(
            modifier = Modifier
                .fillMaxWidth()
                .padding(bottom = 12.dp),
            verticalAlignment = Alignment.Bottom,
            horizontalArrangement = Arrangement.SpaceBetween,
        ) {
            Column(modifier = Modifier.weight(1f)) {
                Text(
                    text = eyebrow,
                    style = TideText.Eyebrow,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
                Spacer(Modifier.height(4.dp))
                Text(
                    text = title,
                    style = TideText.PageTitle,
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
            }
            if (trailing != null) {
                Spacer(Modifier.width(12.dp))
                trailing()
            }
        }
        TideHairline()
    }
}

@Composable
fun TideEditorialSectionHeader(
    eyebrow: String,
    modifier: Modifier = Modifier,
    trailing: (@Composable () -> Unit)? = null,
) {
    Row(
        modifier = modifier.fillMaxWidth(),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.SpaceBetween,
    ) {
        Text(
            text = eyebrow,
            style = TideText.Eyebrow,
            maxLines = 1,
            overflow = TextOverflow.Ellipsis,
            modifier = Modifier.weight(1f, fill = false),
        )
        if (trailing != null) {
            Spacer(Modifier.width(12.dp))
            trailing()
        }
    }
}

@Composable
fun TideUnderlineTab(
    text: String,
    selected: Boolean,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
    count: Int? = null,
    indicatorColor: Color = TideColors.BrandSignal,
) {
    Box(
        modifier = modifier
            .defaultMinSize(minHeight = 36.dp)
            .clickable(onClick = onClick)
            .drawBehind {
                if (selected) {
                    val strokePx = 1.5.dp.toPx()
                    drawLine(
                        color = indicatorColor,
                        start = Offset(0f, size.height - strokePx / 2f),
                        end = Offset(size.width, size.height - strokePx / 2f),
                        strokeWidth = strokePx,
                    )
                }
            }
            .padding(horizontal = 2.dp, vertical = 8.dp),
        contentAlignment = Alignment.Center,
    ) {
        Row(
            verticalAlignment = Alignment.CenterVertically,
            horizontalArrangement = Arrangement.spacedBy(4.dp),
        ) {
            Text(
                text = text,
                style = TideText.EditorialAction.copy(
                    fontWeight = if (selected) FontWeight.Medium else FontWeight.Normal,
                    color = if (selected) TideColors.Ink else TideColors.InkMuted,
                ),
                maxLines = 1,
                overflow = TextOverflow.Ellipsis,
            )
            if (count != null) {
                Text(
                    text = count.toString(),
                    style = TideText.Caption.copy(
                        color = if (selected) TideColors.Accent else TideColors.InkMuted,
                    ),
                    maxLines = 1,
                )
            }
        }
    }
}

@Composable
fun TideEditorialTrigger(
    text: String,
    onClick: () -> Unit,
    modifier: Modifier = Modifier,
    enabled: Boolean = true,
    active: Boolean = false,
    danger: Boolean = false,
    underlined: Boolean = true,
) {
    val fg = when {
        !enabled -> TideColors.InkMuted.copy(alpha = 0.45f)
        danger -> TideColors.Danger
        active -> TideColors.Ink
        else -> TideColors.InkSecondary
    }
    Box(
        modifier = modifier
            .defaultMinSize(minHeight = 34.dp)
            .clickable(enabled = enabled, onClick = onClick)
            .drawBehind {
                if (active) {
                    val strokePx = 1.5.dp.toPx()
                    drawLine(
                        color = if (danger) TideColors.Danger else TideColors.BrandSignal,
                        start = Offset(0f, size.height - strokePx / 2f),
                        end = Offset(size.width, size.height - strokePx / 2f),
                        strokeWidth = strokePx,
                    )
                }
            }
            .padding(horizontal = 2.dp, vertical = 6.dp),
        contentAlignment = Alignment.Center,
    ) {
        Text(
            text = text,
            style = TideText.EditorialAction.copy(
                color = fg,
                fontWeight = if (active) FontWeight.Medium else FontWeight.Normal,
                textDecoration = if (underlined && !active) TextDecoration.Underline else TextDecoration.None,
            ),
            maxLines = 1,
            overflow = TextOverflow.Ellipsis,
        )
    }
}

@Composable
fun TideInlineSwitch(
    checked: Boolean,
    onCheckedChange: (Boolean) -> Unit,
    modifier: Modifier = Modifier,
    enabled: Boolean = true,
) {
    Row(
        modifier = modifier
            .defaultMinSize(minHeight = 40.dp)
            .clickable(enabled = enabled) { onCheckedChange(!checked) }
            .padding(horizontal = 4.dp, vertical = 6.dp),
        verticalAlignment = Alignment.CenterVertically,
        horizontalArrangement = Arrangement.spacedBy(8.dp),
    ) {
        Text(
            text = if (checked) "ON" else "OFF",
            style = TideText.EditorialAction.copy(
                fontWeight = if (checked) FontWeight.Medium else FontWeight.Normal,
                color = when {
                    !enabled -> TideColors.InkMuted.copy(alpha = 0.45f)
                    checked -> TideColors.Ink
                    else -> TideColors.InkMuted
                },
            ),
        )
        TideSignalDot(
            color = when {
                !enabled -> TideColors.InkMuted.copy(alpha = 0.45f)
                checked -> TideColors.BrandSignal
                else -> TideColors.InkMuted
            },
            size = 8.dp,
            hollow = !checked,
        )
    }
}

@Composable
fun TideUnderlineSearchField(
    value: String,
    onValueChange: (String) -> Unit,
    placeholder: String,
    modifier: Modifier = Modifier,
    leadingIcon: ImageVector? = Icons.Outlined.Search,
) {
    var focused by remember { mutableStateOf(false) }
    val ruleColor = if (focused) TideColors.Ink else TideColors.Rule
    Row(
        modifier = modifier
            .fillMaxWidth()
            .defaultMinSize(minHeight = 38.dp)
            .drawBehind {
                val strokePx = 1.dp.toPx()
                drawLine(
                    color = ruleColor,
                    start = Offset(0f, size.height - strokePx / 2f),
                    end = Offset(size.width, size.height - strokePx / 2f),
                    strokeWidth = strokePx,
                )
            }
            .padding(vertical = 8.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        if (leadingIcon != null) {
            Icon(
                imageVector = leadingIcon,
                contentDescription = null,
                tint = TideColors.InkMuted,
                modifier = Modifier.size(15.dp),
            )
            Spacer(Modifier.width(8.dp))
        }
        Box(modifier = Modifier.weight(1f)) {
            if (value.isEmpty()) {
                Text(
                    text = placeholder,
                    style = TideText.Mono.copy(color = TideColors.InkMuted),
                    maxLines = 1,
                    overflow = TextOverflow.Ellipsis,
                )
            }
            BasicTextField(
                value = value,
                onValueChange = onValueChange,
                singleLine = true,
                textStyle = TideText.Mono.copy(color = TideColors.Ink),
                cursorBrush = SolidColor(TideColors.Accent),
                modifier = Modifier
                    .fillMaxWidth()
                    .onFocusChanged { focused = it.isFocused },
            )
        }
        if (value.isNotEmpty()) {
            Spacer(Modifier.width(4.dp))
            Box(
                modifier = Modifier
                    .size(34.dp)
                    .clip(TideRadii.Control)
                    .clickable { onValueChange("") },
                contentAlignment = Alignment.Center,
            ) {
                Icon(
                    imageVector = Icons.Outlined.Close,
                    contentDescription = "清空",
                    tint = TideColors.InkMuted,
                    modifier = Modifier.size(14.dp),
                )
            }
        }
    }
}

@Composable
fun TideDialogShell(
    title: String,
    onDismiss: () -> Unit,
    modifier: Modifier = Modifier,
    eyebrow: String? = null,
    dismissEnabled: Boolean = true,
    actions: @Composable RowScope.() -> Unit,
    content: @Composable ColumnScope.() -> Unit,
) {
    Dialog(onDismissRequest = { if (dismissEnabled) onDismiss() }) {
        Column(
            modifier = modifier
                .fillMaxWidth()
                .clip(TideRadii.Modal)
                .background(TideColors.Bg)
                .border(1.dp, TideColors.RuleStrong, TideRadii.Modal),
        ) {
            Row(
                modifier = Modifier
                    .fillMaxWidth()
                    .padding(start = 16.dp, end = 10.dp, top = 12.dp, bottom = 12.dp),
                verticalAlignment = Alignment.CenterVertically,
                horizontalArrangement = Arrangement.SpaceBetween,
            ) {
                Column(modifier = Modifier.weight(1f)) {
                    if (!eyebrow.isNullOrBlank()) {
                        Text(text = eyebrow, style = TideText.Eyebrow)
                        Spacer(Modifier.height(2.dp))
                    }
                    Text(
                        text = title,
                        style = TideText.Title,
                        maxLines = 1,
                        overflow = TextOverflow.Ellipsis,
                    )
                }
                Box(
                    modifier = Modifier
                        .size(36.dp)
                        .clip(TideRadii.Control)
                        .clickable(enabled = dismissEnabled, onClick = onDismiss),
                    contentAlignment = Alignment.Center,
                ) {
                    Icon(
                        imageVector = Icons.Outlined.Close,
                        contentDescription = "关闭",
                        tint = TideColors.InkSecondary,
                        modifier = Modifier.size(16.dp),
                    )
                }
            }
            TideHairline()

            Column(
                modifier = Modifier
                    .fillMaxWidth()
                    .padding(horizontal = 16.dp, vertical = 16.dp),
                content = content,
            )

            TideHairline()
            Row(
                modifier = Modifier
                    .fillMaxWidth()
                    .padding(horizontal = 14.dp, vertical = 8.dp),
                horizontalArrangement = Arrangement.spacedBy(16.dp, Alignment.End),
                verticalAlignment = Alignment.CenterVertically,
                content = actions,
            )
        }
    }
}

@Composable
fun TideSheetDragHandle(modifier: Modifier = Modifier) {
    Column(
        modifier = modifier.fillMaxWidth(),
        horizontalAlignment = Alignment.CenterHorizontally,
    ) {
        Box(
            modifier = Modifier
                .fillMaxWidth()
                .height(1.dp)
                .background(TideColors.RuleStrong),
        )
        Box(
            modifier = Modifier
                .padding(top = 10.dp, bottom = 12.dp)
                .width(28.dp)
                .height(2.dp)
                .background(TideColors.RuleStrong),
        )
    }
}

@Composable
fun TideIndeterminateRule(
    modifier: Modifier = Modifier,
    color: Color = TideColors.BrandSignal,
    trackColor: Color = TideColors.Rule,
) {
    val transition = rememberInfiniteTransition(label = "tideIndeterminateRule")
    val progress by transition.animateFloat(
        initialValue = -0.35f,
        targetValue = 1.35f,
        animationSpec = infiniteRepeatable(
            animation = tween(durationMillis = 1250, easing = LinearEasing),
            repeatMode = RepeatMode.Restart,
        ),
        label = "tideIndeterminateRulePos",
    )
    Canvas(
        modifier = modifier
            .fillMaxWidth()
            .height(1.5.dp),
    ) {
        val y = size.height / 2f
        drawLine(
            color = trackColor,
            start = Offset(0f, y),
            end = Offset(size.width, y),
            strokeWidth = 1.dp.toPx(),
        )
        val segWidth = size.width * 0.32f
        val startX = (progress * size.width).coerceIn(0f, size.width)
        val endX = (progress * size.width + segWidth).coerceIn(0f, size.width)
        if (endX > startX) {
            drawLine(
                color = color,
                start = Offset(startX, y),
                end = Offset(endX, y),
                strokeWidth = size.height,
            )
        }
    }
}
