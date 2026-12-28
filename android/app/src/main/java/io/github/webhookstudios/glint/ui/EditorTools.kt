package io.github.webhookstudios.glint.ui

import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.ui.unit.Density
import androidx.compose.ui.platform.LocalDensity
import android.graphics.Bitmap
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.Image
import androidx.compose.foundation.gestures.detectDragGestures
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxScope
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.heightIn
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.BlendMode
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.CompositingStrategy
import androidx.compose.ui.graphics.Path
import androidx.compose.ui.graphics.PathEffect
import androidx.compose.ui.graphics.StrokeCap
import androidx.compose.ui.graphics.StrokeJoin
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.graphics.drawscope.DrawScope
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.drawscope.rotate
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.unit.dp
import io.github.webhookstudios.glint.R
import io.github.webhookstudios.glint.core.Glint
import kotlinx.serialization.json.JsonArray
import kotlinx.serialization.json.JsonElement
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.booleanOrNull
import kotlinx.serialization.json.buildJsonObject
import kotlinx.serialization.json.floatOrNull
import kotlinx.serialization.json.jsonArray
import kotlinx.serialization.json.jsonObject
import kotlinx.serialization.json.jsonPrimitive
import kotlinx.serialization.json.put
import kotlin.math.roundToInt
import kotlin.math.abs
import kotlin.math.max

// ---- reading and changing the nested parts of an edit --------------------------------------------

internal fun JsonObject.objects(k: String): List<JsonObject> = (this[k] as? JsonArray)?.mapNotNull { it as? JsonObject } ?: emptyList()
internal fun JsonObject.put(k: String, v: JsonElement): JsonObject = JsonObject(toMutableMap().apply { put(k, v) })
internal fun JsonObject.putList(k: String, v: List<JsonElement>): JsonObject = put(k, JsonArray(v))
internal fun JsonObject.f(k: String, d: Float = 0f): Float = (this[k] as? JsonPrimitive)?.floatOrNull ?: d
internal fun JsonObject.b(k: String): Boolean = (this[k] as? JsonPrimitive)?.booleanOrNull ?: false
internal fun JsonObject.p(k: String): Offset = (this[k] as? JsonArray)?.let { a ->
    Offset(a.getOrNull(0)?.jsonPrimitive?.floatOrNull ?: 0f, a.getOrNull(1)?.jsonPrimitive?.floatOrNull ?: 0f)
} ?: Offset.Zero
internal fun pair(x: Float, y: Float) = JsonArray(listOf(JsonPrimitive(x), JsonPrimitive(y)))
internal fun pair(o: Offset) = pair(o.x, o.y)
private fun num(v: Float) = JsonPrimitive(v)
private fun Offset.clamp01() = Offset(x.coerceIn(0f, 1f), y.coerceIn(0f, 1f))

/**
 * The finished picture, fitted to the space, with room on top for what a tool draws. `content`
 * gets the picture's size on screen; positions inside it are fractions of that size.
 */
@Composable
internal fun PictureFrame(bitmap: Bitmap, description: String, zoom: Float = 1f, content: @Composable BoxScope.() -> Unit) {
    BoxWithConstraints(Modifier.fillMaxSize().padding(12.dp), contentAlignment = Alignment.Center) {
        val ratio = bitmap.width.toFloat() / bitmap.height
        Box(Modifier.aspectRatio(ratio, matchHeightConstraintsFirst = maxWidth / maxHeight > ratio)) {
            Image(bitmap.asImageBitmap(), contentDescription = description, contentScale = ContentScale.FillBounds, modifier = Modifier.fillMaxSize())
            // The marks and touch areas are drawn inside the zoom, so they shrink by it: handles,
            // lines and finger-sized touch areas stay the same size on screen at any zoom.
            val d = LocalDensity.current
            CompositionLocalProvider(LocalDensity provides Density(d.density / zoom, d.fontScale)) { content() }
        }
    }
}

private fun DrawScope.long() = max(size.width, size.height)
private fun DrawScope.at(o: Offset) = Offset(o.x * size.width, o.y * size.height)

/** Dark outline then light line, so marks show on any photo. */
private fun DrawScope.ring(c: Offset, r: Float, color: Color, width: Float, dashed: Boolean = false) {
    val dash = if (dashed) PathEffect.dashPathEffect(floatArrayOf(10f, 8f)) else null
    drawCircle(Color.Black.copy(alpha = 0.45f), r, c, style = Stroke(width + 2.5f, pathEffect = dash))
    drawCircle(color, r, c, style = Stroke(width, pathEffect = dash))
}

