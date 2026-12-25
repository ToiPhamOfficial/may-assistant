//! Cửa sổ của các ứng dụng khác.

use may_core::action::WindowOp;
use may_core::text::fold;
use windows::Win32::Foundation::{CloseHandle, HWND, LPARAM, WPARAM};
use windows::Win32::Graphics::Dwm::{DWMWA_CLOAKED, DwmGetWindowAttribute};
use windows::Win32::System::Threading::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{BOOL, PWSTR};

pub fn title(w: HWND) -> String {
    let mut b = [0u16; 300];
    let n = unsafe { GetWindowTextW(w, &mut b) }.max(0) as usize;
    String::from_utf16_lossy(&b[..n])
}

pub fn class(w: HWND) -> String {
    let mut b = [0u16; 128];
    let n = unsafe { GetClassNameW(w, &mut b) }.max(0) as usize;
    String::from_utf16_lossy(&b[..n])
}

/// Tên tệp chương trình sở hữu cửa sổ, ví dụ "chrome.exe".
pub fn process(w: HWND) -> String {
    unsafe {
        let mut pid = 0;
        GetWindowThreadProcessId(w, Some(&mut pid));
        let Ok(h) = OpenProcess(PROCESS_QUERY_LIMITED_INFORMATION, false, pid) else { return String::new() };
        let mut b = [0u16; 600];
        let mut n = b.len() as u32;
        let ok = QueryFullProcessImageNameW(h, PROCESS_NAME_WIN32, PWSTR(b.as_mut_ptr()), &mut n).is_ok();
        let _ = CloseHandle(h);
        if !ok {
            return String::new();
        }
        String::from_utf16_lossy(&b[..n as usize]).rsplit('\\').next().unwrap_or_default().to_lowercase()
    }
}

/// Cửa sổ thuộc về chính Mây.
pub fn mine(w: HWND) -> bool {
    let mut pid = 0;
    unsafe {
        GetWindowThreadProcessId(w, Some(&mut pid));
        pid == GetCurrentProcessId()
    }
}

fn normal(w: HWND) -> bool {
    unsafe {
        if !IsWindowVisible(w).as_bool() || mine(w) {
            return false;
        }
        let ex = GetWindowLongPtrW(w, GWL_EXSTYLE) as u32;
        if ex & WS_EX_TOOLWINDOW.0 != 0 || GetWindowTextLengthW(w) == 0 {
            return false;
        }
        let mut cloaked = 0u32;
        let _ = DwmGetWindowAttribute(w, DWMWA_CLOAKED, (&raw mut cloaked).cast(), 4);
        cloaked == 0 && !matches!(class(w).as_str(), "Progman" | "WorkerW" | "Shell_TrayWnd")
    }
}

/// Cửa sổ đang mở, cái trên cùng đứng trước.
pub fn list() -> Vec<HWND> {
    unsafe extern "system" fn each(w: HWND, p: LPARAM) -> BOOL {
        if normal(w) {
            unsafe { (*(p.0 as *mut Vec<HWND>)).push(w) };
        }
        true.into()
    }
    let mut v: Vec<HWND> = vec![];
    let _ = unsafe { EnumWindows(Some(each), LPARAM(&raw mut v as isize)) };
    v
}

/// Tìm theo tiêu đề hoặc tên chương trình. Để trống thì lấy cửa sổ đang dùng.
pub fn find(title_like: &str) -> Option<HWND> {
    let want = fold(title_like);
    let all = list();
    if want.trim().is_empty() {
        let fg = unsafe { GetForegroundWindow() };
        return if !fg.is_invalid() && normal(fg) { Some(fg) } else { all.first().copied() };
    }
    let words: Vec<&str> = want.split_whitespace().collect();
    let names: Vec<String> = all.iter().map(|w| fold(&format!("{} {}", title(*w), process(*w)))).collect();
    names
        .iter()
        .position(|n| n.contains(&want))
        .or_else(|| names.iter().position(|n| words.iter().all(|w| n.contains(w))))
        .map(|i| all[i])
}

