package io.github.webhookstudios.glint.ui

import androidx.compose.ui.input.pointer.positionChange
import androidx.compose.foundation.gestures.calculatePan
import androidx.compose.foundation.gestures.calculateZoom
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.foundation.gestures.awaitEachGesture
import android.graphics.Bitmap
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.waitForUpOrCancellation
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableIntStateOf
import androidx.compose.runtime.mutableStateListOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.draw.clipToBounds
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.graphics.drawscope.drawIntoCanvas
import androidx.compose.ui.graphics.nativeCanvas
import androidx.compose.ui.graphics.toArgb
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.role
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import io.github.webhookstudios.glint.R
import io.github.webhookstudios.glint.core.Collage
import io.github.webhookstudios.glint.core.Edits
import io.github.webhookstudios.glint.core.Framing
import io.github.webhookstudios.glint.core.Glint
import io.github.webhookstudios.glint.core.Layout
import io.github.webhookstudios.glint.core.Photo
import io.github.webhookstudios.glint.core.Picture
import io.github.webhookstudios.glint.core.Saves
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext
import kotlinx.serialization.json.JsonObject
import java.io.ByteArrayOutputStream
import java.text.SimpleDateFormat
import java.util.Date
import java.util.Locale
import kotlin.math.roundToInt
import kotlin.math.sqrt

private data class Shape(val label: String, val ratio: Float)

/** Width over height of the finished collage. */
private val SHAPES = listOf(Shape("Square", 1f), Shape("4:5", 4f / 5f), Shape("Story", 9f / 16f), Shape("3:2", 3f / 2f), Shape("16:9", 16f / 9f))

private data class Backdrop(val label: String, val color: Color)

private val BACKDROPS = listOf(
    Backdrop("White", Color.White), Backdrop("Cream", Color(0xFFF2ECE1)), Backdrop("Sage", Color(0xFFB9C8B5)),
    Backdrop("Charcoal", Color(0xFF2B2D2B)), Backdrop("Black", Color.Black),
)

/** The long side of a saved collage, in pixels. */
private const val OUT_EDGE = 3000

