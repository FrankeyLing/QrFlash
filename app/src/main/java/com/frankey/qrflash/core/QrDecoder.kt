package com.frankey.qrflash.core

import com.google.zxing.BarcodeFormat
import com.google.zxing.BinaryBitmap
import com.google.zxing.DecodeHintType
import com.google.zxing.InvertedLuminanceSource
import com.google.zxing.LuminanceSource
import com.google.zxing.MultiFormatReader
import com.google.zxing.PlanarYUVLuminanceSource
import com.google.zxing.Result
import com.google.zxing.ResultMetadataType
import com.google.zxing.common.GlobalHistogramBinarizer
import com.google.zxing.common.HybridBinarizer
import com.google.zxing.qrcode.decoder.ErrorCorrectionLevel
import com.google.zxing.qrcode.decoder.Version
import java.io.ByteArrayOutputStream
import java.nio.charset.Charset
import java.nio.charset.CodingErrorAction
import java.nio.charset.StandardCharsets
import java.util.concurrent.atomic.AtomicInteger
import kotlin.math.max
import kotlin.math.min

/**
 * 二维码解码。
 *
 * 真实扫码远比「截图里的二维码」难：透视倾斜、反光、摩尔纹、光照不均、
 * 手抖模糊、二维码只占画面一小块，还有白码黑底的反色码。
 * 所以这里不是「调一次 ZXing 完事」，而是把输入整理好后做有限次多策略尝试：
 *
 *  1. 灰度来源：相机 Y 平面本身就是灰度图，直接当 LuminanceSource，不转 RGB；
 *  2. 旋转：按 ImageProxy 给的 rotationDegrees 把画面转正，
 *     避免竖屏帧被当成横图处理；
 *  3. 取景区域：整帧 → 中心正方形 → 更小的中心区 + 最近邻 2 倍放大 → 3x3 分块，
 *     分别对应「码已占满」「对着框扫」「离得远」「码在画面一角」几种情况；
 *  4. 二值化：HybridBinarizer（局部自适应，抗光照不均）为主，
 *     GlobalHistogramBinarizer（全局阈值，干净截图更快）兜底；
 *  5. 反色与锐化：用 InvertedLuminanceSource 翻转黑白试一次；
 *     中心区再做一次 3x3 锐化，救轻微失焦。
 *
 * 关键取舍是「每帧不能太慢」：预览必须跟手，所以每帧只跑固定的一小撮策略，
 * 其余策略按帧轮转补上。命中即停，不会因为穷举把画面拖成幻灯片。
 */
object QrDecoder {

    /** 一次成功识别。 */
    data class Hit(val text: String, val strategy: String)

    private val atomicHints: Map<DecodeHintType, Any> = mapOf(
        DecodeHintType.TRY_HARDER to true,
        DecodeHintType.POSSIBLE_FORMATS to listOf(BarcodeFormat.QR_CODE),
    )

    /** 连续帧之间的策略轮转，用来把开销大的策略摊到多帧上。 */
    private val frameTick = AtomicInteger(0)

    // ------------------------------------------------------------ 相机帧

    /**
     * 解码相机 YUV 帧的亮度平面。
     *
     * [rowStride] 是每行在缓冲区里的真实跨度，通常大于 width（行末有 padding），
     * 必须按它取行，否则图像会斜切。
     * [rotationDegrees] 取自 `ImageProxy.imageInfo.rotationDegrees`。
     */
    fun decodeYuv(
        data: ByteArray,
        width: Int,
        height: Int,
        rowStride: Int = width,
        rotationDegrees: Int = 0,
    ): String? = decodeYuvDetailed(data, width, height, rowStride, rotationDegrees)?.text

