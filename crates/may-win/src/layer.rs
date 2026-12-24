//! Cửa sổ trong suốt theo từng điểm ảnh. Vùng trong suốt tự cho chuột xuyên qua.

use windows::Win32::Foundation::{COLORREF, HWND, POINT, SIZE};
use windows::Win32::Graphics::Gdi::*;
use windows::Win32::UI::WindowsAndMessaging::*;

pub struct Layer {
    pub hwnd: HWND,
    dc: HDC,
    bmp: HBITMAP,
    old: HGDIOBJ,
    bits: *mut u8,
    size: (i32, i32),
    pub pos: (i32, i32),
    pub shown: bool,
    /// Luôn nằm trên các cửa sổ khác.
    pub top: bool,
}

impl Layer {
    /// Bọc một cửa sổ đã tạo với kiểu WS_EX_LAYERED.
    pub fn new(hwnd: HWND, hide_from_capture: bool) -> Layer {
        unsafe {
            if hide_from_capture {
                // Windows 10 2004 trở lên. Máy cũ hơn thì Mây chỉ bị lọt vào ảnh chụp, không hỏng gì.
                let _ = SetWindowDisplayAffinity(hwnd, WDA_EXCLUDEFROMCAPTURE);
            }
            Layer {
                hwnd,
                dc: CreateCompatibleDC(None),
                bmp: HBITMAP::default(),
                old: HGDIOBJ::default(),
                bits: std::ptr::null_mut(),
                size: (0, 0),
                pos: (0, 0),
                shown: false,
                top: true,
            }
        }
    }

    fn fit(&mut self, w: i32, h: i32) -> bool {
        if self.size == (w, h) {
            return true;
        }
        self.free();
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
        unsafe {
            let mut bits = std::ptr::null_mut();
            let Ok(b) = CreateDIBSection(Some(self.dc), &bi, DIB_RGB_COLORS, &mut bits, None, 0) else { return false };
            self.old = SelectObject(self.dc, b.into());
            self.bmp = b;
            self.bits = bits.cast();
            self.size = (w, h);
        }
        true
    }

    fn free(&mut self) {
        if !self.bits.is_null() {
            unsafe {
                SelectObject(self.dc, self.old);
                let _ = DeleteObject(self.bmp.into());
            }
            self.bits = std::ptr::null_mut();
            self.size = (0, 0);
        }
    }

    /// Đưa ảnh BGRA nhân sẵn alpha lên màn hình.
    pub fn present(&mut self, px: &[u8], w: u32, h: u32, x: i32, y: i32, alpha: u8) {
        let (w, h) = (w as i32, h as i32);
        if px.len() != (w * h * 4) as usize || !self.fit(w, h) {
            return;
        }
        self.pos = (x, y);
        unsafe {
            self.bits.copy_from_nonoverlapping(px.as_ptr(), px.len());
            let blend = BLENDFUNCTION {
                BlendOp: AC_SRC_OVER as u8,
                BlendFlags: 0,
                SourceConstantAlpha: alpha,
                AlphaFormat: AC_SRC_ALPHA as u8,
            };
            let _ = UpdateLayeredWindow(
                self.hwnd,
                None,
                Some(&POINT { x, y }),
                Some(&SIZE { cx: w, cy: h }),
                Some(self.dc),
                Some(&POINT { x: 0, y: 0 }),
                COLORREF(0),
                Some(&blend),
                ULW_ALPHA,
            );
        }
        self.show();
    }

    pub fn move_to(&mut self, x: i32, y: i32) {
        self.pos = (x, y);
        unsafe {
            let _ = SetWindowPos(self.hwnd, None, x, y, 0, 0, SWP_NOSIZE | SWP_NOZORDER | SWP_NOACTIVATE);
        }
    }

    pub fn show(&mut self) {
        if !self.shown {
            self.shown = true;
            unsafe {
                let _ = SetWindowPos(
                    self.hwnd,
                    Some(if self.top { HWND_TOPMOST } else { HWND_TOP }),
                    0,
                    0,
                    0,
                    0,
                    SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_SHOWWINDOW,
                );
            }
        }
    }

    pub fn hide(&mut self) {
        if self.shown {
            self.shown = false;
            unsafe {
                let _ = ShowWindow(self.hwnd, SW_HIDE);
            }
            self.free();
        }
    }
}

impl Drop for Layer {
    fn drop(&mut self) {
        self.free();
        unsafe {
            let _ = DeleteDC(self.dc);
            let _ = DestroyWindow(self.hwnd);
        }
    }
}

/// Cho chuột đi xuyên qua cả cửa sổ, dùng khi Mây bấm thứ nằm dưới chính nó.
pub fn set_through(hwnd: HWND, on: bool) {
    unsafe {
        let ex = GetWindowLongPtrW(hwnd, GWL_EXSTYLE);
        let flag = WS_EX_TRANSPARENT.0 as isize;
        let new = if on { ex | flag } else { ex & !flag };
        if new != ex {
            SetWindowLongPtrW(hwnd, GWL_EXSTYLE, new);
        }
    }
}

/// Biểu tượng cho khay hệ thống từ ảnh BGRA nhân sẵn alpha.
pub fn icon(px: &[u8], w: i32, h: i32) -> Option<HICON> {
    unsafe {
        let color = CreateBitmap(w, h, 1, 32, Some(px.as_ptr().cast()));
        let mask = CreateBitmap(w, h, 1, 1, None);
        let ii = ICONINFO { fIcon: true.into(), xHotspot: 0, yHotspot: 0, hbmMask: mask, hbmColor: color };
        let i = CreateIconIndirect(&ii).ok();
        let _ = DeleteObject(color.into());
        let _ = DeleteObject(mask.into());
        i
    }
}
