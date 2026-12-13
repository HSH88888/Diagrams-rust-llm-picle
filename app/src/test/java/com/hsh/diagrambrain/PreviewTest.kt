package com.hsh.diagrambrain

import android.graphics.Bitmap
import android.content.pm.ActivityInfo
import android.graphics.Canvas
import android.os.Looper
import android.view.View
import androidx.activity.ComponentActivity
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.ui.Modifier
import androidx.compose.ui.platform.ComposeView
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Before
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.Robolectric
import org.robolectric.RobolectricTestRunner
import org.robolectric.Shadows.shadowOf
import org.robolectric.annotation.Config
import org.robolectric.annotation.GraphicsMode
import java.io.File
import java.io.FileOutputStream

/**
 * 가상 폰(Robolectric)에서 앱 화면을 실제로 그려 사진으로 남긴다.
 * 엔진은 컴퓨터용 .so(rust/build.sh --host)로 그대로 돌아간다 — 화면·JNI·분석이 한 번에 검증된다.
 */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [34], qualifiers = "ko-rKR-w411dp-h915dp-xxhdpi")
@GraphicsMode(GraphicsMode.Mode.NATIVE)
class PreviewTest {

    private val dir = System.getenv("DG_PREVIEW_DIR") ?: "/workspace/downloads"

    @Before
    fun fonts() {
        val f = File("/usr/share/fonts/pickle-hwp/NotoSansCJKkr-Regular.ttf")
        if (f.exists()) Fonts.override = android.graphics.Typeface.createFromFile(f)
    }

    private fun render(name: String, content: @androidx.compose.runtime.Composable () -> Unit) {
        val controller = Robolectric.buildActivity(ComponentActivity::class.java).setup()
        val activity = controller.get()
        val view = ComposeView(activity)
        activity.setContentView(view)
        view.setContent(content)

        val dm = activity.resources.displayMetrics
        val w = dm.widthPixels
        val h = dm.heightPixels
        for (i in 0 until 10) {
            shadowOf(Looper.getMainLooper()).idle()
            view.measure(
                View.MeasureSpec.makeMeasureSpec(w, View.MeasureSpec.EXACTLY),
                View.MeasureSpec.makeMeasureSpec(h, View.MeasureSpec.EXACTLY),
            )
            view.layout(0, 0, w, h)
        }
        view.setLayerType(View.LAYER_TYPE_SOFTWARE, null)
        val bitmap = Bitmap.createBitmap(w, h, Bitmap.Config.ARGB_8888)
        view.draw(Canvas(bitmap))
        shadowOf(Looper.getMainLooper()).idle()

        val out = File("$dir/$name")
        out.parentFile?.mkdirs()
        FileOutputStream(out).use { bitmap.compress(Bitmap.CompressFormat.PNG, 100, it) }
        println("SHOT=$out SIZE=${w}x$h BYTES=${out.length()}")
        assertTrue("화면이 비어 있습니다: $out", out.length() > 5000)
        controller.pause().stop().destroy()
    }

    @Test
    fun engineLoadsInTheApp() {
        assertTrue("컴퓨터용 libdiagrambrain.so 를 불러오지 못했습니다", NativeBrain.available)
        assertTrue(NativeBrain.version() >= 10000)
        assertEquals(1, NativeBrain.selftest())
    }

    @Test
    fun sampleIsAnalyzedIntoTangibleNodes() {
        val app = org.robolectric.RuntimeEnvironment.getApplication()
        val state = AppState(app)
        state.init()
        state.loadSample(0)
        waitFor(state)
        val a = state.analysis
        assertTrue("샘플 계통도에서 노드를 찾지 못했습니다", a != null && a.nodes.size >= 4)
        assertTrue("연결을 찾지 못했습니다", (a?.edges?.size ?: 0) >= 2)
        assertTrue("재작도 display list 가 비었습니다", (a?.display?.length ?: 0) > 200)
        assertTrue("누끼가 만들어지지 않았습니다", state.cutout != null)
    }

    @Test
    fun humanCorrectionIsLearnedAndReapplied() {
        val app = org.robolectric.RuntimeEnvironment.getApplication()
        val state = AppState(app)
        state.init()
        state.loadSample(1)
        waitFor(state)
        val first = state.analysis?.nodes?.firstOrNull() ?: error("노드 없음")
        state.renameNode(first, "교정된 펌프")
        waitFor(state)
        val labels = state.analysis?.nodes?.map { it.label } ?: emptyList()
        assertTrue("사람 교정이 다시 분석에 반영되지 않았습니다: $labels", labels.any { it == "교정된 펌프" })
    }

