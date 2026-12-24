//! Phần chạm trực tiếp vào cửa sổ Windows. Hàm nhận tin chỉ xếp sự kiện vào hàng đợi, không xử lý tại chỗ,
//! nên không bao giờ bị gọi lồng nhau.

use may_core::keys::{Combo, Key};
use may_win::input::vk;
use may_win::wide;
use std::cell::RefCell;
use std::sync::atomic::{AtomicU8, Ordering};
use windows::Win32::Foundation::*;
use windows::Win32::Graphics::Gdi::{HMONITOR, MONITOR_DEFAULTTONEAREST, MonitorFromPoint};
use windows::Win32::System::LibraryLoader::GetModuleHandleW;
use windows::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
use windows::Win32::UI::Input::Ime::*;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::Input::*;
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{PCWSTR, w};

pub const CLASS: PCWSTR = w!("MayAssistant");
/// Bản mở lần hai gửi tin này để gọi bản đang chạy.
pub const CALL: u32 = WM_APP + 2;
const TRAY: u32 = WM_APP + 3;
const WM_MOUSELEAVE: u32 = 0x02A3;

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Mouse {
    Down,
    Up,
    Move,
    Leave,
}

#[derive(Clone, Debug)]
pub enum Ev {
    Key {
        hwnd: HWND,
        vk: u16,
    },
    Char {
        hwnd: HWND,
        c: char,
    },
    Mouse {
        hwnd: HWND,
        kind: Mouse,
        x: i32,
        y: i32,
    },
    Focus {
        hwnd: HWND,
        on: bool,
    },
    Hotkey(i32),
    TrayClick,
    TrayMenu,
    /// Người dùng tự chạm chuột hay phím trong lúc Mây đang làm.
    Touched,
    Esc,
    Call,
    Display,
    Close(HWND),
    Quit,
    TaskbarBack,
}

thread_local! {
    static QUEUE: RefCell<Vec<Ev>> = const { RefCell::new(vec![]) };
    static HIGH: RefCell<u16> = const { RefCell::new(0) };
    static MOVED: RefCell<i32> = const { RefCell::new(0) };
}

/// 0 mũi tên, 1 bàn tay, 2 dấu nhắc chữ.
pub static CURSOR: AtomicU8 = AtomicU8::new(0);

fn push(e: Ev) {
    QUEUE.with(|q| q.borrow_mut().push(e));
}

pub fn events() -> Vec<Ev> {
    QUEUE.with(|q| std::mem::take(&mut *q.borrow_mut()))
}

