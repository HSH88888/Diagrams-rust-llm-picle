package com.hsh.diagrambrain

import android.content.Context
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.graphics.Canvas
import android.graphics.Color
import android.graphics.Paint
import android.net.Uri
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.core.content.FileProvider
import java.io.File
import java.nio.ByteBuffer
import kotlin.math.min

/**
 * v2.1.1 — 안드로이드 프로세스에는 `HOME` 이 없다.
 *
 * 4B 런타임(mistral.rs)은 `dirs::home_dir()` · hf-hub 캐시 · 임시 폴더를 찾는데,
 * 폰에서는 그것들이 모두 없어서 `모델 오류: No home directory.` 로 죽었다.
 * `Os.setenv` 는 프로세스의 C `environ` 을 그대로 바꾸고, `libdiagramvlm.so`
 * (Rust `std::env::var`)는 그 environ 을 직접 읽으므로, 앱 쪽에서 넣어 주면
 * Rust 를 다시 빌드하지 않아도 런타임이 곧바로 본다.
 */
object ModelEnv {
    /** 런타임이 찾는 자리들 — HOME 아래에 두고 전부 미리 만들어 둔다. */
    fun prepare(modelDir: String): Boolean = runCatching {
        val home = File(modelDir).apply { mkdirs() }
        require(home.isDirectory && home.canWrite()) { "모델 폴더에 쓸 수 없습니다: $modelDir" }
        val h = home.absolutePath
        val values = linkedMapOf(
            "HOME" to h,
            "HF_HOME" to File(home, ".hf").absolutePath,
            "XDG_CACHE_HOME" to File(home, ".cache").absolutePath,
            "XDG_DATA_HOME" to File(home, ".local/share").absolutePath,
            "XDG_CONFIG_HOME" to File(home, ".config").absolutePath,
            "TMPDIR" to File(home, ".tmp").absolutePath,
        )
        for ((key, path) in values) {
            File(path).mkdirs()
            android.system.Os.setenv(key, path, true) // true = 이미 있어도 덮어쓴다
        }
        true
    }.getOrElse { false }
}

class AppState(private val context: Context) {
    /**
     * 보기 방식 — v2.1.0 부터는 **AI 흐름(2)** 이 기본이다.
     * 이 앱의 용도가 "올린 사진 위에 흐름을 알기 쉽게 그려 주는 것"이므로,
     * 사진을 넣으면 곧바로 따라간 선과 흐르는 펄스가 보여야 한다.
     */
    var view by mutableStateOf(2) // 0 원본, 1 누끼, 2 AI 흐름
    var busy by mutableStateOf(false)
    var status by mutableStateOf("사진을 고르거나 카메라로 계통도를 찍으세요")
    /**
     * v2.1.0 — 화면에 띄워야 할 **오류**만 따로 담는다(없으면 null).
     * 예전에는 개발용 상태 줄이 늘 떠 있어 도면 자리를 먹었다. 이제는 오류일 때만
     * 도면 위에 작은 알약 하나로 뜨고, 눌러서 지울 수 있다.
     */
    var error by mutableStateOf<String?>(null)
    var source by mutableStateOf<Bitmap?>(null)
    var cutout by mutableStateOf<Bitmap?>(null)
    var analysis by mutableStateOf<Analysis?>(null)
    var selectedNode by mutableStateOf<DiagNode?>(null)
    var selectedEdge by mutableStateOf<DiagEdge?>(null)
    /** v1.1.2 — 종이에서 따라간 선 하나를 골라 방향을 뒤집을 수 있다 */
    var selectedLine by mutableStateOf<DiagLine?>(null)
    var reversedLines by mutableStateOf<Set<Int>>(emptySet())
    /** 따라간 선을 한 번만 그려 둔 비트맵 레이어 (수천 개라 매 프레임 다시 그리지 않는다) */
    var traceLayer by mutableStateOf<Bitmap?>(null)
    var learnCount by mutableStateOf(0)
    var domainHint by mutableStateOf<Int?>(null)
    var lastAction by mutableStateOf("")
    /** 흐름 애니메이션 */
    var playing by mutableStateOf(true)
    var speed by mutableFloatStateOf(1f)
    var phase by mutableFloatStateOf(0f)
    var loopFocus by mutableStateOf<Int?>(null)
    /** 지금 ⛶ 가로 전체화면으로 띄운 도면 */
    var fullscreen by mutableStateOf(false)
    /** 아래 초미니 서랍이 열려 있는가(화면 시험에서도 그대로 연다) */
    var drawerOpen by mutableStateOf(false)

