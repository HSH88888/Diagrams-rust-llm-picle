package com.hsh.diagrambrain

import org.json.JSONArray
import org.json.JSONObject

/** Rust 엔진(.so)과의 얇은 다리. 글자는 UTF-8 JSON, 픽셀은 RGBA 바이트. */
object NativeBrain {
    val available: Boolean = try {
        System.loadLibrary("diagrambrain")
        true
    } catch (t: Throwable) {
        false
    }

    external fun version(): Int
    external fun selftest(): Int
    external fun analyze(rgba: ByteArray, w: Int, h: Int, learnPath: String, edits: String): String
    external fun cutout(rgba: ByteArray, w: Int, h: Int): ByteArray
    external fun redrawPng(rgba: ByteArray, w: Int, h: Int, learnPath: String, edits: String): ByteArray
    external fun redrawSvg(rgba: ByteArray, w: Int, h: Int, learnPath: String, edits: String): ByteArray
    external fun sample(idx: Int): String
    external fun learn(path: String, line: String): Boolean

    // ── v2.0.0: 2단계(비전) 판독 · 모델 내려받기 ──
    external fun analyzeVision(rgba: ByteArray, w: Int, h: Int, learnPath: String, edits: String, vision: String): String
    external fun visionPrompt(w: Int, h: Int): String
    external fun modelPlan(dir: String): String
    external fun modelState(dir: String): String
    external fun modelVerify(dir: String, name: String): String
}

/**
 * 4B 온디바이스 런타임(선택). 이 빌드에는 .so 가 없다 — vlm/README.md.
 * 있으면 앱이 사진을 직접 판독하고, 없으면 "런타임 없음"을 정직하게 알린다.
 */
object NativeVlm {
    val available: Boolean = try {
        System.loadLibrary("diagramvlm")
        true
    } catch (t: Throwable) {
        false
    }

    external fun version(): Int
    external fun load(dir: String): Int
    external fun state(): String
    external fun ask(rgba: ByteArray, w: Int, h: Int, prompt: String): String

    /**
     * v2.1.3 — 안드로이드 인증서 검증(rustls-platform-verifier)을 켠다. 0 = 성공.
     *
     * 왜 필요한가: 4B 를 올리면 mistral.rs 가 GGUF 머리말로 원본 모델을 찾아
     * Hugging Face 에 `config.json` 같은 곁파일을 물어본다. 그 HTTP(hf-hub → reqwest 0.13)는
     * 인증서 검증을 `rustls-platform-verifier` 에 맡기는데, 그 크레이트는 **JVM·Context 를
     * 먼저 받아 두지 않으면** 검증하는 순간 이렇게 panic 한다:
     *
     *     Expect rustls-platform-verifier to be initialized (android.rs:90)
     *
     * 그래서 앱이 뜰 때 한 번, 모델을 올리기 전에 또 한 번(멱등) Context 를 넘긴다.
     * 이 함수는 private 이다 — JNI 이름은 `Java_com_hsh_diagrambrain_NativeVlm_initContext`.
     */
    private external fun initContext(context: android.content.Context): Int

    /**
     * v2.1.3 — 위 초기화를 감싸 앱이 죽지 않게 부른다.
     * .so 가 이 함수를 아직 안 가진 옛 빌드여도(UnsatisfiedLinkError) false 만 돌려준다.
     */
    fun prepareTls(context: android.content.Context): Boolean {
        if (!available) return false
        return runCatching { initContext(context) == 0 }.getOrDefault(false)
    }

    /**
     * v2.1.0 — `load` 가 실패한 진짜 까닭(anyhow 오류 문자열).
     *
     * 예전에는 `load` 가 실패를 `-1` 로만 돌려줘서 화면에 "코드 -1" 밖에 쓸 수 없었다.
     * 이제 Rust 가 마지막 실패 문장을 남기고, 여기서 그대로 읽는다.
     * 한국어: 런타임 .so 가 이 함수를 아직 안 가진 빌드여도 앱이 죽지 않게 감싼다(빈 문자열).
     */
    fun lastError(): String = try {
        lastErrorNative()
    } catch (t: Throwable) {
        ""
    }

    private external fun lastErrorNative(): String
}

data class DiagNode(
    val id: Int,
    val x: Int,
    val y: Int,
    val w: Int,
    val h: Int,
    val kind: String,
    val label: String,
    val cat: String,
    val catKo: String,
    val role: String,
    val stage: Int,
    val conf: Float,
    val gi: Int,
    val go: Int,
    val key: String,
    val hue: Int = 7,
    val color: String = "3c4658",
    val loop: Int = 0,
    /** v2.0.0 — 비전이 확인한 부품이면 1 (판독이 켜져 있을 때 0 은 숨긴다) */
    val vis: Int = 0,
)

