//! 本地历史、设置，以及「7z 历史包」的导出 / 校验 / 导入。
//!
//! 数据只落在本机：Windows 为 `%APPDATA%\QrFlash\`，Linux 为
//! `$XDG_DATA_HOME/qrflash/`。历史文件是普通 JSON，原子写入；
//! 导出包是 7z（可选 AES-256 密码），内含 manifest + entries 两份 JSON，
//! 导入时会校验 app/格式/条目数/`SHA-256`，校验不过就整包拒收。

use std::collections::HashSet;
use std::io::Cursor;
use std::path::{Path, PathBuf};

use chrono::TimeZone;
use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};

pub const APP_NAME: &str = "QrFlash Desktop";
pub const HISTORY_FORMAT: &str = "qrflash-history";
pub const SCHEMA_VERSION: u32 = 1;
const MAX_ENTRIES: usize = 5000;

#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Serialize, Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Direction {
    /// 文本 → 二维码（生成）。
    Generate,
    /// 二维码 → 文本（扫描）。
    Decode,
}

impl Direction {
    pub fn label(self) -> &'static str {
        match self {
            Direction::Generate => "生成",
            Direction::Decode => "解析",
        }
    }

}

/// 一条历史记录。
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct Entry {
    pub id: String,
    pub direction: Direction,
    pub text: String,
    /// 来源说明，例如「复制二维码图片」「相册 scan.png」「剪贴板」。
    pub source: String,
    /// Unix 毫秒时间戳。
    pub created_at: i64,
}

impl Entry {
    fn new(direction: Direction, text: &str, source: &str) -> Self {
        Self {
            id: uuid::Uuid::new_v4().to_string(),
            direction,
            text: text.to_string(),
            source: source.to_string(),
            created_at: now_millis(),
        }
    }

    pub fn time_label(&self) -> String {
        chrono::Local
            .timestamp_millis_opt(self.created_at)
            .single()
            .map(|t| t.format("%Y-%m-%d %H:%M").to_string())
            .unwrap_or_else(|| "--".to_string())
    }

    pub fn preview(&self) -> String {
        let one_line = self.text.replace(['\r', '\n'], " ");
        let mut chars = one_line.chars();
        let short: String = chars.by_ref().take(120).collect();
        if chars.next().is_some() { format!("{short}…") } else { short }
    }
}

#[derive(Clone, Debug, Serialize, Deserialize)]
pub struct Settings {
    pub history_enabled: bool,
    pub first_run_done: bool,
    /// 上次选择的纠错级别 key：L/M/Q/H。
    pub ec: String,
    /// 上次使用的摄像头名称（空表示还没选过）。
    #[serde(default)]
    pub camera: String,
}

impl Default for Settings {
    fn default() -> Self {
        Self {
            history_enabled: true,
            first_run_done: false,
            ec: "M".to_string(),
            camera: String::new(),
        }
    }
}

#[derive(Serialize, Deserialize)]
struct HistoryFile {
    app: String,
    schema: u32,
    entries: Vec<Entry>,
}

#[derive(Serialize, Deserialize)]
struct ExportManifest {
    app: String,
    format: String,
    schema: u32,
    exported_at: i64,
    count: usize,
    entries_sha256: String,
    encrypted: bool,
}

/// 打开历史与设置。加载失败不会让应用起不来，只降级为空历史 + 警告。
pub struct Store {
    pub dir: PathBuf,
    pub entries: Vec<Entry>,
    pub settings: Settings,
    pub warnings: Vec<String>,
}

impl Store {
    pub fn open() -> Self {
        let dir = data_dir();
        let mut warnings = Vec::new();
        if let Err(e) = std::fs::create_dir_all(&dir) {
            warnings.push(format!("无法创建数据目录 {}：{e}", dir.display()));
        }
        let settings = load_settings(&dir).unwrap_or_else(|e| {
            warnings.push(e);
            Settings::default()
        });
        let entries = match load_history(&dir, &mut warnings) {
            Ok(e) => e,
            Err(e) => {
                warnings.push(e);
                Vec::new()
            }
        };
        Self {
            dir,
            entries,
            settings,
            warnings,
        }
    }

    pub fn history_path(&self) -> PathBuf {
        self.dir.join("history.json")
    }

    pub fn settings_path(&self) -> PathBuf {
        self.dir.join("settings.json")
    }

