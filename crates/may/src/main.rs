//! Mây: trợ lý điều khiển máy tính Windows bằng lời nói hoặc chữ.
#![cfg_attr(windows, windows_subsystem = "windows")]

#[cfg(windows)]
mod app;
#[cfg(windows)]
mod hands;
#[cfg(windows)]
mod store;
#[cfg(windows)]
mod win;

#[cfg(windows)]
fn main() {
    app::run();
}

#[cfg(not(windows))]
fn main() {
    eprintln!("Mây chỉ chạy trên Windows 10 trở lên. Trên Linux hãy dùng `may-sim` để thử động cơ.");
}
