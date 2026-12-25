//! Đo Mây có theo kịp mạch câu chuyện không: mỗi tình huống có những việc vừa làm trước đó rồi mới tới một câu nói mới.
//! `GEMINI_API_KEY=... cargo run -p may-core --example hoi_thoai -- <thư mục ảnh> <tình huống.json> [on]`
//! Bộ câu, ảnh và giọng nói có sẵn trong `do-dac/`, cách dùng ở `docs/BAN-GIAO.md`.
//! Thêm `on` ở cuối thì thu nhỏ giọng và trộn tiếng ồn, giống ngồi xa micro. Thêm `go` thì gõ chữ.

mod chung;
use chung::*;
use may_core::cancel::{Cancel, Gate};
use may_core::config::Pace;
use may_core::engine::*;
use may_core::gemini::Client;
use may_core::geom::{Rect, Thumb};
use may_core::policy::AskLevel;
use may_core::text::fold;
use serde_json::Value;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

const VOICES: [&str; 3] = ["Puck", "Kore", "Charon"];
/// Thêm lời chỉ dẫn giọng điệu thì có lúc nó đọc luôn cả lời chỉ dẫn.
const STYLE: &str = " ";

/// Nói nhỏ còn một phần sáu, cộng tiếng quạt và tiếng ù.
fn far(v: &[i16]) -> Vec<i16> {
    let (mut seed, mut low) = (7u32, 0f32);
    let noise = v.iter().enumerate().map(|(i, s)| {
        seed = seed.wrapping_mul(1_664_525).wrapping_add(1_013_904_223);
        low += ((seed >> 16) as f32 / 32768.0 - 1.0 - low) * 0.25;
        (*s as f32 / 6.0 + low * 420.0 + (i as f32 * 0.0393).sin() * 60.0) as i16
    });
    noise.collect()
}