    @Test
    fun analyzeScreen() {
        val app = org.robolectric.RuntimeEnvironment.getApplication()
        val state = AppState(app)
        state.init()
        state.loadSample(0)
        waitFor(state)
        state.view = 2
        state.phase = 0.35f
        render("diagrams-v110-preview-analyze.png") {
            DiagramTheme { DiagramApp(state) }
        }
    }

    @Test
    fun redrawScreen() {
        val app = org.robolectric.RuntimeEnvironment.getApplication()
        val state = AppState(app)
        state.init()
        state.loadSample(3)
        waitFor(state)
        state.tab = 1
        state.phase = 0.5f
        render("diagrams-v110-preview-redraw.png") {
            DiagramTheme { DiagramApp(state) }
        }
    }

    /** 실제 사용자 사진(공조설비전체 흐름도)을 앱 화면으로 그려 남긴다. */
    @Test
    fun hvacPhotoScreen() {
        val file = File("/workspace/attachments/2026-12-13/255-6ad696aaef65492fb40b275d92805ac4.jpg")
        org.junit.Assume.assumeTrue(file.exists())
        val app = org.robolectric.RuntimeEnvironment.getApplication()
        val state = AppState(app)
        state.init()
        val bmp = android.graphics.BitmapFactory.decodeFile(file.absolutePath)
        state.loadBitmap(bmp)
        waitFor(state, 60000)
        val a = state.analysis ?: error("공조설비전체 흐름도 분석 실패")
        println("HVAC nodes=${a.nodes.size} edges=${a.edges.size} loops=${a.loops.size} scale=${a.scale} model=${a.modelLoaded} params=${a.modelParams} ms=${a.msTotal}")
        assertTrue("공조설비 노드가 너무 적습니다: ${a.nodes.size}", a.nodes.size >= 8)
        assertTrue("배관 연결이 너무 적습니다: ${a.edges.size}", a.edges.size >= 4)
        assertTrue("흐름 폴리라인이 없습니다", a.edges.any { it.pts.size >= 2 })
        state.view = 2
        state.phase = 0.42f
        render("diagrams-v110-hvac-test.png") {
            DiagramTheme { DiagramApp(state) }
        }
    }

    /** 실제 사용자 사진(회처리설비 계통도)을 앱 화면으로 그려 남긴다. */
    @Test
    fun ashPhotoScreen() {
        val file = File("/workspace/attachments/2026-12-13/256-de31ee36bf0a4d1593e085b6deb61cb0.jpg")
        org.junit.Assume.assumeTrue(file.exists())
        val app = org.robolectric.RuntimeEnvironment.getApplication()
        val state = AppState(app)
        state.init()
        val bmp = android.graphics.BitmapFactory.decodeFile(file.absolutePath)
        state.loadBitmap(bmp)
        waitFor(state, 90000)
        val a = state.analysis ?: error("회처리설비 계통도 분석 실패")
        val media = a.edges.map { it.mediumKo }.distinct()
        println("ASH nodes=${a.nodes.size} edges=${a.edges.size} loops=${a.loops.size} media=$media scale=${a.scale} ms=${a.msTotal}")
        assertTrue("회처리 노드가 너무 적습니다: ${a.nodes.size}", a.nodes.size >= 15)
        assertTrue("배관 연결이 너무 적습니다: ${a.edges.size}", a.edges.size >= 8)
        state.view = 2
        state.phase = 0.3f
        render("diagrams-v110-ash-test.png") {
            DiagramTheme { DiagramApp(state) }
        }
    }

    /** v1.1.1 — 접힌 메뉴로 도면 자리를 넓힌 분석 화면 */
    @Test
    fun compactAnalyzeScreen() {
        val app = org.robolectric.RuntimeEnvironment.getApplication()
        val state = AppState(app)
        state.init()
        state.loadSample(0)
        waitFor(state)
        state.view = 2
        state.phase = 0.35f
        render("diagrams-v111-preview-analyze.png") {
            DiagramTheme { DiagramApp(state) }
        }
    }

    /** v1.1.1 — 상자에 꼭 맞춘 재작도 화면(확대·이동 가능) */
    @Test
    fun compactRedrawScreen() {
        val app = org.robolectric.RuntimeEnvironment.getApplication()
        val state = AppState(app)
        state.init()
        state.loadSample(3)
        waitFor(state)
        state.tab = 1
        state.phase = 0.5f
        render("diagrams-v111-preview-redraw.png") {
            DiagramTheme { DiagramApp(state) }
        }
    }

    /** v1.1.1 — ⛶ 가로 전체화면 뷰어 (시스템 막대 없이 도면만) */
    @Test
    @Config(sdk = [34], qualifiers = "ko-rKR-w914dp-h411dp-land-xhdpi")
    fun fullscreenLandscapeScreen() {
        val app = org.robolectric.RuntimeEnvironment.getApplication()
        val state = AppState(app)
        state.init()
        state.loadSample(3)
        waitFor(state)
        state.view = 2
        state.phase = 0.42f
        state.fullscreen = FullscreenTarget.ANALYZE
        render("diagrams-v111-fullscreen.png") {
            DiagramTheme { DiagramApp(state) }
        }
    }

