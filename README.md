# 二维码闪显 (QrFlash)

[![License: MIT](https://img.shields.io/badge/License-MIT-blue.svg)](LICENSE)
[![Android](https://img.shields.io/badge/Android-10%2B-brightgreen.svg)](https://developer.android.com)
[![Kotlin](https://img.shields.io/badge/Kotlin-2.0-7F52FF.svg)](https://kotlinlang.org)

双向的二维码工具：把任意文本 / 链接秒变成二维码，并用**最高屏幕亮度 + 全屏纯白**展示，方便另一台设备直接扫；也能**扫描别人的二维码把内容取回**，一键导回编辑框继续用。

纯本地离线运行，**不联网、不上传**。只有扫描功能会申请相机权限。

## 功能

- **链接、纯文本、邮箱、电话**都能直接转成二维码，自动识别内容类型并给出标签。
- **实时预览**：边输入边生成，无需点按钮。
- **全屏高亮展示**：屏幕亮度强制拉满、保持常亮、隐藏系统栏，白底黑码铺满整个屏幕；轻点屏幕或按返回键退出，亮度自动还原。
- **纠错级别可调**（L 7% / M 15% / Q 25% / H 30%），内容太长时自动提示并建议降低一档。
- **粘贴 / 示例链接 / 清空** 一键操作。
- **保存为 PNG**：导出高分辨率图片到相册 `Pictures/QrFlash/`（Android 10+ 使用 MediaStore，无需存储权限）。
- 支持从其他 App **分享文本** 到本应用（`ACTION_SEND text/plain`）。

### 扫码（新增）

- **实时相机扫描**：CameraX + 本地 ZXing 解码，识别到内容后弹出结果卡片，可直接「用来生成二维码」回填编辑框，或继续扫下一个。
- **相册识图**：没有相机权限、或想识别截图/照片里的二维码时，从相册挑图识别。
- **点按对焦 + 双指变焦**：点哪里对哪里（同时锁定曝光），双指捏合在相机支持的范围内变焦，远距离的小码也能拉近对焦。
- **手电筒**：暗光环境下一键补光。
- **针对真实拍摄做了专门的鲁棒性处理**（见下文「扫码为什么扫得动」）。

## 截图

| 编辑与预览 | 全屏高亮 |
| --- | --- |
| <img src="docs/screenshot-editor.png" width="300" alt="编辑界面" /> | <img src="docs/screenshot-fullscreen.png" width="300" alt="全屏高亮展示" /> |

| 扫描 | 识别结果 |
| --- | --- |
| <img src="docs/screenshot-scan.png" width="300" alt="相机扫描界面" /> | <img src="docs/screenshot-scan-result.png" width="300" alt="识别结果卡片" /> |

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
| ZXing core 3.5.3 | 二维码编码 + 解码 |
| CameraX 1.4.2 | 实时预览、图像分析、对焦/变焦/闪光灯 |
| 自绘 Canvas 渲染器 | 整数像素对齐 + 行合并，保证模块边缘锐利、任何尺寸都能扫 |
| MediaStore | 导出 PNG 到相册，零存储权限 |
| PickVisualMedia | 相册选图识别，零存储权限 |

关键实现点：

- `QrEncoder` 以 `MARGIN 0` 生成裸矩阵，静默区（quiet zone，4 模块）由渲染层绘制，避免 ZXing 直接放大导致白边比例失控。
- 全屏展示时通过 `WindowManager.LayoutParams.BRIGHTNESS_OVERRIDE_FULL` 覆盖系统亮度，并用 `FLAG_KEEP_SCREEN_ON` 防止息屏，退出时在 `DisposableEffect.onDispose` 中还原。
- 二维码渲染使用「每行连续黑块合并成矩形」的方式绘制，减少 draw 调用，同时保持模块对齐整数像素。

## 扫码为什么扫得动

只把 `MultiFormatReader` 套在相机帧上，实际用起来会很难扫：码偏一点、歪十几度、离远一点、焦点没跟上，就一片「识别中」。这里在 ZXing 外面补了一层解码流水线（`core/QrDecoder.kt`）：

1. **传感器方向校正**：按 `ImageInfo.rotationDegrees` 把 Y 平面转正，竖屏/横屏/倒置都一致处理。
2. **超大帧先降采样**：长边压到 1280 再解码，既降耗时（每帧 ~100–150 ms）也避免 ZXing 在几百万像素上找不到码；相册大图另走 ≤1600/原图两档。
3. **多区域策略**：整帧 → 中心方形裁剪 → 中心裁剪放大 2 倍 → 3×3 重叠分块（码在画面角落时靠它捞回来）。
4. **双二值化**：默认 `HybridBinarizer`（应对光照不均/阴影），兜底 `GlobalHistogramBinarizer`（应对整体偏色）。
5. **反色识别**：白码黑底（深色海报、深色 App 截图）用反转亮度源再解一次。
6. **锐化兜底**：轻微失焦/手抖时做一次 3×3 锐化再解。
7. **每帧只做有限兜底**：实时预览每帧只额外尝试 2 种策略（轮换），保证预览流畅；相册静态图则把所有策略和分块全部跑一遍。
8. **缓冲区按 `rowStride` 拷贝**：兼容相机 Y 平面每行 padding，以及「最后一行没有 padding」的缓冲区长度。
9. **相册 EXIF 方向**：倒置照片会再按 180° 旋转解一次。

这些场景都写成了单元测试（倾斜 7°/13°/21°/-11°/-17°、3×3 模糊、低对比度、反色、码在画面角落、带 padding 的缓冲区、倒置照片），而不是只测「干净截图能解」。

## 项目结构

```
app/src/main/java/com/frankey/qrflash/
├── MainActivity.kt          # 入口，处理 ACTION_SEND
├── QrViewModel.kt           # 文本/纠错级别状态与二维码生成
├── core/
│   ├── QrCode.kt            # 二维码数据模型、内容类型识别、ZXing 编码
│   ├── QrDecoder.kt         # 相机帧 / 位图的多策略解码流水线
│   └── QrExport.kt          # 位图渲染与相册导出
└── ui/
    ├── QrScreen.kt          # 编辑态 + 全屏展示态，扫描入口
    ├── QrCanvas.kt          # 二维码 Canvas 渲染
    ├── ScanScreen.kt        # 相机扫描、对焦/变焦/闪光灯、相册识图
    ├── ScreenPower.kt       # 最高亮度 / 常亮 / 沉浸式
    └── Theme.kt             # 深色主题
```

单元测试覆盖：链接与中文往返解码、静默区、纠错级别与矩阵尺寸关系、超长文本异常、内容类型识别；以及解码侧的倾斜、模糊、低对比度、反色、码在画面角落、缓冲区 padding、相册倒置照片等劣化场景。

```bash
./gradlew :app:testDebugUnitTest
```

## 隐私

- 无 `INTERNET` 权限，所有内容都只留在本机，二维码解码全部在设备上完成。
- 相机权限只用于实时取帧识别，画面不保存、不上传。
- 不收集任何数据，不包含统计/广告 SDK。

## License

[MIT](LICENSE) © 2026 Frankey Ling