    fun decodeYuvDetailed(
        data: ByteArray,
        width: Int,
        height: Int,
        rowStride: Int = width,
        rotationDegrees: Int = 0,
    ): Hit? {
        if (width <= 0 || height <= 0 || rowStride < width) return null
        // 相机给的 Y 平面末行通常没有 padding，整块缓冲区会比 rowStride*height 少一截。
        // 只要最后一行能取满 width 个像素就是完整的帧，不能按满跨度判断。
        if (data.size < rowStride * (height - 1) + width) return null

        val upright = rotateGray(data, width, height, rowStride, rotationDegrees) ?: return null
        val tick = frameTick.getAndIncrement()

        // 有些设备（以及模拟器）给的帧远大于请求的分辨率，20 万像素以下足够扫，
        // 再大只是白白烧 CPU。按整数倍抽稀，模块边缘不会糊。
        val shrunk = downscale(upright)

        return decodeStrategies(shrunk, tick, live = true)
    }

    /** 长边超过 [maxSide] 时按整数倍抽稀。 */
    private fun downscale(gray: Gray, maxSide: Int = 1280): Gray {
        val longSide = max(gray.width, gray.height)
        if (longSide <= maxSide) return gray
        val factor = (longSide + maxSide - 1) / maxSide
        val w = max(1, gray.width / factor)
        val h = max(1, gray.height / factor)
        val out = ByteArray(w * h)
        for (y in 0 until h) {
            val srcRow = (y * factor) * gray.rowStride
            val dstRow = y * w
            for (x in 0 until w) out[dstRow + x] = gray.data[srcRow + x * factor]
        }
        return Gray(out, w, h, w)
    }

    // ------------------------------------------------------------ 静态图片

    /**
     * 解码 ARGB 像素（相册图片走这里）。
     *
     * 静态图可以慢慢来，所有策略都跑一遍。
     */
    fun decodePixels(pixels: IntArray, width: Int, height: Int): String? {
        if (width <= 0 || height <= 0 || pixels.size < width * height) return null

        val gray = ByteArray(width * height)
        for (i in 0 until width * height) {
            val c = pixels[i]
            val r = (c shr 16) and 0xFF
            val g = (c shr 8) and 0xFF
            val b = c and 0xFF
            // 整数近似 0.299/0.587/0.114，省掉浮点。
            gray[i] = ((r * 77 + g * 150 + b * 29) shr 8).toByte()
        }
        return decodeStrategies(Gray(gray, width, height, width), tick = 0, live = false)?.text
    }

    /**
     * 相册大图：先缩到长边 ≤1600 试（快），再拿原图兜底（码在原图里可能只占一小块）。
     *
     * 失败后再整图转 180° 试一次：不少照片带 EXIF 方向标记，
     * BitmapFactory 不解 EXIF，码就变成倒着的了。
     * （90°/270° 由 ZXing 在 TRY_HARDER 下自己会转，不用我们管。）
     */
    fun decodePixelsMulti(pixels: IntArray, width: Int, height: Int): String? {
        val maxSide = max(width, height)
        if (maxSide > 1600) {
            val sample = (maxSide + 1599) / 1600
            val sw = max(1, width / sample)
            val sh = max(1, height / sample)
            val small = IntArray(sw * sh)
            for (y in 0 until sh) {
                val srcRow = (y * sample) * width
                val dstRow = y * sw
                for (x in 0 until sw) {
                    small[dstRow + x] = pixels[srcRow + x * sample]
                }
            }
            decodePixels(small, sw, sh)?.let { return it }
        }

        decodePixels(pixels, width, height)?.let { return it }
        return decodePixels(rotate180(pixels, width, height), width, height)
    }

    /** 整图旋转 180°（水平 + 垂直翻转），用于纠正倒置的照片。 */
    private fun rotate180(pixels: IntArray, width: Int, height: Int): IntArray {
        val out = IntArray(width * height)
        val last = width * height - 1
        for (i in out.indices) out[i] = pixels[last - i]
        return out
    }

    // ------------------------------------------------------------ 核心

    private data class Gray(val data: ByteArray, val width: Int, val height: Int, val rowStride: Int)

