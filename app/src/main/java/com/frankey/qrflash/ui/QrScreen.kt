package com.frankey.qrflash.ui

import android.content.ClipboardManager
import android.content.ClipData
import android.content.Context
import android.widget.Toast
import androidx.activity.compose.BackHandler
import androidx.compose.animation.AnimatedVisibility
import androidx.compose.animation.fadeIn
import androidx.compose.animation.fadeOut
import androidx.compose.foundation.background
import androidx.compose.foundation.border
import androidx.compose.foundation.clickable
import androidx.compose.foundation.layout.Arrangement
import androidx.compose.foundation.layout.Box
import androidx.compose.foundation.layout.Column
import androidx.compose.foundation.layout.PaddingValues
import androidx.compose.foundation.layout.Row
import androidx.compose.foundation.layout.Spacer
import androidx.compose.foundation.layout.aspectRatio
import androidx.compose.foundation.layout.fillMaxSize
import androidx.compose.foundation.layout.fillMaxWidth
import androidx.compose.foundation.layout.height
import androidx.compose.foundation.layout.imePadding
import androidx.compose.foundation.layout.padding
import androidx.compose.foundation.layout.safeDrawingPadding
import androidx.compose.foundation.layout.size
import androidx.compose.foundation.layout.width
import androidx.compose.foundation.rememberScrollState
import androidx.compose.foundation.shape.RoundedCornerShape
import androidx.compose.foundation.text.KeyboardOptions
import androidx.compose.foundation.verticalScroll
import androidx.compose.material3.Button
import androidx.compose.material3.ButtonDefaults
import androidx.compose.material3.FilterChip
import androidx.compose.material3.FilterChipDefaults
import androidx.compose.material3.LocalTextStyle
import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.OutlinedTextField
import androidx.compose.material3.OutlinedTextFieldDefaults
import androidx.compose.material3.Text
import androidx.compose.material3.TextButton
import androidx.compose.runtime.Composable
import androidx.compose.runtime.LaunchedEffect
import androidx.compose.runtime.getValue
import androidx.compose.runtime.mutableStateOf
import androidx.compose.runtime.remember
import androidx.compose.runtime.rememberCoroutineScope
import androidx.compose.runtime.setValue
import androidx.compose.ui.Alignment
import androidx.compose.ui.Modifier
import androidx.compose.ui.draw.clip
import androidx.compose.ui.graphics.Color
import androidx.compose.ui.platform.LocalContext
import androidx.compose.ui.platform.LocalFocusManager
import androidx.compose.ui.text.font.FontFamily
import androidx.compose.ui.text.font.FontWeight
import androidx.compose.ui.text.input.KeyboardCapitalization
import androidx.compose.ui.text.style.TextAlign
import androidx.compose.ui.text.style.TextOverflow
import androidx.compose.ui.unit.dp
import androidx.compose.ui.unit.sp
import com.frankey.qrflash.QrViewModel
import com.frankey.qrflash.core.ContentKind
import com.frankey.qrflash.core.EcLevel
import com.frankey.qrflash.core.QrExport
import kotlinx.coroutines.Dispatchers
import kotlinx.coroutines.delay
import kotlinx.coroutines.launch
import kotlinx.coroutines.withContext

/**
 * 主界面。
 *
 * 三种状态：
 *  - 编辑态：输入文本 → 实时预览二维码；
 *  - 扫描态：相机实时识别 / 从相册选图识别，识别结果回填到编辑框；
 *  - 展示态：全屏纯白 + 最高亮度，把二维码铺到最大，给另一台设备扫。
 *
 * 之所以把“展示”单列成一屏：对着屏幕扫码时，屏幕上的其他元素都是干扰，
 * 而且系统亮度不够时相机会识别困难，所以展示态强制拉满亮度并保持常亮。
 */
