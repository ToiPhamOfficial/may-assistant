//! Bảng màu.

use crate::canvas::{Rgba, rgb};

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Theme {
    pub dark: bool,
    pub card: Rgba,
    /// Nền nhạt cho ô nhập và nút phụ.
    pub soft: Rgba,
    pub hover: Rgba,
    pub ink: Rgba,
    pub dim: Rgba,
    pub line: Rgba,
    pub accent: Rgba,
    pub on_accent: Rgba,
    pub danger: Rgba,
    pub good: Rgba,
    pub shadow: Rgba,
}

pub const SUN: Rgba = rgb(0xFFC53D);
pub const CORAL: Rgba = rgb(0xFF7D6B);
pub const SKY: Rgba = rgb(0x2F7BF6);

pub const LIGHT: Theme = Theme {
    dark: false,
    card: rgb(0xFFFFFF),
    soft: rgb(0xF0F5FC),
    hover: rgb(0xE2ECF9),
    ink: rgb(0x18233B),
    dim: rgb(0x5E6B85),
    line: rgb(0xDCE5F2),
    accent: SKY,
    on_accent: rgb(0xFFFFFF),
    danger: rgb(0xDE3B40),
    good: rgb(0x178A55),
    shadow: rgb(0x14284D).a(0.30),
};

pub const DARK: Theme = Theme {
    dark: true,
    card: rgb(0x1A2235),
    soft: rgb(0x26304A),
    hover: rgb(0x323E5C),
    ink: rgb(0xF1F5FD),
    dim: rgb(0xA3B0CB),
    line: rgb(0x35415F),
    accent: rgb(0x5C9BFF),
    on_accent: rgb(0x0C1424),
    danger: rgb(0xFF7B7B),
    good: rgb(0x55D295),
    shadow: rgb(0x000000).a(0.55),
};
