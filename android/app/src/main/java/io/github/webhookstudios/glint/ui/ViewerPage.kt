package io.github.webhookstudios.glint.ui

import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.IntentSenderRequest
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.foundation.background
import androidx.compose.foundation.gestures.awaitEachGesture
import androidx.compose.foundation.gestures.awaitFirstDown
import androidx.compose.foundation.gestures.calculatePan
import androidx.compose.foundation.gestures.calculateZoom
import androidx.compose.foundation.gestures.detectTapGestures
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.navigationBarsPadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.pager.HorizontalPager
import androidx.compose.foundation.pager.rememberPagerState
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.ModalBottomSheet
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.CompositionLocalProvider
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.graphics.Brush
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.graphics.graphicsLayer
import androidx.compose.ui.input.pointer.pointerInput
import androidx.compose.ui.input.pointer.positionChanged
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.unit.dp
import androidx.exifinterface.media.ExifInterface
import coil3.compose.AsyncImage
import coil3.request.ImageRequest
import io.github.webhookstudios.glint.R
import io.github.webhookstudios.glint.core.Library
import io.github.webhookstudios.glint.core.Photo
import io.github.webhookstudios.glint.core.Saves
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import java.time.Instant
import java.time.ZoneId
import java.time.format.DateTimeFormatter
import java.time.format.FormatStyle

private val whenFormat = DateTimeFormatter.ofLocalizedDateTime(FormatStyle.MEDIUM, FormatStyle.SHORT)

@Composable
fun ViewerPage(s: AppState, photos: List<Photo>, start: Int) {
    val context = LocalContext.current
    val pager = rememberPagerState(initialPage = start.coerceIn(0, (photos.size - 1).coerceAtLeast(0))) { photos.size }
    var chrome by remember { mutableStateOf(true) }
    var zoomed by remember { mutableStateOf(false) }
    var info by remember { mutableStateOf<Photo?>(null) }
    val confirm = rememberLauncherForActivityResult(ActivityResultContracts.StartIntentSenderForResult()) { s.reload() }
    if (photos.isEmpty()) {
        LaunchedEffect(Unit) { s.back() }
        return
    }
    // The photo as the library knows it now (a favorite may have just changed).
    val shown = photos[pager.currentPage.coerceIn(photos.indices)].let { ph -> s.photos.firstOrNull { it.id == ph.id } ?: ph }

    Box(Modifier.fillMaxSize().background(Color.Black)) {
        HorizontalPager(pager, userScrollEnabled = !zoomed, beyondViewportPageCount = 1, key = { photos[it].id }) { i ->
            ZoomImage(
                photos[i],
                onTap = { chrome = !chrome },
                onZoom = { if (i == pager.currentPage) zoomed = it },
            )
        }
        CompositionLocalProvider(androidx.compose.material3.LocalContentColor provides Color.White) {
            AnimatedVisibility(chrome, enter = fadeIn(), exit = fadeOut(), modifier = Modifier.align(Alignment.TopCenter)) {
                Row(
                    Modifier.fillMaxWidth().background(Brush.verticalGradient(listOf(Color.Black.copy(alpha = 0.55f), Color.Transparent))).statusBarsPadding().padding(6.dp),
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    IconAction(R.drawable.ph_arrow_left, "Back") { s.back() }
                    Column(Modifier.weight(1f).padding(start = 4.dp)) {
                        Text(Instant.ofEpochMilli(shown.taken).atZone(ZoneId.systemDefault()).format(whenFormat), style = MaterialTheme.typography.titleSmall)
                        if (photos.size > 1) Text("${pager.currentPage + 1} of ${photos.size}", style = MaterialTheme.typography.bodySmall, color = Color.White.copy(alpha = 0.75f))
                    }
                    IconAction(R.drawable.ph_info, "Details") { info = shown }
                }
            }
            AnimatedVisibility(chrome, enter = fadeIn(), exit = fadeOut(), modifier = Modifier.align(Alignment.BottomCenter)) {
                Row(
                    Modifier.fillMaxWidth().background(Brush.verticalGradient(listOf(Color.Transparent, Color.Black.copy(alpha = 0.6f)))).navigationBarsPadding().padding(horizontal = 12.dp, vertical = 10.dp),
                    horizontalArrangement = Arrangement.SpaceEvenly,
                    verticalAlignment = Alignment.CenterVertically,
                ) {
                    IconAction(R.drawable.ph_share_network, "Share") { context.startActivity(Saves.shareOriginals(listOf(shown))) }
                    if (Library.favoritesWork && shown.id > 0) {
                        IconAction(if (shown.favorite) R.drawable.ph_heart_fill else R.drawable.ph_heart, if (shown.favorite) "Remove from favorites" else "Add to favorites") {
                            Library.favoriteRequest(context, listOf(shown), !shown.favorite)?.let { confirm.launch(IntentSenderRequest.Builder(it.intentSender).build()) }
                        }
                    }
                    Pill("Edit", filled = true, icon = R.drawable.ph_sliders_horizontal) { s.open(Screen.Editor(shown)) }
                    if (Library.favoritesWork && shown.id > 0) {
                        IconAction(R.drawable.ph_trash, "Move to trash") {
                            Library.trashRequest(context, listOf(shown))?.let { confirm.launch(IntentSenderRequest.Builder(it.intentSender).build()) }
                        }
                    }
                }
            }
        }
    }
    info?.let { ph -> DetailsSheet(ph) { info = null } }
}

