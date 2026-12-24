//! Cửa sổ cài đặt và màn hình chào lần đầu. Sửa trực tiếp vào `Config`, nơi gọi lưu lại khi có thay đổi.

use crate::bot::{self, Face, Mood};
use crate::canvas::{Align, Canvas, R, r};
use crate::field::Field;
use crate::font::Weight;
use crate::icons::Icon;
use crate::theme::Theme;
use crate::widgets::{Hits, Id, Pen, Slide};
use may_core::config::{Config, Motor, Pace};
use may_core::policy::AskLevel;

pub const M: f32 = 24.0;
const W: f32 = 580.0;
pub const VOICES: [(&str, &str); 4] = [("Leda", "Leda"), ("Aoede", "Aoede"), ("Puck", "Puck"), ("Charon", "Charon")];
pub const KEY_URL: &str = "https://aistudio.google.com/apikey";

#[derive(Clone, Debug, PartialEq, Default)]
pub enum KeyState {
    #[default]
    None,
    /// Đã có khóa lưu trong máy.
    Saved,
    Checking,
    Good,
    Bad(String),
}

/// Việc cửa sổ cài đặt nhờ ứng dụng làm.
#[derive(Clone, Debug, PartialEq)]
pub enum Ask {
    Nothing,
    /// Cấu hình vừa đổi, cần lưu và áp dụng.
    Changed,
    OpenKeyPage,
    TestKey(String),
    TestVoice,
    OpenLog,
    Close,
    Quit,
    /// Xong màn hình chào.
    Start,
}

pub struct Prefs {
    pub welcome: bool,
    pub cfg: Config,
    pub key: Field,
    pub notes: Field,
    pub show_key: bool,
    pub key_state: KeyState,
    /// Đang chờ người dùng nhấn tổ hợp phím mới.
    pub capturing: bool,
    /// Lời nhắc cạnh nút chọn phím, ví dụ phím đã bị ứng dụng khác giữ.
    pub hotkey_note: String,
    pub hover: Option<Id>,
    pub focus: Option<Id>,
    pub hits: Hits,
    pub t: f32,
    slides: [Slide; 7],
}

impl Prefs {
    pub fn new(cfg: Config, welcome: bool) -> Prefs {
        let mut p = Prefs {
            welcome,
            key: Field::new("", 200),
            notes: Field::new(&cfg.notes, 600),
            key_state: if cfg.key_sealed.is_empty() { KeyState::None } else { KeyState::Saved },
            cfg,
            show_key: false,
            capturing: false,
            hotkey_note: String::new(),
            hover: None,
            focus: None,
            hits: Hits::default(),
            t: 0.0,
            slides: Default::default(),
        };
        p.aim();
        for s in &mut p.slides {
            s.v = s.to;
        }
        p
    }

    fn aim(&mut self) {
        let on = |b: bool| if b { 1.0 } else { 0.0 };
        let c = &self.cfg;
        let v = [
            on(c.speak),
            on(c.listen_on_open),
            on(c.autostart),
            c.pace as u8 as f32,
            c.ask as u8 as f32,
            c.motor as u8 as f32,
            VOICES.iter().position(|v| v.0 == c.voice).unwrap_or(0) as f32,
        ];
        for (s, to) in self.slides.iter_mut().zip(v) {
            s.to = to;
        }
    }

    pub fn size(&self) -> (f32, f32) {
        (W + M * 2.0, if self.welcome { 540.0 } else { 736.0 } + M * 2.0)
    }

    /// Trả về số mili giây nên đợi trước khung hình kế tiếp.
    pub fn tick(&mut self, dt: f32) -> u32 {
        self.t += dt;
        let mut moving = false;
        for s in &mut self.slides {
            moving |= s.tick(dt, 20.0);
        }
        if moving {
            16
        } else if self.welcome {
            45
        } else {
            120
        }
    }

    pub fn field_mut(&mut self) -> Option<&mut Field> {
        match self.focus {
            Some(Id::KeyField) => Some(&mut self.key),
            Some(Id::Notes) => Some(&mut self.notes),
            _ => None,
        }
    }

    pub fn set_focus(&mut self, id: Option<Id>) {
        self.focus = id;
        self.key.focus = id == Some(Id::KeyField);
        self.notes.focus = id == Some(Id::Notes);
    }

