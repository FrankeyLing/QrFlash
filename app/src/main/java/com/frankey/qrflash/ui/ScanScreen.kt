package com.frankey.qrflash.ui

import android.Manifest
import android.content.ClipData
import android.content.ClipboardManager
import android.content.Context
import android.content.pm.PackageManager
import android.graphics.BitmapFactory
import android.net.Uri
import android.util.Size
import android.widget.Toast
import androidx.activity.compose.BackHandler
import androidx.activity.compose.rememberLauncherForActivityResult
import androidx.activity.result.PickVisualMediaRequest
import androidx.activity.result.contract.ActivityResultContracts
import androidx.camera.core.Camera
import androidx.camera.core.CameraSelector
import androidx.camera.core.ImageAnalysis
import androidx.camera.core.ImageProxy
import androidx.camera.core.Preview
import androidx.camera.core.resolutionselector.ResolutionSelector
import androidx.camera.core.resolutionselector.ResolutionStrategy
import androidx.camera.lifecycle.ProcessCameraProvider
import androidx.camera.view.PreviewView
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.material3.Button
import androidx.compose.material3.CircularProgressIndicator
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.DisposableEffect
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableFloatStateOf
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberUpdatedState
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalLifecycleOwner
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import androidx.compose.ui.viewinterop.AndroidView
import androidx.core.content.ContextCompat
import androidx.lifecycle.LifecycleOwner
import com.frankey.qrflash.core.QrDecoder
import java.util.concurrent.Executors
import java.util.concurrent.atomic.AtomicBoolean
import kotlin.math.max

/**
 * 扫码页。
 *
 * 双向转换里的“另一半”：相机实时预览 + 逐帧解码，或从相册选一张图解码。
 * 解出来的内容交回给编辑态，于是“扫进来”的码可以立刻再“发出去”，
 * 中间的文本还能顺手改。
 *
 * 相机帧只在本地内存里过一遍，不落盘、不上传。
 */
