package com.hsh.diagrambrain

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNull
import org.junit.Assert.assertTrue
import org.junit.Test

/**
 * v2.1.2 — `4B로 읽기` 에서 앱이 문장 없이 튕기던 문제의 **기록 해석** 시험.
 *
 * 런타임(Rust)이 단계마다 남기는 `vlm_last_trace.log` 를 앱이 어떻게 읽는지,
 * 특히 "지난 실행이 도중에 끊겼다" 를 알아보는지를 화면 없이 확인한다.
 */
class VlmTraceTest {

    @Test
    fun crashMidLoadIsDetected() {
        // 앱이 step 3 에서 강제 종료 — end 줄이 없다
        val text = """
            --- 21:30:00Z (epoch 1797000000) load start (runtime v2.1.2 · maxEdge 768 · maxContext 2048) ---
            step 0: begin
            step 1: prepare_env
            step 2: tokio_rt
            step 3: builder_start (Qwen3.5-4B-Q4_K_M.gguf · mmproj-F16.gguf · maxEdge 768 · maxContext 2048 · cpu)
            mem before build: MemAvailable:    812345 kB
        """.trimIndent()

        val t = VlmTraceLog.parse(text)
        assertTrue("끊긴 실행으로 읽혀야 합니다", t.crashed)
        assertFalse(t.finishedCleanly)
        assertEquals("3: builder_start", t.stepName)
        val note = t.note()
        assertTrue("한 줄 안내가 있어야 합니다: $note", note != null && note.contains("step 3"))
        assertTrue("강제 종료 가능성을 말해야 합니다", note!!.contains("강제 종료"))
    }

    @Test
    fun cleanLoadHasNoNote() {
        val text = """
            --- 21:30:00Z load start ---
            step 1: prepare_env
            step 2: tokio_rt
            step 3: builder_start
            step 4: build_ok
            end: ok
        """.trimIndent()

        val t = VlmTraceLog.parse(text)
        assertFalse(t.crashed)
        assertTrue(t.finishedCleanly)
        assertNull("성공한 실행은 잔소리하지 않는다", t.note())
    }

    @Test
    fun loadErrorIsReportedButNotAsCrash() {
        // 프로세스는 살아 있었고 스스로 오류를 남겼다 → 튕김이 아니다
        val text = """
            --- 21:30:00Z load start ---
            step 1: prepare_env
            step 2: tokio_rt
            step 3: builder_start
            end: error -1 · 모델을 열지 못했습니다: No such file
        """.trimIndent()

        val t = VlmTraceLog.parse(text)
        assertFalse("오류를 남기고 끝났으면 튕김이 아니다", t.crashed)
        val note = t.note()
        assertTrue("기록 한 줄은 보여 준다: $note", note != null && note.startsWith("런타임 기록"))
        assertTrue(note!!.contains("No such file"))
    }

    @Test
    fun panicLineIsKeptForTheDialog() {
        val text = """
            --- 21:30:00Z load start ---
            step 3: builder_start
            panic: called `Option::unwrap()` on a `None` value (vlm/src/lib.rs:120)
            end: error -4 · 네이티브 패닉: called `Option::unwrap()` on a `None` value (vlm/src/lib.rs:120)
        """.trimIndent()

        val t = VlmTraceLog.parse(text)
        assertFalse(t.crashed)
        assertTrue(t.lastPanic != null && t.lastPanic!!.startsWith("panic:"))
        assertEquals("3: builder_start", t.stepName)
        assertTrue(t.tail().contains("panic:"))
    }

    @Test
    fun missingFileStaysQuiet() {
        val t = VlmTraceLog.readFile(java.io.File("/nonexistent/vlm_last_trace.log"))
        assertFalse(t.exists)
        assertFalse(t.crashed)
        assertNull(t.note())
        assertEquals("", t.tail())
    }

    @Test
    fun onlyHeaderStillCountsAsUnclean() {
        // step 1 을 쓰기도 전에 죽은 경우 — 그래도 "끊겼다" 로 읽고 시작 직후라고 말한다
        val t = VlmTraceLog.parse("--- 21:30:00Z load start ---\n")
        assertTrue(t.crashed)
        assertNull(t.stepName)
        assertTrue(t.note()!!.contains("시작 직후"))
    }
}
