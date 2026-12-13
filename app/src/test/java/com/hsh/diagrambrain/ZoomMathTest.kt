package com.hsh.diagrambrain

import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.unit.IntSize
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test
import kotlin.math.abs
import kotlin.random.Random

/**
 * 확대·이동 계산 시험 — 예전 버그(축소가 안 되고, 그림이 상자 밖으로 나가고,
 * 손가락 중심이 튀던 것)가 다시 생기지 않게 수치로 못 박는다.
 */
class ZoomMathTest {

    private val box = IntSize(400, 300)

    private fun assertEqualsOffset(expected: Offset, actual: Offset, tol: Float = 0.01f) {
        assertTrue("x: ${actual.x} != ${expected.x}", abs(expected.x - actual.x) <= tol)
        assertTrue("y: ${actual.y} != ${expected.y}", abs(expected.y - actual.y) <= tol)
    }

    @Test
    fun fitAt1xCentersImageAndTouchesOneAxis() {
        val (dx, dy, s) = ZoomMath.transform(box, 200, 100, 1f, Offset.Zero)
        assertEquals(2f, s, 0.001f)
        assertEquals(0f, dx, 0.001f)
        assertEquals(50f, dy, 0.001f)
    }

    @Test
    fun panIsClampedToScaledImage() {
        val p = ZoomMath.clampPan(box, 400, 300, 2f, Offset(1000f, -1000f))
        assertEqualsOffset(Offset(200f, -150f), p)
    }

    @Test
    fun smallerAxisNeverPans() {
        // 가로만 넘치고(800>400) 세로는 맞춤(300=300) → 세로 이동은 0
        val p = ZoomMath.clampPan(box, 400, 150, 2f, Offset(500f, 200f))
        assertEquals(200f, p.x, 0.001f)
        assertEquals(0f, p.y, 0.001f)
    }

    @Test
    fun zoomAboutKeepsFingerPointOnSameImageSpot() {
        val focus = Offset(100f, 80f)
        val (z, pan) = ZoomMath.zoomAbout(box, 400, 300, 1f, Offset.Zero, 2f, focus, 6f)
        assertEquals(2f, z, 0.001f)
        val (dx0, dy0, s0) = ZoomMath.transform(box, 400, 300, 1f, Offset.Zero)
        val before = Offset((focus.x - dx0) / s0, (focus.y - dy0) / s0)
        val (dx, dy, s) = ZoomMath.transform(box, 400, 300, z, pan)
        val after = Offset((focus.x - dx) / s, (focus.y - dy) / s)
        assertEqualsOffset(before, after, 0.05f)
    }

    @Test
    fun zoomOutBelowOneSnapsToFitAndCenter() {
        val (z, pan) = ZoomMath.zoomAbout(box, 400, 300, 3f, Offset(50f, 20f), 0.4f, Offset(10f, 10f), 6f)
        assertEquals(1f, z, 0.0001f)
        assertEqualsOffset(Offset.Zero, pan)
    }

    @Test
    fun stepStopsAtOneAndMax() {
        assertEquals(1f, ZoomMath.step(1f, 1f / 1.6f, 8f), 0.0001f)
        assertEquals(8f, ZoomMath.step(7.9f, 1.6f, 8f), 0.0001f)
        assertEquals(1.6f, ZoomMath.step(1f, 1.6f, 8f), 0.0001f)
    }

    @Test
    fun fuzzFocusStaysPutAndPanNeverExposesBackground() {
        val rnd = Random(42)
        repeat(500) {
            val bw = rnd.nextInt(80, 1200)
            val bh = rnd.nextInt(80, 1200)
            val iw = rnd.nextInt(50, 2000)
            val ih = rnd.nextInt(50, 2000)
            val b = IntSize(bw, bh)
            val z = 1f + rnd.nextFloat() * 7f
            val pan = Offset((rnd.nextFloat() - 0.5f) * 4000f, (rnd.nextFloat() - 0.5f) * 4000f)
            val cp = ZoomMath.clampPan(b, iw, ih, z, pan)
            val (dx, dy, s) = ZoomMath.transform(b, iw, ih, z, cp)
            // 그림이 상자보다 큰 축은 빈 배경이 보이면 안 된다
            if (iw * s >= bw - 0.01f) {
                assertTrue("left gap", dx <= 0.02f)
                assertTrue("right gap", dx + iw * s >= bw - 0.02f)
            }
            if (ih * s >= bh - 0.01f) {
                assertTrue("top gap", dy <= 0.02f)
                assertTrue("bottom gap", dy + ih * s >= bh - 0.02f)
            }
            // 손가락 중심 확대는 그 점을 붙든다 — 그림이 양쪽으로 상자를 덮고 있고
            // 확대하는 경우에만(가장자리 제한이 초점을 밀어낼 수 있는 경우는 뺀다)
            val nz = (z * (1.05f + rnd.nextFloat() * 3f)).coerceIn(1.001f, 8f)
            if (nz > z && iw * s >= bw - 0.01f && ih * s >= bh - 0.01f) {
                val focus = Offset(rnd.nextFloat() * bw, rnd.nextFloat() * bh)
                val before = ZoomMath.toImage(focus, dx, dy, s)
                val (z2, p2) = ZoomMath.zoomAbout(b, iw, ih, z, cp, nz, focus, 8f)
                val (dx2, dy2, s2) = ZoomMath.transform(b, iw, ih, z2, p2)
                val after = ZoomMath.toImage(focus, dx2, dy2, s2)
                assertTrue("focus drift x", abs(before.x - after.x) <= 0.6f)
                assertTrue("focus drift y", abs(before.y - after.y) <= 0.6f)
            } else {
                // 덮지 않는 경우에는 1배로 스냅될 뿐 아니라 가운데로 돌아온다
                val (z2, p2) = ZoomMath.zoomAbout(b, iw, ih, z, cp, 0.5f, Offset(0f, 0f), 8f)
                assertEquals(1f, z2, 0.0001f)
                assertEqualsOffset(Offset.Zero, p2, 0.001f)
            }
        }
    }
}
