package com.hsh.diagrambrain

import org.junit.Assert.assertEquals
import org.junit.Assert.assertFalse
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RobolectricTestRunner
import org.robolectric.annotation.Config

/** 모델 내려받기 계획·상태 — 이어받기 위치와 진행률 계산. */
@RunWith(RobolectricTestRunner::class)
@Config(sdk = [34])
class ModelDownloadTest {

    private val plan = """
    {"ok":true,"model":"Qwen3.5-4B (Q4_K_M + mmproj F16)","total":3413361504,"files":[
      {"name":"Qwen3.5-4B-Q4_K_M.gguf","url":"https://huggingface.co/unsloth/Qwen3.5-4B-GGUF/resolve/x/Qwen3.5-4B-Q4_K_M.gguf?download=true",
       "bytes":2740937888,"resume":1234,"sha256":"00fe","note":"본체 4bit"},
      {"name":"mmproj-F16.gguf","url":"https://huggingface.co/unsloth/Qwen3.5-4B-GGUF/resolve/x/mmproj-F16.gguf?download=true",
       "bytes":672423616,"resume":0,"sha256":"cd88","note":"비전 타워"}]}
    """.trimIndent()

    @Test
    fun plan_reads_both_files_and_resume_points() {
        val p = ModelPlan.parse(plan)
        assertNotNull(p)
        assertEquals(2, p!!.files.size)
        assertEquals(1234L, p.files[0].resume)
        assertEquals(2740937888L, p.files[0].bytes)
        assertEquals(0L, p.files[1].resume)
        assertTrue(p.files[0].url.startsWith("https://huggingface.co/"))
    }

    @Test
    fun state_reports_progress_and_completion() {
        val s = ModelState.parse(
            """{"ok":true,"total":1000,"have":250,"files":[
                 {"name":"a","expected":1000,"have":250,"pct":25.0,"status":"partial","arch":"qwen35"}]}"""
        )!!
        assertEquals(25f, s.pct, 0.01f)
        assertFalse(s.complete)
        assertEquals("qwen35", s.files[0].arch)
        val done = ModelState.parse(
            """{"ok":true,"total":1000,"have":1000,"files":[
                 {"name":"a","expected":1000,"have":1000,"pct":100.0,"status":"complete","arch":"qwen35"}]}"""
        )!!
        assertTrue(done.complete)
    }

    @Test
    fun download_progress_is_locale_independent() {
        val p = DownloadProgress(true, "a", 512L, 1024L, "받는 중")
        assertEquals(50f, p.pct, 0.01f)
        assertEquals(0f, DownloadProgress(false, "", 0, 0, "").pct, 0.01f)
    }

    @Test
    fun bad_plan_is_rejected() {
        assertNullPlan()
    }

    /**
     * v2.0.1 — 매니페스트에 INTERNET 권한이 없으면 소켓이 EACCES 로 막혀
     * 3.4GB 를 한 바이트도 받지 못한다(2.0.0 이 그 상태였다).
     */
    @Test
    fun manifest_asks_for_internet() {
        val app = org.robolectric.RuntimeEnvironment.getApplication()
        val info = app.packageManager.getPackageInfo(
            app.packageName,
            android.content.pm.PackageManager.GET_PERMISSIONS,
        )
        val perms = info.requestedPermissions?.toList() ?: emptyList()
        assertTrue("INTERNET 권한이 없습니다: $perms", perms.contains(android.Manifest.permission.INTERNET))
    }

    private fun assertNullPlan() {
        assertEquals(null, ModelPlan.parse("쓰레기"))
    }

    @Test
    fun landscape_split_is_one_to_two() {
        val (l, r) = LayoutMath.landscapeSplit(1200f)
        assertEquals(400f, l, 0.01f)
        assertEquals(800f, r, 0.01f)
        assertEquals(2f, r / l, 0.0001f)
        assertEquals(0.3333f, LayoutMath.LEFT_FRACTION, 0.001f)
    }
}