private fun DrawScope.handle(c: Offset, color: Color, on: Boolean) {
    drawCircle(Color.Black.copy(alpha = 0.45f), (if (on) 11 else 9).dp.toPx(), c)
    drawCircle(color, (if (on) 9 else 7).dp.toPx(), c)
}

// ---- spot removal -----------------------------------------------------------------------------------

/** The size and kind new spots get, and which spot is chosen. Kept by the editor. */
internal class HealState {
    var chosen by mutableStateOf(-1)
    var radius by mutableStateOf(0.025f)
    var heal by mutableStateOf(true)
}

/** Circles over the picture for each spot: tap to fix a spot, drag a circle to move it or its source. */
@Composable
internal fun SpotOverlay(state: HealState, edit: JsonObject, aspect: Float, onBegin: () -> Unit, onEnd: () -> Unit, set: (JsonObject) -> Unit) {
    val p = sedge
    val current by rememberUpdatedState(edit)
    val change by rememberUpdatedState(set)
    val spots = edit.objects("spots")
    var grab by remember { mutableStateOf<Pair<Int, Boolean>?>(null) } // spot, is it the source
    Canvas(
        Modifier.fillMaxSize()
            .semantics {
                contentDescription = "Spot removal. Tap a blemish to fix it."
                stateDescription = if (spots.isEmpty()) "No spots" else "${spots.size} spot${if (spots.size == 1) "" else "s"}"
            }
            .pointerInput(aspect) {
                fun near(at: Offset): Pair<Int, Boolean>? {
                    val list = current.objects("spots")
                    val long = max(size.width, size.height).toFloat()
                    var best: Pair<Int, Boolean>? = null
                    var bestD = Float.MAX_VALUE
                    list.forEachIndexed { i, sp ->
                        val r = sp.f("radius", 0.03f) * long + 14.dp.toPx()
                        for (src in listOf(false, true)) {
                            val c = sp.p(if (src) "from" else "at").let { Offset(it.x * size.width, it.y * size.height) }
                            val d = (c - at).getDistance()
                            if (d < r && d < bestD) { best = i to src; bestD = d }
                        }
                    }
                    return best
                }
                detectTapGestures { tap ->
                    val hit = near(tap)
                    if (hit != null) {
                        state.chosen = hit.first
                        return@detectTapGestures
                    }
                    val at = Offset(tap.x / size.width, tap.y / size.height)
                    val spot = runCatching {
                        Glint.call("spot", buildJsonObject { put("at", pair(at)); put("radius", state.radius); put("aspect", aspect) }) as JsonObject
                    }.getOrNull() ?: return@detectTapGestures
                    val made = spot.put("heal", JsonPrimitive(state.heal))
                    onBegin()
                    val list = current.objects("spots") + made
                    change(current.putList("spots", list))
                    onEnd()
                    state.chosen = list.lastIndex
                }
            }
            .pointerInput(aspect) {
                detectDragGestures(
                    onDragStart = { start ->
                        val list = current.objects("spots")
                        val long = max(size.width, size.height).toFloat()
                        var best: Pair<Int, Boolean>? = null
                        var bestD = Float.MAX_VALUE
                        list.forEachIndexed { i, sp ->
                            val r = sp.f("radius", 0.03f) * long + 14.dp.toPx()
                            for (src in listOf(false, true)) {
                                val c = sp.p(if (src) "from" else "at").let { Offset(it.x * size.width, it.y * size.height) }
                                val d = (c - start).getDistance()
                                if (d < r && d < bestD) { best = i to src; bestD = d }
                            }
                        }
                        grab = best
                        best?.let { state.chosen = it.first; onBegin() }
                    },
                    onDragEnd = { if (grab != null) onEnd(); grab = null },
                    onDragCancel = { if (grab != null) onEnd(); grab = null },
                ) { ch, d ->
                    val (i, src) = grab ?: return@detectDragGestures
                    ch.consume()
                    val list = current.objects("spots").toMutableList()
                    val sp = list.getOrNull(i) ?: return@detectDragGestures
                    val k = if (src) "from" else "at"
                    val moved = (sp.p(k) + Offset(d.x / size.width, d.y / size.height)).clamp01()
                    list[i] = sp.put(k, pair(moved))
                    change(current.putList("spots", list))
                }
            },
    ) {
        spots.forEachIndexed { i, sp ->
            val on = i == state.chosen
            val r = sp.f("radius", 0.03f) * long()
            val a = at(sp.p("at"))
            val b = at(sp.p("from"))
            val color = if (on) p.accentBg else Color.White
            drawLine(Color.White.copy(alpha = if (on) 0.8f else 0.4f), a, b, 1.5.dp.toPx(), pathEffect = PathEffect.dashPathEffect(floatArrayOf(8f, 8f)))
            ring(a, r, color, (if (on) 2.5 else 1.5).dp.toPx())
            ring(b, r, color, (if (on) 2.dp else 1.2.dp).toPx(), dashed = true)
        }
    }
}

