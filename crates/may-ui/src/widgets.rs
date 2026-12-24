//! Các mảnh giao diện dùng chung. Mỗi lần vẽ ghi lại vùng bấm được cùng mã của nó.

use crate::canvas::{Align, Canvas, R, r};
use crate::field::Field;
use crate::font::Weight;
use crate::icons::{self, Icon};
use crate::theme::Theme;

/// Mã của mọi thứ bấm được, trên cả thanh lệnh lẫn cửa sổ cài đặt.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Id {
    Bot,
    Input,
    Mic,
    Send,
    Stop,
    Gear,
    Close,
    Yes,
    No,
    Tip(u8),
    Dismiss,
    // Cài đặt
    KeyField,
    KeyEye,
    KeyGet,
    KeySave,
    Hotkey,
    Pace(u8),
    Ask(u8),
    Motor(u8),
    Speak,
    Voice(u8),
    VoiceTest,
    ListenOnOpen,
    Autostart,
    Notes,
    Quit,
    Start,
    LogOpen,
    Drag,
}

#[derive(Default, Debug)]
pub struct Hits(pub Vec<(R, Id)>);

impl Hits {
    pub fn at(&self, x: f32, y: f32) -> Option<Id> {
        self.0.iter().rev().find(|(b, _)| b.has(x, y)).map(|h| h.1)
    }
    pub fn rect(&self, id: Id) -> Option<R> {
        self.0.iter().rev().find(|h| h.1 == id).map(|h| h.0)
    }
}

/// Bút vẽ kèm màu, vùng bấm và thứ đang được trỏ tới.
pub struct Pen<'a, 'f> {
    pub c: &'a mut Canvas<'f>,
    pub th: Theme,
    pub hits: &'a mut Hits,
    pub hover: Option<Id>,
    /// Thứ đang được chọn bằng phím Tab.
    pub focus: Option<Id>,
    pub t: f32,
}

impl Pen<'_, '_> {
    pub fn hot(&self, id: Id) -> bool {
        self.hover == Some(id)
    }

    fn focus_ring(&mut self, id: Id, b: R, rad: f32) {
        if self.focus == Some(id) {
            self.c.border(b.grow(3.5), rad + 3.5, self.th.accent.a(0.75), 2.0);
        }
    }

    pub fn label(&mut self, s: &str, x: f32, y: f32, size: f32, bold: bool, dim: bool) {
        let col = if dim { self.th.dim } else { self.th.ink };
        self.c.text(s, x, y, size, if bold { Weight::Bold } else { Weight::Regular }, col, Align::Left, None);
    }

    /// Nút tròn chỉ có biểu tượng.
    pub fn icon_button(&mut self, id: Id, i: Icon, x: f32, y: f32, rad: f32, filled: Option<crate::canvas::Rgba>) {
        let b = r(x - rad, y - rad, rad * 2.0, rad * 2.0);
        let hot = self.hot(id);
        match filled {
            Some(col) => {
                self.c.circle(x, y, rad, if hot { col.mix(self.th.ink, 0.12) } else { col });
                icons::draw(self.c, i, x, y, rad * 1.12, self.th.on_accent);
            }
            None => {
                if hot {
                    self.c.circle(x, y, rad, self.th.hover);
                }
                icons::draw(self.c, i, x, y, rad * 1.12, if hot { self.th.ink } else { self.th.dim });
            }
        }
        self.focus_ring(id, b, rad);
        self.hits.0.push((b, id));
    }

    pub fn button(&mut self, id: Id, s: &str, b: R, primary: bool) {
        let hot = self.hot(id);
        let (bg, fg) = match (primary, hot) {
            (true, false) => (self.th.accent, self.th.on_accent),
            (true, true) => (self.th.accent.mix(self.th.ink, 0.14), self.th.on_accent),
            (false, false) => (self.th.soft, self.th.ink),
            (false, true) => (self.th.hover, self.th.ink),
        };
        self.c.rrect(b, b.h / 2.0, bg);
        let size = 14.0;
        self.c.text(s, b.cx(), b.cy() - size * 0.74, size, Weight::Bold, fg, Align::Center, None);
        self.focus_ring(id, b, b.h / 2.0);
        self.hits.0.push((b, id));
    }

    pub fn button_w(&mut self, s: &str) -> f32 {
        self.c.text_width(s, 14.0, Weight::Bold) + 34.0
    }

