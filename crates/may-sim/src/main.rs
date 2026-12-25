//! Chạy một yêu cầu với Gemini thật trên màn hình X11 (ví dụ Xvfb) rồi in nhật ký có mốc thời gian.
//! `GEMINI_API_KEY=... DISPLAY=:9 may-sim "mở notepad rồi gõ xin chào"`. Nhiều tham số là nhiều câu nối tiếp nhau, tên tệp `.wav` hay `.pcm` là câu nói.
//! `do-dac/man-hinh.sh` dựng sẵn màn hình ảo và các ứng dụng giả.

#[cfg(target_os = "linux")]
mod x11;

#[cfg(target_os = "linux")]
fn main() {
    x11::main();
}

#[cfg(not(target_os = "linux"))]
fn main() {
    eprintln!("may-sim chỉ chạy trên Linux.");
}
