//! Lớp Windows: chụp màn hình, chuột phím, đọc giao diện, ứng dụng, cửa sổ, âm thanh.
#![cfg(windows)]

pub mod apps;
pub mod audio;
pub mod desk;
pub mod input;
pub mod layer;
pub mod screen;
pub mod sys;
pub mod uia;
pub mod wins;

use windows::Win32::System::Com::{COINIT_MULTITHREADED, CoInitializeEx};

/// Chuỗi UTF-16 kết thúc bằng 0 cho API Windows.
pub fn wide(s: &str) -> Vec<u16> {
    s.encode_utf16().chain([0]).collect()
}

/// Bật COM cho luồng hiện tại. Gọi nhiều lần không sao.
pub fn com() {
    let _ = unsafe { CoInitializeEx(None, COINIT_MULTITHREADED) };
}

/// Lỗi Windows viết gọn cho nhật ký.
pub fn err(what: &str) -> impl FnOnce(windows::core::Error) -> String {
    let what = what.to_string();
    move |e| format!("{what}: {} (0x{:08X})", e.message(), e.code().0)
}
