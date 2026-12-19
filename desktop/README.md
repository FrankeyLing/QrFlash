# 二维码闪显 · 桌面版 (QrFlash Desktop)

Windows 端配套客户端，单文件、无需安装、完全离线。

## 功能

- **生成**：输入文本/链接 → 实时预览二维码；一键复制二维码图片到剪贴板、保存 PNG、复制文本；纠错级别 L/M/Q/H 可调；支持「全屏展示」，Esc 或点击任意处退出。文本框支持全选后 Ctrl+V / Shift+Insert 粘贴替换。
- **摄像头扫描**：枚举电脑上已连接的摄像头（笔记本前置 / USB 摄像头），选择后开始实时扫码；支持倾斜、低光、轻微模糊和反色画面。识别成功自动停止，可继续扫描或回填生成页。
- **图片扫描**：选择图片文件，或从 QQ / 浏览器 / 资源管理器拖入图片，或 Ctrl+V 读取剪贴板图片（Win+V 剪贴板历史图片同样可用）。识别结果可复制、打开链接、或直接回填到生成页。
- **历史**：默认记录生成与解析两个方向；首次启动可关闭。保存在 `%APPDATA%\QrFlash\`，支持搜索、多选删除、清空、导出 7z（可选 AES-256 密码）、导入前校验并合并去重。

摄像头画面只在内存中处理，不保存、不上传；图片支持 PNG / JPEG / WebP / BMP / GIF / TIFF。二维码生成与解码全部在本机完成，**不联网、不上传**。

## 使用

直接运行 `qrflash-desktop.exe`。Windows 10/11 x64。

- 「扫描 → 实时摄像头」：选择摄像头 → 开始实时扫码，把手机二维码对准镜头即可。
- `Ctrl+V`：在「扫描 → 图片文件」页读取剪贴板图片；在「生成」页文本框里直接粘贴文本。
- 拖拽：把图片拖到窗口任意位置即可开始识别。

## 历史与 7z

- `%APPDATA%\QrFlash\history.json`：历史记录（JSON，原子写入）。
- `%APPDATA%\QrFlash\settings.json`：历史开关、首次启动状态、上次纠错级别。
- 导出 7z 包内包含 `manifest.json` 与 `entries.json`，manifest 记录条目数与 SHA-256；导入时校验通过才会合并。

## 从源码构建

```bash
cargo build --release
cargo test
```

摄像头后端：Windows 使用 Media Foundation，Linux 使用 V4L2；MJPEG 由纯 Rust 的 jpeg-decoder 解码，无需系统安装额外解码器。

在 Linux 上交叉编译 Windows 单文件 exe（需要 mingw-w64）：

```bash
rustup target add x86_64-pc-windows-gnu
RUSTFLAGS="-C target-feature=+crt-static" \
  cargo build --release --target x86_64-pc-windows-gnu
# 产物：target/x86_64-pc-windows-gnu/release/qrflash-desktop.exe
```

## 许可证

MIT © 2026 Frankey Ling
