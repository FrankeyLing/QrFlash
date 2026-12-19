//! 应用状态与主框架：顶部导航、生成/扫描/历史三页、弹窗与全局拖拽/粘贴。

use std::collections::HashSet;
use std::path::PathBuf;
use std::sync::mpsc::{self, Receiver, TryRecvError};
use std::time::{Duration, Instant};

use eframe::egui;
use egui::{Color32, RichText};

use crate::camera::{self, CameraEvent, CameraSession};
use crate::clipboard::{self, PasteContent};
use crate::decode::{self, DecodeResult};
use crate::qr::{self, Ec, QrRender};
use crate::storage::{Direction, Entry, Store};
use crate::theme;
use crate::views;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum Tab {
    Generate,
    Scan,
    History,
}

pub(crate) enum DecodeInput {
    Bytes(Vec<u8>),
    Rgba {
        bytes: Vec<u8>,
        width: u32,
        height: u32,
    },
}

pub(crate) struct DecodeMsg {
    pub outcome: Result<Vec<DecodeResult>, String>,
    pub preview: Option<(Vec<u8>, u32, u32)>,
    pub source: String,
    pub elapsed_ms: u128,
}

#[derive(Default)]
pub(crate) struct ScanState {
    pub busy: bool,
    pub started: Option<Instant>,
    pub rx: Option<Receiver<DecodeMsg>>,
    pub results: Vec<DecodeResult>,
    pub shown: usize,
    pub error: Option<String>,
    pub source: String,
    pub preview: Option<egui::TextureHandle>,
    pub preview_name: Option<String>,
    pub elapsed_ms: u128,
    pub recorded: bool,
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(crate) enum ScanMode {
    Camera,
    Image,
}

pub(crate) struct CameraState {
    pub entries: Vec<camera::CameraEntry>,
    pub list_error: Option<String>,
    pub enumerated: bool,
    pub selected: usize,
    pub session: Option<CameraSession>,
    pub running: bool,
    pub preview: Option<egui::TextureHandle>,
    pub preview_size: (u32, u32),
    pub info: Option<String>,
    pub error: Option<String>,
    pub frames: u64,
    pub fps: f32,
    fps_window: Instant,
    fps_count: u32,
}

impl Default for CameraState {
    fn default() -> Self {
        Self {
            entries: Vec::new(),
            list_error: None,
            enumerated: false,
            selected: 0,
            session: None,
            running: false,
            preview: None,
            preview_size: (0, 0),
            info: None,
            error: None,
            frames: 0,
            fps: 0.0,
            fps_window: Instant::now(),
            fps_count: 0,
        }
    }
}

pub(crate) struct ExportState {
    pub only_selected: bool,
    pub password: String,
    pub confirm: String,
    pub error: Option<String>,
    pub show_password: bool,
}

pub(crate) struct ImportState {
    pub path: Option<PathBuf>,
    pub password: String,
    pub error: Option<String>,
}

pub(crate) struct Toast {
    pub text: String,
    pub is_error: bool,
    pub until: Instant,
}

pub(crate) struct App {
    pub store: Store,
    pub tab: Tab,
    pub text: String,
    pub ec: Ec,
    pub qr: Option<QrRender>,
    pub qr_error: Option<String>,
    pub qr_texture: Option<egui::TextureHandle>,
    pub last_gen: Option<(String, Ec)>,
    pub scan: ScanState,
    pub scan_mode: ScanMode,
    pub camera: CameraState,
    pub selected: HashSet<String>,
    pub search: String,
    pub export: Option<ExportState>,
    pub import: Option<ImportState>,
    pub confirm_clear: bool,
    pub first_run_choice: bool,
    pub warning: Option<String>,
    pub toast: Option<Toast>,
    /// 生成页的「全屏展示」：隐藏面板，把二维码铺满窗口并进入系统全屏。
    pub fullscreen_qr: bool,
    /// 保持一个剪贴板句柄存活：X11 在没有剪贴板管理器时会随句柄析构而丢内容。
    _clip_keepalive: Option<arboard::Clipboard>,
}

impl App {
    pub fn new(cc: &eframe::CreationContext<'_>) -> Self {
        theme::install(&cc.egui_ctx);
        let store = Store::open();
        let ec = Ec::from_key(&store.settings.ec).unwrap_or(Ec::M);
        let warning = if store.warnings.is_empty() {
            None
        } else {
            Some(store.warnings.join("；"))
        };
        let first_run_choice = store.settings.history_enabled;
        Self {
            store,
            tab: Tab::Generate,
            text: String::new(),
            ec,
            qr: None,
            qr_error: None,
            qr_texture: None,
            last_gen: None,
            scan: ScanState::default(),
            scan_mode: ScanMode::Camera,
            camera: CameraState::default(),
            selected: HashSet::new(),
            search: String::new(),
            export: None,
            import: None,
            confirm_clear: false,
            first_run_choice,
            warning,
            toast: None,
            fullscreen_qr: false,
            _clip_keepalive: arboard::Clipboard::new().ok(),
        }
    }

