//! Đo AI nhắm trúng tới đâu trên ảnh Windows thật lấy từ CI, có và không có danh sách nút.
//! `GEMINI_API_KEY=... cargo run -p may-core --example nham -- <thư mục> <tệp câu hỏi>`
//! Mỗi dòng câu hỏi: `ảnh | yêu cầu | tên nút phải bấm`, hoặc `ảnh | yêu cầu | =không bấm`.

use may_core::action::WindowOp;
use may_core::cancel::{Cancel, Gate};
use may_core::config::Pace;
use may_core::engine::*;
use may_core::gemini::Client;
use may_core::geom::{Rect, Thumb};
use may_core::policy::{AskLevel, Element, Question, Role};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

struct Still {
    shot: Shot,
    ops: Mutex<Vec<Op>>,
    stop: Cancel,
}

impl Desktop for Still {
    fn shot(&self) -> Result<Shot, String> {
        Ok(self.shot.clone())
    }
    fn thumb(&self) -> Result<Thumb, String> {
        Ok(self.shot.thumb.clone())
    }
    /// Giống Windows thật: hỏi được cái gì nằm dưới con trỏ, nếu lượt này có danh sách nút.
    fn element_at(&self, x: i32, y: i32) -> Option<Element> {
        self.shot.controls.iter().find(|e| near(e, x, y)).cloned()
    }
    fn focused(&self) -> Option<Element> {
        None
    }
    fn foreground(&self) -> (String, String) {
        Default::default()
    }
    /// Chỉ cần thao tác đầu tiên.
    fn perform(&self, op: &Op) -> Result<(), String> {
        self.ops.lock().unwrap().push(op.clone());
        self.stop.cancel();
        Ok(())
    }
    fn installed(&self, _: &str) -> bool {
        true
    }
    fn user_idle(&self) -> Duration {
        Duration::from_secs(60)
    }
    fn now(&self) -> String {
        "8 giờ sáng thứ Sáu".into()
    }
}

/// Danh sách chỉ có tâm nút nên phải ước lượng: mục trong danh sách thì rộng, nút và công tắc thì hẹp.
fn near(e: &Element, x: i32, y: i32) -> bool {
    let c = e.rect.center();
    (x - c.0).abs() <= if e.role == Role::ListItem { 120 } else { 30 } && (y - c.1).abs() <= 14
}

struct Silent;

impl Ui for Silent {
    fn emit(&self, _: UiEvent) {}
    fn confirm(&self, _: &Question, _: &Cancel) -> bool {
        true
    }
}

/// Đọc lại danh sách nút mà May đã in ra trong CI.
fn read(text: &str, area: Rect) -> Vec<Element> {
    let mut v = vec![];
    for l in text.lines() {
        let (Some(a), Some(b), Some((_, at))) = (l.find('"'), l.rfind('"'), l.rsplit_once('@')) else { continue };
        let Some((x, y)) = at.split_once(',').and_then(|(x, y)| Some((x.parse().ok()?, y.parse().ok()?))) else {
            continue;
        };
        let (px, py) = area.denorm(x, y);
        let role = match l[..a].trim() {
            "button" => Role::Button,
            "link" => Role::Link,
            "menu" => Role::MenuItem,
            "item" => Role::ListItem,
            "switch" => Role::Toggle,
            _ => Role::Edit,
        };
        let tail = &l[b + 1..];
        v.push(Element {
            name: serde_json::from_str(&l[a..=b]).unwrap_or_default(),
            role,
            rect: Rect::new(px - 1, py - 1, 3, 3),
            password: false,
            on: if tail.contains(" ON") {
                Some(true)
            } else if tail.contains(" OFF") {
                Some(false)
            } else {
                None
            },
            disabled: tail.contains("disabled"),
        });
    }
    v
}

fn main() {
    let a: Vec<String> = std::env::args().collect();
    let key = std::env::var("GEMINI_API_KEY").expect("cần GEMINI_API_KEY");
    let client = Arc::new(Client::new(&key, None, std::env::var_os("MAY_KEY_IN_QUERY").is_some()));
    let area = Rect::new(0, 0, 1024, 768);
    let mut turn = 0;
    let mut score = [(0, 0, vec![]), (0, 0, vec![])];
    for l in std::fs::read_to_string(&a[2]).unwrap().lines().filter(|l| l.contains('|')) {
        let p: Vec<&str> = l.split('|').map(str::trim).collect();
        let jpeg = std::fs::read(format!("{}/{}.jpg", a[1], p[0])).unwrap();
        let text: String =
            serde_json::from_str(&std::fs::read_to_string(format!("{}/{}.json", a[1], p[0])).unwrap()).unwrap();
        let all = read(&text, area);
        let want = all.iter().find(|e| e.name == p[2]);
        assert!(want.is_some() || p[2].starts_with('='), "không có nút {:?} trong {}", p[2], p[0]);
        // Đảo thứ tự từng câu để bên chạy trước không bị thiệt về thời gian.
        turn += 1;
        for i in [turn % 2, 1 - turn % 2] {
            let name = ["chỉ ảnh  ", "kèm nút  "][i];
            let stop = Cancel::default();
            let shot = Shot {
                jpeg: jpeg.clone(),
                area,
                thumb: Thumb { w: 320, h: 240, px: vec![120; 320 * 240] },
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
            let r = e.run(Input::Text(p[1].into()), &stop, &gate);
            let ms = t.elapsed().as_millis();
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
