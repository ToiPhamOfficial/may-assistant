//! Luồng giao diện: nhận sự kiện, điều phối công việc, vẽ.

use crate::hands::{self, Bridge, Ear, Msg, Post};
use crate::store;
use crate::win::{self, Ev, Mouse};
use may_core::action::Mark;
use may_core::cancel::{Cancel, Gate};
use may_core::config::Config;
use may_core::engine::{Engine, Input, Report, UiEvent};
use may_core::gemini::{ApiError, Client};
use may_core::intent::{self, Local};
use may_core::log;
use may_core::vad::VadEvent;
use may_ui::bot::{self, Face, Mood};
use may_ui::canvas::Canvas;
use may_ui::field::{Field, Move};
use may_ui::font::Fonts;
use may_ui::marks::{self, Room};
use may_ui::panel::{self, AskCard, Panel, Phase};
use may_ui::prefs::{Ask, KEY_URL, KeyState, Prefs, pretty};
use may_ui::theme::{DARK, LIGHT, Theme};
use may_ui::widgets::Id;
use may_win::audio::{Mic, VoiceCtl};
use may_win::desk::WinDesk;
use may_win::layer::{Layer, set_through};
use may_win::{apps, screen, sys, wins};
use std::collections::VecDeque;
use std::sync::atomic::Ordering;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use tiny_skia::Pixmap;
use windows::Win32::Foundation::{ERROR_ALREADY_EXISTS, GetLastError, HWND, LPARAM, WPARAM};
use windows::Win32::Graphics::Dwm::DwmFlush;
use windows::Win32::Graphics::Gdi::{MONITOR_DEFAULTTOPRIMARY, MonitorFromPoint};
use windows::Win32::System::Threading::{CreateMutexW, GetCurrentProcess, SetProcessWorkingSetSize};
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::w;

const HK_CALL: i32 = 1;
const HK_YES: i32 = 2;
const HK_NO: i32 = 3;

struct Job {
    id: u32,
    cancel: Cancel,
    gate: Gate,
    /// Gọi AI trước trong lúc người dùng mới ngừng một nhịp. Chưa chắc đã dùng tới.
    early: bool,
}

struct Pending {
    answer: Sender<bool>,
    text: String,
    since: Instant,
    grave: bool,
    armed: bool,
}

struct MarkWin {
    layer: Layer,
    mark: Mark,
    look: marks::Layout,
    pos: (i32, i32),
    scale: f32,
    born: Instant,
}

struct Pointer {
    layer: Layer,
    from: (f32, f32),
    to: (f32, f32),
    at: (f32, f32),
    start: Instant,
    seen: Instant,
}

struct Drag {
    /// Khoảng cách từ góc cửa sổ tới con trỏ.
    grab: (i32, i32),
    start: (i32, i32),
    moved: bool,
    prefs: bool,
}

struct App {
    main: HWND,
    post: Post,
    rx: Receiver<Msg>,
    cfg: Config,
    client: Option<Arc<Client>>,
    warmed: Instant,
    desk: Arc<WinDesk>,
    memory: Arc<Mutex<VecDeque<(String, String)>>>,
    fonts: Fonts,
    px: Option<Pixmap>,
    theme: Theme,

    panel: Panel,
    layer: Layer,
    anchor: (i32, i32),
    scale: f32,
    drag: Option<Drag>,
    focused: bool,
    /// Cửa sổ người dùng đang làm việc trước khi gọi Mây.
    back_to: HWND,
    last_text: String,

    prefs: Option<(Prefs, Layer)>,
    prefs_scale: f32,
    key_page_opened: bool,

    pointer: Option<Pointer>,
    marks: Vec<MarkWin>,

    jobs: u32,
    job: Option<Job>,
    early_used: u32,
    pending: Option<Pending>,
    esc: Option<Instant>,

    ear: Arc<Ear>,
    mic: Option<Mic>,
    mic_want: bool,
    mic_opening: bool,
    heard_at: Instant,

    voice: Option<Arc<VoiceCtl>>,
    hush: Cancel,
    voice_rest: Arc<Mutex<Option<Instant>>>,

    icon: HICON,
    clock: Instant,
    next: Instant,
    next_prefs: Instant,
    slow_check: Instant,
    covered: bool,
    dirty: bool,
    trimmed: bool,
    quit: bool,
}

pub fn run() {
    unsafe {
        let _ = CreateMutexW(None, false, w!("Local\\MayAssistantMutex"));
        if GetLastError() == ERROR_ALREADY_EXISTS {
            if let Ok(h) = FindWindowW(win::CLASS, None) {
                let _ = AllowSetForegroundWindow(ASFW_ANY);
                let _ = PostMessageW(Some(h), win::CALL, WPARAM(0), LPARAM(0));
            }
            return;
        }
    }
    let quiet = std::env::args().any(|a| a == "--an");
    store::start_log();
    std::panic::set_hook(Box::new(|p| log::write(|| format!("LỖI NẶNG: {p}"))));
    log::write(|| format!("Mây {} khởi động", env!("CARGO_PKG_VERSION")));
    may_win::com();
    win::register();
    let mut app = App::new();
    app.start(quiet);
    app.main_loop();
}

/// Chỉ khi kiểm thử: cho Mây hiện trong ảnh chụp để xem được giao diện.
fn visible_in_capture() -> bool {
    std::env::var_os("MAY_LO_MAT").is_some()
}

fn client_for(key: &str, cfg: &Config) -> Client {
    // Chỉ nhận máy chủ thử nghiệm nằm trên chính máy này, để không ai lừa Mây gửi khóa đi nơi khác.
    let base = std::env::var("MAY_MAY_CHU").ok().filter(|b| b.starts_with("http://127.0.0.1:"));
    let mut c = Client::new(key, base.as_deref(), false);
    if !cfg.models.is_empty() {
        c.models = cfg.models.clone();
    }
    c
}