/** Puts 2 to 9 photos together in one picture, in one of four layouts for that many photos. */
@Composable
fun CollagePage(s: AppState, chosen: List<Photo>) {
    val p = sedge
    val context = LocalContext.current
    val scope = rememberCoroutineScope()
    val photos = remember(chosen) { mutableStateListOf<Photo>().apply { addAll(chosen.take(Collage.MAX)) } }
    val n = photos.size
    val options = Collage.layouts[n].orEmpty()
    var layoutAt by remember { mutableIntStateOf(0) }
    val layout = options.getOrNull(layoutAt)
    var shape by remember { mutableStateOf(SHAPES[0]) }
    var gap by remember { mutableFloatStateOf(1.5f) } // percent of the short side
    var corner by remember { mutableFloatStateOf(0f) }
    var backdrop by remember { mutableStateOf(BACKDROPS[0]) }
    // Each photo with its saved edits, ready to draw; and how it's framed in its box.
    val bitmaps = remember { mutableStateListOf<Bitmap?>().apply { repeat(n) { add(null) } } }
    val focus = remember { mutableStateListOf<Framing>().apply { repeat(n) { add(Framing()) } } }
    var picked by remember { mutableIntStateOf(-1) }
    var busy by remember { mutableStateOf<String?>(null) }
    var loaded by remember { mutableIntStateOf(0) }

    LaunchedEffect(chosen) {
        val edge = when { n <= 2 -> 2048; n <= 4 -> 1600; else -> (OUT_EDGE * 1.2f / sqrt(n.toFloat())).roundToInt().coerceIn(1000, 1400) }
        for (i in 0 until n) {
            val ph = photos[i]
            bitmaps[i] = runCatching {
                Picture.open(context, ph.uri, ph.name, ph.mime).use { pic ->
                    val e = Edits.get(context, ph) ?: pic.baseline?.let { b -> JsonObject(Glint.defaultEdit + b) } ?: Glint.defaultEdit
                    pic.render(e, edge)
                }
            }.getOrNull()
            loaded = i + 1
        }
    }

    fun render(): ByteArray {
        val l = layout ?: error("no layout")
        val (w, h) = if (shape.ratio >= 1f) OUT_EDGE to (OUT_EDGE / shape.ratio).roundToInt() else (OUT_EDGE * shape.ratio).roundToInt() to OUT_EDGE
        val out = Bitmap.createBitmap(w, h, Bitmap.Config.ARGB_8888)
        Collage.draw(android.graphics.Canvas(out), w.toFloat(), h.toFloat(), l, bitmaps.toList(), focus.toList(), gap / 100f, corner / 100f, backdrop.color.toArgb())
        return ByteArrayOutputStream().use { o -> out.compress(Bitmap.CompressFormat.JPEG, s.settings.quality, o); out.recycle(); o.toByteArray() }
    }
    fun name() = "Collage-" + SimpleDateFormat("yyyyMMdd-HHmmss", Locale.US).format(Date()) + ".jpg"
    val ready = loaded == n && layout != null

    Column(Modifier.fillMaxSize().background(p.page)) {
        Row(Modifier.fillMaxWidth().statusBarsPadding().height(60.dp).padding(horizontal = 6.dp), verticalAlignment = Alignment.CenterVertically) {
            IconAction(R.drawable.ph_arrow_left, "Back") { s.back() }
            Text("Collage", style = MaterialTheme.typography.headlineSmall, maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.weight(1f).padding(start = 4.dp))
            IconAction(R.drawable.ph_share_network, "Share collage", enabled = ready && busy == null) {
                scope.launch {
                    busy = "Getting it ready…"
                    runCatching { withContext(Dispatchers.Default) { render() } }
                        .mapCatching { Saves.shareNew(context, name(), it) }
                        .onSuccess { context.startActivity(it) }
                        .onFailure { s.say(it.message ?: "Glint couldn't make the collage.") }
                    busy = null
                }
            }
            Pill("Save", filled = true, enabled = ready && busy == null, modifier = Modifier.padding(end = 8.dp)) {
                scope.launch {
                    busy = "Saving the collage…"
                    runCatching { withContext(Dispatchers.Default) { render() } }
                        .mapCatching { Saves.saveNew(context, name(), it) }
                        .onSuccess { s.say("Saved to ${io.github.webhookstudios.glint.core.SAVE_FOLDER.trimEnd('/')}."); s.reload() }
                        .onFailure { s.say(it.message ?: "Glint couldn't save the collage.") }
                    busy = null
                }
            }
        }

        val preview: @Composable (Modifier) -> Unit = { mod ->
            Box(mod.background(if (p.dark) Color(0xFF0E0F0E) else Color(0xFF1C1E1C)).padding(16.dp), contentAlignment = Alignment.Center) {
                if (layout != null) BoxWithConstraints(Modifier.fillMaxSize(), contentAlignment = Alignment.Center) {
                    val fitsWide = maxWidth / maxHeight < shape.ratio
                    CollagePreview(
                        Modifier.aspectRatio(shape.ratio, matchHeightConstraintsFirst = !fitsWide),
                        layout, bitmaps, focus, gap / 100f, corner / 100f, backdrop.color, picked,
                        onTap = { i ->
                            picked = when {
                                i < 0 -> -1
                                picked < 0 -> i
                                picked == i -> -1
                                else -> {
                                    // Swap the two photos, with their framing.
                                    val a = picked
                                    photos[a] = photos[i].also { photos[i] = photos[a] }
                                    bitmaps[a] = bitmaps[i].also { bitmaps[i] = bitmaps[a] }
                                    focus[a] = focus[i].also { focus[i] = focus[a] }
                                    -1
                                }
                            }
                        },
                    )
                }
                if (loaded < n) Column(horizontalAlignment = Alignment.CenterHorizontally, modifier = Modifier.clip(RoundedCornerShape(14.dp)).background(Color.Black.copy(alpha = 0.55f)).padding(18.dp)) {
                    CircularProgressIndicator(color = Color.White)
                    Spacer(Modifier.height(10.dp))
                    Text("Getting photos ready… $loaded of $n", color = Color.White)
                }
                busy?.let { msg ->
                    Box(Modifier.fillMaxSize().background(Color.Black.copy(alpha = 0.45f)), contentAlignment = Alignment.Center) {
                        Column(horizontalAlignment = Alignment.CenterHorizontally) {
                            CircularProgressIndicator(color = Color.White)
                            Spacer(Modifier.height(12.dp))
                            Text(msg, color = Color.White)
                        }
                    }
                }
            }
        }
        val controls: @Composable ColumnScope.() -> Unit = {
            Column(Modifier.fillMaxSize().verticalScroll(rememberScrollState()).navigationBarsPadding().padding(bottom = 12.dp)) {
                Label("Layout for $n photos")
                Row(Modifier.fillMaxWidth().horizontalScroll(rememberScrollState()).padding(horizontal = 14.dp), horizontalArrangement = Arrangement.spacedBy(12.dp)) {
                    options.forEachIndexed { i, l -> LayoutChoice(l, on = i == layoutAt, ratio = shape.ratio) { layoutAt = i } }
                }
                Label("Shape")
                Row(Modifier.fillMaxWidth().horizontalScroll(rememberScrollState()).padding(horizontal = 12.dp), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    for (sh in SHAPES) Choice(sh.label, on = sh == shape) { shape = sh }
                }
                Spacer(Modifier.height(10.dp))
                EditSlider("Spacing", gap, 0f..6f, resetTo = 1.5f, step = 0.1f, shown = { "%.1f %%".format(it) }) { gap = it }
                EditSlider("Rounded corners", corner, 0f..10f, resetTo = 0f, step = 0.1f, shown = { "%.1f %%".format(it) }) { corner = it }
                Label("Background")
                Row(Modifier.fillMaxWidth().horizontalScroll(rememberScrollState()).padding(horizontal = 16.dp), horizontalArrangement = Arrangement.spacedBy(14.dp)) {
                    for (b in BACKDROPS) {
                        val on = b == backdrop
                        Box(
                            Modifier.size(40.dp).clip(CircleShape).background(b.color)
                                .border(if (on) 3.dp else 1.dp, if (on) p.accentBg else p.line, CircleShape)
                                .semantics { role = Role.RadioButton; contentDescription = "${b.label} background"; selected = on }
                                .clickable { backdrop = b },
                        )
                    }
                }
                Text(
                    "Drag a photo to choose which part of it shows, and pinch to zoom in on it. Tap one photo, then another, to swap them. Edits you've made in Glint are included.",
                    style = MaterialTheme.typography.bodySmall, color = p.muted, modifier = Modifier.padding(horizontal = 20.dp, vertical = 14.dp),
                )
            }
        }
        BoxWithConstraints(Modifier.fillMaxSize()) {
            if (maxWidth > maxHeight && maxWidth >= 560.dp) {
                val sideWidth = if (maxWidth >= 900.dp) 400.dp else 340.dp
                Row(Modifier.fillMaxSize()) {
                    preview(Modifier.weight(1f).fillMaxHeight())
                    Column(Modifier.width(sideWidth).fillMaxHeight().background(p.bar)) { controls() }
                }
            } else {
                Column(Modifier.fillMaxSize()) {
                    preview(Modifier.fillMaxWidth().weight(1f))
                    Column(Modifier.fillMaxWidth().weight(0.9f).background(p.bar)) { controls() }
                }
            }
        }
    }
}

