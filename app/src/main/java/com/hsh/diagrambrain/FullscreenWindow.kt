package com.hsh.diagrambrain

import android.app.Activity
import android.content.pm.ActivityInfo
import android.view.Window
import androidx.core.view.WindowCompat
import androidx.core.view.WindowInsetsCompat
import androidx.core.view.WindowInsetsControllerCompat

/**
 * ⛶ 가로 전체화면에 들어가고 나올 때의 창 상태.
 *
 * 들어갈 때: 시스템 막대(상태·내비게이션)를 숨기고 폰을 가로(센서)로 돌린다.
 * 나올 때: 막대를 되살리고 방향 고정을 풀어(UNSPECIFIED) 원래 화면으로 돌아간다.
 * 액티비티가 없으면(미리보기 등) 조용히 아무 것도 하지 않는다.
 */
object FullscreenWindow {
    fun enter(activity: Activity?) {
        val a = activity ?: return
        val w: Window = a.window
        runCatching {
            WindowCompat.getInsetsController(w, w.decorView).apply {
                systemBarsBehavior = WindowInsetsControllerCompat.BEHAVIOR_SHOW_TRANSIENT_BARS_BY_SWIPE
                hide(WindowInsetsCompat.Type.systemBars())
            }
        }
        a.requestedOrientation = ActivityInfo.SCREEN_ORIENTATION_SENSOR_LANDSCAPE
    }

    fun exit(activity: Activity?) {
        val a = activity ?: return
        val w: Window = a.window
        runCatching {
            WindowCompat.getInsetsController(w, w.decorView).show(WindowInsetsCompat.Type.systemBars())
        }
        a.requestedOrientation = ActivityInfo.SCREEN_ORIENTATION_UNSPECIFIED
    }
}
