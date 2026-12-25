//! Chạy trên Windows thật: chụp màn hình, mở Notepad, gõ tiếng Việt rồi đọc lại.
#![cfg(windows)]

use may_core::action::{Button, WindowOp};
use may_core::engine::{Desktop, Op, controls_text};
use may_core::keys::Combo;
use may_core::policy::Role;
use may_win::desk::WinDesk;
use may_win::{apps, screen, sys, uia, wins};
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

    // Mở xong là phải nhìn thấy ngay, kể cả khi đang có cửa sổ khác che kín màn hình.
    let front = || unsafe { windows::Win32::UI::WindowsAndMessaging::GetForegroundWindow() };
    let pads = || wins::list().into_iter().filter(|w| wins::process(*w) == "notepad.exe").count();
    d.perform(&Op::OpenApp("file explorer".into())).unwrap();
    d.perform(&Op::Window { op: WindowOp::Maximize, title: String::new() }).unwrap();
    std::thread::sleep(Duration::from_millis(500));
    let cover = front();
    println!("đang che: {:?}", d.foreground());
    let t = Instant::now();
    d.perform(&Op::OpenApp("notepad".into())).unwrap();
    println!("mở Notepad: {} ms, đang dùng: {:?}", t.elapsed().as_millis(), d.foreground());
    let w = front();
    assert_eq!(wins::process(w), "notepad.exe", "Notepad phải ở trước mặt");
    // "Chưa thấy": đưa đúng cửa sổ vừa mở lên lại, không mở thêm cái nữa.
    assert!(wins::focus(cover) && front() == cover);
    let n = pads();
    d.perform(&Op::OpenApp("notepad".into())).unwrap();
    assert!(front() == w && pads() == n, "phải đưa Notepad cũ lên, còn {} cửa sổ", pads());
    assert!(d.perform(&Op::OpenApp("ung dung khong co that".into())).is_err());
    assert!(wins::usable(cover));
    let _ = unsafe {
        use windows::Win32::{Foundation::*, UI::WindowsAndMessaging::*};
        PostMessageW(Some(cover), WM_CLOSE, WPARAM(0), LPARAM(0))
    };
    wait("Notepad còn ở trước", || wins::focus(w).then_some(()));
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

    // Một bức thư dài, gõ đè lên đoạn cũ, không được rơi chữ nào.
    let long = "Gửi chị Lan, em xin phép nghỉ làm ngày mai vì gia đình có việc đột xuất cần em giải quyết trực tiếp.\n"
        .repeat(12);
    let t = Instant::now();
    d.perform(&Op::Type { text: long.clone(), clear: true }).unwrap();
    println!("gõ {} chữ: {} ms", long.chars().count(), t.elapsed().as_millis());
    std::thread::sleep(Duration::from_millis(1200));
    keys(&d, "ctrl+a");
    keys(&d, "ctrl+c");
    std::thread::sleep(Duration::from_millis(400));
    let got = sys::clipboard(HWND::default()).unwrap_or_default().replace("\r\n", "\n").replace('\r', "\n");
    assert_eq!(got, long);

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

fn picture(d: &WinDesk, name: &str) {
    use base64::Engine;
    if let Ok(s) = d.shot() {
        println!("ANH {name} {}", base64::engine::general_purpose::STANDARD.encode(&s.jpeg));
    }
}

/// Phục vụ một trang web ngay trên máy này, trả về địa chỉ.
fn page(html: &'static str) -> String {
    use std::io::{Read, Write};
    let l = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}/", l.local_addr().unwrap());
    std::thread::spawn(move || {
        for mut c in l.incoming().flatten() {
            std::thread::spawn(move || {
                let _ = c.read(&mut [0; 4096]);
                let head = "HTTP/1.1 200 OK\r\nContent-Type: text/html; charset=utf-8\r\nConnection: close";
                let _ = write!(c, "{head}\r\nContent-Length: {}\r\n\r\n{html}", html.len());
            });
        }
    });
    url
}

/// Ghi lại ảnh và danh sách nút của vài ứng dụng thật, để đo AI nhắm trúng tới đâu ở ngoài CI.
#[test]
fn danh_sach_nut() {
    use base64::Engine;
    unsafe {
        use windows::Win32::UI::HiDpi::*;
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    }
    let long: String =
        (0..3000).map(|i| format!("<p>Món {i} <a href='#{i}'>Xem {i}</a> <button>Thêm {i}</button></p>")).collect();
    let long = page(format!("<meta charset=utf-8><title>Trang rất dài</title>{long}").leak());
    let page = page(include_str!("quan-com.html"));
    let d = WinDesk::default();
    d.uia.warm();
    let mut found = 0;
    for (name, target, window) in [
        ("cai-dat-mau", "ms-settings:colors", "settings"),
        ("rieng-tu", "ms-settings:privacy-webcam", "settings"),
        ("thu-muc", "C:\\Windows", "file explorer"),
        ("trang-web", page.as_str(), "quan com"),
        ("trang-dai", long.as_str(), "trang rat dai"),
    ] {
        if let Err(e) = apps::launch(target) {
            println!("{name}: {e}");
            continue;
        }
        let t = Instant::now();
        let mut w = None;
        while w.is_none() && t.elapsed() < Duration::from_secs(12) {
            std::thread::sleep(Duration::from_millis(100));
            w = wins::find(window);
        }
        if w.is_none() && target.starts_with("http") {
            // Máy CI có thể chưa chọn trình duyệt mặc định. Chụp lại xem Windows hiện gì, rồi mở thẳng bằng Edge.
            picture(&d, "trang-web-hong");
            println!("mở bằng Edge: {:?}", apps::launch(&format!("microsoft-edge:{target}")));
            let t = Instant::now();
            while w.is_none() && t.elapsed() < Duration::from_secs(12) {
                std::thread::sleep(Duration::from_millis(100));
                w = wins::find(window);
            }
        }
        let Some(w) = w else {
            println!(
                "{name}: không mở được, các cửa sổ: {:?}",
                wins::list().iter().map(|w| wins::title(*w)).collect::<Vec<_>>()
            );
            continue;
        };
        wins::focus(w);
        std::thread::sleep(Duration::from_millis(2500));
        if target.starts_with("http") {
            // Như lúc người dùng vừa nhấn phím gọi Mây: hỏi trước, rồi mới tới lượt chụp.
            let t = Instant::now();
            d.peek();
            println!("{name}: hỏi trước {} ms", t.elapsed().as_millis());
            let t = Instant::now();
            let s = d.shot().unwrap();
            println!("{name}: chụp và liệt kê {} nút, {} ms", s.controls.len(), t.elapsed().as_millis());
            assert!(s.controls.iter().any(|e| e.name.contains("Thêm")), "phải thấy nút trong trang web");
        }
        for _ in 0..3 {
            let t = Instant::now();
            let o = d.uia.outline(w).get(Duration::from_secs(5)).unwrap_or_default();
            println!("{name}: {} nút, cuộn {:?}, {} ms", o.controls.len(), o.scroll, t.elapsed().as_millis());
        }
        let s = d.shot().unwrap();
        found += s.controls.len();
        println!("ANH {name} {}", base64::engine::general_purpose::STANDARD.encode(&s.jpeg));
        println!("NUT {name} {}", serde_json::to_string(&controls_text(&s).unwrap_or_default()).unwrap());
        d.perform(&Op::Window { op: WindowOp::Close, title: window.into() }).unwrap();
        std::thread::sleep(Duration::from_millis(700));
    }
    assert!(found > 20, "phải đọc được nút của ứng dụng thật");
}
