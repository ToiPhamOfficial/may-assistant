//! Các thứ lặt vặt của hệ thống: âm lượng, mã hóa khóa, sổ đăng ký, khay nhớ tạm, nền sáng tối.

use crate::wide;
use windows::Win32::Foundation::{ERROR_SUCCESS, HGLOBAL, HLOCAL, HWND, LocalFree};
use windows::Win32::Media::Audio::Endpoints::IAudioEndpointVolume;
use windows::Win32::Media::Audio::{IMMDeviceEnumerator, MMDeviceEnumerator, eMultimedia, eRender};
use windows::Win32::Security::Cryptography::*;
use windows::Win32::System::Com::{CLSCTX_ALL, CoCreateInstance};
use windows::Win32::System::DataExchange::*;
use windows::Win32::System::Memory::*;
use windows::Win32::System::Ole::CF_UNICODETEXT;
use windows::Win32::System::Registry::*;
use windows::core::{PCWSTR, w};

fn endpoint() -> windows::core::Result<IAudioEndpointVolume> {
    crate::com();
    unsafe {
        let e: IMMDeviceEnumerator = CoCreateInstance(&MMDeviceEnumerator, None, CLSCTX_ALL)?;
        e.GetDefaultAudioEndpoint(eRender, eMultimedia)?.Activate(CLSCTX_ALL, None)
    }
}

/// Âm lượng máy, từ 0 đến 1.
pub fn volume() -> Result<f32, String> {
    endpoint().and_then(|v| unsafe { v.GetMasterVolumeLevelScalar() }).map_err(crate::err("không thấy loa"))
}

pub fn set_volume(v: f32) -> Result<(), String> {
    let v = v.clamp(0.0, 1.0);
    endpoint()
        .and_then(|e| unsafe {
            e.SetMasterVolumeLevelScalar(v, std::ptr::null())?;
            e.SetMute(v == 0.0, std::ptr::null())
        })
        .map_err(crate::err("không chỉnh được âm lượng"))
}

pub fn muted() -> Option<bool> {
    endpoint().and_then(|v| unsafe { v.GetMute() }).ok().map(|b| b.as_bool())
}

pub fn set_muted(on: bool) -> Result<(), String> {
    endpoint().and_then(|e| unsafe { e.SetMute(on, std::ptr::null()) }).map_err(crate::err("không chỉnh được âm thanh"))
}

fn blob(d: &[u8]) -> CRYPT_INTEGER_BLOB {
    CRYPT_INTEGER_BLOB { cbData: d.len() as u32, pbData: d.as_ptr().cast_mut() }
}

unsafe fn take(out: CRYPT_INTEGER_BLOB) -> Vec<u8> {
    unsafe {
        let v = std::slice::from_raw_parts(out.pbData, out.cbData as usize).to_vec();
        LocalFree(Some(HLOCAL(out.pbData.cast())));
        v
    }
}

/// Mã hóa bằng tài khoản Windows hiện tại. Máy khác hay người khác không mở được.
pub fn seal(plain: &[u8]) -> Option<Vec<u8>> {
    let mut out = CRYPT_INTEGER_BLOB::default();
    unsafe {
        CryptProtectData(&blob(plain), None, None, None, None, CRYPTPROTECT_UI_FORBIDDEN, &mut out).ok()?;
        Some(take(out))
    }
}

pub fn unseal(sealed: &[u8]) -> Option<Vec<u8>> {
    let mut out = CRYPT_INTEGER_BLOB::default();
    unsafe {
        CryptUnprotectData(&blob(sealed), None, None, None, None, CRYPTPROTECT_UI_FORBIDDEN, &mut out).ok()?;
        Some(take(out))
    }
}

/// Windows đang dùng nền tối cho ứng dụng.
pub fn dark_mode() -> bool {
    let (mut v, mut n) = (1u32, 4u32);
    let r = unsafe {
        RegGetValueW(
            HKEY_CURRENT_USER,
            w!("Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize"),
            w!("AppsUseLightTheme"),
            RRF_RT_REG_DWORD,
            None,
            Some((&raw mut v).cast()),
            Some(&mut n),
        )
    };
    r == ERROR_SUCCESS && v == 0
}

const RUN: PCWSTR = w!("Software\\Microsoft\\Windows\\CurrentVersion\\Run");

pub fn set_autostart(on: bool) -> Result<(), String> {
    unsafe {
        if !on {
            let _ = RegDeleteKeyValueW(HKEY_CURRENT_USER, RUN, w!("May"));
            return Ok(());
        }
        let exe = std::env::current_exe().map_err(|e| e.to_string())?;
        let v = wide(&format!("\"{}\" --an", exe.display()));
        let r =
            RegSetKeyValueW(HKEY_CURRENT_USER, RUN, w!("May"), REG_SZ.0, Some(v.as_ptr().cast()), (v.len() * 2) as u32);
        if r == ERROR_SUCCESS { Ok(()) } else { Err("không ghi được mục khởi động".into()) }
    }
}

pub fn clipboard(owner: HWND) -> Option<String> {
    unsafe {
        OpenClipboard(Some(owner)).ok()?;
        let s = GetClipboardData(CF_UNICODETEXT.0 as u32).ok().and_then(|h| {
            let g = HGLOBAL(h.0);
            let p = GlobalLock(g).cast::<u16>();
            if p.is_null() {
                return None;
            }
            let max = GlobalSize(g) / 2;
            let n = (0..max).take_while(|i| *p.add(*i) != 0).count();
            let s = String::from_utf16_lossy(std::slice::from_raw_parts(p, n));
            let _ = GlobalUnlock(g);
            Some(s)
        });
        let _ = CloseClipboard();
        s
    }
}

pub fn set_clipboard(owner: HWND, s: &str) {
    unsafe {
        if OpenClipboard(Some(owner)).is_err() {
            return;
        }
        let _ = EmptyClipboard();
        let v = wide(s);
        if let Ok(g) = GlobalAlloc(GMEM_MOVEABLE, v.len() * 2) {
            let p = GlobalLock(g).cast::<u16>();
            if !p.is_null() {
                p.copy_from_nonoverlapping(v.as_ptr(), v.len());
                let _ = GlobalUnlock(g);
                let _ = SetClipboardData(CF_UNICODETEXT.0 as u32, Some(windows::Win32::Foundation::HANDLE(g.0)));
            }
        }
        let _ = CloseClipboard();
    }
}
