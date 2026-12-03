# 二维码闪显 (QrFlash)

[![License: MIT](https://img.shields.io/badge/License-MIT-blue.svg)](LICENSE)
[![Android](https://img.shields.io/badge/Android-10%2B-brightgreen.svg)](https://developer.android.com)
[![Kotlin](https://img.shields.io/badge/Kotlin-2.0-7F52FF.svg)](https://kotlinlang.org)

把任意文本 / 链接秒变成二维码，并用**最高屏幕亮度 + 全屏纯白**展示，方便另一台设备直接扫。

纯本地离线运行，**不需要联网、不申请任何权限**。

## 功能

- **链接、纯文本、邮箱、电话**都能直接转成二维码，自动识别内容类型并给出标签。
- **实时预览**：边输入边生成，无需点按钮。
- **全屏高亮展示**：屏幕亮度强制拉满、保持常亮、隐藏系统栏，白底黑码铺满整个屏幕；轻点屏幕或按返回键退出，亮度自动还原。
- **纠错级别可调**（L 7% / M 15% / Q 25% / H 30%），内容太长时自动提示并建议降低一档。
- **粘贴 / 示例链接 / 清空** 一键操作。
- **保存为 PNG**：导出高分辨率图片到相册 `Pictures/QrFlash/`（Android 10+ 使用 MediaStore，无需存储权限）。
- 支持从其他 App **分享文本** 到本应用（`ACTION_SEND text/plain`）。

## 截图

| 编辑与预览 | 全屏高亮 |
| --- | --- |
| <img src="docs/screenshot-editor.png" width="300" alt="编辑界面" /> | <img src="docs/screenshot-fullscreen.png" width="300" alt="全屏高亮展示" /> |

## 安装

从 [Releases](../../releases) 下载最新 APK 安装即可（Android 10 及以上）。

或自行编译：

```bash
git clone https://github.com/FrankeyLing/QrFlash.git
cd QrFlash
# 需要 JDK 17 与 Android SDK（platform 35 / build-tools 35.0.0）
echo "sdk.dir=/path/to/Android/Sdk" > local.properties
./gradlew :app:assembleDebug
# 产物：app/build/outputs/apk/debug/app-debug.apk
```

安装到手机：

```bash
adb install -r app/build/outputs/apk/debug/app-debug.apk
```

## 技术栈

| 组件 | 说明 |
| --- | --- |
| Kotlin + Jetpack Compose (Material 3) | 原生 UI，无 WebView |
| ZXing core 3.5.3 | 二维码编码 |
| 自绘 Canvas 渲染器 | 整数像素对齐 + 行合并，保证模块边缘锐利、任何尺寸都能扫 |
| MediaStore | 导出 PNG 到相册，零存储权限 |

关键实现点：

- `QrEncoder` 以 `MARGIN 0` 生成裸矩阵，静默区（quiet zone，4 模块）由渲染层绘制，避免 ZXing 直接放大导致白边比例失控。
- 全屏展示时通过 `WindowManager.LayoutParams.BRIGHTNESS_OVERRIDE_FULL` 覆盖系统亮度，并用 `FLAG_KEEP_SCREEN_ON` 防止息屏，退出时在 `DisposableEffect.onDispose` 中还原。
- 二维码渲染使用「每行连续黑块合并成矩形」的方式绘制，减少 draw 调用，同时保持模块对齐整数像素。

## 项目结构

```
app/src/main/java/com/frankey/qrflash/
├── MainActivity.kt          # 入口，处理 ACTION_SEND
├── QrViewModel.kt           # 文本/纠错级别状态与二维码生成
├── core/
│   ├── QrCode.kt            # 二维码数据模型、内容类型识别、ZXing 编码
│   └── QrExport.kt          # 位图渲染与相册导出
└── ui/
    ├── QrScreen.kt          # 编辑态 + 全屏展示态
    ├── QrCanvas.kt          # 二维码 Canvas 渲染
    ├── ScreenPower.kt       # 最高亮度 / 常亮 / 沉浸式
    └── Theme.kt             # 深色主题
```

单元测试覆盖：链接与中文往返解码、静默区、纠错级别与矩阵尺寸关系、超长文本异常、内容类型识别。

```bash
./gradlew :app:testDebugUnitTest
```

## 隐私

- 无 `INTERNET` 权限，所有内容都只留在本机。
- 不收集任何数据，不包含统计/广告 SDK。

## License

[MIT](LICENSE) © 2026 Frankey Ling