@Composable
internal fun HealPanel(state: HealState, edit: JsonObject, onBegin: () -> Unit, onEnd: () -> Unit, set: (JsonObject) -> Unit) {
    val p = sedge
    val spots = edit.objects("spots")
    val chosen = spots.getOrNull(state.chosen)
    fun changeChosen(f: (JsonObject) -> JsonObject) {
        val i = state.chosen
        if (i !in spots.indices) return
        set(edit.putList("spots", spots.toMutableList().also { it[i] = f(it[i]) }))
    }
    Row(Modifier.fillMaxWidth().horizontalScroll(rememberScrollState()).padding(start = 12.dp, end = 12.dp, top = 10.dp), horizontalArrangement = Arrangement.spacedBy(8.dp), verticalAlignment = Alignment.CenterVertically) {
        val heal = chosen?.b("heal") ?: state.heal
        Choice("Heal", on = heal) { state.heal = true; if (chosen != null) { onBegin(); changeChosen { it.put("heal", JsonPrimitive(true)) }; onEnd() } }
        Choice("Clone", on = !heal) { state.heal = false; if (chosen != null) { onBegin(); changeChosen { it.put("heal", JsonPrimitive(false)) }; onEnd() } }
        Pill("Remove spot", icon = R.drawable.ph_trash, enabled = chosen != null) {
            onBegin()
            set(edit.putList("spots", spots.filterIndexed { i, _ -> i != state.chosen }))
            onEnd()
            state.chosen = -1
        }
        Pill("Clear all", icon = R.drawable.ph_broom, enabled = spots.isNotEmpty()) {
            onBegin(); set(edit.putList("spots", emptyList())); onEnd(); state.chosen = -1
        }
    }
    Column(Modifier.fillMaxSize().verticalScroll(rememberScrollState()).padding(bottom = 8.dp)) {
        val r = chosen?.f("radius", state.radius) ?: state.radius
        EditSlider("Size", r * 100f, 0.2f..12f, resetTo = 2.5f, step = 0.1f, shown = { "%.1f %%".format(it) }, onStart = onBegin, onEnd = onEnd) { v ->
            state.radius = v / 100f
            changeChosen { it.put("radius", num(v / 100f)) }
        }
        if (chosen != null) {
            EditSlider("Softness", chosen.f("feather", 0.5f) * 100f, 0f..100f, resetTo = 50f, shown = { "${it.roundToInt()}" }, onStart = onBegin, onEnd = onEnd) { v -> changeChosen { it.put("feather", num(v / 100f)) } }
            EditSlider("Strength", chosen.f("opacity", 1f) * 100f, 0f..100f, resetTo = 100f, shown = { "${it.roundToInt()} %" }, onStart = onBegin, onEnd = onEnd) { v -> changeChosen { it.put("opacity", num(v / 100f)) } }
        }
        Text(
            if (spots.isEmpty()) "Tap a blemish, speck of dust or stray hair to fix it. Glint picks a clean patch nearby to cover it. Pinch with two fingers to zoom in on small spots."
            else "Tap a circle to choose it. Drag the solid circle to move the fix, or the dashed one to pick where the clean patch comes from. Heal blends in; Clone copies exactly. Pinch to zoom; drag with two fingers to move around.",
            style = MaterialTheme.typography.bodySmall, color = p.muted, modifier = Modifier.padding(horizontal = 20.dp, vertical = 8.dp),
        )
    }
}

// ---- brush and gradient masks ----------------------------------------------------------------------

internal class MaskState {
    var chosen by mutableStateOf(-1)
    var size by mutableStateOf(0.05f)
    var feather by mutableStateOf(0.6f)
    var erase by mutableStateOf(false)
}

internal val MASK_KEYS = listOf("exposure", "contrast", "highlights", "shadows", "whites", "blacks", "temp", "tint", "vibrance", "saturation")

private fun JsonObject.kind(): String = (this["shape"] as? JsonObject)?.keys?.firstOrNull() ?: ""
private fun JsonObject.shape(): JsonObject = ((this["shape"] as? JsonObject)?.values?.firstOrNull() as? JsonObject) ?: JsonObject(emptyMap())
private fun JsonObject.withShape(body: JsonObject): JsonObject = put("shape", JsonObject(mapOf(kind() to body)))
private fun JsonObject.adj(): JsonObject = (this["adj"] as? JsonObject) ?: JsonObject(emptyMap())

