package io.github.webhookstudios.glint.ui

import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.IntentSenderRequest
import androidx.activity.result.contract.ActivityResultContracts
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.combinedClickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxHeight
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.statusBarsPadding
import androidx.compose.foundation.lazy.grid.GridCells
import androidx.compose.foundation.lazy.grid.GridItemSpan
import androidx.compose.foundation.lazy.grid.LazyVerticalGrid
import androidx.compose.foundation.lazy.grid.items
import androidx.compose.foundation.shape.CircleShape
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.AlertDialog
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.TextButton
import androidx.compose.material3.Text
import androidx.compose.runtime.Composable
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.layout.ContentScale
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.semantics.contentDescription
import androidx.compose.ui.semantics.semantics
import androidx.compose.ui.semantics.stateDescription
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import coil3.compose.AsyncImage
import coil3.request.ImageRequest
import coil3.request.crossfade
import io.github.webhookstudios.glint.R
import io.github.webhookstudios.glint.core.Access
import io.github.webhookstudios.glint.core.Album
import io.github.webhookstudios.glint.core.Library
import io.github.webhookstudios.glint.core.Photo
import io.github.webhookstudios.glint.core.Saves
import java.time.LocalDate
import java.time.format.DateTimeFormatter
import java.time.format.FormatStyle

private val monthFormat = DateTimeFormatter.ofPattern("MMMM yyyy")
private val dayFormat = DateTimeFormatter.ofLocalizedDate(FormatStyle.MEDIUM)

/** A square thumbnail from MediaStore, loaded at the size it is shown. */
@Composable
fun Thumb(photo: Photo, modifier: Modifier = Modifier, edge: Int = 320) {
    val context = LocalContext.current
    AsyncImage(
        model = remember(photo.uri, edge) { ImageRequest.Builder(context).data(photo.uri).size(edge).crossfade(true).build() },
        contentDescription = null,
        contentScale = ContentScale.Crop,
        modifier = modifier.background(sedge.soft),
    )
}

@Composable
private fun TopBar(title: String, onBack: (() -> Unit)? = null, actions: @Composable () -> Unit = {}) {
    Row(Modifier.fillMaxWidth().statusBarsPadding().height(60.dp).padding(horizontal = 6.dp), verticalAlignment = Alignment.CenterVertically) {
        if (onBack != null) IconAction(R.drawable.ph_arrow_left, "Back", onClick = onBack) else Spacer(Modifier.size(14.dp))
        Text(title, style = MaterialTheme.typography.headlineSmall, maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.weight(1f).padding(start = 4.dp))
        actions()
    }
}

