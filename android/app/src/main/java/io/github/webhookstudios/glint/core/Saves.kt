package io.github.webhookstudios.glint.core

import android.content.ContentValues
import android.content.Context
import android.content.Intent
import android.net.Uri
import android.provider.MediaStore
import androidx.core.content.FileProvider
import androidx.exifinterface.media.ExifInterface
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.buildJsonObject
import kotlinx.serialization.json.jsonObject
import kotlinx.serialization.json.put
import java.io.File

/** The person's choices, kept between visits. */
data class Settings(
    val theme: String = "sedge",
    /** system, light or dark */
    val scheme: String = "system",
    /** Glint has no accent picker; the theme's own accent is used. */
    val accent: String = "",
    /** JPEG quality for saved and shared copies. */
    val quality: Int = 92,
) {
    companion object {
        fun load(context: Context): Settings {
            val p = context.getSharedPreferences("settings", Context.MODE_PRIVATE)
            return Settings(p.getString("theme", "sedge")!!, p.getString("scheme", "system")!!, "", p.getInt("quality", 92))
        }
    }

    fun save(context: Context) {
        context.getSharedPreferences("settings", Context.MODE_PRIVATE).edit()
            .putString("theme", theme).putString("scheme", scheme).putInt("quality", quality).apply()
    }
}

/** Where edited copies go, inside the phone's Pictures folder. */
const val SAVE_FOLDER = "Pictures/Glint/"

object Saves {
    /** EXIF details carried from the original to the edited copy. The picture is already upright. */
    private val KEEP = listOf(
        ExifInterface.TAG_DATETIME_ORIGINAL, ExifInterface.TAG_OFFSET_TIME_ORIGINAL, ExifInterface.TAG_SUBSEC_TIME_ORIGINAL,
        ExifInterface.TAG_MAKE, ExifInterface.TAG_MODEL, ExifInterface.TAG_LENS_MAKE, ExifInterface.TAG_LENS_MODEL,
        ExifInterface.TAG_F_NUMBER, ExifInterface.TAG_EXPOSURE_TIME, ExifInterface.TAG_PHOTOGRAPHIC_SENSITIVITY,
        ExifInterface.TAG_FOCAL_LENGTH, ExifInterface.TAG_FOCAL_LENGTH_IN_35MM_FILM, ExifInterface.TAG_FLASH,
        ExifInterface.TAG_GPS_LATITUDE, ExifInterface.TAG_GPS_LATITUDE_REF, ExifInterface.TAG_GPS_LONGITUDE,
        ExifInterface.TAG_GPS_LONGITUDE_REF, ExifInterface.TAG_GPS_ALTITUDE, ExifInterface.TAG_GPS_ALTITUDE_REF,
        ExifInterface.TAG_ARTIST, ExifInterface.TAG_COPYRIGHT,
    )

    private fun copyName(original: String): String {
        val base = original.substringBeforeLast('.').ifBlank { "Photo" }
        return "$base-edited.jpg"
    }

    /**
     * Saves the edited picture as a new JPEG in Pictures/Glint. The original is never touched.
     * Returns the new photo's address.
     */
    suspend fun saveCopy(context: Context, photo: Photo, jpeg: ByteArray): Uri = withContext(Dispatchers.IO) {
        val r = context.contentResolver
        val values = ContentValues().apply {
            put(MediaStore.Images.Media.DISPLAY_NAME, copyName(photo.name))
            put(MediaStore.Images.Media.MIME_TYPE, "image/jpeg")
            put(MediaStore.Images.Media.RELATIVE_PATH, SAVE_FOLDER)
            // Sorts next to the original in the library.
            put(MediaStore.Images.Media.DATE_TAKEN, photo.taken)
            put(MediaStore.Images.Media.IS_PENDING, 1)
        }
        val uri = r.insert(MediaStore.Images.Media.getContentUri(MediaStore.VOLUME_EXTERNAL_PRIMARY), values)
            ?: throw GlintError("Android didn't let Glint save the copy.")
        try {
            r.openOutputStream(uri)?.use { it.write(jpeg) } ?: throw GlintError("Android didn't let Glint save the copy.")
            copyDetails(context, photo.uri, uri)
            r.update(uri, ContentValues().apply { put(MediaStore.Images.Media.IS_PENDING, 0) }, null, null)
            if (photo.id > 0) Copies.put(context, android.content.ContentUris.parseId(uri), photo.id)
        } catch (e: Exception) {
            r.delete(uri, null, null)
            throw if (e is GlintError) e else GlintError("Glint couldn't save the copy. (${e.message})")
        }
        uri
    }