private fun kindName(k: String) = when (k) {
    "Brush" -> "Brush"
    "Linear" -> "Line"
    "Radial" -> "Circle"
    "Sky" -> "Sky"
    "Subject" -> "Subject"
    "Luminance" -> "Brightness"
    "Color" -> "Color"
    else -> "Mask"
}

private fun newLocal(kind: String, n: Int): JsonObject {
    val shape = when (kind) {
        "Brush" -> buildJsonObject { put("strokes", JsonArray(emptyList())) }
        "Linear" -> buildJsonObject { put("a", pair(0.5f, 0.15f)); put("b", pair(0.5f, 0.5f)) }
        else -> buildJsonObject { put("c", pair(0.5f, 0.5f)); put("r", pair(0.25f, 0.25f)); put("angle", 0f); put("feather", 0.6f) }
    }
    return buildJsonObject {
        put("name", "${kindName(kind)} $n")
        put("shape", JsonObject(mapOf(kind to shape)))
        put("adj", JsonObject(MASK_KEYS.associateWith { JsonPrimitive(0f) }))
        put("invert", false)
        put("on", true)
    }
}

/** The chosen mask's handles over the picture: paint with a brush, or drag a gradient's handles. */
@Composable
internal fun MaskOverlay(state: MaskState, edit: JsonObject, onBegin: () -> Unit, onEnd: () -> Unit, set: (JsonObject) -> Unit) {
    val p = sedge
    val current by rememberUpdatedState(edit)
    val change by rememberUpdatedState(set)
    val locals = edit.objects("locals")
    val chosen = locals.getOrNull(state.chosen)
    val kind = chosen?.kind() ?: ""
    var grab by remember { mutableStateOf("") }
    var cursor by remember { mutableStateOf<Offset?>(null) }

    fun update(f: (JsonObject) -> JsonObject) {
        val list = current.objects("locals").toMutableList()
        val i = state.chosen
        if (i !in list.indices) return
        list[i] = f(list[i])
        change(current.putList("locals", list))
    }

    Canvas(
        Modifier.fillMaxSize()
            .graphicsLayer { compositingStrategy = CompositingStrategy.Offscreen }
            .semantics {
                contentDescription = when (kind) {
                    "Brush" -> if (state.erase) "Brush mask. Drag to rub out paint." else "Brush mask. Drag to paint where the change goes."
                    "Linear" -> "Line gradient. Drag the solid handle where the change is full and the hollow one where it fades out."
                    "Radial" -> "Circle gradient. Drag the middle to move it, or the side handles to resize it."
                    else -> "The photo"
                }
            }
            .pointerInput(state.chosen, kind) {
                if (chosen == null) return@pointerInput
                val long = max(size.width, size.height).toFloat()
                fun frac(o: Offset) = Offset(o.x / size.width, o.y / size.height)
                detectDragGestures(
                    onDragStart = { start ->
                        val sh = current.objects("locals").getOrNull(state.chosen)?.shape() ?: return@detectDragGestures
                        val f = frac(start)
                        onBegin()
                        when (kind) {
                            "Brush" -> {
                                grab = "paint"
                                cursor = start
                                val stroke = buildJsonObject {
                                    put("pts", JsonArray(listOf(pair(f))))
                                    put("size", state.size); put("feather", state.feather); put("flow", 1f); put("erase", state.erase)
                                }
                                update { l -> l.withShape(sh.putList("strokes", (sh["strokes"] as? JsonArray ?: JsonArray(emptyList())) + stroke)) }
                            }
                            "Linear" -> {
                                val a = sh.p("a"); val b = sh.p("b")
                                val da = (Offset(a.x * size.width, a.y * size.height) - start).getDistance()
                                val db = (Offset(b.x * size.width, b.y * size.height) - start).getDistance()
                                grab = when {
                                    da < 36.dp.toPx() && da <= db -> "a"
                                    db < 36.dp.toPx() -> "b"
                                    else -> "both"
                                }
                            }
                            "Radial" -> {
                                val c = sh.p("c"); val r = sh.p("r")
                                val cc = Offset(c.x * size.width, c.y * size.height)
                                val ang = Math.toRadians(sh.f("angle").toDouble())
                                val rx = Offset((kotlin.math.cos(ang) * r.x * long).toFloat(), (kotlin.math.sin(ang) * r.x * long).toFloat())
                                val ry = Offset((kotlin.math.sin(ang) * r.y * long).toFloat(), (-kotlin.math.cos(ang) * r.y * long).toFloat())
                                grab = when {
                                    (cc + rx - start).getDistance() < 36.dp.toPx() -> "rx"
                                    (cc + ry - start).getDistance() < 36.dp.toPx() -> "ry"
                                    else -> "c"
                                }
                            }
                        }
                    },
                    onDragEnd = { grab = ""; cursor = null; onEnd() },
                    onDragCancel = { grab = ""; cursor = null; onEnd() },
                ) { ch, d ->
                    ch.consume()
                    val sh = current.objects("locals").getOrNull(state.chosen)?.shape() ?: return@detectDragGestures
                    val step = Offset(d.x / size.width, d.y / size.height)
                    when (grab) {
                        "paint" -> {
                            val pos = (cursor ?: ch.position) + d
                            cursor = pos
                            val f = frac(pos).clamp01()
                            val strokes = (sh["strokes"] as? JsonArray)?.toMutableList() ?: return@detectDragGestures
                            val last = strokes.lastOrNull() as? JsonObject ?: return@detectDragGestures
                            val pts = last["pts"] as? JsonArray ?: JsonArray(emptyList())
                            val prev = (pts.lastOrNull() as? JsonArray)?.takeIf { it.size >= 2 }?.let { Offset((it[0] as? JsonPrimitive)?.floatOrNull ?: 0f, (it[1] as? JsonPrimitive)?.floatOrNull ?: 0f) }
                            // Keep a point every few pixels: enough for a smooth line, not so many it slows drawing.
                            if (prev != null && (Offset((f.x - prev.x) * size.width, (f.y - prev.y) * size.height)).getDistance() < 3.dp.toPx()) return@detectDragGestures
                            strokes[strokes.lastIndex] = last.putList("pts", pts + listOf(pair(f)))
                            update { l -> l.withShape(sh.putList("strokes", strokes)) }
                        }
                        "a", "b" -> update { l -> l.withShape(sh.put(grab, pair((sh.p(grab) + step).clamp01()))) }
                        "both" -> update { l -> l.withShape(sh.put("a", pair(sh.p("a") + step)).put("b", pair(sh.p("b") + step))) }
                        "c" -> update { l -> l.withShape(sh.put("c", pair((sh.p("c") + step).clamp01()))) }
                        "rx", "ry" -> {
                            val c = sh.p("c")
                            val pos = (ch.position - Offset(c.x * size.width, c.y * size.height)).getDistance() / long
                            val r = sh.p("r")
                            val next = if (grab == "rx") Offset(pos.coerceIn(0.02f, 1.5f), r.y) else Offset(r.x, pos.coerceIn(0.02f, 1.5f))
                            update { l -> l.withShape(sh.put("r", pair(next))) }
                        }
                    }
                }
            },
    ) {
        if (chosen == null) return@Canvas
        val sh = chosen.shape()
        val accent = p.accentBg
        when (kind) {
            "Brush" -> {
                // Where the brush has painted, as a see-through tint; rubbed-out parts are cut away.
                val tint = Color(0xFFE0453A).copy(alpha = 0.35f)
                for (st in (sh["strokes"] as? JsonArray).orEmpty().mapNotNull { it as? JsonObject }) {
                    val pts = (st["pts"] as? JsonArray)?.mapNotNull { (it as? JsonArray)?.takeIf { a -> a.size >= 2 }?.let { a -> at(Offset((a[0] as? JsonPrimitive)?.floatOrNull ?: 0f, (a[1] as? JsonPrimitive)?.floatOrNull ?: 0f)) } } ?: continue
                    if (pts.isEmpty()) continue
                    val w = st.f("size", 0.05f) * long() * 2
                    val erase = st.b("erase")
                    val path = Path().apply { moveTo(pts[0].x, pts[0].y); pts.drop(1).forEach { lineTo(it.x, it.y) }; if (pts.size == 1) lineTo(pts[0].x + 0.1f, pts[0].y) }
                    drawPath(path, if (erase) Color.Black else tint, style = Stroke(w, cap = StrokeCap.Round, join = StrokeJoin.Round), blendMode = if (erase) BlendMode.Clear else BlendMode.Src)
                }
                cursor?.let { ring(it, state.size * long(), Color.White, 1.5.dp.toPx()) }
            }
            "Linear" -> {
                val a = at(sh.p("a")); val b = at(sh.p("b"))
                val dir = (b - a).let { v -> val l = v.getDistance().coerceAtLeast(1f); Offset(-v.y / l, v.x / l) } * long()
                for ((c, dashed) in listOf(a to false, b to true)) {
                    val e = PathEffect.dashPathEffect(floatArrayOf(12f, 10f)).takeIf { dashed }
                    drawLine(Color.Black.copy(alpha = 0.45f), c - dir, c + dir, 3.5.dp.toPx(), pathEffect = e)
                    drawLine(Color.White, c - dir, c + dir, 1.5.dp.toPx(), pathEffect = e)
                }
                drawLine(Color.White.copy(alpha = 0.7f), a, b, 1.dp.toPx())
                handle(a, accent, grab == "a")
                drawCircle(Color.Black.copy(alpha = 0.45f), 9.dp.toPx(), b)
                drawCircle(Color.White, 7.dp.toPx(), b, style = Stroke(2.5.dp.toPx()))
            }
            "Radial" -> {
                val c = at(sh.p("c")); val r = sh.p("r"); val f = sh.f("feather", 0.6f)
                val rx = r.x * long(); val ry = r.y * long()
                rotate(sh.f("angle"), c) {
                    for ((k, dashed) in listOf(1f to false, (1f - f).coerceAtLeast(0.02f) to true)) {
                        val e = PathEffect.dashPathEffect(floatArrayOf(12f, 10f)).takeIf { dashed }
                        drawOval(Color.Black.copy(alpha = 0.45f), Offset(c.x - rx * k, c.y - ry * k), Size(2 * rx * k, 2 * ry * k), style = Stroke(3.5.dp.toPx(), pathEffect = e))
                        drawOval(Color.White, Offset(c.x - rx * k, c.y - ry * k), Size(2 * rx * k, 2 * ry * k), style = Stroke(1.5.dp.toPx(), pathEffect = e))
                    }
                    handle(Offset(c.x + rx, c.y), Color.White, grab == "rx")
                    handle(Offset(c.x, c.y - ry), Color.White, grab == "ry")
                }
                handle(c, accent, grab == "c")
            }
        }
    }
}