data class DiagEdge(
    val a: Int,
    val b: Int,
    val arrow: Boolean,
    val known: Boolean,
    val pts: List<Pair<Float, Float>>,
    val medium: String = "unknown",
    val mediumKo: String = "미상",
    val loop: Int = 0,
    val color: String = "8b949e",
    val dirConf: Float = 0.5f,
)

/** 하나의 흐름 계통(루프) — 색이 곧 매체다. */
data class DiagLoop(
    val id: Int,
    val medium: String,
    val mediumKo: String,
    val color: String,
    val name: String,
    val path: String,
    val edges: Int,
    val nodeIds: List<Int>,
)

data class FlowPath(
    val loop: Int,
    val color: String,
    val pts: List<Pair<Float, Float>>,
)

/** v1.1.2 — 종이에서 그대로 따라간 선 하나. fill 이면 내부를 채우는 면(꽉 찬 기호). */
data class DiagLine(
    val id: Int,
    val pts: List<Pair<Float, Float>>,
    val width: Float = 1f,
    val color: String = "1b2430",
    val len: Float = 0f,
    val pass: Int = 1,
    val a: Int = -1,
    val b: Int = -1,
    val fill: Boolean = false,
)

data class Analysis(
    val w: Int,
    val h: Int,
    val scale: Int,
    val inkRatio: Float,
    val gridCols: Int,
    val gridRows: Int,
    val domainKo: String,
    val expertConf: Float,
    val avgConf: Float,
    val modelLoaded: Boolean,
    val modelParams: Int,
    val nodes: List<DiagNode>,
    val edges: List<DiagEdge>,
    val loops: List<DiagLoop>,
    val notes: List<String>,
    val summary: List<String>,
    val redrawW: Int,
    val redrawH: Int,
    val display: String,
    val redrawFlow: List<FlowPath>,
    val msTotal: Long,
    // ── v1.1.2: 선 먼저 따라가기 + 자가검증 ──
    val lines: List<DiagLine> = emptyList(),
    val lineMatchPct: Float = 0f,
    val lineRecallPct: Float = 0f,
    val linePrecisionPct: Float = 0f,
    val tracePasses: Int = 0,
    val lineInk: Int = 0,
    // ── v2.0.0: 2단계(비전) 판독 ──
    val vision: VisionInfo? = null,
)