    private fun copyDetails(context: Context, from: Uri, to: Uri) {
        val r = context.contentResolver
        val source = try {
            // Without the original's place Android hides the location; asking for it keeps it in the copy.
            val withPlace = try { MediaStore.setRequireOriginal(from) } catch (_: Exception) { from }
            r.openInputStream(withPlace)?.use { ExifInterface(it) }
        } catch (_: Exception) {
            null
        } ?: return
        r.openFileDescriptor(to, "rw")?.use { fd ->
            val exif = ExifInterface(fd.fileDescriptor)
            for (tag in KEEP) source.getAttribute(tag)?.let { exif.setAttribute(tag, it) }
            exif.setAttribute(ExifInterface.TAG_SOFTWARE, "Glint for Android")
            exif.setAttribute(ExifInterface.TAG_ORIENTATION, ExifInterface.ORIENTATION_NORMAL.toString())
            exif.saveAttributes()
        }
    }

    /** A share sheet for the edited picture, from a file in Glint's cache. */
    suspend fun shareIntent(context: Context, photo: Photo, jpeg: ByteArray): Intent = withContext(Dispatchers.IO) {
        val dir = File(context.cacheDir, "share").apply { mkdirs() }
        dir.listFiles()?.forEach { it.delete() }
        val file = File(dir, copyName(photo.name)).apply { writeBytes(jpeg) }
        val uri = FileProvider.getUriForFile(context, context.packageName + ".files", file)
        Intent.createChooser(
            Intent(Intent.ACTION_SEND).setType("image/jpeg").putExtra(Intent.EXTRA_STREAM, uri).addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION),
            null,
        )
    }

    /** Saves a new picture Glint made (such as a collage) as a JPEG in Pictures/Glint. Returns its address. */
    suspend fun saveNew(context: Context, name: String, jpeg: ByteArray): Uri = withContext(Dispatchers.IO) {
        val r = context.contentResolver
        val values = ContentValues().apply {
            put(MediaStore.Images.Media.DISPLAY_NAME, name)
            put(MediaStore.Images.Media.MIME_TYPE, "image/jpeg")
            put(MediaStore.Images.Media.RELATIVE_PATH, SAVE_FOLDER)
            put(MediaStore.Images.Media.DATE_TAKEN, System.currentTimeMillis())
            put(MediaStore.Images.Media.IS_PENDING, 1)
        }
        val uri = r.insert(MediaStore.Images.Media.getContentUri(MediaStore.VOLUME_EXTERNAL_PRIMARY), values)
            ?: throw GlintError("Android didn't let Glint save the picture.")
        try {
            r.openOutputStream(uri)?.use { it.write(jpeg) } ?: throw GlintError("Android didn't let Glint save the picture.")
            r.openFileDescriptor(uri, "rw")?.use { fd ->
                ExifInterface(fd.fileDescriptor).apply { setAttribute(ExifInterface.TAG_SOFTWARE, "Glint for Android"); saveAttributes() }
            }
            r.update(uri, ContentValues().apply { put(MediaStore.Images.Media.IS_PENDING, 0) }, null, null)
        } catch (e: Exception) {
            r.delete(uri, null, null)
            throw if (e is GlintError) e else GlintError("Glint couldn't save the picture. (${e.message})")
        }
        uri
    }

    /** A share sheet for a picture Glint made, from a file in Glint's cache. */
    suspend fun shareNew(context: Context, name: String, jpeg: ByteArray): Intent = withContext(Dispatchers.IO) {
        val dir = File(context.cacheDir, "share").apply { mkdirs() }
        dir.listFiles()?.forEach { it.delete() }
        val file = File(dir, name).apply { writeBytes(jpeg) }
        val uri = FileProvider.getUriForFile(context, context.packageName + ".files", file)
        Intent.createChooser(
            Intent(Intent.ACTION_SEND).setType("image/jpeg").putExtra(Intent.EXTRA_STREAM, uri).addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION),
            null,
        )
    }

    /** A share sheet for photos as they are. */
    fun shareOriginals(photos: List<Photo>): Intent {
        val send = if (photos.size == 1) {
            Intent(Intent.ACTION_SEND).putExtra(Intent.EXTRA_STREAM, photos[0].uri)
        } else {
            Intent(Intent.ACTION_SEND_MULTIPLE).putParcelableArrayListExtra(Intent.EXTRA_STREAM, ArrayList(photos.map { it.uri }))
        }
        val type = photos.map { it.mime ?: "image/*" }.distinct().singleOrNull() ?: "image/*"
        return Intent.createChooser(send.setType(type).addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION), null)
    }
}

