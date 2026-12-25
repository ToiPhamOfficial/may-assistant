use may_core::action::{Button, Dir};
use may_core::cancel::{Cancel, Gate};
use may_core::config::Pace;
use may_core::engine::*;
use may_core::frame;
use may_core::gemini::Client;
use may_core::geom::{Rect, Thumb};
use may_core::keys::Key;
use may_core::policy::{AskLevel, Element, Question};
use std::process::{Command, Stdio};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use x11rb::connection::Connection;
use x11rb::protocol::xproto::*;
use x11rb::protocol::xtest::ConnectionExt as _;
use x11rb::rust_connection::RustConnection;

struct X {
    c: RustConnection,
    root: Window,
    w: u16,
    h: u16,
    lock: Mutex<()>,
}

type R<T> = Result<T, String>;
fn e<E: std::fmt::Display>(e: E) -> String {
    e.to_string()
}

impl X {
    fn new() -> R<X> {
        let (c, n) = x11rb::connect(None).map_err(e)?;
        let s = &c.setup().roots[n];
        let (root, w, h) = (s.root, s.width_in_pixels, s.height_in_pixels);
        Ok(X { c, root, w, h, lock: Mutex::new(()) })
    }
    fn grab(&self) -> R<Vec<u8>> {
        let r = self.c.get_image(ImageFormat::Z_PIXMAP, self.root, 0, 0, self.w, self.h, !0).map_err(e)?;
        Ok(r.reply().map_err(e)?.data)
    }
    fn fake(&self, kind: u8, detail: u8, x: i32, y: i32) -> R<()> {
        self.c.xtest_fake_input(kind, detail, 0, self.root, x as i16, y as i16, 0).map_err(e)?;
        self.c.flush().map_err(e)
    }
    fn click(&self, x: i32, y: i32, b: u8, n: u8) -> R<()> {
        self.fake(MOTION_NOTIFY_EVENT, 0, x, y)?;
        std::thread::sleep(Duration::from_millis(20));
        for _ in 0..n {
            self.fake(BUTTON_PRESS_EVENT, b, 0, 0)?;
            self.fake(BUTTON_RELEASE_EVENT, b, 0, 0)?;
            std::thread::sleep(Duration::from_millis(12));
        }
        Ok(())
    }
}

fn tool(args: &[&str]) -> R<String> {
    let o = Command::new("xdotool").args(args).env("LC_ALL", "C.UTF-8").output().map_err(e)?;
    if !o.status.success() || String::from_utf8_lossy(&o.stderr).contains("Invalid") {
        return Err(String::from_utf8_lossy(&o.stderr).trim().to_string());
    }
    Ok(String::from_utf8_lossy(&o.stdout).trim().to_string())
}

fn spawn(cmd: &str) -> R<()> {
    let before = tool(&["getactivewindow"]).unwrap_or_default();
    Command::new("sh")
        .args(["-c", cmd])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .map_err(e)?;
    let t = Instant::now();
    while t.elapsed() < Duration::from_secs(8) && tool(&["getactivewindow"]).unwrap_or_default() == before {
        std::thread::sleep(Duration::from_millis(50));
    }
    Ok(())
}

fn keysym(k: Key) -> String {
    match k {
        Key::Ctrl => "ctrl".into(),
        Key::Shift => "shift".into(),
        Key::Alt => "alt".into(),
        Key::Win => "super".into(),
        Key::Enter => "Return".into(),
        Key::Esc => "Escape".into(),
        Key::Backspace => "BackSpace".into(),
        Key::PageUp => "Prior".into(),
        Key::PageDown => "Next".into(),
        Key::Space => "space".into(),
        Key::Char('+') => "plus".into(),
        Key::Char(c) => c.to_string(),
        Key::F(n) => format!("F{n}"),
        k => format!("{k:?}"),
    }
}

