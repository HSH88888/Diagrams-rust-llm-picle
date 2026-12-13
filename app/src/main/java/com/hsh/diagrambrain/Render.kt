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

/** 폴리라인 위의 점과 길이 — 흐르는 펄스의 위치를 잇는다. */
object Polyline {
    fun lengths(pts: List<Pair<Float, Float>>): FloatArray {
        val out = FloatArray(pts.size)
        for (i in 1 until pts.size) {
            val dx = pts[i].first - pts[i - 1].first
            val dy = pts[i].second - pts[i - 1].second
            out[i] = out[i - 1] + kotlin.math.hypot(dx, dy)
        }
        return out
    }

    /** t(0..1) 위치의 점과 그 지점의 진행 방향. */
    fun at(pts: List<Pair<Float, Float>>, lens: FloatArray, t: Float): Triple<Float, Float, Pair<Float, Float>>? {
        if (pts.size < 2) return null
        val total = lens[lens.size - 1]
        if (total <= 0.01f) return null
        val target = ((t % 1f) + 1f) % 1f * total
        var i = 1
        while (i < lens.size && lens[i] < target) i++
        if (i >= pts.size) i = pts.size - 1
        val seg = (lens[i] - lens[i - 1]).coerceAtLeast(0.001f)
        val f = ((target - lens[i - 1]) / seg).coerceIn(0f, 1f)
        val x = pts[i - 1].first + (pts[i].first - pts[i - 1].first) * f
        val y = pts[i - 1].second + (pts[i].second - pts[i - 1].second) * f
        val dx = (pts[i].first - pts[i - 1].first) / seg
        val dy = (pts[i].second - pts[i - 1].second) / seg
        return Triple(x, y, Pair(dx, dy))
    }
}

/**
 * 분석 결과를 원본 위에 겹쳐 그린다 — 종이에서 따라간 선(v1.1.2), 계통 색의 배관,
 * 노드 상자, 그리고 배관 폴리라인을 따라 흐르는 펄스(애니메이션).
 */
object OverlayPainter {
    /** 따라간 선을 입히는 색 — 종이의 검은 선 위에 앉아도 보이도록 청록 */
    val traceColor: Int = Color.rgb(0, 150, 190)
    val selectedLineColor: Int = Color.rgb(232, 92, 16)

    fun roleColor(role: String): Int = when (role) {
        "Source" -> Color.rgb(18, 130, 92)
        "Control" -> Color.rgb(196, 92, 24)
        "Transform" -> Color.rgb(40, 92, 200)
        "Actuator" -> Color.rgb(148, 52, 150)
        else -> Color.rgb(86, 94, 110)
    }

    fun loopColor(a: Analysis, id: Int): Int {
        val l = a.loops.firstOrNull { it.id == id }
        return if (l != null) parseColor(l.color, Color.rgb(90, 110, 150)) else Color.rgb(90, 110, 150)
    }

