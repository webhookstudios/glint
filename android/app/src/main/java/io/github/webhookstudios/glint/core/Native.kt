package io.github.webhookstudios.glint.core

import java.nio.ByteBuffer

/** Glint's picture engine (rust/src): JSON calls, and pictures as sessions. May block. */
object Native {
    init {
        System.loadLibrary("glint_mobile")
    }

    @JvmStatic external fun call(method: String, args: String): String

    /** RGBA pixels in a direct buffer. Returns a session id, or 0. */
    @JvmStatic external fun openPixels(w: Int, h: Int, pixels: ByteBuffer): Long

    /** A RAW file read from `path`. Returns a session id, or 0. */
    @JvmStatic external fun openRaw(path: String): Long

    /** Renders into `into` (a direct buffer of at least edge × edge × 4 bytes); `{"ok":{"w","h"}}`. */
    @JvmStatic external fun render(id: Long, edit: String, edge: Int, into: ByteBuffer): String

    /** The finished picture as JPEG; full size when `edge` is 0. Null when it failed. */
    @JvmStatic external fun exportJpeg(id: Long, edit: String, quality: Int, edge: Int): ByteArray?

    @JvmStatic external fun close(id: Long)
}
