package com.frankey.qrflash.core

import android.content.ContentValues
import android.content.Context
import android.graphics.Bitmap
import android.graphics.Canvas
import android.graphics.Paint
import android.net.Uri
import android.os.Build
import android.os.Environment
import android.provider.MediaStore
import java.io.OutputStream

/**
 * 把二维码导出成 PNG，存到系统的“图片/QrFlash”目录。
 *
 * 使用 MediaStore 新建条目，Android 10+ 属于应用自己的写入，
 * 不需要任何存储权限；保存完成后系统相册能直接看到。
 */
object QrExport {

    private const val TARGET_MODULE_PX = 12

    /** 生成位图：纯黑白、整数倍模块，方便打印或发给别人。 */
    fun renderBitmap(qr: QrCode, targetModulePx: Int = TARGET_MODULE_PX): Bitmap {
        val total = qr.size + 2 * QrEncoder.QUIET_ZONE
        val module = targetModulePx
        val side = total * module
        val bitmap = Bitmap.createBitmap(side, side, Bitmap.Config.ARGB_8888)
        val canvas = Canvas(bitmap)
        canvas.drawColor(android.graphics.Color.WHITE)

        val paint = Paint(Paint.ANTI_ALIAS_FLAG).apply {
            color = android.graphics.Color.BLACK
            style = Paint.Style.FILL
        }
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
                canvas.drawRect(
                    (offset + module * x).toFloat(),
                    (offset + module * y).toFloat(),
                    (offset + module * end).toFloat(),
                    (offset + module * (y + 1)).toFloat(),
                    paint,
                )
                x = end
            }
        }
        return bitmap
    }

    /** 保存到相册，返回新图片的 content URI。 */
    fun saveToGallery(context: Context, qr: QrCode): Uri {
        val bitmap = renderBitmap(qr)
        val resolver = context.contentResolver
        val name = "QR_${System.currentTimeMillis()}"

        val values = ContentValues().apply {
            put(MediaStore.Images.Media.DISPLAY_NAME, "$name.png")
            put(MediaStore.Images.Media.MIME_TYPE, "image/png")
            if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
                put(MediaStore.Images.Media.RELATIVE_PATH, "${Environment.DIRECTORY_PICTURES}/QrFlash")
                put(MediaStore.Images.Media.IS_PENDING, 1)
            }
        }

        val uri = resolver.insert(MediaStore.Images.Media.EXTERNAL_CONTENT_URI, values)
            ?: error("无法在相册中创建图片")
        try {
            resolver.openOutputStream(uri)?.use { out: OutputStream ->
                if (!bitmap.compress(Bitmap.CompressFormat.PNG, 100, out)) {
                    error("写入 PNG 失败")
                }
            } ?: error("无法打开输出流")
        } catch (t: Throwable) {
            resolver.delete(uri, null, null)
            throw t
        }

        if (Build.VERSION.SDK_INT >= Build.VERSION_CODES.Q) {
            values.clear()
            values.put(MediaStore.Images.Media.IS_PENDING, 0)
            resolver.update(uri, values, null, null)
        }
        bitmap.recycle()
        return uri
    }
}
