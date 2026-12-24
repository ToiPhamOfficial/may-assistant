//! Bé Mây: một đám mây nhỏ, có mặt trời nấp sau lưng để báo trạng thái.

use crate::canvas::{Canvas, Rgba, rgb};
use crate::font::Weight;
use crate::theme::{CORAL, SKY, SUN};
use std::f32::consts::{PI, TAU};

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default)]
pub enum Mood {
    #[default]
    Idle,
    Listen,
    Think,
    Work,
    Talk,
    Ask,
    Happy,
    Oops,
    Sleep,
}

#[derive(Clone, Copy, Debug, Default)]
pub struct Face {
    pub mood: Mood,
    /// Hướng mắt nhìn, mỗi trục từ -1 đến 1.
    pub look: (f32, f32),
    /// Mức âm thanh 0 đến 1, dùng khi nghe và khi nói.
    pub level: f32,
}

const EYE: Rgba = rgb(0x1B2540);

/// Nhắm mắt trong một thoáng, mỗi lần cách nhau không đều cho tự nhiên.
pub fn blink(t: f32) -> f32 {
    let c = t % 7.3;
    let one = |at: f32| (1.0 - ((c - at).abs() / 0.09)).clamp(0.0, 1.0);
    one(1.9).max(one(4.6)).max(one(4.9))
}

/// Vẽ bé Mây quanh tâm (cx, cy), bề ngang khoảng `size`.
pub fn draw(c: &mut Canvas, cx: f32, cy: f32, size: f32, f: &Face, t: f32) {
    let u = size / 100.0;
    let m = f.mood;
    let speed = match m {
        Mood::Sleep => 1.1,
        Mood::Work | Mood::Think => 4.2,
        Mood::Happy => 7.0,
        _ => 2.0,
    };
    let bob = (t * speed).sin() * if m == Mood::Happy { 2.6 } else { 1.5 } * u;
    // Phồng xẹp nhẹ như đang thở.
    let breathe = (t * speed + 0.8).sin() * 0.014;
    let (sx, sy) = (1.0 + breathe, 1.0 - breathe);
    let tilt = match m {
        Mood::Ask => 5.0,
        Mood::Think => (t * 1.7).sin() * 3.0,
        Mood::Listen => -4.0,
        _ => 0.0,
    };
    let shake = if m == Mood::Oops { (t * 9.0).sin() * (1.0 - (t * 0.5).fract()).powi(3) * u } else { 0.0 };
    let (cx, cy) = (cx + shake, cy + bob);
    behind(c, cx, cy, u, f, t);
    c.around(cx, cy + 20.0 * u, tilt, sx, sy, |c| {
        body(c, cx, cy, u, m);
        face(c, cx, cy, u, f, t);
    });
    front(c, cx, cy, u, f, t);
}

const PUFFS: [(f32, f32, f32); 6] = [
    (-27.0, 9.0, 18.0),
    (28.0, 10.0, 17.0),
    (-13.0, -8.0, 21.0),
    (12.0, -6.0, 20.0),
    (-9.0, 12.0, 17.0),
    (10.0, 12.0, 17.0),
];

fn body(c: &mut Canvas, cx: f32, cy: f32, u: f32, m: Mood) {
    let (top, bottom, edge) = if m == Mood::Oops {
        (rgb(0xEEF1F6), rgb(0xBCC7D9), rgb(0x7F8DA8))
    } else {
        (rgb(0xFFFFFF), rgb(0xBFDDFF), rgb(0x5F9BE8))
    };
    for (grow, solid) in [(2.4, true), (0.0, false)] {
        for (x, y, r) in PUFFS {
            let (x, y, r) = (cx + x * u, cy + y * u, (r + grow) * u);
            if solid {
                c.circle(x, y, r, edge);
            } else if let Some(p) = tiny_skia::PathBuilder::from_circle(x, y, r) {
                c.fill_v(&p, cy - 24.0 * u, cy + 30.0 * u, top, bottom);
            }
        }
    }
    // Vệt sáng trên đỉnh đầu.
    c.curve(
        (cx - 26.0 * u, cy - 13.0 * u),
        (cx - 22.0 * u, cy - 23.0 * u),
        (cx - 12.0 * u, cy - 24.5 * u),
        rgb(0xFFFFFF).a(0.95),
        2.6 * u,
    );
}

