package com.hsh.diagrambrain

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config
import org.json.JSONObject

/**
 * v2.0.0 — 2단계(비전) 판독 계약 시험.
 * 모델은 없어도 결과 JSON 의 모양은 지금 고정해 둔다(런타임이 붙으면 그대로 쓴다).
 */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [34])
class VisionTest {

    private fun payload(vision: String?): String {
        val base = """
        {"ok":true,"w":800,"h":600,"domainKo":"전기·수배전","nodes":[
          {"id":0,"x":10,"y":10,"w":100,"h":60,"label":"DS","cat":"source","catKo":"수전 인입","role":"Source","conf":0.9,"vis":1},
          {"id":1,"x":300,"y":10,"w":100,"h":60,"label":"CB1","cat":"breaker","catKo":"차단기","role":"Control","conf":0.9,"vis":1},
          {"id":2,"x":500,"y":10,"w":100,"h":60,"label":"상자","cat":"panel","catKo":"배전반","role":"Transform","conf":0.4,"vis":0}
        ],"edges":[],"loops":[],"lines":{"count":0,"matchPct":0},"traced":[]}
        """.trimIndent()
        val o = JSONObject(base)
        if (vision != null) o.put("vision", JSONObject(vision))
        return o.toString()
    }

    @Test
    fun vision_block_is_read() {
        val a = AnalysisParser.parse(
            payload(
                """{"active":1,"model":"Qwen3.5-4B","title":"수배전","summary":"한전 전력을 받아 변압기로 낮춰 각 반으로 보내는 수배전 계통도입니다. 전력은 DS → CB1 로 흐릅니다.","matched":2,"extra":1,"flows":1,"flowsLost":1,
                    "relabeled":1,"labels":[{"t":"DS","cat":"source","x":10,"y":10,"w":100,"h":60,"m":1,"conf":0.9}],
                    "links":[{"from":"DS","to":"CB1","medium":"power","ax":60,"ay":40,"bx":350,"by":40,"line":3,"rev":0,"conf":0.9}]}"""
            )
        )!!
        val v = a.vision!!
        assertEquals("Qwen3.5-4B", v.model)
        assertEquals(2, v.matched)
        assertEquals(1, v.labels.size)
        assertEquals(1, v.links.size)
        assertEquals(3, v.links[0].line)
        assertTrue(v.headline().contains("Qwen3.5-4B"))
        // v2.0.2 — 한국어 회로 해석이 함께 읽힌다
        assertTrue("회로 해석이 읽히지 않았습니다: '${v.summary}'", v.summary.startsWith("한전 전력을 받아"))
        assertTrue(v.summary.endsWith("흐릅니다."))
        assertTrue(v.hasSummary)
        // 노드의 vis 도 함께 읽혀야 한다(과검출 억제에 쓰인다)
        assertEquals(listOf(1, 1, 0), a.nodes.map { it.vis })
    }

    @Test
    fun no_vision_block_means_stage_one_only() {
        val a = AnalysisParser.parse(payload(null))!!
        assertNull(a.vision)
        assertEquals(3, a.nodes.size)
    }

    @Test
    fun active_zero_is_treated_as_off() {
        val a = AnalysisParser.parse(payload("""{"active":0}"""))!!
        assertNull(a.vision)
    }

    @Test
    fun summary_is_optional_and_stays_blank() {
        // 모델이 해석을 안 줘도 판독은 그대로 쓸 수 있다(화면만 카드를 숨긴다)
        val a = AnalysisParser.parse(
            payload("""{"active":1,"model":"Qwen3.5-4B","matched":1,"extra":0,"flows":0,"flowsLost":0,"labels":[],"links":[]}""")
        )!!
        val v = a.vision!!
        assertEquals("", v.summary)
        assertFalse(v.hasSummary)
        // 공백만 있으면 없는 것으로 본다
        val b = AnalysisParser.parse(
            payload("""{"active":1,"summary":"   ","labels":[],"links":[]}""")
        )!!
        assertFalse(b.vision!!.hasSummary)
    }

    @Test
    fun broken_reply_does_not_blow_up_the_parser() {
        val a = AnalysisParser.parse(payload("""{"active":1,"labels":"이상한 값","links":null}"""))!!
        assertNotNull(a.vision)
        assertEquals(0, a.vision!!.labels.size)
        assertEquals(0, a.vision!!.links.size)
    }
}