    pub(crate) fn enter_fullscreen_qr(&mut self, ctx: &egui::Context) {
        if self.qr.is_none() {
            return;
        }
        self.fullscreen_qr = true;
        ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(true));
        ctx.request_repaint();
    }

    pub(crate) fn exit_fullscreen_qr(&mut self, ctx: &egui::Context) {
        if !self.fullscreen_qr {
            return;
        }
        self.fullscreen_qr = false;
        ctx.send_viewport_cmd(egui::ViewportCommand::Fullscreen(false));
        ctx.request_repaint();
    }

    fn show_fullscreen_qr(&mut self, ctx: &egui::Context, ui: &mut egui::Ui) {
        let rect = ui.max_rect();
        let response = ui.allocate_rect(rect, egui::Sense::click());
        let painter = ui.painter();
        painter.rect_filled(rect, 0.0, Color32::WHITE);

        if let Some(tex) = &self.qr_texture {
            let pad = (rect.width().min(rect.height()) * 0.04).max(16.0);
            let side = (rect.width().min(rect.height()) - pad * 2.0).max(64.0);
            let image_rect = egui::Rect::from_center_size(rect.center(), egui::vec2(side, side));
            painter.image(
                tex.id(),
                image_rect,
                egui::Rect::from_min_max(egui::pos2(0.0, 0.0), egui::pos2(1.0, 1.0)),
                Color32::WHITE,
            );
        }
        painter.text(
            egui::pos2(rect.center().x, rect.max.y - 18.0),
            egui::Align2::CENTER_CENTER,
            "点击任意处或按 Esc 退出全屏",
            egui::FontId::proportional(13.0),
            Color32::from_rgb(120, 128, 136),
        );

        let escape = ctx.input(|i| i.key_pressed(egui::Key::Escape));
        if escape || response.clicked() {
            self.exit_fullscreen_qr(ctx);
        }
    }

    pub(crate) fn toast_ok(&mut self, text: impl Into<String>) {
        self.toast = Some(Toast {
            text: text.into(),
            is_error: false,
            until: Instant::now() + Duration::from_secs(3),
        });
    }

    pub(crate) fn toast_err(&mut self, text: impl Into<String>) {
        self.toast = Some(Toast {
            text: text.into(),
            is_error: true,
            until: Instant::now() + Duration::from_secs(6),
        });
    }

    pub(crate) fn enumerate_cameras(&mut self) {
        self.camera.enumerated = true;
        match camera::list_cameras() {
            Ok(entries) => {
                self.camera.list_error = None;
                self.camera.entries = entries;
                let wanted = self.store.settings.camera.clone();
                self.camera.selected = self
                    .camera
                    .entries
                    .iter()
                    .position(|e| e.name == wanted)
                    .unwrap_or(0);
            }
            Err(e) => {
                self.camera.entries.clear();
                self.camera.list_error = Some(e);
            }
        }
    }

    pub(crate) fn refresh_cameras(&mut self) {
        if self.camera.running {
            return;
        }
        self.camera.enumerated = false;
        self.enumerate_cameras();
    }

    pub(crate) fn start_camera(&mut self) {
        let Some(entry) = self.camera.entries.get(self.camera.selected).cloned() else {
            self.toast_err("没有可用摄像头，点「刷新」再试");
            return;
        };
        self.stop_camera();
        self.scan = ScanState::default();
        self.scan_mode = ScanMode::Camera;
        self.camera.session = Some(camera::start(entry.index));
        self.camera.running = true;
        self.camera.error = None;
        self.camera.info = Some("正在打开摄像头…".to_string());
        self.scan.started = Some(Instant::now());
        self.camera.frames = 0;
        self.camera.fps = 0.0;
        self.camera.fps_window = Instant::now();
        self.camera.fps_count = 0;
        self.store.settings.camera = entry.name.clone();
        self.store.save_settings();
    }

    pub(crate) fn stop_camera(&mut self) {
        if let Some(session) = self.camera.session.take() {
            session.stop();
        }
        self.camera.running = false;
    }

