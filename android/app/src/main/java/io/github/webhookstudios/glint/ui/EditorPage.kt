package io.github.webhookstudios.glint.ui

import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import kotlinx.coroutines.delay
import kotlinx.coroutines.flow.collectLatest
import io.github.webhookstudios.glint.core.Drafts
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.draw.clipToBounds
import androidx.compose.ui.input.pointer.PointerEventPass
import androidx.compose.foundation.gestures.calculateZoom
import androidx.compose.foundation.gestures.calculatePan
import androidx.compose.foundation.gestures.calculateCentroid
import androidx.compose.ui.input.pointer.positionChange
import androidx.compose.ui.unit.IntSize
import kotlinx.coroutines.withTimeoutOrNull
import androidx.compose.material3.Surface
import androidx.compose.foundation.lazy.LazyRow
import androidx.compose.foundation.lazy.items
import androidx.compose.foundation.lazy.rememberLazyListState
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.runtime.mutableFloatStateOf
import kotlin.math.roundToInt
import android.graphics.Bitmap
import androidx.activity.compose.BackHandler
import androidx.compose.foundation.Canvas
import androidx.compose.foundation.Image
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.foundation.gestures.detectDragGestures
import androidx.compose.foundation.horizontalScroll
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.BoxWithConstraints
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.ColumnScope
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.DropdownMenu
import androidx.compose.material3.DropdownMenuItem
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Switch
import androidx.compose.material3.SwitchDefaults
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateListOf
import androidx.compose.runtime.mutableStateMapOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.runtime.snapshotFlow
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Rect
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.PathEffect
import androidx.compose.ui.graphics.asImageBitmap
import androidx.compose.ui.graphics.drawscope.Stroke
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalConfiguration
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalDensity
import androidx.compose.ui.semantics.LiveRegionMode
import androidx.compose.ui.semantics.Role
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.liveRegion
import androidx.compose.ui.semantics.role
import androidx.compose.ui.semantics.selected
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import io.github.webhookstudios.glint.R
import io.github.webhookstudios.glint.core.Edits
import io.github.webhookstudios.glint.core.Glint
import io.github.webhookstudios.glint.core.Photo
import io.github.webhookstudios.glint.core.Picture
import io.github.webhookstudios.glint.core.SAVE_FOLDER
import io.github.webhookstudios.glint.core.Saves
import kotlinx.coroutines.flow.conflate
import kotlinx.coroutines.launch
import kotlinx.serialization.json.JsonArray
import kotlinx.serialization.json.JsonNull
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.JsonPrimitive
import kotlinx.serialization.json.booleanOrNull
import kotlinx.serialization.json.buildJsonObject
import kotlinx.serialization.json.float
import kotlinx.serialization.json.floatOrNull
import kotlinx.serialization.json.int
import kotlinx.serialization.json.jsonArray
import kotlinx.serialization.json.jsonObject
import kotlinx.serialization.json.jsonPrimitive
import kotlinx.serialization.json.put
import kotlin.math.abs
import kotlin.math.max
import kotlin.math.min

private enum class Tool(val label: String, val off: Int, val on: Int) {
    Looks("Looks", R.drawable.ph_intersect_three, R.drawable.ph_intersect_three_fill),
    Light("Light", R.drawable.ph_sun, R.drawable.ph_sun_fill),
    Color("Color", R.drawable.ph_palette, R.drawable.ph_palette_fill),
    Effects("Effects", R.drawable.ph_aperture, R.drawable.ph_aperture_fill),
    Masks("Masks", R.drawable.ph_selection, R.drawable.ph_selection_fill),
    Heal("Heal", R.drawable.ph_bandaids, R.drawable.ph_bandaids_fill),
    Crop("Crop", R.drawable.ph_crop, R.drawable.ph_crop_fill),
}

// Reading and changing one setting in an edit (the engine's JSON, so settings Glint for Android
// has no slider for, such as a desktop curve, are kept as they are).
internal fun JsonObject.num(k: String): Float = (this[k] as? JsonPrimitive)?.floatOrNull ?: 0f
internal fun JsonObject.flag(k: String): Boolean = (this[k] as? JsonPrimitive)?.booleanOrNull ?: false
internal fun JsonObject.with(k: String, v: Any?): JsonObject = JsonObject(toMutableMap().apply {
    put(k, when (v) {
        null -> JsonNull
        is Number -> JsonPrimitive(v)
        is Boolean -> JsonPrimitive(v)
        is FloatArray -> JsonArray(v.map { JsonPrimitive(it) })
        else -> JsonPrimitive(v.toString())
    })
})
internal fun JsonObject.crop(): FloatArray? = (this["crop"] as? JsonArray)?.map { it.jsonPrimitive.float }?.toFloatArray()

/** The look sliders' groups, for "Reset" in each tool. */
private val LIGHT = listOf("exposure", "contrast", "highlights", "shadows", "whites", "blacks")
private val COLOR = listOf("temp", "tint", "vibrance", "saturation", "bw")
private val EFFECTS = listOf("clarity", "sharpen", "noise", "noise_color", "vignette")
private val GEOMETRY = listOf("crop", "angle", "rot90", "flip_h", "flip_v")

