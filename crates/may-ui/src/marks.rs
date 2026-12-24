//! Lớp chỉ dẫn trên màn hình: con trỏ Mây con, vòng tròn, mũi tên, ghi chú, gợn sóng khi bấm.

use crate::bot::{self, Face, Mood};
use crate::canvas::{Align, Canvas, R, r, rgb};
use crate::font::Weight;
use crate::theme::{CORAL, SKY};
use may_core::action::Mark;

/// Khung cần dành cho con trỏ, tâm là điểm nó chỉ vào.
pub const POINTER: (f32, f32) = (92.0, 84.0);
pub const TIP: (f32, f32) = (22.0, 20.0);

/// Con trỏ của Mây: mũi tên xanh, có Mây con bám theo sau.
pub fn pointer(c: &mut Canvas, t: f32, press: f32) {
    let (x, y) = TIP;
    if press > 0.0 && press < 1.0 {
        c.ring(x, y, 4.0 + press * 15.0, SKY.a((1.0 - press) * 0.9), 3.2);
    }
    let k = 1.0 - (press * std::f32::consts::PI).sin().max(0.0) * 0.14;
    c.around(x, y, 0.0, k, k, |c| {
        let mut p = tiny_skia::PathBuilder::new();
        for (i, (a, b)) in
            [(0.0, 0.0), (0.0, 23.0), (6.0, 17.8), (10.2, 26.4), (14.6, 24.2), (10.6, 16.0), (18.4, 15.4)]
                .iter()
                .enumerate()
        {
            if i == 0 { p.move_to(x + a, y + b) } else { p.line_to(x + a, y + b) }
        }
        p.close();
        if let Some(p) = p.finish() {
            c.stroke(&p, rgb(0xFFFFFF), 5.0);
            c.fill(&p, SKY);
        }
    });
    bot::draw(c, x + 42.0, y + 35.0, 36.0, &Face { mood: Mood::Work, look: (-1.0, -0.8), level: 0.0 }, t);
}

/// Khoảng trống từ điểm đích tới bốn mép màn hình, để chỉ dẫn không bị cắt.
#[derive(Clone, Copy, Debug)]
pub struct Room {
    pub left: f32,
    pub right: f32,
    pub up: f32,
    pub down: f32,
}

impl Default for Room {
    fn default() -> Self {
        Room { left: 1e4, right: 1e4, up: 1e4, down: 1e4 }
    }
}

pub struct Layout {
    pub size: (f32, f32),
    /// Vị trí điểm đích trong khung.
    pub at: (f32, f32),
    note: R,
    lines: Vec<String>,
    /// Lật mũi tên theo chiều ngang, chiều dọc.
    flip: (bool, bool),
}

const SIZE: f32 = 15.0;
const LINE: f32 = 22.0;

pub fn layout(c: &mut Canvas, m: Mark, text: &str, room: Room) -> Layout {
    let lines = if text.trim().is_empty() { vec![] } else { c.wrap(text, SIZE, Weight::Bold, 260.0, 4) };
    let (nw, nh) = if lines.is_empty() {
        (0.0, 0.0)
    } else {
        let w = lines.iter().map(|l| c.text_width(l, SIZE, Weight::Bold)).fold(0.0, f32::max);
        (w + 28.0, lines.len() as f32 * LINE + 18.0)
    };
    // Khoảng cách từ đích tới ghi chú, và phần dư phía bên kia đích.
    let (gap, back) = match m {
        Mark::Circle => (54.0, 50.0),
        Mark::Arrow => (82.0, 14.0),
        Mark::Note => (22.0, 6.0),
    };
    let h = back + gap + nh + 12.0;
    let fy = room.down < gap + nh + 12.0 && room.up > room.down;
    let ay = if fy { h - back } else { back };
    let ny = if fy { 10.0 } else { h - nh - 10.0 };
    let (w, ax, nx, fx) = if m == Mark::Arrow {
        let w = nw.max(60.0) + 70.0;
        let fx = room.right < w - 14.0 && room.left > room.right;
        (w, if fx { w - 14.0 } else { 14.0 }, if fx { 12.0 } else { w - nw - 12.0 }, fx)
    } else {
        let w = nw.max(88.0) + 24.0;
        let side = if m == Mark::Circle { 50.0 } else { 34.0 };
        let mut ax = w / 2.0;
        if room.left < ax {
            ax = room.left.max(side);
        } else if room.right < w - ax {
            ax = w - room.right.max(side);
        }
        (w, ax, (w - nw) / 2.0, false)
    };
    Layout { size: (w, h), at: (ax, ay), note: r(nx, ny, nw, nh), lines, flip: (fx, fy) }
}