    /// Tab đi qua mọi thứ bấm được theo thứ tự vẽ.
    pub fn tab(&mut self, back: bool) {
        let ids: Vec<Id> = self.hits.0.iter().map(|h| h.1).filter(|i| !matches!(i, Id::Drag | Id::Bot)).collect();
        if ids.is_empty() {
            return;
        }
        let n = ids.len();
        let i = match self.focus.and_then(|f| ids.iter().position(|i| *i == f)) {
            Some(i) if back => (i + n - 1) % n,
            Some(i) => (i + 1) % n,
            None => 0,
        };
        self.set_focus(Some(ids[i]));
    }

    /// Nội dung ô ghi chú vừa đổi.
    pub fn notes_edited(&mut self) -> Ask {
        self.cfg.notes = self.notes.text();
        Ask::Changed
    }

    pub fn set_hotkey(&mut self, combo: &str) -> Ask {
        self.capturing = false;
        self.hotkey_note.clear();
        self.cfg.hotkey = combo.to_string();
        Ask::Changed
    }

    pub fn click(&mut self, id: Id) -> Ask {
        if id != Id::Hotkey {
            self.capturing = false;
        }
        let out = match id {
            Id::KeyField | Id::Notes => {
                self.set_focus(Some(id));
                return Ask::Nothing;
            }
            Id::KeyEye => {
                self.show_key = !self.show_key;
                Ask::Nothing
            }
            Id::KeyGet => Ask::OpenKeyPage,
            Id::KeySave => self.submit_key(),
            Id::Hotkey => {
                self.capturing = !self.capturing;
                Ask::Nothing
            }
            Id::Pace(i) => {
                self.cfg.pace = [Pace::Fast, Pace::Normal, Pace::Slow][i.min(2) as usize];
                Ask::Changed
            }
            Id::Ask(i) => {
                self.cfg.ask = if i == AskLevel::Always as u8 { AskLevel::Always } else { AskLevel::Risky };
                Ask::Changed
            }
            Id::Motor(i) => {
                self.cfg.motor = if i == Motor::Live as u8 { Motor::Live } else { Motor::Fast };
                Ask::Changed
            }
            Id::Speak => {
                self.cfg.speak = !self.cfg.speak;
                Ask::Changed
            }
            Id::Voice(i) => {
                self.cfg.voice = VOICES[(i as usize).min(VOICES.len() - 1)].0.into();
                Ask::Changed
            }
            Id::VoiceTest => Ask::TestVoice,
            Id::ListenOnOpen => {
                self.cfg.listen_on_open = !self.cfg.listen_on_open;
                Ask::Changed
            }
            Id::Autostart => {
                self.cfg.autostart = !self.cfg.autostart;
                Ask::Changed
            }
            Id::LogOpen => Ask::OpenLog,
            Id::Close => Ask::Close,
            Id::Quit => Ask::Quit,
            Id::Start => match self.key_state {
                KeyState::Good | KeyState::Saved => Ask::Start,
                _ => self.submit_key(),
            },
            _ => Ask::Nothing,
        };
        self.aim();
        out
    }

    pub fn submit_key(&mut self) -> Ask {
        // Hay bị dán kèm dấu cách, dấu nháy hoặc xuống dòng.
        let k: String = self.key.text().chars().filter(|c| c.is_ascii_graphic() && !"\"'`".contains(*c)).collect();
        if k.len() < 20 {
            self.key_state = KeyState::Bad("Khóa này ngắn quá. Bạn sao chép lại đủ cả chuỗi nhé.".into());
            return Ask::Nothing;
        }
        self.key_state = KeyState::Checking;
        Ask::TestKey(k)
    }

    pub fn draw(&mut self, c: &mut Canvas, th: Theme) {
        let mut hits = std::mem::take(&mut self.hits);
        hits.0.clear();
        let (w, h) = self.size();
        let card = r(M, M, w - M * 2.0, h - M * 2.0);
        let mut p = Pen { c, th, hits: &mut hits, hover: self.hover, focus: self.focus, t: self.t };
        if matches!(p.focus, Some(Id::KeyField | Id::Notes)) {
            p.focus = None;
        }
        p.c.shadow(card, 26.0, 22.0, 7.0, th.shadow);
        p.c.rrect(card, 26.0, th.card);
        p.c.border(card, 26.0, th.line, 1.0);
        p.hits.0.push((r(card.x, card.y, card.w, 64.0), Id::Drag));
        p.icon_button(Id::Close, Icon::Close, card.right() - 32.0, card.y + 32.0, 16.0, None);
        if self.welcome {
            self.draw_welcome(&mut p, card)
        } else {
            self.draw_prefs(&mut p, card)
        }
        self.hits = hits;
    }

