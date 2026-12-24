//! Chụp màn hình bằng GDI. Nhẹ, chạy trên mọi máy, và bỏ qua cửa sổ của Mây nhờ cờ WDA_EXCLUDEFROMCAPTURE.

use may_core::frame;
use may_core::geom::{Rect, Thumb};
use std::sync::Mutex;
use windows::Win32::Foundation::{HWND, POINT, RECT};
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::UI::WindowsAndMessaging::{GetCursorPos, GetForegroundWindow};

pub fn rect(r: RECT) -> Rect {
    Rect { x: r.left, y: r.top, w: r.right - r.left, h: r.bottom - r.top }
}

/// Bộ nhớ ảnh dùng lại giữa các lần chụp.
struct Dib {
    dc: HDC,
    bmp: HBITMAP,
    old: HGDIOBJ,
    bits: *mut u8,
    w: i32,
    h: i32,
}

unsafe impl Send for Dib {}

impl Dib {
    fn new(w: i32, h: i32) -> Option<Dib> {
        unsafe {
            let dc = CreateCompatibleDC(None);
            let bi = BITMAPINFO {
                bmiHeader: BITMAPINFOHEADER {
                    biSize: size_of::<BITMAPINFOHEADER>() as u32,
                    biWidth: w,
                    biHeight: -h,
                    biPlanes: 1,
                    biBitCount: 32,
                    ..Default::default()
                },
                ..Default::default()
            };
            let mut bits = std::ptr::null_mut();
            let Ok(bmp) = CreateDIBSection(Some(dc), &bi, DIB_RGB_COLORS, &mut bits, None, 0) else {
                let _ = DeleteDC(dc);
                return None;
            };
            let old = SelectObject(dc, bmp.into());
            Some(Dib { dc, bmp, old, bits: bits.cast(), w, h })
        }
    }
    fn pixels(&self) -> &[u8] {
        unsafe { std::slice::from_raw_parts(self.bits, (self.w * self.h * 4) as usize) }
    }
}

impl Drop for Dib {
    fn drop(&mut self) {
        unsafe {
            SelectObject(self.dc, self.old);
            let _ = DeleteObject(self.bmp.into());
            let _ = DeleteDC(self.dc);
        }
    }
}

#[derive(Default)]
pub struct Screen(Mutex<Option<Dib>>);

/// Màn hình đang chứa cửa sổ người dùng làm việc. Không có thì lấy màn hình có con trỏ.
pub fn active_monitor() -> HMONITOR {
    unsafe {
        let w = GetForegroundWindow();
        if !w.is_invalid() && w != desktop_window() {
            return MonitorFromWindow(w, MONITOR_DEFAULTTOPRIMARY);
        }
        let mut p = POINT::default();
        let _ = GetCursorPos(&mut p);
        MonitorFromPoint(p, MONITOR_DEFAULTTOPRIMARY)
    }
}

fn desktop_window() -> HWND {
    unsafe { windows::Win32::UI::WindowsAndMessaging::GetDesktopWindow() }
}

/// Toàn bộ vùng màn hình và vùng làm việc (trừ thanh tác vụ).
pub fn monitor_rects(m: HMONITOR) -> (Rect, Rect) {
    let mut mi = MONITORINFO { cbSize: size_of::<MONITORINFO>() as u32, ..Default::default() };
    let _ = unsafe { GetMonitorInfoW(m, &mut mi) };
    (rect(mi.rcMonitor), rect(mi.rcWork))
}

impl Screen {
    fn grab<T>(&self, area: Rect, f: impl FnOnce(&[u8]) -> Option<T>) -> Result<T, String> {
        let mut g = self.0.lock().unwrap();
        if g.as_ref().is_none_or(|d| d.w != area.w || d.h != area.h) {
            *g = None;
            *g = Dib::new(area.w.max(1), area.h.max(1));
        }
        let d = g.as_ref().ok_or("không cấp phát được ảnh màn hình")?;
        unsafe {
            let src = GetDC(None);
            let r = BitBlt(d.dc, 0, 0, area.w, area.h, Some(src), area.x, area.y, SRCCOPY);
            let _ = GdiFlush();
            ReleaseDC(None, src);
            r.map_err(crate::err("không chụp được màn hình"))?;
        }
        f(d.pixels()).ok_or_else(|| "không nén được ảnh màn hình".to_string())
    }

    pub fn shot(&self) -> Result<(frame::Frame, Rect), String> {
        let (area, _) = monitor_rects(active_monitor());
        self.grab(area, |px| frame::encode(px, area.w as u32, area.h as u32)).map(|f| (f, area))
    }

    /// `area` cố định theo ảnh gần nhất để hai lần so sánh luôn cùng một màn hình.
    pub fn thumb(&self, area: Rect) -> Result<Thumb, String> {
        self.grab(area, |px| frame::thumb(px, area.w as u32, area.h as u32))
    }

    /// Trả lại bộ nhớ khi rảnh.
    pub fn release(&self) {
        *self.0.lock().unwrap() = None;
    }
}
