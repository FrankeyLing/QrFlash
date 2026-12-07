//! 二维码生成与渲染。
//!
//! 只负责「文本 → 可保存/可显示的 RGBA 位图」，复制到剪贴板与存 PNG
//! 共用这一份像素，不做二次缩放，避免模块边缘发虚。

use qrcode::{EcLevel, QrCode};

/// 静区（quiet zone）按规范留 4 个模块，由渲染层补白。
pub const QUIET_ZONE: u32 = 4;

/// 纠错级别。与 Android 端保持一致的四档。
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Ec {
    L,
    M,
    Q,
    H,
}

impl Ec {
    pub const ALL: [Ec; 4] = [Ec::L, Ec::M, Ec::Q, Ec::H];

    pub fn label(self) -> &'static str {
        match self {
            Ec::L => "L 7%",
            Ec::M => "M 15%",
            Ec::Q => "Q 25%",
            Ec::H => "H 30%",
        }
    }

    pub fn key(self) -> &'static str {
        match self {
            Ec::L => "L",
            Ec::M => "M",
            Ec::Q => "Q",
            Ec::H => "H",
        }
    }

    pub fn from_key(key: &str) -> Option<Ec> {
        match key {
            "L" => Some(Ec::L),
            "M" => Some(Ec::M),
            "Q" => Some(Ec::Q),
            "H" => Some(Ec::H),
            _ => None,
        }
    }

    fn level(self) -> EcLevel {
        match self {
            Ec::L => EcLevel::L,
            Ec::M => EcLevel::M,
            Ec::Q => EcLevel::Q,
            Ec::H => EcLevel::H,
        }
    }
}

/// 一次生成的完整结果：原始文本、矩阵信息与可直接上屏/保存的像素。
#[derive(Clone, Debug)]
pub struct QrRender {
    pub text: String,
    pub ec: Ec,
    /// 含静区的总模块边长。
    pub modules: u32,
    pub width: u32,
    pub height: u32,
    /// RGBA8，白色背景 + 纯黑模块。
    pub rgba: Vec<u8>,
}

impl QrRender {
    /// QR 版本号（1..40），由矩阵边长反推。
    pub fn version(&self) -> u32 {
        (self.modules.saturating_sub(8 + 17)) / 4
    }

    /// 保存成 PNG 用的编码字节（不经过文件系统）。
    pub fn png_bytes(&self) -> Result<Vec<u8>, String> {
        let image = image::RgbaImage::from_raw(self.width, self.height, self.rgba.clone())
            .ok_or_else(|| "二维码像素数据不完整".to_string())?;
        let mut out = std::io::Cursor::new(Vec::new());
        image
            .write_to(&mut out, image::ImageFormat::Png)
            .map_err(|e| format!("PNG 编码失败：{e}"))?;
        Ok(out.into_inner())
    }
}

/// 内容类型标签，仅用于界面展示，不影响编码。
pub fn content_kind(text: &str) -> &'static str {
    let t = text.trim();
    if t.starts_with("http://") || t.starts_with("https://") {
        "链接"
    } else if t.starts_with("mailto:") || (t.contains('@') && t.contains('.') && !t.contains(' ')) {
        "邮箱"
    } else if t.starts_with("tel:") || (t.starts_with('+') && t.chars().skip(1).all(|c| c.is_ascii_digit() || c == '-' || c == ' ')) {
        "电话"
    } else if t.chars().any(|c| !c.is_ascii()) {
        "文本"
    } else {
        "文本"
    }
}

/// 生成二维码并渲染成位图。
///
/// 模块像素取 `1600 / 总模块数` 后夹在 8..40：小版本不会因为图片太小而在
/// 别的屏幕上糊掉，大版本也不会把图片撑到几十兆。
pub fn render(text: &str, ec: Ec) -> Result<QrRender, String> {
    if text.is_empty() {
        return Err("请输入要生成二维码的内容".to_string());
    }
    // 8 位字节模式的物理上限（版本 40、L 级），先给出人话提示，避免编码器抛生涩错误。
    if text.as_bytes().len() > 2953 {
        return Err(format!(
            "内容太长了：{} 字节，二维码最多容纳 2953 字节（L 级）。可以缩短内容或降低纠错级别。",
            text.as_bytes().len()
        ));
    }
    let code = QrCode::with_error_correction_level(text.as_bytes(), ec.level())
        .map_err(|e| format!("生成二维码失败：{e}"))?;

    let matrix = code.width() as u32;
    let modules = matrix + QUIET_ZONE * 2;
    let module_px = (1600 / modules).clamp(8, 40);
    let side = modules * module_px;

    let colors = code.to_colors();
    let mut rgba = vec![255u8; (side * side * 4) as usize];
    let quiet = QUIET_ZONE * module_px;
    for y in 0..matrix {
        for x in 0..matrix {
            if colors[(y * matrix + x) as usize] != qrcode::Color::Dark {
                continue;
            }
            let px = quiet + x * module_px;
            let py = quiet + y * module_px;
            for dy in 0..module_px {
                let row_start = ((py + dy) * side + px) as usize * 4;
                for dx in 0..module_px {
                    let i = row_start + dx as usize * 4;
                    rgba[i] = 0;
                    rgba[i + 1] = 0;
                    rgba[i + 2] = 0;
                    rgba[i + 3] = 255;
                }
            }
        }
    }

    Ok(QrRender {
        text: text.to_string(),
        ec,
        modules: modules,
        width: side,
        height: side,
        rgba,
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use image::GrayImage;

    #[test]
    fn link_is_rendered_to_square_pixels() {
        let qr = render("https://example.com/桌面?ok=1", Ec::M).unwrap();
        assert_eq!(qr.width, qr.height);
        assert_eq!(qr.rgba.len(), (qr.width * qr.height * 4) as usize);
        // 四角必须落在静区里，是纯白的。
        for (x, y) in [(0, 0), (qr.width - 1, 0), (0, qr.height - 1), (qr.width - 1, qr.height - 1)] {
            let i = ((y * qr.width + x) * 4) as usize;
            assert_eq!(qr.rgba[i], 255, "角落 ({x},{y}) 应当是白底");
        }
    }

    #[test]
    fn png_bytes_are_decodable() {
        let qr = render("hello", Ec::Q).unwrap();
        let png = qr.png_bytes().unwrap();
        let img = image::load_from_memory(&png).unwrap().to_luma8();
        assert_eq!(img.width(), qr.width);
        assert_eq!(img.height(), qr.height);
    }

    #[test]
    fn every_ec_level_produces_something() {
        for ec in Ec::ALL {
            let qr = render("https://example.com", ec).unwrap();
            assert!(qr.modules > 0);
            assert_eq!(Ec::from_key(ec.key()), Some(ec));
        }
    }

    #[test]
    fn empty_text_is_rejected() {
        assert!(render("", Ec::M).is_err());
    }

    #[test]
    fn overlong_text_is_rejected_with_friendly_message() {
        let long = "x".repeat(3000);
        let err = render(&long, Ec::L).unwrap_err();
        assert!(err.contains("内容太长"), "{err}");
    }

    #[test]
    fn content_kind_labels() {
        assert_eq!(content_kind("https://a.b"), "链接");
        assert_eq!(content_kind("mailto:a@b.c"), "邮箱");
        assert_eq!(content_kind("tel:+8613800138000"), "电话");
        assert_eq!(content_kind("纯文本"), "文本");
    }
}