    // ── v2.0.0: 2단계(비전) 판독 + 모델 내려받기 ──
    /** 판독 JSON — 있으면 다음 분석부터 2단계가 켜진다 */
    var visionText by mutableStateOf<String?>(null)
    /** 마지막 분석의 비전 요약(없으면 null) */
    var vision by mutableStateOf<VisionInfo?>(null)
    /** 4B 온디바이스 런타임이 이 빌드에 있는가 */
    val vlmAvailable: Boolean = NativeVlm.available
    /**
     * v2.1.3 — 안드로이드 인증서 검증(rustls-platform-verifier)이 켜졌는가.
     *
     * 4B 로드는 mistral.rs 가 Hugging Face 에 곁파일을 몰어보는 길을 지난다. 그 HTTPS 의
     * 인증서 검증은 Context 를 미리 받아 둔 크레이트만 할 수 있어서, 앱이 뜰 때 넘겨 둔다.
     * (안 되면 모델 단계는 panic 하고 앱화면에는 `모델 오류: 네이티브 패닉…` 이 뜼다)
     */
    var vlmTlsReady by mutableStateOf(false)
        private set
    var vlmLoaded by mutableStateOf(false)
    var vlmBusy by mutableStateOf(false)
    /**
     * v2.1.2 — 4B 런타임이 남긴 **마지막 실행 기록**.
     *
     * `4B로 읽기` 를 누르면 앱이 문장 하나 없이 튕기던 일이 있었다. 안드로이드가
     * 메모리 때문에 프로세스를 죽이면(lmkd) Kotlin 에는 아무 예외도 오지 않으므로,
     * 런타임이 단계마다 디스크에 적어 둔 기록을 다음 실행에서 읽어 보여 준다.
     */
    var vlmTrace by mutableStateOf<VlmTrace?>(null)
    val modelDir: String = File(context.filesDir, "models").absolutePath
    var modelState by mutableStateOf<ModelState?>(null)
    var modelPlan by mutableStateOf<ModelPlan?>(null)
    var download by mutableStateOf<DownloadProgress?>(null)
    private var downloader: ModelDownloader? = null

    private var rgba: ByteArray? = null
    private var srcW = 0
    private var srcH = 0
    val edits = mutableListOf<String>()
    val learnPath: String = File(context.filesDir, "brain_learn.txt").absolutePath

    fun init() {
        learnCount = runCatching { File(learnPath).readLines().count { it.isNotBlank() } }.getOrDefault(0)
        // v2.1.1 — 4B 런타임이 쓸 HOME·캐시 자리를 앱이 뜨는 순간 마련해 둔다
        ModelEnv.prepare(modelDir)
        // v2.1.3 — 안드로이드 인증서 검증을 켠다(모델을 올리기 훨씬 전에, 한 번)
        vlmTlsReady = NativeVlm.prepareTls(context)
        refreshModelState()
        // v2.1.2 — 지난 실행이 4B 로드 도중 끊겼는지 (앱이 강제 종료되었으면 여기 남아 있다)
        refreshVlmTrace()
    }

    /** 4B 런타임의 마지막 실행 기록을 다시 읽는다(없어도 앱은 그대로 뜨다). */
    fun refreshVlmTrace() {
        vlmTrace = runCatching { VlmTraceLog.read(modelDir) }.getOrDefault(VlmTrace.NONE)
    }

    /* ── v2.0.0: 모델 · 2단계 판독 ───────────────────────────────── */

    fun refreshModelState() {
        modelState = runCatching { ModelState.parse(NativeBrain.modelState(modelDir)) }.getOrNull()
        if (modelPlan == null) modelPlan = runCatching { ModelPlan.parse(NativeBrain.modelPlan(modelDir)) }.getOrNull()
    }