/** Photos in a grid by month. Long-press to choose several to share, favorite or remove. */
@Composable
fun PhotosPage(s: AppState, photos: List<Photo>, title: String, empty: String, onBack: (() -> Unit)? = null) {
    val p = sedge
    val context = LocalContext.current
    var chosen by remember { mutableStateOf(setOf<Long>()) }
    val choosing = chosen.isNotEmpty()
    val picks = photos.filter { it.id in chosen }
    var pasteAsk by remember { mutableStateOf(false) }
    val ask = rememberLauncherForActivityResult(ActivityResultContracts.RequestMultiplePermissions()) { s.reload() }
    val confirm = rememberLauncherForActivityResult(ActivityResultContracts.StartIntentSenderForResult()) { r ->
        if (r.resultCode == android.app.Activity.RESULT_OK) chosen = emptySet()
        s.reload()
    }
    if (pasteAsk) {
        AlertDialog(
            onDismissRequest = { pasteAsk = false },
            containerColor = p.popover,
            title = { Text("Paste edit to ${plural(picks.size, "photo", "photos")}?") },
            text = { Text("Glint saves a new edited copy of each one in ${io.github.webhookstudios.glint.core.SAVE_FOLDER.trimEnd('/')}. Each keeps its own crop, and the originals stay as they are.") },
            confirmButton = { TextButton(onClick = { pasteAsk = false; s.pasteTo(picks); chosen = emptySet() }) { Text("Save copies", color = p.accent) } },
            dismissButton = { TextButton(onClick = { pasteAsk = false }) { Text("Cancel", color = p.ink) } },
        )
    }
    Column(Modifier.fillMaxSize()) {
        if (choosing) {
            TopBar("${chosen.size} chosen", onBack = { chosen = emptySet() }) {
                IconAction(R.drawable.ph_share_network, "Share") { context.startActivity(Saves.shareOriginals(picks)) }
                if (picks.size >= io.github.webhookstudios.glint.core.Collage.MIN) IconAction(R.drawable.ph_layout, "Make a collage") {
                    if (picks.size > io.github.webhookstudios.glint.core.Collage.MAX) s.say("A collage takes up to ${io.github.webhookstudios.glint.core.Collage.MAX} photos. You've chosen ${picks.size}.")
                    else { s.open(Screen.Collage(picks)); chosen = emptySet() }
                }
                if (s.copied != null) IconAction(R.drawable.ph_clipboard_text, "Paste edit", enabled = s.pasting == null) { pasteAsk = true }
                if (Library.favoritesWork) {
                    val allFav = picks.all { it.favorite }
                    IconAction(if (allFav) R.drawable.ph_heart_fill else R.drawable.ph_heart, if (allFav) "Remove from favorites" else "Add to favorites") {
                        Library.favoriteRequest(context, picks, !allFav)?.let { confirm.launch(IntentSenderRequest.Builder(it.intentSender).build()) }
                    }
                    IconAction(R.drawable.ph_trash, "Move to trash") {
                        Library.trashRequest(context, picks)?.let { confirm.launch(IntentSenderRequest.Builder(it.intentSender).build()) }
                    }
                }
            }
        } else {
            TopBar(title, onBack) { IconAction(R.drawable.ph_gear_six, "Settings") { s.open(Screen.Settings) } }
        }
        s.pasting?.let { (done, all) ->
            Notice("Saving edited copies… $done of $all")
        }
        if (s.access == Access.Some) {
            Notice("Glint can see only the photos you picked.", action = "Choose more") { ask.launch(Library.permissions) }
        }
        if (photos.isEmpty()) {
            Box(Modifier.fillMaxSize().padding(32.dp), contentAlignment = Alignment.Center) {
                Text(empty, style = MaterialTheme.typography.bodyLarge, color = p.muted)
            }
            return
        }
        val groups = remember(photos) { photos.groupBy { it.day.withDayOfMonth(1) } }
        val today = LocalDate.now()
        LazyVerticalGrid(
            columns = GridCells.Adaptive(104.dp),
            contentPadding = PaddingValues(start = 2.dp, end = 2.dp, bottom = 16.dp),
            horizontalArrangement = Arrangement.spacedBy(2.dp),
            verticalArrangement = Arrangement.spacedBy(2.dp),
            modifier = Modifier.fillMaxSize(),
        ) {
            for ((month, list) in groups) {
                item(key = "m$month", span = { GridItemSpan(maxLineSpan) }, contentType = "head") {
                    val label = if (month.year == today.year && month.month == today.month) "This month" else month.format(monthFormat)
                    Text(label, style = MaterialTheme.typography.titleMedium, modifier = Modifier.padding(start = 14.dp, top = 18.dp, bottom = 8.dp))
                }
                items(list, key = { it.id }, contentType = { "photo" }) { ph ->
                    val on = ph.id in chosen
                    Box(
                        Modifier
                            .aspectRatio(1f)
                            .semantics {
                                contentDescription = "Photo, ${ph.day.format(dayFormat)}" + if (ph.favorite) ", favorite" else ""
                                if (choosing) stateDescription = if (on) "Chosen" else "Not chosen"
                            }
                            .combinedClickable(
                                onClickLabel = if (choosing) "Choose" else "Open",
                                onLongClickLabel = "Choose several",
                                onLongClick = { chosen = chosen + ph.id },
                            ) {
                                if (choosing) chosen = if (on) chosen - ph.id else chosen + ph.id
                                else s.open(Screen.Viewer(photos, photos.indexOf(ph)))
                            },
                    ) {
                        Thumb(ph, Modifier.fillMaxSize().then(if (on) Modifier.padding(10.dp).clip(RoundedCornerShape(10.dp)) else Modifier))
                        if (ph.favorite && !choosing) Ico(R.drawable.ph_heart_fill, null, Modifier.align(Alignment.BottomStart).padding(6.dp), tint = Color.White, size = 16.dp)
                        if (choosing) {
                            Box(
                                Modifier.align(Alignment.TopStart).padding(6.dp).size(22.dp).clip(CircleShape)
                                    .background(if (on) p.accentBg else Color.Black.copy(alpha = 0.25f)).border(2.dp, Color.White, CircleShape),
                                contentAlignment = Alignment.Center,
                            ) { if (on) Ico(R.drawable.ph_check, null, tint = p.accentFg, size = 14.dp) }
                        }
                    }
                }
            }
        }
    }
}