    /**
     * 策略表。
     *
     * 每一项是 (区域, 是否反色, 是否用全局阈值)。顺序即优先级：
     * 最可能的组合排前面，实时扫描只跑前几项。
     */
    private fun decodeStrategies(source: Gray, tick: Int, live: Boolean): Hit? {
        val full = source
        val square = centerSquare(source, 1.0f)
        val center = centerSquare(source, 0.62f)
        val center2x = center?.let { scaled2x(it) }

        // 实时帧先打中心方框：用户对着取景框扫，这是命中率最高、也最省时的一块。
        // 静态图反过来，整帧优先（截图通常是整张码）。
        if (live && square != null) {
            decodeOne(square, inverse = false, global = false)?.let { return Hit(it, "square") }
        }
        decodeOne(full, inverse = false, global = false)?.let { return Hit(it, "full") }
        if (!live && square != null) {
            decodeOne(square, inverse = false, global = false)?.let { return Hit(it, "square") }
        }

        // 轮转补测：真正的「歪、斜、远、反色、糊」靠这几项兜住。
        val extras = listOfNotNull(
            center?.let { Candidate(it, "center") },
            center2x?.let { Candidate(it, "center-2x") },
            // 码不在画面正中（对着桌上的码、手举高一点）时，中心裁剪全部落空，
            // 只能靠分块扫描。3x3 带重叠，基本覆盖整幅画面。
            Candidate(full, "full-global", global = true),
            Candidate(full, "full-inverted", inverse = true),
            square?.let { Candidate(it, "square-inverted", inverse = true) },
            center?.let { Candidate(it, "center-global", global = true) },
            square?.let { Candidate(it, "square-global", global = true) },
            // 手抖/对焦没跟上时边缘会糊，锐化一次往往就能过阈值。
            square?.let { sharpen(it)?.let { s -> Candidate(s, "square-sharp") } },
        ) + tileCandidates(source)

        if (!live) {
            // 静态图：全部跑完。
            for (c in extras) {
                decodeOne(c.gray, c.inverse, c.global)?.let { return Hit(it, c.name) }
            }
            return null
        }

        // 实时帧：每帧补测两项，按帧轮转，几帧内把所有兜底策略都覆盖一遍。
        // 两项而不是一项，是因为分块策略多了以后，一项轮一圈太慢，用户会觉得「不灵」。
        val n = extras.size
        for (k in 0 until min(2, n)) {
            val idx = (tick * 2 + k) % n
            val c = extras[idx]
            decodeOne(c.gray, c.inverse, c.global)?.let { return Hit(it, "${c.name}@$idx") }
        }
        return null
    }

    /**
     * 分块候选：3x3 网格，每块带 25% 重叠。
     *
     * 这是「码只占画面一角」能扫出来的关键。整帧解码时 ZXing 要在 200 万像素里
     * 找三个定位图案，码太小时会直接失败；裁成块后每块里的码相对变大，命中率完全不同。
     */
    private fun tileCandidates(source: Gray): List<Candidate> {
        val w = source.width
        val h = source.height
        val out = ArrayList<Candidate>(9)

        val tw = max(64, (w * 0.42f).toInt())
        val th = max(64, (h * 0.42f).toInt())
        if (tw >= w && th >= h) return out

        // 3x3 的起点在 [0, (w-tw)/2, w-tw]，相邻块必然重叠。
        val xs = intArrayOf(0, (w - tw) / 2, w - tw).distinct()
        val ys = intArrayOf(0, (h - th) / 2, h - th).distinct()
        for (y in ys) {
            for (x in xs) {
                crop(source, x, y, tw, th)?.let { out.add(Candidate(it, "tile-$x-$y")) }
            }
        }
        return out
    }

    /** 从灰度图里抠一块。 */
    private fun crop(gray: Gray, left: Int, top: Int, w: Int, h: Int): Gray? {
        if (w <= 0 || h <= 0) return null
        if (left < 0 || top < 0 || left + w > gray.width || top + h > gray.height) return null
        val out = ByteArray(w * h)
        for (y in 0 until h) {
            System.arraycopy(gray.data, (top + y) * gray.rowStride + left, out, y * w, w)
        }
        return Gray(out, w, h, w)
    }

    private data class Candidate(
        val gray: Gray,
        val name: String,
        val inverse: Boolean = false,
        val global: Boolean = false,
    )

