//! Cấu hình và nhật ký trong %APPDATA%\May.

use base64::Engine;
use base64::engine::general_purpose::STANDARD as B64;
use may_core::config::Config;
use may_win::sys;
use std::io::Write;
use std::path::PathBuf;
use std::sync::Mutex;

pub fn dir() -> PathBuf {
    let base = std::env::var_os("APPDATA").map(PathBuf::from).unwrap_or_else(std::env::temp_dir);
    base.join("May")
}

pub fn load() -> Config {
    std::fs::read_to_string(dir().join("config.json")).map(|s| Config::from_json(&s)).unwrap_or_default()
}

/// Ghi ra tệp tạm rồi đổi tên, để mất điện giữa chừng cũng không hỏng cấu hình.
pub fn save(c: &Config) {
    let d = dir();
    let _ = std::fs::create_dir_all(&d);
    let tmp = d.join("config.tmp");
    if std::fs::write(&tmp, c.to_json()).is_ok() {
        let _ = std::fs::rename(tmp, d.join("config.json"));
    }
}

pub fn key(c: &Config) -> Option<String> {
    let raw = sys::unseal(&B64.decode(&c.key_sealed).ok()?)?;
    String::from_utf8(raw).ok().filter(|k| !k.is_empty())
}

pub fn set_key(c: &mut Config, key: &str) -> bool {
    match sys::seal(key.as_bytes()) {
        Some(s) => {
            c.key_sealed = B64.encode(s);
            true
        }
        None => false,
    }
}

pub fn log_path() -> PathBuf {
    dir().join("nhat-ky.txt")
}

/// Nhật ký chỉ nằm trên máy, tối đa khoảng 1 MB, không bao giờ chứa khóa.
pub fn start_log() {
    let _ = std::fs::create_dir_all(dir());
    let p = log_path();
    if std::fs::metadata(&p).is_ok_and(|m| m.len() > 1_000_000) {
        let _ = std::fs::rename(&p, dir().join("nhat-ky-cu.txt"));
    }
    let Ok(f) = std::fs::OpenOptions::new().create(true).append(true).open(p) else { return };
    let f = Mutex::new(f);
    let t = std::time::Instant::now();
    may_core::log::set(move |s| {
        if let Ok(mut f) = f.lock() {
            let _ = writeln!(f, "{:9.3} {s}", t.elapsed().as_secs_f32());
        }
    });
}
