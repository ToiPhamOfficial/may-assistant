//! Chạy trên Windows thật: chụp màn hình, mở Notepad, gõ tiếng Việt rồi đọc lại.
#![cfg(windows)]

use may_core::action::{Button, WindowOp};
use may_core::engine::{Desktop, Op};
use may_core::keys::Combo;
use may_core::policy::Role;
use may_win::desk::WinDesk;
use may_win::{screen, sys, uia, wins};
use std::time::{Duration, Instant};
use windows::Win32::Foundation::HWND;

fn wait<T>(what: &str, mut f: impl FnMut() -> Option<T>) -> T {
    let t = Instant::now();
    loop {
        if let Some(v) = f() {
            println!("{what}: {} ms", t.elapsed().as_millis());
            return v;
        }
        assert!(t.elapsed() < Duration::from_secs(20), "đợi mãi không thấy: {what}");
        std::thread::sleep(Duration::from_millis(60));
    }
}

fn keys(d: &WinDesk, s: &str) {
    d.perform(&Op::Keys { combo: Combo::parse(s).unwrap(), times: 1 }).unwrap();
    std::thread::sleep(Duration::from_millis(250));
}

#[test]
fn ma_hoa_khoa() {
    let s = sys::seal("bí mật".as_bytes()).unwrap();
    assert!(!s.windows(3).any(|w| w == "bí".as_bytes()));
    assert_eq!(sys::unseal(&s).unwrap(), "bí mật".as_bytes());
    assert!(sys::unseal(b"rac").is_none());
}

#[test]
fn dieu_khien_that() {
    unsafe {
        use windows::Win32::UI::HiDpi::*;
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    }
    let d = WinDesk::default();
    let t = Instant::now();
    let shot = d.shot().unwrap();
    println!("chụp {:?}: {} ms, {} KB", shot.area, t.elapsed().as_millis(), shot.jpeg.len() / 1024);
    assert!(shot.jpeg.len() > 3000 && shot.area.w >= 800);
    for _ in 0..3 {
        let t = Instant::now();
        d.shot().unwrap();
        println!("chụp lại: {} ms", t.elapsed().as_millis());
    }

    let t = Instant::now();
    let apps = d.apps.list();
    println!("{} ứng dụng, {} ms: {:?}", apps.len(), t.elapsed().as_millis(), apps.iter().take(12).collect::<Vec<_>>());
    println!("âm lượng: {:?}", sys::volume());
    println!("nền tối: {}", sys::dark_mode());
    println!("{}", d.now());

    d.perform(&Op::OpenApp("notepad".into())).unwrap();
    let w = wait("cửa sổ Notepad", || wins::find("notepad"));
    wait("Notepad lên trước", || wins::focus(w).then_some(()));
    println!("đang dùng: {:?}", d.foreground());
    std::thread::sleep(Duration::from_millis(1200));

    let text = "Xin chào, mình là Mây! Ăn cơm chưa? Nguyễn Thị Ngọc Ánh, 50.000₫ 🙂\nDòng thứ hai: đường, ưỡn ẹo.";
    let t = Instant::now();
    d.perform(&Op::Type { text: text.into(), clear: false }).unwrap();
    println!("gõ {} chữ: {} ms", text.chars().count(), t.elapsed().as_millis());
    std::thread::sleep(Duration::from_millis(500));
    keys(&d, "ctrl+a");
    keys(&d, "ctrl+c");
    let got = wait("khay nhớ tạm", || sys::clipboard(HWND::default()));
    assert_eq!(got.replace("\r\n", "\n").replace('\r', "\n"), text);

    let f = d.focused();
    println!("đang có dấu nhắc: {f:?}");
    assert_eq!(f.unwrap().role, Role::Edit);

    // Bấm vào giữa vùng soạn thảo, xem Windows nói ở đó là ô nhập.
    let r = unsafe {
        let mut r = Default::default();
        windows::Win32::UI::WindowsAndMessaging::GetWindowRect(w, &mut r).unwrap();
        screen::rect(r)
    };
    let (x, y) = r.center();
    let t = Instant::now();
    let e = d.element_at(x, y);
    println!("ở ({x},{y}): {e:?}, {} ms", t.elapsed().as_millis());
    assert_eq!(e.unwrap().role, Role::Edit);
    d.perform(&Op::Click { x, y, button: Button::Left, count: 1 }).unwrap();

    let u = uia::Uia::default();
    let t = Instant::now();
    u.warm();
    println!("khởi động UI Automation: {} ms", t.elapsed().as_millis());

    // Xóa hết để lúc đóng khỏi bị hỏi lưu.
    d.perform(&Op::Type { text: String::new(), clear: true }).unwrap();
    std::thread::sleep(Duration::from_millis(300));
    d.perform(&Op::Window { op: WindowOp::Close, title: "notepad".into() }).unwrap();
    std::thread::sleep(Duration::from_millis(1000));
    if wins::find("notepad").is_some() {
        println!("Notepad hỏi lưu, bấm phím để bỏ qua");
        keys(&d, "tab");
        keys(&d, "enter");
    }
}