    /** 单个区域：先默认二值化，失败再换一种。 */
    private fun decodeOne(region: Gray, inverse: Boolean, global: Boolean): String? {
        val source = PlanarYUVLuminanceSource(
            region.data,
            region.rowStride,
            region.height,
            0,
            0,
            region.width,
            region.height,
            false,
        )
        val luminance: LuminanceSource = if (inverse) InvertedLuminanceSource(source) else source
        val reader = MultiFormatReader().apply { setHints(atomicHints) }

        val first = runCatching {
            reader.reset()
            reader.decode(
                BinaryBitmap(if (global) GlobalHistogramBinarizer(luminance) else HybridBinarizer(luminance)),
            )
        }.getOrNull()
        if (first != null) return resolveText(first)

        // 同一区域换另一种二值化再试一次：Hybrid 怕极低对比，Global 怕光斑，互补。
        val second = runCatching {
            reader.reset()
            reader.decode(
                BinaryBitmap(if (global) HybridBinarizer(luminance) else GlobalHistogramBinarizer(luminance)),
            )
        }.getOrNull()
        return second?.let { resolveText(it) }
    }

    // ------------------------------------------------------------ 文本还原

    private data class ParsedPayload(val text: String, val confident: Boolean)

    private data class RawPayload(val bytes: ByteArray, val hasWideModes: Boolean)

    private val gb18030: Charset = Charset.forName("GB18030")
    private val utf16le: Charset = Charset.forName("UTF-16LE")
    private val utf16be: Charset = Charset.forName("UTF-16BE")
    private const val ALPHANUMERIC_CHARS = "0123456789ABCDEFGHIJKLMNOPQRSTUVWXYZ $%*+-./:"

    /**
     * 把 ZXing 的结果还原成文本。
     *
     * ZXing 3.5.3 在没有 ECI 时会按字节段逐段猜字符集，而且把 Kanji 段按
     * Shift_JIS 解成文本。很多生成器（例如桌面端用的 Rust `qrcode` crate）
     * 会把 UTF-8 字节按最优分段切成多段，甚至把成对的 UTF-8 字节编码成
     * Kanji 段——这时 ZXing 的 `BYTE_SEGMENTS` 只是残缺的字节段，
     * `Result.text` 也会把中文切坏。
     *
     * 所以这里改从数据码字（Result.rawBytes）重新走一遍 QR 位流，把所有段
     * （数字 / 字母数字 / 字节 / Kanji / 汉字）都还原成原始字节，再按
     * UTF-8 BOM / 严格 UTF-8 → UTF-16 BOM → GB18030 的顺序解释，
     * 与桌面端 `payload_to_text` 一致。遇到 ECI 或无法解析的结构时沿用
     * ZXing 的文本结果。
     */
    private fun resolveText(result: Result): String {
        val zxing = result.text.orEmpty()
        val payload = extractRawPayload(result) ?: return zxing
        val parsed = decodePayload(payload.bytes) ?: return zxing
        if (parsed.confident) return parsed.text
        // 真正的 Shift_JIS / GB2312 中文模式，ZXing 解出来比按 GB18030 猜更准。
        if (payload.hasWideModes) return zxing
        if (zxing.isEmpty() || parsed.text == zxing || looksBroken(zxing)) return parsed.text
        return zxing
    }

    /** 从 QR 数据码字里还原出所有段的原始字节；含 ECI 或结构异常时返回 null。 */
    private fun extractRawPayload(result: Result): RawPayload? {
        val raw = result.rawBytes ?: return null
        val levelName = result.resultMetadata
            ?.get(ResultMetadataType.ERROR_CORRECTION_LEVEL) as? String ?: return null
        val level = when (levelName) {
            "L" -> ErrorCorrectionLevel.L
            "M" -> ErrorCorrectionLevel.M
            "Q" -> ErrorCorrectionLevel.Q
            "H" -> ErrorCorrectionLevel.H
            else -> return null
        }
        val version = versionForDataLength(raw.size, level) ?: return null
        return parseQrPayload(raw, version.versionNumber)
    }

