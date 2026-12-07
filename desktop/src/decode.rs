//! 图片中的二维码解码。
//!
//! 静态图片解码不必像相机那样省时间，所以这里把「真实拍摄/截图会遇到什么」
//! 尽量都试一遍：反色、低对比、模糊、倾斜、码很小、码在角落、透明底图、
//! JPEG 压缩噪声。纯本地运行，不依赖任何在线服务。
//!
//! 主解码器是 rqrr（quirc 的 Rust 移植，带透视校正），再用 quircs 兜底；
//! 两者之前先做多份预处理，尽量把「肉眼能认出」的码变成「解码器能认出」。

use std::collections::HashSet;

use image::{DynamicImage, GrayImage, Luma};

/// 图片长边超过这个值就先降采样：再大对 QR 解码没有收益，只会拖慢速度。
const MAX_SIDE: u32 = 1600;

/// 一次成功的解码结果。
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DecodeResult {
    pub text: String,
    pub raw: Vec<u8>,
    pub strategy: String,
}

/// 从内存中的图片字节解码（拖拽来的文件、剪贴板里的 PNG 都走这里）。
pub fn decode_bytes(bytes: &[u8]) -> Result<Vec<DecodeResult>, String> {
    let img = image::load_from_memory(bytes).map_err(|e| {
        format!("这张图片读不出来（支持 PNG / JPEG / WebP / BMP / GIF / TIFF）：{e}")
    })?;
    decode_dynamic(img)
}

/// 从剪贴板的 RGBA 像素解码。Windows 剪贴板里的透明图需要先垫白底。
pub fn decode_rgba(rgba: Vec<u8>, width: u32, height: u32) -> Result<Vec<DecodeResult>, String> {
    let img = image::RgbaImage::from_raw(width, height, rgba)
        .ok_or_else(|| "剪贴板图片尺寸与像素数量不匹配".to_string())?;
    decode_dynamic(DynamicImage::ImageRgba8(img))
}

pub fn decode_dynamic(img: DynamicImage) -> Result<Vec<DecodeResult>, String> {
    let gray = flatten_on_white(img);
    decode_luma(gray)
}

/// 透明像素垫白底：截图/网页复制的二维码常常是透明背景，
/// 直接转灰度会把透明区域当成黑色，等于把码反色了。
fn flatten_on_white(img: DynamicImage) -> GrayImage {
    let rgba = img.to_rgba8();
    let (w, h) = rgba.dimensions();
    let mut out = GrayImage::new(w, h);
    for y in 0..h {
        for x in 0..w {
            let p = rgba.get_pixel(x, y);
            let a = p[3] as f32 / 255.0;
            let luma = 0.299 * p[0] as f32 + 0.587 * p[1] as f32 + 0.114 * p[2] as f32;
            let v = (luma * a + 255.0 * (1.0 - a)).round().clamp(0.0, 255.0) as u8;
            out.put_pixel(x, y, Luma([v]));
        }
    }
    out
}