unsafe extern "system" fn proc(hwnd: HWND, msg: u32, wp: WPARAM, lp: LPARAM) -> LRESULT {
    let xy = || ((lp.0 & 0xFFFF) as i16 as i32, (lp.0 >> 16 & 0xFFFF) as i16 as i32);
    let zero = LRESULT(0);
    match msg {
        WM_KEYDOWN | WM_SYSKEYDOWN => {
            push(Ev::Key { hwnd, vk: wp.0 as u16 });
            if msg == WM_KEYDOWN {
                return zero;
            }
        }
        WM_CHAR => {
            let u = wp.0 as u16;
            HIGH.with(|h| {
                let hi = std::mem::take(&mut *h.borrow_mut());
                if (0xD800..0xDC00).contains(&u) {
                    *h.borrow_mut() = u;
                } else if let Some(Ok(c)) = char::decode_utf16(if hi != 0 { vec![hi, u] } else { vec![u] }).next()
                    && !c.is_control()
                {
                    push(Ev::Char { hwnd, c });
                }
            });
            return zero;
        }
        WM_LBUTTONDOWN | WM_LBUTTONDBLCLK => {
            let (x, y) = xy();
            unsafe { SetCapture(hwnd) };
            push(Ev::Mouse { hwnd, kind: Mouse::Down, x, y });
            return zero;
        }
        WM_LBUTTONUP => {
            let (x, y) = xy();
            let _ = unsafe { ReleaseCapture() };
            push(Ev::Mouse { hwnd, kind: Mouse::Up, x, y });
            return zero;
        }
        WM_MOUSEMOVE => {
            let (x, y) = xy();
            let mut t = TRACKMOUSEEVENT {
                cbSize: size_of::<TRACKMOUSEEVENT>() as u32,
                dwFlags: TME_LEAVE,
                hwndTrack: hwnd,
                dwHoverTime: 0,
            };
            let _ = unsafe { TrackMouseEvent(&mut t) };
            push(Ev::Mouse { hwnd, kind: Mouse::Move, x, y });
            return zero;
        }
        WM_MOUSELEAVE => {
            push(Ev::Mouse { hwnd, kind: Mouse::Leave, x: -1, y: -1 });
            return zero;
        }
        WM_SETCURSOR => {
            let id = match CURSOR.load(Ordering::Relaxed) {
                1 => IDC_HAND,
                2 => IDC_IBEAM,
                _ => IDC_ARROW,
            };
            unsafe { SetCursor(LoadCursorW(None, id).ok()) };
            return LRESULT(1);
        }
        WM_SETFOCUS => push(Ev::Focus { hwnd, on: true }),
        WM_KILLFOCUS => push(Ev::Focus { hwnd, on: false }),
        WM_HOTKEY => push(Ev::Hotkey(wp.0 as i32)),
        WM_INPUT => raw(lp),
        WM_DISPLAYCHANGE | WM_DPICHANGED => push(Ev::Display),
        WM_CLOSE => {
            push(Ev::Close(hwnd));
            return zero;
        }
        WM_ENDSESSION if wp.0 != 0 => push(Ev::Quit),
        CALL => push(Ev::Call),
        TRAY => match lp.0 as u32 & 0xFFFF {
            WM_LBUTTONUP => push(Ev::TrayClick),
            WM_RBUTTONUP | WM_CONTEXTMENU => push(Ev::TrayMenu),
            _ => {}
        },
        m if m == taskbar_created() => push(Ev::TaskbarBack),
        _ => {}
    }
    unsafe { DefWindowProcW(hwnd, msg, wp, lp) }
}

fn taskbar_created() -> u32 {
    static M: std::sync::OnceLock<u32> = std::sync::OnceLock::new();
    *M.get_or_init(|| unsafe { RegisterWindowMessageW(w!("TaskbarCreated")) })
}

pub fn register() {
    unsafe {
        let h: HINSTANCE = GetModuleHandleW(None).unwrap_or_default().into();
        let c = WNDCLASSEXW {
            cbSize: size_of::<WNDCLASSEXW>() as u32,
            style: CS_DBLCLKS,
            lpfnWndProc: Some(proc),
            hInstance: h,
            hIcon: LoadIconW(Some(h), PCWSTR(std::ptr::without_provenance(1))).unwrap_or_default(),
            lpszClassName: CLASS,
            ..Default::default()
        };
        RegisterClassExW(&c);
        taskbar_created();
    }
}

pub fn window(title: &str, ex: WINDOW_EX_STYLE) -> HWND {
    let t = wide(title);
    unsafe {
        let h: HINSTANCE = GetModuleHandleW(None).unwrap_or_default().into();
        CreateWindowExW(ex | WS_EX_LAYERED, CLASS, PCWSTR(t.as_ptr()), WS_POPUP, 0, 0, 1, 1, None, None, Some(h), None)
            .unwrap_or_default()
    }
}

/// Tỷ lệ phóng của màn hình chứa điểm này.
pub fn scale_at(x: i32, y: i32) -> (f32, HMONITOR) {
    unsafe {
        let m = MonitorFromPoint(POINT { x, y }, MONITOR_DEFAULTTONEAREST);
        let (mut dx, mut dy) = (96, 96);
        let _ = GetDpiForMonitor(m, MDT_EFFECTIVE_DPI, &mut dx, &mut dy);
        (dx as f32 / 96.0, m)
    }
}

pub fn cursor() -> (i32, i32) {
    let mut p = POINT::default();
    let _ = unsafe { GetCursorPos(&mut p) };
    (p.x, p.y)
}

