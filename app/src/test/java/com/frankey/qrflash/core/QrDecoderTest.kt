package com.frankey.qrflash.core

import com.google.zxing.BarcodeFormat
import com.google.zxing.EncodeHintType
import com.google.zxing.qrcode.QRCodeWriter
import com.google.zxing.qrcode.decoder.ErrorCorrectionLevel
import java.nio.charset.Charset
import java.nio.charset.StandardCharsets
import org.junit.Assert.assertEquals
import org.junit.Assert.assertNotNull
import org.junit.Assert.assertTrue
import org.junit.Test

/**
 * 解码器的鲁棒性测试。
 *
 * 这里刻意不用「干净截图 → 解码」这种理想输入，而是构造接近真实扫码的劣化：
 * 旋转、反色、码只占画面一小角、低对比度。判定标准是：
 * 连续若干帧之内必须识别出原文 —— 真实扫码本来也是多帧累积命中。
 */
class QrDecoderTest {

    private val text = "https://example.com/scan?src=camera&lang=zh"

    /** 灰度图：宽高 + 像素（0..255 的 Int，方便断言前处理）。 */
    private class GrayImage(val w: Int, val h: Int, val px: IntArray) {
        fun toBytes(): ByteArray = ByteArray(px.size) { px[it].toByte() }
    }

    /** 把二维码渲染成灰度图，[module] 为每个模块的像素数，四周留 4 模块静区。 */
    private fun render(qr: QrCode, module: Int, dark: Int = 0, light: Int = 255): GrayImage {
        val total = qr.size + 2 * QrEncoder.QUIET_ZONE
        val side = total * module
        val px = IntArray(side * side) { light }
        val offset = module * QrEncoder.QUIET_ZONE
        for (y in 0 until qr.size) {
            for (x in 0 until qr.size) {
                if (!qr.isDark(x, y)) continue
                for (dy in 0 until module) {
                    val base = (offset + y * module + dy) * side + offset + x * module
                    for (dx in 0 until module) px[base + dx] = dark
                }
            }
        }
        return GrayImage(side, side, px)
    }

    /** 把 [src] 居中贴到 [canvasW] x [canvasH] 的 [background] 大画布上（模拟「码离得远」）。 */
    private fun embed(src: GrayImage, canvasW: Int, canvasH: Int, background: Int = 235): GrayImage {
        val px = IntArray(canvasW * canvasH) { background }
        val left = (canvasW - src.w) / 2
        val top = (canvasH - src.h) / 2
        for (y in 0 until src.h) {
            System.arraycopy(src.px, y * src.w, px, (top + y) * canvasW + left, src.w)
        }
        return GrayImage(canvasW, canvasH, px)
    }

    /** 顺时针旋转 90 度，用于伪造「传感器方向」。 */
    private fun rotate90(src: GrayImage): GrayImage {
        val w = src.h
        val h = src.w
        val px = IntArray(w * h)
        for (y in 0 until src.h) {
            for (x in 0 until src.w) {
                px[x * w + (src.h - 1 - y)] = src.px[y * src.w + x]
            }
        }
        return GrayImage(w, h, px)
    }

    /**
     * 任意角度旋转（最近邻）。
     *
     * 90 的整数倍 ZXing 自己处理得很好，真正的难点是十几度的倾斜：
     * 这正是「手机拿歪一点」的常态，像素会带上锯齿。
     */
    private fun rotateAny(src: GrayImage, degrees: Double, background: Int = 235): GrayImage {
        val rad = Math.toRadians(degrees)
        val cos = kotlin.math.cos(rad)
        val sin = kotlin.math.sin(rad)
        val out = GrayImage(src.w, src.h, IntArray(src.w * src.h) { background })
        val cx = src.w / 2.0
        val cy = src.h / 2.0
        for (y in 0 until src.h) {
            for (x in 0 until src.w) {
                val dx = x - cx
                val dy = y - cy
                val sx = (dx * cos + dy * sin + cx).toInt()
                val sy = (-dx * sin + dy * cos + cy).toInt()
                if (sx in 0 until src.w && sy in 0 until src.h) {
                    out.px[y * src.w + x] = src.px[sy * src.w + sx]
                }
            }
        }
        return out
    }

    /** 3x3 均值模糊，模拟对焦没跟上 / 轻微手抖。 */
    private fun blur(src: GrayImage): GrayImage {
        val out = IntArray(src.px.size)
        for (y in 0 until src.h) {
            for (x in 0 until src.w) {
                var sum = 0
                var n = 0
                for (dy in -1..1) {
                    for (dx in -1..1) {
                        val yy = y + dy
                        val xx = x + dx
                        if (yy in 0 until src.h && xx in 0 until src.w) {
                            sum += src.px[yy * src.w + xx]
                            n++
                        }
                    }
                }
                out[y * src.w + x] = sum / n
            }
        }
        return GrayImage(src.w, src.h, out)
    }

