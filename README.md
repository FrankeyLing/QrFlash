# 二维码闪显 (QrFlash)

[![License: MIT](https://img.shields.io/badge/License-MIT-blue.svg)](LICENSE)
[![Android](https://img.shields.io/badge/Android-10%2B-brightgreen.svg)](https://developer.android.com)
[![Windows](https://img.shields.io/badge/Windows-10%2B-blue.svg)](https://www.microsoft.com/windows)
[![Kotlin](https://img.shields.io/badge/Kotlin-2.0-7F52FF.svg)](https://kotlinlang.org)
[![Rust](https://img.shields.io/badge/Rust-1.93-B7410E.svg)](https://www.rust-lang.org)

双向的二维码工具：把任意文本 / 链接秒变成二维码，也能扫描二维码把内容取回。现在有两个版本：

- **Android**：生成后用最高屏幕亮度 + 全屏纯白展示，方便另一台设备直接扫；也能用相机或相册扫别人的码。
- **Windows 桌面端**：生成二维码可复制图片到剪贴板、保存 PNG；扫码支持**选择电脑摄像头实时扫描**（笔记本前置 / USB 摄像头）、选择文件、从 QQ / 浏览器 / 资源管理器拖入、Ctrl+V（含 Win+V 剪贴板历史图片），并带可关闭的本地历史管理。

两个版本都完全离线，**不联网、不上传**。只有 Android 的相机扫描会申请相机权限。

## Android 功能

- **链接、纯文本、邮箱、电话**都能直接转成二维码，自动识别内容类型并给出标签。
- **实时预览**：边输入边生成，无需点按钮。
- **全屏高亮展示**：屏幕亮度强制拉满、保持常亮、隐藏系统栏，白底黑码铺满整个屏幕；轻点屏幕或按返回键退出，亮度自动还原。
- **纠错级别可调**（L 7% / M 15% / Q 25% / H 30%），内容太长时自动提示并建议降低一档。
- **粘贴 / 示例链接 / 复制 / 清空** 一键操作；「复制」在文本框非空时把当前内容放进剪贴板。
- **保存为 PNG**：导出高分辨率图片到相册 `Pictures/QrFlash/`（Android 10+ 使用 MediaStore，无需存储权限）。
- 支持从其他 App **分享文本** 到本应用（`ACTION_SEND text/plain`）。
- **实时相机扫描**：CameraX + 本地 ZXing 解码，识别到内容后弹出结果卡片，可「用来生成二维码」回填编辑框，或「复制」到剪贴板；按系统返回键或关闭卡片后回到实时扫描。
- **相册识图**：没有相机权限、或想识别截图/照片里的二维码时，从相册挑图识别。
- **点按对焦 + 双指变焦**：点哪里对哪里（同时锁定曝光），双指捏合在相机支持的范围内变焦，远距离的小码也能拉近对焦。
- **手电筒**：暗光环境下一键补光。

## 桌面端功能（Windows）

单文件 `qrflash-desktop.exe`，无需安装、无运行时依赖（静态 CRT）。

### 生成

- 输入即生成，支持链接、纯文本、邮箱、电话与中文；纠错级别四档可调。
- **复制二维码图片**：图片直接进剪贴板，可粘贴到微信、QQ、文档、聊天窗口。
- **保存 PNG**：高分辨率 PNG 写到本机。
- **复制文本**：把当前内容放进剪贴板。
- **全屏展示**：二维码铺满整个屏幕并进入系统全屏，按 Esc 或点击任意处退出。
- **文本框快捷键**：全选后直接 Ctrl+V / Shift+Insert 粘贴并替换，与常规编辑习惯一致。

### 实时摄像头扫描

- 自动枚举电脑上已连接的摄像头（Windows 走 Media Foundation，Linux 走 V4L2），下拉选择即可。
- **开始实时扫码**：预览画面持续刷新，把手机上的二维码对准镜头就能识别；识别成功后自动停止并弹出结果，可「继续实时扫描」或「用来生成二维码」。
- 采集与识别分两条线程：预览始终按摄像头帧率刷新，识别只处理最新一帧（识别忙时旧帧直接丢弃），画面不会因为解码而卡成幻灯片。
- 优先请求 1280×720 MJPEG，失败时自动回退到 YUYV / NV12；MJPEG 用纯 Rust 解码，不依赖系统装额外的解码器。
- 支持倾斜、低光、轻微模糊与反色（白码黑底）的实时画面；摄像头名称会记入历史，下次自动选中。
- 摄像头画面只在内存中处理，**不保存、不上传**。

### 从图片扫描

- **选择图片文件**：PNG / JPEG / WebP / BMP / GIF / TIFF。
- **拖拽**：从 QQ、浏览器、资源管理器把图片拖进窗口即可，拖到窗口任意位置都算。
- **Ctrl+V**：在「扫描 → 图片文件」页读剪贴板里的图片（Win+V 选一条剪贴板历史图片后 Ctrl+V 同样可用）；在「生成」页的文本框里则直接粘贴文本。
- 识别结果可以**复制到剪贴板**、在浏览器打开（链接时）、或一键「用来生成二维码」形成闭环。
- 一张图里有多个码时可在结果间切换。

### 历史记录（默认开启，可关闭）

- 首次启动会弹窗说明：默认记录「生成」与「解析」两个方向，**只存在本机**；可以当场关闭，之后也能在「历史」页随时开关。
- 保存位置：`%APPDATA%\QrFlash\history.json`（设置在同目录 `settings.json`）。
- 支持**多选删除**、清空全部、按内容/来源搜索。
- **导出 7z**：可只导出所选或全部；可选 **AES-256 密码**（7z 原生加密）。
- **导入 7z**：先校验应用标识、格式版本、条目数与 `SHA-256`，全部通过后才合并导入，并按 id / 内容去重，不会覆盖现有历史。

### 解码鲁棒性

只把 QR 解码器套在截图上，遇到倾斜、模糊、反光、小码、透明底图就会失败。桌面端在 rqrr / quircs 外面补了一层预处理：

1. 长边超过 1600 先降采样，避免在几百万像素上白跑。
2. 整图依次尝试：原图 → 反色（白码黑底）→ 对比拉伸（低对比/反光）→ 3×3 锐化（轻微失焦）→ Otsu 全局二值化；每份预处理按需生成，干净截图在第一步就返回。
3. 中心 64% 裁剪、以及裁剪后 2× 放大，应对「码在中间但四周留白太多」。
4. 3×3 重叠分块（块边长约画面 44%），应对码在角落或一张图多个码。
5. rqrr（quirc 的 Rust 移植，带透视校正）为主，quircs 兜底，两者阈值化细节不同。
6. 文本按 UTF-8 → UTF-16 BOM → GB18030 顺序回退，国内 GBK 码不乱码。
7. 透明背景的截图先垫白底，避免透明区域被当成黑色导致整码反色。
8. **实时画面单独预算**：每帧先看中心 72% 裁剪和整帧，再轮换两种兜底（反色 / 对比拉伸 / 锐化 / Otsu / 中心 2× / 3×3 分块）；分块按「中心 → 四角 → 四边」轮换，连续几帧内覆盖角落小码。实测 1280×720 摄像头画面首帧命中约 60–90 ms。

这些场景都有单元测试（倾斜、模糊、低对比、反色、角落、JPEG 压缩、透明底图、中文/GBK），而不是只测「干净截图能解」。

## 截图

### Android

| 编辑与预览 | 全屏高亮 |
| --- | --- |
| <img src="docs/screenshot-editor.png" width="300" alt="编辑界面" /> | <img src="docs/screenshot-fullscreen.png" width="300" alt="全屏高亮展示" /> |

| 扫描 | 识别结果 |
| --- | --- |
| <img src="docs/screenshot-scan.png" width="300" alt="相机扫描界面" /> | <img src="docs/screenshot-scan-result.png" width="300" alt="识别结果卡片" /> |

### Windows 桌面端

| 生成 | 扫描 |
| --- | --- |
| <img src="docs/desktop-generate.png" width="480" alt="桌面端生成二维码" /> | <img src="docs/desktop-scan.png" width="480" alt="桌面端扫描二维码" /> |

| 历史记录 | 导出加密 7z |
| --- | --- |
| <img src="docs/desktop-history.png" width="480" alt="桌面端历史记录" /> | <img src="docs/desktop-export.png" width="480" alt="导出 7z" /> |

| 实时摄像头扫码（测试时用虚拟摄像头回放画面） |
| --- |
| <img src="docs/desktop-camera.png" width="720" alt="摄像头实时扫码" /> |

## 下载与安装

从 [Releases](../../releases) 下载最新版本：

- **Android**：`QrFlash-1.2.3.apk`，Android 10 及以上，直接安装。
- **Windows**：`QrFlash-Desktop-1.2.3-windows-x64.zip`，解压后运行 `qrflash-desktop.exe`，Windows 10/11 x64。

### 自行编译 Android

```bash
git clone https://github.com/FrankeyLing/QrFlash.git
cd QrFlash
# 需要 JDK 17 与 Android SDK（platform 35 / build-tools 35.0.0）
echo "sdk.dir=/path/to/Android/Sdk" > local.properties
./gradlew :app:assembleDebug
# 产物：app/build/outputs/apk/debug/app-debug.apk
adb install -r app/build/outputs/apk/debug/app-debug.apk
```

### 自行编译桌面端

```bash
cd desktop
cargo build --release
# 产物：desktop/target/release/qrflash-desktop
cargo test
```

在 Linux 上交叉编译 Windows x64 单文件 exe：

```bash
rustup target add x86_64-pc-windows-gnu
# 需要 mingw-w64（x86_64-w64-mingw32-gcc）
RUSTFLAGS="-C target-feature=+crt-static" \
  cargo build --release --target x86_64-pc-windows-gnu
# 产物：desktop/target/x86_64-pc-windows-gnu/release/qrflash-desktop.exe
```

## 技术栈

| 组件 | 说明 |
| --- | --- |
| Kotlin + Jetpack Compose (Material 3) | Android 原生 UI，无 WebView |
| ZXing core 3.5.3 | 二维码编码 + 解码 |
| CameraX 1.4.2 | 实时预览、图像分析、对焦/变焦/闪光灯 |
| 自绘 Canvas 渲染器 | 整数像素对齐 + 行合并，保证模块边缘锐利 |
| MediaStore / PickVisualMedia | 导出 PNG、相册选图，零存储权限 |
| Rust + egui / eframe | 桌面端原生 UI，单 exe，无 WebView |
| qrcode + rqrr + quircs | 桌面端二维码生成与解码（纯 Rust） |
| nokhwa + jpeg-decoder | 桌面端摄像头采集（Media Foundation / V4L2）与 MJPEG 解码 |
| sevenz-rust2 | 7z 导出与 AES-256 加密、导入 |
| arboard + rfd | 剪贴板图片/文本、原生文件对话框 |

Android 关键实现点：

- `QrEncoder` 以 `MARGIN 0` 生成裸矩阵，静默区（quiet zone，4 模块）由渲染层绘制，避免 ZXing 直接放大导致白边比例失控。
- 全屏展示时通过 `WindowManager.LayoutParams.BRIGHTNESS_OVERRIDE_FULL` 覆盖系统亮度，并用 `FLAG_KEEP_SCREEN_ON` 防止息屏，退出时在 `DisposableEffect.onDispose` 中还原。
- 二维码渲染使用「每行连续黑块合并成矩形」的方式绘制，减少 draw 调用，同时保持模块对齐整数像素。

桌面端关键实现点：

- `qr.rs` 同样手动绘制静区，模块像素按版本自适应，保证保存/粘贴出来的码边缘锐利。
- 历史文件原子写入（先写 `.tmp` 再替换），损坏的 JSON 会自动备份并从空历史开始，不会让应用起不来。
- 导出包内是 `manifest.json` + `entries.json`；manifest 记录条目数和 entries 的 SHA-256，导入时逐项校验后才合并。
- 剪贴板处理兼容三种形态：直接图片、图片文件路径、文本路径；透明图先垫白底。

## Android 扫码为什么扫得动

只把 `MultiFormatReader` 套在相机帧上，实际用起来会很难扫：码偏一点、歪十几度、离远一点、焦点没跟上，就一片「识别中」。Android 端在 ZXing 外面补了一层解码流水线（`core/QrDecoder.kt`）：

1. **传感器方向校正**：按 `ImageInfo.rotationDegrees` 把 Y 平面转正，竖屏/横屏/倒置都一致处理。
2. **超大帧先降采样**：长边压到 1280 再解码，既降耗时（每帧 ~100–150 ms）也避免 ZXing 在几百万像素上找不到码；相册大图另走 ≤1600/原图两档。
3. **多区域策略**：整帧 → 中心方形裁剪 → 中心裁剪放大 2 倍 → 3×3 重叠分块（码在画面角落时靠它捞回来）。
4. **双二值化**：默认 `HybridBinarizer`（应对光照不均/阴影），兜底 `GlobalHistogramBinarizer`（应对整体偏色）。
5. **反色识别**：白码黑底（深色海报、深色 App 截图）用反转亮度源再解一次。
6. **锐化兜底**：轻微失焦/手抖时做一次 3×3 锐化再解。
7. **每帧只做有限兜底**：实时预览每帧只额外尝试 2 种策略（轮换），保证预览流畅；相册静态图则把所有策略和分块全部跑一遍。
8. **缓冲区按 `rowStride` 拷贝**：兼容相机 Y 平面每行 padding，以及「最后一行没有 padding」的缓冲区长度。
9. **相册 EXIF 方向**：倒置照片会再按 180° 旋转解一次。
10. **多段/混合模式的文本还原**：不直接使用 ZXing 的 `Result.text`，而是从数据码字重走一遍 QR 位流，按数字 / 字母数字 / 字节 / Kanji / 汉字模式还原原始字节，再按 UTF-8 → UTF-16 BOM → GB18030 解释。桌面端 `qrcode` crate 会把 UTF-8 字节拆成多段、部分字节对落进 Kanji 段，这类码在 Android 上也不再乱码；仓库内有对应图片的回归测试。

## 项目结构

```
app/src/main/java/com/frankey/qrflash/     # Android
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

desktop/src/                              # Windows 桌面端（Rust）
├── main.rs                  # 窗口与入口
├── app.rs                   # 应用状态、导航、弹窗、拖拽/粘贴
├── views.rs                 # 生成 / 扫描 / 历史三个页面
├── qr.rs                    # 二维码生成与 RGBA 渲染
├── decode.rs                # 多策略图片 / 实时帧解码流水线
├── camera.rs                # 摄像头枚举、采集线程、预览/识别分离
├── storage.rs               # 历史、设置、7z 导出/校验/导入
├── clipboard.rs             # 剪贴板图片/文本/文件
└── theme.rs                 # 配色、字体、窗口图标
```

## 测试

Android（25 个）：

```bash
./gradlew :app:testDebugUnitTest
```

覆盖链接与中文往返解码、静默区、纠错级别、超长文本、内容类型；以及解码侧倾斜、模糊、低对比度、反色、码在画面角落、缓冲区 padding、相册倒置照片等劣化场景。

桌面端（30 个）：

```bash
cd desktop && cargo test
```

覆盖二维码生成/PNG 编码、静态解码（倾斜 7°/13°/21°/-11°/-17°、模糊、低对比、反色、角落小码、JPEG 压缩、透明底图、中文/GBK）、实时帧解码（中心码、倾斜、反色+模糊、角落小码、空白帧预算）、历史记录去重与开关、7z 明文/加密往返、密码错误、篡改校验、合并去重。

## 隐私

- **没有任何网络权限 / 网络请求**，所有内容只留在本机，二维码生成与解码全部在设备上完成。
- Android 相机权限只用于实时取帧识别，画面不保存、不上传。
- 桌面端摄像头画面只在内存中用于预览与解码，不保存、不上传，也不写入历史（历史只记识别出的文本）。
- 桌面端历史只写在 `%APPDATA%\QrFlash\`；导出的 7z 由用户自己选择保存位置。
- 不收集任何数据，不包含统计/广告 SDK。

## License

[MIT](LICENSE) © 2026 Frankey Ling