    fn poll_camera(&mut self, ctx: &egui::Context) {
        let Some(session) = self.camera.session.take() else {
            return;
        };
        let mut latest_preview: Option<(Vec<u8>, u32, u32)> = None;
        let mut hit: Option<DecodeResult> = None;
        let mut error: Option<String> = None;
        let mut disconnected = false;

        loop {
            match session.rx.try_recv() {
                Ok(CameraEvent::Opened {
                    width,
                    height,
                    fps,
                    format,
                }) => {
                    self.camera.info = Some(format!("{width}×{height} @{fps}fps · {format}"));
                }
                Ok(CameraEvent::Frame {
                    rgb,
                    width,
                    height,
                }) => {
                    latest_preview = Some((rgb, width, height));
                    self.camera.frames += 1;
                    self.camera.fps_count += 1;
                }
                Ok(CameraEvent::Hit(result)) => {
                    hit = Some(result);
                }
                Ok(CameraEvent::Error(e)) => {
                    error = Some(e);
                }
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => {
                    disconnected = true;
                    break;
                }
            }
        }

        if let Some((rgb, width, height)) = latest_preview {
            let image = egui::ColorImage::from_rgb([width as usize, height as usize], &rgb);
            if let Some(tex) = &mut self.camera.preview {
                tex.set(image, egui::TextureOptions::LINEAR);
            } else {
                self.camera.preview = Some(ctx.load_texture(
                    "camera-preview",
                    image,
                    egui::TextureOptions::LINEAR,
                ));
            }
            self.camera.preview_size = (width, height);
        }
        let elapsed = self.camera.fps_window.elapsed();
        if elapsed >= Duration::from_millis(800) && self.camera.fps_count > 0 {
            self.camera.fps = self.camera.fps_count as f32 / elapsed.as_secs_f32();
            self.camera.fps_window = Instant::now();
            self.camera.fps_count = 0;
        }

        let mut keep = true;
        if let Some(hit) = hit {
            let text = hit.text.clone();
            let elapsed_ms = self
                .scan
                .started
                .map(|s| s.elapsed().as_millis())
                .unwrap_or(0);
            let source = self
                .camera
                .entries
                .get(self.camera.selected)
                .map(|e| format!("摄像头 {}", e.name))
                .unwrap_or_else(|| "摄像头".to_string());
            self.scan = ScanState {
                results: vec![hit],
                source: source.clone(),
                recorded: self.store.record(Direction::Decode, &text, &source),
                elapsed_ms,
                ..ScanState::default()
            };
            self.toast_ok("已从摄像头识别到二维码");
            keep = false;
        } else if let Some(e) = error {
            self.camera.error = Some(e);
            keep = false;
        } else if disconnected && self.camera.running {
            self.camera.error = Some("摄像头连接已断开".to_string());
            keep = false;
        }

        if keep {
            self.camera.session = Some(session);
        } else {
            self.camera.running = false;
            // session 在这里 drop，stop 标志置位，采集/识别线程退出并释放摄像头。
        }
        if self.camera.running {
            ctx.request_repaint_after(Duration::from_millis(20));
        }
    }

    pub(crate) fn generate_now(&mut self, ctx: &egui::Context) {
        let key = (self.text.clone(), self.ec);
        if self.last_gen.as_ref() == Some(&key) {
            return;
        }
        self.last_gen = Some(key);
        if self.text.is_empty() {
            self.qr = None;
            self.qr_texture = None;
            self.qr_error = None;
            return;
        }
        match qr::render(&self.text, self.ec) {
            Ok(render) => {
                let image = egui::ColorImage::from_rgba_unmultiplied(
                    [render.width as usize, render.height as usize],
                    &render.rgba,
                );
                let options = egui::TextureOptions::NEAREST;
                if let Some(tex) = &mut self.qr_texture {
                    tex.set(image, options);
                } else {
                    self.qr_texture =
                        Some(ctx.load_texture("qr-preview", image, options));
                }
                self.qr = Some(render);
                self.qr_error = None;
            }
            Err(e) => {
                self.qr = None;
                self.qr_texture = None;
                self.qr_error = Some(e);
            }
        }
    }

    pub(crate) fn copy_qr_image(&mut self) {
        let Some(render) = &self.qr else { return };
        match clipboard::set_image(render.rgba.clone(), render.width, render.height) {
            Ok(()) => {
                let text = render.text.clone();
                let recorded = self.store.record(Direction::Generate, &text, "复制二维码图片");
                self.toast_ok(if recorded {
                    "二维码图片已复制到剪贴板，可直接粘贴"
                } else {
                    "二维码图片已复制到剪贴板"
                });
            }
            Err(e) => self.toast_err(e),
        }
    }

    pub(crate) fn copy_text(&mut self, text: &str, source: &str) {
        match clipboard::set_text(text) {
            Ok(()) => {
                self.store.record(Direction::Generate, text, source);
                self.toast_ok("文本已复制到剪贴板");
            }
            Err(e) => self.toast_err(e),
        }
    }

    pub(crate) fn save_qr_png(&mut self) {
        let Some(render) = &self.qr else { return };
        let name = format!(
            "QrFlash-{}.png",
            chrono::Local::now().format("%Y%m%d-%H%M%S")
        );
        let Some(path) = rfd::FileDialog::new()
            .add_filter("PNG 图片", &["png"])
            .set_file_name(name)
            .save_file()
        else {
            return;
        };
        match render.png_bytes().and_then(|bytes| {
            std::fs::write(&path, bytes)
                .map_err(|e| format!("写入文件失败：{e}"))
        }) {
            Ok(()) => {
                let text = render.text.clone();
                self.store.record(Direction::Generate, &text, "保存 PNG");
                self.toast_ok(format!("已保存：{}", path.display()));
            }
            Err(e) => self.toast_err(e),
        }
    }

    pub(crate) fn paste_into_generate(&mut self) {
        match clipboard::read_text() {
            Some(text) => {
                self.text = text;
                self.toast_ok("已从剪贴板粘贴");
            }
            None => self.toast_err("剪贴板里没有文本"),
        }
    }