impl Desktop for X {
    fn shot(&self) -> R<Shot> {
        let f = frame::encode(&self.grab()?, self.w as u32, self.h as u32).ok_or("nén ảnh lỗi")?;
        let (window, process) = self.foreground();
        Ok(Shot {
            jpeg: f.jpeg,
            thumb: f.thumb,
            area: Rect::new(0, 0, self.w as i32, self.h as i32),
            window,
            process,
            ..Default::default()
        })
    }
    fn thumb(&self) -> R<Thumb> {
        frame::thumb(&self.grab()?, self.w as u32, self.h as u32).ok_or("ảnh lỗi".into())
    }
    fn element_at(&self, _: i32, _: i32) -> Option<Element> {
        None
    }
    fn focused(&self) -> Option<Element> {
        None
    }
    fn foreground(&self) -> (String, String) {
        (tool(&["getactivewindow", "getwindowname"]).unwrap_or_default(), "app".into())
    }
    fn perform(&self, op: &Op) -> R<()> {
        let _g = self.lock.lock();
        match op {
            Op::Click { x, y, button, count } => {
                let b = match button {
                    Button::Left => 1,
                    Button::Middle => 2,
                    Button::Right => 3,
                };
                self.click(*x, *y, b, *count)
            }
            Op::Type { text, clear } => {
                if *clear {
                    tool(&["key", "ctrl+a"])?;
                }
                tool(&["type", "--delay", "25", "--", text]).map(drop)
            }
            Op::Keys { combo, times } => {
                let k = combo.0.iter().map(|k| keysym(*k)).collect::<Vec<_>>().join("+");
                (0..*times).try_for_each(|_| tool(&["key", &k]).map(drop))
            }
            Op::Scroll { x, y, dir, amount } => {
                let b = match dir {
                    Dir::Up => 4,
                    Dir::Down => 5,
                    Dir::Left => 6,
                    Dir::Right => 7,
                };
                self.click(*x, *y, b, *amount)
            }
            Op::Drag { from, to } => {
                self.fake(MOTION_NOTIFY_EVENT, 0, from.0, from.1)?;
                self.fake(BUTTON_PRESS_EVENT, 1, 0, 0)?;
                for i in 1..=12 {
                    let f = |a: i32, b: i32| a + (b - a) * i / 12;
                    self.fake(MOTION_NOTIFY_EVENT, 0, f(from.0, to.0), f(from.1, to.1))?;
                    std::thread::sleep(Duration::from_millis(12));
                }
                self.fake(BUTTON_RELEASE_EVENT, 1, 0, 0)
            }
            Op::OpenApp(n) => {
                let var = format!("SIM_APP_{}", may_core::text::fold(n).replace([' ', '.'], "_").to_uppercase());
                spawn(&std::env::var(&var).map_err(|_| format!("app not installed: {n}"))?)
            }
            Op::OpenUrl(u) => {
                spawn(&std::env::var("SIM_BROWSER").map_err(|_| "no browser")?.replace("%u", &format!("'{u}'")))
            }
            other => Err(format!("not supported here: {other:?}")),
        }
    }
    fn installed(&self, _: &str) -> bool {
        false
    }
    fn user_idle(&self) -> Duration {
        Duration::from_secs(60)
    }
    fn now(&self) -> String {
        "thứ Sáu 25/12/2026, 07:00".into()
    }
}

struct Log(Instant, bool);
impl Ui for Log {
    fn emit(&self, ev: UiEvent) {
        println!("{:6} ms  {ev:?}", self.0.elapsed().as_millis());
    }
    fn confirm(&self, q: &Question, _: &Cancel) -> bool {
        println!("{:6} ms  HỎI {q:?} → {}", self.0.elapsed().as_millis(), self.1);
        self.1
    }
}

/// Tệp `.wav` 16 kHz một kênh, hoặc `.pcm` 24 kHz như trong `do-dac/`.
fn read_voice(p: &str) -> Vec<i16> {
    let b = std::fs::read(p).expect("đọc tệp giọng nói");
    let take = |b: &[u8]| -> Vec<i16> { b.as_chunks().0.iter().map(|c| i16::from_le_bytes(*c)).collect() };
    if p.ends_with(".wav") {
        return take(&b[44..]);
    }
    take(&b).as_chunks::<3>().0.iter().flat_map(|c| [c[0], ((c[1] as i32 + c[2] as i32) / 2) as i16]).collect()
}

pub fn main() {
    let a: Vec<String> = std::env::args().skip(1).collect();
    let key = std::env::var("GEMINI_API_KEY").expect("thiếu GEMINI_API_KEY");
    let in_query = std::env::var("MAY_KEY_IN_QUERY").is_ok();
    // Mỗi tham số là một câu, nói tiếp nhau trong cùng một cuộc trò chuyện. Tên tệp .wav hay .pcm thì là câu nói.
    assert!(!a.is_empty(), "thiếu yêu cầu");
    let mut client = Client::new(&key, None, in_query);
    client.thinking = std::env::var("MAY_THINK").ok();
    if let Ok(m) = std::env::var("MAY_MODEL") {
        client.models = m.split(',').map(String::from).collect();
    }
    let client = Arc::new(client);
    client.check().expect("khóa");
    let eng = Engine {
        client,
        desk: Arc::new(X::new().expect("không mở được màn hình X11")),
        ui: Arc::new(Log(Instant::now(), std::env::var("SIM_SAY_NO").is_err())),
        ask: AskLevel::Risky,
        pace: Pace::Normal,
        notes: String::new(),
        memory: Default::default(),
    };
    let t = Instant::now();
    if std::env::var("MAY_TRACE").is_ok() {
        may_core::log::set(move |s| println!("{:6} ms    · {s}", t.elapsed().as_millis()));
    }
    for x in &a {
        println!(">> {x}");
        let spoken = x.ends_with(".wav") || x.ends_with(".pcm");
        let input = if spoken { Input::Voice(read_voice(x)) } else { Input::Text(x.clone()) };
        let t = Instant::now();
        let r = eng.run(input, &Cancel::default(), &Gate::opened());
        println!("== {:.1} s · {r:?}", t.elapsed().as_secs_f32());
    }
}