@Composable
fun ScanScreen(
    onResult: (String) -> Unit,
    onClose: () -> Unit,
) {
    val context = LocalContext.current

    var granted by remember {
        mutableStateOf(
            ContextCompat.checkSelfPermission(context, Manifest.permission.CAMERA) ==
                PackageManager.PERMISSION_GRANTED,
        )
    }
    var askedOnce by remember { mutableStateOf(false) }
    val hasCamera = remember { context.packageManager.hasSystemFeature(PackageManager.FEATURE_CAMERA_ANY) }

    val permissionLauncher = rememberLauncherForActivityResult(
        ActivityResultContracts.RequestPermission(),
    ) { result ->
        askedOnce = true
        granted = result
    }

    // 扫描结果：命中后暂停取帧，让用户确认。
    var result by remember { mutableStateOf<String?>(null) }
    var torchOn by remember { mutableStateOf(false) }
    var camera by remember { mutableStateOf<Camera?>(null) }
    var importing by remember { mutableStateOf(false) }
    var importError by remember { mutableStateOf<String?>(null) }

    // 结果卡片打开时，系统返回键先关掉卡片回到实时扫描；没有结果时才退出扫描页。
    BackHandler {
        if (result != null) {
            result = null
            importError = null
            torchOn = false
        } else {
            torchOn = false
            onClose()
        }
    }

    val pickImage = rememberLauncherForActivityResult(
        ActivityResultContracts.PickVisualMedia(),
    ) { uri: Uri? ->
        if (uri == null) return@rememberLauncherForActivityResult
        importing = true
        importError = null
        decodeImage(context, uri) { text ->
            importing = false
            if (text == null) {
                importError = "这张图里没有识别到二维码"
            } else {
                result = text
                torchOn = false
            }
        }
    }

    Box(
        modifier = Modifier
            .fillMaxSize()
            .background(Color(0xFF0B0E12)),
    ) {
        if (granted && hasCamera) {
            CameraPreview(
                paused = result != null,
                onDecoded = { text ->
                    if (result == null) {
                        result = text
                        torchOn = false
                    }
                },
                onCamera = { camera = it },
            )
            ScanFrameOverlay()
        }

        // 顶部：返回 + 标题 + 手电筒
        Row(
            modifier = Modifier
                .align(Alignment.TopCenter)
                .safeDrawingPadding()
                .fillMaxWidth()
                .padding(horizontal = 8.dp, vertical = 4.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            TextButton(onClick = onClose) {
                Text("返回", color = Color(0xFFE7E9EC), fontSize = 15.sp)
            }
            Spacer(Modifier.weight(1f))
            Text(
                text = "扫描二维码",
                color = Color(0xFFE7E9EC),
                style = MaterialTheme.typography.titleMedium,
                fontWeight = FontWeight.Medium,
            )
            Spacer(Modifier.weight(1f))
            TextButton(
                onClick = { torchOn = !torchOn },
                enabled = camera?.cameraInfo?.hasFlashUnit() == true,
            ) {
                Text(
                    text = if (torchOn) "关灯" else "开灯",
                    color = if (camera?.cameraInfo?.hasFlashUnit() == true) {
                        if (torchOn) Color(0xFFFFD54F) else Color(0xFFE7E9EC)
                    } else {
                        Color(0xFF5A6470)
                    },
                    fontSize = 15.sp,
                )
            }
        }

        LaunchedEffect(torchOn, camera) {
            camera?.cameraControl?.enableTorch(torchOn)
        }

        when {
            !hasCamera -> ScanMessage(
                title = "这台设备没有摄像头",
                body = "仍然可以在「生成」页把文本转成二维码，或从相册选一张二维码图片识别。",
                action = "从相册选择" to {
                    pickImage.launch(
                        PickVisualMediaRequest(ActivityResultContracts.PickVisualMedia.ImageOnly),
                    )
                },
            )

            !granted -> ScanMessage(
                title = "需要相机权限",
                body = if (askedOnce) {
                    "没有相机权限无法实时扫码。你可以到系统设置里手动开启，或先从相册选图识别。"
                } else {
                    "相机只用来在本地识别二维码，画面不会保存也不会联网上传。"
                },
                action = if (askedOnce) {
                    "从相册选择" to {
                        pickImage.launch(
                            PickVisualMediaRequest(ActivityResultContracts.PickVisualMedia.ImageOnly),
                        )
                    }
                } else {
                    "允许使用相机" to { permissionLauncher.launch(Manifest.permission.CAMERA) }
                },
            )
        }

        // 底部：相册导入 + 状态提示
        Column(
            modifier = Modifier
                .align(Alignment.BottomCenter)
                .safeDrawingPadding()
                .fillMaxWidth()
                .padding(horizontal = 24.dp, vertical = 32.dp),
            horizontalAlignment = Alignment.CenterHorizontally,
        ) {
            if (importError != null) {
                Text(
                    text = importError!!,
                    color = Color(0xFFFFB4AB),
                    style = MaterialTheme.typography.bodyMedium,
                    textAlign = TextAlign.Center,
                    modifier = Modifier.padding(bottom = 12.dp),
                )
            }
            if (granted && hasCamera && result == null) {
                Text(
                    text = "把二维码放进框内，会自动识别",
                    color = Color(0xFFB9C0C8),
                    style = MaterialTheme.typography.bodyMedium,
                    modifier = Modifier.padding(bottom = 16.dp),
                )
            }
            TextButton(
                onClick = {
                    pickImage.launch(
                        PickVisualMediaRequest(ActivityResultContracts.PickVisualMedia.ImageOnly),
                    )
                },
                enabled = !importing,
            ) {
                if (importing) {
                    CircularProgressIndicator(
                        modifier = Modifier.size(16.dp),
                        strokeWidth = 2.dp,
                        color = MaterialTheme.colorScheme.primary,
                    )
                    Spacer(Modifier.width(8.dp))
                }
                Text(
                    text = if (importing) "正在识别…" else "从相册选择图片",
                    color = MaterialTheme.colorScheme.primary,
                    fontSize = 15.sp,
                )
            }
        }

        // 识别结果确认层
        result?.let { text ->
            ScanResultCard(
                text = text,
                onUse = {
                    torchOn = false
                    onResult(text)
                },
                onCopy = {
                    val clipboard = context.getSystemService(Context.CLIPBOARD_SERVICE) as ClipboardManager
                    clipboard.setPrimaryClip(ClipData.newPlainText("QrFlash", text))
                    Toast.makeText(context, "已复制到剪贴板", Toast.LENGTH_SHORT).show()
                },
            )
        }
    }
}

@Composable
private fun ScanMessage(title: String, body: String, action: Pair<String, () -> Unit>) {
    Column(
        modifier = Modifier
            .fillMaxSize()
            .safeDrawingPadding()
            .padding(horizontal = 40.dp),
        verticalArrangement = Arrangement.Center,
        horizontalAlignment = Alignment.CenterHorizontally,
    ) {
        Text(
            text = title,
            color = Color(0xFFE7E9EC),
            style = MaterialTheme.typography.titleLarge,
            textAlign = TextAlign.Center,
        )
        Spacer(Modifier.height(10.dp))
        Text(
            text = body,
            color = Color(0xFFB9C0C8),
            style = MaterialTheme.typography.bodyMedium,
            textAlign = TextAlign.Center,
        )
        Spacer(Modifier.height(24.dp))
        Button(onClick = action.second) { Text(action.first) }
    }
}

/** 取景框：方框边线 + 四角加粗，只做视觉引导，不参与裁剪。 */
@Composable
private fun ScanFrameOverlay() {
    Box(
        modifier = Modifier
            .fillMaxSize()
            .safeDrawingPadding(),
        contentAlignment = Alignment.Center,
    ) {
        Box(
            modifier = Modifier
                .fillMaxWidth(0.72f)
                .height(240.dp)
                .border(1.dp, Color(0x66FFFFFF), RoundedCornerShape(18.dp)),
        )
    }
}

@Composable
private fun ScanResultCard(
    text: String,
    onUse: () -> Unit,
    onCopy: () -> Unit,
) {
    Box(
        modifier = Modifier
            .fillMaxSize()
            .background(Color(0xCC000000))
            .padding(24.dp),
        contentAlignment = Alignment.Center,
    ) {
        Column(
            modifier = Modifier
                .fillMaxWidth()
                .clip(RoundedCornerShape(20.dp))
                .background(Color(0xFF171C22))
                .border(1.dp, Color(0xFF3E474F), RoundedCornerShape(20.dp))
                .padding(20.dp),
        ) {
            Text(
                text = "识别成功",
                color = MaterialTheme.colorScheme.primary,
                style = MaterialTheme.typography.titleMedium,
                fontWeight = FontWeight.SemiBold,
            )
            Spacer(Modifier.height(10.dp))
            Text(
                text = text,
                color = Color(0xFFE7E9EC),
                style = MaterialTheme.typography.bodyMedium,
                maxLines = 8,
                overflow = TextOverflow.Ellipsis,
                modifier = Modifier
                    .fillMaxWidth()
                    .clip(RoundedCornerShape(10.dp))
                    .background(Color(0xFF0E1116))
                    .padding(12.dp),
            )
            Spacer(Modifier.height(16.dp))
            Row(horizontalArrangement = Arrangement.spacedBy(10.dp)) {
                Button(
                    onClick = onUse,
                    modifier = Modifier.weight(1f),
                    shape = RoundedCornerShape(12.dp),
                ) { Text("用来生成二维码") }
                TextButton(onClick = onCopy, modifier = Modifier.weight(1f)) {
                    Text("复制", color = Color(0xFFB9C0C8))
                }
            }
        }
    }
}

/**
 * 相机预览 + 分析。
 *
 * 分析帧取 1280x720：足够识别屏幕/纸面上的二维码，单帧解码又能压在毫秒级。
 * 命中后由 [paused] 停掉分析，避免重复回调。
 *
 * 手感上的几件事都做了：
 *  - 点按对焦并自动曝光（对着屏幕扫时反光会让曝光跑偏）；
 *  - 双指捏合变焦，离得远的小码不用挪手机；
 *  - 持续自动对焦由 CameraX 默认的 CONTROL_AF_MODE_CONTINUOUS_PICTURE 负责。
 */
@Composable
private fun CameraPreview(
    paused: Boolean,
    onDecoded: (String) -> Unit,
    onCamera: (Camera?) -> Unit,
) {
    val context = LocalContext.current
    val lifecycleOwner: LifecycleOwner = LocalLifecycleOwner.current
    val currentOnDecoded by rememberUpdatedState(onDecoded)

    val analysisExecutor = remember { Executors.newSingleThreadExecutor() }
    val consumed = remember { AtomicBoolean(false) }

    // 暂停时重置，允许下一次识别。
    LaunchedEffect(paused) {
        if (paused) consumed.set(true) else consumed.set(false)
    }

    var camera by remember { mutableStateOf<Camera?>(null) }
    var zoomRatio by remember { mutableFloatStateOf(1f) }
    var zoomMax by remember { mutableFloatStateOf(1f) }

    val previewView = remember {
        PreviewView(context).apply {
            scaleType = PreviewView.ScaleType.FILL_CENTER
            implementationMode = PreviewView.ImplementationMode.COMPATIBLE
        }
    }

    // 点按对焦 + 双指变焦共用同一个触摸监听。
    // PreviewView 只有一个 OnTouchListener，分开设置会互相覆盖。
    DisposableEffect(previewView, camera) {
        val cam = camera
        if (cam == null) {
            return@DisposableEffect onDispose { }
        }

        val tapDetector = android.view.GestureDetector(
            context,
            object : android.view.GestureDetector.SimpleOnGestureListener() {
                override fun onSingleTapUp(e: android.view.MotionEvent): Boolean {
                    // 屏幕坐标 → 传感器坐标，触发一次 AF+AE，3 秒后自动恢复连续对焦。
                    val point = previewView.meteringPointFactory.createPoint(e.x, e.y)
                    val action = androidx.camera.core.FocusMeteringAction
                        .Builder(
                            point,
                            androidx.camera.core.FocusMeteringAction.FLAG_AF or
                                androidx.camera.core.FocusMeteringAction.FLAG_AE,
                        )
                        .setAutoCancelDuration(3, java.util.concurrent.TimeUnit.SECONDS)
                        .build()
                    runCatching { cam.cameraControl.startFocusAndMetering(action) }
                    return true
                }
            },
        )

        val scaleDetector = android.view.ScaleGestureDetector(
            context,
            object : android.view.ScaleGestureDetector.SimpleOnScaleGestureListener() {
                override fun onScale(detector: android.view.ScaleGestureDetector): Boolean {
                    val current = runCatching {
                        cam.cameraInfo.zoomState.value?.zoomRatio
                    }.getOrNull() ?: zoomRatio
                    val target = (current * detector.scaleFactor).coerceIn(1f, zoomMax)
                    zoomRatio = target
                    runCatching { cam.cameraControl.setZoomRatio(target) }
                    return true
                }
            },
        )

        previewView.setOnTouchListener { _, event ->
            scaleDetector.onTouchEvent(event)
            // 多指时不当作点按，避免捏合结束误触发对焦。
            if (event.pointerCount > 1) true else tapDetector.onTouchEvent(event)
        }
        onDispose { previewView.setOnTouchListener(null) }
    }

    DisposableEffect(lifecycleOwner) {
        val future = ProcessCameraProvider.getInstance(context)
        var provider: ProcessCameraProvider? = null

        future.addListener({
            val cameraProvider = runCatching { future.get() }.getOrNull() ?: return@addListener
            provider = cameraProvider

            val preview = Preview.Builder().build().also {
                it.setSurfaceProvider(previewView.surfaceProvider)
            }

            val resolution = ResolutionSelector.Builder()
                .setAspectRatioStrategy(
                    androidx.camera.core.resolutionselector.AspectRatioStrategy.RATIO_4_3_FALLBACK_AUTO_STRATEGY,
                )
                .setResolutionStrategy(
                    ResolutionStrategy(
                        Size(1280, 960),
                        ResolutionStrategy.FALLBACK_RULE_CLOSEST_HIGHER_THEN_LOWER,
                    ),
                )
                .build()

            val analysis = ImageAnalysis.Builder()
                .setResolutionSelector(resolution)
                .setBackpressureStrategy(ImageAnalysis.STRATEGY_KEEP_ONLY_LATEST)
                .build()

            analysis.setAnalyzer(analysisExecutor) { image ->
                try {
                    if (consumed.get()) return@setAnalyzer
                    val plane = image.luminancePlane()
                    val text = QrDecoder.decodeYuv(
                        data = plane.data,
                        width = plane.width,
                        height = plane.height,
                        rowStride = plane.rowStride,
                        rotationDegrees = image.imageInfo.rotationDegrees,
                    )
                    if (text != null && consumed.compareAndSet(false, true)) {
                        currentOnDecoded(text)
                    }
                } finally {
                    image.close()
                }
            }

            runCatching {
                cameraProvider.unbindAll()
                // 优先后置（扫别人屏幕/纸面最顺手），没有后置就退回任意可用摄像头。
                val selector = if (cameraProvider.hasCamera(CameraSelector.DEFAULT_BACK_CAMERA)) {
                    CameraSelector.DEFAULT_BACK_CAMERA
                } else {
                    CameraSelector.DEFAULT_FRONT_CAMERA
                }
                val bound = cameraProvider.bindToLifecycle(
                    lifecycleOwner,
                    selector,
                    preview,
                    analysis,
                )
                zoomMax = bound.cameraInfo.zoomState.value?.maxZoomRatio ?: 1f
                camera = bound
                onCamera(bound)
            }
        }, ContextCompat.getMainExecutor(context))

        onDispose {
            runCatching { provider?.unbindAll() }
            camera = null
            onCamera(null)
        }
    }

    DisposableEffect(Unit) {
        onDispose {
            analysisExecutor.shutdown()
        }
    }

    AndroidView(
        factory = { previewView },
        modifier = Modifier.fillMaxSize(),
    )
}

/**
 * 取出相机的 Y 平面。
 *
 * YUV_420_888 的 Y 平面通常 pixelStride = 1、rowStride ≥ width，行尾有 padding，
 * 此时直接把 buffer 原样交出并返回真实 rowStride 即可；若 pixelStride > 1
 * 则需要逐像素压实，压实后每行跨度就等于 width。
 */
private class LumaPlane(
    val data: ByteArray,
    val width: Int,
    val height: Int,
    val rowStride: Int,
)

private fun ImageProxy.luminancePlane(): LumaPlane {
    val plane = planes[0]
    val buffer = plane.buffer
    val pixelStride = plane.pixelStride
    val rowStride = plane.rowStride

    if (pixelStride == 1) {
        val data = ByteArray(buffer.remaining())
        buffer.get(data)
        return LumaPlane(data, width, height, rowStride)
    }

    val data = ByteArray(width * height)
    val row = ByteArray(rowStride)
    var out = 0
    for (y in 0 until height) {
        buffer.position(y * rowStride)
        buffer.get(row, 0, minOf(rowStride, buffer.remaining()))
        var x = 0
        while (x < width) {
            data[out++] = row[x * pixelStride]
            x++
        }
    }
    return LumaPlane(data, width, height, width)
}

/**
 * 从相册图片里解码。
 *
 * 先用 inJustDecodeBounds 读到原尺寸，按长边 ≤1920 采样解码，
 * 避免 4000 万像素的图直接进内存。缩小版没扫出来再由
 * QrDecoder.decodePixelsMulti 回退原图分辨率重试。
 */
private fun decodeImage(context: Context, uri: Uri, onDone: (String?) -> Unit) {
    Thread {
        val text = runCatching {
            val bounds = BitmapFactory.Options().apply { inJustDecodeBounds = true }
            context.contentResolver.openInputStream(uri)?.use {
                BitmapFactory.decodeStream(it, null, bounds)
            }
            if (bounds.outWidth <= 0 || bounds.outHeight <= 0) return@runCatching null

            val maxSide = max(bounds.outWidth, bounds.outHeight)
            var sample = 1
            while (maxSide / sample > 1920) sample *= 2

            val options = BitmapFactory.Options().apply {
                inSampleSize = sample
                // 二维码是黑白的，不需要 ARGB 8888 那么大的内存。
                inPreferredConfig = android.graphics.Bitmap.Config.ARGB_8888
            }
            val bitmap = context.contentResolver.openInputStream(uri)?.use {
                BitmapFactory.decodeStream(it, null, options)
            } ?: return@runCatching null

            try {
                val w = bitmap.width
                val h = bitmap.height
                val pixels = IntArray(w * h)
                bitmap.getPixels(pixels, 0, w, 0, 0, w, h)
                QrDecoder.decodePixelsMulti(pixels, w, h)
            } finally {
                bitmap.recycle()
            }
        }.getOrNull()
        android.os.Handler(context.mainLooper).post { onDone(text) }
    }.start()
}