    pub(crate) fn start_decode(
        &mut self,
        ctx: &egui::Context,
        input: DecodeInput,
        source: String,
        name: Option<String>,
    ) {
        self.stop_camera();
        let (tx, rx) = mpsc::channel();
        let ctx = ctx.clone();
        let source_for_thread = source.clone();
        self.scan = ScanState {
            busy: true,
            started: Some(Instant::now()),
            rx: Some(rx),
            source: source.clone(),
            preview_name: name,
            ..ScanState::default()
        };
        std::thread::spawn(move || {
            let started = Instant::now();
            let preview = make_preview(&input);
            let outcome = match input {
                DecodeInput::Bytes(bytes) => decode::decode_bytes(&bytes),
                DecodeInput::Rgba {
                    bytes,
                    width,
                    height,
                } => decode::decode_rgba(bytes, width, height),
            };
            let _ = tx.send(DecodeMsg {
                outcome,
                preview,
                source: source_for_thread,
                elapsed_ms: started.elapsed().as_millis(),
            });
            ctx.request_repaint();
        });
    }

    pub(crate) fn decode_file(&mut self, ctx: &egui::Context, path: PathBuf, source_prefix: &str) {
        self.stop_camera();
        self.scan_mode = ScanMode::Image;
        let name = path
            .file_name()
            .map(|n| n.to_string_lossy().to_string())
            .unwrap_or_else(|| path.display().to_string());
        match std::fs::read(&path) {
            Ok(bytes) if bytes.len() > 64 * 1024 * 1024 => {
                self.scan.busy = false;
                self.scan.error = Some("图片超过 64 MB，太大了".to_string());
            }
            Ok(bytes) => {
                self.start_decode(
                    ctx,
                    DecodeInput::Bytes(bytes),
                    format!("{source_prefix} {name}"),
                    Some(name),
                );
            }
            Err(e) => {
                self.scan.busy = false;
                self.scan.error = Some(format!("读取文件失败：{e}"));
            }
        }
    }

    fn poll_decode(&mut self, ctx: &egui::Context) {
        let Some(rx) = &self.scan.rx else { return };
        match rx.try_recv() {
            Ok(msg) => {
                self.scan.rx = None;
                self.scan.busy = false;
                self.scan.elapsed_ms = msg.elapsed_ms;
                if let Some((rgba, w, h)) = msg.preview {
                    let image =
                        egui::ColorImage::from_rgba_unmultiplied([w as usize, h as usize], &rgba);
                    self.scan.preview = Some(ctx.load_texture(
                        "scan-preview",
                        image,
                        egui::TextureOptions::LINEAR,
                    ));
                }
                match msg.outcome {
                    Ok(results) if !results.is_empty() => {
                        let first = results[0].text.clone();
                        self.scan.recorded =
                            self.store.record(Direction::Decode, &first, &msg.source);
                        self.scan.results = results;
                        self.scan.shown = 0;
                        self.scan.error = None;
                    }
                    Ok(_) => {
                        self.scan.error = Some(
                            "没有识别到二维码。可以换一张更清晰、码更大的图，或裁掉无关区域再试。"
                                .to_string(),
                        );
                    }
                    Err(e) => self.scan.error = Some(e),
                }
            }
            Err(mpsc::TryRecvError::Empty) => {
                ctx.request_repaint_after(Duration::from_millis(80));
            }
            Err(mpsc::TryRecvError::Disconnected) => {
                self.scan.rx = None;
                self.scan.busy = false;
                self.scan.error = Some("解码线程意外退出".to_string());
            }
        }
    }

    pub(crate) fn paste_from_clipboard(&mut self, ctx: &egui::Context) {
        match clipboard::read_paste() {
            Ok(PasteContent::Image {
                rgba,
                width,
                height,
            }) => {
                self.tab = Tab::Scan;
                self.scan_mode = ScanMode::Image;
                self.start_decode(
                    ctx,
                    DecodeInput::Rgba {
                        bytes: rgba,
                        width,
                        height,
                    },
                    "剪贴板".to_string(),
                    Some("剪贴板图片".to_string()),
                );
            }
            Ok(PasteContent::ImageFile(path)) => {
                self.tab = Tab::Scan;
                self.scan_mode = ScanMode::Image;
                self.decode_file(ctx, path, "剪贴板文件");
            }
            Ok(PasteContent::Text(text)) => {
                let path = PathBuf::from(&text);
                if path.is_file() && clipboard::is_image_path(&path) {
                    self.tab = Tab::Scan;
                    self.scan_mode = ScanMode::Image;
                    self.decode_file(ctx, path, "剪贴板文件");
                } else {
                    self.tab = Tab::Scan;
                    self.scan.busy = false;
                    self.scan.error = Some(
                        "剪贴板里没有图片。先复制一张图片，或按 Win+V 选一条图片历史再 Ctrl+V。"
                            .to_string(),
                    );
                }
            }
            Ok(PasteContent::Empty) => {
                self.tab = Tab::Scan;
                self.scan.busy = false;
                self.scan.error = Some("剪贴板是空的".to_string());
            }
            Err(e) => self.toast_err(e),
        }
    }

