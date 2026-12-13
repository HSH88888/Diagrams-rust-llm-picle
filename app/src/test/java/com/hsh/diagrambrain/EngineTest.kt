package com.hsh.diagrambrain

import android.graphics.Bitmap
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode
import java.io.File
import java.nio.ByteBuffer

@RunWith(RobolectricTestRunner::class)
@Config(sdk = [34])
@GraphicsMode(GraphicsMode.Mode.NATIVE)
class EngineTest {

    @Before
    fun fonts() {
        val f = File("/usr/share/fonts/pickle-hwp/NotoSansCJKkr-Regular.ttf")
        if (f.exists()) Fonts.override = android.graphics.Typeface.createFromFile(f)
    }

    private fun sampleBitmap(idx: Int): Bitmap {
        val display = NativeBrain.sample(idx)
        val head = display.lineSequence().first().split('|')
        val w = head[1].toInt()
        val h = head[2].toInt()
        return DisplayRenderer().toBitmap(display, w, h, 1f)
    }

    private fun rgba(bmp: Bitmap): ByteArray {
        val buf = ByteBuffer.allocate(bmp.width * bmp.height * 4)
        bmp.copyPixelsToBuffer(buf)
        return buf.array()
    }

    @Test
    fun displayListDrawsRealPixels() {
        val bmp = sampleBitmap(0)
        var ink = 0
        for (y in 0 until bmp.height step 7) {
            for (x in 0 until bmp.width step 7) {
                val c = bmp.getPixel(x, y)
                if (android.graphics.Color.red(c) < 200) ink++
            }
        }
        assertTrue("display list 가 아무것도 그리지 않았습니다", ink > 50)
    }

    @Test
    fun analysisJsonParsesEveryField() {
        val bmp = sampleBitmap(1)
        val json = NativeBrain.analyze(rgba(bmp), bmp.width, bmp.height, "/tmp/dg-test-learn.txt", "")
        val a = AnalysisParser.parse(json)
        assertTrue(a != null)
        a!!
        assertTrue(a.w > 100 && a.h > 100)
        assertTrue("노드가 없습니다", a.nodes.size >= 3)
        assertTrue(a.display.length > 100)
        assertTrue(a.domainKo.isNotEmpty())
        // 노드마다 키가 있어야 편집 학습이 이어진다
        assertTrue(a.nodes.all { it.key.isNotEmpty() })
    }

    @Test
    fun tracedLinesAndSelfCheckMetricsAreParsed() {
        val bmp = sampleBitmap(0)
        val json = NativeBrain.analyze(rgba(bmp), bmp.width, bmp.height, "/tmp/dg-test-learn.txt", "")
        val a = AnalysisParser.parse(json)!!
        assertTrue("따라간 선이 없습니다", a.lines.size >= 20)
        assertTrue("선이 폴리라인이 아닙니다", a.lines.all { it.pts.size >= 2 })
        assertTrue("선 일치율이 없습니다", a.lineMatchPct > 50f)
        assertTrue("재현율·정밀도가 없습니다", a.lineRecallPct > 50f && a.linePrecisionPct > 50f)
        assertTrue("자가검증 차수가 없습니다", a.tracePasses in 1..4)
        // 요약에도 선 일치가 드러나야 한다
        assertTrue("요약에 선 일치가 없습니다: ${a.summary}", a.summary.any { it.contains("선 일치") })
    }

    @Test
    fun deletingANodeThroughEditsRemovesIt() {
        val bmp = sampleBitmap(0)
        val bytes = rgba(bmp)
        val first = AnalysisParser.parse(NativeBrain.analyze(bytes, bmp.width, bmp.height, "/tmp/dg-test-learn.txt", ""))!!
        val target = first.nodes.first()
        val second = AnalysisParser.parse(
            NativeBrain.analyze(bytes, bmp.width, bmp.height, "/tmp/dg-test-learn.txt", "del|${target.id}")
        )!!
        assertEquals(first.nodes.size - 1, second.nodes.size)
        assertTrue(second.nodes.none { it.id == target.id })
    }

    @Test
    fun addingAndConnectingNodesWorks() {
        val bmp = sampleBitmap(2)
        val bytes = rgba(bmp)
        val first = AnalysisParser.parse(NativeBrain.analyze(bytes, bmp.width, bmp.height, "/tmp/dg-test-learn.txt", ""))!!
        val a = first.nodes.first().id
        val b = first.nodes.last().id
        val edits = "add|추가 부품|processor|40|500\ncon|${a}|1000\ncon|${b}|1000"
        val second = AnalysisParser.parse(NativeBrain.analyze(bytes, bmp.width, bmp.height, "/tmp/dg-test-learn.txt", edits))!!
        assertEquals(first.nodes.size + 1, second.nodes.size)
        assertTrue("추가한 노드가 연결되지 않았습니다", second.edges.size >= first.edges.size + 2)
    }

    @Test
    fun svgExportCarriesKoreanLabels() {
        val bmp = sampleBitmap(1)
        val svg = NativeBrain.redrawSvg(rgba(bmp), bmp.width, bmp.height, "/tmp/dg-test-learn.txt", "")
        val text = String(svg, Charsets.UTF_8)
        assertTrue(text.startsWith("<?xml"))
        assertTrue("SVG 에 한글 라벨이 없습니다", text.contains("<text"))
        assertTrue(text.contains("<svg"))
    }
}