/// 核心流水线：先整图多策略，再中心裁剪/放大，最后 3×3 分块。
pub fn decode_luma(mut gray: GrayImage) -> Result<Vec<DecodeResult>, String> {
    let (mut w, mut h) = gray.dimensions();
    if w < 24 || h < 24 {
        return Err("图片太小了，二维码至少要有几十像素".to_string());
    }
    if w.max(h) > MAX_SIDE {
        let scale = MAX_SIDE as f32 / w.max(h) as f32;
        w = ((w as f32 * scale).round() as u32).max(1);
        h = ((h as f32 * scale).round() as u32).max(1);
        gray = image::imageops::resize(&gray, w, h, image::imageops::FilterType::Triangle);
    }

    // 1) 整图：原图 → 反色 → 对比拉伸 → 锐化 → Otsu。
    // 每份预处理只在需要时才做，干净的截图通常在第一步就返回。
    let mut hits = try_decode(&gray, "full");
    if hits.is_empty() && w.max(h) < 480 {
        let up = image::imageops::resize(&gray, w * 2, h * 2, image::imageops::FilterType::Nearest);
        hits = try_decode(&up, "full-2x");
    }
    if !hits.is_empty() {
        return Ok(hits);
    }

    let mut inverted: Option<GrayImage> = None;
    if hits.is_empty() {
        let img = inverted.get_or_insert_with(|| invert(&gray));
        hits = try_decode(img, "full-inverted");
    }
    if !hits.is_empty() {
        return Ok(hits);
    }
    let mut stretched: Option<GrayImage> = None;
    if hits.is_empty() {
        let img = stretched.get_or_insert_with(|| stretch_contrast(&gray));
        hits = try_decode(img, "full-contrast");
    }
    if !hits.is_empty() {
        return Ok(hits);
    }
    let mut sharpened: Option<GrayImage> = None;
    if hits.is_empty() {
        let img = sharpened.get_or_insert_with(|| sharpen(&gray));
        hits = try_decode(img, "full-sharp");
    }
    if !hits.is_empty() {
        return Ok(hits);
    }
    if hits.is_empty() {
        let img = otsu_threshold(&gray);
        hits = try_decode(&img, "full-otsu");
    }
    if !hits.is_empty() {
        return Ok(hits);
    }

    // 2) 中心裁剪：码在画面中央但四周留白太多时，去掉干扰、相对放大。
    let stretched = stretched.unwrap_or_else(|| stretch_contrast(&gray));
    let sharpened = sharpened.unwrap_or_else(|| sharpen(&gray));
    let inverted = inverted.unwrap_or_else(|| invert(&gray));
    for (name, src) in [
        ("center", &gray),
        ("center-contrast", &stretched),
        ("center-sharp", &sharpened),
    ] {
        if let Some(crop) = center_crop(src, 0.64) {
            hits = try_decode(&crop, name);
            if !hits.is_empty() {
                return Ok(hits);
            }
            // 中心裁剪后再放大 2×：小码的对角线定位更稳。
            if crop.width().max(crop.height()) <= 420 {
                let up = image::imageops::resize(
                    &crop,
                    crop.width() * 2,
                    crop.height() * 2,
                    image::imageops::FilterType::Nearest,
                );
                hits = try_decode(&up, &format!("{name}-2x"));
                if !hits.is_empty() {
                    return Ok(hits);
                }
            }
        }
    }

    // 3) 3×3 重叠分块：码在角落、或者一张图里有多个码时靠它。
    for (name, src) in [
        ("tile", &gray),
        ("tile-contrast", &stretched),
        ("tile-sharp", &sharpened),
        ("tile-inverted", &inverted),
    ] {
        for (idx, tile) in tiles(src).into_iter().enumerate() {
            hits = try_decode(&tile, &format!("{name}-{}", idx + 1));
            if !hits.is_empty() {
                return Ok(hits);
            }
        }
    }

    Err("没有识别到二维码。可以换一张更清晰、码更大的图，或先裁掉无关区域再试。".to_string())
}

/// 实时画面用的一帧解码预算。
///
/// 摄像头每秒送来几十帧，不能像静态图片那样把所有策略都跑一遍：
/// 先看中心裁剪和整帧，再按 `tick` 轮换两种兜底策略。连续多帧累积下来，
/// 倾斜、反色、模糊、角落小码都有机会被命中，但单帧开销保持在几十毫秒级。
pub fn decode_live(frame: &GrayImage, tick: u64) -> Vec<DecodeResult> {
    let (w, h) = frame.dimensions();
    if w < 32 || h < 32 {
        return Vec::new();
    }
    let gray = if w.max(h) > 1024 {
        let scale = 1024.0 / w.max(h) as f32;
        let nw = ((w as f32 * scale).round() as u32).max(1);
        let nh = ((h as f32 * scale).round() as u32).max(1);
        image::imageops::resize(frame, nw, nh, image::imageops::FilterType::Triangle)
    } else {
        frame.clone()
    };

    // 举着手机对准镜头时，码通常在画面中央：先裁剪，省时也更稳。
    if let Some(center) = center_crop(&gray, 0.72) {
        let hits = try_decode(&center, "live-center");
        if !hits.is_empty() {
            return hits;
        }
    }
    let hits = try_decode(&gray, "live-full");
    if !hits.is_empty() {
        return hits;
    }

    // 每帧只补两种策略，轮换覆盖：反色、对比、锐化、Otsu、中心 2×、分块。
    let variants = 6usize;
    let first = (tick as usize * 2) % variants;
    for step in 0..2 {
        let idx = (first + step) % variants;
        let image = match idx {
            0 => invert(&gray),
            1 => stretch_contrast(&gray),
            2 => sharpen(&gray),
            3 => otsu_threshold(&gray),
            4 => match center_crop(&gray, 0.55) {
                Some(crop) => image::imageops::resize(
                    &crop,
                    crop.width() * 2,
                    crop.height() * 2,
                    image::imageops::FilterType::Nearest,
                ),
                None => continue,
            },
            _ => {
                // 先中心块，再四个角，最后四条边；每出现一次 tile 策略就换一块。
                const ORDER: [usize; 9] = [4, 0, 2, 6, 8, 1, 3, 5, 7];
                let which = ORDER[(tick as usize / 3) % 9];
                match tile_at(&gray, which) {
                    Some(tile) => tile,
                    None => continue,
                }
            }
        };
        let hits = try_decode(&image, &format!("live-extra-{idx}"));
        if !hits.is_empty() {
            return hits;
        }
    }
    Vec::new()
}