    /**
     * v2.0.1 — 받는 도중 파일 막대를 실제 바이트로 움직인다.
     * (끝나면 `refreshModelState()` 가 디스크에서 다시 재므로 여기 값은 표시용이다.)
     */
    private fun applyLiveModelState(p: DownloadProgress) {
        val cur = modelState ?: return
        if (p.file.isEmpty()) return
        var changed = false
        val files = cur.files.map { f ->
            if (f.name != p.file) f else {
                val capped = if (f.expected > 0) p.bytes.coerceAtMost(f.expected) else p.bytes
                val have = maxOf(f.have, capped)
                if (have <= f.have) f else {
                    changed = true
                    f.copy(have = have, status = if (f.expected > 0 && have >= f.expected) "complete" else "partial")
                }
            }
        }
        if (!changed) return
        modelState = cur.copy(have = files.sumOf { it.have }, files = files)
    }

    /** 공개 HF 주소에서 두 파일을 받는다(이어받기·취소 가능). */
    fun startModelDownload() {
        if (downloader?.running == true) return
        File(modelDir).mkdirs()
        val plan = runCatching { ModelPlan.parse(NativeBrain.modelPlan(modelDir)) }.getOrNull()
        if (plan == null) {
            val msg = "내려받기 계획을 만들지 못했습니다 (엔진 응답 없음)"
            fail(msg)
            download = DownloadProgress(false, "", 0, 0, msg, outcome = DmOutcome.FAILED)
            return
        }
        modelPlan = plan
        status = "Qwen3.5-4B 내려받기 시작 (${plan.total / (1 shl 20)}MB)"
        // 누르자마자 창이 "취소" 로 바뀌고 무엇을 하는지 보이게
        download = DownloadProgress(true, "", 0, 0, "연결하는 중…", planTotal = plan.total)
        val d = ModelDownloader(
            modelDir,
            onProgress = { p ->
                post {
                    download = p
                    applyLiveModelState(p)
                    status = p.line() ?: status
                }
            },
            onDone = { msg, outcome ->
                post {
                    val base = download ?: DownloadProgress.idle()
                    download = base.copy(running = false, message = msg, outcome = outcome, bps = 0)
                    status = msg
                    refreshModelState()
                }
            },
        )
        downloader = d
        d.start(plan)
    }

    fun cancelModelDownload() {
        downloader?.cancel()
        status = "취소 중…"
    }

    fun deleteModel() {
        runCatching { File(modelDir).listFiles()?.forEach { it.delete() } }
        refreshModelState()
        if (download?.running != true) download = null
        status = "모델 파일을 지웠습니다"
    }

    /** 판독 JSON 을 앉힌다(모델 런타임이 없어도 된다). */
    fun applyVision(json: String) {
        val trimmed = json.trim()
        if (trimmed.isEmpty()) {
            fail("판독 JSON 이 비어 있습니다")
            return
        }
        error = null
        visionText = trimmed
        status = "2단계(비전) 판독을 앉히는 중…"
        reanalyze()
    }

    fun clearVision() {
        visionText = null
        vision = null
        status = "2단계 판독을 껐습니다 (1단계만)"
        if (rgba != null) reanalyze()
    }