    fn handle_dropped_files(&mut self, ctx: &egui::Context) {
        let files = ctx.input(|i| i.raw.dropped_files.clone());
        if files.is_empty() {
            return;
        }
        self.tab = Tab::Scan;
        self.scan_mode = ScanMode::Image;
        for file in files {
            let path = file.path().to_path_buf();
            if path.is_dir() {
                continue;
            }
            let name = path
                .file_name()
                .map(|n| n.to_string_lossy().to_string())
                .unwrap_or_else(|| "拖入的图片".to_string());
            match file.bytes() {
                Ok(bytes) if bytes.is_empty() => continue,
                Ok(bytes) => {
                    self.start_decode(
                        ctx,
                        DecodeInput::Bytes(bytes),
                        format!("拖拽 {name}"),
                        Some(name),
                    );
                    return;
                }
                Err(e) => {
                    self.scan.busy = false;
                    self.scan.error = Some(format!("读取拖入的图片失败：{e}"));
                    return;
                }
            }
        }
        self.scan.busy = false;
        self.scan.error = Some("拖进来的不是可读取的图片文件".to_string());
    }

    fn handle_shortcuts(&mut self, ctx: &egui::Context) {
        if ctx.egui_wants_keyboard_input() {
            return;
        }
        let paste = ctx.input(|i| i.modifiers.command && i.key_pressed(egui::Key::V));
        if paste && self.tab == Tab::Scan {
            self.paste_from_clipboard(ctx);
        }
    }

    fn do_export(&mut self) -> bool {
        let Some(state) = &self.export else { return false };
        let entries: Vec<Entry> = if state.only_selected {
            self.store
                .entries
                .iter()
                .filter(|e| self.selected.contains(&e.id))
                .cloned()
                .collect()
        } else {
            self.store.entries.clone()
        };
        if entries.is_empty() {
            if let Some(s) = &mut self.export {
                s.error = Some("没有可导出的条目".to_string());
            }
            return false;
        }
        if !state.password.is_empty() && state.password != state.confirm {
            if let Some(s) = &mut self.export {
                s.error = Some("两次输入的密码不一致".to_string());
            }
            return false;
        }
        let password = state.password.clone();
        let bytes = match self.store.export_7z(&entries, &password) {
            Ok(b) => b,
            Err(e) => {
                if let Some(s) = &mut self.export {
                    s.error = Some(e);
                }
                return false;
            }
        };
        let default_name = format!(
            "QrFlash-history-{}{}.7z",
            chrono::Local::now().format("%Y%m%d-%H%M%S"),
            if password.is_empty() { "" } else { "-encrypted" }
        );
        let Some(path) = rfd::FileDialog::new()
            .add_filter("7z 压缩包", &["7z"])
            .set_file_name(default_name)
            .save_file()
        else {
            return false;
        };
        match std::fs::write(&path, bytes) {
            Ok(()) => {
                self.export = None;
                self.toast_ok(format!(
                    "已导出 {} 条历史到 {}",
                    entries.len(),
                    path.display()
                ));
                true
            }
            Err(e) => {
                if let Some(s) = &mut self.export {
                    s.error = Some(format!("写入文件失败：{e}"));
                }
                false
            }
        }
    }

    fn do_import(&mut self) {
        let Some(state) = &self.import else { return };
        let Some(path) = &state.path else {
            if let Some(s) = &mut self.import {
                s.error = Some("先选择一个 .7z 历史包".to_string());
            }
            return;
        };
        let password = state.password.clone();
        let bytes = match std::fs::read(path) {
            Ok(b) => b,
            Err(e) => {
                if let Some(s) = &mut self.import {
                    s.error = Some(format!("读取文件失败：{e}"));
                }
                return;
            }
        };
        match Store::import_7z(&bytes, &password) {
            Ok(entries) => {
                let (added, dup) = self.store.merge_import(entries);
                self.import = None;
                self.toast_ok(format!("导入完成：新增 {added} 条，跳过 {dup} 条重复"));
            }
            Err(e) => {
                if let Some(s) = &mut self.import {
                    s.error = Some(e);
                }
            }
        }
    }

    pub(crate) fn use_text_for_generate(&mut self, text: String) {
        self.text = text;
        self.tab = Tab::Generate;
        self.last_gen = None;
    }

    /// 复制文本但不写入历史（用于扫描结果 / 历史记录本身）。
    pub(crate) fn copy_plain(&mut self, text: &str, ok_message: &str) {
        match clipboard::set_text(text) {
            Ok(()) => self.toast_ok(ok_message),
            Err(e) => self.toast_err(e),
        }
    }

