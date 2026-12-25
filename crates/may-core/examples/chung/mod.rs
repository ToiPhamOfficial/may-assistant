//! Phần dùng chung của các chương trình đo: màn hình đứng yên, giọng nói tổng hợp, danh sách nút đọc từ tệp.
#![allow(dead_code)]

use may_core::cancel::Cancel;
use may_core::engine::*;
use may_core::gemini::Client;
use may_core::geom::{Rect, Thumb};
use may_core::intent::{app_alias, best_app};
use may_core::policy::{Element, Question, Role};
use may_core::text::fold;
use may_core::vad::{RATE, Vad, VadEvent};
use std::sync::Mutex;
use std::time::Duration;

pub struct Still {
    pub shot: Shot,
    pub ops: Mutex<Vec<Op>>,
    pub stop: Cancel,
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
        hit(&self.shot, x, y).cloned()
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
    /// Dò tên bằng đúng cách của bản Windows, trên một máy có những ứng dụng thường gặp.
    fn installed(&self, name: &str) -> bool {
        const APPS: [&str; 12] = [
            "Notepad",
            "Calculator",
            "Paint",
            "Settings",
            "File Explorer",
            "Microsoft Edge",
            "Google Chrome",
            "Telegram Desktop",
            "Zalo",
            "Spotify",
            "Word",
            "Excel",
        ];
        let names = APPS.map(String::from);
        best_app(name, &names).or_else(|| best_app(app_alias(&fold(name))?, &names)).is_some()
    }
    fn user_idle(&self) -> Duration {
        Duration::from_secs(60)
    }
    fn now(&self) -> String {
        "8 giờ sáng thứ Sáu".into()
    }
}

/// Danh sách chỉ có tâm nút nên phải ước lượng: mục trong danh sách thì rộng, nút và công tắc thì hẹp.
pub fn near(e: &Element, x: i32, y: i32) -> bool {
    let c = e.rect.center();
    (x - c.0).abs() <= if e.role == Role::ListItem { 120 } else { 30 } && (y - c.1).abs() <= 14
}

/// Nút nằm dưới một điểm. Hai nút sát nhau thì lấy cái gần hơn.
pub fn hit(s: &Shot, x: i32, y: i32) -> Option<&Element> {
    let far = |e: &&Element| {
        let c = e.rect.center();
        (x - c.0).pow(2) + (y - c.1).pow(2)
    };
    s.controls.iter().filter(|e| near(e, x, y)).min_by_key(far)
}

pub struct Silent;

impl Ui for Silent {
    fn emit(&self, _: UiEvent) {}
    fn confirm(&self, _: &Question, _: &Cancel) -> bool {
        true
    }
}

/// Giọng đọc `text` ở 16 kHz, đã bỏ khoảng lặng cuối. Lưu vào tệp để lần sau khỏi gọi lại.
pub fn voice(client: &Client, dir: &str, text: &str, who: &str, style: &str) -> Option<Vec<i16>> {
    let old = format!("{dir}/noi-{}.pcm", text.replace(' ', "-"));
    let file = if style.is_empty() { old } else { format!("{dir}/noi-{who}-{}.pcm", text.replace([' ', ','], "-")) };
    let raw = std::fs::read(&file).ok().or_else(|| {
        let mut pcm = vec![];
        client.speak(&format!("{style}{text}"), who, &Cancel::default(), |p| pcm.extend_from_slice(p)).ok()?;
        let b: Vec<u8> = pcm.iter().flat_map(|s| s.to_le_bytes()).collect();
        std::fs::write(&file, &b).ok()?;
        Some(b)
    })?;
    let pcm: Vec<i16> = raw.as_chunks::<2>().0.iter().map(|c| i16::from_le_bytes(*c)).collect();
    let mut low: Vec<i16> =
        pcm.as_chunks::<3>().0.iter().flat_map(|c| [c[0], ((c[1] as i32 + c[2] as i32) / 2) as i16]).collect();
    let last = low.iter().rposition(|s| s.abs() > 500)?;
    low.truncate(last + 1);
    Some(low)
}

/// Cho qua bộ nhận biết tiếng nói như micro thật.
/// Trả về đoạn âm thanh gửi cho AI và số mili giây từ lúc dứt lời tới lúc Mây bắt đầu gọi AI.
pub fn hear(mut low: Vec<i16>, noise: i16) -> Option<(Vec<i16>, u128)> {
    let end = low.len();
    let hiss = |i: usize| ((i * 7919) % (2 * noise as usize + 1)) as i16 - noise;
    low.extend((0..RATE * 2).map(hiss));
    let mut v = Vad::default();
    v.push(&(0..RATE).map(hiss).collect::<Vec<_>>(), |_| {});
    let (mut out, mut at) = (None, 0);
    for c in low.chunks(160) {
        at += c.len();
        v.push(c, |e| match e {
            VadEvent::Pause(p) => out = Some((p, at.saturating_sub(end) as u128 / 16)),
            VadEvent::Resume => out = None,
            _ => {}
        });
    }
    out
}

/// Đọc lại danh sách nút mà May đã in ra trong CI.
pub fn read(text: &str, area: Rect) -> Vec<Element> {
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