fn try_decode(gray: &GrayImage, strategy: &str) -> Vec<DecodeResult> {
    let mut out = Vec::new();
    let mut seen = HashSet::new();

    // rqrr：透视校正 + 多码检测。
    let mut prepared = rqrr::PreparedImage::prepare(gray.clone());
    for grid in prepared.detect_grids() {
        let mut raw = Vec::new();
        if grid.decode_to(&mut raw).is_ok()
            && let Some(text) = payload_to_text(&raw)
            && seen.insert(text.clone())
        {
            out.push(DecodeResult {
                text,
                raw,
                strategy: format!("rqrr/{strategy}"),
            });
        }
    }
    if !out.is_empty() {
        return out;
    }

    // quircs 兜底：两者的阈值化细节不同，偶尔一个失败另一个能过。
    let mut decoder = quircs::Quirc::new();
    let codes = decoder.identify(gray.width() as usize, gray.height() as usize, gray.as_raw());
    for code in codes.flatten() {
        if let Ok(data) = code.decode()
            && let Some(text) = payload_to_text(&data.payload)
            && seen.insert(text.clone())
        {
            out.push(DecodeResult {
                text,
                raw: data.payload.clone(),
                strategy: format!("quircs/{strategy}"),
            });
        }
    }
    out
}

/// 二维码字节 → 文本。
///
/// 国内很多码是 GBK 编码、没有 ECI 标记，按 UTF-8 直接读会乱码；
/// 这里按 UTF-8 → UTF-16 BOM → GB18030 的顺序兜底。
pub fn payload_to_text(raw: &[u8]) -> Option<String> {
    let mut bytes = raw;
    while bytes.last() == Some(&0) {
        bytes = &bytes[..bytes.len() - 1];
    }
    if bytes.is_empty() {
        return None;
    }
    if let Some(rest) = bytes.strip_prefix(&[0xEF, 0xBB, 0xBF]) {
        return String::from_utf8(rest.to_vec()).ok();
    }
    if let Some(rest) = bytes.strip_prefix(&[0xFF, 0xFE]) {
        let units: Vec<u16> = rest
            .chunks_exact(2)
            .map(|c| u16::from_le_bytes([c[0], c[1]]))
            .collect();
        return Some(String::from_utf16_lossy(&units));
    }
    if let Some(rest) = bytes.strip_prefix(&[0xFE, 0xFF]) {
        let units: Vec<u16> = rest
            .chunks_exact(2)
            .map(|c| u16::from_be_bytes([c[0], c[1]]))
            .collect();
        return Some(String::from_utf16_lossy(&units));
    }
    if let Ok(s) = std::str::from_utf8(bytes) {
        return Some(s.to_string());
    }
    let (decoded, _, _) = encoding_rs::GB18030.decode(bytes);
    Some(decoded.into_owned())
}

fn invert(src: &GrayImage) -> GrayImage {
    let mut out = GrayImage::new(src.width(), src.height());
    for (x, y, p) in src.enumerate_pixels() {
        out.put_pixel(x, y, Luma([255 - p[0]]));
    }
    out
}

/// 把 1%..99% 的灰度拉满到 0..255，对付反光/贴膜造成的低对比。
fn stretch_contrast(src: &GrayImage) -> GrayImage {
    let mut hist = [0u64; 256];
    for p in src.pixels() {
        hist[p[0] as usize] += 1;
    }
    let total: u64 = hist.iter().sum();
    if total == 0 {
        return src.clone();
    }
    let low_cut = total / 100;
    let high_cut = total - total / 100;
    let mut acc = 0u64;
    let mut low = 0u8;
    let mut high = 255u8;
    for (v, count) in hist.iter().enumerate() {
        acc += count;
        if acc >= low_cut {
            low = v as u8;
            break;
        }
    }
    acc = 0;
    for (v, count) in hist.iter().enumerate() {
        acc += count;
        if acc >= high_cut {
            high = v as u8;
            break;
        }
    }
    if high <= low + 8 {
        return src.clone();
    }
    let scale = 255.0 / (high - low) as f32;
    let mut out = GrayImage::new(src.width(), src.height());
    for (x, y, p) in src.enumerate_pixels() {
        let v = ((p[0].saturating_sub(low) as f32) * scale).clamp(0.0, 255.0) as u8;
        out.put_pixel(x, y, Luma([v]));
    }
    out
}