@Composable
internal fun MasksPanel(state: MaskState, edit: JsonObject, onBegin: () -> Unit, onEnd: () -> Unit, set: (JsonObject) -> Unit) {
    val p = sedge
    val locals = edit.objects("locals")
    val chosen = locals.getOrNull(state.chosen)
    fun update(f: (JsonObject) -> JsonObject) {
        val i = state.chosen
        if (i !in locals.indices) return
        set(edit.putList("locals", locals.toMutableList().also { it[i] = f(it[i]) }))
    }
    fun add(kind: String) {
        val n = locals.count { it.kind() == kind } + 1
        onBegin()
        set(edit.putList("locals", locals + newLocal(kind, n)))
        onEnd()
        state.chosen = locals.size
        state.erase = false
    }
    Row(Modifier.fillMaxWidth().horizontalScroll(rememberScrollState()).padding(start = 12.dp, end = 12.dp, top = 10.dp), horizontalArrangement = Arrangement.spacedBy(8.dp), verticalAlignment = Alignment.CenterVertically) {
        locals.forEachIndexed { i, l ->
            val name = (l["name"] as? JsonPrimitive)?.content?.takeIf { it.isNotBlank() } ?: kindName(l.kind())
            Choice(name, on = i == state.chosen) { state.chosen = if (i == state.chosen) -1 else i }
        }
        Pill("Brush", icon = R.drawable.ph_paint_brush) { add("Brush") }
        Pill("Line", icon = R.drawable.ph_gradient) { add("Linear") }
        Pill("Circle", icon = R.drawable.ph_circle_dashed) { add("Radial") }
    }
    Column(Modifier.fillMaxSize().verticalScroll(rememberScrollState()).padding(bottom = 8.dp)) {
        if (chosen == null) {
            Text(
                if (locals.isEmpty()) "Change part of the photo. A brush paints the change on with your finger; a line fades it across the photo (great for skies); a circle brightens or darkens a spot, such as a face."
                else "Choose a mask above to change it, or add another.",
                style = MaterialTheme.typography.bodyMedium, color = p.muted, modifier = Modifier.padding(horizontal = 20.dp, vertical = 12.dp),
            )
            return@Column
        }
        val kind = chosen.kind()
        Row(Modifier.fillMaxWidth().horizontalScroll(rememberScrollState()).padding(horizontal = 12.dp, vertical = 6.dp), horizontalArrangement = Arrangement.spacedBy(8.dp), verticalAlignment = Alignment.CenterVertically) {
            if (kind == "Brush") {
                Choice("Paint", on = !state.erase) { state.erase = false }
                Choice("Erase", on = state.erase) { state.erase = true }
            }
            Choice("Invert", on = chosen.b("invert")) { onBegin(); update { it.put("invert", JsonPrimitive(!it.b("invert"))) }; onEnd() }
            Pill(if (chosen.b("on")) "Hide" else "Show", icon = if (chosen.b("on")) R.drawable.ph_eye_slash else R.drawable.ph_eye) {
                onBegin(); update { it.put("on", JsonPrimitive(!it.b("on"))) }; onEnd()
            }
            Pill("Delete", icon = R.drawable.ph_trash) {
                onBegin(); set(edit.putList("locals", locals.filterIndexed { i, _ -> i != state.chosen })); onEnd(); state.chosen = -1
            }
        }
        if (kind == "Brush") {
            EditSlider("Brush size", state.size * 100f, 1f..30f, resetTo = 5f, shown = { "${it.roundToInt()} %" }) { state.size = it / 100f }
            EditSlider("Brush softness", state.feather * 100f, 0f..100f, resetTo = 60f, shown = { "${it.roundToInt()}" }) { state.feather = it / 100f }
        }
        if (kind == "Radial") {
            val sh = chosen.shape()
            EditSlider("Softness", sh.f("feather", 0.6f) * 100f, 0f..100f, resetTo = 60f, shown = { "${it.roundToInt()}" }, onStart = onBegin, onEnd = onEnd) { v -> update { it.withShape(it.shape().put("feather", num(v / 100f))) } }
            EditSlider("Turn", sh.f("angle"), -90f..90f, shown = { "${fmt(it)}°" }, onStart = onBegin, onEnd = onEnd) { v -> update { it.withShape(it.shape().put("angle", num(v))) } }
        }
        val adj = chosen.adj()
        for (k in MASK_KEYS) {
            val spec = SPECS.getValue(k)
            EditSlider(spec.label, adj.f(k), spec.range, step = spec.step, shown = if (k == "exposure") { v -> fmt(v) + " EV" } else { v -> fmt(v) }, onStart = onBegin, onEnd = onEnd) { v ->
                update { it.put("adj", it.adj().put(k, num(v))) }
            }
        }
    }
}