@Composable
fun QrScreen(viewModel: QrViewModel) {
    var showFullScreen by remember { mutableStateOf(false) }
    var scanning by remember { mutableStateOf(false) }
    val qr = viewModel.qr

    // 文本变空或超长时，自动退出展示态（没东西可展示）。
    LaunchedEffect(qr == null) {
        if (qr == null) showFullScreen = false
    }

    if (showFullScreen && qr != null) {
        FullScreenQr(
            qr = qr,
            onDismiss = { showFullScreen = false },
        )
        return
    }

    if (scanning) {
        ScanScreen(
            onResult = { text ->
                viewModel.updateText(text)
                scanning = false
            },
            onClose = { scanning = false },
        )
        return
    }

    EditorScreen(
        viewModel = viewModel,
        onShowFullScreen = { if (viewModel.qr != null) showFullScreen = true },
        onScan = { scanning = true },
    )
}

@Composable
private fun EditorScreen(
    viewModel: QrViewModel,
    onShowFullScreen: () -> Unit,
    onScan: () -> Unit,
) {
    val context = LocalContext.current
    val focusManager = LocalFocusManager.current
    val scope = rememberCoroutineScope()

    Column(
        modifier = Modifier
            .fillMaxSize()
            .safeDrawingPadding()
            .verticalScroll(rememberScrollState())
            .imePadding()
            .padding(horizontal = 20.dp, vertical = 16.dp),
    ) {
        Row(verticalAlignment = Alignment.CenterVertically) {
            Text(
                text = "二维码闪显",
                style = MaterialTheme.typography.headlineSmall,
                fontWeight = FontWeight.SemiBold,
                color = MaterialTheme.colorScheme.onBackground,
            )
            Spacer(Modifier.weight(1f))
            TextButton(onClick = onScan) {
                Text("扫描", color = MaterialTheme.colorScheme.primary, fontSize = 15.sp)
            }
        }
        Text(
            text = "输入链接或任意文本，立刻生成二维码；也可以扫描别的二维码把内容取回来。",
            style = MaterialTheme.typography.bodyMedium,
            color = MaterialTheme.colorScheme.onSurfaceVariant,
            modifier = Modifier.padding(top = 4.dp),
        )

        Spacer(Modifier.height(18.dp))

        OutlinedTextField(
            value = viewModel.text,
            onValueChange = viewModel::updateText,
            modifier = Modifier
                .fillMaxWidth()
                .height(148.dp),
            placeholder = {
                Text("例如 https://example.com 或一段文字", color = MaterialTheme.colorScheme.onSurfaceVariant)
            },
            textStyle = LocalTextStyle.current.copy(fontSize = 15.sp, lineHeight = 22.sp),
            keyboardOptions = KeyboardOptions(capitalization = KeyboardCapitalization.None),
            shape = RoundedCornerShape(14.dp),
            colors = OutlinedTextFieldDefaults.colors(
                focusedContainerColor = MaterialTheme.colorScheme.surface,
                unfocusedContainerColor = MaterialTheme.colorScheme.surface,
                focusedBorderColor = MaterialTheme.colorScheme.primary,
                unfocusedBorderColor = MaterialTheme.colorScheme.outline,
                cursorColor = MaterialTheme.colorScheme.primary,
            ),
        )

        Row(
            modifier = Modifier
                .fillMaxWidth()
                .padding(top = 8.dp),
            verticalAlignment = Alignment.CenterVertically,
        ) {
            TextButton(onClick = {
                val clip = context.getSystemService(Context.CLIPBOARD_SERVICE) as ClipboardManager
                val pasted = clip.primaryClip
                    ?.takeIf { it.itemCount > 0 }
                    ?.getItemAt(0)
                    ?.coerceToText(context)
                    ?.toString()
                    ?.trim()
                    .orEmpty()
                if (pasted.isEmpty()) {
                    Toast.makeText(context, "剪贴板是空的", Toast.LENGTH_SHORT).show()
                } else {
                    viewModel.updateText(pasted)
                }
            }) { Text("粘贴") }

            TextButton(onClick = {
                viewModel.updateText("https://example.com")
            }) { Text("示例链接") }

            TextButton(
                onClick = {
                    val clipboard = context.getSystemService(Context.CLIPBOARD_SERVICE) as ClipboardManager
                    clipboard.setPrimaryClip(ClipData.newPlainText("QrFlash", viewModel.text))
                    Toast.makeText(context, "已复制到剪贴板", Toast.LENGTH_SHORT).show()
                },
                enabled = !viewModel.isEmpty,
            ) { Text("复制") }

            Spacer(Modifier.weight(1f))

            TextButton(
                onClick = {
                    viewModel.clear()
                    focusManager.clearFocus()
                },
                enabled = !viewModel.isEmpty,
            ) { Text("清空") }
        }

        Spacer(Modifier.height(8.dp))

        // 纠错级别：内容多/图案太密时可以往下调，换更大更疏的图案。
        Row(verticalAlignment = Alignment.CenterVertically) {
            Text(
                text = "纠错级别",
                style = MaterialTheme.typography.labelLarge,
                color = MaterialTheme.colorScheme.onSurfaceVariant,
            )
            Spacer(Modifier.width(12.dp))
            EcLevel.entries.forEach { level ->
                FilterChip(
                    selected = viewModel.level == level,
                    onClick = { viewModel.updateLevel(level) },
                    label = { Text("${level.label} ${level.percent}") },
                    modifier = Modifier.padding(end = 8.dp),
                    colors = FilterChipDefaults.filterChipColors(
                        selectedContainerColor = MaterialTheme.colorScheme.primaryContainer,
                        selectedLabelColor = MaterialTheme.colorScheme.onPrimaryContainer,
                    ),
                )
            }
        }

        Spacer(Modifier.height(16.dp))

        // 二维码预览卡片：白底黑码，点击进入全屏。
        Box(
            modifier = Modifier
                .fillMaxWidth()
                .aspectRatio(1f)
                .clip(RoundedCornerShape(20.dp))
                .background(Color.White)
                .then(
                    if (viewModel.qr != null) {
                        Modifier.clickable(
                            onClickLabel = "全屏展示二维码",
                            onClick = onShowFullScreen,
                        )
                    } else Modifier
                )
                .border(1.dp, MaterialTheme.colorScheme.outline, RoundedCornerShape(20.dp))
                .padding(14.dp),
            contentAlignment = Alignment.Center,
        ) {
            val qr = viewModel.qr
            when {
                qr != null -> {
                    QrCanvas(qr = qr, modifier = Modifier.fillMaxSize())
                }
                viewModel.tooLongBytes != null -> {
                    Text(
                        text = "内容太长了\n当前 ${viewModel.tooLongBytes} 字节，超出该纠错级别的容量。\n请缩短内容，或把纠错级别调低一档。",
                        color = Color(0xFF8A1F1F),
                        textAlign = TextAlign.Center,
                        style = MaterialTheme.typography.bodyMedium,
                        modifier = Modifier.padding(24.dp),
                    )
                }
                else -> {
                    Text(
                        text = "输入内容后\n这里会显示二维码",
                        color = Color(0xFF9AA3AC),
                        textAlign = TextAlign.Center,
                        style = MaterialTheme.typography.bodyLarge,
                    )
                }
            }
        }

        if (viewModel.qr != null) {
            Row(
                modifier = Modifier
                    .fillMaxWidth()
                    .padding(top = 10.dp),
                verticalAlignment = Alignment.CenterVertically,
            ) {
                KindBadge(viewModel.contentKind)
                Spacer(Modifier.width(8.dp))
                Text(
                    text = "${viewModel.qr!!.size}×${viewModel.qr!!.size} 模块 · ${viewModel.text.toByteArray().size} 字节",
                    style = MaterialTheme.typography.bodySmall,
                    color = MaterialTheme.colorScheme.onSurfaceVariant,
                )
                Spacer(Modifier.weight(1f))
                Text(
                    text = "点击二维码全屏",
                    style = MaterialTheme.typography.bodySmall,
                    color = MaterialTheme.colorScheme.primary,
                )
            }
        }

        Spacer(Modifier.height(16.dp))

        Button(
            onClick = onShowFullScreen,
            enabled = viewModel.qr != null,
            modifier = Modifier
                .fillMaxWidth()
                .height(52.dp),
            shape = RoundedCornerShape(14.dp),
        ) {
            Text("全屏高亮展示", fontSize = 16.sp, fontWeight = FontWeight.Medium)
        }

        Spacer(Modifier.height(10.dp))

        TextButton(
            onClick = {
                val qr = viewModel.qr ?: return@TextButton
                scope.launch {
                    val result = runCatching {
                        withContext(Dispatchers.IO) { QrExport.saveToGallery(context, qr) }
                    }
                    Toast.makeText(
                        context,
                        if (result.isSuccess) "已保存到相册 Pictures/QrFlash" else "保存失败：${result.exceptionOrNull()?.message}",
                        Toast.LENGTH_LONG,
                    ).show()
                }
            },
            enabled = viewModel.qr != null,
            modifier = Modifier.fillMaxWidth(),
        ) {
            Text("保存为 PNG 图片", color = MaterialTheme.colorScheme.primary, fontSize = 15.sp)
        }

        Spacer(Modifier.height(24.dp))
    }
}