    /** ⛶ 를 열면 가로 방향을 요청하고, 닫으면 원래대로 되돌린다. */
    @Test
    fun fullscreenRequestsLandscapeAndRestores() {
        val controller = Robolectric.buildActivity(ComponentActivity::class.java).setup()
        val activity = controller.get()
        assertEquals(
            "처음에는 방향을 고정하지 않는다",
            ActivityInfo.SCREEN_ORIENTATION_UNSPECIFIED,
            activity.requestedOrientation,
        )
        FullscreenWindow.enter(activity)
        assertEquals(
            "전체화면을 열면 가로(센서) 방향을 요청해야 합니다",
            ActivityInfo.SCREEN_ORIENTATION_SENSOR_LANDSCAPE,
            activity.requestedOrientation,
        )
        FullscreenWindow.exit(activity)
        assertEquals(
            "전체화면을 닫으면 방향을 원래대로 되돌려야 합니다",
            ActivityInfo.SCREEN_ORIENTATION_UNSPECIFIED,
            activity.requestedOrientation,
        )
        controller.pause().stop().destroy()
    }

    /** v1.1.2 — 종이에서 따라간 선을 원본 위에 겹쳐 그리고, 한 선을 골라 방향을 뒤집은 화면 */
    @Test
    fun tracedLinesScreen() {
        val app = org.robolectric.RuntimeEnvironment.getApplication()
        val state = AppState(app)
        state.init()
        state.loadSample(0)
        waitFor(state, 60000)
        val a = state.analysis ?: error("샘플 분석 실패")
        println("LINES sample0 count=${a.lines.size} match=${a.lineMatchPct} recall=${a.lineRecallPct} precision=${a.linePrecisionPct} passes=${a.tracePasses}")
        assertTrue("따라간 선이 없습니다", a.lines.size >= 20)
        assertTrue("선 일치가 너무 낮습니다: ${a.lineMatchPct}%", a.lineMatchPct >= 80f)
        assertTrue("자가검증 차수가 없습니다", a.tracePasses >= 1)
        assertTrue("따라간 선 레이어가 없습니다", state.traceLayer != null)
        // 가장 긴 선을 골라 방향을 뒤집어 본다 — 화살표가 반대로 그려진다
        val longest = a.lines.maxByOrNull { it.len }
        if (longest != null) state.toggleLine(longest)
        assertTrue("선을 골라도 방향 상태가 바뀌지 않았습니다", longest == null || state.reversedLines.contains(longest.id))
        state.view = 2
        state.phase = 0.35f
        render("diagrams-v112-preview-lines.png") {
            DiagramTheme { DiagramApp(state) }
        }
    }

    /** v1.1.2 — 사용자의 전기 계통도 사진(앱 화면 캡처)에서도 선을 그대로 따라간다 */
    @Test
    fun elecPhotoScreen() {
        val file = File("/workspace/attachments/2026-12-13/269-10aab8798d164a6d9e2b9bbaad714b3d.jpg")
        org.junit.Assume.assumeTrue(file.exists())
        val app = org.robolectric.RuntimeEnvironment.getApplication()
        val state = AppState(app)
        state.init()
        val bmp = android.graphics.BitmapFactory.decodeFile(file.absolutePath)
        state.loadBitmap(bmp)
        waitFor(state, 120000)
        val a = state.analysis ?: error("전기 계통도 분석 실패")
        println("ELEC nodes=${a.nodes.size} edges=${a.edges.size} lines=${a.lines.size} match=${a.lineMatchPct} recall=${a.lineRecallPct} precision=${a.linePrecisionPct} passes=${a.tracePasses} scale=${a.scale} ms=${a.msTotal}")
        assertTrue("따라간 선이 너무 적습니다: ${a.lines.size}", a.lines.size >= 200)
        assertTrue("선 일치가 95% 아래입니다: ${a.lineMatchPct}%", a.lineMatchPct >= 90f)
        state.view = 2
        state.phase = 0.3f
        render("diagrams-v112-elec-screen.png") {
            DiagramTheme { DiagramApp(state) }
        }
    }

    private fun waitFor(state: AppState, timeoutMs: Long = 25000) {
        val end = System.currentTimeMillis() + timeoutMs
        while (System.currentTimeMillis() < end) {
            shadowOf(Looper.getMainLooper()).idle()
            if (!state.busy && state.analysis != null) return
            Thread.sleep(40)
        }
    }
}
