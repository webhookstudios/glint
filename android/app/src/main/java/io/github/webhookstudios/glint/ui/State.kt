package io.github.webhookstudios.glint.ui

import io.github.webhookstudios.glint.core.Drafts
import android.content.Context
import android.database.ContentObserver
import android.net.Uri
import android.os.Handler
import android.os.Looper
import android.provider.MediaStore
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateListOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import io.github.webhookstudios.glint.core.Access
import io.github.webhookstudios.glint.core.Album
import io.github.webhookstudios.glint.core.Copies
import io.github.webhookstudios.glint.core.Edits
import io.github.webhookstudios.glint.core.Library
import io.github.webhookstudios.glint.core.Photo
import io.github.webhookstudios.glint.core.Picture
import io.github.webhookstudios.glint.core.SAVE_FOLDER
import io.github.webhookstudios.glint.core.Saves
import io.github.webhookstudios.glint.core.Settings
import kotlinx.coroutines.CoroutineScope
import kotlinx.coroutines.Job
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.serialization.json.JsonObject

enum class Tab(val label: String) { Photos("Photos"), Albums("Albums"), Favorites("Favorites") }

/** What fills the screen, on top of the library. Back pops one. */
sealed interface Screen {
    data class InAlbum(val album: Album) : Screen
    /** The photos the viewer swipes through, which photo, and what the list was. */
    data class Viewer(val photos: List<Photo>, val start: Int) : Screen
    data class Editor(val photo: Photo) : Screen
    /** A picture another app asked Glint to open or edit. */
    data class Outside(val uri: Uri, val mime: String?, val edit: Boolean) : Screen
    /** Edited copies next to the photos they came from. */
    data object Edited : Screen
    data class Collage(val photos: List<Photo>) : Screen
    data object Settings : Screen
    data object NotYet : Screen
}

class AppState(private val context: Context, private val scope: CoroutineScope) {
    var settings by mutableStateOf(Settings.load(context))
        private set
    var access by mutableStateOf(Library.access(context))
        private set
    var photos by mutableStateOf<List<Photo>>(emptyList())
        private set
    var loading by mutableStateOf(true)
        private set
    var tab by mutableStateOf(Tab.Photos)
    val stack = mutableStateListOf<Screen>()

    /** A short message along the bottom ("Saved to Pictures/Glint"). */
    var toast by mutableStateOf<String?>(null)
    private var toastJob: Job? = null

    /** An edit copied with "Copy edit", ready to paste onto other photos. */
    var copied by mutableStateOf<JsonObject?>(null)

    /** While edited copies are being made for several photos: how many are done, of how many. */
    var pasting by mutableStateOf<Pair<Int, Int>?>(null)
        private set

    /** Saves an edited copy of each photo with the copied edit; each keeps its own turn and crop. */
    fun pasteTo(targets: List<Photo>) {
        val look = copied ?: return
        if (pasting != null || targets.isEmpty()) return
        scope.launch {
            var done = 0
            var failed = 0
            pasting = 0 to targets.size
            for (ph in targets) {
                try {
                    val own = Edits.get(context, ph)
                    val e = withGeometry(look, own)
                    val pic = Picture.open(context, ph.uri, ph.name, ph.mime)
                    try {
                        Saves.saveCopy(context, ph, pic.jpeg(e, settings.quality))
                        Edits.put(context, ph, e)
                    } finally {
                        pic.close()
                    }
                } catch (_: Exception) {
                    failed++
                }
                done++
                pasting = done to targets.size
            }
            pasting = null
            val ok = targets.size - failed
            say(
                when {
                    failed == 0 -> "Saved ${plural(ok, "edited copy", "edited copies")} to ${SAVE_FOLDER.trimEnd('/')}."
                    ok == 0 -> "Glint couldn't save the copies."
                    else -> "Saved ${plural(ok, "edited copy", "edited copies")}; ${plural(failed, "photo", "photos")} couldn't be opened."
                },
            )
        }
    }

    val albums get() = Library.albums(photos)

