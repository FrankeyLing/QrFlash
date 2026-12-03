package com.frankey.qrflash.ui

import androidx.compose.material3.MaterialTheme
import androidx.compose.material3.darkColorScheme
import androidx.compose.runtime.Composable
import androidx.compose.ui.graphics.Color

/**
 * 应用主题。
 *
 * 只有深色主题：编辑区是深色，二维码本身用纯白卡片承载，
 * 这样屏幕大部分区域是暗的，只有二维码那块最亮，视觉焦点很清楚。
 */
private val AppColorScheme = darkColorScheme(
    primary = Color(0xFF4FC3F7),
    onPrimary = Color(0xFF04222F),
    primaryContainer = Color(0xFF16465C),
    onPrimaryContainer = Color(0xFFD7F1FF),
    secondary = Color(0xFF62C46B),
    onSecondary = Color(0xFF08210B),
    background = Color(0xFF0E1116),
    onBackground = Color(0xFFE7E9EC),
    surface = Color(0xFF171C22),
    onSurface = Color(0xFFE7E9EC),
    surfaceVariant = Color(0xFF252C34),
    onSurfaceVariant = Color(0xFFB9C0C8),
    outline = Color(0xFF3E474F),
    error = Color(0xFFFF8A80),
)

@Composable
fun QrFlashTheme(content: @Composable () -> Unit) {
    MaterialTheme(colorScheme = AppColorScheme, content = content)
}
