//! Lấy giọng thật của Mây làm tiếng vọng, xem bộ nhận biết tiếng nói có tự nghe nhầm không, và người chen vào có được nghe không.

use may_core::cancel::Cancel;
use may_core::gemini::Client;
use may_core::vad::{Vad, VadEvent};

fn say(c: &std::sync::Arc<Client>, s: &str, v: &str) -> Vec<i16> {
    let mut pcm = vec![];
    c.speak(s, v, &Cancel::default(), |p| pcm.extend_from_slice(p)).expect("không tạo được giọng");
    pcm.as_chunks::<3>().0.iter().flat_map(|c| [c[0], ((c[1] as i32 + c[2] as i32) / 2) as i16]).collect()
}

fn main() {
    let key = std::env::var("GEMINI_API_KEY").expect("cần GEMINI_API_KEY");
    let c = std::sync::Arc::new(Client::new(&key, None, std::env::var_os("MAY_KEY_IN_QUERY").is_some()));
    let may = say(
        &c,
        "Mây mở YouTube và tìm nhạc chill cho bạn rồi nhé. Bạn muốn nghe bài nào thì cứ bảo Mây, Mây bấm giúp.",
        "Leda",
    );
    let user = say(&c, "Khoan đã, mở bài khác đi.", "Puck");
    println!("Mây nói {:.1} s, người dùng nói {:.1} s", may.len() as f32 / 16e3, user.len() as f32 / 16e3);
    let rms = |b: &[i16]| (b.iter().map(|s| (*s as f32).powi(2)).sum::<f32>() / b.len().max(1) as f32).sqrt();
    let at = may.len() * 6 / 10;
    for delay in [40, 160] {
        for echo in [0.02, 0.1, 0.3, 0.7, 1.2] {
            for cut in [false, true] {
                let mut v = Vad::default();
                let mut out = vec![];
                let d = delay * 16;
                for i in (0..may.len() + 16_000).step_by(160) {
                    v.playing = may.get(i..i + 160).map_or(0.0, rms);
                    let pcm: Vec<i16> = (i..i + 160)
                        .map(|k| {
                            let e = k.checked_sub(d).and_then(|k| may.get(k)).map_or(0.0, |s| *s as f32 * echo);
                            let u = if cut {
                                k.checked_sub(at).and_then(|k| user.get(k)).map_or(0.0, |s| *s as f32)
                            } else {
                                0.0
                            };
                            (e + u + ((k * 7919) % 101) as f32 - 50.0).clamp(-32768.0, 32767.0) as i16
                        })
                        .collect();
                    v.push(&pcm, |e| {
                        if e == VadEvent::Start {
                            out.push((i / 16) as i64)
                        }
                    });
                }
                let first = out.first().map(|t| t - (at / 16) as i64);
                match (cut, first) {
                    (false, None) => println!("trễ {delay} ms, vọng {echo}: im lặng, ĐÚNG"),
                    (false, Some(_)) => println!("trễ {delay} ms, vọng {echo}: TỰ NGHE NHẦM lúc {out:?} ms"),
                    (true, Some(t)) if t >= 0 => println!("trễ {delay} ms, vọng {echo}: nghe người dùng sau {t} ms"),
                    (true, f) => println!("trễ {delay} ms, vọng {echo}: không nghe được người dùng ({f:?})"),
                }
            }
        }
    }
}