    /** Glint's edited copies, newest first, each with the photo it was made from when that's still here. */
    val edited: List<Pair<Photo?, Photo>>
        get() {
            val folder = SAVE_FOLDER.trimEnd('/')
            val (copies, others) = photos.partition { it.folder.trimEnd('/').equals(folder, ignoreCase = true) }
            val byId = photos.associateBy { it.id }
            val links = Copies.all(context)
            val byName = others.groupBy { it.name.substringBeforeLast('.') }
            val suffix = Regex("-edited( ?\\(\\d+\\))?$")
            return copies.map { c ->
                val original = links[c.id]?.let { byId[it] } ?: byName[c.name.substringBeforeLast('.').replace(suffix, "")]?.firstOrNull()
                original to c
            }
        }
    val favorites get() = photos.filter { it.favorite }

    fun say(text: String) {
        toast = text
        toastJob?.cancel()
        toastJob = scope.launch {
            delay(3500)
            toast = null
        }
    }

    fun change(s: Settings) {
        settings = s
        s.save(context)
    }

    fun open(s: Screen) {
        stack += s
    }

    fun back(): Boolean {
        if (stack.isEmpty()) return false
        stack.removeAt(stack.lastIndex)
        return true
    }

    private var loadJob: Job? = null
    private var draftChecked = false

    fun reload() {
        access = Library.access(context)
        if (access == Access.None) {
            photos = emptyList()
            loading = false
            return
        }
        loadJob?.cancel()
        loadJob = scope.launch {
            val list = runCatching { Library.photos(context) }.getOrElse { emptyList() }
            photos = list
            loading = false
            // Back in the editor after Android closed Glint with an edit unsaved: once, on the first load.
            if (!draftChecked) {
                draftChecked = true
                Drafts.load(context)?.let { (id, _) ->
                    val ph = list.firstOrNull { it.id == id }
                    if (ph == null) Drafts.clear(context)
                    else if (stack.none { it is Screen.Editor }) {
                        open(Screen.Editor(ph))
                        say("Glint kept your unsaved edit to this photo.")
                    }
                }
            }
            // Keep open screens pointing at the fresh photos (favorites change, copies appear).
            val byId = list.associateBy { it.id }
            for (i in stack.indices.reversed()) {
                val s = stack[i]
                if (s is Screen.Editor) byId[s.photo.id]?.let { stack[i] = s.copy(photo = it) }
                if (s is Screen.Viewer && s.photos.any { it.id > 0 }) {
                    // Drop photos that were moved to the trash; keep the place on the one shown.
                    val fresh = s.photos.mapNotNull { byId[it.id] }
                    if (fresh.isEmpty()) stack.removeAt(i)
                    else if (fresh != s.photos) {
                        val at = s.photos.getOrNull(s.start)?.id
                        stack[i] = Screen.Viewer(fresh, fresh.indexOfFirst { it.id == at }.coerceAtLeast(0))
                    }
                }
            }
        }
    }

    /** Reloads when photos are added, changed or removed anywhere on the phone. */
    val observer = object : ContentObserver(Handler(Looper.getMainLooper())) {
        private var pending: Job? = null
        override fun onChange(selfChange: Boolean) {
            pending?.cancel()
            pending = scope.launch {
                delay(400)
                reload()
            }
        }
    }

    fun watch() = context.contentResolver.registerContentObserver(MediaStore.Images.Media.EXTERNAL_CONTENT_URI, true, observer)
    fun unwatch() = context.contentResolver.unregisterContentObserver(observer)
}

/**
 * `look`'s settings with the turn and crop of `own` (or none). Spots and brush strokes belong to
 * the picture they were made on, so the photo keeps its own and the copied ones stay behind.
 */
fun withGeometry(look: JsonObject, own: JsonObject?): JsonObject = runCatching {
    io.github.webhookstudios.glint.core.Glint.call(
        "withGeometry",
        JsonObject(mapOf("look" to look, "edit" to (own ?: io.github.webhookstudios.glint.core.Glint.defaultEdit))),
    ) as JsonObject
}.getOrElse { look }

fun plural(n: Int, one: String, many: String) = "$n ${if (n == 1) one else many}"
