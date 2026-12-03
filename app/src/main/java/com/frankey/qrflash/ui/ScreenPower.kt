package com.frankey.qrflash.ui

import android.app.Activity
import android.content.Context
import android.content.ContextWrapper
import android.view.WindowManager
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.ui.platform.LocalView
import androidx.core.view.WindowCompat

/** 从任意 Context 里找到宿主 Activity（Compose 里拿窗口要用它）。 */
fun Context.findActivity(): Activity? {
    var ctx = this
    while (ctx is ContextWrapper) {
        if (ctx is Activity) return ctx
        ctx = ctx.baseContext
    }
    return null
}

/**
 * 二维码展示期间的屏幕控制：
 *  - 屏幕亮度拉到最大（不受系统亮度设置影响，退出后自动还原）；
 *  - 保持屏幕常亮，不会因为没操作而息屏。
 *
 * 用 DisposableEffect 绑定在组合生命周期上：只要展示界面在，就生效；
 * 退出或锁屏回来重新组合时自动重新应用，离开时恢复原亮度。
 */
@Composable
fun KeepScreenBright(keepOn: Boolean = true) {
    val view = LocalView.current
    val activity = view.context.findActivity() ?: return

    DisposableEffect(activity, keepOn) {
        val window = activity.window
        val previousAttributes = window.attributes
        val previousBrightness = previousAttributes.screenBrightness
        val previousFlags = window.attributes.flags

        if (keepOn) {
            window.attributes = window.attributes.apply {
                screenBrightness = WindowManager.LayoutParams.BRIGHTNESS_OVERRIDE_FULL
                flags = flags or WindowManager.LayoutParams.FLAG_KEEP_SCREEN_ON
            }
        }

        onDispose {
            window.attributes = window.attributes.apply {
                screenBrightness = previousBrightness
                flags = previousFlags
            }
        }
    }
}

/**
 * 沉浸式全屏：隐藏状态栏和导航栏，向上滑动可临时唤出。
 * [enabled] 为 false 时恢复常规布局。
 */
@Composable
fun ImmersiveFullScreen(enabled: Boolean) {
    val view = LocalView.current
    val activity = view.context.findActivity() ?: return

    DisposableEffect(activity, enabled) {
        val window = activity.window
        val controller = WindowCompat.getInsetsController(window, view)
        if (enabled) {
            WindowCompat.setDecorFitsSystemWindows(window, false)
            controller.systemBarsBehavior =
                androidx.core.view.WindowInsetsControllerCompat.BEHAVIOR_SHOW_TRANSIENT_BARS_BY_SWIPE
            controller.hide(androidx.core.view.WindowInsetsCompat.Type.systemBars())
        }
        onDispose {
            controller.show(androidx.core.view.WindowInsetsCompat.Type.systemBars())
            WindowCompat.setDecorFitsSystemWindows(window, true)
        }
    }
}
