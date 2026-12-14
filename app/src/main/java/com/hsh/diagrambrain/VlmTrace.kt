package com.hsh.diagrambrain

import java.io.File

/**
 * v2.1.2 — 4B 런타임이 남긴 마지막 실행 기록(`vlm_last_trace.log`)을 읽는다.
 *
 * 왜 필요한가: `4B로 읽기` 를 누르면 앱이 **아무 문장도 없이 튕기던** 일이 있었다.
 * 안드로이드가 메모리(`lmkd`) 때문에 프로세스를 SIGKILL 하면 Kotlin 은 그 사실을
 * 알 수 없고, 예외도 로그도 남지 않는다. 그래서 Rust 런타임이 단계마다
 * (`step 1: prepare_env`, `step 2: tokio_rt`, `step 3: builder_start`, `step 4: build_ok`)
 * 디스크에 먼저 적고 flush 해 두고, 앱은 다음 실행에서 이 파일을 읽어
 * **"지난번엔 step 3 에서 멈췄다"** 를 보여 준다.
 *
 * 이 파일은 읽기만 한다 — 깨져 있어도, 없어도 앱은 그대로 뜬다.
 */
data class VlmTrace(
    val exists: Boolean,
    /** 마지막 줄이 `end: …` 인가 — 그렇다면 프로세스가 스스로 끝까지 갔다 */
    val finishedCleanly: Boolean,
    /** 마지막으로 남은 단계 줄 (`step 3: builder_start`) */
    val lastStep: String?,
    /** 마지막 panic 문장 (`panic: …`) */
    val lastPanic: String?,
    /** 마지막 `end: …` 줄 */
    val lastEnd: String?,
    /** 파일의 줄들(빈 줄 제외) */
    val lines: List<String>,
) {
    /** 지난 실행이 도중에 끊겼는가(프로세스가 강제 종료됨) */
    val crashed: Boolean get() = exists && !finishedCleanly

    /** 마지막 단계 이름만 — `step 3: builder_start (…)` → `3: builder_start` */
    val stepName: String? get() = lastStep
        ?.removePrefix("step ")
        ?.trim()
        ?.substringBefore(" (")
        ?.take(60)

    /**
     * 모델 창에 띄울 한 줄. 보여 줄 것이 없으면 null.
     * (끊긴 실행도, 스스로 실패한 실행도 각각 다른 문장으로 알린다)
     */
    fun note(): String? {
        if (!exists) return null
        if (crashed) {
            val where = stepName?.let { "「step $it」" } ?: "시작 직후"
            return "지난번 4B 로드가 $where 에서 멈췄습니다 — 앱이 강제 종료되었습니다. " +
                "메모리가 모자랐을 가능성이 큽니다."
        }
        val end = lastEnd ?: return null
        if (!end.startsWith("end: error") && !end.startsWith("end: ask_error")) return null
        val where = stepName?.let { "step $it 까지 → " } ?: ""
        return "런타임 기록: $where${end.removePrefix("end:").trim()}"
    }

    /** 창에 작게 보일 마지막 몇 줄 */
    fun tail(n: Int = 6): String = lines.takeLast(n).joinToString("\n")

    companion object {
        val NONE = VlmTrace(false, true, null, null, null, emptyList())
    }
}

object VlmTraceLog {
    /** Rust `vlm::TRACE_FILE` 과 같은 이름이어야 한다 */
    const val FILE_NAME = "vlm_last_trace.log"

    fun file(dir: String): File = File(dir, FILE_NAME)

    /** 모델 폴더에서 읽는다. 없거나 못 읽으면 [VlmTrace.NONE]. */
    fun read(dir: String): VlmTrace = readFile(file(dir))

    fun readFile(f: File): VlmTrace {
        val text = runCatching { if (f.isFile) f.readText() else null }.getOrNull()
            ?: return VlmTrace.NONE
        return parse(text, exists = true)
    }

    /** 줄 해석만 따로 — 화면 없이 시험한다. */
    fun parse(text: String, exists: Boolean = true): VlmTrace {
        val lines = text.lineSequence()
            .map { it.trimEnd() }
            .filter { it.isNotBlank() }
            .toList()
        if (lines.isEmpty()) return VlmTrace(exists, true, null, null, null, emptyList())
        val last = lines.last()
        return VlmTrace(
            exists = exists,
            finishedCleanly = last.startsWith("end:"),
            lastStep = lines.lastOrNull { it.startsWith("step ") },
            lastPanic = lines.lastOrNull { it.startsWith("panic:") },
            lastEnd = lines.lastOrNull { it.startsWith("end:") },
            lines = lines,
        )
    }
}