// ---- tone curve ------------------------------------------------------------------------------------

private val CHANNELS = listOf("All" to Color.Unspecified, "Red" to Color(0xFFE0453A), "Green" to Color(0xFF4FAE4A), "Blue" to Color(0xFF3F78D8))

private fun JsonObject.curve(i: Int): List<Offset> =
    ((this["curves"] as? JsonArray)?.getOrNull(i) as? JsonArray)?.mapNotNull { it as? JsonArray }?.map { a ->
        Offset(a.getOrNull(0)?.jsonPrimitive?.floatOrNull ?: 0f, a.getOrNull(1)?.jsonPrimitive?.floatOrNull ?: 0f)
    } ?: emptyList()

private fun JsonObject.withCurve(i: Int, pts: List<Offset>): JsonObject {
    val all = (0 until 4).map { c -> if (c == i) pts.sortedBy { it.x } else curve(c) }
    return putList("curves", all.map { c -> JsonArray(c.map { pair(it) }) })
}

/** Drag points on the curve to shape brightness (or one color): up brightens, down darkens. */
@Composable
internal fun ColumnScope.CurvePanel(edit: JsonObject, onBegin: () -> Unit, onEnd: () -> Unit, set: (JsonObject) -> Unit) {
    val p = sedge
    var channel by remember { mutableStateOf(0) }
    val current by rememberUpdatedState(edit)
    val change by rememberUpdatedState(set)
    val pts = edit.curve(channel)
    val anyCurve = (0 until 4).any { edit.curve(it).isNotEmpty() }
    var grab by remember { mutableStateOf(-1) }
    // The curve's shape comes from the engine, so what's drawn is exactly what the photo gets.
    val line = remember(pts) {
        runCatching { (Glint.call("curve", buildJsonObject { put("points", JsonArray(pts.map { pair(it) })) }) as JsonArray).map { it.jsonPrimitive.floatOrNull ?: 0f } }.getOrElse { emptyList() }
    }
    Row(Modifier.fillMaxWidth().horizontalScroll(rememberScrollState()).padding(start = 12.dp, end = 12.dp, top = 8.dp), horizontalArrangement = Arrangement.spacedBy(8.dp), verticalAlignment = Alignment.CenterVertically) {
        CHANNELS.forEachIndexed { i, (name, _) -> Choice(name, on = channel == i) { channel = i } }
        Pill("Reset", icon = R.drawable.ph_arrow_counter_clockwise, enabled = anyCurve) {
            onBegin(); set(edit.putList("curves", List(4) { JsonArray(emptyList()) })); onEnd()
        }
    }
    val color = CHANNELS[channel].second.takeIf { it != Color.Unspecified } ?: p.ink
    Box(Modifier.fillMaxWidth().weight(1f).heightIn(min = 140.dp).padding(horizontal = 24.dp, vertical = 10.dp)) {
        Canvas(
            Modifier.fillMaxSize()
                .semantics {
                    contentDescription = "Tone curve for ${CHANNELS[channel].first.lowercase()}. Tap to add a point, drag a point to move it, double-tap a point to remove it."
                    stateDescription = if (pts.isEmpty()) "Straight" else "${pts.size} point${if (pts.size == 1) "" else "s"}"
                }
                .pointerInput(channel) {
                    fun toCurve(o: Offset) = Offset((o.x / size.width).coerceIn(0f, 1f), (1f - o.y / size.height).coerceIn(0f, 1f))
                    fun nearest(o: Offset): Int {
                        val list = current.curve(channel)
                        val i = list.indices.minByOrNull { (Offset(list[it].x * size.width, (1 - list[it].y) * size.height) - o).getDistance() } ?: return -1
                        return if ((Offset(list[i].x * size.width, (1 - list[i].y) * size.height) - o).getDistance() < 28.dp.toPx()) i else -1
                    }
                    detectTapGestures(
                        onDoubleTap = { o ->
                            val i = nearest(o)
                            if (i >= 0) { onBegin(); change(current.withCurve(channel, current.curve(channel).filterIndexed { k, _ -> k != i })); onEnd() }
                        },
                        onTap = { o ->
                            if (nearest(o) >= 0) return@detectTapGestures
                            onBegin(); change(current.withCurve(channel, current.curve(channel) + toCurve(o))); onEnd()
                        },
                    )
                }
                .pointerInput(channel) {
                    fun toCurve(o: Offset) = Offset((o.x / size.width).coerceIn(0f, 1f), (1f - o.y / size.height).coerceIn(0f, 1f))
                    detectDragGestures(
                        onDragStart = { o ->
                            val list = current.curve(channel)
                            val i = list.indices.minByOrNull { (Offset(list[it].x * size.width, (1 - list[it].y) * size.height) - o).getDistance() }
                            onBegin()
                            if (i != null && (Offset(list[i].x * size.width, (1 - list[i].y) * size.height) - o).getDistance() < 28.dp.toPx()) {
                                grab = i
                            } else {
                                // Dragging where there's no point makes one there.
                                val next = (list + toCurve(o)).sortedBy { it.x }
                                change(current.withCurve(channel, next))
                                grab = next.indexOf(toCurve(o))
                            }
                        },
                        onDragEnd = { grab = -1; onEnd() },
                        onDragCancel = { grab = -1; onEnd() },
                    ) { ch, _ ->
                        ch.consume()
                        val list = current.curve(channel).sortedBy { it.x }.toMutableList()
                        val i = grab
                        if (i !in list.indices) return@detectDragGestures
                        val lo = if (i > 0) list[i - 1].x + 0.01f else 0f
                        val hi = if (i < list.lastIndex) list[i + 1].x - 0.01f else 1f
                        val o = toCurve(ch.position)
                        list[i] = Offset(if (hi > lo) o.x.coerceIn(lo, hi) else list[i].x, o.y)
                        change(current.withCurve(channel, list))
                    }
                },
        ) {
            val grid = p.muted.copy(alpha = 0.35f)
            for (k in 1..3) {
                drawLine(grid, Offset(size.width * k / 4, 0f), Offset(size.width * k / 4, size.height), 1f)
                drawLine(grid, Offset(0f, size.height * k / 4), Offset(size.width, size.height * k / 4), 1f)
            }
            drawRect(grid, style = Stroke(1.dp.toPx()))
            drawLine(grid, Offset(0f, size.height), Offset(size.width, 0f), 1f, pathEffect = PathEffect.dashPathEffect(floatArrayOf(6f, 6f)))
            if (line.size > 1) {
                val path = Path()
                line.forEachIndexed { i, v ->
                    val x = size.width * i / (line.size - 1)
                    val y = size.height * (1 - v.coerceIn(0f, 1f))
                    if (i == 0) path.moveTo(x, y) else path.lineTo(x, y)
                }
                drawPath(path, color, style = Stroke(2.dp.toPx()))
            }
            pts.forEachIndexed { i, o ->
                val c = Offset(o.x * size.width, (1 - o.y) * size.height)
                drawCircle(p.bar, (if (i == grab) 9 else 7).dp.toPx(), c)
                drawCircle(color, (if (i == grab) 9 else 7).dp.toPx(), c, style = Stroke(2.dp.toPx()))
            }
        }
    }
}