@Composable
private fun Label(text: String) {
    Text(text, style = MaterialTheme.typography.titleSmall, color = sedge.muted, modifier = Modifier.padding(start = 20.dp, top = 14.dp, bottom = 10.dp))
}

/** The collage as it will be saved; tap to pick or swap, drag to reframe. */
@Composable
private fun CollagePreview(
    modifier: Modifier, layout: Layout, bitmaps: MutableList<Bitmap?>, focus: MutableList<Framing>,
    gap: Float, corner: Float, background: Color, picked: Int, onTap: (Int) -> Unit,
) {
    val p = sedge
    val current by rememberUpdatedState(layout)
    val g by rememberUpdatedState(gap)
    val tap by rememberUpdatedState(onTap)
    fun hit(o: Offset, w: Float, h: Float): Int =
        current.cells.indexOfFirst { Collage.place(it, w, h, g * minOf(w, h)).contains(o.x, o.y) }
    Canvas(
        modifier
            .clipToBounds()
            .semantics { contentDescription = "Collage preview with ${layout.cells.size} photos, ${layout.name} layout" }
            .pointerInput(Unit) {
                // One finger drags a photo around in its box; two fingers zoom it in or out.
                awaitEachGesture {
                    val down = awaitFirstDown(requireUnconsumed = false)
                    val w = size.width.toFloat()
                    val h = size.height.toFloat()
                    val i = hit(down.position, w, h)
                    if (i < 0) {
                        if (waitForUpOrCancellation() != null) tap(-1)
                        return@awaitEachGesture
                    }
                    val box = Collage.place(current.cells[i], w, h, g * minOf(w, h))
                    var moved = Offset.Zero
                    var active = false
                    var fingers = 1
                    while (true) {
                        val ev = awaitPointerEvent()
                        val pressed = ev.changes.filter { it.pressed }
                        fingers = maxOf(fingers, pressed.size)
                        if (pressed.isEmpty()) {
                            // A single finger that didn't move is a tap: pick or swap.
                            if (!active && fingers == 1) tap(i)
                            break
                        }
                        val b = bitmaps.getOrNull(i) ?: continue
                        val f = focus[i]
                        val zoomBy = if (pressed.size >= 2) ev.calculateZoom() else 1f
                        val pan = if (pressed.size >= 2) ev.calculatePan() else pressed[0].positionChange()
                        moved += pan
                        if (!active && pressed.size < 2 && moved.getDistance() < viewConfiguration.touchSlop) continue
                        active = true
                        val zoom = (f.zoom * zoomBy).coerceIn(1f, Collage.MAX_ZOOM)
                        // How far the photo reaches past its box, so the framing follows the fingers.
                        val k = Collage.scaleFor(b, box, zoom)
                        val extraX = b.width * k - box.width()
                        val extraY = b.height * k - box.height()
                        focus[i] = Framing(
                            if (extraX > 1f) (f.x - pan.x / extraX).coerceIn(0f, 1f) else 0.5f,
                            if (extraY > 1f) (f.y - pan.y / extraY).coerceIn(0f, 1f) else 0.5f,
                            zoom,
                        )
                        ev.changes.forEach { it.consume() }
                    }
                }
            },
    ) {
        drawIntoCanvas { c -> Collage.draw(c.nativeCanvas, size.width, size.height, layout, bitmaps.toList(), focus.toList(), gap, corner, background.toArgb()) }
        if (picked in layout.cells.indices) {
            val box = Collage.place(layout.cells[picked], size.width, size.height, gap * minOf(size.width, size.height))
            drawRect(p.accentBg, Offset(box.left, box.top), androidx.compose.ui.geometry.Size(box.width(), box.height()), style = Stroke(4.dp.toPx()))
        }
    }
}