    private fun rotateTurns(src: GrayImage, turns: Int): GrayImage {
        var img = src
        repeat(((turns % 4) + 4) % 4) { img = rotate90(img) }
        return img
    }

    /**
     * 连续喂若干帧，返回是否命中。
     *
     * 实时扫描每帧只补测一种兜底策略，所以要给几帧的机会。
     */
    private fun decodeWithinFrames(img: GrayImage, rotationDegrees: Int = 0, frames: Int = 8): String? {
        repeat(frames) {
            val hit = QrDecoder.decodeYuv(
                data = img.toBytes(),
                width = img.w,
                height = img.h,
                rowStride = img.w,
                rotationDegrees = rotationDegrees,
            )
            if (hit != null) return hit
        }
        return null
    }

    /** 按原始字节编码二维码（不写 UTF-8 ECI），模拟国内很多直接塞 GBK 字节的旧码。 */
    private fun encodeRawPayload(payload: ByteArray, ec: ErrorCorrectionLevel = ErrorCorrectionLevel.M): QrCode {
        val latin = String(payload, StandardCharsets.ISO_8859_1)
        val hints = mapOf(
            // 不传 CHARACTER_SET：ZXing 对 Latin-1 字符直接按字节段编码，不会写入 ECI。
            EncodeHintType.ERROR_CORRECTION to ec,
            EncodeHintType.MARGIN to 0,
        )
        val matrix = QRCodeWriter().encode(latin, BarcodeFormat.QR_CODE, 0, 0, hints)
        val size = matrix.width
        val modules = BooleanArray(size * size)
        for (y in 0 until size) {
            for (x in 0 until size) modules[y * size + x] = matrix.get(x, y)
        }
        return QrCode(size, modules)
    }

    private fun renderedPixels(img: GrayImage): IntArray = IntArray(img.px.size) { i ->
        val v = img.px[i]
        (0xFF shl 24) or (v shl 16) or (v shl 8) or v
    }

    @Test
    fun plainFrameDecodes() {
        val qr = QrEncoder.encode(text)
        val img = render(qr, module = 8)
        assertEquals(text, decodeWithinFrames(img))
    }

    @Test
    fun everyRotationIsHandled() {
        val qr = QrEncoder.encode(text)
        val upright = render(qr, module = 6)

        // 传感器给的是「歪的」画面，rotationDegrees 告诉解码器要顺时针转多少度才正。
        for (deg in listOf(0, 90, 180, 270)) {
            val sensorTurns = (4 - deg / 90) % 4
            val sensor = rotateTurns(upright, sensorTurns)
            val decoded = decodeWithinFrames(sensor, rotationDegrees = deg)
            assertEquals("rotationDegrees=$deg 应当识别成功", text, decoded)
        }
    }

    @Test
    fun invertedCodeDecodes() {
        val qr = QrEncoder.encode(text)
        // 白码黑底：暗色主题海报、深色 App 里很常见。
        val img = render(qr, module = 6, dark = 255, light = 0)
        assertEquals(text, decodeWithinFrames(img))
    }

    @Test
    fun smallCodeInLargeFrameDecodes() {
        val qr = QrEncoder.encode(text)
        // 码本身只有 300 多像素，贴进 1200x900 的画面中心 —— 不裁剪直接整帧解码很难命中。
        val small = render(qr, module = 5)
        val frame = embed(small, canvasW = 1200, canvasH = 900)
        assertEquals(text, decodeWithinFrames(frame))
    }

    @Test
    fun lowContrastFrameDecodes() {
        val qr = QrEncoder.encode(text)
        // 反光/贴膜导致的低对比：黑 70、白 190，不是纯黑白。
        val img = render(qr, module = 6, dark = 70, light = 190)
        assertEquals(text, decodeWithinFrames(img))
    }

    @Test
    fun rowStrideWithPaddingIsHonored() {
        val qr = QrEncoder.encode(text)
        val img = render(qr, module = 6)

        // 相机缓冲区每行末尾常有 padding：按 rowStride 拷贝，而不是按 width 硬读。
        val pad = 32
        val stride = img.w + pad
        val data = ByteArray(stride * img.h) { 128.toByte() }
        for (y in 0 until img.h) {
            for (x in 0 until img.w) {
                data[y * stride + x] = img.px[y * img.w + x].toByte()
            }
        }

        var decoded: String? = null
        repeat(8) {
            if (decoded == null) {
                decoded = QrDecoder.decodeYuv(
                    data = data,
                    width = img.w,
                    height = img.h,
                    rowStride = stride,
                    rotationDegrees = 0,
                )
            }
        }
        assertEquals(text, decoded)
    }

