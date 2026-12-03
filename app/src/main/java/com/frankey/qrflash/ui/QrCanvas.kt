package com.frankey.qrflash.ui

import androidx.compose.foundation.Canvas
import androidx.compose.ui.Modifier
import androidx.compose.ui.geometry.Offset
import androidx.compose.ui.geometry.Size
import androidx.compose.ui.graphics.Color
import androidx.compose.runtime.Composable
import com.frankey.qrflash.core.QrCode
import com.frankey.qrflash.core.QrEncoder
import kotlin.math.floor
import kotlin.math.min

/**
 * 把 [QrCode] 画到画布上。
 *
 * 两个细节：
 *  1. 每个模块按“整数像素”绘制并整体居中，避免缩放插值导致边缘发虚；
 *  2. 同一行里连续的黑模块合并成一个矩形，减少绘制调用。
 * 白底由这里一并涂满（含静区），所以外层不用再垫背景。
 */
@Composable
fun QrCanvas(
    qr: QrCode,
    modifier: Modifier = Modifier,
    dark: Color = Color.Black,
    light: Color = Color.White,
) {
    Canvas(modifier) {
        drawRect(light)

        val total = qr.size + 2 * QrEncoder.QUIET_ZONE
        val side = min(size.width, size.height)
        if (side < total) return@Canvas // 空间太小，画出来也没有意义

        val module = floor(side / total)
        val codePx = module * total
        val originX = floor((size.width - codePx) / 2f)
        val originY = floor((size.height - codePx) / 2f)
        val offset = module * QrEncoder.QUIET_ZONE

        for (y in 0 until qr.size) {
            var x = 0
            while (x < qr.size) {
                if (!qr.isDark(x, y)) {
                    x++
                    continue
                }
                var end = x + 1
                while (end < qr.size && qr.isDark(end, y)) end++
                drawRect(
                    color = dark,
                    topLeft = Offset(originX + offset + module * x, originY + offset + module * y),
                    size = Size(module * (end - x), module),
                )
                x = end
            }
        }
    }
}