    /**
     * 온디바이스 4B 판독 — 런타임과 모델이 모두 있을 때만.
     * 사진 → 지시문 → 모델 답(JSON) → 2단계 앉히기.
     */
    fun runOnDeviceVision() {
        val buf = rgba ?: run { fail("먼저 도면을 불러오세요"); return }
        if (!vlmAvailable) {
            fail("이 빌드에는 4B 온디바이스 런타임이 없습니다 (vlm/README.md)")
            return
        }
        if (modelState?.complete != true) {
            fail("먼저 모델(약 3.2GB)을 내려받으세요 · AI 모델 창")
            return
        }
        if (vlmBusy) return
        vlmBusy = true
        status = "Qwen3.5-4B 가 도면을 읽는 중… (CPU · 처음엔 1~2분)"
        Thread {
            if (!vlmLoaded) {
                // v2.1.1 — "No home directory." 방지: HOME·HF_HOME·XDG_*·TMPDIR 를 먼저 넣는다
                if (!ModelEnv.prepare(modelDir)) {
                    post { vlmBusy = false; fail("모델 폴더에 쓸 수 없습니다: $modelDir") }
                    return@Thread
                }
                // v2.1.3 — 모델을 올리기 **직전**에 한 번 더 확인한다(멱등 — 이미 켰으면 그대로).
                //   이게 없으면 mistral.rs 가 HF 에 곁파일을 묻는 순간 네이티브 패닉이 난다.
                val tls = NativeVlm.prepareTls(context)
                post { vlmTlsReady = tls }
                val rc = runCatching { NativeVlm.load(modelDir) }.getOrDefault(-9)
                if (rc != 0) {
                    // v2.1.0 — "코드 -1" 대신 런타임이 남긴 진짜 오류를 보여 준다
                    // v2.1.2 — 어느 단계까지 갔는지도 같이 보여 준다(패닉 -4 포함)
                    val why = NativeVlm.lastError().trim()
                    val trace = runCatching { VlmTraceLog.read(modelDir) }.getOrDefault(VlmTrace.NONE)
                    val where = trace.stepName?.let { " · step $it" } ?: ""
                    post {
                        vlmBusy = false
                        vlmLoaded = false
                        vlmTrace = trace
                        fail(
                            when {
                                why.isNotEmpty() -> "모델 오류: $why$where"
                                rc == -4 -> "모델이 네이티브 패닉으로 멈췄습니다 (코드 -4)$where"
                                else -> "모델을 올리지 못했습니다 · 코드 $rc (오류 문구 없음)$where"
                            }
                        )
                    }
                    return@Thread
                }
                vlmLoaded = true
                // 성공 직후의 기록(step 4: build_ok · end: ok)을 창이 보여 줄 수 있게
                val trace = runCatching { VlmTraceLog.read(modelDir) }.getOrDefault(VlmTrace.NONE)
                post { vlmTrace = trace }
            }
            val prompt = NativeBrain.visionPrompt(srcW, srcH)
            val answer = runCatching { NativeVlm.ask(buf, srcW, srcH, prompt) }.getOrNull()
            post {
                vlmBusy = false
                if (answer.isNullOrBlank()) {
                    fail("모델이 답하지 못했습니다 (사진이 너무 크거나 메모리 부족)")
                } else if (answer.trimStart().startsWith("{\"error\"")) {
                    fail("모델 오류: $answer")
                } else {
                    error = null
                    visionText = answer
                    reanalyze()
                }
            }
        }.start()
    }

    /* ── 입력 ─────────────────────────────────────────────────────── */

    fun loadBitmap(bmp: Bitmap) {
        val maxSide = 2048
        val scale = min(1f, maxSide.toFloat() / maxOf(bmp.width, bmp.height))
        val scaled = if (scale < 1f) Bitmap.createScaledBitmap(bmp, (bmp.width * scale).toInt(), (bmp.height * scale).toInt(), true) else bmp
        val argb = scaled.copy(Bitmap.Config.ARGB_8888, false)
        source = argb
        srcW = argb.width
        srcH = argb.height
        val buf = ByteBuffer.allocate(srcW * srcH * 4)
        argb.copyPixelsToBuffer(buf)
        rgba = buf.array()
        edits.clear()
        selectedNode = null
        selectedEdge = null
        selectedLine = null
        reversedLines = emptySet()
        reanalyze()
    }

    /** 샘플 3종(①계통도 ②P&ID ③블록도)을 종이 사진처럼 그려서 바로 분석한다. */
    fun loadSample(idx: Int) {
        // 샘플 ④ 는 공조설비(P&ID 계열)
        domainHint = if (idx >= 3) 1 else idx
        val display = NativeBrain.sample(idx)
        val bmp = renderSample(display)
        status = "샘플 ${idx + 1} 불러오는 중…"
        loadBitmap(bmp)
    }