pub fn key_down(v: VIRTUAL_KEY) -> bool {
    unsafe { GetKeyState(v.0 as i32) < 0 }
}

/// Đăng ký phím tắt toàn máy. Trả về false nếu ứng dụng khác đã giữ tổ hợp đó.
pub fn hotkey(hwnd: HWND, id: i32, combo: &str) -> bool {
    let _ = unsafe { UnregisterHotKey(Some(hwnd), id) };
    let Some(c) = Combo::parse(combo) else { return false };
    let mut m = MOD_NOREPEAT;
    let mut main = None;
    for k in c.0 {
        match k {
            Key::Ctrl => m |= MOD_CONTROL,
            Key::Shift => m |= MOD_SHIFT,
            Key::Alt => m |= MOD_ALT,
            Key::Win => m |= MOD_WIN,
            k => main = vk(k),
        }
    }
    let Some((v, _)) = main else { return false };
    unsafe { RegisterHotKey(Some(hwnd), id, m, v as u32) }.is_ok()
}

pub fn unhotkey(hwnd: HWND, id: i32) {
    let _ = unsafe { UnregisterHotKey(Some(hwnd), id) };
}

/// Tên tổ hợp phím đang giữ, dùng khi người dùng chọn phím tắt mới.
pub fn combo_name(v: u16) -> Option<String> {
    let k = VIRTUAL_KEY(v);
    if [VK_CONTROL, VK_SHIFT, VK_MENU, VK_LWIN, VK_RWIN].contains(&k) {
        return None;
    }
    let main = match k {
        VK_SPACE => "space".to_string(),
        VK_RETURN => "enter".into(),
        VK_TAB => "tab".into(),
        VK_INSERT => "insert".into(),
        VK_HOME => "home".into(),
        VK_END => "end".into(),
        _ if (VK_F1.0..=VK_F24.0).contains(&v) => format!("f{}", v - VK_F1.0 + 1),
        _ if (0x30..=0x5A).contains(&v) => (v as u8 as char).to_ascii_lowercase().to_string(),
        _ => return None,
    };
    let mut s = String::new();
    for (m, n) in [(VK_CONTROL, "ctrl+"), (VK_SHIFT, "shift+"), (VK_MENU, "alt+"), (VK_LWIN, "win+")] {
        if key_down(m) {
            s += n;
        }
    }
    // Phím chữ đứng một mình thì không làm phím tắt được, sẽ mất luôn phím đó.
    if s.is_empty() && !main.starts_with('f') || s == "shift+" && main.len() == 1 {
        return None;
    }
    Some(s + &main)
}

/// Theo dõi chuột phím thật, chỉ bật trong lúc Mây đang làm việc.
pub fn watch(hwnd: HWND, on: bool) {
    let dev = |usage| RAWINPUTDEVICE {
        usUsagePage: 1,
        usUsage: usage,
        dwFlags: if on { RIDEV_INPUTSINK } else { RIDEV_REMOVE },
        hwndTarget: if on { hwnd } else { HWND::default() },
    };
    let _ = unsafe { RegisterRawInputDevices(&[dev(2), dev(6)], size_of::<RAWINPUTDEVICE>() as u32) };
}

fn raw(lp: LPARAM) {
    let mut r = RAWINPUT::default();
    let mut n = size_of::<RAWINPUT>() as u32;
    let got = unsafe {
        GetRawInputData(
            HRAWINPUT(lp.0 as *mut _),
            RID_INPUT,
            Some((&raw mut r).cast()),
            &mut n,
            size_of::<RAWINPUTHEADER>() as u32,
        )
    };
    // Thao tác do phần mềm tạo ra (kể cả của Mây) không có thiết bị nguồn.
    if got == u32::MAX || got == 0 || r.header.hDevice.is_invalid() {
        return;
    }
    if r.header.dwType == RIM_TYPEKEYBOARD.0 {
        let k = unsafe { r.data.keyboard };
        if k.Flags & 1 == 0 {
            push(if k.VKey == VK_ESCAPE.0 { Ev::Esc } else { Ev::Touched });
        }
    } else if r.header.dwType == RIM_TYPEMOUSE.0 {
        let m = unsafe { r.data.mouse };
        let btn = unsafe { m.Anonymous.Anonymous.usButtonFlags };
        // Chuột rung nhẹ trên bàn thì không tính.
        let far = MOVED.with(|s| {
            let mut s = s.borrow_mut();
            *s = *s * 3 / 4 + m.lLastX.abs() + m.lLastY.abs();
            *s > 30
        });
        if far || btn != 0 {
            push(Ev::Touched);
        }
    }
}