/** A small drawing of a layout's boxes. */
@Composable
private fun LayoutChoice(layout: Layout, on: Boolean, ratio: Float, onClick: () -> Unit) {
    val p = sedge
    Column(
        Modifier.width(84.dp).clip(RoundedCornerShape(12.dp)).semantics(mergeDescendants = true) { role = Role.RadioButton; contentDescription = "${layout.name} layout"; selected = on }.clickable(onClick = onClick),
        horizontalAlignment = Alignment.CenterHorizontally,
    ) {
        Box(
            Modifier.size(72.dp).clip(RoundedCornerShape(12.dp)).background(if (on) p.accentBg.copy(alpha = 0.18f) else p.soft)
                .border(if (on) 2.dp else 0.dp, if (on) p.accentBg else Color.Transparent, RoundedCornerShape(12.dp)).padding(10.dp),
            contentAlignment = Alignment.Center,
        ) {
            Canvas(Modifier.aspectRatio(ratio.coerceIn(0.56f, 1.78f), matchHeightConstraintsFirst = ratio < 1f)) {
                val gp = 2.dp.toPx()
                for (c in layout.cells) {
                    val r = Collage.place(c, size.width, size.height, gp)
                    drawRoundRect(if (on) p.accentBg else p.muted, Offset(r.left, r.top), androidx.compose.ui.geometry.Size(r.width(), r.height()), androidx.compose.ui.geometry.CornerRadius(2.dp.toPx()))
                }
            }
        }
        Text(layout.name, style = MaterialTheme.typography.labelMedium, color = if (on) p.accent else p.ink, maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.padding(top = 6.dp))
    }
}
