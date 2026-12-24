//! Khung vẽ bằng CPU. Điểm ảnh theo thứ tự BGRA nhân sẵn alpha, đúng thứ Windows cần.

use crate::font::{Fonts, Weight};
use tiny_skia::*;

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rgba(pub u8, pub u8, pub u8, pub f32);

pub const fn rgb(hex: u32) -> Rgba {
    Rgba((hex >> 16) as u8, (hex >> 8) as u8, hex as u8, 1.0)
}

impl Rgba {
    pub const fn a(self, a: f32) -> Rgba {
        Rgba(self.0, self.1, self.2, a)
    }
    pub fn mix(self, o: Rgba, t: f32) -> Rgba {
        let f = |a: u8, b: u8| (a as f32 + (b as f32 - a as f32) * t).round() as u8;
        Rgba(f(self.0, o.0), f(self.1, o.1), f(self.2, o.2), self.3 + (o.3 - self.3) * t)
    }
    fn sk(self, alpha: f32) -> Color {
        // Đổi chỗ đỏ và xanh ngay từ màu, khỏi phải đảo cả ảnh sau khi vẽ.
        let a = (self.3 * alpha).clamp(0.0, 1.0);
        Color::from_rgba(self.2 as f32 / 255.0, self.1 as f32 / 255.0, self.0 as f32 / 255.0, a).unwrap()
    }
}

/// Hình chữ nhật theo đơn vị giao diện (chưa nhân tỷ lệ màn hình).
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct R {
    pub x: f32,
    pub y: f32,
    pub w: f32,
    pub h: f32,
}

pub const fn r(x: f32, y: f32, w: f32, h: f32) -> R {
    R { x, y, w, h }
}

impl R {
    pub fn has(&self, x: f32, y: f32) -> bool {
        x >= self.x && y >= self.y && x < self.x + self.w && y < self.y + self.h
    }
    pub fn cx(&self) -> f32 {
        self.x + self.w / 2.0
    }
    pub fn cy(&self) -> f32 {
        self.y + self.h / 2.0
    }
    pub fn grow(&self, d: f32) -> R {
        r(self.x - d, self.y - d, self.w + d * 2.0, self.h + d * 2.0)
    }
    pub fn right(&self) -> f32 {
        self.x + self.w
    }
    pub fn bottom(&self) -> f32 {
        self.y + self.h
    }
}

#[derive(Clone, Copy, PartialEq)]
pub enum Align {
    Left,
    Center,
    Right,
}

pub struct Canvas<'f> {
    pub px: Pixmap,
    pub scale: f32,
    /// Độ mờ chung, dùng cho hiệu ứng hiện dần.
    pub alpha: f32,
    pub fonts: &'f mut Fonts,
    base: Transform,
}