/// Vẽ một chỉ dẫn. `age` là số giây từ lúc hiện.
pub fn mark(c: &mut Canvas, m: Mark, l: &Layout, age: f32) {
    // Vẽ dần ra như nét bút, xong trong một phần ba giây.
    let p = 1.0 - (1.0 - (age / 0.35).min(1.0)).powi(3);
    let pulse = (age * 3.4).sin() * 0.5 + 0.5;
    let (at, b) = (l.at, l.note);
    match m {
        Mark::Circle => {
            let rad = 36.0 + pulse * 3.0;
            let n = (48.0 * p) as usize + 1;
            let pts: Vec<(f32, f32)> = (0..=n)
                .map(|i| {
                    let a = -1.9 + i as f32 / 48.0 * 6.6;
                    let q = rad + i as f32 * 0.06;
                    (at.0 + a.cos() * q, at.1 + a.sin() * q * 0.96)
                })
                .collect();
            c.line(&pts, rgb(0xFFFFFF).a(0.95), 9.0);
            c.line(&pts, CORAL, 5.0);
        }
        Mark::Arrow => {
            let (sx, sy) = (if l.flip.0 { -1.0 } else { 1.0 }, if l.flip.1 { -1.0 } else { 1.0 });
            let d = 2.0 + 5.0 * pulse;
            let q = |x: f32, y: f32| (at.0 + (d + x) * sx, at.1 + (d + y) * sy);
            for (col, k) in [(rgb(0xFFFFFF).a(0.95), 9.5), (CORAL, 5.5)] {
                c.curve(q(48.0 * p, 62.0 * p), q(44.0 * p, 18.0 * p), q(0.0, 0.0), col, k);
                c.line(&[q(20.0, -1.0), q(0.0, 0.0), q(3.0, 20.0)], col, k);
            }
        }
        Mark::Note => {}
    }
    if l.lines.is_empty() {
        return;
    }
    let ink = rgb(0x18233B);
    c.shadow(b, 14.0, 9.0, 3.0, rgb(0x14284D).a(0.35));
    if m == Mark::Note {
        let base = if l.flip.1 { b.bottom() - 3.0 } else { b.y + 3.0 };
        let mut q = tiny_skia::PathBuilder::new();
        q.move_to(at.0, at.1);
        q.line_to(at.0 - 10.0, base);
        q.line_to(at.0 + 10.0, base);
        q.close();
        if let Some(q) = q.finish() {
            c.fill(&q, ink);
        }
    }
    c.rrect(b, 14.0, ink);
    for (i, s) in l.lines.iter().enumerate() {
        c.text(s, b.cx(), b.y + 9.0 + i as f32 * LINE, SIZE, Weight::Bold, rgb(0xFFFFFF), Align::Center, None);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::font::Fonts;

    #[test]
    fn luon_nam_trong_man_hinh() {
        let mut f = Fonts::default();
        let mut c = Canvas::new(1.0, 1.0, 1.0, &mut f);
        for m in [Mark::Circle, Mark::Arrow, Mark::Note] {
            for (x, y) in [(60.0, 60.0), (1860.0, 60.0), (60.0, 1020.0), (1860.0, 1020.0), (900.0, 500.0)] {
                let room = Room { left: x, right: 1920.0 - x, up: y, down: 1080.0 - y };
                let l = layout(&mut c, m, "Bấm vào đây để chọn vùng bạn muốn chụp lại nhé", room);
                let (ox, oy) = (x - l.at.0 + l.note.x, y - l.at.1 + l.note.y);
                assert!(ox >= 0.0 && oy >= 0.0, "{m:?} {x},{y}");
                assert!(ox + l.note.w <= 1920.0 && oy + l.note.h <= 1080.0, "{m:?} {x},{y}");
            }
        }
    }
}
