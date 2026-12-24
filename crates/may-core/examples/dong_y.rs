//! Thử phần hiểu "ừ, gửi đi" hay "thôi khỏi" với Gemini thật: mỗi câu được đọc bằng giọng tổng hợp rồi đưa lại cho AI nghe.

use may_core::cancel::Cancel;
use may_core::consent::consent;
use may_core::gemini::Client;
use std::sync::Arc;
use std::time::Instant;

fn main() {
    let key = std::env::var("GEMINI_API_KEY").expect("cần GEMINI_API_KEY");
    let c = Arc::new(Client::new(&key, None, std::env::var_os("MAY_KEY_IN_QUERY").is_some()));
    let q = "Mây gửi tin “Mai mình đến muộn” vào nhóm Lớp 12A3 nhé?";
    for (say, want) in [
        ("Ừ, gửi đi.", Some(true)),
        ("Được rồi, đồng ý.", Some(true)),
        ("Thôi, khỏi gửi nữa.", Some(false)),
        ("Khoan đã, sửa lại thành mười lăm phút.", Some(false)),
        ("Hôm nay trời đẹp ghê, lát đi ăn phở không?", None),
    ] {
        let mut pcm = vec![];
        if let Err(e) = c.speak(say, "Puck", &Cancel::default(), |p| pcm.extend_from_slice(p)) {
            println!("{say}: không tạo được giọng: {e}");
            continue;
        }
        // 24 kHz xuống 16 kHz: lấy 2 mẫu cho mỗi 3 mẫu.
        let low: Vec<i16> =
            pcm.as_chunks::<3>().0.iter().flat_map(|c| [c[0], ((c[1] as i32 + c[2] as i32) / 2) as i16]).collect();
        let t = Instant::now();
        let got = consent(&c, q, &low, &Cancel::default());
        println!("{} {say} -> {got:?}, {} ms", if got == Ok(want) { "ĐÚNG" } else { "KHÁC" }, t.elapsed().as_millis());
    }
}
