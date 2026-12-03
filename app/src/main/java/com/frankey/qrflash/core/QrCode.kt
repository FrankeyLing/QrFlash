package com.frankey.qrflash.core

import com.google.zxing.BarcodeFormat
import com.google.zxing.EncodeHintType
import com.google.zxing.WriterException
import com.google.zxing.qrcode.QRCodeWriter
import com.google.zxing.qrcode.decoder.ErrorCorrectionLevel
import java.nio.charset.StandardCharsets

/**
 * 一张已生成好的二维码：只保留模块是否“黑”的布尔数组，
 * 绘制和导出都由它派生，不依赖任何 Bitmap。
 *
 * modules 下标按行优先：index = y * size + x。
 */
class QrCode internal constructor(
    val size: Int,
    private val modules: BooleanArray,
) {
    init {
        require(modules.size == size * size) { "module count mismatch" }
    }

    fun isDark(x: Int, y: Int): Boolean = modules[y * size + x]
}

/** 文本过长，超出该纠错级别下二维码的最大容量。 */
class QrTooLongException(val byteLength: Int) : Exception("data too long: $byteLength bytes")

/**
 * 纠错级别。
 *
 * 级别越高，二维码越“耐脏”（被遮挡/反光时仍能识别），
 * 但同样内容需要更多模块，图案更密、单模块更小。
 * 默认 M（约 15%）是屏幕显示场景下比较均衡的选择。
 */
enum class EcLevel(val label: String, val percent: String, internal val zxing: ErrorCorrectionLevel) {
    L("L", "7%", ErrorCorrectionLevel.L),
    M("M", "15%", ErrorCorrectionLevel.M),
    Q("Q", "25%", ErrorCorrectionLevel.Q),
    H("H", "30%", ErrorCorrectionLevel.H),
}

/** 输入内容的粗分类，只用于界面上给一个提示标签，不影响编码结果。 */
enum class ContentKind(val label: String) {
    Link("链接"),
    Email("邮箱"),
    Phone("电话号码"),
    Text("文本"),
}

object ContentKindDetector {
    private val urlScheme = Regex("^[a-zA-Z][a-zA-Z0-9+.-]*://\\S+$")
    private val email = Regex("^[^@\\s]+@[^@\\s]+\\.[^@\\s]+$")
    private val phone = Regex("^\\+?[0-9][0-9\\-\\s()]{5,}$")

    fun detect(raw: String): ContentKind {
        val text = raw.trim()
        return when {
            text.isEmpty() -> ContentKind.Text
            urlScheme.matches(text) -> ContentKind.Link
            text.startsWith("www.") -> ContentKind.Link
            email.matches(text) -> ContentKind.Email
            phone.matches(text) -> ContentKind.Phone
            else -> ContentKind.Text
        }
    }
}

/**
 * 用 ZXing 的编码器生成二维码。
 *
 * 这里刻意不使用 QRCodeWriter 的像素渲染（它会按像素倍数放大并四舍五入），
 * 而是直接拿模块矩阵，绘制时按整像素对齐，屏幕上线条最锐利。
 */
object QrEncoder {

    /** 二维码标准要求的静区宽度（模块数）。 */
    const val QUIET_ZONE = 4

    fun utf8Length(text: String): Int = text.toByteArray(StandardCharsets.UTF_8).size

    @Throws(QrTooLongException::class)
    fun encode(text: String, ec: EcLevel = EcLevel.M): QrCode {
        require(text.isNotEmpty()) { "text must not be empty" }
        val hints = mapOf<EncodeHintType, Any>(
            EncodeHintType.ERROR_CORRECTION to ec.zxing,
            EncodeHintType.CHARACTER_SET to "UTF-8",
            // 静区由绘制层统一控制，这里不要 ZXing 加的边。
            EncodeHintType.MARGIN to 0,
        )
        val matrix = try {
            QRCodeWriter().encode(text, BarcodeFormat.QR_CODE, 0, 0, hints)
        } catch (e: WriterException) {
            throw QrTooLongException(utf8Length(text))
        } catch (e: IllegalArgumentException) {
            throw QrTooLongException(utf8Length(text))
        }
        val size = matrix.width
        val modules = BooleanArray(size * size)
        for (y in 0 until size) {
            for (x in 0 until size) {
                modules[y * size + x] = matrix.get(x, y)
            }
        }
        return QrCode(size, modules)
    }
}