@Composable
fun EditorPage(s: AppState, photo: Photo) {
    val context = LocalContext.current
    val scope = rememberCoroutineScope()
    val p = sedge
    var picture by remember(photo.uri) { mutableStateOf<Picture?>(null) }
    var failed by remember(photo.uri) { mutableStateOf<String?>(null) }
    // The settings as they are now, and what undo and redo step through.
    var edit by remember(photo.uri) { mutableStateOf(Glint.defaultEdit) }
    var start by remember(photo.uri) { mutableStateOf(Glint.defaultEdit) }
    val undo = remember(photo.uri) { mutableStateListOf<JsonObject>() }
    val redo = remember(photo.uri) { mutableStateListOf<JsonObject>() }
    var before by remember { mutableStateOf<JsonObject?>(null) }
    var dragging by remember { mutableStateOf(false) }
    var tool by remember { mutableStateOf(Tool.Light) }
    var aspect by remember { mutableStateOf<Aspect?>(null) }
    var colorMode by remember { mutableStateOf(ColorMode.Basic) }
    var curveMode by remember { mutableStateOf(false) }
    val heal = remember(photo.uri) { HealState() }
    val masks = remember(photo.uri) { MaskState() }
    val looks = remember(photo.uri) { LookState() }
    val zoom = remember(photo.uri) { ZoomState() }
    var preview by remember { mutableStateOf<Bitmap?>(null) }
    var original by remember { mutableStateOf<Bitmap?>(null) }
    var comparing by remember { mutableStateOf(false) }
    var busy by remember { mutableStateOf<String?>(null) }
    var leaving by remember { mutableStateOf(false) }
    var menu by remember { mutableStateOf(false) }
    val screenEdge = with(LocalDensity.current) { (max(LocalConfiguration.current.screenWidthDp, LocalConfiguration.current.screenHeightDp).dp.roundToPx()) }
    val sharpEdge = min(2048, screenEdge)

    LaunchedEffect(photo.uri) {
        try {
            val pic = Picture.open(context, photo.uri, photo.name, photo.mime)
            picture = pic
            val first = Edits.get(context, photo) ?: pic.baseline?.let { b -> JsonObject(Glint.defaultEdit + b) } ?: Glint.defaultEdit
            // An unsaved edit kept from before Android closed Glint comes back as it was.
            val draft = Drafts.load(context)?.takeIf { photo.id > 0 && it.first == photo.id }?.second
            edit = draft ?: first
            start = first
            original = pic.render(Glint.defaultEdit, sharpEdge)
        } catch (e: Exception) {
            failed = e.message ?: "Glint can't open this picture."
        }
    }
    DisposableEffect(photo.uri) { onDispose { picture?.close() } }
    // Keeps the unsaved edit on disk as it changes (a moment after the finger stops).
    LaunchedEffect(photo.uri, picture) {
        if (picture == null || photo.id <= 0) return@LaunchedEffect
        snapshotFlow { edit to start }.collectLatest { (e, st) ->
            delay(400)
            withContext(Dispatchers.IO) { if (e != st) Drafts.save(context, photo.id, e) else Drafts.clear(context) }
        }
    }

    // Redraws whenever the settings change: a quick, smaller picture while a finger is on a slider,
    // then a sharp one. Changes that arrive while a picture is being drawn are folded into the next.
    LaunchedEffect(tool) { if (tool == Tool.Crop) zoom.reset() }
    LaunchedEffect(picture) {
        val pic = picture ?: return@LaunchedEffect
        snapshotFlow { listOf(edit, dragging, tool == Tool.Crop, zoom.scale > 1.3f) }.conflate().collect { (e, drag, cropping, close) ->
            // While cropping, the whole straightened picture shows, with the frame on top.
            val shown = if (cropping as Boolean) (e as JsonObject).with("crop", null) else e as JsonObject
            // Zoomed in, the picture is drawn bigger so the close-up stays sharp.
            val edge = when {
                close as Boolean -> if (drag as Boolean) min(1600, max(pic.width, pic.height)) else min(ZOOM_EDGE, max(pic.width, pic.height))
                drag as Boolean -> min(900, sharpEdge)
                else -> sharpEdge
            }
            runCatching { preview = pic.render(shown, edge) }
        }
    }

    fun begin() { before = edit }
    fun commit() {
        val b = before ?: return
        before = null
        if (b != edit) {
            undo += b
            redo.clear()
        }
    }
    fun change(e: JsonObject) {
        if (before == null) {
            undo += edit
            redo.clear()
        }
        edit = e
    }
    val changed = edit != start

    fun save(share: Boolean) {
        val pic = picture ?: return
        scope.launch {
            busy = if (share) "Getting it ready…" else "Saving a copy…"
            try {
                val jpeg = pic.jpeg(edit, s.settings.quality)
                if (share) {
                    context.startActivity(Saves.shareIntent(context, photo, jpeg))
                } else {
                    Saves.saveCopy(context, photo, jpeg)
                    if (photo.id > 0) Edits.put(context, photo, edit)
                    start = edit
                    Drafts.clear(context)
                    s.say("Saved a copy to ${SAVE_FOLDER.trimEnd('/')}. The original is unchanged.")
                    s.back()
                }
            } catch (e: Exception) {
                s.say(e.message ?: "Glint couldn't save the copy.")
            } finally {
                busy = null
            }
        }
    }

    BackHandler { if (changed) leaving = true else s.back() }

    val topBar: @Composable () -> Unit = {
        Row(Modifier.fillMaxWidth().height(58.dp).padding(horizontal = 4.dp), verticalAlignment = Alignment.CenterVertically) {
            IconAction(R.drawable.ph_x, "Close") { if (changed) leaving = true else s.back() }
            Spacer(Modifier.weight(1f))
            IconAction(R.drawable.ph_arrow_u_up_left, "Undo", enabled = undo.isNotEmpty()) {
                redo += edit
                edit = undo.removeAt(undo.lastIndex)
            }
            IconAction(R.drawable.ph_arrow_u_up_right, "Redo", enabled = redo.isNotEmpty()) {
                undo += edit
                edit = redo.removeAt(redo.lastIndex)
            }
            Box {
                IconAction(R.drawable.ph_dots_three_vertical, "More") { menu = true }
                DropdownMenu(menu, onDismissRequest = { menu = false }, containerColor = p.popover) {
                    DropdownMenuItem(text = { Text("Share edited copy") }, leadingIcon = { Ico(R.drawable.ph_share_network, null) }, enabled = picture != null, onClick = { menu = false; save(share = true) })
                    DropdownMenuItem(text = { Text("Copy edit") }, leadingIcon = { Ico(R.drawable.ph_copy, null) }, onClick = { menu = false; s.copied = edit; s.say("Copied. In the library, touch and hold photos to choose them, then paste.") })
                    s.copied?.let { c ->
                        DropdownMenuItem(text = { Text("Paste edit") }, leadingIcon = { Ico(R.drawable.ph_clipboard_text, null) }, onClick = { menu = false; change(withGeometry(c, edit)); before = null })
                    }
                    DropdownMenuItem(text = { Text("Reset all") }, leadingIcon = { Ico(R.drawable.ph_arrow_counter_clockwise, null) }, onClick = { menu = false; change(Glint.defaultEdit); before = null })
                    DropdownMenuItem(text = { Text("What's not on the phone yet") }, leadingIcon = { Ico(R.drawable.ph_info, null) }, onClick = { menu = false; s.open(Screen.NotYet) })
                }
            }
            Pill("Save", filled = true, enabled = picture != null && busy == null, modifier = Modifier.padding(start = 4.dp, end = 8.dp)) { save(share = false) }
        }

    }
    val pictureArea: @Composable (Modifier) -> Unit = { mod ->
        Box(mod.background(if (p.dark) Color(0xFF0E0F0E) else Color(0xFF1C1E1C)), contentAlignment = Alignment.Center) {
            val err = failed
            when {
                err != null -> Text(err, color = Color.White, textAlign = TextAlign.Center, modifier = Modifier.padding(32.dp))
                preview == null -> CircularProgressIndicator(color = p.accentBg)
                tool == Tool.Crop -> CropFrame(preview!!, edit, picture, aspect, onBegin = ::begin, onEnd = ::commit) { change(it) }
                else -> {
                    ZoomBox(zoom, onePan = tool != Tool.Heal && tool != Tool.Masks) {
                        when (tool) {
                            Tool.Heal -> PictureFrame(preview!!, "The photo with your edits", zoom.scale) {
                                SpotOverlay(heal, edit, preview!!.width.toFloat() / preview!!.height, onBegin = { begin(); dragging = true }, onEnd = { dragging = false; commit() }) { change(it) }
                            }
                            Tool.Masks -> PictureFrame(preview!!, "The photo with your edits", zoom.scale) {
                                MaskOverlay(masks, edit, onBegin = { begin(); dragging = true }, onEnd = { dragging = false; commit() }) { change(it) }
                            }
                            else -> {
                                val shown = if (comparing) original ?: preview!! else preview!!
                                Image(
                                    shown.asImageBitmap(),
                                    contentDescription = if (comparing) "The original photo" else "The photo with your edits. Touch and hold to see the original. Pinch to zoom.",
                                    contentScale = ContentScale.Fit,
                                    modifier = Modifier.fillMaxSize().padding(12.dp).pointerInput(Unit) {
                                        awaitEachGesture {
                                            awaitFirstDown()
                                            // Zoomed in, a finger that moves is panning, so the original only shows after a short hold.
                                            if (zoom.scale > 1.01f) {
                                                var ended = false
                                                withTimeoutOrNull(250L) {
                                                    while (!ended) {
                                                        val e = awaitPointerEvent()
                                                        if (e.changes.any { it.isConsumed } || e.changes.none { it.pressed }) ended = true
                                                    }
                                                }
                                                if (ended) return@awaitEachGesture
                                            }
                                            comparing = true
                                            while (true) {
                                                val e = awaitPointerEvent()
                                                if (e.changes.any { it.isConsumed } || e.changes.count { it.pressed } != 1) break
                                            }
                                            comparing = false
                                        }
                                    },
                                )
                            }
                        }
                    }
                    if (comparing) Text(
                        "Original", color = Color.White, style = MaterialTheme.typography.labelMedium,
                        modifier = Modifier.align(Alignment.TopCenter).padding(top = 18.dp).clip(RoundedCornerShape(10.dp)).background(Color.Black.copy(alpha = 0.55f)).padding(horizontal = 12.dp, vertical = 5.dp),
                    )
                    if (zoom.scale > 1.01f) Surface(
                        onClick = { zoom.reset() },
                        shape = RoundedCornerShape(14.dp), color = Color.Black.copy(alpha = 0.6f), contentColor = Color.White,
                        modifier = Modifier.align(Alignment.BottomEnd).padding(12.dp).semantics { contentDescription = "Zoomed to ${(zoom.scale * 100).roundToInt()} percent. Tap to fit the whole photo." },
                    ) {
                        Text("${(zoom.scale * 100).roundToInt()} %  ·  Fit", style = MaterialTheme.typography.labelLarge, modifier = Modifier.padding(horizontal = 14.dp, vertical = 8.dp))
                    }
                }
            }
            busy?.let { msg ->
                Box(Modifier.fillMaxSize().background(Color.Black.copy(alpha = 0.45f)).semantics { liveRegion = LiveRegionMode.Polite; contentDescription = msg }, contentAlignment = Alignment.Center) {
                    Column(horizontalAlignment = Alignment.CenterHorizontally) {
                        CircularProgressIndicator(color = Color.White)
                        Spacer(Modifier.height(12.dp))
                        Text(msg, color = Color.White)
                    }
                }
            }
        }

    }
    val panel: @Composable ColumnScope.() -> Unit = {
        val pic = picture
        val drag = { begin(); dragging = true }
        val done = { dragging = false; commit() }
        if (pic != null) when (tool) {
            Tool.Looks -> LooksPanel(pic, edit, looks, onBegin = drag, onEnd = done) { change(it); if (!dragging) before = null }
            Tool.Light -> {
                Row(Modifier.fillMaxWidth().horizontalScroll(rememberScrollState()).padding(start = 12.dp, end = 12.dp, top = 10.dp), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
                    Choice("Sliders", on = !curveMode) { curveMode = false }
                    Choice("Curve", on = curveMode) { curveMode = true }
                }
                if (curveMode) CurvePanel(edit, onBegin = drag, onEnd = done) { change(it) }
                else SliderPanel(edit, LIGHT, onAuto = { runCatching { pic.call("autoTone", buildJsonObject { put("edit", edit) }).jsonObject }.getOrNull()?.let { change(it); before = null } }, onReset = { change(reset(edit, LIGHT)); before = null }, onBegin = drag, onEnd = done, set = { change(it) })
            }
            Tool.Color -> ColorPanel(colorMode, { colorMode = it }, edit, onAuto = { runCatching { pic.call("autoWhiteBalance", buildJsonObject { put("edit", edit) }).jsonObject }.getOrNull()?.let { change(it); before = null } }, onReset = { keys -> change(reset(edit, keys)); before = null }, onBegin = drag, onEnd = done, set = { change(it) })
            Tool.Effects -> SliderPanel(edit, EFFECTS, onAuto = null, onReset = { change(reset(edit, EFFECTS)); before = null }, onBegin = drag, onEnd = done, set = { change(it) })
            Tool.Masks -> MasksPanel(masks, edit, onBegin = drag, onEnd = done) { change(it) }
            Tool.Heal -> HealPanel(heal, edit, onBegin = drag, onEnd = done) { change(it) }
            Tool.Crop -> CropPanel(pic, edit, aspect, { aspect = it }, onBegin = drag, onEnd = done) { change(it) }
        }
    }
    val tabs: @Composable () -> Unit = {
        // One row of tools; it scrolls sideways when the labels don't fit (narrow panes, large text).
        BoxWithConstraints(Modifier.fillMaxWidth().background(p.bar).navigationBarsPadding().padding(horizontal = 4.dp, vertical = 4.dp)) {
            val measurer = androidx.compose.ui.text.rememberTextMeasurer()
            val labelStyle = MaterialTheme.typography.labelSmall
            val density = LocalDensity.current
            val widest = with(density) { Tool.entries.maxOf { measurer.measure(it.label, labelStyle).size.width }.toDp() }
            val each = maxOf(56.dp, widest + 14.dp, maxWidth / Tool.entries.size)
            Row(Modifier.fillMaxWidth().horizontalScroll(rememberScrollState())) {
                for (t in Tool.entries) {
                    val on = t == tool
                    Column(
                        Modifier
                            .width(each)
                            .clip(RoundedCornerShape(14.dp))
                            .semantics { selected = on; role = Role.Tab }
                            .clickable { tool = t }
                            .padding(vertical = 6.dp),
                        horizontalAlignment = Alignment.CenterHorizontally,
                    ) {
                        Box(Modifier.clip(RoundedCornerShape(12.dp)).background(if (on) p.tint else Color.Transparent).padding(horizontal = 14.dp, vertical = 4.dp)) {
                            Ico(if (on) t.on else t.off, null, tint = if (on) p.ink else p.muted)
                        }
                        Text(t.label, style = MaterialTheme.typography.labelSmall, color = if (on) p.ink else p.muted, maxLines = 1, softWrap = false, overflow = TextOverflow.Ellipsis, modifier = Modifier.padding(top = 2.dp, start = 2.dp, end = 2.dp))
                    }
                }
            }
        }
    }

    val fontScale = LocalDensity.current.fontScale
    BoxWithConstraints(Modifier.fillMaxSize().background(p.page)) {
        val side = maxWidth > maxHeight && maxWidth >= 560.dp
        val sideWidth = if (maxWidth >= 900.dp) 400.dp else 340.dp
        if (side) {
            // Sideways or on a tablet: the photo on the left, the tools in a column on the right.
            Row(Modifier.fillMaxSize()) {
                Column(Modifier.weight(1f).fillMaxHeight().statusBarsPadding()) {
                    topBar()
                    pictureArea(Modifier.weight(1f).fillMaxWidth())
                }
                Column(Modifier.width(sideWidth).fillMaxHeight().background(p.bar).statusBarsPadding()) {
                    Column(Modifier.weight(1f).fillMaxWidth()) { panel() }
                    tabs()
                }
            }
        } else {
            // Upright: photo above, tools below. Larger text and tablets get a taller panel, but the
            // photo always keeps at least half the screen.
            val want = (if (maxWidth >= 600.dp) 330.dp else 268.dp) * fontScale.coerceIn(1f, 1.35f)
            val panelHeight = minOf(want, maxHeight * 0.45f)
            Column(Modifier.fillMaxSize().statusBarsPadding()) {
                topBar()
                pictureArea(Modifier.weight(1f).fillMaxWidth())
                Column(Modifier.fillMaxWidth().height(panelHeight).background(p.bar)) { panel() }
                tabs()
            }
        }
    }

    if (leaving) {
        AlertDialog(
            onDismissRequest = { leaving = false },
            containerColor = p.popover,
            title = { Text("Leave without saving?") },
            text = { Text("Your changes to this photo won't be kept. The original stays as it is.") },
            confirmButton = { TextButton(onClick = { leaving = false; Drafts.clear(context); s.back() }) { Text("Leave", color = p.accent) } },
            dismissButton = { TextButton(onClick = { leaving = false }) { Text("Keep editing", color = p.ink) } },
        )
    }
}