    @Test
    fun galleryPixelsDecode() {
        val qr = QrEncoder.encode(text)
        val img = render(qr, module = 8)

        // 转成 ARGB 再走相册解码路径。
        val pixels = IntArray(img.px.size) { i ->
            val v = img.px[i]
            (0xFF shl 24) or (v shl 16) or (v shl 8) or v
        }
        assertEquals(text, QrDecoder.decodePixels(pixels, img.w, img.h))
    }

    @Test
    fun codeInCornerOfLargeFrameDecodes() {
        val qr = QrEncoder.encode(text)
        val code = render(qr, module = 8)

        // 最常见的失败场景：码放在画面一角（对着桌上的码、手举高了），
        // 中心裁剪和整帧解码都落空，必须靠分块扫描捞回来。
        val canvasW = 1200
        val canvasH = 900
        val px = IntArray(canvasW * canvasH) { 235 }
        val left = 70
        val top = 90
        for (y in 0 until code.h) {
            System.arraycopy(code.px, y * code.w, px, (top + y) * canvasW + left, code.w)
        }
        val frame = GrayImage(canvasW, canvasH, px)

        assertEquals(text, decodeWithinFrames(frame, frames = 12))
    }

    @Test
    fun nonQrImageReturnsNull() {
        // 一张纯噪声图不应该被误判成二维码，也不应该抛异常。
        val w = 240
        val h = 240
        val pixels = IntArray(w * h) { i -> if ((i * 2654435761L.toInt()) and 1 == 0) 0xFF000000.toInt() else -1 }
        assertEquals(null, QrDecoder.decodePixels(pixels, w, h))
    }

    @Test
    fun hitReportsStrategies() {
        val qr = QrEncoder.encode(text)
        val img = render(qr, module = 8)
        val hit = QrDecoder.decodeYuvDetailed(
            data = img.toBytes(),
            width = img.w,
            height = img.h,
            rowStride = img.w,
        )
        assertNotNull(hit)
        assertTrue(hit!!.strategy.isNotEmpty())
    }

    @Test
    fun tiltedCodeDecodes() {
        val qr = QrEncoder.encode(text)
        // 手机拿歪十几度是最常见的姿势；不做透视矫正也得能扫出来。
        // 先把码贴进更大的画布，保证旋转时四个角（含静区）不跑出画面。
        val base = embed(render(qr, module = 8), canvasW = 700, canvasH = 700)
        for (angle in listOf(7.0, 13.0, 21.0, -11.0, -17.0)) {
            val tilted = rotateAny(base, angle)
            assertEquals("倾斜 $angle° 应当识别成功", text, decodeWithinFrames(tilted))
        }
    }

    @Test
    fun blurredCodeDecodes() {
        val qr = QrEncoder.encode(text)
        // 对焦没跟上 / 轻微手抖：整图模糊后仍要能过阈值。
        val blurred = blur(render(qr, module = 6))
        assertEquals(text, decodeWithinFrames(blurred))
    }

    @Test
    fun lastRowWithoutPaddingIsAccepted() {
        val qr = QrEncoder.encode(text)
        val img = render(qr, module = 6)

        // 相机 Y 平面经常是「每行有 padding、最后一行没有」：
        // 缓冲区长度 = rowStride*(h-1) + width，不能因此整帧判废。
        val pad = 24
        val stride = img.w + pad
        val data = ByteArray(stride * (img.h - 1) + img.w) { 128.toByte() }
        for (y in 0 until img.h) {
            val rowStart = y * stride
            for (x in 0 until img.w) data[rowStart + x] = img.px[y * img.w + x].toByte()
        }

        var decoded: String? = null
        repeat(8) {
            if (decoded == null) {
                decoded = QrDecoder.decodeYuv(
                    data = data,
                    width = img.w,
                    height = img.h,
                    rowStride = stride,
                )
            }
        }
        assertEquals(text, decoded)
    }

    @Test
    fun upsideDownPhotoDecodes() {
        val qr = QrEncoder.encode(text)
        val img = render(qr, module = 6)

        // 带 EXIF 方向标记的照片如果没被转正，就是倒着的。
        val w = img.w
        val h = img.h
        val pixels = IntArray(w * h) { i ->
            val v = img.px[w * h - 1 - i]
            (0xFF shl 24) or (v shl 16) or (v shl 8) or v
        }
        assertEquals(text, QrDecoder.decodePixelsMulti(pixels, w, h))
    }