    pub fn toggle(&mut self, id: Id, on: f32, x: f32, y: f32) {
        let b = r(x, y, 44.0, 26.0);
        let off = if self.th.dark { self.th.line } else { self.th.dim.mix(self.th.card, 0.45) };
        self.c.rrect(b, 13.0, off.mix(self.th.accent, on));
        self.c.circle(x + 13.0 + on * 18.0, y + 13.0, 9.6, crate::canvas::rgb(0xFFFFFF));
        self.focus_ring(id, b, 13.0);
    }

    /// Dãy lựa chọn liền nhau. `pos` là vị trí ô chọn, có thể ở giữa hai ô khi đang trượt.
    pub fn segments(&mut self, b: R, names: &[&str], pos: f32, id: impl Fn(u8) -> Id) {
        self.c.rrect(b, 12.0, self.th.soft);
        let w = (b.w - 6.0) / names.len() as f32;
        let sel = r(b.x + 3.0 + pos * w, b.y + 3.0, w, b.h - 6.0);
        self.c.shadow(sel, 9.5, 4.0, 1.0, self.th.shadow.a(self.th.shadow.3 * 0.5));
        self.c.rrect(sel, 9.5, if self.th.dark { self.th.line } else { self.th.card });
        for (i, n) in names.iter().enumerate() {
            let cell = r(b.x + 3.0 + i as f32 * w, b.y + 3.0, w, b.h - 6.0);
            let on = (pos - i as f32).abs() < 0.5;
            let me = id(i as u8);
            let col = if on || self.hot(me) { self.th.ink } else { self.th.dim };
            let weight = if on { Weight::Bold } else { Weight::Regular };
            self.c.text(n, cell.cx(), cell.cy() - 10.0, 13.5, weight, col, Align::Center, None);
            self.focus_ring(me, cell, 9.5);
            self.hits.0.push((cell, me));
        }
    }

    /// Chữ trong ô nhập, có vùng chọn, dấu nhắc và tự cuộn ngang.
    pub fn field(&mut self, id: Id, f: &mut Field, b: R, size: f32, hint: &str, mask: bool) {
        let shown = shown(f, mask);
        let (a, z) = f.selection();
        let at = |c: &mut Canvas, n: usize| c.text_width(&prefix(&shown, n), size, Weight::Regular);
        let caret = at(self.c, f.caret());
        let full = at(self.c, usize::MAX);
        f.scroll = f.scroll.clamp((caret - b.w + 4.0).max(0.0), caret).min((full - b.w + 4.0).max(0.0));
        let (x, y) = (b.x - f.scroll, b.cy() - size * 0.725);
        if f.is_empty() {
            self.c.text(hint, b.x, y, size, Weight::Regular, self.th.dim, Align::Left, Some(b));
        } else {
            if a != z && f.focus {
                let (xa, xz) = (x + at(self.c, a), x + at(self.c, z));
                let (xa, xz) = (xa.max(b.x), xz.min(b.right()));
                self.c.rrect(r(xa, b.cy() - size * 0.78, xz - xa, size * 1.56), 4.0, self.th.accent.a(0.28));
            }
            self.c.text(&shown, x, y, size, Weight::Regular, self.th.ink, Align::Left, Some(b));
        }
        if f.focus && self.t % 1.06 < 0.58 {
            self.c.rrect(r(x + caret, b.cy() - size * 0.68, 1.8, size * 1.36), 0.9, self.th.accent);
        }
        self.hits.0.push((b, id));
    }
}

pub fn shown(f: &Field, mask: bool) -> String {
    if mask { "•".repeat(f.len()) } else { f.text() }
}

fn prefix(s: &str, n: usize) -> String {
    s.chars().take(n).collect()
}

/// Giá trị trượt dần về đích, độc lập với tốc độ khung hình.
#[derive(Clone, Copy, Debug, Default)]
pub struct Slide {
    pub v: f32,
    pub to: f32,
}

impl Slide {
    pub fn at(v: f32) -> Slide {
        Slide { v, to: v }
    }
    /// Trả về true nếu còn đang trượt.
    pub fn tick(&mut self, dt: f32, speed: f32) -> bool {
        let d = self.to - self.v;
        if d.abs() < 0.004 {
            self.v = self.to;
            return false;
        }
        self.v += d * (1.0 - (-dt * speed).exp());
        true
    }
}
