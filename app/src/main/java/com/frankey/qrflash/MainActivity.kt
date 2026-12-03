package com.frankey.qrflash

import android.content.Intent
import android.os.Bundle
import androidx.activity.ComponentActivity
import androidx.activity.compose.setContent
import androidx.activity.enableEdgeToEdge
import androidx.lifecycle.viewmodel.compose.viewModel
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.material3.Surface
import androidx.compose.ui.Modifier
import com.frankey.qrflash.ui.QrFlashTheme
import com.frankey.qrflash.ui.QrScreen

/**
 * 唯一 Activity。
 *
 * 除了自己输入，还能接住其他应用“分享文本”过来的内容（SEND / text/plain），
 * 省去复制粘贴这一步。
 */
class MainActivity : ComponentActivity() {

    override fun onCreate(savedInstanceState: Bundle?) {
        super.onCreate(savedInstanceState)
        enableEdgeToEdge()

        setContent {
            val viewModel: QrViewModel = viewModel()
            QrFlashTheme {
                Surface(modifier = Modifier.fillMaxSize()) {
                    QrScreen(viewModel = viewModel)
                }
            }
        }

        handleIntent(intent, coldStart = true)
    }

    override fun onNewIntent(intent: Intent) {
        super.onNewIntent(intent)
        setIntent(intent)
        handleIntent(intent, coldStart = false)
    }

    /**
     * 处理外部分享进来的文本。
     *
     * 冷启动时 setContent 还没来得及建好 ViewModel，这里用 Activity 的
     * ViewModelStore 取同一个实例（与 setContent 里 viewModel() 是同一个 key）。
     */
    private fun handleIntent(intent: Intent?, coldStart: Boolean) {
        if (intent?.action != Intent.ACTION_SEND) return
        if (intent.type?.startsWith("text/") != true) return
        val shared = intent.getStringExtra(Intent.EXTRA_TEXT)?.trim().orEmpty()
        if (shared.isEmpty()) return

        val vm = androidx.lifecycle.ViewModelProvider(this)[QrViewModel::class.java]
        vm.updateText(shared)
        // 避免旋转/重建时重复灌入旧文本。
        if (coldStart) intent.removeExtra(Intent.EXTRA_TEXT)
    }
}