@Composable
private fun KindBadge(kind: ContentKind) {
    val bg = when (kind) {
        ContentKind.Link -> Color(0xFF16465C)
        ContentKind.Email -> Color(0xFF2E5B33)
        ContentKind.Phone -> Color(0xFF4A3A16)
        ContentKind.Text -> Color(0xFF2C333B)
    }
    val fg = when (kind) {
        ContentKind.Link -> Color(0xFF9BDCFF)
        ContentKind.Email -> Color(0xFFB6ECBB)
        ContentKind.Phone -> Color(0xFFF0D59A)
        ContentKind.Text -> Color(0xFFC6CBD2)
    }
    Text(
        text = kind.label,
        color = fg,
        style = MaterialTheme.typography.labelMedium,
        modifier = Modifier
            .clip(RoundedCornerShape(6.dp))
            .background(bg)
            .padding(horizontal = 8.dp, vertical = 3.dp),
    )
}

/**
 * 全屏展示态。
 *
 * 屏幕亮度拉满 + 常亮 + 隐藏系统栏，背景纯白，二维码尽量铺满。
 * 单击任意位置退出；系统返回键同样退出。
 */
@Composable
private fun FullScreenQr(
    qr: com.frankey.qrflash.core.QrCode,
    onDismiss: () -> Unit,
) {
    KeepScreenBright(keepOn = true)
    ImmersiveFullScreen(enabled = true)

    BackHandler(onBack = onDismiss)

    // 顶部提示 3 秒后自动淡出，不遮挡扫码。
    var showHint by remember { mutableStateOf(true) }
    LaunchedEffect(Unit) {
        delay(3_000)
        showHint = false
    }

    Box(
        modifier = Modifier
            .fillMaxSize()
            .background(Color.White)
            .clickable(onClickLabel = "退出全屏", onClick = onDismiss),
        contentAlignment = Alignment.Center,
    ) {
        QrCanvas(
            qr = qr,
            modifier = Modifier
                .fillMaxSize()
                .safeDrawingPadding(),
        )

        AnimatedVisibility(
            visible = showHint,
            enter = fadeIn(),
            exit = fadeOut(),
            modifier = Modifier
                .align(Alignment.BottomCenter)
                .padding(bottom = 24.dp),
        ) {
            Text(
                text = "屏幕已调到最亮 · 轻点屏幕退出全屏",
                color = Color(0xFF5A6470),
                style = MaterialTheme.typography.bodySmall,
                modifier = Modifier
                    .clip(RoundedCornerShape(20.dp))
                    .background(Color(0x14000000))
                    .padding(horizontal = 14.dp, vertical = 8.dp),
            )
        }
    }
}
