package com.kray7erld.tide07.ui.theme

import androidx.compose.foundation.BorderStroke
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.text.BasicTextField
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.HorizontalDivider
import androidx.compose.material3.OutlinedButton
import androidx.compose.material3.Surface
import androidx.compose.material3.Switch
import androidx.compose.material3.SwitchDefaults
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.SolidColor
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp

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