object AnalysisParser {
    fun parse(json: String): Analysis? {
        val o = runCatching { JSONObject(json) }.getOrNull() ?: return null
        if (!o.optBoolean("ok", false)) return null
        val nodes = mutableListOf<DiagNode>()
        val na: JSONArray = o.optJSONArray("nodes") ?: JSONArray()
        for (i in 0 until na.length()) {
            val n = na.getJSONObject(i)
            nodes.add(
                DiagNode(
                    id = n.optInt("id"),
                    x = n.optInt("x"),
                    y = n.optInt("y"),
                    w = n.optInt("w"),
                    h = n.optInt("h"),
                    kind = n.optString("kind"),
                    label = n.optString("label"),
                    cat = n.optString("cat"),
                    catKo = n.optString("catKo"),
                    role = n.optString("role"),
                    stage = n.optInt("stage"),
                    conf = n.optDouble("conf", 0.0).toFloat(),
                    gi = n.optInt("gi"),
                    go = n.optInt("go"),
                    key = n.optString("key"),
                    hue = n.optInt("hue", 7),
                    color = n.optString("color", "3c4658"),
                    loop = n.optInt("loop", 0),
                    vis = n.optInt("vis", 0),
                )
            )
        }
        val edges = mutableListOf<DiagEdge>()
        val ea: JSONArray = o.optJSONArray("edges") ?: JSONArray()
        for (i in 0 until ea.length()) {
            val e = ea.getJSONObject(i)
            val pa = e.optJSONArray("pts") ?: JSONArray()
            val pts = ArrayList<Pair<Float, Float>>()
            for (k in 0 until pa.length()) {
                val p = pa.getJSONArray(k)
                pts.add(Pair(p.optDouble(0).toFloat(), p.optDouble(1).toFloat()))
            }
            edges.add(
                DiagEdge(
                    a = e.optInt("a"),
                    b = e.optInt("b"),
                    arrow = e.optBoolean("arrow"),
                    known = e.optBoolean("known"),
                    pts = pts,
                    medium = e.optString("medium", "unknown"),
                    mediumKo = e.optString("mediumKo", "미상"),
                    loop = e.optInt("loop", 0),
                    color = e.optString("color", "8b949e"),
                    dirConf = e.optDouble("dirConf", 0.5).toFloat(),
                )
            )
        }
        val loops = mutableListOf<DiagLoop>()
        val la: JSONArray = o.optJSONArray("loops") ?: JSONArray()
        for (i in 0 until la.length()) {
            val l = la.getJSONObject(i)
            val ids = mutableListOf<Int>()
            val laIds = l.optJSONArray("nodeIds") ?: JSONArray()
            for (k in 0 until laIds.length()) ids.add(laIds.optInt(k))
            loops.add(
                DiagLoop(
                    id = l.optInt("id"),
                    medium = l.optString("medium"),
                    mediumKo = l.optString("mediumKo"),
                    color = l.optString("color", "8b949e"),
                    name = l.optString("name"),
                    path = l.optString("path"),
                    edges = l.optInt("edges"),
                    nodeIds = ids,
                )
            )
        }
        val notes = o.optJSONArray("notes").toStringList()
        val summary = o.optJSONArray("summary").toStringList()
        val lo = o.optJSONObject("lines") ?: JSONObject()
        val traced = mutableListOf<DiagLine>()
        val ta: JSONArray = o.optJSONArray("traced") ?: JSONArray()
        for (i in 0 until ta.length()) {
            val t = ta.getJSONObject(i)
            val pa = t.optJSONArray("pts") ?: JSONArray()
            val pts = ArrayList<Pair<Float, Float>>(pa.length())
            for (k in 0 until pa.length()) {
                val p = pa.getJSONArray(k)
                pts.add(Pair(p.optDouble(0).toFloat(), p.optDouble(1).toFloat()))
            }
            traced.add(
                DiagLine(
                    id = t.optInt("id"),
                    pts = pts,
                    width = t.optDouble("w", 1.0).toFloat(),
                    color = t.optString("color", "1b2430"),
                    len = t.optDouble("len", 0.0).toFloat(),
                    pass = t.optInt("pass", 1),
                    a = t.optInt("a", -1),
                    b = t.optInt("b", -1),
                    fill = t.optInt("fill", 0) == 1,
                )
            )
        }
        val cut = o.optJSONObject("cutout") ?: JSONObject()
        val rw = o.optJSONObject("redraw") ?: JSONObject()
        val ms = o.optJSONObject("ms") ?: JSONObject()
        val total = ms.optLong("cutout") + ms.optLong("graph") + ms.optLong("brain") + ms.optLong("redraw")
        val flow = mutableListOf<FlowPath>()
        val fa = rw.optJSONArray("flow") ?: JSONArray()
        for (i in 0 until fa.length()) {
            val f = fa.getJSONObject(i)
            val pa = f.optJSONArray("pts") ?: JSONArray()
            val pts = ArrayList<Pair<Float, Float>>()
            for (k in 0 until pa.length()) {
                val p = pa.getJSONArray(k)
                pts.add(Pair(p.optDouble(0).toFloat(), p.optDouble(1).toFloat()))
            }
            flow.add(FlowPath(f.optInt("loop"), f.optString("color", "8b949e"), pts))
        }
        return Analysis(
            w = o.optInt("w"),
            h = o.optInt("h"),
            scale = o.optInt("scale", 1),
            inkRatio = cut.optDouble("ink", 0.0).toFloat(),
            gridCols = cut.optInt("gridCols"),
            gridRows = cut.optInt("gridRows"),
            domainKo = o.optString("domainKo"),
            expertConf = o.optDouble("expertConf", 0.0).toFloat(),
            avgConf = o.optDouble("avgConf", 0.0).toFloat(),
            modelLoaded = o.optInt("model", 0) == 1,
            modelParams = o.optInt("params", 0),
            nodes = nodes,
            edges = edges,
            loops = loops,
            notes = notes,
            summary = summary,
            redrawW = rw.optInt("w", 1000),
            redrawH = rw.optInt("h", 700),
            display = rw.optString("display"),
            redrawFlow = flow,
            msTotal = total,
            lines = traced,
            lineMatchPct = lo.optDouble("matchPct", 0.0).toFloat(),
            lineRecallPct = lo.optDouble("recallPct", 0.0).toFloat(),
            linePrecisionPct = lo.optDouble("precisionPct", 0.0).toFloat(),
            tracePasses = lo.optInt("passes", 0),
            lineInk = lo.optInt("ink", 0),
            vision = VisionParser.parse(o),
        )
    }

    private fun JSONArray?.toStringList(): List<String> {
        if (this == null) return emptyList()
        val out = ArrayList<String>(length())
        for (i in 0 until length()) out.add(optString(i))
        return out
    }
}