    private fun renderSample(display: String): Bitmap {
        val first = display.lineSequence().firstOrNull() ?: "V|1080|660"
        val f = first.split('|')
        val w = f.getOrNull(1)?.toIntOrNull() ?: 1080
        val h = f.getOrNull(2)?.toIntOrNull() ?: 660
        val art = DisplayRenderer().toBitmap(display, w, h, 1f)
        // 종이 사진 느낌: 살짝 기울이고 종이색을 깐다 (누끼가 격자를 지우는지 시험된다)
        val paper = Bitmap.createBitmap(w, h, Bitmap.Config.ARGB_8888)
        val c = Canvas(paper)
        c.drawColor(Color.rgb(252, 250, 244))
        val p = Paint(Paint.ANTI_ALIAS_FLAG).apply { isFilterBitmap = true }
        c.save()
        c.rotate(-1.2f, w / 2f, h / 2f)
        c.drawBitmap(art, 0f, 0f, p)
        c.restore()
        return paper
    }

    /* ── 분석 ─────────────────────────────────────────────────────── */

    fun reanalyze() {
        val buf = rgba ?: return
        busy = true
        status = "Rust 엔진이 읽는 중…"
        val editText = buildString {
            domainHint?.let { append("domain|$it\n") }
            edits.forEach { append(it).append('\n') }
        }
        Thread {
            val t0 = System.currentTimeMillis()
            val vt = visionText
            val json = if (vt != null) {
                NativeBrain.analyzeVision(buf, srcW, srcH, learnPath, editText, vt)
            } else {
                NativeBrain.analyze(buf, srcW, srcH, learnPath, editText)
            }
            val parsed = AnalysisParser.parse(json)
            val cutBytes = NativeBrain.cutout(buf, srcW, srcH)
            val cutBmp = rgbaToBitmap(cutBytes, srcW, srcH)
            val traceImg = parsed?.let { renderTraceLayer(it, srcW, srcH) }
            val ms = System.currentTimeMillis() - t0
            post {
                analysis = parsed
                vision = parsed?.vision
                cutout = cutBmp
                traceLayer = traceImg
                busy = false
                status = if (parsed == null) {
                    "분석하지 못했습니다"
                } else if (parsed.vision != null) {
                    "${parsed.vision.headline()} · 선 일치 ${oneDecimal(parsed.lineMatchPct)}% · ${ms}ms"
                } else {
                    "${parsed.domainKo} · 노드 ${parsed.nodes.size}개 · 연결 ${parsed.edges.size}개 · 계통 ${parsed.loops.size}개 · " +
                        "선 일치 ${oneDecimal(parsed.lineMatchPct)}% (${parsed.tracePasses}차 검증) · ${ms}ms"
                }
                if (parsed == null) error = "분석하지 못했습니다 — 다른 사진으로 해 보세요"
            }
        }.start()
    }

    /** 오류를 화면 알약과 상태 줄에 같이 남긴다. */
    fun fail(msg: String) {
        error = msg
        status = msg
    }

    fun clearError() {
        error = null
    }

    private fun oneDecimal(v: Float): String = String.format(java.util.Locale.US, "%.1f", v)

    /**
     * 따라간 선 전체를 원본 해상도 비트맵에 한 번 그려 둔다.
     * 선이 2천 개라도 그리는 것은 한 번뿐이고, 화면에서는 비트맵 하나만 그린다.
     */
    private fun renderTraceLayer(a: Analysis, w: Int, h: Int): Bitmap? {
        if (a.lines.isEmpty() || w <= 0 || h <= 0) return null
        val bmp = Bitmap.createBitmap(w, h, Bitmap.Config.ARGB_8888)
        val c = Canvas(bmp)
        val stroke = Paint(Paint.ANTI_ALIAS_FLAG).apply {
            style = Paint.Style.STROKE
            strokeCap = Paint.Cap.ROUND
            strokeJoin = Paint.Join.ROUND
        }
        val fill = Paint(Paint.ANTI_ALIAS_FLAG).apply { style = Paint.Style.FILL }
        for (l in a.lines) {
            if (l.pts.size < 2) continue
            val path = android.graphics.Path()
            path.moveTo(l.pts[0].first, l.pts[0].second)
            for (i in 1 until l.pts.size) path.lineTo(l.pts[i].first, l.pts[i].second)
            if (l.fill) {
                path.close()
                fill.color = Color.argb(96, 0, 150, 190)
                c.drawPath(path, fill)
            } else {
                stroke.strokeWidth = (l.width - 0.2f).coerceAtLeast(1.0f)
                stroke.color = Color.argb(160, 0, 150, 190)
                c.drawPath(path, stroke)
            }
        }
        return bmp
    }