    fn show_top_bar(&mut self, ui: &mut egui::Ui) {
        egui::Panel::top("top")
            .resizable(false)
            .show_separator_line(false)
            .frame(
                egui::Frame::NONE
                    .fill(theme::PANEL)
                    .inner_margin(egui::Margin::symmetric(20, 12))
                    .stroke(egui::Stroke::new(1.0, theme::BORDER)),
            )
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new("二维码闪显")
                            .size(22.0)
                            .strong()
                            .color(theme::TEXT),
                    );
                    ui.label(
                        RichText::new("桌面版")
                            .size(12.0)
                            .color(theme::ACCENT),
                    );
                    ui.add_space(22.0);
                    for (tab, label) in [
                        (Tab::Generate, "生成"),
                        (Tab::Scan, "扫描"),
                        (Tab::History, "历史"),
                    ] {
                        let selected = self.tab == tab;
                        let text = RichText::new(label)
                            .size(14.5)
                            .color(if selected { Color32::WHITE } else { theme::MUTED });
                        let button = egui::Button::new(text)
                            .fill(if selected { theme::ACCENT_DARK } else { Color32::TRANSPARENT })
                            .stroke(if selected {
                                egui::Stroke::new(1.0, theme::ACCENT)
                            } else {
                                egui::Stroke::NONE
                            })
                            .min_size(egui::vec2(78.0, 34.0));
                        if ui.add(button).clicked() {
                            self.tab = tab;
                        }
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let enabled = self.store.settings.history_enabled;
                        ui.label(
                            RichText::new(if enabled {
                                "历史记录：开启"
                            } else {
                                "历史记录：关闭"
                            })
                            .size(12.0)
                            .color(if enabled { theme::GREEN } else { theme::FAINT }),
                        );
                        ui.label(
                            RichText::new("本地离线 · 不联网")
                                .size(12.0)
                                .color(theme::FAINT),
                        );
                    });
                });
            });
    }

    fn show_status_bar(&mut self, ui: &mut egui::Ui) {
        egui::Panel::bottom("status")
            .resizable(false)
            .show_separator_line(false)
            .frame(
                egui::Frame::NONE
                    .fill(theme::PANEL)
                    .inner_margin(egui::Margin::symmetric(20, 7))
                    .stroke(egui::Stroke::new(1.0, theme::BORDER)),
            )
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(format!(
                            "历史保存在 {}",
                            self.store.dir.display()
                        ))
                        .size(11.0)
                        .color(theme::FAINT),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        ui.label(
                            RichText::new(format!("v{} · 二维码全部在本机生成与解析", env!("CARGO_PKG_VERSION")))
                                .size(11.0)
                                .color(theme::FAINT),
                        );
                    });
                });
            });
    }

    fn show_warning(&mut self, ui: &mut egui::Ui) {
        let Some(warning) = self.warning.clone() else { return };
        egui::Panel::top("warning")
            .resizable(false)
            .show_separator_line(false)
            .frame(
                egui::Frame::NONE
                    .fill(theme::ERROR_DARK)
                    .inner_margin(egui::Margin::symmetric(20, 9))
                    .stroke(egui::Stroke::new(1.0, theme::ERROR)),
            )
            .show(ui, |ui| {
                ui.horizontal(|ui| {
                    ui.label(
                        RichText::new(format!("注意：{warning}"))
                            .size(13.0)
                            .color(theme::ERROR),
                    );
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui.small_button("知道了").clicked() {
                            self.warning = None;
                        }
                    });
                });
            });
    }

    fn show_first_run(&mut self, ctx: &egui::Context) {
        if self.store.settings.first_run_done {
            return;
        }
        let mut done = false;
        let mut choose: Option<bool> = None;
        egui::Modal::new(egui::Id::unique("first-run")).show(ctx, |ui| {
            ui.set_width(470.0);
            ui.heading("欢迎使用二维码闪显 · 桌面版");
            ui.add_space(6.0);
            ui.label(
                RichText::new("生成与扫描全部在本机完成，不联网、不上传任何内容。")
                    .color(theme::MUTED),
            );
            ui.add_space(12.0);
            egui::Frame::NONE
                .fill(theme::SURFACE)
                .corner_radius(10)
                .inner_margin(egui::Margin::same(14))
                .show(ui, |ui| {
                    ui.checkbox(&mut self.first_run_choice, "记录生成与扫描的历史");
                    ui.add_space(4.0);
                    ui.label(
                        RichText::new(
                            "默认开启。记录只保存在本机（%APPDATA%\\QrFlash），\n\
                             可以在「历史」页随时关闭、多选删除、清空或导出 7z。",
                        )
                        .size(12.5)
                        .color(theme::MUTED),
                    );
                });
            ui.add_space(10.0);
            ui.label(
                RichText::new(format!("保存位置：{}", self.store.dir.display()))
                    .size(11.5)
                    .color(theme::FAINT),
            );
            ui.add_space(14.0);
            ui.horizontal(|ui| {
                if ui.button("暂不记录").clicked() {
                    choose = Some(false);
                    done = true;
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui
                        .add(
                            egui::Button::new(
                                RichText::new("开始使用").color(Color32::from_rgb(4, 20, 30)),
                            )
                            .fill(theme::ACCENT),
                        )
                        .clicked()
                    {
                        choose = Some(self.first_run_choice);
                        done = true;
                    }
                });
            });
        });
        if done {
            let choice = choose.unwrap_or(self.first_run_choice);
            self.store.finish_first_run(choice);
            self.toast_ok(if choice {
                "已开启历史记录，可随时在「历史」页关闭"
            } else {
                "本次不记录历史，可随时在「历史」页开启"
            });
        }
    }

    fn show_export_dialog(&mut self, ctx: &egui::Context) {
        if self.export.is_none() {
            return;
        }
        let selected_count = self
            .store
            .entries
            .iter()
            .filter(|e| self.selected.contains(&e.id))
            .count();
        let total = self.store.entries.len();
        let mut close = false;
        let mut do_export = false;
        if let Some(state) = &mut self.export {
            egui::Modal::new(egui::Id::unique("export")).show(ctx, |ui| {
                ui.set_width(500.0);
                ui.heading("导出历史为 7z");
                ui.add_space(6.0);
                ui.label(
                    RichText::new("导出的是 history 数据（文本、方向、来源、时间），不含图片。")
                        .size(12.5)
                        .color(theme::MUTED),
                );
                ui.add_space(10.0);
                let all_label = format!("全部 {total} 条");
                let sel_label = format!("仅所选 {selected_count} 条");
                ui.horizontal(|ui| {
                    ui.radio_value(&mut state.only_selected, false, all_label);
                    ui.add_enabled_ui(selected_count > 0, |ui| {
                        ui.radio_value(&mut state.only_selected, true, sel_label);
                    });
                });
                ui.add_space(8.0);
                ui.label(RichText::new("压缩包密码（可选）").size(13.0));
                ui.add(
                    egui::TextEdit::singleline(&mut state.password)
                        .password(!state.show_password)
                        .hint_text("留空则不加密")
                        .desired_width(f32::INFINITY),
                );
                if !state.password.is_empty() {
                    ui.add(
                        egui::TextEdit::singleline(&mut state.confirm)
                            .password(!state.show_password)
                            .hint_text("再输入一次密码")
                            .desired_width(f32::INFINITY),
                    );
                    ui.checkbox(&mut state.show_password, "显示密码");
                    ui.label(
                        RichText::new("使用 7z AES-256 加密；忘记密码将无法恢复。")
                            .size(11.5)
                            .color(theme::WARN),
                    );
                }
                if let Some(err) = &state.error {
                    ui.add_space(6.0);
                    ui.label(RichText::new(err).size(12.5).color(theme::ERROR));
                }
                ui.add_space(14.0);
                ui.horizontal(|ui| {
                    if ui.button("取消").clicked() {
                        close = true;
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        let label = if state.password.is_empty() {
                            "导出 7z"
                        } else {
                            "加密并导出"
                        };
                        if ui
                            .add(
                                egui::Button::new(
                                    RichText::new(label).color(Color32::from_rgb(4, 20, 30)),
                                )
                                .fill(theme::ACCENT),
                            )
                            .clicked()
                        {
                            do_export = true;
                        }
                    });
                });
            });
        }
        if close {
            self.export = None;
        } else if do_export {
            self.do_export();
        }
    }

    fn show_import_dialog(&mut self, ctx: &egui::Context) {
        if self.import.is_none() {
            return;
        }
        let mut close = false;
        let mut pick = false;
        let mut import = false;
        if let Some(state) = &mut self.import {
            egui::Modal::new(egui::Id::unique("import")).show(ctx, |ui| {
                ui.set_width(520.0);
                ui.heading("导入 7z 历史包");
                ui.add_space(6.0);
                ui.label(
                    RichText::new(
                        "导入是合并：按 id 与内容去重，不会覆盖现有历史。\n\
                         文件会先校验清单、条目数与 SHA-256，校验失败整包拒收。",
                    )
                    .size(12.5)
                    .color(theme::MUTED),
                );
                ui.add_space(10.0);
                ui.horizontal(|ui| {
                    if ui.button("选择 .7z 文件").clicked() {
                        pick = true;
                    }
                    ui.label(
                        RichText::new(
                            state
                                .path
                                .as_ref()
                                .map(|p| {
                                    p.file_name()
                                        .map(|n| n.to_string_lossy().to_string())
                                        .unwrap_or_else(|| p.display().to_string())
                                })
                                .unwrap_or_else(|| "尚未选择".to_string()),
                        )
                        .size(12.5)
                        .color(if state.path.is_some() { theme::TEXT } else { theme::FAINT }),
                    );
                });
                ui.add_space(8.0);
                ui.label(RichText::new("密码（如果导出时设置过）").size(13.0));
                ui.add(
                    egui::TextEdit::singleline(&mut state.password)
                        .password(true)
                        .hint_text("没有密码留空")
                        .desired_width(f32::INFINITY),
                );
                if let Some(err) = &state.error {
                    ui.add_space(6.0);
                    ui.label(RichText::new(err).size(12.5).color(theme::ERROR));
                }
                ui.add_space(14.0);
                ui.horizontal(|ui| {
                    if ui.button("取消").clicked() {
                        close = true;
                    }
                    ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                        if ui
                            .add(
                                egui::Button::new(
                                    RichText::new("校验并导入")
                                        .color(Color32::from_rgb(4, 20, 30)),
                                )
                                .fill(theme::ACCENT),
                            )
                            .clicked()
                        {
                            import = true;
                        }
                    });
                });
            });
        }
        if pick {
            if let Some(path) = rfd::FileDialog::new()
                .add_filter("7z 历史包", &["7z"])
                .pick_file()
                && let Some(state) = &mut self.import
            {
                state.path = Some(path);
                state.error = None;
            }
        } else if close {
            self.import = None;
        } else if import {
            self.do_import();
        }
    }

    fn show_clear_confirm(&mut self, ctx: &egui::Context) {
        if !self.confirm_clear {
            return;
        }
        let count = self.store.entries.len();
        let mut close = false;
        let mut clear = false;
        egui::Modal::new(egui::Id::unique("clear")).show(ctx, |ui| {
            ui.set_width(430.0);
            ui.heading("清空全部历史？");
            ui.add_space(8.0);
            ui.label(
                RichText::new(format!(
                    "将删除 {count} 条记录，此操作不可撤销。建议先导出 7z 备份。"
                ))
                .color(theme::MUTED),
            );
            ui.add_space(16.0);
            ui.horizontal(|ui| {
                if ui.button("取消").clicked() {
                    close = true;
                }
                ui.with_layout(egui::Layout::right_to_left(egui::Align::Center), |ui| {
                    if ui
                        .add(egui::Button::new(
                            RichText::new("清空全部").color(Color32::WHITE),
                        ).fill(Color32::from_rgb(0x8C, 0x2F, 0x2A)))
                        .clicked()
                    {
                        clear = true;
                    }
                });
            });
        });
        if close {
            self.confirm_clear = false;
        } else if clear {
            let n = self.store.clear();
            self.selected.clear();
            self.confirm_clear = false;
            self.toast_ok(format!("已清空 {n} 条历史记录"));
        }
    }

    fn show_toast(&mut self, ctx: &egui::Context) {
        let Some(toast) = &self.toast else { return };
        if Instant::now() >= toast.until {
            self.toast = None;
            return;
        }
        let color = if toast.is_error { theme::ERROR } else { theme::TEXT };
        egui::Area::new(egui::Id::unique("toast"))
            .anchor(egui::Align2::CENTER_BOTTOM, egui::vec2(0.0, -34.0))
            .order(egui::Order::Foreground)
            .show(ctx, |ui| {
                egui::Frame::NONE
                    .fill(if toast.is_error {
                        theme::ERROR_DARK
                    } else {
                        theme::SURFACE_HI
                    })
                    .stroke(egui::Stroke::new(
                        1.0,
                        if toast.is_error { theme::ERROR } else { theme::BORDER },
                    ))
                    .corner_radius(10)
                    .inner_margin(egui::Margin::symmetric(16, 10))
                    .show(ui, |ui| {
                        ui.label(RichText::new(&toast.text).size(13.0).color(color));
                    });
            });
        ctx.request_repaint_after(Duration::from_millis(100));
    }
}