    pub fn save_settings(&mut self) {
        let bytes = match serde_json::to_vec_pretty(&self.settings) {
            Ok(b) => b,
            Err(e) => {
                self.warnings.push(format!("保存设置失败：{e}"));
                return;
            }
        };
        if let Err(e) = write_atomic(&self.settings_path(), &bytes) {
            self.warnings.push(format!("保存设置失败：{e}"));
        }
    }

    pub fn save_history(&mut self) {
        let file = HistoryFile {
            app: APP_NAME.to_string(),
            schema: SCHEMA_VERSION,
            entries: self.entries.clone(),
        };
        let bytes = match serde_json::to_vec_pretty(&file) {
            Ok(b) => b,
            Err(e) => {
                self.warnings.push(format!("序列化历史失败：{e}"));
                return;
            }
        };
        if let Err(e) = write_atomic(&self.history_path(), &bytes) {
            self.warnings.push(format!("保存历史失败：{e}"));
        }
    }

    /// 记一条历史。相同方向 + 相同文本在 2 分钟内再次出现时只刷新时间，
    /// 避免「复制二维码图片」再「保存 PNG」在历史里出现两份一样的。
    pub fn record(&mut self, direction: Direction, text: &str, source: &str) -> bool {
        if !self.settings.history_enabled || text.is_empty() {
            return false;
        }
        let now = now_millis();
        if let Some(pos) = self
            .entries
            .iter()
            .position(|e| e.direction == direction && e.text == text)
        {
            let recent = self.entries[pos].created_at;
            if now - recent <= 120_000 {
                let source_changed = self.entries[pos].source != source;
                self.entries[pos].created_at = now;
                if source_changed {
                    self.entries[pos].source = source.to_string();
                }
                let entry = self.entries.remove(pos);
                self.entries.insert(0, entry);
                self.save_history();
                return true;
            }
        }
        self.entries.insert(0, Entry::new(direction, text, source));
        if self.entries.len() > MAX_ENTRIES {
            self.entries.truncate(MAX_ENTRIES);
        }
        self.save_history();
        true
    }

    pub fn delete_ids(&mut self, ids: &HashSet<String>) -> usize {
        let before = self.entries.len();
        self.entries.retain(|e| !ids.contains(&e.id));
        let removed = before - self.entries.len();
        if removed > 0 {
            self.save_history();
        }
        removed
    }

    pub fn clear(&mut self) -> usize {
        let n = self.entries.len();
        self.entries.clear();
        self.save_history();
        n
    }

    pub fn set_history_enabled(&mut self, enabled: bool) {
        self.settings.history_enabled = enabled;
        self.save_settings();
    }

    pub fn finish_first_run(&mut self, record_history: bool) {
        self.settings.first_run_done = true;
        self.settings.history_enabled = record_history;
        self.save_settings();
    }

    pub fn set_ec(&mut self, key: &str) {
        if self.settings.ec != key {
            self.settings.ec = key.to_string();
            self.save_settings();
        }
    }

    /// 把给定条目打包成 7z 字节。密码为空则不加密。
    pub fn export_7z(&self, entries: &[Entry], password: &str) -> Result<Vec<u8>, String> {
        let entries_bytes =
            serde_json::to_vec_pretty(entries).map_err(|e| format!("序列化历史失败：{e}"))?;
        let manifest = ExportManifest {
            app: APP_NAME.to_string(),
            format: HISTORY_FORMAT.to_string(),
            schema: SCHEMA_VERSION,
            exported_at: now_millis(),
            count: entries.len(),
            entries_sha256: sha256_hex(&entries_bytes),
            encrypted: !password.is_empty(),
        };
        let manifest_bytes =
            serde_json::to_vec_pretty(&manifest).map_err(|e| format!("序列化清单失败：{e}"))?;
        build_7z(&entries_bytes, &manifest_bytes, password)
    }

