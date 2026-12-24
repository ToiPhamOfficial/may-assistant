//! Tọa độ. Model dùng thang 0–1000, máy tính dùng pixel thật (có thể âm khi có nhiều màn hình).

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Rect {
    pub x: i32,
    pub y: i32,
    pub w: i32,
    pub h: i32,
}

impl Rect {
    pub const fn new(x: i32, y: i32, w: i32, h: i32) -> Self {
        Self { x, y, w, h }
    }
    pub fn center(&self) -> (i32, i32) {
        (self.x + self.w / 2, self.y + self.h / 2)
    }
    pub fn contains(&self, x: i32, y: i32) -> bool {
        x >= self.x && y >= self.y && x < self.x + self.w && y < self.y + self.h
    }
    /// Đổi điểm 0–1000 của model sang pixel, luôn nằm trong màn hình.
    pub fn denorm(&self, nx: f64, ny: f64) -> (i32, i32) {
        let f = |n: f64, len: i32| ((n / 1000.0 * len as f64).round() as i32).clamp(0, (len - 1).max(0));
        (self.x + f(nx, self.w), self.y + f(ny, self.h))
    }
}

/// Ảnh xám thu nhỏ, dùng để biết màn hình đã đứng yên chưa và một vùng có đổi không.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Thumb {
    pub w: usize,
    pub h: usize,
    pub px: Vec<u8>,
}

impl Thumb {
    /// Số điểm ảnh khác nhau. Khác kích thước coi như khác hết.
    pub fn changed_px(&self, o: &Thumb) -> usize {
        if self.w != o.w || self.h != o.h || self.px.is_empty() {
            return usize::MAX;
        }
        self.px.iter().zip(&o.px).filter(|(a, b)| a.abs_diff(**b) > 12).count()
    }

    /// Tỷ lệ điểm ảnh khác nhau, từ 0.0 tới 1.0.
    pub fn diff(&self, o: &Thumb) -> f32 {
        (self.changed_px(o) as f32 / self.px.len().max(1) as f32).min(1.0)
    }

    /// Vùng quanh điểm (thang 0–1000) có đổi đáng kể không.
    pub fn changed_near(&self, o: &Thumb, nx: f64, ny: f64) -> bool {
        if self.w != o.w || self.h != o.h || self.px.is_empty() {
            return true;
        }
        let cx = (nx / 1000.0 * self.w as f64) as isize;
        let cy = (ny / 1000.0 * self.h as f64) as isize;
        let (mut n, mut bad) = (0, 0);
        for y in (cy - 4).max(0)..(cy + 5).min(self.h as isize) {
            for x in (cx - 7).max(0)..(cx + 8).min(self.w as isize) {
                let i = y as usize * self.w + x as usize;
                n += 1;
                bad += (self.px[i].abs_diff(o.px[i]) > 28) as i32;
            }
        }
        n == 0 || bad * 100 > n * 40
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn doi_toa_do_tren_man_hinh_phu() {
        let r = Rect::new(-1920, 0, 1920, 1080);
        assert_eq!(r.denorm(0.0, 0.0), (-1920, 0));
        assert_eq!(r.denorm(500.0, 500.0), (-960, 540));
        assert_eq!(r.denorm(1000.0, 1000.0), (-1, 1079));
        assert_eq!(r.denorm(5000.0, -3.0), (-1, 0));
    }

    #[test]
    fn nhan_ra_vung_bi_che() {
        let a = Thumb { w: 320, h: 180, px: vec![200; 320 * 180] };
        let mut b = a.clone();
        for y in 0..90 {
            for x in 0..160 {
                b.px[y * 320 + x] = 20;
            }
        }
        assert!(a.changed_near(&b, 200.0, 200.0));
        assert!(!a.changed_near(&b, 800.0, 800.0));
        assert!((a.diff(&b) - 0.25).abs() < 0.01);
    }
}
