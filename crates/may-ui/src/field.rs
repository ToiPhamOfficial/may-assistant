//! Ô nhập một dòng: con trỏ, vùng chọn, cuộn ngang.

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Field {
    text: Vec<char>,
    caret: usize,
    anchor: usize,
    /// Đang có dấu nhắc hay không.
    pub focus: bool,
    pub scroll: f32,
    pub max: usize,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Move {
    Left,
    Right,
    WordLeft,
    WordRight,
    Home,
    End,
}

impl Field {
    pub fn new(s: &str, max: usize) -> Field {
        let text: Vec<char> = s.chars().collect();
        Field { caret: text.len(), anchor: text.len(), text, max, ..Default::default() }
    }
    pub fn text(&self) -> String {
        self.text.iter().collect()
    }
    pub fn is_empty(&self) -> bool {
        self.text.is_empty()
    }
    pub fn len(&self) -> usize {
        self.text.len()
    }
    pub fn caret(&self) -> usize {
        self.caret
    }
    pub fn selection(&self) -> (usize, usize) {
        (self.caret.min(self.anchor), self.caret.max(self.anchor))
    }
    pub fn selected(&self) -> String {
        let (a, b) = self.selection();
        self.text[a..b].iter().collect()
    }
    pub fn set(&mut self, s: &str) {
        *self = Field { focus: self.focus, ..Field::new(s, self.max) };
    }
    pub fn clear(&mut self) {
        self.set("");
    }
    fn cut_selection(&mut self) -> bool {
        let (a, b) = self.selection();
        self.text.drain(a..b);
        self.caret = a;
        self.anchor = a;
        a != b
    }
    /// Chèn chữ. Xuống dòng thành dấu cách vì ô chỉ có một dòng.
    pub fn insert(&mut self, s: &str) {
        self.cut_selection();
        for c in s.chars() {
            let c = if matches!(c, '\n' | '\r' | '\t') { ' ' } else { c };
            if c.is_control() || (self.max > 0 && self.text.len() >= self.max) {
                continue;
            }
            self.text.insert(self.caret, c);
            self.caret += 1;
        }
        self.anchor = self.caret;
    }
    pub fn backspace(&mut self, word: bool) {
        if !self.cut_selection() && self.caret > 0 {
            self.go(if word { Move::WordLeft } else { Move::Left }, true);
            self.cut_selection();
        }
    }
    pub fn delete(&mut self) {
        if !self.cut_selection() && self.caret < self.text.len() {
            self.text.remove(self.caret);
        }
    }
    pub fn select_all(&mut self) {
        self.anchor = 0;
        self.caret = self.text.len();
    }
    pub fn take_selection(&mut self) -> String {
        let s = self.selected();
        self.cut_selection();
        s
    }
    pub fn go(&mut self, m: Move, select: bool) {
        let n = self.text.len();
        let (a, b) = self.selection();
        self.caret = match m {
            Move::Left if a != b && !select => a,
            Move::Right if a != b && !select => b,
            Move::Left => self.caret.saturating_sub(1),
            Move::Right => (self.caret + 1).min(n),
            Move::Home => 0,
            Move::End => n,
            Move::WordLeft => {
                let mut i = self.caret;
                while i > 0 && self.text[i - 1] == ' ' {
                    i -= 1;
                }
                while i > 0 && self.text[i - 1] != ' ' {
                    i -= 1;
                }
                i
            }
            Move::WordRight => {
                let mut i = self.caret;
                while i < n && self.text[i] != ' ' {
                    i += 1;
                }
                while i < n && self.text[i] == ' ' {
                    i += 1;
                }
                i
            }
        };
        if !select {
            self.anchor = self.caret;
        }
    }
    /// Đặt con trỏ theo vị trí bấm. `width(n)` là bề rộng của `n` ký tự đầu.
    pub fn click(&mut self, x: f32, select: bool, mut width: impl FnMut(&str) -> f32) {
        let mut best = (f32::MAX, 0);
        let mut s = String::new();
        for i in 0..=self.text.len() {
            let d = (width(&s) - x).abs();
            if d < best.0 {
                best = (d, i);
            }
            if let Some(c) = self.text.get(i) {
                s.push(*c);
            }
        }
        self.caret = best.1;
        if !select {
            self.anchor = self.caret;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn go_kieu_unikey() {
        // Bộ gõ xóa lùi rồi gõ lại chữ có dấu.
        let mut f = Field::new("", 100);
        f.insert("xin chao");
        f.backspace(false);
        f.backspace(false);
        f.insert("ào");
        assert_eq!(f.text(), "xin chào");
    }

    #[test]
    fn chon_va_thay() {
        let mut f = Field::new("mở notepad", 100);
        f.go(Move::WordLeft, true);
        assert_eq!(f.selected(), "notepad");
        f.insert("chrome\n");
        assert_eq!(f.text(), "mở chrome ");
        f.select_all();
        assert_eq!(f.take_selection(), "mở chrome ");
        assert!(f.is_empty());
        f.backspace(false);
        f.delete();
    }

    #[test]
    fn gioi_han_do_dai_va_bam_chuot() {
        let mut f = Field::new("", 3);
        f.insert("abcdef");
        assert_eq!(f.text(), "abc");
        f.click(11.0, false, |s| s.len() as f32 * 10.0);
        assert_eq!(f.caret(), 1);
    }
}
