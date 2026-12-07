//! 剪贴板读写：文本、图片，以及「复制的是图片文件」的情况。
//!
//! Ctrl+V 与 Win+V 走的是同一条 Windows 剪贴板通道：用户从历史记录里
//! 选一张图，应用这边读到的就是图片数据，不需要任何额外权限。

use std::path::PathBuf;

use arboard::{Clipboard, ImageData};

/// 从剪贴板读到的内容。
pub enum PasteContent {
    Image {
        rgba: Vec<u8>,
        width: u32,
        height: u32,
    },
    ImageFile(PathBuf),
    Text(String),
    Empty,
}

pub fn set_text(text: &str) -> Result<(), String> {
    let mut clipboard = Clipboard::new().map_err(|e| format!("无法访问剪贴板：{e}"))?;
    clipboard
        .set()
        .text(text)
        .map_err(|e| format!("写入剪贴板失败：{e}"))
}

pub fn set_image(rgba: Vec<u8>, width: u32, height: u32) -> Result<(), String> {
    let mut clipboard = Clipboard::new().map_err(|e| format!("无法访问剪贴板：{e}"))?;
    let image = ImageData {
        width: width as usize,
        height: height as usize,
        bytes: rgba.into(),
    };
    clipboard
        .set()
        .image(image)
        .map_err(|e| format!("把图片放进剪贴板失败：{e}"))
}

pub fn read_paste() -> Result<PasteContent, String> {
    let mut clipboard = Clipboard::new().map_err(|e| format!("无法访问剪贴板：{e}"))?;

    if let Ok(image) = clipboard.get().image() {
        let width = image.width as u32;
        let height = image.height as u32;
        let bytes = image.into_owned_bytes().into_owned();
        if !bytes.is_empty() && width > 0 && height > 0 {
            return Ok(PasteContent::Image {
                rgba: bytes,
                width,
                height,
            });
        }
    }

    if let Ok(files) = clipboard.get().file_list()
        && let Some(path) = files.into_iter().next()
        && is_image_path(&path)
    {
        return Ok(PasteContent::ImageFile(path));
    }

    if let Ok(text) = clipboard.get().text() {
        let trimmed = text.trim().to_string();
        if trimmed.is_empty() {
            return Ok(PasteContent::Empty);
        }
        return Ok(PasteContent::Text(trimmed));
    }

    Ok(PasteContent::Empty)
}

pub fn read_text() -> Option<String> {
    let mut clipboard = Clipboard::new().ok()?;
    clipboard
        .get()
        .text()
        .ok()
        .map(|t| t.trim().to_string())
        .filter(|t| !t.is_empty())
}

pub fn is_image_path(path: &std::path::Path) -> bool {
    matches!(
        path.extension()
            .and_then(|e| e.to_str())
            .map(|e| e.to_ascii_lowercase())
            .as_deref(),
        Some("png" | "jpg" | "jpeg" | "webp" | "bmp" | "gif" | "tif" | "tiff")
    )
}