    /** 版本 + 纠错级别决定数据码字总数，用它与 ZXing 交回的 rawBytes 长度反查版本。 */
    private fun versionForDataLength(dataCodewords: Int, level: ErrorCorrectionLevel): Version? {
        for (v in 1..40) {
            val version = Version.getVersionForNumber(v)
            val blocks = version.getECBlocksForLevel(level)
            var total = 0
            for (block in blocks.ecBlocks) total += block.count * block.dataCodewords
            if (total == dataCodewords) return version
        }
        return null
    }

    /**
     * 解析 QR 数据码字的位流，把所有字符模式都还原成原始字节。
     *
     * Kanji / 汉字模式还原为编码时的两字节原样（不做 Shift_JIS / GB2312 解码），
     * 这样像 `qrcode` crate 这样把 UTF-8 字节对塞进 Kanji 段的码也能原样取回。
     */
    private fun parseQrPayload(data: ByteArray, version: Int): RawPayload? {
        val bits = BitReader(data)
        val out = ByteArrayOutputStream(data.size)
        var hasWideModes = false
        var fc1 = false
        val numericBits = countBits(version, 10, 12, 14)
        val alnumBits = countBits(version, 9, 11, 13)
        val byteBits = countBits(version, 8, 16, 16)
        val kanjiBits = countBits(version, 8, 10, 12)
        val hanziBits = countBits(version, 8, 10, 12)
        try {
            while (bits.available() >= 4) {
                when (bits.read(4)) {
                    0 -> return RawPayload(out.toByteArray(), hasWideModes)
                    1 -> { // 数字
                        var count = bits.read(numericBits)
                        while (count >= 3) {
                            val n = bits.read(10)
                            if (n > 999) return null
                            out.write('0'.code + n / 100)
                            out.write('0'.code + (n / 10) % 10)
                            out.write('0'.code + n % 10)
                            count -= 3
                        }
                        if (count == 2) {
                            val n = bits.read(7)
                            if (n > 99) return null
                            out.write('0'.code + n / 10)
                            out.write('0'.code + n % 10)
                        } else if (count == 1) {
                            val n = bits.read(4)
                            if (n > 9) return null
                            out.write('0'.code + n)
                        }
                    }
                    2 -> { // 字母数字
                        var count = bits.read(alnumBits)
                        val sb = StringBuilder(count)
                        while (count > 1) {
                            val n = bits.read(11)
                            val hi = n / 45
                            val lo = n % 45
                            if (hi >= ALPHANUMERIC_CHARS.length) return null
                            sb.append(ALPHANUMERIC_CHARS[hi])
                            sb.append(ALPHANUMERIC_CHARS[lo])
                            count -= 2
                        }
                        if (count == 1) {
                            val n = bits.read(6)
                            if (n >= ALPHANUMERIC_CHARS.length) return null
                            sb.append(ALPHANUMERIC_CHARS[n])
                        }
                        if (fc1) {
                            var i = 0
                            while (i < sb.length) {
                                if (sb[i] == '%') {
                                    if (i + 1 < sb.length && sb[i + 1] == '%') {
                                        sb.deleteCharAt(i + 1)
                                    } else {
                                        sb.setCharAt(i, '\u001D')
                                    }
                                }
                                i++
                            }
                        }
                        for (ch in sb) out.write(ch.code)
                    }
                    3 -> { // 结构化追加：序号 + 奇偶校验
                        bits.read(16)
                    }
                    4 -> { // 字节
                        val count = bits.read(byteBits)
                        for (i in 0 until count) out.write(bits.read(8))
                    }
                    5 -> fc1 = true
                    7 -> return null // ECI：字符集由码内声明，交给 ZXing 处理
                    8 -> { // Kanji：还原为原始两字节
                        hasWideModes = true
                        val count = bits.read(kanjiBits)
                        repeat(count) {
                            val n = bits.read(13)
                            var code = ((n / 0xC0) shl 8) or (n % 0xC0)
                            code += if (code < 0x1F00) 0x8140 else 0xC140
                            out.write((code shr 8) and 0xFF)
                            out.write(code and 0xFF)
                        }
                    }
                    9 -> fc1 = true
                    13 -> { // 汉字（GB2312）
                        hasWideModes = true
                        val subset = bits.read(4)
                        val count = bits.read(hanziBits)
                        if (subset != 1) return null
                        repeat(count) {
                            val n = bits.read(13)
                            var code = ((n / 0x60) shl 8) or (n % 0x60)
                            code += if (code < 0x0A00) 0x0A1A1 else 0x0A6A1
                            out.write((code shr 8) and 0xFF)
                            out.write(code and 0xFF)
                        }
                    }
                    else -> return null
                }
            }
        } catch (_: BitReadOverflow) {
            return null
        }
        return RawPayload(out.toByteArray(), hasWideModes)
    }

