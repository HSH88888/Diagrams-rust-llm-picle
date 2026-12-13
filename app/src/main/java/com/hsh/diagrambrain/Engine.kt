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
    var status by mutableStateOf("사진을 고르거나 아래 샘플 계통도를 눌러 주세요")
    var source by mutableStateOf<Bitmap?>(null)
    var cutout by mutableStateOf<Bitmap?>(null)
    var analysis by mutableStateOf<Analysis?>(null)
    var redrawBitmap by mutableStateOf<Bitmap?>(null)
    var selectedNode by mutableStateOf<DiagNode?>(null)
    var selectedEdge by mutableStateOf<DiagEdge?>(null)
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

    private var rgba: ByteArray? = null
    private var srcW = 0
    private var srcH = 0
    val edits = mutableListOf<String>()
    val learnPath: String = File(context.filesDir, "brain_learn.txt").absolutePath

    fun init() {
        learnCount = runCatching { File(learnPath).readLines().count { it.isNotBlank() } }.getOrDefault(0)
    }

    /* ── 입력 ─────────────────────────────────────────────────────── */

    fun loadBitmap(bmp: Bitmap) {
        val maxSide = 1600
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
            val json = NativeBrain.analyze(buf, srcW, srcH, learnPath, editText)
            val parsed = AnalysisParser.parse(json)
            val cutBytes = NativeBrain.cutout(buf, srcW, srcH)
            val cutBmp = rgbaToBitmap(cutBytes, srcW, srcH)
            val redraw = parsed?.let {
                DisplayRenderer().toBitmap(it.display, it.redrawW, it.redrawH, redrawScale)
            }
            val ms = System.currentTimeMillis() - t0
            post {
                analysis = parsed
                cutout = cutBmp
                redrawBitmap = redraw
                busy = false
                status = if (parsed == null) {
                    "분석하지 못했습니다"
                } else {
                    "${parsed.domainKo} · 노드 ${parsed.nodes.size}개 · 연결 ${parsed.edges.size}개 · 계통 ${parsed.loops.size}개 · ${ms}ms"
                }
            }
        }.start()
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
