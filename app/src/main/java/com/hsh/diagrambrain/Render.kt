package com.hsh.diagrambrain

import android.graphics.Bitmap
import android.graphics.Canvas
import android.graphics.Color
import android.graphics.Paint
import android.graphics.Path
import android.graphics.RectF
import android.graphics.Typeface
import kotlin.math.roundToInt

/** 한글 폰트는 폰의 시스템 폰트를 쓴다. 시험(Robolectric)에서는 호스트 폰트로 바꾼다. */
object Fonts {
    var override: Typeface? = null
    fun typeface(bold: Boolean): Typeface {
        override?.let { return if (bold) Typeface.create(it, Typeface.BOLD) else it }
        return Typeface.create(if (bold) "sans-serif-medium" else "sans-serif", Typeface.NORMAL)
    }
}

fun parseColor(hex: String, fallback: Int = Color.BLACK): Int {
    val s = hex.trim().removePrefix("#")
    return try {
        when (s.length) {
            6 -> Color.rgb(s.substring(0, 2).toInt(16), s.substring(2, 4).toInt(16), s.substring(4, 6).toInt(16))
            8 -> Color.argb(
                s.substring(6, 8).toInt(16), s.substring(0, 2).toInt(16),
                s.substring(2, 4).toInt(16), s.substring(4, 6).toInt(16)
            )
            else -> fallback
        }
    } catch (e: Exception) {
        fallback
    }
}

/**
 * Rust 가 계산한 그리기 목록(display list)을 그대로 그린다.
 * 좌표·글자 위치가 Rust 계산값이라 화면·PNG·SVG 가 같은 배치를 쓴다.
 */
class DisplayRenderer {
    private val paint = Paint(Paint.ANTI_ALIAS_FLAG)
    private val textPaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
        typeface = Fonts.typeface(false)
    }

    fun draw(canvas: Canvas, display: String, scale: Float = 1f, dx: Float = 0f, dy: Float = 0f) {
        canvas.save()
        canvas.translate(dx, dy)
        canvas.scale(scale, scale)
        for (line in display.lineSequence()) {
            if (line.isEmpty()) continue
            val f = line.split('|')
            when (f[0]) {
                "BG" -> {
                    canvas.drawColor(parseColor(f[1], Color.WHITE))
                }
                "R" -> {
                    val r = RectF(f[1].toFloat(), f[2].toFloat(), f[1].toFloat() + f[3].toFloat(), f[2].toFloat() + f[4].toFloat())
                    val rad = f[5].toFloat()
                    val fill = f[6]
                    val stroke = f[7]
                    val sw = f[8].toFloat()
                    if (fill != "none" && fill != "-") {
                        paint.style = Paint.Style.FILL
                        paint.color = parseColor(fill, Color.WHITE)
                        canvas.drawRoundRect(r, rad, rad, paint)
                    }
                    if (sw > 0f && stroke != "none") {
                        paint.style = Paint.Style.STROKE
                        paint.strokeWidth = sw
                        paint.color = parseColor(stroke, Color.BLACK)
                        canvas.drawRoundRect(r, rad, rad, paint)
                    }
                }
                "L" -> {
                    paint.style = Paint.Style.STROKE
                    paint.strokeCap = Paint.Cap.ROUND
                    paint.strokeWidth = f[5].toFloat()
                    paint.color = parseColor(f[6], Color.BLACK)
                    canvas.drawLine(f[1].toFloat(), f[2].toFloat(), f[3].toFloat(), f[4].toFloat(), paint)
                }
                "P" -> {
                    val pts = f[1].split(';')
                    val path = Path()
                    pts.forEachIndexed { i, p ->
                        val xy = p.split(':')
                        val x = xy[0].toFloat()
                        val y = xy[1].toFloat()
                        if (i == 0) path.moveTo(x, y) else path.lineTo(x, y)
                    }
                    paint.style = Paint.Style.STROKE
                    paint.strokeJoin = Paint.Join.ROUND
                    paint.strokeWidth = f[2].toFloat()
                    paint.color = parseColor(f[3], Color.BLACK)
                    canvas.drawPath(path, paint)
                }
                "T" -> {
                    val path = Path()
                    path.moveTo(f[1].toFloat(), f[2].toFloat())
                    path.lineTo(f[3].toFloat(), f[4].toFloat())
                    path.lineTo(f[5].toFloat(), f[6].toFloat())
                    path.close()
                    paint.style = Paint.Style.FILL
                    paint.color = parseColor(f[7], Color.BLACK)
                    canvas.drawPath(path, paint)
                }
                "F" -> {
                    val pts = f[1].split(';')
                    val path = Path()
                    pts.forEachIndexed { i, p ->
                        val xy = p.split(':')
                        val x = xy[0].toFloat()
                        val y = xy[1].toFloat()
                        if (i == 0) path.moveTo(x, y) else path.lineTo(x, y)
                    }
                    path.close()
                    paint.style = Paint.Style.FILL
                    paint.color = parseColor(f[2], Color.WHITE)
                    canvas.drawPath(path, paint)
                    paint.style = Paint.Style.STROKE
                    paint.strokeWidth = f[4].toFloat()
                    paint.color = parseColor(f[3], Color.BLACK)
                    canvas.drawPath(path, paint)
                }
                "C" -> {
                    paint.style = Paint.Style.FILL
                    paint.color = parseColor(f[4], Color.WHITE)
                    canvas.drawCircle(f[1].toFloat(), f[2].toFloat(), f[3].toFloat(), paint)
                    paint.style = Paint.Style.STROKE
                    paint.strokeWidth = f[6].toFloat()
                    paint.color = parseColor(f[5], Color.BLACK)
                    canvas.drawCircle(f[1].toFloat(), f[2].toFloat(), f[3].toFloat(), paint)
                }
                "X" -> {
                    val x = f[1].toFloat()
                    val y = f[2].toFloat()
                    val size = f[3].toFloat()
                    val align = f[4]
                    val color = parseColor(f[5], Color.BLACK)
                    val text = f.subList(6, f.size).joinToString("|")
                    textPaint.textSize = size
                    textPaint.typeface = Fonts.typeface(false)
                    textPaint.color = color
                    textPaint.textAlign = when (align) {
                        "m" -> Paint.Align.CENTER
                        "e" -> Paint.Align.RIGHT
                        else -> Paint.Align.LEFT
                    }
                    canvas.drawText(text, x, y, textPaint)
                }
            }
        }
        canvas.restore()
    }

    fun toBitmap(display: String, w: Int, h: Int, scale: Float): Bitmap {
        val bw = (w * scale).roundToInt().coerceAtLeast(1)
        val bh = (h * scale).roundToInt().coerceAtLeast(1)
        val bmp = Bitmap.createBitmap(bw, bh, Bitmap.Config.ARGB_8888)
        val c = Canvas(bmp)
        c.drawColor(Color.WHITE)
        draw(c, display, scale)
        return bmp
    }
}

