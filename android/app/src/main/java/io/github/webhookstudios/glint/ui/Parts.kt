package io.github.webhookstudios.glint.ui

import androidx.annotation.DrawableRes
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.foundation.gestures.horizontalDrag
import androidx.compose.ui.input.pointer.positionChange
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Icon
import androidx.compose.material3.IconButton
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Surface
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.CornerRadius
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.res.painterResource
import androidx.compose.ui.semantics.ProgressBarRangeInfo
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.onClick
import androidx.compose.ui.semantics.progressBarRangeInfo
import androidx.compose.ui.semantics.role
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.setProgress
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.unit.Dp
import androidx.compose.ui.unit.dp
import kotlin.math.abs
import kotlin.math.roundToInt

@Composable
fun Ico(@DrawableRes id: Int, label: String?, modifier: Modifier = Modifier, tint: Color = androidx.compose.material3.LocalContentColor.current, size: Dp = 22.dp) {
    Icon(painterResource(id), label, modifier.size(size), tint = tint)
}

@Composable
fun IconAction(@DrawableRes id: Int, label: String, enabled: Boolean = true, tint: Color = androidx.compose.material3.LocalContentColor.current, onClick: () -> Unit) {
    IconButton(onClick = onClick, enabled = enabled) { Ico(id, label, tint = if (enabled) tint else tint.copy(alpha = 0.38f)) }
}

/** A rounded pill button, filled for the main action. */
@Composable
fun Pill(text: String, filled: Boolean = false, @DrawableRes icon: Int? = null, modifier: Modifier = Modifier, enabled: Boolean = true, onClick: () -> Unit) {
    val p = sedge
    Surface(
        onClick = onClick,
        enabled = enabled,
        shape = CircleShape,
        color = if (filled) p.accentBg else p.soft,
        contentColor = if (filled) p.accentFg else p.ink,
        modifier = modifier.height(40.dp),
    ) {
        Row(Modifier.padding(horizontal = 16.dp), verticalAlignment = Alignment.CenterVertically, horizontalArrangement = Arrangement.Center) {
            if (icon != null) {
                Ico(icon, null, size = 18.dp)
                Spacer(Modifier.width(8.dp))
            }
            Text(text, style = MaterialTheme.typography.labelLarge, maxLines = 1)
        }
    }
}

/** A choice chip that shows whether it is on. */
@Composable
fun Choice(text: String, on: Boolean, onClick: () -> Unit) {
    val p = sedge
    Surface(
        onClick = onClick,
        shape = CircleShape,
        color = if (on) p.tint else p.soft,
        contentColor = if (on) p.ink else p.muted,
        modifier = Modifier.height(36.dp).semantics { stateDescription = if (on) "Selected" else "Not selected" },
    ) {
        Box(Modifier.padding(horizontal = 14.dp), contentAlignment = Alignment.Center) {
            Text(text, style = MaterialTheme.typography.labelMedium)
        }
    }
}

/**
 * A slider for the editor: a thin track filled from zero (or from the left end), a small knob, the
 * name and value above it. Double-tap resets it. Drag anywhere on the row to change the value, so a
 * thumb doesn't have to find the knob.
 */
