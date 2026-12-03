package com.frankey.qrflash.core

import com.google.zxing.BinaryBitmap
import com.google.zxing.common.HybridBinarizer
import com.google.zxing.qrcode.QRCodeReader
import org.junit.Assert.assertEquals
import org.junit.Assert.assertTrue
import org.junit.Assert.fail
import org.junit.Test
import com.google.zxing.RGBLuminanceSource

/**
 * 编码器的闭环测试：生成模块矩阵 → 还原成像素数组 → 用 ZXing 解码 → 内容必须一致。
 * 只验证“编出来的一定能扫”，不涉及 Android 绘制。
 *
 * 这里用 RGBLuminanceSource 而不是 BufferedImage：Android 单元测试的 classpath
 * 是 android.jar，没有 java.awt。
 */
class QrEncoderTest {

    private class Rendered(val pixels: IntArray, val width: Int)

    private fun render(qr: QrCode, modulePx: Int): Rendered {
        val total = qr.size + 2 * QrEncoder.QUIET_ZONE
        val side = total * modulePx
        val pixels = IntArray(side * side) { 0xFFFFFF }
        val offset = modulePx * QrEncoder.QUIET_ZONE
        for (y in 0 until qr.size) {
            for (x in 0 until qr.size) {
                if (!qr.isDark(x, y)) continue
                for (dy in 0 until modulePx) for (dx in 0 until modulePx) {
                    pixels[(offset + y * modulePx + dy) * side + offset + x * modulePx + dx] = 0x000000
                }
            }
        }
        return Rendered(pixels, side)
    }

    private fun decode(rendered: Rendered): String {
        val source = RGBLuminanceSource(rendered.width, rendered.width, rendered.pixels)
        val bitmap = BinaryBitmap(HybridBinarizer(source))
        return QRCodeReader().decode(bitmap).text
    }

    @Test
    fun linkRoundTrip() {
        val text = "https://example.com/path?q=1&lang=zh"
        val qr = QrEncoder.encode(text)
        assertEquals(text, decode(render(qr, 6)))
    }

    @Test
    fun chineseTextRoundTrip() {
        val text = "你好，这是一段中文文本：二维码闪显 2026"
        val qr = QrEncoder.encode(text, EcLevel.Q)
        assertEquals(text, decode(render(qr, 6)))
    }

    @Test
    fun quietZoneIsPresentInCoordinates() {
        // 模块矩阵本身不含静区：开头的定位图案应当是黑的。
        val qr = QrEncoder.encode("abc")
        assertTrue(qr.isDark(0, 0))
        // QR 版本 n 的边长固定为 21 + 4n，因此 size % 4 恒等于 1。
        assertEquals(1, qr.size % 4)
    }

    @Test
    fun higherEcLevelGivesBiggerMatrix() {
        val text = "a".repeat(120)
        val m = QrEncoder.encode(text, EcLevel.M).size
        val q = QrEncoder.encode(text, EcLevel.Q).size
        assertTrue("Q($q) should not be smaller than M($m)", q >= m)
    }

    @Test
    fun tooLongTextThrows() {
        try {
            QrEncoder.encode("x".repeat(6000), EcLevel.H)
            fail("expected QrTooLongException")
        } catch (e: QrTooLongException) {
            assertTrue(e.byteLength >= 6000)
        }
    }

    @Test
    fun detectorClassifiesCommonInputs() {
        assertEquals(ContentKind.Link, ContentKindDetector.detect("https://a.example/x"))
        assertEquals(ContentKind.Link, ContentKindDetector.detect("www.example.com"))
        assertEquals(ContentKind.Email, ContentKindDetector.detect("me@example.com"))
        assertEquals(ContentKind.Phone, ContentKindDetector.detect("+86 138-0000-0000"))
        assertEquals(ContentKind.Text, ContentKindDetector.detect("随便一句话"))
    }
}
