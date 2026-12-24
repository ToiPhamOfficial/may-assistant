//! Biểu tượng nét, vẽ bằng véc tơ trong ô 20 × 20 quanh tâm.

use crate::canvas::{Canvas, Rgba, r};
use std::f32::consts::TAU;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Icon {
    Mic,
    MicOff,
    Send,
    Stop,
    Gear,
    Close,
    Check,
    Cross,
    Eye,
    EyeOff,
    Link,
}

pub fn draw(c: &mut Canvas, i: Icon, x: f32, y: f32, s: f32, col: Rgba) {
    let u = s / 20.0;
    let w = 1.9 * u;
    let p = |a: f32, b: f32| (x + a * u, y + b * u);
    match i {
        Icon::Mic | Icon::MicOff => {
            c.border(r(x - 3.4 * u, y - 8.4 * u, 6.8 * u, 11.4 * u), 3.4 * u, col, w);
            c.curve(p(-6.4, -0.6), p(-6.0, 5.8), p(0.0, 5.8), col, w);
            c.curve(p(0.0, 5.8), p(6.0, 5.8), p(6.4, -0.6), col, w);
            c.line(&[p(0.0, 5.8), p(0.0, 8.6)], col, w);
            if i == Icon::MicOff {
                c.line(&[p(-7.5, -7.5), p(7.5, 7.5)], col, w);
            }
        }
        Icon::Send => {
            c.line(&[p(0.0, 7.0), p(0.0, -6.6)], col, w * 1.15);
            c.line(&[p(-5.4, -1.4), p(0.0, -6.8), p(5.4, -1.4)], col, w * 1.15);
        }
        Icon::Stop => c.rrect(r(x - 5.2 * u, y - 5.2 * u, 10.4 * u, 10.4 * u), 2.6 * u, col),
        Icon::Gear => {
            c.ring(x, y, 2.7 * u, col, w);
            c.ring(x, y, 6.0 * u, col, w);
            for k in 0..8 {
                let a = (k as f32 + 0.5) * TAU / 8.0;
                c.line(
                    &[(x + a.cos() * 6.6 * u, y + a.sin() * 6.6 * u), (x + a.cos() * 8.3 * u, y + a.sin() * 8.3 * u)],
                    col,
                    w * 1.25,
                );
            }
        }
        Icon::Close | Icon::Cross => {
            c.line(&[p(-5.0, -5.0), p(5.0, 5.0)], col, w);
            c.line(&[p(5.0, -5.0), p(-5.0, 5.0)], col, w);
        }
        Icon::Check => c.line(&[p(-6.0, 0.6), p(-1.8, 4.8), p(6.2, -4.6)], col, w * 1.15),
        Icon::Eye | Icon::EyeOff => {
            c.curve(p(-8.4, 0.0), p(0.0, -9.6), p(8.4, 0.0), col, w);
            c.curve(p(-8.4, 0.0), p(0.0, 9.6), p(8.4, 0.0), col, w);
            c.circle(x, y, 2.5 * u, col);
            if i == Icon::EyeOff {
                c.line(&[p(-7.0, 7.0), p(7.0, -7.0)], col, w);
            }
        }
        Icon::Link => {
            c.line(&[p(-1.0, -6.0), p(-6.0, -6.0), p(-6.0, 6.0), p(6.0, 6.0), p(6.0, 1.0)], col, w);
            c.line(&[p(-0.5, 0.5), p(6.4, -6.4)], col, w);
            c.line(&[p(1.8, -6.4), p(6.4, -6.4), p(6.4, -1.8)], col, w);
        }
    }
}