    @Test
    fun gbkEncodedChinesePayloadDecodesWithoutMojibake() {
        // 没有 ECI、直接塞 GBK/GB18030 字节的中文码：Android 之前按错误字符集解会乱码。
        val original = "## Android 扫码为什么会有乱码\n\n" +
            "只把 `MultiFormatReader` 套在相机帧上，实际用起来会很难扫：码偏一点、歪十几度、离远一点、" +
            "焦点没跟上，就一片「识别中」。\n\n" +
            "1. 传感器方向校正\n2. 超大帧先降采样\n3. 多区域策略：整帧、中心方形、中心放大、3×3 重叠分块\n" +
            "9. 相册 EXIF 方向：倒置照片会再按 180° 旋转解一次。"
        val payload = original.toByteArray(Charset.forName("GB18030"))
        val qr = encodeRawPayload(payload)
        val img = render(qr, module = 4)

        assertEquals(original, QrDecoder.decodePixels(renderedPixels(img), img.w, img.h))
        // 相机帧路径（亮度平面）走同一套文本还原。
        assertEquals(original, decodeWithinFrames(img, frames = 4))
    }

    @Test
    fun gbkLongPayloadDecodesOnCameraPath() {
        val original = "二维码闪显：中文长内容测试。" + "这一节说明多区域、反光与倾斜场景下的解码策略。".repeat(12)
        val payload = original.toByteArray(Charset.forName("GB18030"))
        val qr = encodeRawPayload(payload, ErrorCorrectionLevel.Q)
        val img = render(qr, module = 3)

        assertEquals(original, decodeWithinFrames(img, frames = 4))
    }

    @Test
    fun utf8ChinesePayloadDecodesOnPixelsAndCamera() {
        val original = "你好，这是一段很长的中文二维码内容：二维码闪显 2026。".repeat(8)
        val qr = QrEncoder.encode(original, EcLevel.H)
        val img = render(qr, module = 4)

        assertEquals(original, QrDecoder.decodePixels(renderedPixels(img), img.w, img.h))
        assertEquals(original, decodeWithinFrames(img, frames = 4))
    }

    @Test
    fun pureByteGbkQrDecodesExactly() {
        // 没有 ECI、整个字节段直接塞 GBK 字节的旧码：ZXing 会猜成 ISO-8859-1，
        // 必须按 GB18030 还原。内容含典型的中文标点与长段文本。
        val original = "二维码闪显：" + "这是一条完全用 GBK 字节写入、没有 ECI 的旧二维码内容，包含「引号」、顿号、3×3 分块与 180° 旋转。".repeat(6)
        val payload = original.toByteArray(Charset.forName("GB18030"))
        val qr = encodeRawPayload(payload, ErrorCorrectionLevel.M)
        val img = render(qr, module = 4)
        assertEquals(original, QrDecoder.decodePixels(renderedPixels(img), img.w, img.h))
        assertEquals(original, decodeWithinFrames(img, frames = 4))
    }

    @Test
    fun desktopGeneratedMultiSegmentQrDecodesExactly() {
        // 桌面端用 Rust qrcode crate 生成的版本 38-Q 二维码：UTF-8 字节被切成 21 段，
        // 其中 11 段被编码成 Kanji 段。ZXing 的 BYTE_SEGMENTS 只有残缺的字节段，
        // Result.text 也会把中文切坏；必须从数据码字重走位流才能原样取回。
        val rows = javaClass.getResourceAsStream("/qr/qrflash_20261219_223928.matrix.txt")!!
            .use { it.readBytes().toString(Charsets.US_ASCII) }
            .trim().lines()
        val expected = javaClass.getResourceAsStream("/qr/qrflash_20261219_223928.expected.txt")!!
            .use { it.readBytes().toString(Charsets.UTF_8) }
        assertEquals(169, rows.size)
        assertEquals(169, rows[0].length)

        // 按 6 px/模块 + 4 模块静区渲染成 1062×1062 的 ARGB 像素，走相册入口的完整路径。
        val module = 6
        val quiet = 4
        val side = (169 + quiet * 2) * module
        val pixels = IntArray(side * side) { 0xFFFFFFFF.toInt() }
        for (r in 0 until 169) {
            for (c in 0 until 169) {
                if (rows[r][c] != '1') continue
                val x0 = (c + quiet) * module
                val y0 = (r + quiet) * module
                for (dy in 0 until module) for (dx in 0 until module) {
                    pixels[(y0 + dy) * side + x0 + dx] = 0xFF000000.toInt()
                }
            }
        }
        val w = side
        val h = side
        assertEquals(expected, QrDecoder.decodePixelsMulti(pixels, w, h))
    }
}