    fn draw_welcome(&mut self, p: &mut Pen, b: R) {
        let th = p.th;
        let mood = match &self.key_state {
            KeyState::Good | KeyState::Saved => Mood::Happy,
            KeyState::Checking => Mood::Think,
            KeyState::Bad(_) => Mood::Oops,
            KeyState::None => Mood::Idle,
        };
        let look = if self.key.focus { (-0.2, 0.9) } else { (0.0, 0.0) };
        bot::draw(p.c, b.cx(), b.y + 92.0, 128.0, &Face { mood, look, level: 0.0 }, self.t);
        let mut y = b.y + 166.0;
        p.c.text("Chào bạn, mình là Mây", b.cx(), y, 26.0, Weight::Bold, th.ink, Align::Center, None);
        y += 44.0;
        let intro = "Bạn nói hoặc gõ, mình tự dùng máy tính giúp bạn. Mình chạy bằng AI Gemini của Google, nên cần một khóa miễn phí.";
        for l in p.c.wrap(intro, 15.0, Weight::Regular, b.w - 110.0, 3) {
            p.c.text(&l, b.cx(), y, 15.0, Weight::Regular, th.dim, Align::Center, None);
            y += 23.0;
        }
        y += 18.0;
        let (x, w) = (b.x + 40.0, b.w - 80.0);
        let gw = p.button_w("Lấy khóa miễn phí");
        p.label("Bấm nút bên cạnh, đăng nhập Google,", x, y + 0.0, 14.0, false, false);
        p.label("tạo khóa rồi dán vào ô dưới.", x, y + 20.0, 14.0, false, false);
        p.button(Id::KeyGet, "Lấy khóa miễn phí", r(x + w - gw, y + 1.0, gw, 38.0), false);
        y += 56.0;
        self.key_box(p, r(x, y, w, 46.0));
        y += 54.0;
        self.key_note(p, x, y, w);
        let (s, ready) = match self.key_state {
            KeyState::Checking => ("Đang kiểm tra…", false),
            KeyState::Good | KeyState::Saved => ("Bắt đầu dùng Mây", true),
            _ => ("Kiểm tra khóa", !self.key.is_empty()),
        };
        let bw = p.button_w(s).max(190.0);
        p.button(Id::Start, s, r(b.cx() - bw / 2.0, b.bottom() - 66.0, bw, 42.0), ready);
    }

    fn key_box(&mut self, p: &mut Pen, b: R) {
        let th = p.th;
        p.c.rrect(b, 13.0, th.soft);
        let edge = if matches!(self.key_state, KeyState::Bad(_)) {
            th.danger
        } else if self.key.focus {
            th.accent
        } else {
            th.line
        };
        p.c.border(b, 13.0, edge, 1.6);
        let hint = if self.key_state == KeyState::Saved {
            "Đã có khóa. Dán khóa mới nếu muốn đổi"
        } else {
            "Dán khóa Gemini vào đây"
        };
        p.field(
            Id::KeyField,
            &mut self.key,
            r(b.x + 14.0, b.y + 4.0, b.w - 60.0, b.h - 8.0),
            14.5,
            hint,
            !self.show_key,
        );
        if !self.key.is_empty() {
            let i = if self.show_key { Icon::EyeOff } else { Icon::Eye };
            p.icon_button(Id::KeyEye, i, b.right() - 25.0, b.cy(), 16.0, None);
        }
    }

