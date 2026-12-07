//! 摄像头枚举与实时取帧。
//!
//! 摄像头在独立线程里打开、抓帧、转灰度、跑实时解码，再通过有界通道把
//! 预览帧和命中结果送回 UI。这样即使某台电脑的摄像头驱动阻塞，界面也不会卡住。

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::mpsc::{self, Receiver, RecvTimeoutError, SyncSender, TrySendError};
use std::time::Duration;
use std::sync::Arc;

use image::{GrayImage, RgbImage};
use nokhwa::utils::{
    ApiBackend, CameraFormat, CameraIndex, FrameFormat, RequestedFormat, RequestedFormatType,
};
use nokhwa::{pixel_format::RgbFormat, Camera};

use crate::decode::{self, DecodeResult};

#[derive(Clone, Debug)]
pub struct CameraEntry {
    pub index: u32,
    pub name: String,
}

/// 枚举系统里已连接的摄像头（Windows 走 Media Foundation，Linux 走 V4L2）。
pub fn list_cameras() -> Result<Vec<CameraEntry>, String> {
    let infos = nokhwa::query(ApiBackend::Auto)
        .map_err(|e| format!("枚举摄像头失败：{e}"))?;
    let mut out = Vec::with_capacity(infos.len());
    for (fallback, info) in infos.into_iter().enumerate() {
        let index = info.index().as_index().unwrap_or(fallback as u32);
        let human = info.human_name();
        let name = if human.trim().is_empty() {
            info.description().to_string()
        } else {
            human
        };
        out.push(CameraEntry { index, name });
    }
    // V4L2 会把同一个摄像头的采集节点和元数据节点各列一次（video0/video1），
    // 同名设备保留 index 最小的那个，避免选中无法取帧的元数据节点。
    out.sort_by_key(|e| e.index);
    let mut seen = std::collections::HashSet::new();
    out.retain(|e| seen.insert(e.name.clone()));
    Ok(out)
}

pub enum CameraEvent {
    Opened {
        width: u32,
        height: u32,
        fps: u32,
        format: String,
    },
    Frame {
        /// 已缩到预览尺寸的 RGB 像素。
        rgb: Vec<u8>,
        width: u32,
        height: u32,
    },
    /// 解码线程命中，附带原始识别结果。
    Hit(DecodeResult),
    Error(String),
}

pub struct CameraSession {
    stop: Arc<AtomicBool>,
    pub rx: Receiver<CameraEvent>,
}

impl CameraSession {
    pub fn stop(&self) {
        self.stop.store(true, Ordering::Relaxed);
    }
}

impl Drop for CameraSession {
    fn drop(&mut self) {
        self.stop();
    }
}

/// 启动摄像头线程。打开失败、取帧失败都会通过 [`CameraEvent::Error`] 报回来。
///
/// 预览和识别分两条线程：采集线程始终以摄像头帧率更新预览，识别线程只处理
/// 「最新」一帧（识别忙时旧帧直接丢弃），避免解码耗时把画面拖成幻灯片。
pub fn start(index: u32) -> CameraSession {
    let (tx, rx) = mpsc::sync_channel(8);
    let (luma_tx, luma_rx) = mpsc::sync_channel::<GrayImage>(1);
    let stop = Arc::new(AtomicBool::new(false));

    let decoder_tx = tx.clone();
    let decoder_stop = Arc::clone(&stop);
    std::thread::spawn(move || {
        let mut tick = 0u64;
        while !decoder_stop.load(Ordering::Relaxed) {
            match luma_rx.recv_timeout(Duration::from_millis(120)) {
                Ok(luma) => {
                    if let Some(hit) = decode::decode_live(&luma, tick).into_iter().next() {
                        decoder_stop.store(true, Ordering::Relaxed);
                        let _ = decoder_tx.send(CameraEvent::Hit(hit));
                        return;
                    }
                    tick += 1;
                }
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => return,
            }
        }
    });

    let capture_stop = Arc::clone(&stop);
    std::thread::spawn(move || run_capture(index, tx, luma_tx, capture_stop));
    CameraSession { stop, rx }
}

fn run_capture(
    index: u32,
    tx: SyncSender<CameraEvent>,
    luma_tx: SyncSender<GrayImage>,
    stop: Arc<AtomicBool>,
) {
    let mut camera = match open_camera(index, &stop) {
        Ok(cam) => cam,
        Err(e) => {
            let _ = tx.send(CameraEvent::Error(e));
            return;
        }
    };

    let format = camera.camera_format();
    let _ = tx.send(CameraEvent::Opened {
        width: format.width(),
        height: format.height(),
        fps: format.frame_rate(),
        format: format_name(format.format()),
    });

    while !stop.load(Ordering::Relaxed) {
        let buffer = match camera.frame() {
            Ok(b) => b,
            Err(e) => {
                let _ = tx.send(CameraEvent::Error(format!("读取摄像头画面失败：{e}")));
                return;
            }
        };
        let rgb = match buffer.source_frame_format() {
            FrameFormat::MJPEG => match decode_mjpeg(buffer.buffer()) {
                Ok(img) => img,
                Err(e) => {
                    let _ = tx.send(CameraEvent::Error(e));
                    return;
                }
            },
            _ => match buffer.decode_image::<RgbFormat>() {
                Ok(img) => img,
                Err(e) => {
                    let _ = tx.send(CameraEvent::Error(format!("摄像头画面解码失败：{e}")));
                    return;
                }
            },
        };
        let (w, h) = (rgb.width(), rgb.height());
        let luma = rgb_to_luma(rgb.as_raw(), w, h);
        // 识别线程忙就丢掉这帧，永远只处理最新画面。
        let _ = luma_tx.try_send(luma);

        let (preview, pw, ph) = downscale_rgb(rgb.as_raw(), w, h, 640);
        match tx.try_send(CameraEvent::Frame {
            rgb: preview,
            width: pw,
            height: ph,
        }) {
            Ok(()) | Err(TrySendError::Full(_)) => {}
            Err(TrySendError::Disconnected(_)) => return,
        }
    }
}