/// Cửa sổ còn đó và người dùng nhìn thấy được.
pub fn usable(w: HWND) -> bool {
    unsafe { IsWindow(Some(w)) }.as_bool() && normal(w)
}

/// Cửa sổ có phải của ứng dụng tên này không, xét theo tiêu đề và tên chương trình.
pub fn belongs(w: HWND, app: &str) -> bool {
    named(&fold(&format!("{} {}", title(w), process(w))), app)
}

fn named(window: &str, app: &str) -> bool {
    let app = fold(app);
    let words = app.split(|c: char| !c.is_alphanumeric());
    // Tên hãng không nói lên đó là ứng dụng nào.
    let mut own =
        words.filter(|t| t.len() > 1 && !["microsoft", "google", "desktop", "app", "exe"].contains(t)).peekable();
    own.peek().is_some() && own.all(|t| window.contains(t))
}

pub fn browser(w: HWND) -> bool {
    const NAMES: [&str; 9] = [
        "msedge.exe",
        "chrome.exe",
        "firefox.exe",
        "browser.exe",
        "brave.exe",
        "opera.exe",
        "vivaldi.exe",
        "arc.exe",
        "zen.exe",
    ];
    !w.is_invalid() && NAMES.contains(&process(w).as_str())
}

/// Windows chỉ cho chương trình vừa nhận thao tác được đưa cửa sổ lên trước. Một cú nhích chuột 0 pixel là đủ.
pub fn claim() {
    let _ = crate::input::nudge();
}

/// Đưa cửa sổ lên trước, kể cả khi Windows đang chặn việc giành quyền.
pub fn focus(w: HWND) -> bool {
    unsafe {
        if IsIconic(w).as_bool() {
            let _ = ShowWindow(w, SW_RESTORE);
        }
        if GetForegroundWindow() == w || SetForegroundWindow(w).as_bool() && GetForegroundWindow() == w {
            return true;
        }
        claim();
        if SetForegroundWindow(w).as_bool() && GetForegroundWindow() == w {
            return true;
        }
        let me = GetCurrentThreadId();
        let other = GetWindowThreadProcessId(GetForegroundWindow(), None);
        let joined = other != 0 && other != me && AttachThreadInput(me, other, true).as_bool();
        let _ = BringWindowToTop(w);
        let _ = SetForegroundWindow(w);
        if joined {
            let _ = AttachThreadInput(me, other, false);
        }
        GetForegroundWindow() == w
    }
}

pub fn act(op: WindowOp, title_like: &str) -> Result<(), String> {
    if op == WindowOp::ShowDesktop {
        return crate::input::keys(&may_core::keys::Combo::parse("win+d").unwrap(), 1);
    }
    let w = find(title_like).ok_or("không có cửa sổ nào như vậy đang mở")?;
    unsafe {
        match op {
            WindowOp::Minimize => {
                let _ = ShowWindowAsync(w, SW_MINIMIZE);
            }
            WindowOp::Maximize => {
                focus(w);
                let _ = ShowWindowAsync(w, SW_MAXIMIZE);
            }
            WindowOp::Restore => {
                let _ = ShowWindowAsync(w, SW_RESTORE);
                focus(w);
            }
            WindowOp::Close => {
                // Ứng dụng vẫn tự hỏi lưu tệp như khi bấm nút đóng.
                PostMessageW(Some(w), WM_CLOSE, WPARAM(0), LPARAM(0)).map_err(crate::err("không đóng được cửa sổ"))?;
            }
            WindowOp::ShowDesktop => {}
        }
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn nhan_ra_cua_so_cua_ung_dung() {
        assert!(named("untitled - notepad notepad.exe", "Notepad"));
        assert!(named("zalo zalo.exe", "Zalo"));
        assert!(named("telegram (12) telegram.exe", "Telegram Desktop"));
        assert!(named("the moi - google chrome chrome.exe", "Google Chrome"));
        assert!(named("tep 1 va 3 trang khac - microsoft edge msedge.exe", "Microsoft Edge"));
        assert!(!named("google drive - firefox firefox.exe", "Google Chrome"));
        assert!(!named("bat ky.txt - notepad notepad.exe", "Microsoft"));
    }
}