internal fun reset(e: JsonObject, keys: List<String>): JsonObject =
    JsonObject(e.toMutableMap().apply { for (k in keys) put(k, Glint.defaultEdit[k] ?: JsonPrimitive(0)) })

internal data class Spec(val key: String, val label: String, val range: ClosedFloatingPointRange<Float>, val step: Float = 1f)

internal val SPECS = mapOf(
    "exposure" to Spec("exposure", "Exposure", -5f..5f, 0.05f),
    "contrast" to Spec("contrast", "Contrast", -100f..100f),
    "highlights" to Spec("highlights", "Highlights", -100f..100f),
    "shadows" to Spec("shadows", "Shadows", -100f..100f),
    "whites" to Spec("whites", "Whites", -100f..100f),
    "blacks" to Spec("blacks", "Blacks", -100f..100f),
    "temp" to Spec("temp", "Temperature", -200f..200f),
    "tint" to Spec("tint", "Tint", -200f..200f),
    "vibrance" to Spec("vibrance", "Vibrance", -100f..100f),
    "saturation" to Spec("saturation", "Saturation", -100f..100f),
    "clarity" to Spec("clarity", "Clarity", -100f..100f),
    "sharpen" to Spec("sharpen", "Sharpen", 0f..100f),
    "noise" to Spec("noise", "Noise", 0f..100f),
    "noise_color" to Spec("noise_color", "Color noise", 0f..100f),
    "vignette" to Spec("vignette", "Vignette", -100f..100f),
)

