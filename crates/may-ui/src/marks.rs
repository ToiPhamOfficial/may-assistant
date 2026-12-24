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

/// Kích thước khung chứa một chỉ dẫn và vị trí điểm đích trong khung.
pub fn measure(c: &mut Canvas, m: Mark, text: &str) -> ((f32, f32), (f32, f32)) {
    let lines = note_lines(c, text);
    let note = note_size(c, &lines);
    let (w, h) = match m {
        Mark::Circle => (note.0.max(88.0) + 24.0, 100.0 + note.1 + 12.0),
        Mark::Arrow => (note.0.max(60.0) + 70.0, 96.0 + note.1 + 12.0),
        Mark::Note => (note.0 + 24.0, note.1 + 34.0),
    };
    let at = match m {
        Mark::Circle => (w / 2.0, 50.0),
        Mark::Arrow => (14.0, 14.0),
        Mark::Note => (w / 2.0, 6.0),
    };
    ((w, h), at)
}

fn note_lines(c: &mut Canvas, text: &str) -> Vec<String> {
    if text.trim().is_empty() { vec![] } else { c.wrap(text, 15.0, Weight::Bold, 260.0, 4) }
}

fn note_size(c: &mut Canvas, lines: &[String]) -> (f32, f32) {
    if lines.is_empty() {
        return (0.0, 0.0);
    }
    let w = lines.iter().map(|l| c.text_width(l, 15.0, Weight::Bold)).fold(0.0, f32::max);
    (w + 28.0, lines.len() as f32 * 22.0 + 18.0)
}

/// Vẽ một chỉ dẫn. `age` là số giây từ lúc hiện.
pub fn mark(c: &mut Canvas, m: Mark, text: &str, age: f32) {
    let ((w, h), at) = measure(c, m, text);
    let lines = note_lines(c, text);
    let (nw, nh) = note_size(c, &lines);
    // Vẽ dần ra như nét bút, xong trong một phần ba giây.
    let p = 1.0 - (1.0 - (age / 0.35).min(1.0)).powi(3);
    let pulse = (age * 3.4).sin() * 0.5 + 0.5;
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
            let d = 5.0 * pulse;
            let (tx, ty) = (at.0 + 2.0 + d, at.1 + 2.0 + d);
            let (ex, ey) = (tx + 48.0 * p, ty + 62.0 * p);
            for (col, k) in [(rgb(0xFFFFFF).a(0.95), 9.5), (CORAL, 5.5)] {
                c.curve((ex, ey), (tx + 44.0 * p, ty + 18.0 * p), (tx, ty), col, k);
                c.line(&[(tx + 20.0, ty - 1.0), (tx, ty), (tx + 3.0, ty + 20.0)], col, k);
            }
        }
        Mark::Note => {}
    }
    if lines.is_empty() {
        return;
    }
    let b: R = match m {
        Mark::Arrow => r(w - nw - 12.0, h - nh - 10.0, nw, nh),
        _ => r((w - nw) / 2.0, h - nh - 10.0, nw, nh),
    };
    c.shadow(b, 14.0, 9.0, 3.0, rgb(0x14284D).a(0.35));
    if m == Mark::Note {
        let mut q = tiny_skia::PathBuilder::new();
        q.move_to(at.0, at.1);
        q.line_to(at.0 - 10.0, b.y + 3.0);
        q.line_to(at.0 + 10.0, b.y + 3.0);
        q.close();
        if let Some(q) = q.finish() {
            c.fill(&q, rgb(0x18233B));
        }
    }
    c.rrect(b, 14.0, rgb(0x18233B));
    for (i, l) in lines.iter().enumerate() {
        c.text(l, b.cx(), b.y + 9.0 + i as f32 * 22.0, 15.0, Weight::Bold, rgb(0xFFFFFF), Align::Center, None);
    }
}
