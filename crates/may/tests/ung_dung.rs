//! Mở May.exe thật trên Windows, gọi bằng phím tắt, gõ yêu cầu và xem Mây tự làm.
//! Gemini là máy chủ giả lập nên không cần khóa hay mạng.
#![cfg(windows)]

use base64::Engine;
use base64::engine::general_purpose::STANDARD as B64;
use may_core::config::Config;
use may_core::engine::{Desktop, Op};
use may_core::keys::Combo;
use may_test::{Canned, calls, serve};
use may_win::desk::WinDesk;
use may_win::{sys, wins};
use serde_json::json;
use std::process::{Child, Command};
use std::time::{Duration, Instant};
use windows::Win32::Foundation::{FILETIME, HANDLE, HWND};
use windows::Win32::System::ProcessStatus::*;
use windows::Win32::System::Threading::GetProcessTimes;
use windows::Win32::UI::WindowsAndMessaging::FindWindowW;
use windows::core::w;

fn wait<T>(what: &str, mut f: impl FnMut() -> Option<T>) -> T {
    let t = Instant::now();
    loop {
        if let Some(v) = f() {
            println!("{what}: {} ms", t.elapsed().as_millis());
            return v;
        }
        assert!(t.elapsed() < Duration::from_secs(20), "đợi mãi không thấy: {what}");
        std::thread::sleep(Duration::from_millis(20));
    }
}

fn nap(ms: u64) {
    std::thread::sleep(Duration::from_millis(ms));
}

/// In ảnh màn hình vào nhật ký CI dưới dạng base64 để xem lại được.
fn picture(d: &WinDesk, name: &str) {
    if let Ok(s) = d.shot() {
        println!("ANH {name} {}", B64.encode(s.jpeg));
    }
}

fn keys(d: &WinDesk, s: &str) {
    d.perform(&Op::Keys { combo: Combo::parse(s).unwrap(), times: 1 }).unwrap();
}

const MAIN: &str = "3.5-flash-lite";

/// Nội dung các lượt gọi tới model chính.
fn asked(s: &may_test::Server) -> Vec<String> {
    s.seen.lock().unwrap().iter().filter(|r| r.0.contains(MAIN)).map(|r| r.1.to_string()).collect()
}

struct Running(Child, std::path::PathBuf);

impl Drop for Running {
    fn drop(&mut self) {
        let _ = self.0.kill();
        let _ = self.0.wait();
        let p = self.1.join("May").join("nhat-ky.txt");
        println!("--- nhật ký của Mây\n{}", std::fs::read_to_string(p).unwrap_or_default());
        let _ = std::fs::remove_dir_all(&self.1);
    }
}

impl Running {
    fn handle(&self) -> HANDLE {
        use std::os::windows::io::AsRawHandle;
        HANDLE(self.0.as_raw_handle())
    }
    /// Bộ nhớ riêng và bộ nhớ đang nằm trong RAM, tính bằng MB.
    fn memory(&self) -> (f64, f64) {
        let mut c = PROCESS_MEMORY_COUNTERS_EX::default();
        let n = size_of::<PROCESS_MEMORY_COUNTERS_EX>() as u32;
        unsafe { GetProcessMemoryInfo(self.handle(), (&raw mut c).cast(), n) }.unwrap();
        (c.PrivateUsage as f64 / 1048576.0, c.WorkingSetSize as f64 / 1048576.0)
    }
    fn cpu(&self) -> Duration {
        let (mut a, mut b, mut k, mut u) = Default::default();
        unsafe { GetProcessTimes(self.handle(), &mut a, &mut b, &mut k, &mut u) }.unwrap();
        let f = |t: FILETIME| ((t.dwHighDateTime as u64) << 32 | t.dwLowDateTime as u64) * 100;
        Duration::from_nanos(f(k) + f(u))
    }
}