impl App {
    fn new() -> App {
        let cfg = store::load();
        let main = win::window("Mây", WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE);
        let (tx, rx) = channel();
        let now = Instant::now();
        let client = store::key(&cfg).map(|k| Arc::new(client_for(&k, &cfg)));
        App {
            main,
            post: Post { tx, hwnd: main.0 as isize },
            rx,
            client,
            warmed: now,
            desk: Arc::new(WinDesk::default()),
            memory: Default::default(),
            fonts: Fonts::default(),
            px: None,
            theme: if sys::dark_mode() { DARK } else { LIGHT },
            panel: Panel::new(),
            layer: Layer::new(main, !visible_in_capture()),
            anchor: (0, 0),
            scale: 1.0,
            drag: None,
            focused: false,
            back_to: HWND::default(),
            last_text: String::new(),
            prefs: None,
            prefs_scale: 1.0,
            key_page_opened: false,
            pointer: None,
            marks: vec![],
            jobs: 0,
            job: None,
            early_used: 0,
            pending: None,
            esc: None,
            ear: Default::default(),
            mic: None,
            mic_want: false,
            mic_opening: false,
            heard_at: now,
            voice: None,
            hush: Cancel::default(),
            voice_rest: Default::default(),
            icon: HICON::default(),
            clock: now,
            next: now,
            next_prefs: now,
            slow_check: now,
            covered: false,
            dirty: true,
            trimmed: false,
            quit: false,
            cfg,
        }
    }

    fn start(&mut self, quiet: bool) {
        self.place_anchor();
        self.make_icon();
        win::tray(self.main, self.icon, true, "Mây");
        let hwnd = self.main.0 as isize;
        *self.desk.through.lock().unwrap() = Some(Box::new(move |on| set_through(HWND(hwnd as *mut _), on)));
        let mut taken = false;
        if !win::hotkey(self.main, HK_CALL, &self.cfg.hotkey) {
            log::write(|| format!("không đăng ký được phím {}", self.cfg.hotkey));
            let k = pretty(&self.cfg.hotkey);
            self.panel
                .finish(&format!("Phím {k} đang bị ứng dụng khác giữ. Bạn chọn phím khác trong Cài đặt nhé."), false);
            taken = true;
        }
        hands::warm(self.client.clone(), self.desk.clone(), true);
        if self.client.is_none() || !self.cfg.onboarded {
            self.open_prefs(true);
        } else if !quiet || taken {
            self.open_panel(false);
        }
    }

    fn main_loop(&mut self) {
        while !self.quit {
            for e in win::events() {
                self.event(e);
            }
            while let Ok(m) = self.rx.try_recv() {
                self.message(m);
            }
            self.frame();
            let now = Instant::now();
            let mut wake = self.next.min(now + Duration::from_millis(1000));
            if self.prefs.is_some() {
                wake = wake.min(self.next_prefs);
            }
            if !win::pump(wake.saturating_duration_since(now).as_millis() as u32) {
                break;
            }
        }
        self.cancel_job();
        self.hush();
        self.drop_mic();
        win::watch(self.main, false);
        win::tray(self.main, self.icon, false, "");
        log::write(|| "Mây thoát".into());
    }

    // ---- Vị trí và hình ảnh ----

    fn place_anchor(&mut self) {
        let m = unsafe { MonitorFromPoint(Default::default(), MONITOR_DEFAULTTOPRIMARY) };
        let work = screen::monitor_rects(m).1;
        self.anchor = match self.cfg.pos {
            Some((x, y)) => (work.x + work.w * x / 1000, work.y + work.h * y / 1000),
            None => {
                let s = win::scale_at(work.x + 1, work.y + 1).0;
                (
                    work.x + work.w / 2 - ((panel::W / 2.0 - panel::BOT.0) * s) as i32,
                    work.y + ((panel::BOT.1 - 6.0) * s) as i32,
                )
            }
        };
        self.fix_anchor();
    }

    /// Giữ bé Mây nằm trong màn hình, kể cả khi vừa rút màn hình phụ.
    fn fix_anchor(&mut self) {
        let (s, m) = win::scale_at(self.anchor.0, self.anchor.1);
        let work = screen::monitor_rects(m).1;
        let (hw, hh) = ((38.0 * s) as i32, (34.0 * s) as i32);
        self.anchor.0 = self.anchor.0.clamp(work.x + hw, (work.x + work.w - hw).max(work.x + hw));
        self.anchor.1 = self.anchor.1.clamp(work.y + hh, (work.y + work.h - hh).max(work.y + hh));
        self.scale = s;
        self.dirty = true;
    }

    fn make_icon(&mut self) {
        let n = unsafe { GetSystemMetrics(SM_CXSMICON) }.max(16);
        let k = n as f32;
        let mut c = Canvas::new(k, k, 1.0, &mut self.fonts);
        bot::draw(&mut c, k * 0.48, k * 0.53, k * 1.02, &Face { mood: Mood::Idle, ..Default::default() }, 0.0);
        self.icon = may_win::layer::icon(c.px.data(), n, n).unwrap_or_default();
    }

    /// Góc trên trái của cửa sổ thanh lệnh, dịch vào trong nếu mở ra bị tràn mép.
    fn panel_pos(&self, h: f32) -> (i32, i32) {
        let s = self.scale;
        let m = win::scale_at(self.anchor.0, self.anchor.1).1;
        let work = screen::monitor_rects(m).1;
        let (x0, y0) = (self.anchor.0 as f32 - panel::BOT.0 * s, self.anchor.1 as f32 - panel::BOT.1 * s);
        let edge = 14.0 * s;
        let (left, right) = (work.x as f32 - edge, (work.x + work.w) as f32 + edge - panel::W * s);
        let bottom = (work.y + work.h) as f32 + edge - h * s;
        let x1 = x0.min(right).max(left);
        let y1 = y0.min(bottom.max(work.y as f32 - edge));
        let o = self.panel.open.v;
        ((x0 + (x1 - x0) * o).round() as i32, (y0 + (y1 - y0) * o).round() as i32)
    }