fn face(c: &mut Canvas, cx: f32, cy: f32, u: f32, f: &Face, t: f32) {
    let m = f.mood;
    let (mut lx, mut ly) = f.look;
    match m {
        Mood::Think => (lx, ly) = ((t * 1.3).sin() * 0.7, -0.9),
        Mood::Ask => ly = -0.3,
        Mood::Oops => ly = 0.6,
        _ => {}
    }
    let (ox, oy) = (lx.clamp(-1.0, 1.0) * 3.6 * u, ly.clamp(-1.0, 1.0) * 2.6 * u);
    let (ex, ey) = (12.5 * u, cy + 3.0 * u);
    for s in [-1.0, 1.0] {
        let x = cx + s * ex + ox;
        let y = ey + oy;
        match m {
            Mood::Happy => {
                c.curve((x - 5.0 * u, y + 2.0 * u), (x, y - 6.5 * u), (x + 5.0 * u, y + 2.0 * u), EYE, 3.0 * u);
            }
            Mood::Sleep => {
                c.curve((x - 5.0 * u, y), (x, y + 4.5 * u), (x + 5.0 * u, y), EYE, 2.7 * u);
            }
            _ => {
                let big = match m {
                    Mood::Listen => 1.14,
                    Mood::Ask => 1.08,
                    _ => 1.0,
                };
                let open = (1.0 - blink(t)).max(0.12);
                c.ellipse(x, y, 5.0 * u * big, 6.6 * u * big * open, EYE);
                if open > 0.5 {
                    c.circle(x + 1.7 * u, y - 2.4 * u, 1.9 * u * big, rgb(0xFFFFFF));
                    c.circle(x - 1.8 * u, y + 2.4 * u, 0.95 * u * big, rgb(0xFFFFFF).a(0.85));
                }
            }
        }
        if m == Mood::Ask && s > 0.0 {
            c.curve((x - 5.0 * u, y - 10.5 * u), (x, y - 14.0 * u), (x + 5.0 * u, y - 11.5 * u), EYE, 2.0 * u);
        }
        if m == Mood::Oops {
            c.line(&[(x - 4.5 * u, y - (9.5 + s * 1.8) * u), (x + 4.5 * u, y - (9.5 - s * 1.8) * u)], EYE, 2.0 * u);
        }
        c.ellipse(
            cx + s * 23.0 * u + ox * 0.4,
            ey + 9.5 * u,
            5.2 * u,
            3.2 * u,
            CORAL.a(if m == Mood::Happy { 0.62 } else { 0.42 }),
        );
    }
    let (x, y) = (cx + ox * 0.75, ey + 9.5 * u + oy * 0.6);
    match m {
        Mood::Talk => {
            let o = 1.4 + f.level.clamp(0.0, 1.0) * 5.0 + (t * 17.0).sin().abs() * 0.8;
            c.ellipse(x, y + 1.0 * u, 4.4 * u, o * u, rgb(0x9C3140));
            c.ellipse(x, y + (1.0 + o * 0.45) * u, 2.6 * u, o * 0.42 * u, CORAL);
        }
        Mood::Happy => {
            c.ellipse(x, y + 1.0 * u, 5.0 * u, 4.4 * u, rgb(0x9C3140));
            c.ellipse(x, y + 3.2 * u, 3.0 * u, 1.9 * u, CORAL);
        }
        Mood::Listen | Mood::Sleep => c.ellipse(x, y + 0.6 * u, 2.0 * u, 2.3 * u, rgb(0x9C3140)),
        Mood::Oops => c.curve((x - 4.5 * u, y + 3.0 * u), (x, y - 2.8 * u), (x + 4.5 * u, y + 3.0 * u), EYE, 2.3 * u),
        Mood::Think | Mood::Ask => {
            c.curve((x - 3.4 * u, y + 0.8 * u), (x + 0.5 * u, y - 0.8 * u), (x + 3.4 * u, y + 0.2 * u), EYE, 2.3 * u)
        }
        _ => c.curve((x - 4.4 * u, y - 0.8 * u), (x, y + 4.6 * u), (x + 4.4 * u, y - 0.8 * u), EYE, 2.3 * u),
    }
}

