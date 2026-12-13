package com.hsh.diagrambrain

import org.json.JSONArray
import org.json.JSONObject
import java.io.File
import java.net.HttpURLConnection
import java.net.URL
import java.util.concurrent.atomic.AtomicBoolean

/**
 * v2.0.0 — 2단계(비전) 판독 결과.
 *
 * 1단계가 따라간 선 위에 모델이 읽은 **진짜 부품 이름과 흐름 방향**을 앉힌다.
 * 모델 런타임이 이 빌드에 없어도, 판독 JSON 만 있으면 그대로 앉는다
 * (같은 판독을 다른 기기·다른 도구에서 만들어 붙여넣어도 된다).
 */
data class VisionLabel(
    val text: String,
    val cat: String,
    val x: Float,
    val y: Float,
    val w: Float,
    val h: Float,
    /** 1단계 상자와 맞았는가 (false 면 이름표만 그린다) */
    val matched: Boolean,
    val conf: Float,
)

data class VisionLink(
    val from: String,
    val to: String,
    val medium: String,
    val ax: Float,
    val ay: Float,
    val bx: Float,
    val by: Float,
    /** 앉힌 따라간 선 번호 (없으면 -1) */
    val line: Int,
    val reversed: Boolean,
    val conf: Float,
)

data class VisionInfo(
    val model: String,
    val title: String,
    val matched: Int,
    val extra: Int,
    val flows: Int,
    val flowsLost: Int,
    val relabeled: Int,
    val labels: List<VisionLabel>,
    val links: List<VisionLink>,
) {
    val parts: Int get() = matched + extra
    /** 화면 요약 한 줄 */
    fun headline(): String =
        "$model 판독 · 부품 $parts (맞춤 $matched · 새 이름표 $extra) · 흐름 ${flows + flowsLost} (선에 앉힘 $flows)"
}

object VisionParser {
    /** 분석 JSON 의 `vision` 블록을 읽는다. 없거나 0개면 null. */
    fun parse(o: JSONObject): VisionInfo? {
        val v = o.optJSONObject("vision") ?: return null
        if (v.optInt("active", 0) != 1) return null
        val labels = mutableListOf<VisionLabel>()
        val la: JSONArray = v.optJSONArray("labels") ?: JSONArray()
        for (i in 0 until la.length()) {
            val l = la.getJSONObject(i)
            labels.add(
                VisionLabel(
                    text = l.optString("t"),
                    cat = l.optString("cat"),
                    x = l.optDouble("x", 0.0).toFloat(),
                    y = l.optDouble("y", 0.0).toFloat(),
                    w = l.optDouble("w", 0.0).toFloat(),
                    h = l.optDouble("h", 0.0).toFloat(),
                    matched = l.optInt("m", 0) == 1,
                    conf = l.optDouble("conf", 0.0).toFloat(),
                )
            )
        }
        val links = mutableListOf<VisionLink>()
        val ka: JSONArray = v.optJSONArray("links") ?: JSONArray()
        for (i in 0 until ka.length()) {
            val k = ka.getJSONObject(i)
            links.add(
                VisionLink(
                    from = k.optString("from"),
                    to = k.optString("to"),
                    medium = k.optString("medium"),
                    ax = k.optDouble("ax", 0.0).toFloat(),
                    ay = k.optDouble("ay", 0.0).toFloat(),
                    bx = k.optDouble("bx", 0.0).toFloat(),
                    by = k.optDouble("by", 0.0).toFloat(),
                    line = k.optInt("line", -1),
                    reversed = k.optInt("rev", 0) == 1,
                    conf = k.optDouble("conf", 0.0).toFloat(),
                )
            )
        }
        return VisionInfo(
            model = v.optString("model", "Qwen3.5-4B"),
            title = v.optString("title"),
            matched = v.optInt("matched", 0),
            extra = v.optInt("extra", 0),
            flows = v.optInt("flows", 0),
            flowsLost = v.optInt("flowsLost", 0),
            relabeled = v.optInt("relabeled", 0),
            labels = labels,
            links = links,
        )
    }
}

/* ── 모델 내려받기 (공개 HF · 진행률 · 이어받기 · 크기 검증) ──────────── */

data class ModelFile(
    val name: String,
    val url: String,
    val bytes: Long,
    val resume: Long,
    val sha256: String,
    val note: String,
)

data class ModelPlan(val total: Long, val files: List<ModelFile>) {
    companion object {
        /** Rust(dg_model_plan) 가 준 계획을 읽는다. */
        fun parse(json: String): ModelPlan? {
            val o = runCatching { JSONObject(json) }.getOrNull() ?: return null
            if (!o.optBoolean("ok", false)) return null
            val out = mutableListOf<ModelFile>()
            val a: JSONArray = o.optJSONArray("files") ?: JSONArray()
            for (i in 0 until a.length()) {
                val f = a.getJSONObject(i)
                out.add(
                    ModelFile(
                        name = f.optString("name"),
                        url = f.optString("url"),
                        bytes = f.optLong("bytes"),
                        resume = f.optLong("resume"),
                        sha256 = f.optString("sha256"),
                        note = f.optString("note"),
                    )
                )
            }
            return ModelPlan(o.optLong("total"), out)
        }
    }
}

data class ModelFileState(val name: String, val expected: Long, val have: Long, val status: String, val arch: String) {
    val pct: Float get() = if (expected <= 0) 0f else (have.toDouble() / expected * 100.0).coerceIn(0.0, 100.0).toFloat()
}

