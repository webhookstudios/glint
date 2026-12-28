package io.github.webhookstudios.glint.core

import android.graphics.Bitmap
import android.graphics.Canvas
import android.graphics.Paint
import android.graphics.Path
import android.graphics.Rect
import android.graphics.RectF

/** One box of a collage, as parts of the whole (0 to 1), so a layout fits any shape. */
data class Cell(val x: Float, val y: Float, val w: Float, val h: Float)

data class Layout(val name: String, val cells: List<Cell>)

/** Which part of a photo shows in its box: x and y from 0 to 1 (0.5 centered), and how far it is zoomed in. */
data class Framing(val x: Float = 0.5f, val y: Float = 0.5f, val zoom: Float = 1f)

object Collage {
    /** Fewest and most photos a collage takes. */
    const val MIN = 2
    const val MAX = 9

    /** Rows from top to bottom, each split evenly into that many boxes; `weights` sets row heights. */
    private fun rows(vararg counts: Int, weights: List<Float>? = null): List<Cell> {
        val w = weights ?: counts.map { 1f }
        val total = w.sum()
        var y = 0f
        val out = mutableListOf<Cell>()
        counts.forEachIndexed { i, n ->
            val h = w[i] / total
            for (k in 0 until n) out += Cell(k / n.toFloat(), y, 1f / n, h)
            y += h
        }
        return out
    }

    /** Columns from left to right, each split evenly top to bottom. */
    private fun cols(vararg counts: Int, weights: List<Float>? = null): List<Cell> =
        rows(*counts, weights = weights).map { Cell(it.y, it.x, it.h, it.w) }

    /** A grid with uneven row and column sizes. */
    private fun grid(rowWeights: List<Float>, colWeights: List<Float>): List<Cell> {
        val rt = rowWeights.sum()
        val ct = colWeights.sum()
        val out = mutableListOf<Cell>()
        var y = 0f
        for (r in rowWeights) {
            var x = 0f
            for (c in colWeights) { out += Cell(x / ct, y / rt, c / ct, r / rt); x += c }
            y += r
        }
        return out
    }

    /** One big photo on the left and a grid of the rest on the right. */
    private fun bigLeft(gridRows: Int, gridCols: Int, part: Float = 0.5f): List<Cell> {
        val out = mutableListOf(Cell(0f, 0f, part, 1f))
        for (r in 0 until gridRows) for (c in 0 until gridCols) {
            out += Cell(part + (1 - part) * c / gridCols, r / gridRows.toFloat(), (1 - part) / gridCols, 1f / gridRows)
        }
        return out
    }

    /** A 3 by 3 grid where the first photo fills the top-left four boxes. */
    private fun feature(): List<Cell> {
        val t = 1f / 3
        return listOf(Cell(0f, 0f, 2 * t, 2 * t), Cell(2 * t, 0f, t, t), Cell(2 * t, t, t, t), Cell(0f, 2 * t, t, t), Cell(t, 2 * t, t, t), Cell(2 * t, 2 * t, t, t))
    }