/// Phần sau lưng: mặt trời, trăng, vòng sóng âm.
fn behind(c: &mut Canvas, cx: f32, cy: f32, u: f32, f: &Face, t: f32) {
    let (x, y) = (cx + 27.0 * u, cy - 19.0 * u);
    match f.mood {
        Mood::Oops => {}
        Mood::Sleep => {
            c.circle(x, y, 11.0 * u, rgb(0xFFE08A));
        }
        m => {
            let (spin, len) = match m {
                Mood::Listen => (t * 0.6, 4.0 + f.level.clamp(0.0, 1.0) * 9.0),
                Mood::Think | Mood::Work => (t * 2.6, 5.0),
                Mood::Happy => (t * 1.6, 7.5),
                _ => (t * 0.25, 4.6),
            };
            for i in 0..9 {
                let a = spin + i as f32 * TAU / 9.0;
                let (r0, r1) = (15.0 * u, (15.0 + len) * u);
                c.line(
                    &[(x + a.cos() * r0, y + a.sin() * r0), (x + a.cos() * r1, y + a.sin() * r1)],
                    rgb(0xF5A623),
                    2.7 * u,
                );
            }
            c.circle(x, y, 12.2 * u, rgb(0xF5A623));
            c.circle(x, y, 10.6 * u, SUN);
        }
    }
    if f.mood == Mood::Listen {
        for i in 0..2 {
            let p = ((t * 0.9 + i as f32 * 0.5).fract() * (0.55 + f.level)).min(1.0);
            c.ring(cx, cy + 2.0 * u, (44.0 + p * 13.0) * u, SKY.a((1.0 - p) * 0.55), 2.4 * u);
        }
    }
}

/// Phần bay phía trước: chấm nghĩ, giọt mưa, ngôi sao, chữ z, dấu hỏi.
fn front(c: &mut Canvas, cx: f32, cy: f32, u: f32, f: &Face, t: f32) {
    match f.mood {
        Mood::Think => {
            for i in 0..3 {
                let p = ((t * 3.2 - i as f32 * 0.55).sin() * 0.5 + 0.5).powi(2);
                c.circle(cx + (-34.0 + i as f32 * 9.5) * u, cy - (29.0 + p * 6.0) * u, 3.1 * u, SKY.a(0.45 + p * 0.55));
            }
        }
        Mood::Oops => {
            for i in 0..3 {
                let p = (t * 1.1 + i as f32 * 0.37).fract();
                let (x, y) = (cx + (-20.0 + i as f32 * 20.0) * u, cy + (31.0 + p * 13.0) * u);
                c.line(&[(x, y), (x - 1.4 * u, y + 4.5 * u)], SKY.a((1.0 - p) * 0.95), 3.0 * u);
            }
        }
        Mood::Happy => {
            for i in 0..4 {
                let p = (t * 0.9 + i as f32 * 0.25).fract();
                let a = -PI * (0.14 + 0.24 * i as f32);
                let r = (38.0 + p * 15.0) * u;
                star(c, cx + a.cos() * r, cy + a.sin() * r, 4.6 * u * (1.0 - p), SUN.a(1.0 - p * p));
            }
        }
        Mood::Sleep => {
            for i in 0..2 {
                let p = (t * 0.35 + i as f32 * 0.5).fract();
                let s = (13.0 + p * 7.0) * u;
                let (x, y) = (cx + (26.0 + p * 12.0) * u, cy - (22.0 + p * 24.0) * u);
                c.text("z", x, y, s, Weight::Bold, SKY.a((1.0 - p) * 0.95), crate::canvas::Align::Left, None);
            }
        }
        Mood::Ask => {
            let y = cy - (42.0 + (t * 3.0).sin() * 1.5) * u;
            c.circle(cx - 31.0 * u, y + 13.0 * u, 11.0 * u, SKY);
            c.text(
                "?",
                cx - 31.0 * u,
                y + 0.5 * u,
                17.0 * u,
                Weight::Bold,
                rgb(0xFFFFFF),
                crate::canvas::Align::Center,
                None,
            );
        }
        _ => {}
    }
}

fn star(c: &mut Canvas, x: f32, y: f32, r: f32, col: Rgba) {
    let mut p = tiny_skia::PathBuilder::new();
    for i in 0..8 {
        let a = i as f32 * PI / 4.0 - PI / 2.0;
        let d = if i % 2 == 0 { r } else { r * 0.38 };
        let (px, py) = (x + a.cos() * d, y + a.sin() * d);
        if i == 0 { p.move_to(px, py) } else { p.line_to(px, py) }
    }
    p.close();
    if let Some(p) = p.finish() {
        c.fill(&p, col);
    }
}
