package com.frankey.qrflash

import androidx.lifecycle.ViewModel
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.setValue
import com.frankey.qrflash.core.ContentKind
import com.frankey.qrflash.core.ContentKindDetector
import com.frankey.qrflash.core.EcLevel
import com.frankey.qrflash.core.QrCode
import com.frankey.qrflash.core.QrEncoder
import com.frankey.qrflash.core.QrTooLongException

/**
 * 唯一的状态持有者。
 *
 * 文本一变就重新编码。二维码编码是纯计算、毫秒级，文本上限也受二维码容量
 * 天然限制（几千字节），所以不需要调度到后台线程或做防抖。
 */
class QrViewModel : ViewModel() {

    var text by mutableStateOf("")
        private set

    var level by mutableStateOf(EcLevel.M)
        private set

    /** 当前可用的二维码；文本为空或超长时为 null。 */
    var qr by mutableStateOf<QrCode?>(null)
        private set

    /** 文本超长时的字节数，用于给出提示；正常时为 null。 */
    var tooLongBytes by mutableStateOf<Int?>(null)
        private set

    val contentKind: ContentKind
        get() = ContentKindDetector.detect(text)

    val isEmpty: Boolean
        get() = text.isEmpty()

    fun updateText(value: String) {
        if (value == text) return
        text = value
        regenerate()
    }

    fun updateLevel(value: EcLevel) {
        if (value == level) return
        level = value
        regenerate()
    }

    /** 清空输入，回到初始状态。 */
    fun clear() {
        text = ""
        qr = null
        tooLongBytes = null
    }

    private fun regenerate() {
        tooLongBytes = null
        if (text.isEmpty()) {
            qr = null
            return
        }
        try {
            qr = QrEncoder.encode(text, level)
        } catch (e: QrTooLongException) {
            qr = null
            tooLongBytes = e.byteLength
        }
    }
}