@Composable
private fun SliderPanel(
    edit: JsonObject,
    keys: List<String>,
    onAuto: (() -> Unit)?,
    onReset: () -> Unit,
    onBegin: () -> Unit,
    onEnd: () -> Unit,
    set: (JsonObject) -> Unit,
) {
    val p = sedge
    Row(Modifier.fillMaxWidth().padding(start = 12.dp, end = 12.dp, top = 10.dp, bottom = 2.dp), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
        if (onAuto != null) Pill("Auto", icon = R.drawable.ph_magic_wand, onClick = onAuto)
        Spacer(Modifier.weight(1f))
        val any = keys.any { k -> if (k == "bw") edit.flag(k) else abs(edit.num(k)) > 0.001f }
        Pill("Reset", icon = R.drawable.ph_arrow_counter_clockwise, enabled = any, onClick = onReset)
    }
    Column(Modifier.fillMaxSize().verticalScroll(rememberScrollState()).padding(bottom = 8.dp)) {
        for (k in keys) {
            if (k == "bw") {
                Row(
                    Modifier.fillMaxWidth().clickable { onBegin(); set(edit.with("bw", !edit.flag("bw"))); onEnd() }.padding(horizontal = 20.dp, vertical = 6.dp),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    Text("Black and white", style = MaterialTheme.typography.bodyMedium, modifier = Modifier.weight(1f))
                    Switch(
                        checked = edit.flag("bw"),
                        onCheckedChange = { onBegin(); set(edit.with("bw", it)); onEnd() },
                        colors = SwitchDefaults.colors(checkedTrackColor = p.accentBg, checkedThumbColor = p.accentFg),
                    )
                }
                continue
            }
            val spec = SPECS.getValue(k)
            val shown: (Float) -> String = when (k) {
                "exposure" -> { v -> fmt(v) + " EV" }
                "temp" -> { v -> fmt(v) }
                else -> { v -> fmt(v) }
            }
            EditSlider(spec.label, edit.num(k), spec.range, step = spec.step, shown = shown, onStart = onBegin, onEnd = onEnd) { v -> set(edit.with(k, v)) }
        }
    }
}

private enum class ColorMode(val label: String) { Basic("Basic"), Single("Single colors"), Grading("Grading") }

/** The engine's eight color bands, with a swatch for each. */
private val BANDS = listOf(
    "Red" to Color(0xFFE0453A), "Orange" to Color(0xFFEE8A2E), "Yellow" to Color(0xFFE9C93A), "Green" to Color(0xFF4FAE4A),
    "Aqua" to Color(0xFF3CB8B2), "Blue" to Color(0xFF3F78D8), "Purple" to Color(0xFF8A56C9), "Magenta" to Color(0xFFD04FA6),
)
private val TONES = listOf("Shadows", "Midtones", "Highlights")

// The per-color and grading settings are rows of three numbers inside the edit.
private fun JsonObject.row(k: String, i: Int): FloatArray =
    ((this[k] as? JsonArray)?.getOrNull(i) as? JsonArray)?.map { it.jsonPrimitive.floatOrNull ?: 0f }?.toFloatArray()?.takeIf { it.size == 3 } ?: FloatArray(3)