    fn frame(&mut self) {
        let now = Instant::now();
        if now >= self.slow_check {
            self.slow_check = now + Duration::from_millis(1500);
            self.housekeeping();
        }
        self.arm_answer_keys(now);
        if now >= self.next || self.dirty {
            let dt = now.duration_since(self.clock).as_secs_f32().min(0.25);
            self.clock = now;
            self.dirty = false;
            self.panel.level = f32::from_bits(self.ear.level.load(Ordering::Relaxed));
            let talking = self.voice.as_ref().filter(|v| !v.done());
            self.panel.speaking = talking.is_some_and(|v| v.level() > 0.0);
            if let Some(v) = talking {
                self.panel.level = v.level();
            }
            let talking = talking.is_some();
            if self.job.as_ref().is_some_and(|j| !j.early) {
                // Đang làm thì bịt tai, trừ lúc chờ câu trả lời cho việc thường và Mây đã đọc xong câu hỏi.
                let open = self.pending.as_ref().is_some_and(|p| !p.grave && p.armed) && !talking;
                self.ear.deaf.store(!open, Ordering::Relaxed);
            }
            self.look();
            let wait = self.panel.tick(dt);
            let hidden = self.covered || !self.cfg.show_bot;
            if hidden && self.panel.open.v == 0.0 && self.panel.open.to == 0.0 && self.job.is_none() {
                self.layer.hide();
            } else {
                self.draw_panel();
            }
            let busy = self.draw_pointer(now) | self.draw_marks(now);
            if wait <= 16 {
                // Đang trượt: đi theo nhịp quét của màn hình cho mượt.
                let _ = unsafe { DwmFlush() };
                self.next = Instant::now();
            } else {
                self.next = now + Duration::from_millis(if busy { wait.min(30) } else { wait } as u64);
            }
        }
        if self.prefs.is_some() && now >= self.next_prefs {
            self.draw_prefs();
        }
    }

    fn look(&mut self) {
        let (tx, ty) = match &self.pointer {
            Some(p) if self.panel.busy() => p.to,
            _ => {
                let c = win::cursor();
                (c.0 as f32, c.1 as f32)
            }
        };
        let (dx, dy) = (tx - self.anchor.0 as f32, ty - self.anchor.1 as f32);
        let d = (dx * dx + dy * dy).sqrt().max(1.0);
        let far = (d / (260.0 * self.scale)).min(1.0);
        let want = (dx / d * far, dy / d * far);
        self.panel.look.0 += (want.0 - self.panel.look.0) * 0.35;
        self.panel.look.1 += (want.1 - self.panel.look.1) * 0.35;
    }

    fn draw_panel(&mut self) {
        let s = self.scale;
        let size = {
            let mut probe = Canvas::new(1.0, 1.0, s, &mut self.fonts);
            self.panel.size(&mut probe)
        };
        let mut c = match self.px.take() {
            Some(p) => Canvas::reuse(p, size.0, size.1, s, &mut self.fonts),
            None => Canvas::new(size.0, size.1, s, &mut self.fonts),
        };
        self.panel.draw(&mut c, self.theme);
        let px = c.px;
        let (x, y) = self.panel_pos(size.1);
        self.layer.present(px.data(), px.width(), px.height(), x, y, 255);
        self.px = Some(px);
    }

    fn draw_pointer(&mut self, now: Instant) -> bool {
        let Some(p) = &mut self.pointer else { return false };
        let idle = now.duration_since(p.seen).as_millis();
        if idle > 1400 && self.job.is_none() || idle > 12_000 {
            self.pointer = None;
            return false;
        }
        let ms = self.cfg.pace.travel_ms().max(60) as f32;
        let k = (now.duration_since(p.start).as_secs_f32() * 1000.0 / ms).min(1.0);
        let e = 1.0 - (1.0 - k).powi(3);
        p.at = (p.from.0 + (p.to.0 - p.from.0) * e, p.from.1 + (p.to.1 - p.from.1) * e);
        let s = win::scale_at(p.at.0 as i32, p.at.1 as i32).0;
        let press = ((now.duration_since(p.start).as_secs_f32() * 1000.0 - ms) / 380.0).clamp(0.0, 1.0);
        let mut c = Canvas::new(marks::POINTER.0, marks::POINTER.1, s, &mut self.fonts);
        marks::pointer(&mut c, self.panel.t, press);
        let (x, y) = (p.at.0 - marks::TIP.0 * s, p.at.1 - marks::TIP.1 * s);
        p.layer.present(c.px.data(), c.px.width(), c.px.height(), x as i32, y as i32, 255);
        true
    }

    fn point_at(&mut self, x: i32, y: i32) {
        let now = Instant::now();
        let to = (x as f32, y as f32);
        match &mut self.pointer {
            Some(p) => {
                p.from = p.at;
                p.to = to;
                (p.start, p.seen) = (now, now);
            }
            None => {
                let from = (self.anchor.0 as f32, self.anchor.1 as f32);
                let layer = overlay();
                self.pointer = Some(Pointer { layer, from, to, at: from, start: now, seen: now });
            }
        }
        self.next = now;
    }

    fn add_mark(&mut self, mark: Mark, at: (i32, i32), text: &str) {
        let (s, m) = win::scale_at(at.0, at.1);
        let a = screen::monitor_rects(m).0;
        let room = Room {
            left: (at.0 - a.x) as f32 / s,
            right: (a.x + a.w - at.0) as f32 / s,
            up: (at.1 - a.y) as f32 / s,
            down: (a.y + a.h - at.1) as f32 / s,
        };
        let mut probe = Canvas::new(1.0, 1.0, s, &mut self.fonts);
        let look = marks::layout(&mut probe, mark, text, room);
        let pos = (at.0 - (look.at.0 * s) as i32, at.1 - (look.at.1 * s) as i32);
        self.marks.push(MarkWin { layer: overlay(), mark, look, pos, scale: s, born: Instant::now() });
        self.next = Instant::now();
    }

    fn draw_marks(&mut self, now: Instant) -> bool {
        self.marks.retain(|m| now.duration_since(m.born) < Duration::from_secs(25));
        for m in &mut self.marks {
            let mut c = Canvas::new(m.look.size.0, m.look.size.1, m.scale, &mut self.fonts);
            marks::mark(&mut c, m.mark, &m.look, now.duration_since(m.born).as_secs_f32());
            m.layer.present(c.px.data(), c.px.width(), c.px.height(), m.pos.0, m.pos.1, 255);
        }
        !self.marks.is_empty()
    }