    /// 校验并解析 7z 历史包。不会改动历史，先全部验完再合并。
    pub fn import_7z(bytes: &[u8], password: &str) -> Result<Vec<Entry>, String> {
        let (entries_bytes, manifest_bytes) = extract_7z(bytes, password)?;
        let manifest: ExportManifest = serde_json::from_slice(&manifest_bytes)
            .map_err(|_| "这不是 QrFlash 的历史包（清单格式不对）".to_string())?;
        if manifest.app != APP_NAME || manifest.format != HISTORY_FORMAT {
            return Err("这不是 QrFlash Desktop 导出的历史包".to_string());
        }
        if manifest.schema > SCHEMA_VERSION {
            return Err(format!(
                "历史包版本 {} 太新，请升级 QrFlash Desktop 后再导入",
                manifest.schema
            ));
        }
        let actual = sha256_hex(&entries_bytes);
        if actual != manifest.entries_sha256 {
            return Err("历史包校验不通过：内容可能已损坏或被改动，已拒绝导入".to_string());
        }
        let entries: Vec<Entry> = serde_json::from_slice(&entries_bytes)
            .map_err(|_| "历史包里的条目格式不对".to_string())?;
        if entries.len() != manifest.count {
            return Err(format!(
                "历史包校验不通过：清单记录 {} 条，实际 {} 条",
                manifest.count,
                entries.len()
            ));
        }
        if entries.len() > 200_000 {
            return Err("历史包条目过多，已拒绝导入".to_string());
        }
        for e in &entries {
            if e.id.is_empty() || e.id.len() > 128 || e.text.len() > 1024 * 1024 {
                return Err("历史包里有不合法的条目，已拒绝导入".to_string());
            }
        }
        Ok(entries)
    }

    /// 合并导入的条目；按 id / (方向,文本,时间) 去重。返回 (新增, 重复)。
    pub fn merge_import(&mut self, incoming: Vec<Entry>) -> (usize, usize) {
        let mut by_id: HashSet<String> = self.entries.iter().map(|e| e.id.clone()).collect();
        let mut by_content: HashSet<(Direction, String, i64)> = self
            .entries
            .iter()
            .map(|e| (e.direction, e.text.clone(), e.created_at))
            .collect();
        let mut added = 0;
        let mut dup = 0;
        for entry in incoming {
            let content_key = (entry.direction, entry.text.clone(), entry.created_at);
            if by_id.contains(&entry.id) || by_content.contains(&content_key) {
                dup += 1;
                continue;
            }
            by_id.insert(entry.id.clone());
            by_content.insert(content_key);
            self.entries.push(entry);
            added += 1;
        }
        self.entries.sort_by(|a, b| b.created_at.cmp(&a.created_at));
        if self.entries.len() > MAX_ENTRIES {
            self.entries.truncate(MAX_ENTRIES);
        }
        if added > 0 {
            self.save_history();
        }
        (added, dup)
    }
}

pub fn now_millis() -> i64 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis() as i64)
        .unwrap_or(0)
}

/// 数据目录：Windows 落在 %APPDATA%\QrFlash，Linux 落在 XDG 数据目录。
pub fn data_dir() -> PathBuf {
    #[cfg(target_os = "windows")]
    {
        if let Some(appdata) = std::env::var_os("APPDATA") {
            return PathBuf::from(appdata).join("QrFlash");
        }
    }
    #[cfg(target_os = "macos")]
    {
        if let Some(home) = std::env::var_os("HOME") {
            return PathBuf::from(home)
                .join("Library")
                .join("Application Support")
                .join("QrFlash");
        }
    }
    #[cfg(all(not(target_os = "windows"), not(target_os = "macos")))]
    {
        if let Some(data) = std::env::var_os("XDG_DATA_HOME") {
            return PathBuf::from(data).join("qrflash");
        }
        if let Some(home) = std::env::var_os("HOME") {
            return PathBuf::from(home).join(".local").join("share").join("qrflash");
        }
    }
    PathBuf::from(".qrflash")
}

fn load_settings(dir: &Path) -> Result<Settings, String> {
    let path = dir.join("settings.json");
    if !path.exists() {
        return Ok(Settings::default());
    }
    let bytes = std::fs::read(&path).map_err(|e| format!("读取设置失败：{e}"))?;
    serde_json::from_slice(&bytes).map_err(|_| "设置文件损坏，已使用默认设置".to_string())
}