private fun JsonObject.withRow(k: String, n: Int, i: Int, j: Int, v: Float): JsonObject {
    val rows = (0 until n).map { r -> row(k, r) }
    rows[i][j] = v
    return JsonObject(toMutableMap().apply { put(k, JsonArray(rows.map { r -> JsonArray(r.map { JsonPrimitive(it) }) })) })
}
private fun JsonObject.rowsChanged(k: String, n: Int) = (0 until n).any { r -> row(k, r).any { abs(it) > 0.001f } }

@Composable
private fun ColorPanel(
    mode: ColorMode,
    setMode: (ColorMode) -> Unit,
    edit: JsonObject,
    onAuto: () -> Unit,
    onReset: (List<String>) -> Unit,
    onBegin: () -> Unit,
    onEnd: () -> Unit,
    set: (JsonObject) -> Unit,
) {
    Row(Modifier.fillMaxWidth().horizontalScroll(rememberScrollState()).padding(start = 12.dp, end = 12.dp, top = 10.dp), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
        for (m in ColorMode.entries) Choice(m.label, on = mode == m) { setMode(m) }
    }
    when (mode) {
        ColorMode.Basic -> SliderPanel(edit, COLOR, onAuto = onAuto, onReset = { onReset(COLOR) }, onBegin = onBegin, onEnd = onEnd, set = set)
        ColorMode.Single -> SinglePanel(edit, onReset = { onReset(listOf("hsl")) }, onBegin = onBegin, onEnd = onEnd, set = set)
        ColorMode.Grading -> GradingPanel(edit, onReset = { onReset(listOf("grade", "grade_balance")) }, onBegin = onBegin, onEnd = onEnd, set = set)
    }
}

/** Hue, saturation and brightness of one color at a time (all the greens, say). */
@Composable
private fun SinglePanel(edit: JsonObject, onReset: () -> Unit, onBegin: () -> Unit, onEnd: () -> Unit, set: (JsonObject) -> Unit) {
    val p = sedge
    var band by remember { mutableStateOf(3) }
    Row(Modifier.fillMaxWidth().padding(start = 14.dp, end = 12.dp, top = 8.dp), verticalAlignment = Alignment.CenterVertically) {
        Row(Modifier.weight(1f).horizontalScroll(rememberScrollState()), horizontalArrangement = Arrangement.spacedBy(6.dp)) {
            BANDS.forEachIndexed { i, (name, color) ->
                val on = i == band
                val changed = edit.row("hsl", i).any { abs(it) > 0.001f }
                Box(
                    Modifier.size(36.dp).clip(RoundedCornerShape(18.dp))
                        .border(if (on) 2.5.dp else 0.dp, if (on) p.ink else Color.Transparent, RoundedCornerShape(18.dp))
                        .padding(4.dp).clip(RoundedCornerShape(14.dp)).background(color)
                        .semantics { contentDescription = name; selected = on; role = Role.RadioButton; if (changed) stateDescription = "Changed" }
                        .clickable { band = i },
                    contentAlignment = Alignment.Center,
                ) { if (changed) Box(Modifier.size(6.dp).clip(RoundedCornerShape(3.dp)).background(Color.White)) }
            }
        }
        Pill("Reset", icon = R.drawable.ph_arrow_counter_clockwise, enabled = edit.rowsChanged("hsl", 8), onClick = onReset)
    }
    val v = edit.row("hsl", band)
    val name = BANDS[band].first
    Column(Modifier.fillMaxSize().verticalScroll(rememberScrollState()).padding(bottom = 8.dp)) {
        for ((j, label) in listOf("Hue", "Saturation", "Luminance").withIndex()) {
            EditSlider("$name ${label.lowercase()}", v[j], -100f..100f, onStart = onBegin, onEnd = onEnd) { x -> set(edit.withRow("hsl", 8, band, j, x)) }
        }
    }
}

/** Tints for the shadows, midtones and highlights. */
@Composable
private fun GradingPanel(edit: JsonObject, onReset: () -> Unit, onBegin: () -> Unit, onEnd: () -> Unit, set: (JsonObject) -> Unit) {
    var tone by remember { mutableStateOf(0) }
    Row(Modifier.fillMaxWidth().padding(start = 12.dp, end = 12.dp, top = 8.dp), horizontalArrangement = Arrangement.spacedBy(8.dp), verticalAlignment = Alignment.CenterVertically) {
        Row(Modifier.weight(1f).horizontalScroll(rememberScrollState()), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            TONES.forEachIndexed { i, t -> Choice(t, on = tone == i) { tone = i } }
        }
        Pill("Reset", icon = R.drawable.ph_arrow_counter_clockwise, enabled = edit.rowsChanged("grade", 3) || abs(edit.num("grade_balance")) > 0.001f, onClick = onReset)
    }
    val v = edit.row("grade", tone)
    val t = TONES[tone]
    Column(Modifier.fillMaxSize().verticalScroll(rememberScrollState()).padding(bottom = 8.dp)) {
        HueBar(v[0])
        EditSlider("$t hue", v[0], 0f..360f, shown = { "${it.toInt()}°" }, onStart = onBegin, onEnd = onEnd) { x -> set(edit.withRow("grade", 3, tone, 0, x)) }
        EditSlider("$t saturation", v[1], 0f..100f, onStart = onBegin, onEnd = onEnd) { x -> set(edit.withRow("grade", 3, tone, 1, x)) }
        EditSlider("$t luminance", v[2], -100f..100f, onStart = onBegin, onEnd = onEnd) { x -> set(edit.withRow("grade", 3, tone, 2, x)) }
        EditSlider("Balance", edit.num("grade_balance"), -100f..100f, onStart = onBegin, onEnd = onEnd) { x -> set(edit.with("grade_balance", x)) }
    }
}

/** A strip of every hue, so the hue slider's numbers mean something; marks the chosen one. */
@Composable
private fun HueBar(hue: Float) {
    val p = sedge
    Canvas(Modifier.fillMaxWidth().padding(start = 20.dp, end = 20.dp, top = 10.dp).height(10.dp).clip(RoundedCornerShape(5.dp))) {
        val stops = (0..12).map { Color.hsv(it * 30f % 360f, 0.7f, 0.9f) }
        drawRect(androidx.compose.ui.graphics.Brush.horizontalGradient(stops))
        val x = hue / 360f * size.width
        drawRect(p.ink, Offset(x - 1.5.dp.toPx(), 0f), Size(3.dp.toPx(), size.height))
    }
}

