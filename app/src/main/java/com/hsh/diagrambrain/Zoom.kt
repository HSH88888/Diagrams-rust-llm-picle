package com.hsh.diagrambrain

import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.unit.IntSize
import kotlin.math.max
import kotlin.math.min

/**
 * 도면 확대·이동 계산.
 *
 * - 상자(canvas) 안에 도면을 "꼭 맞춤"(fit)으로 넣고, 그 위에 zoom 배율을 곱한다.
 * - 두 손가락 확대는 손가락 중심(centroid) 아래의 도면 좌표를 붙든 채로 배율을 바꾼다.
 * - 이동값(pan)은 확대된 그림이 상자 밖으로 빠져나가지 않는 범위로 자른다.
 *   그림이 상자보다 작은 축은 항상 가운데(pan=0)다.
 * - 1배 이하로 줄이면 정확히 1배·가운데로 돌아간다(축소가 안 되던 문제의 원인).
 */
object ZoomMath {
    const val MIN_ZOOM = 1f

    /** 상자에 꼭 맞는 기본 배율. */
    fun fitScale(boxW: Float, boxH: Float, iw: Float, ih: Float): Float =
        if (boxW <= 0f || boxH <= 0f || iw <= 0f || ih <= 0f) 1f
        else min(boxW / iw, boxH / ih)

    /** 그리기용 변환 — 이미지 좌상단(dx, dy)과 실제 배율(s). */
    fun transform(box: IntSize, iw: Int, ih: Int, zoom: Float, pan: Offset): Triple<Float, Float, Float> {
        if (box.width == 0 || box.height == 0) return Triple(0f, 0f, 1f)
        val s = fitScale(box.width.toFloat(), box.height.toFloat(), iw.toFloat(), ih.toFloat()) * zoom
        val dx = (box.width - iw * s) * 0.5f + pan.x
        val dy = (box.height - ih * s) * 0.5f + pan.y
        return Triple(dx, dy, s)
    }

    /** 이동값을 "그림이 상자 밖으로 나가지 않는" 범위로 자른다. */
    fun clampPan(box: IntSize, iw: Int, ih: Int, zoom: Float, pan: Offset): Offset {
        if (box.width == 0 || box.height == 0) return Offset.Zero
        val s = fitScale(box.width.toFloat(), box.height.toFloat(), iw.toFloat(), ih.toFloat()) * zoom
        val maxX = max(0f, (iw * s - box.width) * 0.5f)
        val maxY = max(0f, (ih * s - box.height) * 0.5f)
        return Offset(pan.x.coerceIn(-maxX, maxX), pan.y.coerceIn(-maxY, maxY))
    }

    /**
     * focus 아래의 도면 좌표를 그대로 붙든 채 배율을 바꾼다.
     * 1배 이하이면 1배·가운데로 스냅한다.
     */
    fun zoomAbout(
        box: IntSize,
        iw: Int,
        ih: Int,
        zoom: Float,
        pan: Offset,
        newZoom: Float,
        focus: Offset,
        maxZoom: Float,
    ): Pair<Float, Offset> {
        val z = newZoom.coerceIn(MIN_ZOOM, maxZoom)
        if (box.width == 0 || box.height == 0) return z to Offset.Zero
        if (z <= MIN_ZOOM + 0.001f) return MIN_ZOOM to Offset.Zero
        val base = fitScale(box.width.toFloat(), box.height.toFloat(), iw.toFloat(), ih.toFloat())
        val oldS = base * zoom
        val newS = base * z
        val dxOld = (box.width - iw * oldS) * 0.5f + pan.x
        val dyOld = (box.height - ih * oldS) * 0.5f + pan.y
        val fx = if (oldS > 0f) (focus.x - dxOld) / oldS else 0f
        val fy = if (oldS > 0f) (focus.y - dyOld) / oldS else 0f
        val dxNew = focus.x - fx * newS
        val dyNew = focus.y - fy * newS
        val nPan = Offset(
            dxNew - (box.width - iw * newS) * 0.5f,
            dyNew - (box.height - ih * newS) * 0.5f,
        )
        return z to clampPan(box, iw, ih, z, nPan)
    }

    /** 화면 좌표 → 도면(이미지) 좌표. */
    fun toImage(p: Offset, dx: Float, dy: Float, s: Float): Offset =
        if (s <= 0f) Offset.Zero else Offset((p.x - dx) / s, (p.y - dy) / s)

    /** ＋/－ 단추의 다음 배율. 1배 근처면 정확히 1배로 스냅. */
    fun step(zoom: Float, factor: Float, maxZoom: Float): Float {
        val z = (zoom * factor).coerceIn(MIN_ZOOM, maxZoom)
        return if (z <= MIN_ZOOM + 0.02f) MIN_ZOOM else z
    }
}

/**
 * v2.0.0 — 가로 화면 1:2 나눔. 왼쪽 1/3 에 제목·탭·조작·요약, 오른쪽 2/3 에 도면.
 * 도면이 0 높이로 찌그러지지 않게 하는 것이 목적이라, 나눔 자체를 한 곳에 둔다.
 */
object LayoutMath {
    /** 왼쪽 패널이 차지하는 비율 */
    const val LEFT_FRACTION: Float = 1f / 3f

    /** 전체 폭 → (왼쪽, 오른쪽) 폭 */
    fun landscapeSplit(total: Float): Pair<Float, Float> = Pair(total * LEFT_FRACTION, total * (1f - LEFT_FRACTION))

    /** 세로 화면에서 도면이 최소한 이만큼은 보이게(px) */
    const val MIN_CANVAS_PX: Float = 120f
}
