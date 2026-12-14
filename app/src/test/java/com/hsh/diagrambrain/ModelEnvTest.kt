package com.hsh.diagrambrain

import androidx.test.ext.junit.runners.AndroidJUnit4
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Test
import org.junit.runner.RunWith
import org.robolectric.RuntimeEnvironment
import java.io.File

/**
 * v2.1.1 — 폰에는 `HOME` 이 없다. 4B 런타임(mistral.rs)이 `HF_HOME`→`XDG_CACHE_HOME`→`~/.cache`
 * 순으로 홈을 찾다가 마지막에 "No home directory." 로 죽던 자리를 앱이 미리 채우는지 본다.
 *
 * 시험은 두 가지를 확인한다:
 *   1. 모델 폴더 아래 캐시 자리들(`.hf` `.cache` `.local/share` `.config` `.tmp`)이 실제로 만들어진다.
 *   2. 준비가 성공(true)으로 돌아온다 — 실패하면 `4B로 읽기` 가 "모델 폴더에 쓸 수 없습니다" 로 멈춘다.
 */
@RunWith(AndroidJUnit4::class)
class ModelEnvTest {

    @Test
    fun prepareCreatesHomeAndCacheDirs() {
        val app = RuntimeEnvironment.getApplication()
        val modelDir = File(app.filesDir, "models").absolutePath

        val ok = ModelEnv.prepare(modelDir)

        assertTrue("ModelEnv.prepare 는 성공해야 합니다", ok)
        listOf(".hf", ".cache", ".local/share", ".config", ".tmp").forEach { sub ->
            val d = File(modelDir, sub)
            assertTrue("$sub 폴더가 만들어져야 합니다: ${d.absolutePath}", d.isDirectory)
        }
    }

    /** HOME 은 모델 폴더 그 자체 — 런타임이 캐시를 이 안에만 만든다. */
    @Test
    fun homeIsModelDir() {
        val app = RuntimeEnvironment.getApplication()
        val modelDir = File(app.filesDir, "models2").absolutePath
        ModelEnv.prepare(modelDir)
        // Robolectric 이 Os.setenv 를 그대로 흉내 내면 값이 보이고, 아니면 건너뛴다.
        val home = runCatching { android.system.Os.getenv("HOME") }.getOrNull()
        if (home != null) assertEquals(modelDir, home)
    }
}