/// 3×3 十字锐化：轻微失焦/手抖时让模块边缘重新立起来。
fn sharpen(src: &GrayImage) -> GrayImage {
    let (w, h) = src.dimensions();
    if w < 3 || h < 3 {
        return src.clone();
    }
    let mut out = GrayImage::new(w, h);
    for y in 0..h {
        for x in 0..w {
            let c = src.get_pixel(x, y)[0] as i32;
            let l = src.get_pixel(x.saturating_sub(1), y)[0] as i32;
            let r = src.get_pixel((x + 1).min(w - 1), y)[0] as i32;
            let u = src.get_pixel(x, y.saturating_sub(1))[0] as i32;
            let d = src.get_pixel(x, (y + 1).min(h - 1))[0] as i32;
            let v = (5 * c - l - r - u - d).clamp(0, 255) as u8;
            out.put_pixel(x, y, Luma([v]));
        }
    }
    out
}

/// 全局 Otsu 二值化：和 rqrr 自带的局部阈值互补。
fn otsu_threshold(src: &GrayImage) -> GrayImage {
    let mut hist = [0u64; 256];
    for p in src.pixels() {
        hist[p[0] as usize] += 1;
    }
    let total: u64 = hist.iter().sum();
    if total == 0 {
        return src.clone();
    }
    let sum: u64 = hist.iter().enumerate().map(|(v, c)| v as u64 * c).sum();
    let mut sum_b = 0u64;
    let mut w_b = 0u64;
    let mut best = 0.0f64;
    let mut threshold = 127u8;
    for (t, count) in hist.iter().enumerate() {
        w_b += count;
        if w_b == 0 {
            continue;
        }
        let w_f = total - w_b;
        if w_f == 0 {
            break;
        }
        sum_b += t as u64 * count;
        let m_b = sum_b as f64 / w_b as f64;
        let m_f = (sum - sum_b) as f64 / w_f as f64;
        let between = w_b as f64 * w_f as f64 * (m_b - m_f) * (m_b - m_f);
        if between > best {
            best = between;
            threshold = t as u8;
        }
    }
    let mut out = GrayImage::new(src.width(), src.height());
    for (x, y, p) in src.enumerate_pixels() {
        out.put_pixel(x, y, Luma([if p[0] > threshold { 255 } else { 0 }]));
    }
    out
}

fn center_crop(src: &GrayImage, ratio: f32) -> Option<GrayImage> {
    let (w, h) = src.dimensions();
    let side = (w.min(h) as f32 * ratio) as u32;
    if side < 48 {
        return None;
    }
    let left = (w - side) / 2;
    let top = (h - side) / 2;
    Some(image::imageops::crop_imm(src, left, top, side, side).to_image())
}

/// 只取第 `idx` 个 3×3 分块（0..9），实时解码每帧只需要算一块。
fn tile_at(src: &GrayImage, idx: usize) -> Option<GrayImage> {
    let (w, h) = src.dimensions();
    let tw = ((w as f32 * 0.44) as u32).max(96).min(w);
    let th = ((h as f32 * 0.44) as u32).max(96).min(h);
    if tw == w && th == h {
        return None;
    }
    let xs = [0, w.saturating_sub(tw) / 2, w.saturating_sub(tw)];
    let ys = [0, h.saturating_sub(th) / 2, h.saturating_sub(th)];
    let x = xs[idx % 3];
    let y = ys[(idx / 3) % 3];
    Some(image::imageops::crop_imm(src, x, y, tw, th).to_image())
}