    /** Four layouts for each number of photos. */
    val layouts: Map<Int, List<Layout>> = mapOf(
        2 to listOf(
            Layout("Side by side", cols(1, 1)),
            Layout("Stacked", rows(1, 1)),
            Layout("Wide left", cols(1, 1, weights = listOf(2f, 1f))),
            Layout("Tall top", rows(1, 1, weights = listOf(2f, 1f))),
        ),
        3 to listOf(
            Layout("Big left", cols(1, 2)),
            Layout("Big top", rows(1, 2)),
            Layout("Across", cols(1, 1, 1)),
            Layout("Stacked", rows(1, 1, 1)),
        ),
        4 to listOf(
            Layout("Grid", rows(2, 2)),
            Layout("Big left", cols(1, 3, weights = listOf(2f, 1f))),
            Layout("Big top", rows(1, 3, weights = listOf(2f, 1f))),
            Layout("Strips", cols(1, 1, 1, 1)),
        ),
        5 to listOf(
            Layout("2 over 3", rows(2, 3)),
            Layout("3 over 2", rows(3, 2)),
            Layout("Big left", bigLeft(2, 2)),
            Layout("Center tall", cols(2, 1, 2)),
        ),
        6 to listOf(
            Layout("Feature", feature()),
            Layout("Grid", rows(3, 3)),
            Layout("Tall grid", rows(2, 2, 2)),
            Layout("2 over 4", rows(2, 4, weights = listOf(1.5f, 1f))),
        ),
        7 to listOf(
            Layout("Big left", bigLeft(3, 2)),
            Layout("Big top", rows(1, 3, 3, weights = listOf(1.6f, 1f, 1f))),
            Layout("3 over 4", rows(3, 4)),
            Layout("2, 3, 2", rows(2, 3, 2)),
        ),
        8 to listOf(
            Layout("Big top", rows(1, 3, 4, weights = listOf(1.6f, 1f, 1f))),
            Layout("Grid", rows(4, 4)),
            Layout("Tall grid", rows(2, 2, 2, 2)),
            Layout("3, 2, 3", rows(3, 2, 3)),
        ),
        9 to listOf(
            Layout("Grid", rows(3, 3, 3)),
            Layout("Spotlight", grid(listOf(1f, 2f, 1f), listOf(1f, 2f, 1f))),
            Layout("Center wide", rows(4, 1, 4)),
            Layout("Steps", rows(2, 3, 4)),
        ),
    )

    /** Where a cell sits in a `w` by `h` picture with `gap` pixels around and between boxes. */
    fun place(c: Cell, w: Float, h: Float, gap: Float): RectF {
        val half = gap / 2
        val iw = w - gap
        val ih = h - gap
        return RectF(half + c.x * iw + half, half + c.y * ih + half, half + (c.x + c.w) * iw - half, half + (c.y + c.h) * ih - half)
    }

    /**
     * The part of `b` that fills `box`, zoomed in by `zoom` (1 fills the box) and moved by `fx`, `fy`
     * (0 to 1, 0.5 centered) where the photo is bigger than the box.
     */
    fun source(b: Bitmap, box: RectF, fx: Float, fy: Float, zoom: Float = 1f): Rect {
        val k = scaleFor(b, box, zoom)
        val sw = box.width() / k
        val sh = box.height() / k
        val x = (b.width - sw) * fx.coerceIn(0f, 1f)
        val y = (b.height - sh) * fy.coerceIn(0f, 1f)
        return Rect(x.toInt(), y.toInt(), (x + sw).toInt().coerceAtMost(b.width), (y + sh).toInt().coerceAtMost(b.height))
    }

    /** Photo pixels to box pixels. */
    fun scaleFor(b: Bitmap, box: RectF, zoom: Float): Float = maxOf(box.width() / b.width, box.height() / b.height) * zoom.coerceIn(1f, MAX_ZOOM)

    const val MAX_ZOOM = 5f

    /**
     * Draws the collage. `gap` and `corner` are parts of the picture's shorter side; `focus`
     * holds each photo's framing.
     */
    fun draw(canvas: Canvas, w: Float, h: Float, layout: Layout, photos: List<Bitmap?>, focus: List<Framing>, gap: Float, corner: Float, background: Int) {
        // A rectangle, not drawColor: the canvas may be bigger than the collage (on screen it is the whole window).
        canvas.drawRect(0f, 0f, w, h, Paint().apply { color = background })
        val short = minOf(w, h)
        val g = gap * short
        val r = corner * short
        val paint = Paint(Paint.ANTI_ALIAS_FLAG or Paint.FILTER_BITMAP_FLAG)
        val empty = Paint().apply { color = 0x33808080 }
        layout.cells.forEachIndexed { i, c ->
            val box = place(c, w, h, g)
            canvas.save()
            if (r > 0.5f) canvas.clipPath(Path().apply { addRoundRect(box, r, r, Path.Direction.CW) })
            val b = photos.getOrNull(i)
            if (b == null) canvas.drawRect(box, empty)
            else {
                val f = focus.getOrElse(i) { Framing() }
                canvas.drawBitmap(b, source(b, box, f.x, f.y, f.zoom), box, paint)
            }
            canvas.restore()
        }
    }
}
