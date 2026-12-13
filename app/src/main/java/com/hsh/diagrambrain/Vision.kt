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
    /** v2.0.2 — 이 회로/계통도가 무엇인지와 전체 흐름을 한국어 2~3문장으로 쓴 해석(없으면 빈 문자열) */
    val summary: String = "",
    val matched: Int,
    val extra: Int,
    val flows: Int,
    val flowsLost: Int,
    val relabeled: Int,
    val labels: List<VisionLabel>,
    val links: List<VisionLink>,
) {
    val parts: Int get() = matched + extra
    /** 화면에 띄울 회로 해석이 있는가 */
    val hasSummary: Boolean get() = summary.isNotBlank()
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
            summary = v.optString("summary").trim(),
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

/** 받기 결과 — 창이 색을 고른다(파랑 진행 · 초록 완료 · 빨강 실패 · 회색 취소). */
enum class DmOutcome { COMPLETE, FAILED, CANCELED }

/** 사람이 읽는 속도 — 12.3MB/s */
fun speedText(bps: Long): String {
    if (bps <= 0) return ""
    return if (bps >= (1L shl 20)) {
        String.format(java.util.Locale.US, "%.1fMB/s", bps.toDouble() / (1 shl 20).toDouble())
    } else {
        "${bps / 1024}KB/s"
    }
}

/**
 * 받는 도중의 진행 상황 — 화면이 그대로 쓴다.
 *
 * `running` 이 false 가 되어도 `message` 는 남는다. v2.0.1 부터 창은
 * `message` 가 비어 있지 않으면 언제나 보여 준다(예전에는 running 일 때만 보여서
 * "받기 실패: …" 가 사라졌다).
 */
data class DownloadProgress(
    val running: Boolean,
    val file: String,
    val bytes: Long,
    val total: Long,
    val message: String,
    /** 이 파일 앞에 이미 다 받아 둔 양 (계획 전체 기준) */
    val doneBefore: Long = 0,
    val planTotal: Long = 0,
    /** 지금 속도 (B/s, 0 이면 아직 모름) */
    val bps: Long = 0,
    /** 끝났을 때의 결과 — running=false 와 함께 온다 */
    val outcome: DmOutcome? = null,
) {
    val pct: Float get() = if (total <= 0) 0f else (bytes.toDouble() / total * 100.0).coerceIn(0.0, 100.0).toFloat()
    /** 계획 전체에서 본 진행량·진행률 */
    val overallHave: Long get() = doneBefore + bytes
    val overallPct: Float
        get() = if (planTotal <= 0) 0f else (overallHave.toDouble() / planTotal * 100.0).coerceIn(0.0, 100.0).toFloat()

    /** 창에 보일 한 줄 — 메시지가 비었을 때만 숨긴다. */
    fun line(): String? {
        if (message.isEmpty()) return null
        if (!running) return message
        if (total <= 0) return message
        val mb = "${bytes / (1 shl 20)}/${total / (1 shl 20)}MB"
        val sp = speedText(bps)
        return "$message · $mb · ${pct.toInt()}%" + if (sp.isEmpty()) "" else " · $sp"
    }

    companion object {
        /** 아직 아무것도 시작하지 않았을 때의 빈 상태 */
        fun idle(): DownloadProgress = DownloadProgress(false, "", 0, 0, "")
    }
}

/* ── HTTP: 리다이렉트를 직접 따라간다 ───────────────────────────────── */

/**
 * v2.0.1 — `huggingface.co` 는 302 로 다른 호스트(`us.aws.cdn.hf.co`,
 * `cas-bridge.xethub.hf.co` 등)로 넘긴다. 안드로이드 `HttpURLConnection` 의
 * 자동 추적은 이런 **호스트가 바뀌는** 리다이렉트에서 요청 헤더(`Range`)를
 * 잃거나 302 를 그대로 돌려주기 때문에, 여기서 직접 따라간다.
 *
 * · 301/302/303/307/308 을 최대 [MAX_HOPS] 번 따라간다
 * · 한 칸 넘어갈 때마다 `extra` 헤더(`Range`)를 **그 주소에 다시** 붙인다
 * · `Accept-Encoding: identity` — 압축이 걸리면 Content-Length 와 진행률이 어긋난다
 */
object HttpFetch {
    const val MAX_HOPS = 8
    val REDIRECT_CODES = setOf(301, 302, 303, 307, 308)

    data class Reply(
        val conn: HttpURLConnection,
        val url: URL,
        /** 마지막 응답 코드(2xx/4xx/5xx) */
        val code: Int,
        /** 따라간 리다이렉트 횟수 */
        val hops: Int,
        /** 지나온 주소들 (로그·오류 메시지용) */
        val chain: List<String>,
    )

    /** `Range: bytes=$have-` 를 붙여 열고, 30x 는 직접 따라간다. */
    fun open(url: String, have: Long, headers: Map<String, String> = emptyMap()): Reply {
        var cur = URL(url)
        val chain = mutableListOf(cur.host)
        var hops = 0
        while (true) {
            val c = (cur.openConnection() as HttpURLConnection).apply {
                connectTimeout = 20_000
                readTimeout = 30_000
                instanceFollowRedirects = false
                useCaches = false
                setRequestProperty("User-Agent", "DiagramBrain/2.0.2")
                setRequestProperty("Accept", "*/*")
                // 압축을 끄면 Content-Length 가 실제 바이트 수와 같아 진행률이 정확하다
                setRequestProperty("Accept-Encoding", "identity")
                if (have > 0) setRequestProperty("Range", "bytes=$have-")
                headers.forEach { (k, v) -> setRequestProperty(k, v) }
            }
            val code = c.responseCode
            val loc = c.getHeaderField("Location")
            if (code !in REDIRECT_CODES) return Reply(c, cur, code, hops, chain)
            c.disconnect()
            if (loc.isNullOrBlank()) return Reply(c, cur, code, hops, chain)
            hops++
            if (hops > MAX_HOPS) throw java.io.IOException("리다이렉트가 너무 많습니다 (${MAX_HOPS}회 초과)")
            // 상대 주소(`/api/...`)도, 다른 호스트의 절대 주소도 모두 따라간다
            cur = URL(cur, loc.trim())
            chain.add(cur.host)
        }
    }
}

/* ── 모델 내려받기 ──────────────────────────────────────────────────── */

/**
 * 공개 Hugging Face 주소에서 GGUF 두 개를 받는다.
 *
 * · 리다이렉트 — `HttpFetch` 가 30x 를 직접 따라간다(v2.0.1).
 * · 이어받기 — 이미 받은 길이로 `Range: bytes=N-` 를 **매 연결마다** 보낸다.
 *               서버가 200 으로 답하면(이어받기 거부) 그 파일은 처음부터 다시 쓴다.
 * · 끊김 — 4번까지 다시 잇는다(디스크에 있는 데서 이어서).
 * · 진행률 — 400ms 마다 파일별·전체 바이트와 속도를 알린다.
 * · 취소 — `cancel()` 이 다음 조각에서 멈추고, 받은 데까지는 남는다.
 * · 검증 — 다 받으면 Rust 가 크기·SHA-256·GGUF 머리를 확인한다(dg_model_verify).
 */
class ModelDownloader(
    private val dir: String,
    private val onProgress: (DownloadProgress) -> Unit,
    private val onDone: (String, DmOutcome) -> Unit,
) {
    private val stop = AtomicBoolean(false)
    @Volatile private var thread: Thread? = null

    val running: Boolean get() = thread?.isAlive == true

    fun cancel() {
        stop.set(true)
    }

    private fun haveOf(target: File): Long = if (target.exists()) target.length() else 0L

    private fun stopBefore(f: ModelFile, have: Long): Boolean {
        onProgress(DownloadProgress(false, f.name, have, f.bytes, "취소했습니다 · ${f.name} ${have / (1 shl 20)}MB 까지 저장 (다시 누르면 이어받기)", outcome = DmOutcome.CANCELED))
        onDone("취소했습니다 · ${f.name} ${have / (1 shl 20)}MB 까지 저장 (다시 누르면 이어받기)", DmOutcome.CANCELED)
        return true
    }

    /** 파일 하나를 끝까지 받는다. 끝났으면 true, 실패·취소면 false. */
    private fun fetch(f: ModelFile, doneBefore: Long, planTotal: Long): Boolean {
        val target = File(dir, f.name)
        target.parentFile?.mkdirs()
        var have = haveOf(target)
        if (have > f.bytes) {
            target.delete()
            have = 0
        }
        if (have == f.bytes) return true

        var last = have
        var lastTick = 0L
        var lastSpeedAt = System.currentTimeMillis()
        var bps = 0L
        val attempts = 4
        var attempt = 0

        fun tick(force: Boolean = false) {
            val now = System.currentTimeMillis()
            if (!force && now - lastTick < 400) return
            val dt = now - lastSpeedAt
            if (dt >= 900) {
                bps = ((have - last) * 1000.0 / dt).toLong().coerceAtLeast(0)
                last = have
                lastSpeedAt = now
            }
            lastTick = now
            onProgress(
                DownloadProgress(
                    true, f.name, have, f.bytes, "받는 중 ${f.name}",
                    doneBefore = doneBefore, planTotal = planTotal, bps = if (force) 0 else bps,
                )
            )
        }

        while (attempt < attempts) {
            attempt++
            if (stop.get()) { stopBefore(f, have); return false }
            have = haveOf(target)
            if (have == f.bytes) return true
            var conn: HttpURLConnection? = null
            try {
                val r = HttpFetch.open(f.url, have)
                conn = r.conn
                val code = codearoundZero(r.code)
                if (code == 416 && have > 0) {
                    // "그 위치부터는 없다" → 크기 기록이 어긋났다. 처음부터.
                    runCatching { conn.disconnect() }
                    target.delete()
                    have = 0
                    continue
                }
                if (code !in 200..299) {
                    runCatching { conn.disconnect() }
                    val hint = when (code) {
                        401, 403 -> "공개 주소가 막혔습니다 (로그인·이용 제한)"
                        404 -> "주소가 바뀌었습니다 (저장소에서 파일이 사라짐)"
                        416 -> "이어받을 위치를 서버가 거절"
                        429 -> "요청이 너무 잦습니다 (잠시 뒤 다시)"
                        in 500..599 -> "서버 쪽 일시 오류"
                        else -> "서버가 거절"
                    }
                    val th = if (r.hops > 0) " · 거친 곳 ${r.chain.joinToString(" → ")}" else ""
                    val msg = "받기 실패: HTTP $code — $hint · ${f.name}$th"
                    onDone(msg, DmOutcome.FAILED)
                    return false
                }
                // 200 = 서버가 이어받기를 거부하고 처음부터 보냄 → 파일을 새로 쓴다
                var append = have > 0 && code == 206
                if (have > 0 && code == 200) {
                    have = 0
                    append = false
                }
                tick(force = true)
                val input = conn.inputStream
                java.io.FileOutputStream(target, append).use { out ->
                    if (!append && target.length() > 0) {
                        // FileOutputStream(target,false) 이 이미 비웠지만, 확실히 0 에서 센다
                        have = 0
                    }
                    val buf = ByteArray(1 shl 20)
                    while (!stop.get()) {
                        val n = input.read(buf)
                        if (n <= 0) break
                        out.write(buf, 0, n)
                        have += n
                        tick()
                    }
                    out.flush()
                }
                runCatching { input.close() }
                runCatching { conn.disconnect() }
            } catch (t: Throwable) {
                runCatching { conn?.disconnect() }
                if (stop.get()) { stopBefore(f, have); return false }
                val raw = t.message ?: t.javaClass.simpleName
                // 권한이 없으면 다시 잇는 것도 소용없다 — 바로 그 사실을 말한다
                if (t is SecurityException || raw.contains("EACCES") || raw.contains("Permission denied")) {
                    onDone("받기 실패: 인터넷을 쓸 수 없습니다 (INTERNET 권한) · $raw", DmOutcome.FAILED)
                    return false
                }
                if (attempt >= attempts) {
                    val msg = "받기 중 오류: $raw · ${f.name} (${attempt}번 시도)"
                    onDone(msg, DmOutcome.FAILED)
                    return false
                }
                onProgress(
                    DownloadProgress(
                        true, f.name, have, f.bytes,
                        "끊겨 다시 잇는 중 (${attempt}/${attempts}) · ${f.name}",
                        doneBefore = doneBefore, planTotal = planTotal,
                    )
                )
                runCatching { Thread.sleep(1200) }
                continue
            }
            if (stop.get()) { stopBefore(f, have); return false }
            have = haveOf(target)
            if (have >= f.bytes) {
                tick(force = true)
                return true
            }
            if (attempt >= attempts) break
            // 연결은 끝났는데 크기가 모자람(짧게 끊긴 응답) → 이어서 다시
        }
        onDone("받기 실패: ${f.name} 를 끝까지 받지 못했습니다 (${have}/${f.bytes}바이트) · 다시 누르면 이어받기", DmOutcome.FAILED)
        return false
    }

    /** Kotlin 이 `-1` 을 돌려주는 경우가 있어 0 으로 눕힌다(HttpURLConnection 계약상 0 = 실패). */
    private fun codearoundZero(code: Int): Int = if (code < 0) 0 else code

    fun start(plan: ModelPlan) {
        if (running) return
        stop.set(false)
        thread = Thread {
            var doneBefore = 0L
            for (f in plan.files) {
                if (stop.get()) {
                    onDone("취소했습니다 (다시 누르면 이어받기)", DmOutcome.CANCELED)
                    return@Thread
                }
                if (!fetch(f, doneBefore, plan.total)) return@Thread
                doneBefore += f.bytes
            }
            if (stop.get()) {
                onDone("취소했습니다 (다시 누르면 이어받기)", DmOutcome.CANCELED)
                return@Thread
            }
            // ── 다 받았으면 Rust 가 검증한다 ──
            onProgress(
                DownloadProgress(
                    true, "", plan.total, plan.total, "검증 중 (크기 · SHA-256 · GGUF 머리)",
                    doneBefore = 0, planTotal = plan.total,
                )
            )
            val bad = mutableListOf<String>()
            for (f in plan.files) {
                val verdict = runCatching { NativeBrain.modelVerify(dir, f.name) }.getOrDefault("")
                val ok = runCatching { JSONObject(verdict).optBoolean("ok", false) }.getOrDefault(false)
                if (!ok) {
                    val msg = runCatching { JSONObject(verdict).optString("message") }.getOrDefault("검증 실패")
                    bad.add("${f.name}: $msg")
                }
            }
            if (bad.isEmpty()) {
                val msg = "모델 준비 완료 — 두 파일 모두 검증되었습니다"
                onProgress(DownloadProgress(false, "", plan.total, plan.total, msg, planTotal = plan.total, outcome = DmOutcome.COMPLETE))
                onDone(msg, DmOutcome.COMPLETE)
            } else {
                val msg = "검증 실패 · ${bad.joinToString(" / ")}"
                onDone(msg, DmOutcome.FAILED)
            }
        }.also { it.isDaemon = true; it.start() }
    }
}