    fun draw(
        canvas: Canvas,
        a: Analysis,
        showNodes: Boolean = true,
        showEdges: Boolean = true,
        selected: DiagNode? = null,
        animate: Boolean = false,
        phase: Float = 0f,
        dimOthers: Boolean = false,
        traceLayer: Bitmap? = null,
        selectedLine: DiagLine? = null,
        lineReversed: Boolean = false,
        vision: VisionInfo? = null,
    ) {
        val highlight = selected?.loop ?: -1
        // ── 종이에서 따라간 선 (정적 레이어 — 한 번 그려 둔 비트맵) ──
        if (traceLayer != null) {
            val dst = RectF(0f, 0f, a.w.toFloat(), a.h.toFloat())
            val lp = Paint(Paint.FILTER_BITMAP_FLAG)
            canvas.drawBitmap(traceLayer, null, dst, lp)
        }
        if (selectedLine != null) {
            drawSelectedLine(canvas, selectedLine, lineReversed)
        }
        val edgePaint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
            style = Paint.Style.STROKE
            strokeCap = Paint.Cap.ROUND
            strokeJoin = Paint.Join.ROUND
        }
        // ── 배관(계통 색) ──
        if (showEdges) {
            for (e in a.edges) {
                if (e.pts.size < 2) continue
                val on = highlight < 0 || e.loop == highlight
                val c = parseColor(e.color, loopColor(a, e.loop))
                val alpha = if (on) 225 else 40
                edgePaint.color = Color.argb(alpha, Color.red(c), Color.green(c), Color.blue(c))
                edgePaint.strokeWidth = if (e.loop == highlight && highlight >= 0) 4.2f else 2.6f
                val path = Path()
                path.moveTo(e.pts[0].first, e.pts[0].second)
                for (i in 1 until e.pts.size) path.lineTo(e.pts[i].first, e.pts[i].second)
                canvas.drawPath(path, edgePaint)
                if (e.arrow) {
                    val (x, y) = e.pts.last()
                    val (px, py) = e.pts[e.pts.size - 2]
                    drawArrow(canvas, x, y, x - px, y - py, 9f, Color.argb(alpha, Color.red(c), Color.green(c), Color.blue(c)))
                }
            }
        }
        // ── 흐르는 펄스 ──
        if (showEdges && animate) {
            drawPulses(canvas, a, phase, highlight)
        }
        if (!showNodes) return
        val fill = Paint(Paint.ANTI_ALIAS_FLAG)
        val stroke = Paint(Paint.ANTI_ALIAS_FLAG).apply { style = Paint.Style.STROKE }
        val tp = Paint(Paint.ANTI_ALIAS_FLAG).apply { typeface = Fonts.typeface(true) }
        // 이름표가 서로 겹치지 않게 — 놓인 자리를 기억하고 빈 자리를 고른다
        val placed = ArrayList<RectF>(a.nodes.size)
        for (n in a.nodes) {
            // 2단계 판독이 켜져 있으면: 모델이 확인하지 않은 상자는 그리지 않는다(과검출 억제)
            if (vision != null && n.vis != 1) continue
            val c = roleColor(n.role)
            val on = highlight < 0 || n.loop == highlight
            val r = RectF(n.x.toFloat(), n.y.toFloat(), n.x + n.w.toFloat(), n.y + n.h.toFloat())
            val aFill = if (on) 52 else 16
            fill.color = Color.argb(aFill, Color.red(c), Color.green(c), Color.blue(c))
            canvas.drawRoundRect(r, 6f, 6f, fill)
            stroke.color = if (on) c else Color.argb(90, Color.red(c), Color.green(c), Color.blue(c))
            stroke.strokeWidth = if (selected?.id == n.id) 5f else 2.2f
            canvas.drawRoundRect(r, 6f, 6f, stroke)
            if (dimOthers && !on) continue
            val label = n.label
            val size = (n.h * 0.32f).coerceIn(10f, 20f)
            tp.textSize = size
            tp.color = Color.rgb(20, 26, 38)
            tp.textAlign = Paint.Align.LEFT
            val tw = tp.measureText(label)
            // 후보 자리: 위 → 아래 → 오른쪽 → 왼쪽 (상자·다른 이름표와 겹치지 않는 첫 자리)
            val nx = n.x.toFloat()
            val ny = n.y.toFloat()
            val nw = n.w.toFloat()
            val nh = n.h.toFloat()
            val cands = ArrayList<FloatArray>(4)
            if (ny > size + 10f) cands.add(floatArrayOf(nx, ny - 6f))
            cands.add(floatArrayOf(nx, ny + nh + size + 2f))
            cands.add(floatArrayOf(nx + nw + 4f, ny + size))
            cands.add(floatArrayOf(nx - tw - 8f, ny + size))
            var pillLeft = nx
            var labelY = if (ny > size + 10f) ny - 6f else ny + size + 4f
            for (cd in cands) {
                val r = RectF(cd[0] - 4f, cd[1] - size - 2f, cd[0] + tw + 10f, cd[1] + 5f)
                if (placed.any { RectF.intersects(it, r) }) continue
                pillLeft = cd[0]
                labelY = cd[1]
                placed.add(r)
                break
            }
            if (placed.none { it.contains(pillLeft, labelY) }) {
                placed.add(RectF(pillLeft - 4f, labelY - size - 2f, pillLeft + tw + 10f, labelY + 5f))
            }
            val pill = Paint(Paint.ANTI_ALIAS_FLAG).apply { color = Color.argb(236, 255, 255, 255) }
            canvas.drawRoundRect(RectF(pillLeft - 4f, labelY - size - 2f, pillLeft + tw + 10f, labelY + 5f), 3f, 3f, pill)
            // 계통 색 점
            val lc = loopColor(a, n.loop)
            val dot = Paint(Paint.ANTI_ALIAS_FLAG).apply { color = lc }
            canvas.drawCircle(pillLeft - 1f, labelY - size * 0.35f, size * 0.16f, dot)
            canvas.drawText(label, pillLeft + 2f, labelY, tp)
        }
        // ── 2단계 판독: 선 위의 흐름 방향 + 맞지 않은 이름표 ──
        if (vision != null) {
            drawVision(canvas, a, vision)
        }
    }

    /**
     * 2단계(비전) 판독을 원본 위에 그린다.
     *  · 흐름이 앉은 선 위에 매체 색 화살표 (방향 = from → to)
     *  · 1단계 상자에 맞지 않은 이름표는 점선 사각형 + 이름표
     */
    fun drawVision(canvas: Canvas, a: Analysis, v: VisionInfo) {
        val arrowColor = Color.rgb(0, 122, 148)
        for (l in v.links) {
            if (l.line < 0 || l.line >= a.lines.size) continue
            val line = a.lines[l.line]
            if (line.pts.size < 2) continue
            val pts = if (l.reversed) line.pts.reversed() else line.pts
            val lens = Polyline.lengths(pts)
            val total = lens[lens.size - 1]
            if (total <= 1f) continue
            // 이 선이 어느 흐름인지 옅게 입혀 두고, 화살표 세 개를 0.3 · 0.55 · 0.8 지점에
            val glow = Paint(Paint.ANTI_ALIAS_FLAG).apply {
                style = Paint.Style.STROKE
                strokeCap = Paint.Cap.ROUND
                strokeJoin = Paint.Join.ROUND
                strokeWidth = (line.width.coerceAtLeast(1f) + 2.2f)
                color = Color.argb(90, 0, 122, 148)
            }
            val path = Path()
            path.moveTo(pts[0].first, pts[0].second)
            for (i in 1 until pts.size) path.lineTo(pts[i].first, pts[i].second)
            canvas.drawPath(path, glow)
            listOf(0.30f, 0.55f, 0.80f).forEach { t ->
                val at = Polyline.at(pts, lens, t) ?: return@forEach
                drawArrow(canvas, at.first, at.second, at.third.first, at.third.second, 16f, arrowColor)
            }
        }
        val tp = Paint(Paint.ANTI_ALIAS_FLAG).apply { typeface = Fonts.typeface(true) }
        for (lb in v.labels) {
            if (lb.matched || lb.text.isEmpty()) continue
            val r = RectF(lb.x, lb.y, lb.x + lb.w.coerceAtLeast(8f), lb.y + lb.h.coerceAtLeast(8f))
            val p = Paint(Paint.ANTI_ALIAS_FLAG).apply {
                style = Paint.Style.STROKE
                strokeWidth = 1.6f
                color = Color.argb(150, 0, 122, 148)
                pathEffect = android.graphics.DashPathEffect(floatArrayOf(6f, 4f), 0f)
            }
            canvas.drawRect(r, p)
            val size = (lb.h * 0.34f).coerceIn(10f, 18f)
            tp.textSize = size
            tp.color = Color.rgb(0, 90, 110)
            tp.textAlign = Paint.Align.LEFT
            val tw = tp.measureText(lb.text)
            val pill = Paint(Paint.ANTI_ALIAS_FLAG).apply { color = Color.argb(235, 255, 255, 255) }
            canvas.drawRoundRect(RectF(lb.x, lb.y - size - 2f, lb.x + tw + 10f, lb.y + 4f), 3f, 3f, pill)
            canvas.drawText(lb.text, lb.x + 3f, lb.y, tp)
        }
    }

    /** 배관을 따라 흐르는 빛의 펄스 — 60fps 로 phase 가 흐른다. */
    fun drawPulses(canvas: Canvas, a: Analysis, phase: Float, highlight: Int) {
        val glow = Paint(Paint.ANTI_ALIAS_FLAG)
        val core = Paint(Paint.ANTI_ALIAS_FLAG).apply { color = Color.WHITE }
        // 도면 크기에 맞춘 펄스 반지름 (작은 사진에서 과하게 커지지 않게)
        val r = (a.w / 240f).coerceIn(2.2f, 6.5f)
        var k = 0
        for (e in a.edges) {
            if (e.pts.size < 2) {
                k++
                continue
            }
            val on = highlight < 0 || e.loop == highlight
            if (!on) {
                k++
                continue
            }
            val c = parseColor(e.color, loopColor(a, e.loop))
            val lens = Polyline.lengths(e.pts)
            val total = lens[lens.size - 1]
            val spacing = (190f / total.coerceAtLeast(1f)).coerceIn(0.14f, 0.6f)
            val nPulses = (1f / spacing).roundToInt().coerceIn(1, 6)
            for (p in 0 until nPulses) {
                val t = phase + p * spacing + (k % 5) * 0.07f
                val at = Polyline.at(e.pts, lens, t) ?: continue
                val (x, y, dir) = at
                glow.color = Color.argb(46, Color.red(c), Color.green(c), Color.blue(c))
                canvas.drawCircle(x, y, r * 1.9f, glow)
                glow.color = Color.argb(215, Color.red(c), Color.green(c), Color.blue(c))
                canvas.drawCircle(x, y, r, glow)
                canvas.drawCircle(x, y, r * 0.42f, core)
                // 꼬리
                val tail = Paint(Paint.ANTI_ALIAS_FLAG).apply {
                    style = Paint.Style.STROKE
                    strokeWidth = (r * 0.5f).coerceAtLeast(1.4f)
                    strokeCap = Paint.Cap.ROUND
                    color = Color.argb(150, Color.red(c), Color.green(c), Color.blue(c))
                }
                val tl = r * 2.6f
                canvas.drawLine(x - dir.first * tl, y - dir.second * tl, x, y, tail)
            }
            k++
        }
    }

    /** 재작도 캔버스 위의 흐름 펄스 (display 좌표 → 비트맵 배율). */
    fun drawFlow(canvas: Canvas, flow: List<FlowPath>, phase: Float, scale: Float, highlight: Int) {
        val paint = Paint(Paint.ANTI_ALIAS_FLAG)
        for (f in flow) {
            if (f.pts.size < 2) continue
            val on = highlight < 0 || f.loop == highlight
            if (!on) continue
            val c = parseColor(f.color, Color.rgb(90, 110, 150))
            val pts = f.pts.map { Pair(it.first * scale, it.second * scale) }
            val lens = Polyline.lengths(pts)
            val total = lens[lens.size - 1]
            val spacing = (120f / total.coerceAtLeast(1f)).coerceIn(0.1f, 0.6f)
            val n = (1f / spacing).roundToInt().coerceIn(1, 5)
            for (p in 0 until n) {
                val at = Polyline.at(pts, lens, phase + p * spacing + (f.loop % 4) * 0.11f) ?: continue
                val (x, y, dir) = at
                paint.color = Color.argb(60, Color.red(c), Color.green(c), Color.blue(c))
                canvas.drawCircle(x, y, 11f, paint)
                paint.color = Color.argb(210, Color.red(c), Color.green(c), Color.blue(c))
                canvas.drawCircle(x, y, 4.6f, paint)
                paint.color = Color.WHITE
                canvas.drawCircle(x, y, 1.9f, paint)
                val tail = Paint(paint).apply {
                    style = Paint.Style.STROKE
                    strokeWidth = 2.4f
                    strokeCap = Paint.Cap.ROUND
                    color = Color.argb(150, Color.red(c), Color.green(c), Color.blue(c))
                }
                canvas.drawLine(x - dir.first * 11f, y - dir.second * 11f, x, y, tail)
            }
        }
    }

    /** 고른 선 하나 — 굵게 그리고 흐름 방향 화살표를 붙인다 (탭하면 반대로). */
    fun drawSelectedLine(canvas: Canvas, l: DiagLine, reversed: Boolean) {
        if (l.pts.size < 2) return
        val path = Path()
        path.moveTo(l.pts[0].first, l.pts[0].second)
        for (i in 1 until l.pts.size) path.lineTo(l.pts[i].first, l.pts[i].second)
        val glow = Paint(Paint.ANTI_ALIAS_FLAG).apply {
            style = Paint.Style.STROKE
            strokeCap = Paint.Cap.ROUND
            strokeJoin = Paint.Join.ROUND
            strokeWidth = (l.width.coerceAtLeast(1f) + 3.2f)
            color = Color.argb(80, 232, 92, 16)
        }
        canvas.drawPath(path, glow)
        val p = Paint(Paint.ANTI_ALIAS_FLAG).apply {
            style = Paint.Style.STROKE
            strokeCap = Paint.Cap.ROUND
            strokeJoin = Paint.Join.ROUND
            strokeWidth = (l.width.coerceAtLeast(1f) + 0.8f)
            color = selectedLineColor
        }
        if (l.fill) {
            p.style = Paint.Style.FILL
            p.color = Color.argb(120, 232, 92, 16)
        }
        canvas.drawPath(path, p)
        // 방향 — 선의 3/4 지점에 화살표
        val pts = if (reversed) l.pts.reversed() else l.pts
        val (x, y, dx, dy) = arrowAnchor(pts)
        drawArrow(canvas, x, y, dx, dy, 13f, selectedLineColor)
    }

    /** 폴리라인 길이의 3/4 지점 좌표와 진행 방향. */
    private fun arrowAnchor(pts: List<Pair<Float, Float>>): Quad {
        val total = Polyline.lengths(pts).let { it[it.size - 1] }
        val at = Polyline.at(pts, Polyline.lengths(pts), 0.75f)
        if (at == null || total <= 0.01f) {
            val a = pts[0]
            val b = pts[pts.size - 1]
            return Quad(b.first, b.second, b.first - a.first, b.second - a.second)
        }
        return Quad(at.first, at.second, at.third.first, at.third.second)
    }

    data class Quad(val x: Float, val y: Float, val dx: Float, val dy: Float)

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