    /** 따라간 선을 탭하면 흐름 방향을 뒤집는다 (선을 똑같이 그리는 것이 목적). */
    fun toggleLine(l: DiagLine) {
        selectedLine = l
        selectedNode = null
        selectedEdge = null
        val nowReversed = !reversedLines.contains(l.id)
        reversedLines = if (nowReversed) reversedLines + l.id else reversedLines - l.id
        val ends = buildString {
            if (l.a >= 0) append("부품 ${l.a + 1}번에서 ")
            if (l.b >= 0) append("부품 ${l.b + 1}번으로")
            if (isEmpty()) append("자유 선")
        }
        status = "선 ${l.id + 1} · ${l.len.toInt()}px · ${ends} · " +
            if (nowReversed) "방향 반전 (◀)" else "원래 방향 (▶)"
    }

    private fun post(block: () -> Unit) {
        android.os.Handler(context.mainLooper).post(block)
    }

    fun rgbaToBitmap(bytes: ByteArray, w: Int, h: Int): Bitmap? {
        if (w <= 0 || h <= 0 || bytes.size < w * h * 4) return null
        val bmp = Bitmap.createBitmap(w, h, Bitmap.Config.ARGB_8888)
        bmp.copyPixelsFromBuffer(ByteBuffer.wrap(bytes))
        return bmp
    }

    /* ── 편집(사람이 고치면 뇌가 배운다) ───────────────────────────── */

    fun renameNode(n: DiagNode, name: String) {
        val clean = name.trim()
        if (clean.isEmpty()) return
        NativeBrain.learn(learnPath, "label\t${n.key}\t$clean")
        learnCount += 1
        lastAction = "'${n.label}' → '$clean' 학습"
        reanalyze()
    }

    fun changeCategory(n: DiagNode, catEn: String) {
        NativeBrain.learn(learnPath, "cat\t${n.key}\t$catEn")
        learnCount += 1
        lastAction = "'${n.label}' 종류를 $catEn 로 학습"
        reanalyze()
    }

    fun reverseEdge(e: DiagEdge) {
        val a = analysis?.nodes?.firstOrNull { it.id == e.a } ?: return
        val b = analysis?.nodes?.firstOrNull { it.id == e.b } ?: return
        NativeBrain.learn(learnPath, "edge\t${a.key}\t${b.key}\treverse")
        learnCount += 1
        lastAction = "연결 방향을 뒤집어 학습"
        reanalyze()
    }

    fun deleteNode(n: DiagNode) {
        edits.add("del|${n.id}")
        selectedNode = null
        lastAction = "'${n.label}' 삭제"
        reanalyze()
    }

    fun addNode(label: String, x: Int, y: Int) {
        edits.add("add|$label|processor|$x|$y")
        lastAction = "'$label' 추가"
        reanalyze()
    }

    fun connect(a: DiagNode, b: DiagNode) {
        edits.add("con|${a.id}|${b.id}")
        lastAction = "${a.label} → ${b.label} 연결"
        reanalyze()
    }

    fun resetEdits() {
        edits.clear()
        reanalyze()
    }
}

/** 카메라로 찍은 사진을 게시자(package) FileProvider 로 넘기기 위한 임시 파일. */
object PhotoFile {
    fun create(context: Context): File {
        val dir = File(context.cacheDir, "photos").apply { mkdirs() }
        return File(dir, "shot-${System.currentTimeMillis()}.jpg")
    }

    fun uri(context: Context, file: File): Uri =
        FileProvider.getUriForFile(context, "${context.packageName}.fileprovider", file)
}

fun decodeBitmap(bytes: ByteArray): Bitmap? = BitmapFactory.decodeByteArray(bytes, 0, bytes.size)