/** One photo that pinches and double-taps to zoom, and pans while zoomed. */
@Composable
private fun ZoomImage(photo: Photo, onTap: () -> Unit, onZoom: (Boolean) -> Unit) {
    val context = LocalContext.current
    var scale by remember { mutableFloatStateOf(1f) }
    var offset by remember { mutableStateOf(Offset.Zero) }
    fun set(k: Float, o: Offset) {
        scale = k.coerceIn(1f, 6f)
        offset = if (scale == 1f) Offset.Zero else o
        onZoom(scale > 1.01f)
    }
    Box(
        Modifier
            .fillMaxSize()
            .semantics { contentDescription = "Photo. Double-tap and hold, then drag, to zoom." }
            .pointerInput(photo.id) {
                detectTapGestures(
                    onTap = { onTap() },
                    onDoubleTap = { at ->
                        if (scale > 1.01f) set(1f, Offset.Zero)
                        else {
                            val k = 2.5f
                            val c = Offset(size.width / 2f, size.height / 2f)
                            set(k, (c - at) * (k - 1))
                        }
                    },
                )
            }
            .pointerInput(photo.id) {
                awaitEachGesture {
                    awaitFirstDown(requireUnconsumed = false)
                    do {
                        val e = awaitPointerEvent()
                        val zoom = e.calculateZoom()
                        val pan = e.calculatePan()
                        val two = e.changes.size > 1
                        // One finger only pans when zoomed in; otherwise the swipe belongs to the pager.
                        if (two || scale > 1.01f) {
                            val k = (scale * zoom).coerceIn(1f, 6f)
                            val maxX = (k - 1) * size.width / 2
                            val maxY = (k - 1) * size.height / 2
                            val o = offset * (k / scale) + pan
                            set(k, Offset(o.x.coerceIn(-maxX, maxX), o.y.coerceIn(-maxY, maxY)))
                            e.changes.forEach { if (it.positionChanged()) it.consume() }
                        }
                    } while (e.changes.any { it.pressed })
                }
            },
        contentAlignment = Alignment.Center,
    ) {
        AsyncImage(
            model = remember(photo.uri) { ImageRequest.Builder(context).data(photo.uri).size(2560).build() },
            contentDescription = null,
            contentScale = ContentScale.Fit,
            modifier = Modifier.fillMaxSize().graphicsLayer { scaleX = scale; scaleY = scale; translationX = offset.x; translationY = offset.y },
        )
    }
}

@Composable
private fun DetailsSheet(photo: Photo, onClose: () -> Unit) {
    val context = LocalContext.current
    var lines by remember(photo.id) { mutableStateOf<List<Pair<String, String>>>(emptyList()) }
    LaunchedEffect(photo.id) {
        lines = withContext(Dispatchers.IO) {
            val out = mutableListOf<Pair<String, String>>()
            out += "Taken" to Instant.ofEpochMilli(photo.taken).atZone(ZoneId.systemDefault()).format(whenFormat)
            out += "Name" to photo.name
            if (photo.width > 0) out += "Size" to "${photo.width} × ${photo.height} · ${"%.1f".format(photo.width * photo.height / 1e6)} MP · ${mb(photo.bytes)}"
            if (photo.folder.isNotBlank()) out += "Folder" to photo.folder.trimEnd('/')
            runCatching {
                context.contentResolver.openInputStream(photo.uri)?.use { ExifInterface(it) }
            }.getOrNull()?.let { x ->
                val camera = listOfNotNull(x.getAttribute(ExifInterface.TAG_MAKE), x.getAttribute(ExifInterface.TAG_MODEL)).joinToString(" ").trim()
                if (camera.isNotBlank()) out += "Camera" to camera
                val shot = listOfNotNull(
                    x.getAttributeDouble(ExifInterface.TAG_F_NUMBER, 0.0).takeIf { it > 0 }?.let { "f/" + "%.1f".format(it).removeSuffix(".0") },
                    x.getAttributeDouble(ExifInterface.TAG_EXPOSURE_TIME, 0.0).takeIf { it > 0 }?.let { if (it >= 1) "${"%.1f".format(it).removeSuffix(".0")} s" else "1/${(1 / it).toInt()} s" },
                    x.getAttribute(ExifInterface.TAG_PHOTOGRAPHIC_SENSITIVITY)?.let { "ISO $it" },
                    x.getAttributeDouble(ExifInterface.TAG_FOCAL_LENGTH, 0.0).takeIf { it > 0 }?.let { "${"%.0f".format(it)} mm" },
                ).joinToString(" · ")
                if (shot.isNotBlank()) out += "Exposure" to shot
                x.latLong?.let { (lat, lon) -> out += "Place" to "%.4f, %.4f".format(lat, lon) }
            }
            out
        }
    }
    ModalBottomSheet(onDismissRequest = onClose, containerColor = sedge.popover) {
        Text("Details", style = MaterialTheme.typography.titleLarge, modifier = Modifier.padding(horizontal = 20.dp, vertical = 6.dp))
        for ((k, v) in lines) {
            Column(Modifier.fillMaxWidth().semantics(mergeDescendants = true) {}.padding(horizontal = 20.dp, vertical = 8.dp)) {
                Text(k, style = MaterialTheme.typography.labelMedium, color = sedge.muted)
                Text(v, style = MaterialTheme.typography.bodyLarge)
            }
        }
        androidx.compose.foundation.layout.Spacer(Modifier.padding(bottom = 24.dp))
    }
}

private fun mb(bytes: Long) = if (bytes >= 1_000_000) "%.1f MB".format(bytes / 1e6) else "${bytes / 1000} KB"