/// 3×3 重叠分块，块边长约为画面的 44%，覆盖整张图。
fn tiles(src: &GrayImage) -> Vec<GrayImage> {
    let (w, h) = src.dimensions();
    let tw = ((w as f32 * 0.44) as u32).max(96).min(w);
    let th = ((h as f32 * 0.44) as u32).max(96).min(h);
    if tw == w && th == h {
        return Vec::new();
    }
    let xs = [0, w.saturating_sub(tw) / 2, w.saturating_sub(tw)];
    let ys = [0, h.saturating_sub(th) / 2, h.saturating_sub(th)];
    let mut out = Vec::with_capacity(9);
    for y in ys {
        for x in xs {
            out.push(image::imageops::crop_imm(src, x, y, tw, th).to_image());
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::qr::{self, Ec};

    fn rendered(text: &str) -> GrayImage {
        let r = qr::render(text, Ec::M).unwrap();
        let mut gray = GrayImage::new(r.width, r.height);
        for y in 0..r.height {
            for x in 0..r.width {
                let i = ((y * r.width + x) * 4) as usize;
                gray.put_pixel(x, y, Luma([r.rgba[i]]));
            }
        }
        gray
    }

    fn small_rendered(text: &str, target: u32) -> GrayImage {
        let img = rendered(text);
        image::imageops::resize(&img, target, target, image::imageops::FilterType::Nearest)
    }

    fn rotate_any(src: &GrayImage, degrees: f64) -> GrayImage {
        let (w, h) = src.dimensions();
        let rad = degrees.to_radians();
        let (sin, cos) = rad.sin_cos();
        let cx = w as f64 / 2.0;
        let cy = h as f64 / 2.0;
        let mut out = GrayImage::from_pixel(w, h, Luma([240]));
        for y in 0..h {
            for x in 0..w {
                let dx = x as f64 - cx;
                let dy = y as f64 - cy;
                let sx = (dx * cos + dy * sin + cx).round() as i64;
                let sy = (-dx * sin + dy * cos + cy).round() as i64;
                if sx >= 0 && sy >= 0 && (sx as u32) < w && (sy as u32) < h {
                    out.put_pixel(x, y, *src.get_pixel(sx as u32, sy as u32));
                }
            }
        }
        out
    }

    fn blur(src: &GrayImage) -> GrayImage {
        let (w, h) = src.dimensions();
        let mut out = GrayImage::new(w, h);
        for y in 0..h {
            for x in 0..w {
                let mut sum = 0u32;
                let mut n = 0u32;
                for dy in -1i32..=1 {
                    for dx in -1i32..=1 {
                        let xx = x as i32 + dx;
                        let yy = y as i32 + dy;
                        if xx >= 0 && yy >= 0 && (xx as u32) < w && (yy as u32) < h {
                            sum += src.get_pixel(xx as u32, yy as u32)[0] as u32;
                            n += 1;
                        }
                    }
                }
                out.put_pixel(x, y, Luma([(sum / n) as u8]));
            }
        }
        out
    }

    fn embed(src: &GrayImage, cw: u32, ch: u32, left: u32, top: u32) -> GrayImage {
        let mut out = GrayImage::from_pixel(cw, ch, Luma([238]));
        for y in 0..src.height() {
            for x in 0..src.width() {
                out.put_pixel(left + x, top + y, *src.get_pixel(x, y));
            }
        }
        out
    }

    fn decode_ok(img: &GrayImage, expect: &str) {
        match decode_luma(img.clone()) {
            Ok(hits) => assert!(
                hits.iter().any(|h| h.text == expect),
                "没有解出期望文本；实际结果：{:?}",
                hits.iter().map(|h| &h.text).collect::<Vec<_>>()
            ),
            Err(e) => panic!("解码失败：{e}"),
        }
    }

    #[test]
    fn plain_image_decodes() {
        let text = "https://example.com/scan?src=desktop&lang=zh";
        decode_ok(&rendered(text), text);
    }

    #[test]
    fn chinese_text_roundtrip() {
        let text = "二维码闪显桌面版：中文内容也能原样取回。 https://例子.测试/路径?q=你好";
        decode_ok(&rendered(text), text);
    }

    #[test]
    fn tilted_images_decode() {
        let text = "https://example.com/tilted";
        let base = embed(&small_rendered(text, 620), 800, 800, 90, 90);
        for angle in [7.0, 13.0, 21.0, -11.0, -17.0] {
            decode_ok(&rotate_any(&base, angle), text);
        }
    }

    #[test]
    fn blurred_image_decodes() {
        let text = "https://example.com/blur";
        decode_ok(&blur(&small_rendered(text, 360)), text);
    }

    #[test]
    fn low_contrast_image_decodes() {
        let text = "https://example.com/low-contrast";
        let src = small_rendered(text, 420);
        let mut out = GrayImage::new(src.width(), src.height());
        for (x, y, p) in src.enumerate_pixels() {
            out.put_pixel(x, y, Luma([70 + (p[0] as u32 * 120 / 255) as u8]));
        }
        decode_ok(&out, text);
    }

    #[test]
    fn inverted_image_decodes() {
        let text = "https://example.com/inverted";
        decode_ok(&invert(&small_rendered(text, 420)), text);
    }

    #[test]
    fn small_code_in_corner_decodes() {
        let text = "https://example.com/corner";
        let code = small_rendered(text, 300);
        let img = embed(&code, 1300, 900, 60, 80);
        decode_ok(&img, text);
    }

    #[test]
    fn jpeg_compressed_image_decodes() {
        let text = "https://example.com/jpeg";
        let gray = rendered(text);
        let rgb = DynamicImage::ImageLuma8(gray).to_rgb8();
        let mut jpeg = Vec::new();
        image::codecs::jpeg::JpegEncoder::new_with_quality(&mut jpeg, 72)
            .encode_image(&rgb)
            .unwrap();
        let hits = decode_bytes(&jpeg).unwrap();
        assert!(hits.iter().any(|h| h.text == text));
    }

    #[test]
    fn transparent_background_is_flattened_to_white() {
        let text = "https://example.com/alpha";
        let r = qr::render(text, Ec::M).unwrap();
        let mut rgba = vec![0u8; r.rgba.len()];
        for y in 0..r.height {
            for x in 0..r.width {
                let i = ((y * r.width + x) * 4) as usize;
                let dark = r.rgba[i] == 0;
                let a = if dark { 255 } else { 0 };
                rgba[i] = 0;
                rgba[i + 1] = 0;
                rgba[i + 2] = 0;
                rgba[i + 3] = a;
            }
        }
        let hits = decode_rgba(rgba, r.width, r.height).unwrap();
        assert!(hits.iter().any(|h| h.text == text));
    }

    #[test]
    fn noise_is_not_a_qr() {
        let mut img = GrayImage::new(300, 300);
        for (x, y, p) in img.enumerate_pixels_mut() {
            let v = ((x * 7919 + y * 104729) % 256) as u8;
            *p = Luma([v]);
        }
        let result = decode_luma(img);
        assert!(result.is_err());
        assert!(result.unwrap_err().contains("没有识别到二维码"));
    }

    #[test]
    fn live_frame_decodes_in_center() {
        let text = "https://example.com/live-camera";
        let frame = embed(&small_rendered(text, 420), 1280, 720, 430, 150);
        let hits = decode_live(&frame, 0);
        assert!(hits.iter().any(|h| h.text == text), "实时中心码没有解出");
    }

    #[test]
    fn live_tilted_frame_decodes_within_budget() {
        let text = "https://example.com/live-tilted";
        let frame = embed(&small_rendered(text, 420), 1280, 720, 430, 150);
        let tilted = rotate_any(&frame, 13.0);
        let mut found = None;
        for tick in 0..12 {
            if let Some(hit) = decode_live(&tilted, tick).into_iter().next() {
                found = Some(hit.text);
                break;
            }
        }
        assert_eq!(found.as_deref(), Some(text), "倾斜实时帧在 12 帧预算内没有解出");
    }

    #[test]
    fn live_inverted_and_blurred_frames_decode_eventually() {
        let text = "https://example.com/live-degraded";
        let frame = embed(&small_rendered(text, 460), 1280, 720, 410, 130);
        let degraded = blur(&invert(&frame));
        let mut found = false;
        for tick in 0..12 {
            if decode_live(&degraded, tick).iter().any(|h| h.text == text) {
                found = true;
                break;
            }
        }
        assert!(found, "反色+模糊的实时帧在 12 帧预算内没有解出");
    }

    #[test]
    fn live_small_corner_code_decodes_within_budget() {
        let text = "https://example.com/live-corner";
        let frame = embed(&small_rendered(text, 300), 1280, 720, 60, 400);
        let mut found = false;
        for tick in 0..24 {
            if decode_live(&frame, tick).iter().any(|h| h.text == text) {
                found = true;
                break;
            }
        }
        assert!(found, "角落小码在 24 帧预算内没有解出");
    }

    #[test]
    fn live_blank_frame_is_cheap_and_returns_nothing() {
        let frame = GrayImage::from_pixel(1280, 720, Luma([238]));
        for tick in 0..6 {
            assert!(decode_live(&frame, tick).is_empty());
        }
    }

    #[test]
    fn gbk_payload_falls_back_to_gb18030() {
        let (encoded, _, _) = encoding_rs::GB18030.encode("中文二维码");
        assert_eq!(payload_to_text(&encoded).unwrap(), "中文二维码");
    }
}