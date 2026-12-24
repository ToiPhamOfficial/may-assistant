//! Chữ. Dùng phông Be Vietnam Pro đi kèm nên đủ dấu tiếng Việt trên mọi máy.

use ab_glyph::{Font, FontRef, Glyph, GlyphId, PxScale, ScaleFont, point};
use std::collections::HashMap;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Weight {
    Regular,
    Bold,
}

struct Bitmap {
    x: i32,
    y: i32,
    w: usize,
    cov: Vec<f32>,
}

pub struct Fonts {
    faces: [FontRef<'static>; 2],
    /// Khóa gồm phông, ký tự, cỡ chữ và vị trí lẻ một phần tư điểm ảnh.
    cache: HashMap<(Weight, GlyphId, u32, u8), Bitmap>,
}

impl Default for Fonts {
    fn default() -> Self {
        let f = |b| FontRef::try_from_slice(b).expect("phông đi kèm");
        Fonts {
            faces: [
                f(include_bytes!("../assets/BeVietnamPro-Regular.ttf")),
                f(include_bytes!("../assets/BeVietnamPro-SemiBold.ttf")),
            ],
            cache: HashMap::new(),
        }
    }
}

impl Fonts {
    fn face(&self, w: Weight) -> FontRef<'static> {
        self.faces[w as usize].clone()
    }

    fn layout(&self, s: &str, px: f32, w: Weight, mut f: impl FnMut(GlyphId, f32)) -> f32 {
        let face = self.face(w);
        let sf = face.as_scaled(PxScale::from(px * EM));
        let mut x = 0.0;
        let mut last: Option<GlyphId> = None;
        for c in s.chars() {
            if c.is_control() {
                continue;
            }
            let g = sf.glyph_id(c);
            // Biểu tượng cảm xúc và ký tự lạ: bỏ qua thay vì hiện ô vuông.
            if g.0 == 0 {
                continue;
            }
            if let Some(l) = last {
                x += sf.kern(l, g);
            }
            f(g, x);
            x += sf.h_advance(g);
            last = Some(g);
        }
        x
    }

    pub fn has(&self, c: char) -> bool {
        self.faces[0].glyph_id(c).0 != 0
    }

    pub fn width(&self, s: &str, px: f32, w: Weight) -> f32 {
        self.layout(s, px, w, |_, _| {})
    }

    pub fn draw(&mut self, s: &str, x: f32, base: f32, px: f32, w: Weight, mut put: impl FnMut(i32, i32, f32)) {
        let mut run = vec![];
        self.layout(s, px, w, |g, gx| run.push((g, gx)));
        // Chữ động (co giãn) có thể sinh nhiều cỡ, giữ bộ nhớ đệm trong giới hạn.
        if self.cache.len() > 1500 {
            self.cache.clear();
        }
        for (g, gx) in run {
            let fx = x + gx;
            let q = ((fx - fx.floor()) * 4.0) as u8;
            let key = (w, g, (px * 8.0) as u32, q);
            if !self.cache.contains_key(&key) {
                let b = raster(&self.face(w), g, px * EM, q as f32 / 4.0);
                self.cache.insert(key, b);
            }
            let b = &self.cache[&key];
            if b.w == 0 {
                continue;
            }
            let (ox, oy) = (fx.floor() as i32 + b.x, base as i32 + b.y);
            for (i, c) in b.cov.iter().enumerate() {
                if *c > 0.004 {
                    put(ox + (i % b.w) as i32, oy + (i / b.w) as i32, *c);
                }
            }
        }
    }
}

/// ab_glyph tính cỡ theo chiều cao dòng, còn thiết kế tính theo ô vuông em.
const EM: f32 = 1.265;

fn raster(face: &FontRef<'static>, g: GlyphId, px: f32, sub: f32) -> Bitmap {
    let glyph = Glyph { id: g, scale: PxScale::from(px), position: point(sub, 0.0) };
    let Some(o) = face.outline_glyph(glyph) else { return Bitmap { x: 0, y: 0, w: 0, cov: vec![] } };
    let b = o.px_bounds();
    let (w, h) = (b.width() as usize, b.height() as usize);
    let mut cov = vec![0.0; w * h];
    o.draw(|x, y, c| {
        if let Some(p) = cov.get_mut(y as usize * w + x as usize) {
            // Tăng nhẹ độ đậm để chữ nhỏ dễ đọc trên nền sáng.
            *p = c.clamp(0.0, 1.0).powf(0.85);
        }
    });
    Bitmap { x: b.min.x as i32, y: b.min.y as i32, w, cov }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn du_chu_tieng_viet() {
        let f = Fonts::default();
        let all =
            "aáàảãạăắằẳẵặâấầẩẫậđeéèẻẽẹêếềểễệiíìỉĩịoóòỏõọôốồổỗộơớờởỡợuúùủũụưứừửữựyýỳỷỹỵ0123456789“”‘’…–—•.,:;!?()%₫";
        for c in all.chars().chain(all.to_uppercase().chars()) {
            assert!(f.has(c), "thiếu {c}");
        }
        assert!(f.width("Xin chào", 14.0, Weight::Regular) > 40.0);
        assert_eq!(f.width("🙂", 14.0, Weight::Regular), 0.0);
    }
}
