//! Xử lý chữ tiếng Việt.

use unicode_normalization::{UnicodeNormalization, char::is_combining_mark};

/// Bỏ dấu, viết thường, gom khoảng trắng. Dùng để so khớp lệnh và tên nút.
pub fn fold(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    let mut space = false;
    for c in s.nfd().filter(|c| !is_combining_mark(*c)) {
        let c = match c {
            'đ' | 'Đ' => 'd',
            c => c,
        };
        if c.is_whitespace() {
            space = !out.is_empty();
            continue;
        }
        if std::mem::take(&mut space) {
            out.push(' ');
        }
        out.extend(c.to_lowercase());
    }
    out
}

/// Đưa về dạng dựng sẵn (NFC) để phông chữ có đủ hình cho từng ký tự.
pub fn nfc(s: &str) -> String {
    s.nfc().collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bo_dau_tieng_viet() {
        assert_eq!(fold("  Mở   Đường Dẫn  "), "mo duong dan");
        assert_eq!(fold("Gửi"), fold("Gu\u{031b}\u{0309}i"));
    }

    #[test]
    fn dua_ve_dang_dung_san() {
        assert_eq!(nfc("e\u{0302}\u{0301}"), "ế");
    }
}