@Composable
fun EditSlider(
    label: String,
    value: Float,
    range: ClosedFloatingPointRange<Float>,
    modifier: Modifier = Modifier,
    resetTo: Float = 0f,
    step: Float = 1f,
    shown: (Float) -> String = { v -> fmt(v) },
    onStart: () -> Unit = {},
    onEnd: () -> Unit = {},
    onChange: (Float) -> Unit,
) {
    val p = sedge
    val current by rememberUpdatedState(value)
    val change by rememberUpdatedState(onChange)
    var width by remember { mutableFloatStateOf(1f) }
    fun snap(v: Float) = (if (step > 0f) (v / step).roundToInt() * step else v).coerceIn(range.start, range.endInclusive)
    val span = range.endInclusive - range.start
    Column(
        modifier
            .fillMaxWidth()
            .semantics(mergeDescendants = true) {
                contentDescription = label
                stateDescription = shown(value)
                progressBarRangeInfo = ProgressBarRangeInfo(value, range)
                setProgress { change(snap(it)); true }
            }
            .padding(horizontal = 20.dp, vertical = 4.dp),
    ) {
        Row(Modifier.fillMaxWidth(), verticalAlignment = Alignment.CenterVertically) {
            Text(label, style = MaterialTheme.typography.bodyMedium, modifier = Modifier.weight(1f))
            Text(
                shown(value),
                style = MaterialTheme.typography.bodyMedium.steady,
                color = if (abs(value - resetTo) < step / 2) p.muted else p.accent,
                textAlign = TextAlign.End,
            )
        }
        Canvas(
            Modifier
                .fillMaxWidth()
                .height(32.dp)
                .pointerInput(range) {
                    width = size.width.toFloat()
                    detectTapGestures(onDoubleTap = { onStart(); change(resetTo); onEnd() })
                }
                .pointerInput(range, step) {
                    // Only a clearly sideways drag moves the slider; anything more up-and-down is
                    // left to the panel's scrolling, so scrolling past a slider can't nudge it.
                    awaitEachGesture {
                        val down = awaitFirstDown(requireUnconsumed = false)
                        val slop = viewConfiguration.touchSlop
                        var dx = 0f
                        var dy = 0f
                        var claimed = false
                        while (!claimed) {
                            val ev = awaitPointerEvent()
                            val ch = ev.changes.firstOrNull { it.id == down.id } ?: return@awaitEachGesture
                            if (!ch.pressed || ch.isConsumed) return@awaitEachGesture
                            val d = ch.positionChange()
                            dx += d.x; dy += d.y
                            if (abs(dy) > slop && abs(dy) > abs(dx) * 0.8f) return@awaitEachGesture
                            if (abs(dx) > slop * 1.5f && abs(dx) > abs(dy) * 2f) { claimed = true; ch.consume() }
                        }
                        val start = current
                        var dragged = 0f
                        onStart()
                        horizontalDrag(down.id) { ch ->
                            dragged += ch.positionChange().x
                            ch.consume()
                            // Moves by how far the finger travels, not to where it is, so a light touch can't jump the value.
                            change(snap(start + dragged / size.width * span))
                        }
                        onEnd()
                    }
                },
        ) {
            val y = size.height / 2
            val track = 4.dp.toPx()
            val knob = 7.dp.toPx()
            fun xOf(v: Float) = knob + (v - range.start) / span * (size.width - 2 * knob)
            drawRoundRect(p.soft, Offset(knob, y - track / 2), Size(size.width - 2 * knob, track), CornerRadius(track))
            val from = xOf(resetTo.coerceIn(range))
            val to = xOf(value)
            drawRoundRect(p.accentBg, Offset(minOf(from, to), y - track / 2), Size(abs(to - from), track), CornerRadius(track))
            if (resetTo > range.start) drawCircle(p.muted, 2.dp.toPx(), Offset(from, y))
            drawCircle(p.page, knob, Offset(to, y))
            drawCircle(p.accentBg, knob - 2.dp.toPx(), Offset(to, y))
        }
    }
}

fun fmt(v: Float): String {
    val r = (v * 100).roundToInt() / 100f
    return when {
        abs(r) < 0.005f -> "0"
        r == r.roundToInt().toFloat() -> (if (r > 0) "+" else "") + r.roundToInt()
        else -> (if (r > 0) "+" else "") + "%.2f".format(r).trimEnd('0').trimEnd('.')
    }
}

/** A section heading in sheets and lists. */
@Composable
fun Heading(text: String, modifier: Modifier = Modifier) {
    Text(text, style = MaterialTheme.typography.titleSmall, color = sedge.muted, modifier = modifier.padding(horizontal = 20.dp, vertical = 10.dp))
}

/** A row in a settings list. */
@Composable
fun Row2(title: String, detail: String? = null, @DrawableRes icon: Int? = null, onClick: (() -> Unit)? = null, end: @Composable (() -> Unit)? = null) {
    Row(
        Modifier
            .fillMaxWidth()
            .then(if (onClick != null) Modifier.clickable(role = Role.Button, onClick = onClick) else Modifier)
            .padding(horizontal = 20.dp, vertical = 12.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        if (icon != null) {
            Ico(icon, null, tint = sedge.muted)
            Spacer(Modifier.width(16.dp))
        }
        Column(Modifier.weight(1f)) {
            Text(title, style = MaterialTheme.typography.bodyLarge)
            if (detail != null) Text(detail, style = MaterialTheme.typography.bodySmall, color = sedge.muted)
        }
        end?.invoke()
    }
}

/** A calm notice with an optional action, for limited access and other hints. */
@Composable
fun Notice(text: String, action: String? = null, modifier: Modifier = Modifier, onAction: () -> Unit = {}) {
    val p = sedge
    Row(
        modifier.fillMaxWidth().padding(horizontal = 12.dp, vertical = 6.dp).clip(RoundedCornerShape(14.dp)).background(p.tint).padding(start = 16.dp, end = 6.dp, top = 6.dp, bottom = 6.dp),
        verticalAlignment = Alignment.CenterVertically,
    ) {
        Text(text, style = MaterialTheme.typography.bodySmall, modifier = Modifier.weight(1f).padding(vertical = 6.dp))
        if (action != null) {
            androidx.compose.material3.TextButton(onClick = onAction, contentPadding = PaddingValues(horizontal = 12.dp)) { Text(action, color = p.accent) }
        }
    }
}

/** Marks a press with a click for screen readers and runs `action`. */
fun Modifier.pressable(label: String, action: () -> Unit) = semantics { role = Role.Button; onClick(label) { action(); true } }
