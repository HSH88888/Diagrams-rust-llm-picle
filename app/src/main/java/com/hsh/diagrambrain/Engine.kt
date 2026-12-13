package com.hsh.diagrambrain

import android.content.ContentValues
import android.content.Context
import android.content.Intent
import android.graphics.Bitmap
import android.graphics.BitmapFactory
import android.graphics.Canvas
import android.graphics.Color
import android.graphics.Paint
import android.graphics.RectF
import android.net.Uri
import android.os.Build
import android.os.Environment
import android.provider.MediaStore
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import androidx.core.content.FileProvider
import java.io.File
import java.nio.ByteBuffer
import kotlin.math.min

class AppState(private val context: Context) {
    var tab by mutableStateOf(0)
    var view by mutableStateOf(0) // 0 원본, 1 누끼, 2 AI 분석
    var busy by mutableStateOf(false)
    var status by mutableStateOf("사진을 고르거나 「샘플」에서 계통도를 고르세요")
    var source by mutableStateOf<Bitmap?>(null)
    var cutout by mutableStateOf<Bitmap?>(null)
    var analysis by mutableStateOf<Analysis?>(null)
    var redrawBitmap by mutableStateOf<Bitmap?>(null)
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
    /** 지금 ⛶ 가로 전체화면으로 띄운 도면 (null 이면 일반 화면) */
    var fullscreen by mutableStateOf<FullscreenTarget?>(null)
    val redrawScale = 1.35f

    // ── v2.0.0: 2단계(비전) 판독 + 모델 내려받기 ──
    /** 판독 JSON — 있으면 다음 분석부터 2단계가 켜진다 */
    var visionText by mutableStateOf<String?>(null)
    /** 마지막 분석의 비전 요약(없으면 null) */
    var vision by mutableStateOf<VisionInfo?>(null)
    /** 4B 온디바이스 런타임이 이 빌드에 있는가 */
    val vlmAvailable: Boolean = NativeVlm.available
    var vlmLoaded by mutableStateOf(false)
    var vlmBusy by mutableStateOf(false)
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
        refreshModelState()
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
            status = msg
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
            status = "판독 JSON 이 비어 있습니다"
            return
        }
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
        val buf = rgba ?: run { status = "먼저 도면을 불러오세요"; return }
        if (!vlmAvailable) {
            status = "이 빌드에는 4B 온디바이스 런타임이 없습니다 (vlm/README.md)"
            return
        }
        if (modelState?.complete != true) {
            status = "먼저 모델을 내려받으세요"
            return
        }
        if (vlmBusy) return
        vlmBusy = true
        status = "Qwen3.5-4B 가 도면을 읽는 중… (CPU · 처음엔 1~2분)"
        Thread {
            if (!vlmLoaded) {
                val rc = runCatching { NativeVlm.load(modelDir) }.getOrDefault(-9)
                if (rc != 0) {
                    post {
                        vlmBusy = false
                        status = "모델을 올리지 못했습니다 (메모리 부족?) · 코드 $rc"
                    }
                    return@Thread
                }
                vlmLoaded = true
            }
            val prompt = NativeBrain.visionPrompt(srcW, srcH)
            val answer = runCatching { NativeVlm.ask(buf, srcW, srcH, prompt) }.getOrNull()
            post {
                vlmBusy = false
                if (answer.isNullOrBlank()) {
                    status = "모델이 답하지 못했습니다 (사진이 너무 크거나 메모리 부족)"
                } else if (answer.trimStart().startsWith("{\"error\"")) {
                    status = "모델 오류: $answer"
                } else {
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
            val redraw = parsed?.let {
                DisplayRenderer().toBitmap(it.display, it.redrawW, it.redrawH, redrawScale)
            }
            val traceImg = parsed?.let { renderTraceLayer(it, srcW, srcH) }
            val ms = System.currentTimeMillis() - t0
            post {
                analysis = parsed
                vision = parsed?.vision
                cutout = cutBmp
                redrawBitmap = redraw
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
            }
        }.start()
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

    /* ── 저장 · 내보내기 ───────────────────────────────────────────── */

    fun savePng(): String {
        val bmp = redrawBitmap ?: return "재작도 결과가 없습니다"
        val name = "diagram-brain-${System.currentTimeMillis()}.png"
        return try {
            if (Build.VERSION.SDK_INT >= 29) {
                val values = ContentValues().apply {
                    put(MediaStore.Images.Media.DISPLAY_NAME, name)
                    put(MediaStore.Images.Media.MIME_TYPE, "image/png")
                    put(MediaStore.Images.Media.RELATIVE_PATH, "Pictures/DiagramBrain")
                }
                val uri = context.contentResolver.insert(MediaStore.Images.Media.EXTERNAL_CONTENT_URI, values)
                    ?: return "저장 위치를 열지 못했습니다"
                context.contentResolver.openOutputStream(uri)?.use { bmp.compress(Bitmap.CompressFormat.PNG, 100, it) }
                "PNG 저장 완료 · Pictures/DiagramBrain/$name"
            } else {
                val dir = File(context.getExternalFilesDir(Environment.DIRECTORY_PICTURES), "DiagramBrain").apply { mkdirs() }
                val f = File(dir, name)
                f.outputStream().use { bmp.compress(Bitmap.CompressFormat.PNG, 100, it) }
                "PNG 저장 완료 · ${f.absolutePath}"
            }
        } catch (t: Throwable) {
            "PNG 저장 실패: ${t.message}"
        }
    }

    fun shareSvg(): String {
        val buf = rgba ?: return "먼저 계통도를 불러오세요"
        val bytes = NativeBrain.redrawSvg(buf, srcW, srcH, learnPath, edits.joinToString("\n"))
        val f = File(context.cacheDir, "diagram-brain-${System.currentTimeMillis()}.svg")
        f.writeBytes(bytes)
        val uri: Uri = FileProvider.getUriForFile(context, "${context.packageName}.fileprovider", f)
        val intent = Intent(Intent.ACTION_SEND).apply {
            type = "image/svg+xml"
            putExtra(Intent.EXTRA_STREAM, uri)
            putExtra(Intent.EXTRA_SUBJECT, "Rust LLM Diagram Brain — 자동 재작도")
            addFlags(Intent.FLAG_GRANT_READ_URI_PERMISSION)
        }
        context.startActivity(Intent.createChooser(intent, "SVG 내보내기").addFlags(Intent.FLAG_ACTIVITY_NEW_TASK))
        return "SVG 준비 완료 (${bytes.size / 1024}KB)"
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