@Composable
fun AlbumsPage(s: AppState) {
    val p = sedge
    val albums = remember(s.photos) { s.albums }
    val edited = remember(s.photos) { s.edited }
    Column(Modifier.fillMaxSize()) {
        TopBar("Albums") { IconAction(R.drawable.ph_gear_six, "Settings") { s.open(Screen.Settings) } }
        if (albums.isEmpty()) {
            Box(Modifier.fillMaxSize().padding(32.dp), contentAlignment = Alignment.Center) { Text("No albums yet.", color = p.muted) }
            return
        }
        LazyVerticalGrid(
            columns = GridCells.Adaptive(150.dp),
            contentPadding = PaddingValues(14.dp),
            horizontalArrangement = Arrangement.spacedBy(14.dp),
            verticalArrangement = Arrangement.spacedBy(18.dp),
        ) {
            if (edited.isNotEmpty()) item(key = "edited") {
                val n = edited.size
                Column(Modifier.semantics(mergeDescendants = true) {}.combinedClickable(onClickLabel = "Open edited photos") { s.open(Screen.Edited) }) {
                    Row(Modifier.fillMaxWidth().aspectRatio(1f).clip(RoundedCornerShape(16.dp))) {
                        val (before, after) = edited.first()
                        if (before != null) Thumb(before, Modifier.weight(1f).fillMaxHeight(), edge = 320)
                        Thumb(after, Modifier.weight(1f).fillMaxHeight(), edge = 320)
                    }
                    Text("Edited", style = MaterialTheme.typography.titleSmall, modifier = Modifier.padding(top = 8.dp, start = 2.dp))
                    Text(if (n == 1) "1 copy, with its original" else "$n copies, with their originals", style = MaterialTheme.typography.bodySmall, color = p.muted, maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.padding(start = 2.dp))
                }
            }
            items(albums, key = { it.id }) { a ->
                Column(Modifier.semantics(mergeDescendants = true) {}.combinedClickable(onClickLabel = "Open album") { s.open(Screen.InAlbum(a)) }) {
                    Thumb(a.cover, Modifier.fillMaxWidth().aspectRatio(1f).clip(RoundedCornerShape(16.dp)), edge = 480)
                    Text(a.name, style = MaterialTheme.typography.titleSmall, maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.padding(top = 8.dp, start = 2.dp))
                    Text(if (a.count == 1) "1 photo" else "${a.count} photos", style = MaterialTheme.typography.bodySmall, color = p.muted, modifier = Modifier.padding(start = 2.dp))
                }
            }
        }
    }
}

@Composable
fun AlbumPage(s: AppState, album: Album) {
    val photos = remember(s.photos, album.id) { s.photos.filter { it.albumId == album.id } }
    PhotosPage(s, photos, title = album.name, empty = "This album is empty.", onBack = { s.back() })
}

/** Each edited copy beside the photo it came from. Tap a pair to swipe between them full screen. */
@Composable
fun EditedPage(s: AppState) {
    val p = sedge
    val pairs = remember(s.photos) { s.edited }
    Column(Modifier.fillMaxSize()) {
        TopBar("Edited", onBack = { s.back() })
        if (pairs.isEmpty()) {
            Box(Modifier.fillMaxSize().padding(32.dp), contentAlignment = Alignment.Center) {
                Text("Photos you edit and save show up here, next to their originals.", style = MaterialTheme.typography.bodyLarge, color = p.muted)
            }
            return
        }
        LazyVerticalGrid(
            columns = GridCells.Adaptive(320.dp),
            contentPadding = PaddingValues(14.dp),
            horizontalArrangement = Arrangement.spacedBy(14.dp),
            verticalArrangement = Arrangement.spacedBy(20.dp),
        ) {
            items(pairs, key = { it.second.id }) { (before, after) ->
                val name = before?.name ?: after.name
                Column(
                    Modifier
                        .semantics(mergeDescendants = true) { contentDescription = if (before != null) "Edited copy of $name, beside the original" else "Edited copy $name; the original is no longer on the phone" }
                        .combinedClickable(onClickLabel = "Compare full screen") {
                            s.open(if (before != null) Screen.Viewer(listOf(before, after), 1) else Screen.Viewer(listOf(after), 0))
                        },
                ) {
                    Row(Modifier.fillMaxWidth(), horizontalArrangement = Arrangement.spacedBy(6.dp)) {
                        for ((ph, label) in listOf(before to "Before", after to "After")) {
                            Column(Modifier.weight(1f)) {
                                if (ph != null) Thumb(ph, Modifier.fillMaxWidth().aspectRatio(1f).clip(RoundedCornerShape(14.dp)), edge = 480)
                                else Box(Modifier.fillMaxWidth().aspectRatio(1f).clip(RoundedCornerShape(14.dp)).background(p.tint), contentAlignment = Alignment.Center) {
                                    Text("Original removed", style = MaterialTheme.typography.bodySmall, color = p.muted)
                                }
                                Text(label, style = MaterialTheme.typography.labelMedium, color = p.muted, modifier = Modifier.padding(top = 6.dp, start = 2.dp))
                            }
                        }
                    }
                    Text(name, style = MaterialTheme.typography.bodyMedium, maxLines = 1, overflow = TextOverflow.Ellipsis, modifier = Modifier.padding(top = 2.dp, start = 2.dp))
                }
            }
        }
    }
}