impl eframe::App for App {
    fn ui(&mut self, ui: &mut egui::Ui, _frame: &mut eframe::Frame) {
        let ctx = ui.ctx().clone();
        self.poll_decode(&ctx);
        self.poll_camera(&ctx);
        if self.tab == Tab::Scan && !self.camera.enumerated {
            self.enumerate_cameras();
        }
        if self.tab != Tab::Scan {
            self.stop_camera();
        }
        if self.fullscreen_qr && self.qr.is_none() {
            self.exit_fullscreen_qr(&ctx);
        }
        if self.fullscreen_qr {
            self.show_fullscreen_qr(&ctx, ui);
            return;
        }
        self.handle_dropped_files(&ctx);
        self.handle_shortcuts(&ctx);
        self.generate_now(&ctx);

        self.show_top_bar(ui);
        self.show_warning(ui);
        self.show_status_bar(ui);

        egui::CentralPanel::default_margins()
            .frame(
                egui::Frame::NONE
                    .fill(theme::BG)
                    .inner_margin(egui::Margin::symmetric(24, 18)),
            )
            .show(ui, |ui| match self.tab {
                Tab::Generate => views::generate(self, ui),
                Tab::Scan => views::scan(self, ui),
                Tab::History => views::history(self, ui),
            });

        self.show_first_run(&ctx);
        self.show_export_dialog(&ctx);
        self.show_import_dialog(&ctx);
        self.show_clear_confirm(&ctx);
        self.show_toast(&ctx);
    }
}

/// 缩略图：长边最多 480 像素，避免把原图整张塞进纹理。
fn make_preview(input: &DecodeInput) -> Option<(Vec<u8>, u32, u32)> {
    let image = match input {
        DecodeInput::Bytes(bytes) => image::load_from_memory(bytes).ok()?,
        DecodeInput::Rgba {
            bytes,
            width,
            height,
        } => image::RgbaImage::from_raw(*width, *height, bytes.clone()).map(image::DynamicImage::ImageRgba8)?,
    };
    let rgba = image.to_rgba8();
    let (w, h) = rgba.dimensions();
    let scale = (480.0 / w.max(h) as f32).min(1.0);
    let (nw, nh) = (
        ((w as f32 * scale).round() as u32).max(1),
        ((h as f32 * scale).round() as u32).max(1),
    );
    let resized = image::imageops::resize(&rgba, nw, nh, image::imageops::FilterType::Triangle);
    Some((resized.into_raw(), nw, nh))
}