    private fun countBits(version: Int, small: Int, medium: Int, large: Int): Int =
        if (version <= 9) small else if (version <= 26) medium else large

    private class BitReadOverflow : RuntimeException()

    private class BitReader(private val data: ByteArray) {
        private var pos = 0
        private val total = data.size * 8

        fun available(): Int = total - pos

        fun read(n: Int): Int {
            if (n < 0 || n > 24 || n > available()) throw BitReadOverflow()
            var v = 0
            repeat(n) {
                val bit = (data[pos ushr 3].toInt() ushr (7 - (pos and 7))) and 1
                v = (v shl 1) or bit
                pos++
            }
            return v
        }
    }

    /** 桌面端 payload_to_text 的 Kotlin 版本。 */
    private fun decodePayload(raw: ByteArray): ParsedPayload? {
        var end = raw.size
        while (end > 0 && raw[end - 1].toInt() == 0) end--
        val bytes = raw.copyOf(end)
        if (bytes.isEmpty()) return null

        if (startsWith(bytes, 0xEF, 0xBB, 0xBF)) {
            val utf8 = decodeUtf8Strict(bytes.copyOfRange(3, bytes.size))
            if (utf8 != null) return ParsedPayload(utf8, confident = true)
        }
        if (startsWith(bytes, 0xFF, 0xFE)) {
            return ParsedPayload(String(bytes.copyOfRange(2, bytes.size), utf16le), confident = true)
        }
        if (startsWith(bytes, 0xFE, 0xFF)) {
            return ParsedPayload(String(bytes.copyOfRange(2, bytes.size), utf16be), confident = true)
        }
        decodeUtf8Strict(bytes)?.let { return ParsedPayload(it, confident = true) }
        return ParsedPayload(String(bytes, gb18030), confident = false)
    }

    private fun decodeUtf8Strict(bytes: ByteArray): String? {
        val decoder = StandardCharsets.UTF_8.newDecoder()
            .onMalformedInput(CodingErrorAction.REPORT)
            .onUnmappableCharacter(CodingErrorAction.REPORT)
        return runCatching { decoder.decode(java.nio.ByteBuffer.wrap(bytes)).toString() }.getOrNull()
    }

    private fun startsWith(bytes: ByteArray, vararg prefix: Int): Boolean {
        if (bytes.size < prefix.size) return false
        for (i in prefix.indices) {
            if ((bytes[i].toInt() and 0xFF) != prefix[i]) return false
        }
        return true
    }

    /** 粗略判断一段文本是不是被按错误字符集解出来的：替换符或成片 Latin-1 字符。 */
    private fun looksBroken(text: String): Boolean {
        if (text.indexOf('\uFFFD') >= 0) return true
        var suspicious = 0
        for (ch in text) {
            if (ch.code in 0x80..0xFF) suspicious++
        }
        return suspicious >= 4 && suspicious * 3 >= text.length
    }


    /** 以画面中心为准裁一个正方形，去掉上下/左右多余区域。 */
    private fun centerSquare(gray: Gray, ratio: Float): Gray? {
        val side = (min(gray.width, gray.height) * ratio).toInt()
        if (side < 48) return null
        // 已经是正方形、又按 1.0 取，和整帧完全一样，没必要重复解码。
        if (side >= min(gray.width, gray.height) && gray.width == gray.height) return null
        if (side > min(gray.width, gray.height)) return null

        val left = (gray.width - side) / 2
        val top = (gray.height - side) / 2
        val out = ByteArray(side * side)
        for (y in 0 until side) {
            val srcRow = (top + y) * gray.rowStride + left
            System.arraycopy(gray.data, srcRow, out, y * side, side)
        }
        return Gray(out, side, side, side)
    }

