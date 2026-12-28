package io.github.webhookstudios.glint.core

import android.Manifest
import android.app.PendingIntent
import android.content.ContentUris
import android.content.Context
import android.content.pm.PackageManager
import android.net.Uri
import android.os.Build
import android.provider.MediaStore
import androidx.core.content.ContextCompat
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.withContext
import java.time.Instant
import java.time.LocalDate
import java.time.ZoneId

data class Photo(
    val id: Long,
    val uri: Uri,
    val name: String,
    val mime: String?,
    /** When it was taken (or added, when the camera didn't say), in milliseconds. */
    val taken: Long,
    val width: Int,
    val height: Int,
    val bytes: Long,
    val albumId: String,
    val album: String,
    val favorite: Boolean,
    /** Folder on the phone, such as Pictures/Glint/. */
    val folder: String,
) {
    val day: LocalDate get() = Instant.ofEpochMilli(taken).atZone(ZoneId.systemDefault()).toLocalDate()
}

data class Album(val id: String, val name: String, val count: Int, val cover: Photo)

/** How much of the photo library Android lets Glint see. */
enum class Access { None, Some, All }

object Library {
    /** Favorites are an Android 11 feature. */
    val favoritesWork get() = Build.VERSION.SDK_INT >= Build.VERSION_CODES.R

    fun access(context: Context): Access {
        fun has(p: String) = ContextCompat.checkSelfPermission(context, p) == PackageManager.PERMISSION_GRANTED
        return when {
            Build.VERSION.SDK_INT >= 33 && has(Manifest.permission.READ_MEDIA_IMAGES) -> Access.All
            Build.VERSION.SDK_INT >= 34 && has(Manifest.permission.READ_MEDIA_VISUAL_USER_SELECTED) -> Access.Some
            Build.VERSION.SDK_INT < 33 && has(Manifest.permission.READ_EXTERNAL_STORAGE) -> Access.All
            else -> Access.None
        }
    }

    /** What to ask for. On Android 14 and up the person can pick only some photos instead. */
    val permissions: Array<String>
        get() = when {
            Build.VERSION.SDK_INT >= 34 -> arrayOf(Manifest.permission.READ_MEDIA_IMAGES, Manifest.permission.READ_MEDIA_VISUAL_USER_SELECTED, Manifest.permission.ACCESS_MEDIA_LOCATION)
            Build.VERSION.SDK_INT >= 33 -> arrayOf(Manifest.permission.READ_MEDIA_IMAGES, Manifest.permission.ACCESS_MEDIA_LOCATION)
            else -> arrayOf(Manifest.permission.READ_EXTERNAL_STORAGE, Manifest.permission.ACCESS_MEDIA_LOCATION)
        }

    private val collection: Uri get() = MediaStore.Images.Media.getContentUri(MediaStore.VOLUME_EXTERNAL)

    /** Every photo Glint can see, newest first. */
    suspend fun photos(context: Context): List<Photo> = withContext(Dispatchers.IO) {
        val cols = buildList {
            addAll(
                listOf(
                    MediaStore.Images.Media._ID, MediaStore.Images.Media.DISPLAY_NAME, MediaStore.Images.Media.MIME_TYPE,
                    MediaStore.Images.Media.DATE_TAKEN, MediaStore.Images.Media.DATE_ADDED, MediaStore.Images.Media.WIDTH,
                    MediaStore.Images.Media.HEIGHT, MediaStore.Images.Media.SIZE, MediaStore.Images.Media.BUCKET_ID,
                    MediaStore.Images.Media.BUCKET_DISPLAY_NAME, MediaStore.Images.Media.RELATIVE_PATH, MediaStore.Images.Media.ORIENTATION,
                ),
            )
            if (favoritesWork) add(MediaStore.MediaColumns.IS_FAVORITE)
        }.toTypedArray()
        val out = ArrayList<Photo>()
        context.contentResolver.query(collection, cols, null, null, null)?.use { c ->
            val id = c.getColumnIndexOrThrow(cols[0])
            val name = c.getColumnIndexOrThrow(cols[1])
            val mime = c.getColumnIndexOrThrow(cols[2])
            val taken = c.getColumnIndexOrThrow(cols[3])
            val added = c.getColumnIndexOrThrow(cols[4])
            val w = c.getColumnIndexOrThrow(cols[5])
            val h = c.getColumnIndexOrThrow(cols[6])
            val size = c.getColumnIndexOrThrow(cols[7])
            val bucket = c.getColumnIndexOrThrow(cols[8])
            val bucketName = c.getColumnIndexOrThrow(cols[9])
            val path = c.getColumnIndexOrThrow(cols[10])
            val turn = c.getColumnIndexOrThrow(cols[11])
            val fav = if (favoritesWork) c.getColumnIndexOrThrow(MediaStore.MediaColumns.IS_FAVORITE) else -1
            while (c.moveToNext()) {
                val pid = c.getLong(id)
                val quarter = c.getInt(turn) % 180 != 0
                val (pw, ph) = c.getInt(w) to c.getInt(h)
                out += Photo(
                    id = pid,
                    uri = ContentUris.withAppendedId(collection, pid),
                    name = c.getString(name) ?: "",
                    mime = c.getString(mime),
                    taken = c.getLong(taken).takeIf { it > 0 } ?: (c.getLong(added) * 1000),
                    width = if (quarter) ph else pw,
                    height = if (quarter) pw else ph,
                    bytes = c.getLong(size),
                    albumId = c.getString(bucket) ?: "",
                    album = c.getString(bucketName) ?: "Pictures",
                    favorite = fav >= 0 && c.getInt(fav) == 1,
                    folder = c.getString(path) ?: "",
                )
            }
        }
        out.sortByDescending { it.taken }
        out
    }

    fun albums(photos: List<Photo>): List<Album> =
        photos.groupBy { it.albumId }.map { (id, list) -> Album(id, list.first().album, list.size, list.first()) }
            .sortedWith(compareBy<Album> { albumRank(it) }.thenByDescending { it.cover.taken })

    /** Camera first, then the rest by newest photo. */
    private fun albumRank(a: Album) = when (a.name.lowercase()) {
        "camera" -> 0
        "screenshots" -> 1
        else -> 2
    }

    /** Android asks the person to confirm before an app marks photos as favorites. */
    fun favoriteRequest(context: Context, photos: List<Photo>, on: Boolean): PendingIntent? =
        if (favoritesWork) MediaStore.createFavoriteRequest(context.contentResolver, photos.map { it.uri }, on) else null

    /** Moves photos to the phone's trash (Android asks first). */
    fun trashRequest(context: Context, photos: List<Photo>): PendingIntent? =
        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.R) MediaStore.createTrashRequest(context.contentResolver, photos.map { it.uri }, true) else null
}