/** Which look was last put on, and how strongly, so its strength can be changed afterward. */
internal class LookState {
    var group by mutableStateOf("All")
    var chosen by mutableStateOf<String?>(null)
    var amount by mutableFloatStateOf(1f)
    /** The edit the look was laid over, and the edit it made: strength only applies while nothing else changed. */
    var base by mutableStateOf<JsonObject?>(null)
    var made by mutableStateOf<JsonObject?>(null)
}

private data class LookInfo(val name: String, val group: String)

private val LOOKS: List<LookInfo> by lazy {
    runCatching { Glint.call("presets").jsonArray.map { val o = it.jsonObject; LookInfo(o.getValue("name").jsonPrimitive.content, o["group"]?.jsonPrimitive?.content ?: "Everyday") } }.getOrElse { emptyList() }
}

/** Glint's looks as small previews of this photo, in groups, with a strength for the one put on. */
@Composable
private fun LooksPanel(pic: Picture, edit: JsonObject, state: LookState, onBegin: () -> Unit, onEnd: () -> Unit, apply: (JsonObject) -> Unit) {
    val p = sedge
    val groups = remember { listOf("All") + LOOKS.map { it.group }.distinct() }
    val shownLooks = remember(state.group) { if (state.group == "All") LOOKS else LOOKS.filter { it.group == state.group } }
    // Previews keep the photo's turn and crop, so they change when those do.
    val geometry = remember(edit) { buildJsonObject { for (k in GEOMETRY) edit[k]?.let { put(k, it) } } }
    val thumbs = remember(geometry) { mutableStateMapOf<String, Bitmap>() }
    LaunchedEffect(geometry, state.group) {
        if ("Original" !in thumbs) thumbs["Original"] = pic.render(JsonObject(Glint.defaultEdit + geometry), 200)
        // The group on screen first, then the rest, so switching groups is quick.
        for (look in shownLooks + LOOKS) {
            if (look.name in thumbs) continue
            val e = runCatching { pic.call("applyPreset", buildJsonObject { put("name", look.name); put("edit", geometry) }).jsonObject }.getOrNull() ?: continue
            thumbs[look.name] = pic.render(e, 200)
        }
    }
    fun putLook(name: String, amount: Float, base: JsonObject) {
        val e = runCatching { pic.call("applyPreset", buildJsonObject { put("name", name); put("edit", base); put("amount", amount) }).jsonObject }.getOrNull() ?: return
        state.made = e
        apply(e)
    }
    // Strength follows the look only while the edit is still what the look made.
    val live = state.chosen != null && state.made == edit && state.base != null
    Column(Modifier.fillMaxSize().verticalScroll(rememberScrollState()).padding(bottom = 8.dp)) {
        Row(Modifier.fillMaxWidth().horizontalScroll(rememberScrollState()).padding(start = 12.dp, end = 12.dp, top = 10.dp, bottom = 10.dp), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
            for (g in groups) Choice(g, on = state.group == g) { state.group = g }
        }
        val listState = rememberLazyListState()
        LaunchedEffect(state.group) { listState.scrollToItem(0) }
        LazyRow(state = listState, contentPadding = PaddingValues(horizontal = 14.dp), horizontalArrangement = Arrangement.spacedBy(12.dp)) {
            items(listOf("Original") + shownLooks.map { it.name }, key = { it }) { name ->
                val on = if (name == "Original") state.chosen == null && edit == JsonObject(Glint.defaultEdit + geometry) else live && state.chosen == name
                Column(
                    Modifier.width(88.dp).clip(RoundedCornerShape(14.dp)).semantics(mergeDescendants = true) { role = Role.Button; contentDescription = "$name look"; selected = on }.clickable {
                        if (name == "Original") {
                            state.chosen = null; state.base = null; state.made = null
                            apply(JsonObject(Glint.defaultEdit + geometry))
                        } else {
                            // Picking another look replaces the last one rather than piling on top of it.
                            val base = if (live) state.base!! else edit
                            state.base = base; state.chosen = name; state.amount = 1f
                            putLook(name, 1f, base)
                        }
                    },
                    horizontalAlignment = Alignment.CenterHorizontally,
                ) {
                    Box(
                        Modifier.size(88.dp).clip(RoundedCornerShape(14.dp)).background(p.soft)
                            .then(if (on) Modifier.border(3.dp, p.accentBg, RoundedCornerShape(14.dp)) else Modifier),
                    ) {
                        thumbs[name]?.let { Image(it.asImageBitmap(), null, contentScale = ContentScale.Crop, modifier = Modifier.fillMaxSize()) }
                    }
                    Text(name, style = MaterialTheme.typography.labelMedium, color = if (on) p.accent else p.ink, maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.padding(top = 6.dp))
                }
            }
        }
        if (live) {
            Spacer(Modifier.height(8.dp))
            EditSlider(
                "${state.chosen} strength", state.amount * 100f, 0f..100f, resetTo = 100f,
                shown = { "${it.roundToInt()} %" }, onStart = onBegin, onEnd = onEnd,
            ) { v -> state.amount = v / 100f; putLook(state.chosen!!, state.amount, state.base!!) }
        }
        Text(
            if (live) "Slide to ease the look in or out. Picking another look swaps it." else "A look replaces the light and color settings and keeps your crop.",
            style = MaterialTheme.typography.bodySmall, color = p.muted, modifier = Modifier.padding(horizontal = 20.dp, vertical = 12.dp),
        )
    }
}

/** How far the picture is zoomed in, and where: scale 1 shows the whole photo. Offset is in screen pixels from centered. */
internal class ZoomState {
    var scale by mutableFloatStateOf(1f)
    var offset by mutableStateOf(Offset.Zero)
    fun reset() { scale = 1f; offset = Offset.Zero }

    /** Pinch by `factor` around `focus` and move by `pan`, in a box of `size`, keeping the picture on screen. */
    fun transform(focus: Offset, pan: Offset, factor: Float, size: IntSize) {
        val center = Offset(size.width / 2f, size.height / 2f)
        val next = (scale * factor).coerceIn(1f, MAX_ZOOM)
        val k = next / scale
        val o = (focus - center) - (focus - center - offset) * k + pan
        val mx = (next - 1f) * size.width / 2f
        val my = (next - 1f) * size.height / 2f
        scale = next
        offset = if (next <= 1.001f) Offset.Zero else Offset(o.x.coerceIn(-mx, mx), o.y.coerceIn(-my, my))
    }
}

private const val MAX_ZOOM = 8f
/** The long side the picture is drawn at while zoomed in. */
private const val ZOOM_EDGE = 3072

/**
 * Pinch with two fingers to zoom and move around; with [onePan], one finger also moves a zoomed-in
 * picture (tools that use single touches, like Heal, keep them). Gestures are read before the
 * picture's own, so a pinch never paints or places a spot.
 */