fn launch(name: &str, url: &str, welcome: bool) -> Running {
    let dir = std::env::temp_dir().join(format!("may-thu-{name}-{}", std::process::id()));
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("May")).unwrap();
    if !welcome {
        let cfg = Config {
            key_sealed: B64.encode(sys::seal(b"khoa-gia-de-kiem-thu").unwrap()),
            speak: false,
            listen_on_open: false,
            onboarded: true,
            ..Default::default()
        };
        std::fs::write(dir.join("May").join("config.json"), cfg.to_json()).unwrap();
    }
    let mut c = Command::new(env!("CARGO_BIN_EXE_May"));
    c.env("APPDATA", &dir).env("MAY_MAY_CHU", url).env("MAY_LO_MAT", "1").arg("--an");
    let r = Running(c.spawn().unwrap(), dir);
    wait("Mây hiện cửa sổ", || {
        unsafe { FindWindowW(w!("MayAssistant"), None) }.ok().filter(|h| !h.is_invalid())
    });
    r
}

fn desk() -> WinDesk {
    unsafe {
        use windows::Win32::UI::HiDpi::*;
        let _ = SetProcessDpiAwarenessContext(DPI_AWARENESS_CONTEXT_PER_MONITOR_AWARE_V2);
    }
    WinDesk::default()
}

fn ask(d: &WinDesk, s: &str) {
    keys(d, "ctrl+shift+space");
    nap(500);
    d.perform(&Op::Type { text: s.into(), clear: false }).unwrap();
    nap(250);
}

#[test]
fn giao_viec_bang_phim_tat() {
    let text = "Chào buổi sáng! Mây viết giúp bạn đây.";
    let s = serve(move |path, _| {
        if path.contains("models?") {
            return Canned(200, 0, "{}".into());
        }
        // Bước đầu có hai model chạy đua. Ở đây chỉ model chính trả lời, để thứ tự câu trả lời luôn cố định.
        if !path.contains(MAIN) {
            return Canned(503, 0, "{}".into());
        }
        static N: std::sync::atomic::AtomicUsize = std::sync::atomic::AtomicUsize::new(0);
        match N.fetch_add(1, std::sync::atomic::Ordering::SeqCst) {
            0 => calls(&[("open_app", json!({"name": "notepad"}))]),
            1 => calls(&[
                ("type_text", json!({"text": text})),
                ("done", json!({"message": "Mây viết xong lời chào rồi nhé.", "unfinished": ""})),
            ]),
            // Việc thứ hai: gửi thư, phải hỏi trước.
            2 => calls(&[("press_keys", json!({"keys": "ctrl+a", "risky": true}))]),
            3 => calls(&[("done", json!({"message": "Mình chưa làm gì cả nhé.", "unfinished": ""}))]),
            // Việc thứ ba: AI nghĩ rất lâu, người dùng đổi ý trước khi nó trả lời.
            4 => {
                let mut late = calls(&[("type_text", json!({"text": "VIỆC CŨ"}))]);
                late.1 = 4000;
                late
            }
            _ => calls(&[("done", json!({"message": "Mình chuyển sang việc mới rồi.", "unfinished": ""}))]),
        }
    });
    let d = desk();
    let may = launch("viec", &s.url, false);
    nap(1500);
    println!("RAM lúc mới mở (riêng, thực dùng): {:.1?} MB", may.memory());
    let c = may.cpu();
    nap(6000);
    println!("CPU khi rảnh: {:.2} %", (may.cpu() - c).as_secs_f64() / 6.0 * 100.0);

    ask(&d, "viết lời chào vào notepad");
    picture(&d, "go-lenh");
    let t = Instant::now();
    keys(&d, "enter");
    let pad = wait("Notepad mở", || wins::find("notepad"));
    picture(&d, "dang-lam");
    nap(2500);
    println!("tổng cộng từ lúc nhấn Enter: {} ms", t.elapsed().as_millis());
    picture(&d, "xong");
    println!("RAM lúc đang mở thanh lệnh: {:.1?} MB", may.memory());

    assert!(wins::focus(pad));
    nap(200);
    keys(&d, "ctrl+a");
    nap(100);
    keys(&d, "ctrl+c");
    nap(300);
    assert_eq!(sys::clipboard(HWND::default()).unwrap_or_default().trim(), text);

    // Việc rủi ro thì phải hỏi. Nhấn Esc là không làm.
    ask(&d, "gửi thư đi");
    keys(&d, "enter");
    nap(1800);
    picture(&d, "hoi");
    let before = asked(&s).len();
    keys(&d, "esc");
    wait("Mây báo lại cho AI là bạn không đồng ý", || (asked(&s).len() > before).then_some(()));
    let last = asked(&s).pop().unwrap();
    assert!(
        last.contains("declined") || last.contains("said no"),
        "AI phải biết người dùng từ chối: {}",
        &last[last.len().saturating_sub(900)..]
    );
    nap(600);
    picture(&d, "tu-choi");

    // Đang làm mà nhấn phím gọi thì bỏ việc cũ, nhận việc mới ngay.
    ask(&d, "viết thơ thật dài");
    keys(&d, "enter");
    wait("AI nhận việc thứ ba", || (asked(&s).len() > before + 1).then_some(()));
    nap(300);
    ask(&d, "thôi, việc khác");
    keys(&d, "enter");
    let log = may.1.join("May").join("nhat-ky.txt");
    wait("Mây chuyển sang việc mới", || {
        std::fs::read_to_string(&log).is_ok_and(|l| l.contains("chuyển sang việc mới")).then_some(())
    });
    nap(4500);
    let l = std::fs::read_to_string(&log).unwrap();
    assert!(l.contains("người dùng bấm dừng") && !l.contains("VIỆC CŨ"), "việc cũ phải dừng hẳn:\n{l}");

    close_notepad(&d);
}