    /// Việc lặt vặt mỗi giây rưỡi.
    fn housekeeping(&mut self) {
        let dark = sys::dark_mode();
        if dark != self.theme.dark {
            self.theme = if dark { DARK } else { LIGHT };
            self.dirty = true;
        }
        let covered = win::fullscreen();
        if covered != self.covered {
            self.covered = covered;
            self.dirty = true;
        }
        if self.mic.as_ref().is_some_and(|m| !m.alive()) {
            log::write(|| "micro bị ngắt".into());
            // Tai nghe vừa rút thì Windows thường đã chuyển sang micro khác, thử mở lại một lần.
            let again = self.panel.phase == Phase::Listening;
            self.stop_listening();
            if again {
                self.listen();
            }
        }
        let quiet = self.panel.t - self.panel.last;
        if self.panel.phase == Phase::Listening && self.heard_at.elapsed() > Duration::from_secs(25) {
            self.stop_listening();
        }
        let resting = self.job.is_none() && self.panel.phase == Phase::Ready && !self.panel.speaking;
        if resting
            && self.panel.open.to == 1.0
            && !self.focused
            && self.panel.hover.is_none()
            && self.panel.input.is_empty()
            && quiet > 14.0
        {
            self.close_panel();
        }
        // Rảnh lâu thì trả bớt bộ nhớ cho máy.
        if resting && self.panel.open.v == 0.0 && quiet > 20.0 && self.prefs.is_none() {
            if !self.trimmed {
                self.trimmed = true;
                self.desk.screen.release();
                self.fonts = Fonts::default();
                self.px = None;
                let _ = unsafe { SetProcessWorkingSetSize(GetCurrentProcess(), usize::MAX, usize::MAX) };
            }
        } else {
            self.trimmed = false;
        }
    }

    // ---- Mở, đóng, lấy tiêu điểm ----

    fn open_panel(&mut self, listen: bool) {
        self.panel.open.to = 1.0;
        self.panel.touch();
        self.dirty = true;
        if self.warmed.elapsed() > Duration::from_secs(60) {
            self.warmed = Instant::now();
            hands::warm(self.client.clone(), self.desk.clone(), false);
        }
        if self.job.is_none() {
            hands::peek(self.desk.clone());
            self.take_focus();
            if listen && self.client.is_some() {
                self.listen();
            }
        }
    }

    fn close_panel(&mut self) {
        self.stop_listening();
        self.give_focus_back();
        self.panel.open.to = 0.0;
        self.panel.input.focus = false;
        self.panel.hover = None;
        self.panel.said = None;
        self.panel.heard.clear();
        self.panel.steps.clear();
        self.panel.touch();
        self.dirty = true;
    }

    fn take_focus(&mut self) {
        let fg = unsafe { GetForegroundWindow() };
        if fg != self.main && !fg.is_invalid() && self.prefs.as_ref().is_none_or(|p| p.1.hwnd != fg) {
            self.back_to = fg;
        }
        self.layer.show();
        wins::focus(self.main);
        self.panel.input.focus = true;
    }

    fn give_focus_back(&mut self) {
        let fg = unsafe { GetForegroundWindow() };
        if fg == self.main && !self.back_to.is_invalid() && unsafe { IsWindow(Some(self.back_to)) }.as_bool() {
            wins::focus(self.back_to);
        }
        self.panel.input.focus = false;
    }

    // ---- Nghe ----

    fn listen(&mut self) {
        self.mic_want = true;
        self.heard_at = Instant::now();
        self.early_used = 0;
        self.ear.deaf.store(false, Ordering::Relaxed);
        if self.mic.is_some() {
            self.panel.phase = Phase::Listening;
        } else if !self.mic_opening {
            self.mic_opening = true;
            hands::open_mic(self.ear.clone(), self.post.clone());
        }
        self.dirty = true;
    }

    fn stop_listening(&mut self) {
        self.mic_want = false;
        if self.job.as_ref().is_some_and(|j| j.early) {
            self.cancel_job();
        }
        self.drop_mic();
        if self.panel.phase == Phase::Listening {
            self.panel.phase = Phase::Ready;
        }
        self.ear.level.store(0, Ordering::Relaxed);
        self.dirty = true;
    }

    fn drop_mic(&mut self) {
        if let Some(m) = self.mic.take() {
            // Đóng micro mất vài chục mili giây, để luồng khác lo.
            std::thread::spawn(move || drop(m));
        }
    }

    fn vad(&mut self, e: VadEvent) {
        self.heard_at = Instant::now();
        self.panel.touch();
        if let Some(j) = self.job.as_ref().filter(|j| !j.early) {
            if let (VadEvent::End(pcm), Some(p), Some(c)) = (e, &self.pending, &self.client)
                && !pcm.is_empty()
            {
                hands::consent(c.clone(), j.id, p.text.clone(), pcm, j.cancel.clone(), self.post.clone());
            }
            return;
        }
        match e {
            VadEvent::Start => self.hush(),
            // Vừa ngừng nói là gửi luôn cho nhanh. Nói tiếp thì bỏ lượt đó đi.
            VadEvent::Pause(pcm) if self.early_used < 2 => {
                self.early_used += 1;
                self.launch(Input::Voice(pcm), true);
            }
            VadEvent::Pause(_) => {}
            VadEvent::Resume => self.cancel_job(),
            // Ho, gõ bàn: chưa ai nói gì cả.
            VadEvent::End(pcm) if pcm.is_empty() => self.early_used = 0,
            VadEvent::End(pcm) => {
                self.early_used = 0;
                if self.job.is_none() {
                    self.launch(Input::Voice(pcm), false);
                }
                self.commit("");
            }
        }
    }

    // ---- Công việc ----

    fn launch(&mut self, input: Input, early: bool) {
        let Some(client) = self.client.clone() else {
            self.open_prefs(true);
            return;
        };
        self.cancel_job();
        self.jobs += 1;
        let job = Job {
            id: self.jobs,
            cancel: Cancel::default(),
            // Mở ở `commit`, sau khi đã trả tiêu điểm cho ứng dụng của người dùng.
            gate: Gate::default(),
            early,
        };
        *self.desk.stop.lock().unwrap() = job.cancel.clone();
        let eng = Engine {
            client,
            desk: self.desk.clone(),
            ui: Arc::new(Bridge { post: self.post.clone(), id: job.id }),
            ask: self.cfg.ask,
            pace: self.cfg.pace,
            notes: self.cfg.notes.clone(),
            memory: self.memory.clone(),
        };
        hands::start(eng, job.id, input, job.cancel.clone(), job.gate.clone(), self.post.clone());
        self.job = Some(job);
    }

    /// Chắc chắn làm: chuyển giao diện sang chế độ làm việc và trả tiêu điểm cho ứng dụng của người dùng.
    fn commit(&mut self, asked: &str) {
        self.hush();
        self.marks.clear();
        self.give_focus_back();
        self.ear.deaf.store(true, Ordering::Relaxed);
        if let Some(j) = &mut self.job {
            j.early = false;
            j.gate.open();
            win::watch(self.main, true);
        }
        self.panel.begin(asked);
        self.panel.open.to = 1.0;
        self.esc = None;
        self.dirty = true;
    }