/** 분석 결과를 원본 위에 겹쳐 그린다(노드 상자·라벨·흐름 화살표). */
object OverlayPainter {
    fun roleColor(role: String): Int = when (role) {
        "Source" -> Color.rgb(18, 130, 92)
        "Control" -> Color.rgb(196, 92, 24)
        "Transform" -> Color.rgb(40, 92, 200)
        "Actuator" -> Color.rgb(148, 52, 150)
        else -> Color.rgb(86, 94, 110)
    }

    fun draw(canvas: Canvas, a: Analysis, showNodes: Boolean = true, showEdges: Boolean = true, selected: DiagNode? = null) {
        val edgePaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
            style = Paint.Style.STROKE
            strokeWidth = 2.5f
            strokeCap = Paint.Cap.ROUND
        }
        if (showEdges) {
            for (e in a.edges) {
                if (e.pts.size < 2) continue
                edgePaint.color = if (e.arrow) Color.argb(220, 210, 64, 56) else Color.argb(190, 90, 110, 150)
                val path = Path()
                path.moveTo(e.pts[0].first, e.pts[0].second)
                for (i in 1 until e.pts.size) path.lineTo(e.pts[i].first, e.pts[i].second)
                canvas.drawPath(path, edgePaint)
                val (x, y) = e.pts.last()
                val (px, py) = e.pts[e.pts.size - 2]
                drawArrow(canvas, x, y, x - px, y - py, 9f, edgePaint.color)
            }
        }
        if (!showNodes) return
        val fill = Paint(Paint.ANTI_ALIAS_FLAG)
        val stroke = Paint(Paint.ANTI_ALIAS_FLAG).apply { style = Paint.Style.STROKE }
        val tp = Paint(Paint.ANTI_ALIAS_FLAG).apply { typeface = Fonts.typeface(true) }
        val sp = Paint(Paint.ANTI_ALIAS_FLAG).apply { typeface = Fonts.typeface(false) }
        for (n in a.nodes) {
            val c = roleColor(n.role)
            val r = RectF(n.x.toFloat(), n.y.toFloat(), n.x + n.w.toFloat(), n.y + n.h.toFloat())
            fill.color = Color.argb(48, Color.red(c), Color.green(c), Color.blue(c))
            canvas.drawRoundRect(r, 6f, 6f, fill)
            stroke.color = c
            stroke.strokeWidth = if (selected?.id == n.id) 5f else 2.2f
            canvas.drawRoundRect(r, 6f, 6f, stroke)
            val label = n.label
            val size = (n.h * 0.34f).coerceIn(12f, 26f)
            tp.textSize = size
            tp.color = Color.rgb(20, 26, 38)
            tp.textAlign = Paint.Align.LEFT
            val tw = tp.measureText(label)
            val labelY = if (n.y > size + 10f) n.y - 6f else n.y + size + 4f
            val pillLeft = n.x
            val pillTop = labelY - size
            val pill = Paint(Paint.ANTI_ALIAS_FLAG).apply { color = Color.argb(232, 255, 255, 255) }
            canvas.drawRoundRect(
                RectF(pillLeft - 4f, pillTop - 3f, pillLeft + tw + 10f, labelY + 5f),
                3f, 3f, pill
            )
            canvas.drawText(label, pillLeft + 2f, labelY, tp)
            // a photo already prints its own part names inside the box: our
            // inference sits above it, never on top of it
        }
    }

    fun drawArrow(canvas: Canvas, x: Float, y: Float, dx: Float, dy: Float, size: Float, color: Int) {
        val l = kotlin.math.sqrt(dx * dx + dy * dy)
        if (l < 0.01f) return
        val ux = dx / l
        val uy = dy / l
        val bx = x - ux * size
        val by = y - uy * size
        val nx = -uy * size * 0.5f
        val ny = ux * size * 0.5f
        val p = Path()
        p.moveTo(x, y)
        p.lineTo(bx + nx, by + ny)
        p.lineTo(bx - nx, by - ny)
        p.close()
        val paint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
            style = Paint.Style.FILL
            this.color = color
        }
        canvas.drawPath(p, paint)
    }
}

fun com.hsh.diagrambrain.DiagNode.cx(): Float = x + w * 0.5f
fun com.hsh.diagrambrain.DiagNode.cy(): Float = y + h * 0.5f