data class ModelState(
    val total: Long,
    val have: Long,
    val files: List<ModelFileState>,
) {
    val pct: Float get() = if (total <= 0) 0f else (have.toDouble() / total * 100.0).coerceIn(0.0, 100.0).toFloat()
    val complete: Boolean get() = total > 0 && have >= total

    companion object {
        fun parse(json: String): ModelState? {
            val o = runCatching { JSONObject(json) }.getOrNull() ?: return null
            if (!o.optBoolean("ok", false)) return null
            val files = mutableListOf<ModelFileState>()
            val a: JSONArray = o.optJSONArray("files") ?: JSONArray()
            for (i in 0 until a.length()) {
                val f = a.getJSONObject(i)
                files.add(
                    ModelFileState(
                        name = f.optString("name"),
                        expected = f.optLong("expected"),
                        have = f.optLong("have"),
                        status = f.optString("status"),
                        arch = f.optString("arch"),
                    )
                )
            }
            return ModelState(o.optLong("total"), o.optLong("have"), files)
        }
    }
}

/** 받는 도중의 진행 상황 — 화면이 그대로 쓴다. */
data class DownloadProgress(
    val running: Boolean,
    val file: String,
    val bytes: Long,
    val total: Long,
    val message: String,
) {
    val pct: Float get() = if (total <= 0) 0f else (bytes.toDouble() / total * 100.0).coerceIn(0.0, 100.0).toFloat()
}

/**
 * 공개 Hugging Face 주소에서 GGUF 두 개를 받는다.
 *
 * · 이어받기 — 이미 받은 길이로 `Range: bytes=N-` 를 보내 이어 쓴다(끊겨도 이어서).
 * · 진행률 — 파일별·전체 바이트를 세어 1초에 몇 번 알린다.
 * · 취소 — `cancel()` 이 다음 조각에서 멈추고, 받은 데까지는 남는다(다시 누르면 이어받기).
 * · 검증 — 다 받으면 Rust 가 크기·SHA-256·GGUF 머리를 확인한다(dg_model_verify).
 */
class ModelDownloader(
    private val dir: String,
    private val onProgress: (DownloadProgress) -> Unit,
    private val onDone: (String) -> Unit,
) {
    private val stop = AtomicBoolean(false)
    @Volatile private var thread: Thread? = null

    val running: Boolean get() = thread?.isAlive == true

    fun cancel() {
        stop.set(true)
    }

    fun start(plan: ModelPlan) {
        if (running) return
        stop.set(false)
        thread = Thread {
            for (f in plan.files) {
                if (stop.get()) break
                val target = File(dir, f.name)
                target.parentFile?.mkdirs()
                var have = if (target.exists()) target.length() else 0L
                if (have > f.bytes) {
                    target.delete()
                    have = 0
                }
                if (have == f.bytes) continue
                var lastTick = 0L
                try {
                    val conn = (URL(f.url).openConnection() as HttpURLConnection).apply {
                        connectTimeout = 20_000
                        readTimeout = 30_000
                        instanceFollowRedirects = true
                        setRequestProperty("User-Agent", "DiagramBrain/2.0")
                        if (have > 0) setRequestProperty("Range", "bytes=$have-")
                    }
                    if (conn.responseCode !in 200..299) {
                        onDone("받기 실패: HTTP ${conn.responseCode} (${f.name})")
                        return@Thread
                    }
                    // 206 이 아니면 서버가 이어받기를 거부한 것 → 처음부터
                    if (have > 0 && conn.responseCode != 206) have = 0
                    conn.inputStream.use { input ->
                        java.io.FileOutputStream(target, have > 0).use { out ->
                            val buf = ByteArray(1 shl 20)
                            while (!stop.get()) {
                                val n = input.read(buf)
                                if (n <= 0) break
                                out.write(buf, 0, n)
                                have += n
                                val now = System.currentTimeMillis()
                                if (now - lastTick > 250) {
                                    lastTick = now
                                    onProgress(
                                        DownloadProgress(true, f.name, have, f.bytes, "받는 중 ${f.name}")
                                    )
                                }
                            }
                            out.flush()
                        }
                    }
                    conn.disconnect()
                } catch (t: Throwable) {
                    if (!stop.get()) {
                        onDone("받기 중 오류: ${t.message ?: t.javaClass.simpleName}")
                        return@Thread
                    }
                }
                onProgress(DownloadProgress(true, f.name, have, f.bytes, "받는 중 ${f.name}"))
                if (stop.get()) {
                    onDone("취소했습니다 · ${f.name} ${have / (1 shl 20)}MB 까지 저장 (다시 누르면 이어받기)")
                    return@Thread
                }
            }
            if (stop.get()) {
                onDone("취소했습니다 (다시 누르면 이어받기)")
                return@Thread
            }
            // ── 다 받았으면 Rust 가 검증한다 ──
            onProgress(DownloadProgress(true, "", plan.total, plan.total, "검증 중 (크기 · SHA-256 · GGUF 머리)"))
            val bad = mutableListOf<String>()
            for (f in plan.files) {
                val verdict = runCatching { NativeBrain.modelVerify(dir, f.name) }.getOrDefault("")
                val ok = runCatching { JSONObject(verdict).optBoolean("ok", false) }.getOrDefault(false)
                if (!ok) {
                    val msg = runCatching { JSONObject(verdict).optString("message") }.getOrDefault("검증 실패")
                    bad.add("${f.name}: $msg")
                }
            }
            onDone(if (bad.isEmpty()) "모델 준비 완료 — 두 파일 모두 검증되었습니다" else "검증 실패 · ${bad.joinToString(" / ")}")
        }.also { it.isDaemon = true; it.start() }
    }
}
