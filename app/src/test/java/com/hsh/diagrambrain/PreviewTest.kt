package com.hsh.diagrambrain

import android.graphics.Bitmap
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
        render("diagrams-preview-analyze.png") {
            DiagramTheme { DiagramApp(state) }
        }
    }

    @Test
    fun redrawScreen() {
        val app = org.robolectric.RuntimeEnvironment.getApplication()
        val state = AppState(app)
        state.init()
        state.loadSample(2)
        waitFor(state)
        state.tab = 1
        render("diagrams-preview-redraw.png") {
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
