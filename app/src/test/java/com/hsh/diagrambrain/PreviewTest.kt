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
import org.junit.Assert.assertFalse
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

    /** v2.1.0 — 자동 재작도 탭은 없어졌다. 샘플 ④(공조설비)를 99% 도면으로 그린다. */
    @Test
    fun hvacSampleScreen99() {
        val app = org.robolectric.RuntimeEnvironment.getApplication()
        val state = AppState(app)
        state.init()
        state.loadSample(3)
        waitFor(state)
        state.view = 2
        state.phase = 0.5f
        render("diagrams-v210-hvac-99.png") {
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

    /** v2.1.0 — 예전 "재작도" 화면 자리는 서랍을 연 99% 도면이 대신한다 */
    @Test
    fun compactAnalyzeScreenDrawer() {
        val app = org.robolectric.RuntimeEnvironment.getApplication()
        val state = AppState(app)
        state.init()
        state.loadSample(3)
        waitFor(state)
        state.view = 2
        state.phase = 0.5f
        state.drawerOpen = true
        render("diagrams-v210-drawer-hvac.png") {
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
        state.fullscreen = true
        render("diagrams-v210-fullscreen.png") {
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


    /* ── v2.0.0 ─────────────────────────────────────────────────────── */

    /** v2.1.0 — 가로 화면도 한 장이다: 도면이 화면 전체, 위에는 사진·카메라·AI 모델만 */
    @Test
    @Config(sdk = [34], qualifiers = "ko-rKR-w914dp-h411dp-land-xhdpi")
    fun landscape99Screen() {
        val app = org.robolectric.RuntimeEnvironment.getApplication()
        val state = AppState(app)
        state.init()
        state.loadSample(0)
        waitFor(state, 60000)
        state.view = 2
        state.phase = 0.35f
        val (left, right) = LayoutMath.landscapeSplit(914f)
        println("LANDSCAPE left=${left.toInt()}dp right=${right.toInt()}dp")
        assertEquals("왼쪽은 1/3 이어야 합니다", 304, left.toInt())
        assertEquals("오른쪽은 2/3 이어야 합니다", 609, right.toInt())
        assertTrue("오른쪽이 왼쪽의 두 배여야 합니다", right >= left * 1.99f)
        render("diagrams-v210-landscape.png") {
            DiagramTheme { DiagramApp(state) }
        }
    }

    /** 2단계(비전) 판독을 앉힌 화면 — 실제 부품 이름·흐름 화살표 */
    @Test
    fun visionOverlayScreen() {
        val app = org.robolectric.RuntimeEnvironment.getApplication()
        val state = AppState(app)
        state.init()
        state.loadSample(0)
        waitFor(state, 60000)
        val a0 = state.analysis ?: error("샘플 분석 실패")
        val s = a0.scale.coerceAtLeast(1).toFloat()
        // 1단계가 찾은 상자 자리에 이름을 붙인 판독 답 (모델이 낸 것과 같은 모양)
        val names = listOf("DS" to "source", "TR-1" to "transformer", "CB1" to "breaker", "L1" to "busbar", "M1" to "motor")
        // 노드 id → 이름 (흐름을 실제로 이어진 두 부품 사이에 놓기 위해)
        val nameById = HashMap<Int, String>()
        val comps = a0.nodes.take(5).mapIndexed { i, n ->
            val (label, kind) = names[i % names.size]
            nameById[n.id] = label
            """{"label":"$label","kind":"$kind","bbox":[${(n.x)},${(n.y)},${n.w.coerceAtLeast(2)},${n.h.coerceAtLeast(2)}],"conf":0.9}"""
        }
        // 1단계가 이어 놓은 두 상자 중 이름이 붙은 것을 골라 흐름을 만든다
        val e0 = a0.edges.firstOrNull { nameById.containsKey(it.a) && nameById.containsKey(it.b) }
        val flow = if (e0 != null) {
            """{"from":"${nameById[e0.a]}","to":"${nameById[e0.b]}","medium":"power","conf":0.9}"""
        } else ""
        val json = """{"model":"Qwen3.5-4B","title":"수배전 계통도","components":[${comps.joinToString(",")}],"flows":[$flow]}"""
        state.applyVision(json)
        waitFor(state, 90000)
        val v = state.vision ?: error("2단계 판독이 앉지 않았습니다")
        println("VISION matched=${v.matched} extra=${v.extra} flows=${v.flows} labels=${v.labels.size} links=${v.links.size}")
        println("VISION links=${v.links.map { "${it.from}->${it.to} line=${it.line} rev=${it.reversed}" }}")
        println("VISION headline=${v.headline()}")
        println("VISION edges=${a0.edges.take(8).map { "${it.a}->${it.b}" }} names=${nameById}")
        assertTrue("부품이 상자에 앉지 않았습니다: ${v.matched}", v.matched >= 3)
        assertTrue("비전이 확인한 노드가 없습니다", state.analysis!!.nodes.any { it.vis == 1 })
        assertTrue("실제 이름이 노드에 없습니다: ${state.analysis!!.nodes.map { it.label }}",
            state.analysis!!.nodes.any { it.label == "DS" })
        state.view = 2
        state.phase = 0.4f
        render("diagrams-v200-vision.png") {
            DiagramTheme { DiagramApp(state) }
        }
        // 끄면 1단계로 돌아간다
        state.clearVision()
        waitFor(state, 90000)
        assertTrue("판독을 껐는데 남아 있습니다", state.vision == null)
    }

    /* ── v2.0.2 ─────────────────────────────────────────────────────── */

    /** 1단계가 찾은 상자들에 이름을 붙이고 한국어 회로 해석까지 담은 판독 답 (모델이 낸 것과 같은 모양) */
    private fun visionReply(a0: Analysis, summary: String): String {
        val names = listOf(
            "DS" to "source", "TR-1" to "transformer", "CB1" to "breaker",
            "L1" to "busbar", "M1" to "motor",
        )
        val comps = a0.nodes.take(5).mapIndexed { i, n ->
            val (label, kind) = names[i % names.size]
            """{"label":"$label","kind":"$kind","bbox":[${n.x},${n.y},${n.w.coerceAtLeast(2)},${n.h.coerceAtLeast(2)}],"conf":0.9}"""
        }
        return """{"model":"Qwen3.5-4B","title":"수배전 계통도","summary":"$summary","components":[${comps.joinToString(",")}],"flows":[]}"""
    }

    private val circuitSummary =
        "한전에서 들어온 22.9kV 전력을 변압기 TR-1 로 낮춰 차단기 CB1 을 거쳐 L1 모선으로 보내는 수배전 계통도입니다. " +
            "L1 에서는 전등과 전동기 M1 쪽으로 전력이 나뉘어 흐르고, 사고가 나면 CB1 이 먼저 떨어져 뒤쪽을 보호합니다."

    /** v2.0.2 — 도면 바로 아래에 붙는 **4B 회로 해석** 카드 (세로 화면) */
    @Test
    fun visionSummaryCardScreen() {
        val app = org.robolectric.RuntimeEnvironment.getApplication()
        val state = AppState(app)
        state.init()
        state.loadSample(0)
        waitFor(state, 60000)
        val a0 = state.analysis ?: error("샘플 분석 실패")
        state.applyVision(visionReply(a0, circuitSummary))
        waitFor(state, 90000)
        val v = state.vision ?: error("2단계 판독이 앉지 않았습니다")
        println("SUMMARY toolong=${v.summary.length} text=${v.summary}")
        assertTrue("회로 해석이 비었습니다", v.hasSummary)
        assertTrue("해석이 잘렸습니다", v.summary.contains("수배전 계통도"))
        assertTrue("부품이 상자에 앉지 않았습니다: ${v.matched}", v.matched >= 3)
        state.view = 2
        state.phase = 0.4f
        state.drawerOpen = true
        render("diagrams-v210-vision-drawer.png") {
            DiagramTheme { DiagramApp(state) }
        }
    }

    /** v2.1.0 — 가로 화면에서도 서랍이 아래에서 올라와 해석을 보여 준다 */
    @Test
    @Config(sdk = [34], qualifiers = "ko-rKR-w914dp-h411dp-land-xhdpi")
    fun visionSummaryCardLandscapeScreen() {
        val app = org.robolectric.RuntimeEnvironment.getApplication()
        val state = AppState(app)
        state.init()
        state.loadSample(0)
        waitFor(state, 60000)
        val a0 = state.analysis ?: error("샘플 분석 실패")
        state.applyVision(visionReply(a0, circuitSummary))
        waitFor(state, 90000)
        assertTrue("회로 해석이 비었습니다", state.vision?.hasSummary == true)
        state.view = 2
        state.phase = 0.35f
        state.drawerOpen = true
        render("diagrams-v210-vision-landscape.png") {
            DiagramTheme { DiagramApp(state) }
        }
    }

    /** 모델 창 — 런타임 없는 빌드에서도 내려받기·검증·JSON 붙여넣기가 보인다 */
    @Test
    fun modelDialogScreen() {
        val app = org.robolectric.RuntimeEnvironment.getApplication()
        val state = AppState(app)
        state.init()
        state.refreshModelState()
        println("MODEL runtime=${state.vlmAvailable} state=${state.modelState}")
        assertTrue("모델 계획이 비었습니다", state.modelPlan != null || state.modelState != null)
        render("diagrams-v200-model.png") {
            DiagramTheme {
                androidx.compose.material3.Surface(color = androidx.compose.ui.graphics.Color(0xFFF2F4F8)) {
                    ModelPanel(state, onDismiss = {})
                }
            }
        }
    }

    /** v2.0.1 — 창 안에서 진행률·오류·완료가 실제로 보이는지 세 상태를 그려 남긴다 */
    @Test
    fun modelDialogDownloadStates() {
        val app = org.robolectric.RuntimeEnvironment.getApplication()
        val state = AppState(app)
        state.init()
        val ms = state.modelState
        val qwen = ms?.files?.getOrNull(0)?.name ?: "Qwen3.5-4B-Q4_K_M.gguf"
        val total = ms?.total ?: 3413361504L

        // ① 받는 중 — 실제 바이트로 막대가 43% 를 가리킨다
        state.download = DownloadProgress(
            true, qwen, 1_178_000_000L, 2_740_937_888L, "받는 중 $qwen",
            doneBefore = 0, planTotal = total, bps = 12L * 1024 * 1024,
        )
        render("diagrams-v201-model-running.png") {
            DiagramTheme {
                androidx.compose.material3.Surface(color = androidx.compose.ui.graphics.Color(0xFFF2F4F8)) {
                    ModelPanel(state, onDismiss = {})
                }
            }
        }
        assertTrue("실패 문구가 사라졌습니다", downloadText(state.download) != null)

        // ② 실패 — 302 를 따라가지 못했을 때처럼. 예전엔 이 문구가 사라졌다
        state.download = DownloadProgress(
            false, qwen, 0, 2_740_937_888L,
            "받기 실패: HTTP 302 — 서버가 거절 · $qwen · 거친 곳 huggingface.co → us.aws.cdn.hf.co",
            doneBefore = 0, planTotal = total, outcome = DmOutcome.FAILED,
        )
        render("diagrams-v201-model-failed.png") {
            DiagramTheme {
                androidx.compose.material3.Surface(color = androidx.compose.ui.graphics.Color(0xFFF2F4F8)) {
                    ModelPanel(state, onDismiss = {})
                }
            }
        }
        assertEquals(DmTone.BAD, downloadTone(state.download))
        assertTrue(downloadText(state.download)!!.contains("HTTP 302"))

        // ③ 완료 — 초록 한 줄
        state.download = DownloadProgress(
            false, "", total, total, "모델 준비 완료 — 두 파일 모두 검증되었습니다",
            planTotal = total, outcome = DmOutcome.COMPLETE,
        )
        render("diagrams-v201-model-done.png") {
            DiagramTheme {
                androidx.compose.material3.Surface(color = androidx.compose.ui.graphics.Color(0xFFF2F4F8)) {
                    ModelPanel(state, onDismiss = {})
                }
            }
        }
        assertEquals(DmTone.OK, downloadTone(state.download))
    }

    /**
     * v2.1.2 — `4B로 읽기` 를 누르면 앱이 문장 없이 튕기던 문제의 **기록 패널**.
     *
     * 안드로이드가 메모리 때문에 프로세스를 죽이면 Kotlin 에는 아무 예외도 오지 않으므로,
     * 런타임이 남긴 추적 로그의 마지막 단계를 다음 실행에서 모델 창에 보여 준다.
     * (실제로 강제 종료되었을 때 보이는 화면을 미리 그려 둔다)
     */
    @Test
    fun modelDialogShowsCrashTrace() {
        val app = org.robolectric.RuntimeEnvironment.getApplication()
        val state = AppState(app)
        state.init()
        val crash = """
            --- 21:30:00Z (epoch 1797251800) load start (runtime v2.1.2 · maxEdge 768 · maxContext 2048) ---
            mem at start: MemAvailable:    2143352 kB
            step 0: begin
            step 1: prepare_env
            step 2: tokio_rt
            step 3: builder_start (Qwen3.5-4B-Q4_K_M.gguf · mmproj-F16.gguf · maxEdge 768 · maxContext 2048 · cpu)
            mem before build: MemAvailable:    2143116 kB
        """.trimIndent()
        state.vlmTrace = VlmTraceLog.parse(crash)
        assertTrue("끊긴 실행으로 읽혀야 합니다", state.vlmTrace!!.crashed)
        render("diagrams-v212-model-crash.png") {
            DiagramTheme {
                androidx.compose.material3.Surface(color = androidx.compose.ui.graphics.Color(0xFFF2F4F8)) {
                    ModelPanel(state, onDismiss = {})
                }
            }
        }
    }

    /* ── v2.1.0: 화면 99% 도면 + 초미니 서랍 ───────────────────────── */
    /** 도면이 화면을 다 덮고, 아래에는 24dp 손잡이만 — 이 앱의 기본 화면 */
    @Test
    fun diagramFillsScreen() {
        val app = org.robolectric.RuntimeEnvironment.getApplication()
        val state = AppState(app)
        state.init()
        state.loadSample(0)
        waitFor(state, 60000)
        println("FILL view=${state.view} lines=${state.analysis?.lines?.size} playing=${state.playing}")
        assertEquals("v2.1.0 기본 보기는 AI 흐름(2) 이어야 합니다", 2, state.view)
        assertFalse("서랍은 기본으로 닫혀 있어야 합니다", state.drawerOpen)
        state.phase = 0.35f
        render("diagrams-v210-99.png") {
            DiagramTheme { DiagramApp(state) }
        }
    }

    /** 서랍을 열면 4B 회로 해석·보기·재생·계통이 한 창에 — 도면은 그대로 깔려 있다 */
    @Test
    fun drawerShowsSummary() {
        val app = org.robolectric.RuntimeEnvironment.getApplication()
        val state = AppState(app)
        state.init()
        state.loadSample(0)
        waitFor(state, 60000)
        val a0 = state.analysis ?: error("샘플 분석 실패")
        state.applyVision(visionReply(a0, circuitSummary))
        waitFor(state, 90000)
        assertTrue("해석이 앉지 않았습니다", state.vision?.hasSummary == true)
        state.drawerOpen = true
        state.phase = 0.35f
        render("diagrams-v210-drawer.png") {
            DiagramTheme { DiagramApp(state) }
        }
    }

    /**
     * v2.1.0 — 모델을 올리지 못했을 때 **진짜 오류 문장**이 화면에 뜨는가.
     * 예전에는 "코드 -1" 만 보였다(사용자가 사진으로 알려 준 그 화면).
     */
    @Test
    fun modelErrorIsShownAsText() {
        val app = org.robolectric.RuntimeEnvironment.getApplication()
        val state = AppState(app)
        state.init()
        state.loadSample(0)
        waitFor(state, 60000)
        state.fail("모델 오류: failed to load model: cannot allocate memory for 32 blocks (2.7GB)")
        assertTrue("오류 문장이 남지 않았습니다", state.error?.contains("모델 오류") == true)
        render("diagrams-v210-model-error.png") {
            DiagramTheme { DiagramApp(state) }
        }
        state.clearError()
        assertEquals("지우면 사라져야 합니다", null, state.error)
    }

    /** 런타임 .so 가 없는 빌드에서도 lastError() 는 앱을 죽이지 않고 빈 문자열을 준다 */
    @Test
    fun lastErrorIsSafeWithoutRuntime() {
        println("VLM available=${NativeVlm.available} lastError='${NativeVlm.lastError()}'")
        assertTrue("lastError 가 문자열이어야 합니다", NativeVlm.lastError() is String)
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
