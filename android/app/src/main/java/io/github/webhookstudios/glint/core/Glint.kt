package io.github.webhookstudios.glint.core

import android.content.Context
import android.graphics.Bitmap
import android.graphics.ColorSpace
import android.graphics.ImageDecoder
import android.net.Uri
import android.os.ParcelFileDescriptor
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.sync.Mutex
import kotlinx.coroutines.sync.withLock
import kotlinx.coroutines.withContext
import kotlinx.serialization.json.Json
import kotlinx.serialization.json.JsonElement
import kotlinx.serialization.json.JsonObject
import kotlinx.serialization.json.buildJsonObject
import kotlinx.serialization.json.int
import kotlinx.serialization.json.jsonObject
import kotlinx.serialization.json.jsonPrimitive
import kotlinx.serialization.json.put
import java.io.Closeable
import java.nio.ByteBuffer
import java.nio.ByteOrder

class GlintError(message: String) : Exception(message)

/** The JSON side of the picture engine. */
object Glint {
    val json = Json { ignoreUnknownKeys = true; encodeDefaults = true; explicitNulls = false }

    fun call(method: String, args: JsonObject = JsonObject(emptyMap())): JsonElement {
        val reply = json.parseToJsonElement(Native.call(method, args.toString())).jsonObject
        reply["error"]?.let { throw GlintError(it.jsonPrimitive.content) }
        return reply.getValue("ok")
    }

    /** An edit with every setting at its starting value. */
    val defaultEdit: JsonObject by lazy { call("defaultEdit").jsonObject }
}

/** File types Glint develops itself instead of asking Android. */
private val RAW_TYPES = setOf("dng", "cr2", "cr3", "nef", "nrw", "arw", "srf", "sr2", "raf", "orf", "rw2", "pef", "srw", "x3f", "3fr", "iiq", "erf", "mef", "mos", "kdc", "dcr")

fun isRaw(name: String?, mime: String?): Boolean {
    val ext = name?.substringAfterLast('.', "")?.lowercase().orEmpty()
    return ext in RAW_TYPES || (mime != null && (mime.startsWith("image/x-") && mime != "image/x-icon" || mime == "image/dng"))
}

/** An open picture in the engine. Close it when done; the engine keeps its pixels until then. */
class Picture private constructor(
    private val id: Long,
    val width: Int,
    val height: Int,
    val raw: Boolean,
    /** For RAW files, the starting look that brightens a freshly developed picture. */
    val baseline: JsonObject?,
    private val keepOpen: ParcelFileDescriptor?,
) : Closeable {
    private val lock = Mutex()
    private var buffer: ByteBuffer? = null
    private var closed = false

    /** The picture with `edit`, at most `edge` pixels on its long side. */
    suspend fun render(edit: JsonObject, edge: Int): Bitmap = withContext(Dispatchers.Default) {
        lock.withLock {
            if (closed) throw GlintError("This picture is no longer open.")
            val need = edge * edge * 4
            val buf = buffer?.takeIf { it.capacity() >= need } ?: ByteBuffer.allocateDirect(need).order(ByteOrder.nativeOrder()).also { buffer = it }
            val size = Glint.json.parseToJsonElement(Native.render(id, edit.toString(), edge, buf)).jsonObject
            size["error"]?.let { throw GlintError(it.jsonPrimitive.content) }
            val ok = size.getValue("ok").jsonObject
            val w = ok.getValue("w").jsonPrimitive.int
            val h = ok.getValue("h").jsonPrimitive.int
            buf.rewind()
            buf.limit(w * h * 4)
            Bitmap.createBitmap(w, h, Bitmap.Config.ARGB_8888).apply { copyPixelsFromBuffer(buf) }.also { buf.clear() }
        }
    }

    /** The finished picture as a JPEG, at full size unless `edge` is above 0. */
    suspend fun jpeg(edit: JsonObject, quality: Int, edge: Int = 0): ByteArray = withContext(Dispatchers.Default) {
        lock.withLock {
            if (closed) throw GlintError("This picture is no longer open.")
            Native.exportJpeg(id, edit.toString(), quality, edge) ?: throw GlintError("Glint couldn't finish this picture.")
        }
    }

    fun call(method: String, extra: JsonObject = JsonObject(emptyMap())): JsonElement =
        Glint.call(method, buildJsonObject { put("id", id); extra.forEach { (k, v) -> put(k, v) } })

    override fun close() {
        if (closed) return
        closed = true
        Native.close(id)
        keepOpen?.close()
        buffer = null
    }

    companion object {
        /** Pictures bigger than this on their long side are opened smaller, so a phone does not run out of memory. */
        private const val MAX_EDGE = 8192

        suspend fun open(context: Context, uri: Uri, name: String?, mime: String?): Picture = withContext(Dispatchers.IO) {
            if (isRaw(name, mime)) openRaw(context, uri)?.let { return@withContext it }
            val source = ImageDecoder.createSource(context.contentResolver, uri)
            val bitmap = try {
                ImageDecoder.decodeBitmap(source) { d, info, _ ->
                    d.allocator = ImageDecoder.ALLOCATOR_SOFTWARE
                    d.setTargetColorSpace(ColorSpace.get(ColorSpace.Named.SRGB))
                    val long = maxOf(info.size.width, info.size.height)
                    if (long > MAX_EDGE) {
                        val k = MAX_EDGE.toFloat() / long
                        d.setTargetSize((info.size.width * k).toInt().coerceAtLeast(1), (info.size.height * k).toInt().coerceAtLeast(1))
                    }
                }
            } catch (e: Exception) {
                throw GlintError("Glint can't open this picture." + (e.message?.let { " ($it)" } ?: ""))
            }
            val argb = if (bitmap.config == Bitmap.Config.ARGB_8888) bitmap else bitmap.copy(Bitmap.Config.ARGB_8888, false).also { bitmap.recycle() }
            val buf = ByteBuffer.allocateDirect(argb.byteCount).order(ByteOrder.nativeOrder())
            argb.copyPixelsToBuffer(buf)
            val (w, h) = argb.width to argb.height
            argb.recycle()
            val id = Native.openPixels(w, h, buf)
            if (id == 0L) throw GlintError("Glint can't open this picture.")
            Picture(id, w, h, raw = false, baseline = null, keepOpen = null)
        }

        private fun openRaw(context: Context, uri: Uri): Picture? {
            val fd = context.contentResolver.openFileDescriptor(uri, "r") ?: return null
            val id = Native.openRaw("/proc/self/fd/${fd.fd}")
            if (id == 0L) {
                fd.close()
                return null
            }
            val info = Glint.call("info", buildJsonObject { put("id", id) }).jsonObject
            return Picture(
                id, info.getValue("w").jsonPrimitive.int, info.getValue("h").jsonPrimitive.int, raw = true,
                baseline = (info["baseline"] as? JsonObject), keepOpen = fd,
            )
        }
    }
}
