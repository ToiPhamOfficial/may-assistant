//! Đo AI nhắm trúng tới đâu trên ảnh Windows thật lấy từ CI, có và không có danh sách nút.
//! `GEMINI_API_KEY=... cargo run -p may-core --example nham -- <thư mục> <tệp câu hỏi>`
//! Thêm `noi` ở cuối thì đọc câu hỏi thành tiếng, thời gian tính từ lúc dứt lời.
//! Mỗi dòng câu hỏi: `ảnh | yêu cầu | tên nút phải bấm`, hoặc `ảnh | yêu cầu | =không bấm`.

mod chung;
use chung::*;
use may_core::action::WindowOp;
use may_core::cancel::{Cancel, Gate};
use may_core::config::Pace;
use may_core::engine::*;
use may_core::gemini::Client;
use may_core::geom::{Rect, Thumb};
use may_core::policy::AskLevel;
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let key = std::env::var("GEMINI_API_KEY").expect("cần GEMINI_API_KEY");
    let mut client = Client::new(&key, None, std::env::var_os("MAY_KEY_IN_QUERY").is_some());
    if let Ok(m) = std::env::var("MODEL") {
        client.models = m.split(',').map(String::from).collect();
        may_core::log::set(|l| {
            if l.starts_with("AI:") {
                println!("    {l}");
            }
        });
    }
    let client = Arc::new(client);
    // CHI=1 thì chỉ chạy bên có danh sách nút.
    let only = std::env::var("CHI").ok().and_then(|s| s.parse::<usize>().ok());
    let area = Rect::new(0, 0, 1024, 768);
    let mut turn = 0;
    let spoken = a.get(3).is_some_and(|s| s == "noi");
    let mut score = [(0, 0, vec![]), (0, 0, vec![])];
    for l in std::fs::read_to_string(&a[2]).unwrap().lines().filter(|l| l.contains('|')) {
        let p: Vec<&str> = l.split('|').map(str::trim).collect();
        let jpeg = std::fs::read(format!("{}/{}.jpg", a[1], p[0])).unwrap();
        let text: String =
            serde_json::from_str(&std::fs::read_to_string(format!("{}/{}.json", a[1], p[0])).unwrap()).unwrap();
        let all = read(&text, area);
        let want = all.iter().find(|e| e.name == p[2]);
        assert!(want.is_some() || p[2].starts_with('='), "không có nút {:?} trong {}", p[2], p[0]);
        let said = if spoken {
            let Some(s) = voice(&client, &a[1], p[1], "Puck", "").and_then(|v| hear(v, 40)) else {
                println!("BỎ QUA {}: không có giọng", p[1]);
                continue;
            };
            Some(s)
        } else {
            None
        };
        // Đảo thứ tự từng câu để bên chạy trước không bị thiệt về thời gian.
        turn += 1;
        for i in [turn % 2, 1 - turn % 2] {
            if only.is_some_and(|o| o != i) {
                continue;
            }
            let name = ["chỉ ảnh  ", "kèm nút  "][i];
            let stop = Cancel::default();
            let shot = Shot {
                jpeg: jpeg.clone(),
                area,
                thumb: Thumb { w: 320, h: 240, px: vec![120; 320 * 240] },
                window: "Settings".into(),
                process: "SystemSettings.exe".into(),
                controls: if i == 1 { all.clone() } else { vec![] },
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
            let gate = Gate::default();
            gate.open();
            let t = Instant::now();
            let input = said.as_ref().map_or_else(|| Input::Text(p[1].into()), |s| Input::Voice(s.0.clone()));
            let r = e.run(input, &stop, &gate);
            let ms = t.elapsed().as_millis() + said.as_ref().map_or(0, |s| s.1);
            let ops = d.ops.lock().unwrap();
            if ops.is_empty() && !r.ok {
                println!("BỎ QUA {name} {} -> {}", p[1], r.message);
                continue;
            }
            let (good, how) = match (ops.first(), want) {
                (Some(Op::Click { x, y, .. }), Some(w)) => {
                    let c = w.rect.center();
                    let (dx, dy) = ((x - c.0).abs(), (y - c.1).abs());
                    (near(w, *x, *y), format!("lệch {dx},{dy} px"))
                }
                (Some(Op::Window { op: WindowOp::Maximize, .. }), Some(w)) if w.name.starts_with("Maximize") => {
                    (true, "phóng to bằng lệnh".into())
                }
                (None, None) => (true, "không bấm".into()),
                (o, _) => (false, format!("{o:?}")),
            };
            score[i].0 += good as u32;
            score[i].1 += 1;
            score[i].2.push(ms);
            println!("{} {name} {ms:>5} ms  {} -> {how}", if good { "ĐÚNG" } else { "SAI " }, p[1]);
            std::thread::sleep(Duration::from_millis(1200));
        }
    }
    for (n, (good, all, mut ms)) in ["chỉ ảnh", "kèm danh sách nút"].iter().zip(score) {
        ms.sort();
        println!("{n}: {good}/{all} đúng, trung vị {} ms", ms.get(ms.len() / 2).copied().unwrap_or(0));
    }
}