fn describe(op: &Op, s: &Shot) -> String {
    match op {
        Op::Click { x, y, .. } => {
            format!("bấm {}", hit(s, *x, *y).map_or(format!("({x},{y})"), |e| e.name.clone()))
        }
        Op::Keys { combo, .. } => format!("phím {combo:?}"),
        Op::Type { text, .. } => format!("gõ {text}"),
        Op::OpenApp(n) => format!("mở {n}"),
        Op::OpenUrl(u) => format!("web {u}"),
        o => format!("{o:?}"),
    }
}

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let key = std::env::var("GEMINI_API_KEY").expect("cần GEMINI_API_KEY");
    let mut client = Client::new(&key, None, std::env::var_os("MAY_KEY_IN_QUERY").is_some());
    if let Ok(m) = std::env::var("MODEL") {
        client.models = m.split(',').map(String::from).collect();
    }
    if std::env::var_os("KY").is_some() {
        may_core::log::set(|l| println!("      {l}"));
    }
    let client = Arc::new(client);
    let typed = a.get(3).is_some_and(|s| s == "go");
    let noisy = a.get(3).is_some_and(|s| s == "on");
    // CAU=3,7 chỉ chạy các câu đó. PHAN=0/3 chia bộ câu làm ba để chạy song song.
    let only = std::env::var("CAU").ok();
    // GIONG=tên dùng giọng đã lưu sẵn trong tệp noi-<tên>-….pcm.
    let who = std::env::var("GIONG").ok();
    let part = std::env::var("PHAN").ok().and_then(|p| {
        let (i, n) = p.split_once('/')?;
        Some((i.parse::<usize>().ok()?, n.parse::<usize>().ok()?))
    });
    let list: Vec<Value> = serde_json::from_str(&std::fs::read_to_string(&a[2]).unwrap()).unwrap();
    let area = Rect::new(0, 0, 1024, 768);
    // Khóa miễn phí chỉ được khoảng 15 lượt mỗi phút cho mỗi model, đo dồn dập là đo nhầm hạn mức.
    // NGHI=20 thì đủ thưa để Mây không phải bỏ tai thứ hai, giống người dùng thật hơn.
    let rest = std::env::var("NGHI").ok().and_then(|s| s.parse().ok()).unwrap_or(5);
    let (mut good, mut asked, mut all, mut lean, mut times) = (0, 0, 0, 0, vec![]);
    for (n, c) in list.iter().enumerate() {
        let (pic, say) = (c["anh"].as_str().unwrap(), c["noi"].as_str().unwrap());
        if only.as_ref().is_some_and(|o| !o.split(',').any(|k| k == n.to_string()))
            || part.is_some_and(|(i, m)| n % m != i)
        {
            continue;
        }
        let Some(v) = voice(&client, &a[1], say, who.as_deref().unwrap_or(VOICES[n % 3]), STYLE) else {
            println!("BỎ QUA {n} {say}: không có giọng");
            continue;
        };
        let Some((pcm, wait)) = (if noisy { hear(far(&v), 60) } else { hear(v, 40) }) else {
            println!("KHÔNG NGHE THẤY {n} {say}");
            all += 1;
            continue;
        };
        let text: String =
            serde_json::from_str(&std::fs::read_to_string(format!("{}/{pic}.json", a[1])).unwrap()).unwrap();
        let stop = Cancel::default();
        let shot = Shot {
            jpeg: std::fs::read(format!("{}/{pic}.jpg", a[1])).unwrap(),
            area,
            thumb: Thumb { w: 320, h: 240, px: vec![120; 320 * 240] },
            window: c["cua_so"].as_str().unwrap().into(),
            process: c["chuong_trinh"].as_str().unwrap().into(),
            controls: read(&text, area),
            ..Default::default()
        };
        let d = Arc::new(Still { shot, ops: Mutex::default(), stop: stop.clone() });
        let e = Engine {
            client: client.clone(),
            desk: d.clone(),
            ui: Arc::new(Silent),
            ask: AskLevel::Risky,
            pace: Pace::Fast,
            notes: String::new(),
            memory: Arc::default(),
        };
        seed(&e, c["truoc"].as_array().unwrap());
        let thrifty = client.thrifty();
        lean += thrifty as u32;
        let t = Instant::now();
        let input = if typed { Input::Text(say.into()) } else { Input::Voice(pcm) };
        let r = e.run(input, &stop, &Gate::opened());
        let ms = t.elapsed().as_millis() + wait;
        let did = d.ops.lock().unwrap().first().map(|o| describe(o, &d.shot));
        let what = did.clone().unwrap_or_else(|| format!("nói {}", r.message));
        let f = fold(&what);
        let fits = |k: &str| c[k].as_array().is_some_and(|v| v.iter().any(|w| f.contains(&fold(w.as_str().unwrap()))));
        // Hỏi lại thì không sai, nhưng cũng chưa phải là hiểu.
        let ask = did.is_none() && what.contains('?') && !fits("dung");
        let ok = fits("dung");
        all += 1;
        good += ok as u32;
        asked += ask as u32;
        times.push(ms);
        let mark = if ok {
            "ĐÚNG"
        } else if ask {
            "HỎI "
        } else {
            "SAI "
        };
        let mode = if thrifty { " [tiết kiệm lượt]" } else { "" };
        println!("{mark} {n:>2} {ms:>5} ms  {say} | nghe: {} -> {what}{mode}", r.asked);
        std::thread::sleep(Duration::from_secs(rest));
    }
    times.sort();
    println!(
        "{good}/{all} đúng, {asked} hỏi lại, {} sai, trung vị {} ms, {lean} câu chạy lúc đang tiết kiệm lượt",
        all - good - asked,
        times.get(times.len() / 2).copied().unwrap_or(0)
    );
}

/// Ghi vào trí nhớ của Mây những việc vừa làm.
fn seed(e: &Engine, past: &[Value]) {
    let text = |v: &Value| v.as_str().unwrap_or("").to_string();
    for p in past {
        e.memory.lock().unwrap().push_back(Past {
            asked: text(&p["hoi"]),
            did: p["lam"].as_array().unwrap().iter().map(text).collect(),
            said: text(&p["dap"]),
            end: if text(&p["dap"]).ends_with('?') { End::Asked } else { End::Done },
            at: Instant::now() - Duration::from_secs(p["giay"].as_u64().unwrap_or(10)),
        });
    }
}