    fn key_note(&mut self, p: &mut Pen, x: f32, y: f32, w: f32) {
        let th = p.th;
        let (s, col) = match &self.key_state {
            KeyState::Bad(e) => (e.as_str(), th.danger),
            KeyState::Good => ("Khóa dùng được. Đã mã hóa và chỉ lưu trong máy này.", th.good),
            KeyState::Checking => ("Đang hỏi Google xem khóa có dùng được không…", th.dim),
            _ => (
                "Lưu ý: ở gói miễn phí, Google có thể dùng ảnh màn hình và lời bạn nói để cải thiện sản phẩm của họ. Đừng nhờ Mây khi đang mở thứ riêng tư.",
                th.dim,
            ),
        };
        for (i, l) in p.c.wrap(s, 12.5, Weight::Regular, w, 3).iter().enumerate() {
            p.c.text(l, x, y + i as f32 * 18.0, 12.5, Weight::Regular, col, Align::Left, None);
        }
    }

    fn draw_prefs(&mut self, p: &mut Pen, b: R) {
        let th = p.th;
        let (x, w) = (b.x + 32.0, b.w - 64.0);
        let cx = x + 178.0;
        let cw = w - 178.0;
        p.c.text("Cài đặt", x, b.y + 16.0, 21.0, Weight::Bold, th.ink, Align::Left, None);
        let mut y = b.y + 72.0;
        p.label("Khóa Gemini", x, y + 11.0, 14.5, true, false);
        self.key_box(p, r(cx, y, cw, 42.0));
        y += 50.0;
        let checking = self.key_state == KeyState::Checking;
        let s = if checking { "Đang kiểm tra…" } else { "Kiểm tra và lưu" };
        let sw = p.button_w(s);
        p.button(Id::KeySave, s, r(cx, y, sw, 34.0), !self.key.is_empty() && !checking);
        let gw = p.button_w("Lấy khóa miễn phí");
        p.button(Id::KeyGet, "Lấy khóa miễn phí", r(cx + sw + 10.0, y, gw, 34.0), false);
        y += 42.0;
        self.key_note(p, cx, y, cw);
        y += 72.0;
        p.c.rrect(r(x, y - 8.0, w, 1.0), 0.0, th.line);
        y += 10.0;

        p.label("Phím gọi Mây", x, y + 8.0, 14.5, true, false);
        let s = if self.capturing { "Nhấn tổ hợp phím mới…".into() } else { pretty(&self.cfg.hotkey) };
        let kw = p.button_w(&s);
        p.button(Id::Hotkey, &s, r(cx, y, kw, 36.0), self.capturing);
        if !self.hotkey_note.is_empty() {
            let l = p.c.wrap(&self.hotkey_note, 12.5, Weight::Regular, cw - kw - 14.0, 2);
            for (i, l) in l.iter().enumerate() {
                p.c.text(
                    l,
                    cx + kw + 14.0,
                    y + 1.0 + i as f32 * 17.0,
                    12.5,
                    Weight::Regular,
                    th.danger,
                    Align::Left,
                    None,
                );
            }
        }
        y += 48.0;

        p.label("Hỏi trước khi", x, y + 8.0, 14.5, true, false);
        let mut names = [""; 2];
        names[AskLevel::Risky as usize] = "Việc quan trọng";
        names[AskLevel::Always as usize] = "Mọi thao tác";
        p.segments(r(cx, y, cw, 38.0), &names, self.slides[4].v, Id::Ask);
        y += 50.0;

        p.label("Tốc độ thao tác", x, y + 8.0, 14.5, true, false);
        p.segments(r(cx, y, cw, 38.0), &["Nhanh", "Vừa", "Chậm"], self.slides[3].v, Id::Pace);
        y += 50.0;

        p.label("Cách kết nối", x, y + 8.0, 14.5, true, false);
        p.segments(r(cx, y, cw, 38.0), &["Nhanh", "Liền mạch (thử)"], self.slides[5].v, Id::Motor);
        y += 50.0;

        p.label("Giọng nói", x, y + 8.0, 14.5, true, false);
        let names: Vec<&str> = VOICES.iter().map(|v| v.1).collect();
        let tw = p.button_w("Nghe thử");
        p.segments(r(cx, y, cw - tw - 10.0, 38.0), &names, self.slides[6].v, Id::Voice);
        p.button(Id::VoiceTest, "Nghe thử", r(cx + cw - tw, y + 2.0, tw, 34.0), false);
        y += 52.0;

        let rows = [
            (Id::Speak, "Mây trả lời thành tiếng", self.slides[0].v),
            (Id::ListenOnOpen, "Bật micro ngay khi gọi Mây", self.slides[1].v),
            (Id::Autostart, "Mở cùng Windows", self.slides[2].v),
        ];
        for (id, s, v) in rows {
            let row = r(x - 10.0, y, w + 20.0, 38.0);
            if p.hot(id) {
                p.c.rrect(row, 12.0, th.soft);
            }
            p.label(s, x, y + 8.0, 14.5, true, false);
            p.toggle(id, v, x + w - 44.0, y + 6.0);
            p.hits.0.push((row, id));
            y += 40.0;
        }
        y += 8.0;
        p.label("Dặn Mây thêm", x, y + 9.0, 14.5, true, false);
        let nb = r(cx, y, cw, 40.0);
        p.c.rrect(nb, 13.0, th.soft);
        p.c.border(nb, 13.0, if self.notes.focus { th.accent } else { th.line }, 1.6);
        p.field(
            Id::Notes,
            &mut self.notes,
            r(cx + 14.0, y + 4.0, cw - 28.0, 32.0),
            14.0,
            "Ví dụ: mình hay dùng Cốc Cốc",
            false,
        );

        let y = b.bottom() - 46.0;
        let lw = p.button_w("Mở nhật ký");
        p.button(Id::LogOpen, "Mở nhật ký", r(x, y, lw, 32.0), false);
        let qw = p.button_w("Thoát Mây");
        p.button(Id::Quit, "Thoát Mây", r(x + w - qw, y, qw, 32.0), false);
    }
}

