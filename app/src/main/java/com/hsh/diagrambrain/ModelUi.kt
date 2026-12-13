package com.hsh.diagrambrain

/**
 * v2.0.1 — 모델 창이 쓰는 표시 계산(화면 없이 시험할 수 있게 순수 함수로 둔다).
 *
 * 예전 창은 `state.modelState`(디스크를 다시 잰 값)만 그려서, 받는 동안 막대가
 * 0% 에 멈춰 있었고, 오류 문구는 `running` 일 때만 보여서 실패하면 사라졌다.
 */

/** 지금 받고 있는 파일의 막대에 보일 바이트 — 진행 알림이 오면 그 값으로 앞서 나간다. */
fun fileShownHave(f: ModelFileState, dl: DownloadProgress?): Long {
    if (dl == null || dl.file.isEmpty() || dl.file != f.name) return f.have
    val cap = if (f.expected > 0) dl.bytes.coerceAtMost(f.expected) else dl.bytes
    return maxOf(f.have, cap)
}

/** 파일 막대의 % */
fun fileShownPct(f: ModelFileState, dl: DownloadProgress?): Float {
    if (f.expected <= 0) return 0f
    return (fileShownHave(f, dl).toDouble() / f.expected * 100.0).coerceIn(0.0, 100.0).toFloat()
}

/** 계획 전체에서 지금까지 받은 양 */
fun planHave(ms: ModelState?, dl: DownloadProgress?): Long {
    if (ms == null) return dl?.overallHave ?: 0L
    return ms.files.sumOf { fileShownHave(it, dl) }
}

/** 계획 전체 진행률 */
fun planPct(ms: ModelState?, dl: DownloadProgress?): Float {
    val total = when {
        ms != null && ms.total > 0 -> ms.total
        dl != null && dl.planTotal > 0 -> dl.planTotal
        else -> 0L
    }
    if (total <= 0) return 0f
    return (planHave(ms, dl).toDouble() / total * 100.0).coerceIn(0.0, 100.0).toFloat()
}

/** 상태 한 줄의 색 종류 — 진행(파랑) · 완료(초록) · 실패(빨강) · 그 밖(회색) */
enum class DmTone { RUNNING, OK, BAD, NEUTRAL }

fun downloadTone(dl: DownloadProgress?): DmTone = when {
    dl == null -> DmTone.NEUTRAL
    dl.running -> DmTone.RUNNING
    dl.outcome == DmOutcome.COMPLETE -> DmTone.OK
    dl.outcome == DmOutcome.FAILED -> DmTone.BAD
    else -> DmTone.NEUTRAL
}

/** 창에 보일 한 줄 — 메시지가 없을 때만 null(숨김) */
fun downloadText(dl: DownloadProgress?): String? = dl?.line()

/** 버튼 글자 — 진행 중이면 취소, 실패 뒤면 다시 시도 */
fun downloadButtonLabel(dl: DownloadProgress?, ms: ModelState?): String {
    if (dl?.running == true) return "취소"
    if (dl?.outcome == DmOutcome.FAILED) return "다시 시도"
    if (ms?.complete == true) return "다시 확인"
    val mb = (ms?.total ?: dl?.planTotal ?: 0L) / (1L shl 20)
    val size = if (mb > 0) String.format(java.util.Locale.US, "%.1fGB", mb / 1024.0) else "3.2GB"
    return "내려받기 ($size)"
}

/** "2613MB" 같은 사람이 읽는 크기 */
fun mbText(bytes: Long): String = "${bytes / (1L shl 20)}MB"