@Composable
private fun ZoomBox(zoom: ZoomState, onePan: Boolean, content: @Composable () -> Unit) {
    val pan by rememberUpdatedState(onePan)
    Box(
        Modifier.fillMaxSize().clipToBounds().pointerInput(zoom) {
            awaitEachGesture {
                awaitFirstDown(requireUnconsumed = false, pass = PointerEventPass.Initial)
                var moved = Offset.Zero
                var panning = false
                var pinched = false
                while (true) {
                    val ev = awaitPointerEvent(PointerEventPass.Initial)
                    val pressed = ev.changes.count { it.pressed }
                    if (pressed == 0) break
                    if (pressed >= 2) {
                        pinched = true
                        val factor = ev.calculateZoom()
                        val move = ev.calculatePan()
                        val focus = ev.calculateCentroid(useCurrent = true)
                        zoom.transform(focus, move, factor, size)
                        ev.changes.forEach { it.consume() }
                    } else if (pinched) {
                        // Lifting one finger of a pinch shouldn't start a brush stroke with the other.
                        ev.changes.forEach { it.consume() }
                    } else if (pan && zoom.scale > 1.01f) {
                        val ch = ev.changes.first { it.pressed }
                        val d = ch.positionChange()
                        moved += d
                        if (panning || moved.getDistance() > viewConfiguration.touchSlop) {
                            panning = true
                            zoom.transform(Offset(size.width / 2f, size.height / 2f), d, 1f, size)
                            ch.consume()
                        }
                    }
                }
            }
        },
    ) {
        Box(
            Modifier.fillMaxSize().graphicsLayer {
                scaleX = zoom.scale; scaleY = zoom.scale
                translationX = zoom.offset.x; translationY = zoom.offset.y
            },
            contentAlignment = Alignment.Center,
        ) { content() }
    }
}

private data class Aspect(val label: String, val ratio: Float?)

/** Width over height; null is free, 0 the photo's own shape. */
private val ASPECTS = listOf(Aspect("Free", null), Aspect("Original", 0f), Aspect("Square", 1f), Aspect("4:5", 4f / 5f), Aspect("3:2", 3f / 2f), Aspect("16:9", 16f / 9f))

/** Size of the picture after quarter turns, before straightening and crop. */
private fun turned(pic: Picture, e: JsonObject): Pair<Float, Float> {
    val q = (e.num("rot90").toInt() % 2) == 1
    return if (q) pic.height.toFloat() to pic.width.toFloat() else pic.width.toFloat() to pic.height.toFloat()
}

/** The area a crop may use once the picture is straightened: no empty corners. */
private fun bounds(pic: Picture, e: JsonObject): FloatArray {
    val (w, h) = turned(pic, e)
    return runCatching {
        pic.call("inscribed", buildJsonObject { put("w", w); put("h", h); put("angle", e.num("angle")) }).jsonArray.map { it.jsonPrimitive.float }.toFloatArray()
    }.getOrElse { floatArrayOf(0f, 0f, 1f, 1f) }
}

/** The largest centered crop of `ratio` (width over height, in pixels) inside the allowed area. */
private fun centered(pic: Picture, e: JsonObject, ratio: Float): FloatArray {
    val (w, h) = turned(pic, e)
    val b = bounds(pic, e)
    val bw = b[2] * w
    val bh = b[3] * h
    val (cw, ch) = if (bw / bh > ratio) bh * ratio to bh else bw to bw / ratio
    val fw = cw / w
    val fh = ch / h
    return floatArrayOf(b[0] + (b[2] - fw) / 2, b[1] + (b[3] - fh) / 2, fw, fh)
}

/** Keeps a crop inside the allowed area after straightening changes it. */
private fun clamp(pic: Picture, e: JsonObject, c: FloatArray, keepShape: Boolean = false): FloatArray {
    val b = bounds(pic, e)
    var x = c[0]; var y = c[1]; var w = c[2]; var h = c[3]
    if (keepShape) {
        // Shrink both sides by the same amount around the middle, so a square stays square.
        val k = minOf(1f, b[2] / w, b[3] / h)
        x += w * (1 - k) / 2; y += h * (1 - k) / 2; w *= k; h *= k
    }
    w = w.within(minOf(0.05f, b[2]), b[2])
    h = h.within(minOf(0.05f, b[3]), b[3])
    return floatArrayOf(x.within(b[0], b[0] + b[2] - w), y.within(b[1], b[1] + b[3] - h), w, h)
}

/** Like coerceIn, but never throws when rounding leaves the range a hair inside out. */
private fun Float.within(lo: Float, hi: Float): Float = if (hi < lo) (lo + hi) / 2 else coerceIn(lo, hi)

@Composable
private fun CropPanel(pic: Picture, edit: JsonObject, aspect: Aspect?, setAspect: (Aspect?) -> Unit, onBegin: () -> Unit, onEnd: () -> Unit, set: (JsonObject) -> Unit) {
    Row(Modifier.fillMaxWidth().horizontalScroll(rememberScrollState()).padding(start = 12.dp, end = 12.dp, top = 12.dp, bottom = 6.dp), horizontalArrangement = Arrangement.spacedBy(8.dp)) {
        for (a in ASPECTS) {
            Choice(a.label, on = aspect == a || (aspect == null && a.ratio == null && edit.crop() == null)) {
                setAspect(a)
                onBegin()
                val (w, h) = turned(pic, edit)
                val c = when (a.ratio) {
                    null -> null
                    0f -> centered(pic, edit, w / h)
                    else -> centered(pic, edit, a.ratio)
                }
                set(edit.with("crop", c))
                onEnd()
            }
        }
    }
    Row(Modifier.fillMaxWidth().padding(horizontal = 12.dp, vertical = 4.dp), horizontalArrangement = Arrangement.spacedBy(4.dp), verticalAlignment = Alignment.CenterVertically) {
        IconAction(R.drawable.ph_arrow_arc_left, "Turn left") { setAspect(null); onBegin(); set(edit.with("rot90", (edit.num("rot90").toInt() + 3) % 4).with("crop", null)); onEnd() }
        IconAction(R.drawable.ph_arrow_arc_right, "Turn right") { setAspect(null); onBegin(); set(edit.with("rot90", (edit.num("rot90").toInt() + 1) % 4).with("crop", null)); onEnd() }
        IconAction(R.drawable.ph_flip_horizontal, "Flip left to right") { onBegin(); set(edit.with("flip_h", !edit.flag("flip_h"))); onEnd() }
        IconAction(R.drawable.ph_flip_vertical, "Flip upside down") { onBegin(); set(edit.with("flip_v", !edit.flag("flip_v"))); onEnd() }
        Spacer(Modifier.weight(1f))
        Pill("Reset", icon = R.drawable.ph_arrow_counter_clockwise, enabled = GEOMETRY.any { k -> edit[k] != Glint.defaultEdit[k] }) {
            onBegin()
            set(reset(edit, GEOMETRY))
            setAspect(null)
            onEnd()
        }
    }
    EditSlider("Straighten", edit.num("angle"), -45f..45f, step = 0.1f, shown = { "${fmt(it)}°" }, onStart = onBegin, onEnd = onEnd) { v ->
        var e = edit.with("angle", v)
        val c = e.crop() ?: if (abs(v) > 0.01f) {
            // Straightening without a crop would leave empty corners; crop to the picture's own shape.
            val (w, h) = turned(pic, e)
            centered(pic, e, w / h)
        } else null
        e = e.with("crop", c?.let { clamp(pic, e, it, keepShape = true) })
        set(e)
    }
    Text(
        "Drag the frame to move it, or its corners to resize it.",
        style = MaterialTheme.typography.bodySmall, color = sedge.muted, modifier = Modifier.padding(horizontal = 20.dp, vertical = 8.dp),
    )
}

