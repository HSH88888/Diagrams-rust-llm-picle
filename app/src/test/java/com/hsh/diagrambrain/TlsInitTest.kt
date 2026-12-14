package com.hsh.diagrambrain

import androidx.test.ext.junit.runners.AndroidJUnit4
import org.junit.Assert.assertFalse
import org.junit.Assert.assertEquals
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RuntimeEnvironment

/**
 * v2.1.3 — 안드로이드 TLS(인증서 검증) 초기화 시험.
 *
 * 4B 를 올리면 mistral.rs 가 Hugging Face 에 `config.json` 같은 곁파일을 물어보고,
 * 그 HTTPS 의 인증서 검증은 `rustls-platform-verifier` 가 한다. 그 크레이트는
 * JVM·Context 를 먼저 받아 두지 않으면 검증하는 순간
 * `Expect rustls-platform-verifier to be initialized` 로 panic 한다.
 *
 * 여기서 확인하는 것:
 *   1. `.so` 가 없는 시험 환경에서도 `NativeVlm.prepareTls()` 가 **예외 없이** false 만 돌려준다
 *      (앱이 뜨는 길에 이 호출이 있으므로, 절대 앱을 죽이면 안 된다).
 *   2. 런타임 기록에 `tls:` 줄이 끼어도 앱의 기록 해석이 흔들리지 않는다.
 */
@RunWith(AndroidJUnit4::class)
class TlsInitTest {

    @Test
    fun prepareTlsNeverThrowsWithoutSo() {
        val app = RuntimeEnvironment.getApplication()
        // 시험 JVM 에는 libdiagramvlm.so 가 없다 → available = false
        assertFalse("시험 환경에는 4B 런타임이 없어야 합니다", NativeVlm.available)
        assertFalse("런타임이 없으면 false (예외는 안 된다)", NativeVlm.prepareTls(app))
    }

    @Test
    fun tlsLineDoesNotDisturbTraceParsing() {
        val text = """
            --- 21:30:00Z (epoch 1797000000) load start (runtime v2.1.4 · maxEdge 768 · maxContext 2048) ---
            step 0: begin
            step 1: prepare_env
            tls: ok
            step 2: tokio_rt
            step 3: builder_start (Qwen3.5-4B-Q4_K_M.gguf · mmproj-F16.gguf · maxEdge 768 · maxContext 2048 · cpu)
            end: error -1 · 어떤 오류
        """.trimIndent()

        val t = VlmTraceLog.parse(text)
        assertFalse("end 줄이 있으면 끊긴 실행이 아니다", t.crashed)
        assertEquals("3: builder_start", t.stepName)
        assertEquals("tls: ok", t.lines.first { it.startsWith("tls:") })
    }
}