impl<'f> Canvas<'f> {
    pub fn new(w: f32, h: f32, scale: f32, fonts: &'f mut Fonts) -> Canvas<'f> {
        let px = Pixmap::new(((w * scale).ceil() as u32).max(1), ((h * scale).ceil() as u32).max(1)).unwrap();
        Canvas { px, scale, alpha: 1.0, fonts, base: Transform::identity() }
    }

    /// Vẽ lại trên ảnh cũ để không cấp phát bộ nhớ mỗi khung hình.
    pub fn reuse(mut px: Pixmap, w: f32, h: f32, scale: f32, fonts: &'f mut Fonts) -> Canvas<'f> {
        let (pw, ph) = (((w * scale).ceil() as u32).max(1), ((h * scale).ceil() as u32).max(1));
        if px.width() != pw || px.height() != ph {
            return Canvas::new(w, h, scale, fonts);
        }
        px.data_mut().fill(0);
        Canvas { px, scale, alpha: 1.0, fonts, base: Transform::identity() }
    }

    fn tf(&self) -> Transform {
        self.base.post_scale(self.scale, self.scale)
    }

    /// Xoay và co giãn quanh một điểm khi vẽ phần bên trong.
    pub fn around(&mut self, cx: f32, cy: f32, deg: f32, sx: f32, sy: f32, f: impl FnOnce(&mut Self)) {
        let old = self.base;
        self.base =
            old.pre_translate(cx, cy).pre_concat(Transform::from_rotate(deg)).pre_scale(sx, sy).pre_translate(-cx, -cy);
        f(self);
        self.base = old;
    }

    fn paint<'a>(&self, c: Rgba) -> Paint<'a> {
        let mut p = Paint { anti_alias: true, ..Default::default() };
        p.set_color(c.sk(self.alpha));
        p
    }

    pub fn fill(&mut self, path: &Path, c: Rgba) {
        let p = self.paint(c);
        self.px.fill_path(path, &p, FillRule::Winding, self.tf(), None);
    }

    /// Tô chuyển màu từ trên xuống.
    pub fn fill_v(&mut self, path: &Path, y0: f32, y1: f32, top: Rgba, bottom: Rgba) {
        let mut p = self.paint(top);
        let stops = vec![GradientStop::new(0.0, top.sk(self.alpha)), GradientStop::new(1.0, bottom.sk(self.alpha))];
        if let Some(s) = LinearGradient::new(
            Point::from_xy(0.0, y0),
            Point::from_xy(0.0, y1),
            stops,
            SpreadMode::Pad,
            Transform::identity(),
        ) {
            p.shader = s;
        }
        self.px.fill_path(path, &p, FillRule::Winding, self.tf(), None);
    }

    pub fn stroke(&mut self, path: &Path, c: Rgba, w: f32) {
        let p = self.paint(c);
        let s = Stroke { width: w, line_cap: LineCap::Round, line_join: LineJoin::Round, ..Default::default() };
        self.px.stroke_path(path, &p, &s, self.tf(), None);
    }

    pub fn rrect(&mut self, b: R, rad: f32, c: Rgba) {
        if let Some(p) = rrect(b, rad) {
            self.fill(&p, c);
        }
    }

    pub fn border(&mut self, b: R, rad: f32, c: Rgba, w: f32) {
        if let Some(p) = rrect(b.grow(-w / 2.0), rad - w / 2.0) {
            self.stroke(&p, c, w);
        }
    }

    pub fn circle(&mut self, x: f32, y: f32, rad: f32, c: Rgba) {
        if let Some(p) = PathBuilder::from_circle(x, y, rad.max(0.01)) {
            self.fill(&p, c);
        }
    }

    pub fn ellipse(&mut self, x: f32, y: f32, rx: f32, ry: f32, c: Rgba) {
        if let Some(p) = Rect::from_xywh(x - rx, y - ry, rx * 2.0, ry * 2.0).and_then(PathBuilder::from_oval) {
            self.fill(&p, c);
        }
    }

    pub fn ring(&mut self, x: f32, y: f32, rad: f32, c: Rgba, w: f32) {
        if let Some(p) = PathBuilder::from_circle(x, y, rad.max(0.01)) {
            self.stroke(&p, c, w);
        }
    }

    pub fn line(&mut self, pts: &[(f32, f32)], c: Rgba, w: f32) {
        let mut b = PathBuilder::new();
        for (i, (x, y)) in pts.iter().enumerate() {
            if i == 0 { b.move_to(*x, *y) } else { b.line_to(*x, *y) }
        }
        if let Some(p) = b.finish() {
            self.stroke(&p, c, w);
        }
    }

    /// Đường cong bậc hai qua một điểm điều khiển.
    pub fn curve(&mut self, a: (f32, f32), c: (f32, f32), b: (f32, f32), col: Rgba, w: f32) {
        let mut p = PathBuilder::new();
        p.move_to(a.0, a.1);
        p.quad_to(c.0, c.1, b.0, b.1);
        if let Some(p) = p.finish() {
            self.stroke(&p, col, w);
        }
    }

    /// Bóng đổ mềm, ghép từ các lớp mờ dần.
    pub fn shadow(&mut self, b: R, rad: f32, blur: f32, dy: f32, c: Rgba) {
        const N: i32 = 9;
        for i in 0..N {
            let d = blur * (1.0 - i as f32 / N as f32);
            let g = b.grow(d - blur * 0.25);
            self.rrect(r(g.x, g.y + dy, g.w, g.h), rad + d, c.a(c.3 / N as f32 * (0.5 + i as f32 / N as f32)));
        }
    }

    pub fn text_width(&mut self, s: &str, size: f32, w: Weight) -> f32 {
        self.fonts.width(s, size * self.scale, w) / self.scale
    }

    /// Vẽ một dòng. `y` là mép trên của dòng cao `size * 1.45`. Phần ngoài `clip` không hiện.
    #[allow(clippy::too_many_arguments)]
    pub fn text(&mut self, s: &str, x: f32, y: f32, size: f32, w: Weight, c: Rgba, align: Align, clip: Option<R>) {
        let k = self.scale;
        let tw = if align == Align::Left { 0.0 } else { self.fonts.width(s, size * k, w) };
        let x = match align {
            Align::Left => x * k,
            Align::Center => x * k - tw / 2.0,
            Align::Right => x * k - tw,
        };
        let base = (y * k + size * k * 1.08).round();
        let (pw, ph) = (self.px.width() as i32, self.px.height() as i32);
        let (cx0, cy0, cx1, cy1) = match clip {
            Some(b) => (
                ((b.x * k) as i32).max(0),
                ((b.y * k) as i32).max(0),
                ((b.right() * k) as i32).min(pw),
                ((b.bottom() * k) as i32).min(ph),
            ),
            None => (0, 0, pw, ph),
        };
        let alpha = c.3 * self.alpha;
        let col = [c.2 as f32, c.1 as f32, c.0 as f32, 255.0];
        let data = self.px.data_mut();
        self.fonts.draw(s, x, base, size * k, w, |px, py, cov| {
            if px < cx0 || py < cy0 || px >= cx1 || py >= cy1 {
                return;
            }
            let a = cov * alpha;
            let i = (py * pw + px) as usize * 4;
            for (d, v) in data[i..i + 4].iter_mut().zip(col) {
                *d = (v * a + *d as f32 * (1.0 - a) + 0.5) as u8;
            }
        });
    }

    /// Ngắt dòng theo từ. Quá `max` dòng thì dòng cuối có dấu ba chấm.
    pub fn wrap(&mut self, s: &str, size: f32, w: Weight, width: f32, max: usize) -> Vec<String> {
        let mut out: Vec<String> = vec![];
        for para in s.lines() {
            let mut cur = String::new();
            for word in para.split_whitespace() {
                let cand = if cur.is_empty() { word.to_string() } else { format!("{cur} {word}") };
                if self.text_width(&cand, size, w) <= width {
                    cur = cand;
                    continue;
                }
                if !cur.is_empty() {
                    out.push(std::mem::take(&mut cur));
                }
                // Từ dài hơn cả dòng (đường dẫn, liên kết) thì cắt theo ký tự.
                for ch in word.chars() {
                    cur.push(ch);
                    if self.text_width(&cur, size, w) > width {
                        cur.pop();
                        out.push(std::mem::take(&mut cur));
                        cur.push(ch);
                    }
                }
            }
            out.push(cur);
        }
        if out.len() > max {
            out.truncate(max);
            if let Some(l) = out.last_mut() {
                while !l.is_empty() && self.fonts.width(&format!("{l}…"), size * self.scale, w) > width * self.scale {
                    l.pop();
                }
                l.push('…');
            }
        }
        out
    }
}

pub fn rrect(b: R, rad: f32) -> Option<Path> {
    if b.w <= 0.0 || b.h <= 0.0 {
        return None;
    }
    let q = rad.clamp(0.0, b.w.min(b.h) / 2.0);
    if q < 0.1 {
        return Some(PathBuilder::from_rect(Rect::from_xywh(b.x, b.y, b.w, b.h)?));
    }
    const K: f32 = 0.552_285;
    let (x0, y0, x1, y1, k) = (b.x, b.y, b.x + b.w, b.y + b.h, q * (1.0 - K));
    let mut p = PathBuilder::new();
    p.move_to(x0 + q, y0);
    p.line_to(x1 - q, y0);
    p.cubic_to(x1 - k, y0, x1, y0 + k, x1, y0 + q);
    p.line_to(x1, y1 - q);
    p.cubic_to(x1, y1 - k, x1 - k, y1, x1 - q, y1);
    p.line_to(x0 + q, y1);
    p.cubic_to(x0 + k, y1, x0, y1 - k, x0, y1 - q);
    p.line_to(x0, y0 + q);
    p.cubic_to(x0, y0 + k, x0 + k, y0, x0 + q, y0);
    p.close();
    p.finish()
}