/** The straightened picture with the crop frame over it: drag inside to move, corners to resize. */
@Composable
private fun CropFrame(bitmap: Bitmap, edit: JsonObject, pic: Picture?, aspect: Aspect?, onBegin: () -> Unit, onEnd: () -> Unit, set: (JsonObject) -> Unit) {
    val p = sedge
    BoxWithConstraints(Modifier.fillMaxSize().padding(20.dp), contentAlignment = Alignment.Center) {
        val ratio = bitmap.width.toFloat() / bitmap.height
        Box(Modifier.aspectRatio(ratio, matchHeightConstraintsFirst = maxWidth / maxHeight > ratio)) {
            Image(bitmap.asImageBitmap(), contentDescription = "The photo, straightened, with the crop frame", contentScale = ContentScale.FillBounds, modifier = Modifier.fillMaxSize())
            if (pic == null) return@Box
            val crop = edit.crop() ?: floatArrayOf(0f, 0f, 1f, 1f)
            // The gesture outlives a frame; it must see the settings as they are now.
            val current by rememberUpdatedState(edit)
            val change by rememberUpdatedState(set)
            val shape by rememberUpdatedState(aspect)
            var grab by remember { mutableStateOf(-1) } // 0..3 corners, 4 = move
            var startCrop by remember { mutableStateOf(crop) }
            var moved by remember { mutableStateOf(Offset.Zero) }
            Canvas(
                Modifier.fillMaxSize().semantics { contentDescription = "Crop frame"; stateDescription = "${(crop[2] * 100).toInt()}% wide, ${(crop[3] * 100).toInt()}% tall" }
                    .pointerInput(edit.num("angle"), edit.num("rot90")) {
                        detectDragGestures(
                            onDragStart = { at ->
                                val c = current.crop() ?: floatArrayOf(0f, 0f, 1f, 1f)
                                startCrop = c
                                moved = Offset.Zero
                                val corners = listOf(Offset(c[0], c[1]), Offset(c[0] + c[2], c[1]), Offset(c[0], c[1] + c[3]), Offset(c[0] + c[2], c[1] + c[3]))
                                    .map { Offset(it.x * size.width, it.y * size.height) }
                                val near = corners.indexOfFirst { (it - at).getDistance() < 36.dp.toPx() }
                                grab = if (near >= 0) near else 4
                                onBegin()
                            },
                            onDragEnd = { grab = -1; onEnd() },
                            onDragCancel = { grab = -1; onEnd() },
                        ) { ch, d ->
                            ch.consume()
                            moved += d
                            val dx = moved.x / size.width
                            val dy = moved.y / size.height
                            val c = startCrop
                            val e = current
                            // A chosen shape (Square, 3:2...) holds while a corner is dragged.
                            val (pw, ph) = turned(pic, e)
                            val r = shape?.ratio?.let { if (it == 0f) pw / ph else it }
                            if (r != null && grab in 0..3) {
                                val nw = (c[2] + if (grab == 0 || grab == 2) -dx else dx).coerceAtLeast(0.05f)
                                val nh = nw * pw / (ph * r)
                                val nx = if (grab == 0 || grab == 2) c[0] + c[2] - nw else c[0]
                                val ny = if (grab == 0 || grab == 1) c[1] + c[3] - nh else c[1]
                                change(e.with("crop", clamp(pic, e, floatArrayOf(nx, ny, nw, nh), keepShape = true)))
                                return@detectDragGestures
                            }
                            val next = when (grab) {
                                4 -> floatArrayOf(c[0] + dx, c[1] + dy, c[2], c[3])
                                0 -> floatArrayOf(c[0] + dx, c[1] + dy, c[2] - dx, c[3] - dy)
                                1 -> floatArrayOf(c[0], c[1] + dy, c[2] + dx, c[3] - dy)
                                2 -> floatArrayOf(c[0] + dx, c[1], c[2] - dx, c[3] + dy)
                                else -> floatArrayOf(c[0], c[1], c[2] + dx, c[3] + dy)
                            }
                            change(e.with("crop", clamp(pic, e, next)))
                        }
                    },
            ) {
                val r = Rect(crop[0] * size.width, crop[1] * size.height, (crop[0] + crop[2]) * size.width, (crop[1] + crop[3]) * size.height)
                val shade = Color.Black.copy(alpha = 0.55f)
                drawRect(shade, Offset.Zero, Size(size.width, r.top))
                drawRect(shade, Offset(0f, r.bottom), Size(size.width, size.height - r.bottom))
                drawRect(shade, Offset(0f, r.top), Size(r.left, r.height))
                drawRect(shade, Offset(r.right, r.top), Size(size.width - r.right, r.height))
                drawRect(Color.White, r.topLeft, r.size, style = Stroke(1.5.dp.toPx()))
                // Thirds, to help place things.
                val thin = Stroke(0.75.dp.toPx(), pathEffect = PathEffect.dashPathEffect(floatArrayOf(8f, 8f)))
                for (i in 1..2) {
                    val x = r.left + r.width * i / 3
                    val y = r.top + r.height * i / 3
                    drawLine(Color.White.copy(alpha = 0.6f), Offset(x, r.top), Offset(x, r.bottom), thin.width, pathEffect = thin.pathEffect)
                    drawLine(Color.White.copy(alpha = 0.6f), Offset(r.left, y), Offset(r.right, y), thin.width, pathEffect = thin.pathEffect)
                }
                val k = 18.dp.toPx()
                val w = 3.5.dp.toPx()
                for ((cx, cy, sx, sy) in listOf(listOf(r.left, r.top, 1f, 1f), listOf(r.right, r.top, -1f, 1f), listOf(r.left, r.bottom, 1f, -1f), listOf(r.right, r.bottom, -1f, -1f))) {
                    drawLine(p.accentBg, Offset(cx, cy), Offset(cx + k * sx, cy), w)
                    drawLine(p.accentBg, Offset(cx, cy), Offset(cx, cy + k * sy), w)
                }
            }
        }
    }
}