/**
 * The last settings used on each photo, so opening the editor again picks up where it left off.
 * Kept in Glint's own storage; photos themselves are never changed.
 */
object Edits {
    private fun file(context: Context) = File(context.filesDir, "edits.json")
    private var cache: MutableMap<String, JsonObject>? = null

    private fun all(context: Context): MutableMap<String, JsonObject> = cache ?: run {
        val f = file(context)
        val m = if (f.exists()) runCatching { Glint.json.parseToJsonElement(f.readText()).jsonObject.mapValues { it.value.jsonObject }.toMutableMap() }.getOrNull() else null
        (m ?: mutableMapOf()).also { cache = it }
    }

    fun get(context: Context, photo: Photo): JsonObject? = synchronized(this) { all(context)[photo.id.toString()] }

    fun put(context: Context, photo: Photo, edit: JsonObject?) = synchronized(this) {
        val m = all(context)
        if (edit == null) m.remove(photo.id.toString()) else m[photo.id.toString()] = edit
        file(context).writeText(buildJsonObject { m.forEach { (k, v) -> put(k, v) } }.toString())
    }
}

/** Which original each edited copy was made from, for showing them side by side. */
object Copies {
    private fun file(context: Context) = File(context.filesDir, "copies.json")
    private var cache: MutableMap<Long, Long>? = null

    fun all(context: Context): Map<Long, Long> = synchronized(this) { load(context).toMap() }

    private fun load(context: Context): MutableMap<Long, Long> = cache ?: run {
        val f = file(context)
        val m = if (f.exists()) runCatching {
            Glint.json.parseToJsonElement(f.readText()).jsonObject.entries.mapNotNull { (k, v) -> k.toLongOrNull()?.let { it to (v as kotlinx.serialization.json.JsonPrimitive).content.toLong() } }.toMap().toMutableMap()
        }.getOrNull() else null
        (m ?: mutableMapOf()).also { cache = it }
    }

    fun put(context: Context, copy: Long, original: Long) = synchronized(this) {
        val m = load(context)
        m[copy] = original
        file(context).writeText(buildJsonObject { m.forEach { (k, v) -> put(k.toString(), v) } }.toString())
    }
}

/**
 * The edit open in the editor that hasn't been saved yet, kept on disk as it changes, so it comes
 * back if Android closes Glint in the background. Only one at a time: the editor shows one photo.
 */
object Drafts {
    private fun file(context: Context) = File(context.filesDir, "draft.json")

    fun save(context: Context, photoId: Long, edit: JsonObject) = synchronized(this) {
        runCatching {
            val tmp = File(context.filesDir, "draft.json.tmp")
            tmp.writeText(buildJsonObject { put("photo", photoId); put("edit", edit) }.toString())
            tmp.renameTo(file(context))
        }
    }

    /** The photo's id and its unsaved edit, if there is one. */
    fun load(context: Context): Pair<Long, JsonObject>? = synchronized(this) {
        runCatching {
            val o = Glint.json.parseToJsonElement(file(context).readText()).jsonObject
            (o.getValue("photo") as kotlinx.serialization.json.JsonPrimitive).content.toLong() to o.getValue("edit").jsonObject
        }.getOrNull()
    }

    fun clear(context: Context) = synchronized(this) { file(context).delete() }
}