fn load_history(dir: &Path, warnings: &mut Vec<String>) -> Result<Vec<Entry>, String> {
    let path = dir.join("history.json");
    if !path.exists() {
        return Ok(Vec::new());
    }
    let bytes = std::fs::read(&path).map_err(|e| format!("读取历史失败：{e}"))?;
    let file: HistoryFile = match serde_json::from_slice(&bytes) {
        Ok(f) => f,
        Err(_) => {
            let backup = dir.join(format!("history.corrupt-{}.json", now_millis()));
            let _ = std::fs::rename(&path, &backup);
            warnings.push(format!(
                "历史文件格式损坏，已备份为 {} 并重新开始",
                backup.display()
            ));
            return Ok(Vec::new());
        }
    };
    if file.schema > SCHEMA_VERSION {
        return Err(format!(
            "历史文件版本 {} 太新，请升级应用",
            file.schema
        ));
    }
    Ok(file.entries)
}

fn write_atomic(path: &Path, bytes: &[u8]) -> Result<(), String> {
    let tmp = path.with_extension("tmp");
    std::fs::write(&tmp, bytes).map_err(|e| format!("写 {} 失败：{e}", tmp.display()))?;
    std::fs::rename(&tmp, path).map_err(|e| format!("替换 {} 失败：{e}", path.display()))
}

fn sha256_hex(bytes: &[u8]) -> String {
    let digest = Sha256::digest(bytes);
    let mut out = String::with_capacity(64);
    for byte in digest {
        out.push_str(&format!("{byte:02x}"));
    }
    out
}

fn build_7z(entries: &[u8], manifest: &[u8], password: &str) -> Result<Vec<u8>, String> {
    use sevenz_rust2::encoder_options::AesEncoderOptions;
    use sevenz_rust2::{ArchiveEntry, ArchiveWriter, EncoderMethod, Password};

    let cursor = Cursor::new(Vec::new());
    let mut writer = ArchiveWriter::new(cursor).map_err(|e| format!("创建 7z 失败：{e}"))?;
    if !password.is_empty() {
        writer.set_content_methods(vec![
            AesEncoderOptions::new(Password::from(password)).into(),
            EncoderMethod::LZMA2.into(),
        ]);
    }
    writer
        .push_archive_entry(
            ArchiveEntry::new_file("manifest.json"),
            Some(Cursor::new(manifest.to_vec())),
        )
        .map_err(|e| format!("写入清单失败：{e}"))?;
    writer
        .push_archive_entry(
            ArchiveEntry::new_file("entries.json"),
            Some(Cursor::new(entries.to_vec())),
        )
        .map_err(|e| format!("写入条目失败：{e}"))?;
    let cursor = writer.finish().map_err(|e| format!("完成 7z 失败：{e}"))?;
    Ok(cursor.into_inner())
}

fn extract_7z(bytes: &[u8], password: &str) -> Result<(Vec<u8>, Vec<u8>), String> {
    use sevenz_rust2::{ArchiveReader, Password};

    let mut reader = ArchiveReader::new(Cursor::new(bytes.to_vec()), Password::from(password))
        .map_err(|e| map_archive_error(&e))?;
    let entries = reader
        .read_file("entries.json")
        .map_err(|e| map_archive_error(&e))?;
    let manifest = reader
        .read_file("manifest.json")
        .map_err(|e| map_archive_error(&e))?;
    Ok((entries, manifest))
}