/// "ctrl+shift+space" thành "Ctrl + Shift + Space".
pub fn pretty(combo: &str) -> String {
    combo
        .split('+')
        .map(|k| {
            let mut c = k.trim().chars();
            c.next().map(|f| f.to_uppercase().collect::<String>() + c.as_str()).unwrap_or_default()
        })
        .collect::<Vec<_>>()
        .join(" + ")
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::font::Fonts;
    use crate::theme::LIGHT;

    fn render(p: &mut Prefs) {
        let (w, h) = p.size();
        let mut f = Fonts::default();
        let mut c = Canvas::new(w, h, 1.0, &mut f);
        p.draw(&mut c, LIGHT);
        for (b, id) in &p.hits.0 {
            assert!(b.x >= M && b.y >= M && b.right() <= w - M && b.bottom() <= h - M, "{id:?} tràn ra ngoài {b:?}");
        }
    }

    #[test]
    fn doi_cai_dat() {
        let mut p = Prefs::new(Config::default(), false);
        render(&mut p);
        for id in [Id::KeySave, Id::Hotkey, Id::Speak, Id::Voice(3), Id::Notes, Id::Quit, Id::LogOpen] {
            assert!(p.hits.rect(id).is_some(), "thiếu {id:?}");
        }
        let was = p.cfg.speak;
        assert_eq!(p.click(Id::Speak), Ask::Changed);
        assert_ne!(p.cfg.speak, was);
        assert_eq!(p.click(Id::Pace(2)), Ask::Changed);
        assert_eq!(p.cfg.pace, Pace::Slow);
        p.click(Id::Hotkey);
        assert!(p.capturing);
        p.set_hotkey("ctrl+alt+m");
        assert_eq!(pretty(&p.cfg.hotkey), "Ctrl + Alt + M");
    }

    #[test]
    fn nhap_khoa() {
        let mut p = Prefs::new(Config::default(), true);
        render(&mut p);
        p.click(Id::KeyField);
        p.field_mut().unwrap().insert("  ngan \n");
        assert_eq!(p.click(Id::Start), Ask::Nothing);
        assert!(matches!(p.key_state, KeyState::Bad(_)));
        p.key.set(" \"khoa-gia-dung-de-thu-nghiem-12345\"\n");
        assert_eq!(p.click(Id::Start), Ask::TestKey("khoa-gia-dung-de-thu-nghiem-12345".into()));
        p.key_state = KeyState::Good;
        render(&mut p);
        assert_eq!(p.click(Id::Start), Ask::Start);
    }

    #[test]
    fn di_bang_phim_tab() {
        let mut p = Prefs::new(Config::default(), false);
        render(&mut p);
        let n = p.hits.0.len();
        for _ in 0..n {
            p.tab(false);
        }
        p.tab(true);
        assert!(p.focus.is_some());
    }
}