fn close_notepad(d: &WinDesk) {
    d.perform(&Op::Window { op: may_core::action::WindowOp::Close, title: "notepad".into() }).unwrap();
    nap(700);
    if wins::find("notepad").is_some() {
        keys(d, "tab");
        keys(d, "enter");
    }
    nap(500);
}

/// "mở notepad" làm ngay trên máy, không tốn lượt AI. Hỏi cách làm thì Mây vẽ lên màn hình chứ không bấm hộ.
#[test]
fn lenh_nhanh_va_che_do_day() {
    let s = serve(|path, _| {
        if path.contains("models?") {
            return Canned(200, 0, "{}".into());
        }
        calls(&[
            ("show", json!({"x": 98, "y": 188, "mark": "circle", "text": "Bấm File"})),
            ("show", json!({"x": 500, "y": 560, "mark": "arrow", "text": "Chữ của bạn nằm ở đây"})),
            ("done", json!({"message": "Bạn bấm File rồi chọn Save nhé.", "unfinished": ""})),
        ])
    });
    let d = desk();
    let _may = launch("day", &s.url, false);
    nap(1500);
    ask(&d, "mở notepad");
    let t = Instant::now();
    keys(&d, "enter");
    wait("lệnh nhanh: Notepad mở", || wins::find("notepad"));
    wait("Notepad ở trước mặt", || (d.foreground().1 == "notepad.exe").then_some(()));
    println!("tính từ lúc nhấn Enter: {} ms", t.elapsed().as_millis());
    nap(1200);
    assert!(asked(&s).is_empty(), "lệnh đơn giản không được tốn lượt AI");

    ask(&d, "dạy mình lưu tệp này");
    keys(&d, "enter");
    wait("AI trả lời", || (!asked(&s).is_empty()).then_some(()));
    nap(1500);
    picture(&d, "day");
    assert!(wins::find("save as").is_none(), "đang dạy thì không được bấm hộ");
    close_notepad(&d);
}

#[test]
fn chao_lan_dau() {
    let s = serve(|_, _| Canned(200, 0, "{}".into()));
    let d = desk();
    let may = launch("chao", &s.url, true);
    nap(1200);
    picture(&d, "chao");
    // Ô nhập khóa đã có sẵn dấu nhắc.
    d.perform(&Op::Type { text: "khoa-gia-de-kiem-thu-1234567890".into(), clear: false }).unwrap();
    keys(&d, "enter");
    wait("Mây kiểm tra khóa", || (!s.seen.lock().unwrap().is_empty()).then_some(()));
    nap(700);
    picture(&d, "khoa-dung");
    let cfg = std::fs::read_to_string(may.1.join("May").join("config.json")).unwrap();
    assert!(!cfg.contains("khoa-gia"), "khóa phải được mã hóa");
    assert!(!Config::from_json(&cfg).key_sealed.is_empty());
}