    /**
     * 3x3 锐化（中心 5、四邻 -1）。
     *
     * 目的不是让图「更好看」，而是把模糊模块的边缘重新拉开对比，
     * 让二值化能切在正确的位置。只在中心方框上做，算力可控。
     */
    private fun sharpen(gray: Gray): Gray? {
        val w = gray.width
        val h = gray.height
        if (w < 3 || h < 3) return null
        val src = gray.data
        val out = ByteArray(w * h)
        // 边界像素直接照抄，避免越界判断。
        for (x in 0 until w) {
            out[x] = src[x]
            out[(h - 1) * gray.rowStride + x] = src[(h - 1) * gray.rowStride + x]
        }
        for (y in 1 until h - 1) {
            val row = y * gray.rowStride
            out[row] = src[row]
            out[row + w - 1] = src[row + w - 1]
            for (x in 1 until w - 1) {
                val v = 5 * (src[row + x].toInt() and 0xFF) -
                    (src[row - gray.rowStride + x].toInt() and 0xFF) -
                    (src[row + gray.rowStride + x].toInt() and 0xFF) -
                    (src[row + x - 1].toInt() and 0xFF) -
                    (src[row + x + 1].toInt() and 0xFF)
                out[row + x] = v.coerceIn(0, 255).toByte()
            }
        }
        return Gray(out, w, h, w)
    }

    /**
     * 最近邻放大 2 倍。
     *
     * 目的不是「变清晰」，而是让小模块跨更多像素，二值化时边缘更稳。
     * 放大后上限 1200 像素，避免单帧解码变慢。
     */
    private fun scaled2x(gray: Gray): Gray? {
        if (gray.width * 2 > 1200 || gray.height * 2 > 1200) return null
        val w = gray.width * 2
        val h = gray.height * 2
        val out = ByteArray(w * h)
        for (y in 0 until h) {
            val srcRow = (y / 2) * gray.rowStride
            val dstRow = y * w
            for (x in 0 until w) {
                out[dstRow + x] = gray.data[srcRow + x / 2]
            }
        }
        return Gray(out, w, h, w)
    }

    /**
     * 按相机旋转角把 Y 平面转正。
     *
     * 旋转后宽高可能互换，返回的 rowStride 是新宽度（无 padding）。
     */
    private fun rotateGray(
        data: ByteArray,
        width: Int,
        height: Int,
        rowStride: Int,
        rotationDegrees: Int,
    ): Gray? {
        val deg = ((rotationDegrees % 360) + 360) % 360
        if (deg == 0) return Gray(data, width, height, rowStride)
        if (deg != 90 && deg != 180 && deg != 270) return Gray(data, width, height, rowStride)

        val outW: Int
        val outH: Int
        if (deg == 180) {
            outW = width
            outH = height
        } else {
            outW = height
            outH = width
        }
        val out = ByteArray(outW * outH)

        for (y in 0 until height) {
            val srcRow = y * rowStride
            when (deg) {
                90 -> {
                    // (x, y) -> (outW-1-y, x)
                    val col = height - 1 - y
                    for (x in 0 until width) {
                        out[x * outW + col] = data[srcRow + x]
                    }
                }
                180 -> {
                    val dstRow = (height - 1 - y) * outW
                    for (x in 0 until width) {
                        out[dstRow + (width - 1 - x)] = data[srcRow + x]
                    }
                }
                else -> {
                    // 270: (x, y) -> (y, outW-1-x)
                    val row = width - 1
                    for (x in 0 until width) {
                        out[(row - x) * outW + y] = data[srcRow + x]
                    }
                }
            }
        }
        return Gray(out, outW, outH, outW)
    }
}