    fn submit(&mut self, text: &str) {
        let text = text.trim().to_string();
        if text.is_empty() {
            return;
        }
        self.last_text = text.clone();
        self.panel.input.clear();
        if intent::parse(&text) == Some(Local::Stop) {
            self.stop();
            return;
        }
        self.launch(Input::Text(text.clone()), false);
        if self.job.is_some() {
            self.commit(&text);
        }
    }

    fn cancel_job(&mut self) {
        if let Some(j) = self.job.take() {
            j.cancel.cancel();
            win::watch(self.main, false);
        }
        self.answer(false);
    }

    fn stop(&mut self) {
        self.hush();
        let was = self.job.is_some();
        self.cancel_job();
        self.pointer = None;
        self.marks.clear();
        if was {
            log::write(|| "người dùng bấm dừng".into());
            self.panel.finish("Mình dừng rồi nhé.", true);
        }
        self.after_job();
    }

    fn after_job(&mut self) {
        self.ear.deaf.store(false, Ordering::Relaxed);
        self.heard_at = Instant::now();
        self.early_used = 0;
        if self.mic_want && self.mic.is_some() {
            self.panel.phase = Phase::Listening;
        }
        self.dirty = true;
    }

    fn message(&mut self, m: Msg) {
        self.dirty = true;
        let mine = |id: u32, s: &App| s.job.as_ref().is_some_and(|j| j.id == id);
        match m {
            Msg::Ui(id, e) if mine(id, self) => self.show(e),
            Msg::Ask(id, q, answer) if mine(id, self) => {
                self.panel.phase = Phase::Asking;
                self.panel.ask = Some(AskCard { text: q.text.clone(), grave: q.grave });
                self.panel.open.to = 1.0;
                self.panel.touch();
                self.pending =
                    Some(Pending { answer, text: q.text.clone(), since: Instant::now(), grave: q.grave, armed: false });
                let how = if self.mic.is_some() && !q.grave { " Bạn trả lời giúp mình nhé." } else { "" };
                self.speak(&format!("{}{how}", q.text));
            }
            Msg::Done(id, rep) if mine(id, self) => self.done(rep),
            // Việc đã bị hủy thì mọi tin của nó đều bỏ qua.
            Msg::Ui(..) | Msg::Ask(..) | Msg::Done(..) => {}
            Msg::KeyChecked(k, r) => self.key_checked(k, r),
            Msg::Mic(Ok(m)) => {
                self.mic_opening = false;
                if self.mic_want {
                    self.mic = Some(m);
                    if self.job.is_none() {
                        self.panel.phase = Phase::Listening;
                    }
                } else {
                    std::thread::spawn(move || drop(m));
                }
            }
            Msg::Mic(Err(e)) => {
                self.mic_opening = false;
                self.mic_want = false;
                log::write(|| format!("micro: {e}"));
                if self.job.is_none() {
                    self.panel.finish(&e, false);
                }
            }
            Msg::Vad(e) if self.mic_want => self.vad(e),
            Msg::Vad(_) => {}
            Msg::Voice(v) => {
                *self.ear.voice.lock().unwrap() = Some(v.clone());
                self.voice = Some(v);
            }
            Msg::Consent(id, Some(yes)) if mine(id, self) && self.pending.as_ref().is_some_and(|p| !p.grave) => {
                self.answer(yes)
            }
            Msg::Consent(..) => {}
        }
    }

    fn show(&mut self, e: UiEvent) {
        if self.job.as_ref().is_some_and(|j| j.early) {
            return;
        }
        match e {
            UiEvent::Thinking => {
                self.panel.phase = Phase::Thinking;
                self.panel.touch();
            }
            UiEvent::Heard(s) => self.panel.heard = s,
            UiEvent::Doing { label, at } => {
                self.panel.step(&label);
                if let Some((x, y)) = at {
                    self.point_at(x, y);
                }
            }
            UiEvent::Mark { mark, at, text } => self.add_mark(mark, at, &text),
            UiEvent::ClearMarks => self.marks.clear(),
            UiEvent::Yield(on) => self.panel.yielding = on,
            UiEvent::Said { text, ok } => {
                if text.trim().is_empty() {
                    self.panel.finish("", true);
                    self.panel.said = None;
                } else {
                    self.panel.finish(&text, ok);
                    self.speak(&text);
                }
            }
        }
    }

    fn done(&mut self, rep: Report) {
        self.job = None;
        win::watch(self.main, false);
        self.answer(false);
        if self.panel.busy() {
            self.panel.finish(&rep.message, rep.ok);
        }
        self.after_job();
    }

    // ---- Hỏi và trả lời ----

    /// Chỉ nhận phím trả lời sau hơn nửa giây, để người đang gõ dở không lỡ tay đồng ý.
    fn arm_answer_keys(&mut self, now: Instant) {
        if let Some(p) = &mut self.pending
            && !p.armed
            && now.duration_since(p.since) > Duration::from_millis(650)
        {
            p.armed = true;
            win::hotkey(self.main, HK_YES, if p.grave { "ctrl+enter" } else { "enter" });
            win::hotkey(self.main, HK_NO, "esc");
        }
    }

    fn answer(&mut self, yes: bool) {
        if let Some(p) = self.pending.take() {
            win::unhotkey(self.main, HK_YES);
            win::unhotkey(self.main, HK_NO);
            log::write(|| format!("trả lời: {yes}"));
            let _ = p.answer.send(yes);
            self.hush();
            self.panel.ask = None;
            if self.panel.phase == Phase::Asking {
                self.panel.phase = Phase::Thinking;
            }
            self.dirty = true;
        }
    }

    fn hush(&mut self) {
        self.hush.cancel();
        if let Some(v) = self.voice.take() {
            v.stop();
        }
    }

    fn speak(&mut self, text: &str) {
        self.hush();
        if !self.cfg.speak {
            return;
        }
        self.hush = Cancel::default();
        hands::say(
            self.client.clone(),
            text.to_string(),
            self.cfg.voice.clone(),
            self.hush.clone(),
            self.voice_rest.clone(),
            self.post.clone(),
        );
    }

    // ---- Sự kiện ----