fn open_camera(index: u32, stop: &AtomicBool) -> Result<Camera, String> {
    // 优先高分辨率 MJPEG（多数 USB/笔记本摄像头都支持），再退到 YUYV/NV12。
    let attempts = [
        (1280, 720, FrameFormat::MJPEG, 30),
        (1280, 720, FrameFormat::YUYV, 15),
        (1280, 720, FrameFormat::NV12, 30),
        (640, 480, FrameFormat::MJPEG, 30),
        (640, 480, FrameFormat::YUYV, 30),
    ];
    let mut last = String::from("没有可用的视频格式");
    for (w, h, fmt, fps) in attempts {
        if stop.load(Ordering::Relaxed) {
            return Err("已取消".to_string());
        }
        let formats = [fmt];
        let request = RequestedFormat::with_formats(
            RequestedFormatType::Closest(CameraFormat::new_from(w, h, fmt, fps)),
            &formats,
        );
        match Camera::new(CameraIndex::Index(index), request) {
            Ok(mut camera) => {
                if let Err(e) = camera.open_stream() {
                    last = format!("打开视频流失败：{e}");
                    continue;
                }
                return Ok(camera);
            }
            Err(e) => last = format!("{e}"),
        }
    }
    Err(format!("无法打开摄像头：{last}"))
}

fn format_name(fmt: FrameFormat) -> String {
    match fmt {
        FrameFormat::MJPEG => "MJPEG".to_string(),
        FrameFormat::YUYV => "YUYV".to_string(),
        FrameFormat::NV12 => "NV12".to_string(),
        FrameFormat::GRAY => "GRAY".to_string(),
        FrameFormat::RAWRGB => "RGB".to_string(),
        FrameFormat::RAWBGR => "BGR".to_string(),
    }
}

/// MJPEG 帧用纯 Rust 的 jpeg-decoder 解码，避免引入 C 版 libjpeg
/// （跨平台构建更省事，单文件 exe 也更小）。
fn decode_mjpeg(data: &[u8]) -> Result<RgbImage, String> {
    let mut decoder = jpeg_decoder::Decoder::new(std::io::Cursor::new(data));
    let pixels = decoder
        .decode()
        .map_err(|e| format!("MJPEG 画面解码失败：{e}"))?;
    let info = decoder
        .info()
        .ok_or_else(|| "MJPEG 画面缺少尺寸信息".to_string())?;
    let (w, h) = (info.width as u32, info.height as u32);
    match info.pixel_format {
        jpeg_decoder::PixelFormat::RGB24 => RgbImage::from_raw(w, h, pixels)
            .ok_or_else(|| "MJPEG 画面像素数量不匹配".to_string()),
        jpeg_decoder::PixelFormat::L8 => {
            let mut rgb = RgbImage::new(w, h);
            for (i, px) in rgb.pixels_mut().enumerate() {
                if let Some(v) = pixels.get(i) {
                    *px = image::Rgb([*v, *v, *v]);
                }
            }
            Ok(rgb)
        }
        other => Err(format!("暂不支持的 MJPEG 像素格式：{other:?}")),
    }
}

fn rgb_to_luma(rgb: &[u8], w: u32, h: u32) -> GrayImage {
    let mut out = GrayImage::new(w, h);
    for (i, px) in out.pixels_mut().enumerate() {
        let base = i * 3;
        if base + 2 < rgb.len() {
            let l = (77 * rgb[base] as u32 + 150 * rgb[base + 1] as u32 + 29 * rgb[base + 2] as u32)
                >> 8;
            px.0[0] = l as u8;
        }
    }
    out
}

/// 最近邻缩到长边不超过 max_w，减少每帧上传纹理的数据量。
fn downscale_rgb(rgb: &[u8], w: u32, h: u32, max_w: u32) -> (Vec<u8>, u32, u32) {
    if w <= max_w {
        return (rgb.to_vec(), w, h);
    }
    let nw = max_w;
    let nh = (h as u64 * max_w as u64 / w as u64).max(1) as u32;
    let mut out = vec![0u8; (nw * nh * 3) as usize];
    for y in 0..nh {
        let sy = (y as u64 * h as u64 / nh as u64) as u32;
        for x in 0..nw {
            let sx = (x as u64 * w as u64 / nw as u64) as u32;
            let src = ((sy * w + sx) * 3) as usize;
            let dst = ((y * nw + x) * 3) as usize;
            out[dst..dst + 3].copy_from_slice(&rgb[src..src + 3]);
        }
    }
    (out, nw, nh)
}
