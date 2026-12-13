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
        )
    }

    private fun JSONArray?.toStringList(): List<String> {
        if (this == null) return emptyList()
        val out = ArrayList<String>(length())
        for (i in 0 until length()) out.add(optString(i))
        return out
    }
}