    fn event(&mut self, e: Ev) {
        match e {
            Ev::Mouse { hwnd, kind, x, y } => self.mouse(hwnd, kind, x, y),
            Ev::Key { hwnd, vk } if hwnd == self.main => self.panel_key(VIRTUAL_KEY(vk)),
            Ev::Key { vk, .. } => self.prefs_key(VIRTUAL_KEY(vk)),
            Ev::Char { hwnd, c } => {
                let mut b = [0u8; 4];
                let s: &str = c.encode_utf8(&mut b);
                if hwnd == self.main {
                    self.typed(s);
                } else if let Some((p, _)) = &mut self.prefs
                    && let Some(f) = p.field_mut()
                {
                    f.insert(s);
                    self.prefs_edited();
                }
            }
            Ev::Focus { hwnd, on } if hwnd == self.main => {
                self.focused = on;
                self.panel.input.focus = on;
                self.panel.touch();
                self.dirty = true;
            }
            Ev::Focus { on, .. } => {
                if on {
                    self.offer_copied_key();
                }
                self.next_prefs = Instant::now();
            }
            Ev::Hotkey(HK_CALL) => self.called(),
            Ev::Hotkey(HK_YES) => self.answer(true),
            Ev::Hotkey(HK_NO) => self.answer(false),
            Ev::Hotkey(_) => {}
            Ev::TrayClick | Ev::Call => {
                if self.client.is_none() {
                    self.open_prefs(true);
                } else {
                    self.open_panel(false);
                }
            }
            Ev::TrayMenu => self.tray_menu(),
            Ev::Touched => self.desk.touch(),
            Ev::Esc => {
                let now = Instant::now();
                if self.esc.is_some_and(|t| now.duration_since(t) < Duration::from_secs(1)) {
                    self.stop();
                } else {
                    self.esc = Some(now);
                }
            }
            Ev::Display => {
                self.fix_anchor();
                self.px = None;
            }
            Ev::Close(h) if h == self.main => self.close_panel(),
            Ev::Close(_) => self.close_prefs(),
            Ev::Quit => self.quit = true,
            Ev::TaskbarBack => win::tray(self.main, self.icon, true, "Mây"),
        }
    }

    /// Phím gọi Mây: mở ra, hoặc nếu đang mở thì đóng lại.
    fn called(&mut self) {
        if self.client.is_none() {
            self.open_prefs(true);
        } else if self.job.as_ref().is_some_and(|j| !j.early) {
            // Đổi ý giữa chừng: dừng việc cũ rồi nhận câu mới.
            self.stop();
            self.open_panel(self.cfg.listen_on_open);
        } else if self.panel.open.to == 1.0 && (self.focused || self.panel.phase == Phase::Listening) {
            self.hush();
            self.close_panel();
        } else {
            self.open_panel(self.cfg.listen_on_open);
        }
    }

    fn tray_menu(&mut self) {
        let items = [
            ("Gọi Mây", false),
            ("Cài đặt", false),
            ("Luôn hiện bé Mây", self.cfg.show_bot),
            ("", false),
            ("Thoát", false),
        ];
        match win::menu(self.main, &items) {
            1 => self.open_panel(self.cfg.listen_on_open),
            2 => self.open_prefs(false),
            3 => {
                self.cfg.show_bot = !self.cfg.show_bot;
                store::save(&self.cfg);
                self.dirty = true;
            }
            5 => self.quit = true,
            _ => {}
        }
    }

    fn mouse(&mut self, hwnd: HWND, kind: Mouse, px: i32, py: i32) {
        let on_panel = hwnd == self.main;
        let s = if on_panel { self.scale } else { self.prefs_scale };
        let (x, y) = (px as f32 / s, py as f32 / s);
        let hit = if on_panel { self.panel.hits.at(x, y) } else { self.prefs.as_ref().and_then(|p| p.0.hits.at(x, y)) };
        match kind {
            Mouse::Move | Mouse::Leave => {
                if let Some(d) = &mut self.drag {
                    let c = win::cursor();
                    if (c.0 - d.start.0).abs() + (c.1 - d.start.1).abs() > 5 {
                        d.moved = true;
                    }
                    if d.moved {
                        let (gx, gy) = d.grab;
                        if d.prefs {
                            if let Some((_, l)) = &mut self.prefs {
                                l.move_to(c.0 - gx, c.1 - gy);
                            }
                        } else {
                            self.anchor = (c.0 - gx, c.1 - gy);
                            self.fix_anchor();
                        }
                    }
                    return;
                }
                let hover = if kind == Mouse::Leave { None } else { hit };
                let shape = match hover {
                    Some(Id::Input | Id::KeyField | Id::Notes) => 2,
                    None | Some(Id::Drag) => 0,
                    _ => 1,
                };
                win::CURSOR.store(shape, Ordering::Relaxed);
                if on_panel {
                    if self.panel.hover != hover {
                        self.panel.hover = hover;
                        self.dirty = true;
                    }
                } else if let Some((p, _)) = &mut self.prefs
                    && p.hover != hover
                {
                    p.hover = hover;
                    self.next_prefs = Instant::now();
                }
            }
            Mouse::Down => {
                let c = win::cursor();
                let field = matches!(hit, Some(Id::Input | Id::KeyField | Id::Notes));
                if field {
                    self.caret_from_mouse(on_panel, x);
                }
                if on_panel && hit == Some(Id::Bot) {
                    let grab = (c.0 - self.anchor.0, c.1 - self.anchor.1);
                    self.drag = Some(Drag { grab, start: c, moved: false, prefs: false });
                } else if !on_panel && matches!(hit, Some(Id::Drag) | None) {
                    self.drag = Some(Drag { grab: (px, py), start: c, moved: false, prefs: true });
                }
            }
            Mouse::Up => {
                let drag = self.drag.take();
                if drag.as_ref().is_some_and(|d| d.moved) {
                    if on_panel {
                        self.save_pos();
                    }
                    return;
                }
                let Some(id) = hit else { return };
                if on_panel { self.panel_click(id) } else { self.prefs_click(id) }
            }
        }
    }

    fn save_pos(&mut self) {
        let m = win::scale_at(self.anchor.0, self.anchor.1).1;
        let primary = unsafe { MonitorFromPoint(Default::default(), MONITOR_DEFAULTTOPRIMARY) };
        // Chỉ nhớ vị trí trên màn hình chính, màn hình phụ có thể không còn ở lần sau.
        if m == primary {
            let w = screen::monitor_rects(m).1;
            self.cfg.pos = Some(((self.anchor.0 - w.x) * 1000 / w.w.max(1), (self.anchor.1 - w.y) * 1000 / w.h.max(1)));
            store::save(&self.cfg);
        }
    }