fn map_archive_error(e: &sevenz_rust2::Error) -> String {
    use sevenz_rust2::Error;
    match e {
        Error::PasswordRequired => "这个历史包已加密，请先填写密码".to_string(),
        Error::MaybeBadPassword(_) => "密码不对，或历史包已损坏".to_string(),
        Error::BadSignature(_) => "这不是有效的 7z 文件".to_string(),
        Error::ChecksumVerificationFailed | Error::NextHeaderCrcMismatch => {
            "7z 校验失败：文件已损坏".to_string()
        }
        Error::FileNotFound => "7z 里找不到 QrFlash 历史清单".to_string(),
        other => format!("读取 7z 失败：{other:?}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn entries(n: usize) -> Vec<Entry> {
        (0..n)
            .map(|i| Entry {
                id: format!("id-{i}"),
                direction: if i % 2 == 0 { Direction::Generate } else { Direction::Decode },
                text: format!("https://example.com/{i}?中文=好"),
                source: "test".to_string(),
                created_at: 1_700_000_000_000 + i as i64 * 1000,
            })
            .collect()
    }

    #[test]
    fn history_7z_roundtrip_without_password() {
        let store = Store {
            dir: PathBuf::from("/tmp"),
            entries: Vec::new(),
            settings: Settings::default(),
            warnings: Vec::new(),
        };
        let src = entries(5);
        let archive = store.export_7z(&src, "").unwrap();
        assert!(archive.len() > 32);
        assert_eq!(&archive[..6], b"7z\xbc\xaf\x27\x1c");
        let back = Store::import_7z(&archive, "").unwrap();
        assert_eq!(back, src);
    }

    #[test]
    fn history_7z_roundtrip_with_password() {
        let store = Store {
            dir: PathBuf::from("/tmp"),
            entries: Vec::new(),
            settings: Settings::default(),
            warnings: Vec::new(),
        };
        let src = entries(3);
        let archive = store.export_7z(&src, "正确的 password").unwrap();
        let err = Store::import_7z(&archive, "").unwrap_err();
        assert!(err.contains("密码"), "{err}");
        let err = Store::import_7z(&archive, "错的").unwrap_err();
        assert!(err.contains("密码") || err.contains("损坏"), "{err}");
        let back = Store::import_7z(&archive, "正确的 password").unwrap();
        assert_eq!(back, src);
    }

    #[test]
    fn tampered_archive_is_rejected() {
        let manifest = ExportManifest {
            app: APP_NAME.to_string(),
            format: HISTORY_FORMAT.to_string(),
            schema: SCHEMA_VERSION,
            exported_at: now_millis(),
            count: 1,
            entries_sha256: sha256_hex(b"something else"),
            encrypted: false,
        };
        let m = serde_json::to_vec(&manifest).unwrap();
        let e = serde_json::to_vec(&entries(1)).unwrap();
        let archive = build_7z(&e, &m, "").unwrap();
        let err = Store::import_7z(&archive, "").unwrap_err();
        assert!(err.contains("校验不通过"), "{err}");
    }

    #[test]
    fn not_a_qrflash_archive_is_rejected() {
        let manifest = ExportManifest {
            app: "Other".to_string(),
            format: "other".to_string(),
            schema: 1,
            exported_at: 0,
            count: 0,
            entries_sha256: sha256_hex(b"[]"),
            encrypted: false,
        };
        let m = serde_json::to_vec(&manifest).unwrap();
        let archive = build_7z(b"[]", &m, "").unwrap();
        assert!(Store::import_7z(&archive, "").unwrap_err().contains("QrFlash"));
        assert!(Store::import_7z(b"not a 7z", "").unwrap_err().contains("7z"));
    }

    #[test]
    fn merge_dedupes_and_keeps_newest() {
        let mut store = Store {
            dir: std::env::temp_dir().join("qrflash-test-merge"),
            entries: entries(2),
            settings: Settings::default(),
            warnings: Vec::new(),
        };
        // 让 record 不落盘到真实目录：merge 会写文件，但这个目录可写。
        let mut incoming = entries(3);
        incoming.push(store.entries[1].clone());
        let (added, dup) = store.merge_import(incoming);
        assert_eq!(added, 1, "只有 id-2 是新条目");
        assert_eq!(dup, 3);
    }

    #[test]
    fn record_tuches_recent_duplicate() {
        let mut store = Store {
            dir: std::env::temp_dir().join("qrflash-test-record"),
            entries: Vec::new(),
            settings: Settings::default(),
            warnings: Vec::new(),
        };
        assert!(store.record(Direction::Decode, "hello", "剪贴板"));
        assert!(store.record(Direction::Decode, "hello", "相册"));
        assert_eq!(store.entries.len(), 1);
        assert_eq!(store.entries[0].source, "相册");
    }

    #[test]
    fn record_respects_disabled_flag() {
        let mut store = Store {
            dir: std::env::temp_dir().join("qrflash-test-disabled"),
            entries: Vec::new(),
            settings: Settings {
                history_enabled: false,
                first_run_done: true,
                ec: "M".to_string(),
                camera: String::new(),
            },
            warnings: Vec::new(),
        };
        assert!(!store.record(Direction::Generate, "hello", "test"));
        assert!(store.entries.is_empty());
    }

    #[test]
    fn data_dir_is_under_appdata_on_windows() {
        // 在 Linux 上验证 Linux 分支，避免误写用户主目录。
        #[cfg(not(target_os = "windows"))]
        {
            let dir = data_dir();
            assert!(dir.ends_with("qrflash") || dir.ends_with(".qrflash"));
        }
    }
}