/// Đặt khung gợi ý của bộ gõ có sẵn trong Windows ngay cạnh dấu nhắc.
pub fn ime_at(hwnd: HWND, x: i32, y: i32) {
    unsafe {
        let h = ImmGetContext(hwnd);
        if h.is_invalid() {
            return;
        }
        let f = COMPOSITIONFORM { dwStyle: CFS_POINT, ptCurrentPos: POINT { x, y }, ..Default::default() };
        let _ = ImmSetCompositionWindow(h, &f);
        let _ = ImmReleaseContext(hwnd, h);
    }
}

pub fn tray(hwnd: HWND, icon: HICON, add: bool, tip: &str) {
    let mut d = NOTIFYICONDATAW {
        cbSize: size_of::<NOTIFYICONDATAW>() as u32,
        hWnd: hwnd,
        uID: 1,
        uFlags: NIF_MESSAGE | NIF_ICON | NIF_TIP,
        uCallbackMessage: TRAY,
        hIcon: icon,
        ..Default::default()
    };
    for (a, b) in d.szTip.iter_mut().zip(wide(tip)) {
        *a = b;
    }
    let _ = unsafe { Shell_NotifyIconW(if add { NIM_ADD } else { NIM_DELETE }, &d) };
}

/// Bảng chọn khi bấm chuột phải vào biểu tượng ở khay. Trả về số thứ tự mục, tính từ 1.
pub fn menu(hwnd: HWND, items: &[(&str, bool)]) -> u32 {
    unsafe {
        let Ok(m) = CreatePopupMenu() else { return 0 };
        for (i, (s, on)) in items.iter().enumerate() {
            if s.is_empty() {
                let _ = AppendMenuW(m, MF_SEPARATOR, 0, PCWSTR::null());
                continue;
            }
            let t = wide(s);
            let f = if *on { MF_STRING | MF_CHECKED } else { MF_STRING };
            let _ = AppendMenuW(m, f, i + 1, PCWSTR(t.as_ptr()));
        }
        // Thiếu dòng này thì bấm ra ngoài bảng chọn không đóng lại.
        let _ = SetForegroundWindow(hwnd);
        let (x, y) = cursor();
        let r = TrackPopupMenu(m, TPM_RETURNCMD | TPM_NONOTIFY | TPM_RIGHTBUTTON, x, y, None, hwnd, None);
        let _ = DestroyMenu(m);
        r.0 as u32
    }
}

/// Đang xem phim, chơi game hay trình chiếu toàn màn hình thì đừng làm phiền.
pub fn fullscreen() -> bool {
    unsafe { SHQueryUserNotificationState() }
        .is_ok_and(|s| [QUNS_BUSY, QUNS_RUNNING_D3D_FULL_SCREEN, QUNS_PRESENTATION_MODE].contains(&s))
}

/// Đợi tới khi có tin hoặc hết giờ, rồi giao hết tin đang chờ.
pub fn pump(ms: u32) -> bool {
    unsafe {
        MsgWaitForMultipleObjectsEx(None, ms, QS_ALLINPUT, MWMO_INPUTAVAILABLE);
        let mut m = MSG::default();
        while PeekMessageW(&mut m, None, 0, 0, PM_REMOVE).as_bool() {
            if m.message == WM_QUIT {
                return false;
            }
            let _ = TranslateMessage(&m);
            DispatchMessageW(&m);
        }
    }
    true
}