    fn caret_from_mouse(&mut self, on_panel: bool, x: f32) {
        let shift = win::key_down(VK_SHIFT);
        let fonts = &mut self.fonts;
        let set = |f: &mut Field, left: f32, size: f32, mask: bool| {
            let x = x - left + f.scroll;
            f.click(x, shift, |s| {
                let s = if mask { "•".repeat(s.chars().count()) } else { s.to_string() };
                fonts.width(&s, size, may_ui::font::Weight::Regular)
            });
        };
        if on_panel {
            if let Some(b) = self.panel.hits.rect(Id::Input) {
                set(&mut self.panel.input, b.x, 15.5, false);
            }
            self.dirty = true;
        } else if let Some((p, _)) = &mut self.prefs {
            for id in [Id::KeyField, Id::Notes] {
                let Some(b) = p.hits.rect(id) else { continue };
                if b.has(x, b.cy()) && p.hover == Some(id) {
                    let mask = id == Id::KeyField && !p.show_key;
                    let f = if id == Id::KeyField { &mut p.key } else { &mut p.notes };
                    set(f, b.x, if id == Id::KeyField { 14.5 } else { 14.0 }, mask);
                }
            }
            self.next_prefs = Instant::now();
        }
    }

    fn panel_click(&mut self, id: Id) {
        self.panel.touch();
        self.dirty = true;
        match id {
            Id::Bot => {
                if self.panel.open.to == 0.0 {
                    self.open_panel(false);
                } else if self.job.is_none() {
                    self.close_panel();
                }
            }
            Id::Input => self.take_focus(),
            Id::Mic => {
                if self.panel.phase == Phase::Listening {
                    self.stop_listening();
                } else {
                    self.hush();
                    self.listen();
                }
            }
            Id::Send => {
                let t = self.panel.input.text();
                self.submit(&t);
            }
            Id::Stop => self.stop(),
            Id::Gear => self.open_prefs(false),
            Id::Yes => self.answer(true),
            Id::No => self.answer(false),
            Id::Tip(i) => self.submit(panel::TIPS[i as usize % panel::TIPS.len()]),
            Id::Dismiss => {
                self.hush();
                self.panel.tips = false;
                self.panel.said = None;
                self.panel.heard.clear();
                self.panel.steps.clear();
            }
            _ => {}
        }
    }

    fn typed(&mut self, s: &str) {
        if self.panel.phase == Phase::Listening {
            // Bắt đầu gõ nghĩa là không muốn nói nữa.
            self.stop_listening();
        }
        if self.panel.phase == Phase::Ready {
            self.panel.input.insert(s);
            self.panel.touch();
            self.dirty = true;
        }
    }

    fn panel_key(&mut self, k: VIRTUAL_KEY) {
        self.panel.touch();
        self.dirty = true;
        match k {
            VK_ESCAPE => {
                self.hush();
                self.close_panel();
            }
            VK_RETURN => {
                let t = self.panel.input.text();
                self.submit(&t);
            }
            VK_UP if self.panel.input.is_empty() => {
                let t = self.last_text.clone();
                self.typed(&t);
            }
            VK_V if win::key_down(VK_CONTROL) => {
                if let Some(s) = sys::clipboard(self.main) {
                    self.typed(&s);
                }
            }
            _ => {
                edit(&mut self.panel.input, k, self.main);
            }
        }
        if let Some(b) = self.panel.hits.rect(Id::Input) {
            win::ime_at(self.main, (b.x * self.scale) as i32, (b.bottom() * self.scale) as i32);
        }
    }

    // ---- Cài đặt ----

    fn open_prefs(&mut self, welcome: bool) {
        if let Some((_, l)) = &self.prefs {
            wins::focus(l.hwnd);
            return;
        }
        self.stop_listening();
        if self.panel.open.to == 1.0 && self.job.is_none() {
            self.close_panel();
        }
        let hwnd = win::window(if welcome { "Chào bạn" } else { "Cài đặt Mây" }, WS_EX_APPWINDOW);
        let mut layer = Layer::new(hwnd, !visible_in_capture());
        layer.top = false;
        let p = Prefs::new(self.cfg.clone(), welcome);
        let (s, m) = win::scale_at(win::cursor().0, win::cursor().1);
        let work = screen::monitor_rects(m).1;
        let (w, h) = p.size();
        // Màn hình thấp thì thu nhỏ lại cho vừa.
        let s = s.min(work.h as f32 / h).max(0.6);
        self.prefs_scale = s;
        layer.pos = (work.x + (work.w - (w * s) as i32) / 2, work.y + ((work.h - (h * s) as i32) / 2).max(0));
        self.prefs = Some((p, layer));
        self.draw_prefs();
        wins::focus(hwnd);
        if welcome && let Some((p, _)) = &mut self.prefs {
            p.set_focus(Some(Id::KeyField));
        }
    }

    fn draw_prefs(&mut self) {
        let Some((p, l)) = &mut self.prefs else { return };
        let wait = p.tick(0.016f32.max(self.next_prefs.elapsed().as_secs_f32().min(0.1)));
        let (w, h) = p.size();
        let mut c = Canvas::new(w, h, self.prefs_scale, &mut self.fonts);
        p.draw(&mut c, self.theme);
        l.present(c.px.data(), c.px.width(), c.px.height(), l.pos.0, l.pos.1, 255);
        self.next_prefs = Instant::now() + Duration::from_millis(wait as u64);
    }

    fn close_prefs(&mut self) {
        self.prefs = None;
        win::hotkey(self.main, HK_CALL, &self.cfg.hotkey);
        if self.client.is_some() && !self.cfg.onboarded {
            self.finish_welcome();
        }
    }

    fn finish_welcome(&mut self) {
        self.cfg.onboarded = true;
        store::save(&self.cfg);
        self.prefs = None;
        self.open_panel(false);
    }

    fn prefs_click(&mut self, id: Id) {
        let Some((p, _)) = &mut self.prefs else { return };
        let was = p.capturing;
        let ask = p.click(id);
        let now = p.capturing;
        if now != was {
            // Đang chọn phím mới thì tạm bỏ phím cũ để bấm lại được chính nó.
            if now {
                win::unhotkey(self.main, HK_CALL);
            } else {
                win::hotkey(self.main, HK_CALL, &self.cfg.hotkey);
            }
        }
        self.prefs_ask(ask);
        self.next_prefs = Instant::now();
    }

    fn prefs_ask(&mut self, a: Ask) {
        match a {
            Ask::Nothing => {}
            Ask::Changed => {
                let Some((p, _)) = &self.prefs else { return };
                let old = std::mem::replace(&mut self.cfg, p.cfg.clone());
                if old.autostart != self.cfg.autostart
                    && let Err(e) = sys::set_autostart(self.cfg.autostart)
                {
                    log::write(|| e);
                }
                store::save(&self.cfg);
            }
            Ask::OpenKeyPage => {
                self.key_page_opened = true;
                let _ = apps::launch(KEY_URL);
            }
            Ask::TestKey(k) => hands::check_key(client_for(&k, &self.cfg), k, self.post.clone()),
            Ask::TestVoice => {
                let on = std::mem::replace(&mut self.cfg.speak, true);
                self.speak("Chào bạn, mình là Mây. Mình giúp gì được cho bạn nào?");
                self.cfg.speak = on;
            }
            Ask::OpenLog => {
                let _ = apps::launch(&store::log_path().display().to_string());
            }
            Ask::Close => self.close_prefs(),
            Ask::Quit => self.quit = true,
            Ask::Start => self.finish_welcome(),
        }
    }

    fn key_checked(&mut self, k: String, r: Result<(), ApiError>) {
        // Hết lượt hay máy chủ bận vẫn nghĩa là khóa đúng.
        let good = matches!(r, Ok(()) | Err(ApiError::Quota(_) | ApiError::Busy));
        let state = match r {
            _ if good && store::set_key(&mut self.cfg, &k) => KeyState::Good,
            Err(ApiError::Auth) => {
                KeyState::Bad("Google báo khóa này không đúng. Bạn tạo khóa khác giúp mình nhé.".into())
            }
            Err(e) => KeyState::Bad(e.to_string()),
            Ok(()) => KeyState::Bad("Windows không mã hóa được khóa nên mình chưa lưu.".into()),
        };
        if state == KeyState::Good {
            store::save(&self.cfg);
            self.client = Some(Arc::new(client_for(&k, &self.cfg)));
        }
        if let Some((p, _)) = &mut self.prefs {
            p.cfg.key_sealed = self.cfg.key_sealed.clone();
            if state == KeyState::Good {
                p.key.clear();
            }
            p.key_state = state;
            self.next_prefs = Instant::now();
        }
    }

    /// Người dùng vừa sang trang Google chép khóa rồi quay lại: điền giúp luôn.
    fn offer_copied_key(&mut self) {
        let Some((p, l)) = &mut self.prefs else { return };
        if !self.key_page_opened || !p.key.is_empty() {
            return;
        }
        if let Some(s) = sys::clipboard(l.hwnd) {
            let s = s.trim();
            if (30..=120).contains(&s.len()) && (s.starts_with("AIza") || s.starts_with("AQ.")) && !s.contains(' ') {
                p.key.set(s);
                self.key_page_opened = false;
            }
        }
    }

    fn prefs_edited(&mut self) {
        let Some((p, _)) = &mut self.prefs else { return };
        if p.focus == Some(Id::Notes) {
            let a = p.notes_edited();
            self.prefs_ask(a);
        } else if matches!(p.key_state, KeyState::Bad(_)) {
            p.key_state = KeyState::None;
        }
        self.next_prefs = Instant::now();
    }

    fn prefs_key(&mut self, k: VIRTUAL_KEY) {
        let Some((p, l)) = &mut self.prefs else { return };
        let hwnd = l.hwnd;
        self.next_prefs = Instant::now();
        if p.capturing {
            if k == VK_ESCAPE {
                self.prefs_click(Id::Hotkey);
            } else if let Some(c) = win::combo_name(k.0) {
                if win::hotkey(self.main, HK_CALL, &c) {
                    let a = p.set_hotkey(&c);
                    self.prefs_ask(a);
                } else {
                    p.hotkey_note = format!("{} đã có ứng dụng khác dùng", pretty(&c));
                }
            }
            return;
        }
        match k {
            VK_ESCAPE => self.close_prefs(),
            VK_TAB => p.tab(win::key_down(VK_SHIFT)),
            VK_RETURN if p.focus == Some(Id::KeyField) => {
                let a = p.submit_key();
                self.prefs_ask(a);
            }
            VK_RETURN | VK_SPACE if p.field_mut().is_none() => {
                if let Some(id) = p.focus {
                    self.prefs_click(id);
                }
            }
            VK_V if win::key_down(VK_CONTROL) => {
                if let Some(s) = sys::clipboard(hwnd)
                    && let Some(f) = p.field_mut()
                {
                    f.insert(&s);
                    self.prefs_edited();
                }
            }
            _ => {
                if let Some(f) = p.field_mut()
                    && edit(f, k, hwnd)
                {
                    self.prefs_edited();
                }
            }
        }
    }
}

/// Cửa sổ chỉ để nhìn, chuột luôn đi xuyên qua.
fn overlay() -> Layer {
    let ex = WS_EX_TOPMOST | WS_EX_TOOLWINDOW | WS_EX_NOACTIVATE | WS_EX_TRANSPARENT;
    Layer::new(win::window("Mây", ex), !visible_in_capture())
}

/// Các phím sửa chữ dùng chung cho mọi ô nhập. Trả về true nếu nội dung đổi.
fn edit(f: &mut Field, k: VIRTUAL_KEY, owner: HWND) -> bool {
    let ctrl = win::key_down(VK_CONTROL);
    let shift = win::key_down(VK_SHIFT);
    match k {
        VK_BACK => f.backspace(ctrl),
        VK_DELETE => f.delete(),
        VK_X if ctrl => {
            let s = f.take_selection();
            if !s.is_empty() {
                sys::set_clipboard(owner, &s);
            }
        }
        VK_C if ctrl => {
            let s = f.selected();
            if !s.is_empty() {
                sys::set_clipboard(owner, &s);
            }
            return false;
        }
        _ => {
            match k {
                VK_LEFT => f.go(if ctrl { Move::WordLeft } else { Move::Left }, shift),
                VK_RIGHT => f.go(if ctrl { Move::WordRight } else { Move::Right }, shift),
                VK_HOME => f.go(Move::Home, shift),
                VK_END => f.go(Move::End, shift),
                VK_A if ctrl => f.select_all(),
                _ => {}
            }
            return false;
        }
    }
    true
}
