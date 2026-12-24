//! Các việc Mây làm được, và cách khai báo chúng cho Gemini.

use crate::keys::Combo;
use serde_json::{Value, json};

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Button {
    Left,
    Right,
    Middle,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Dir {
    Up,
    Down,
    Left,
    Right,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WindowOp {
    Minimize,
    Maximize,
    Restore,
    Close,
    ShowDesktop,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Mark {
    Circle,
    Arrow,
    Note,
}

/// Công tắc hoặc ô chọn: trạng thái AI đang thấy và trạng thái người dùng muốn.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Switch {
    pub now: Option<bool>,
    pub want: bool,
}

/// Điểm theo thang 0–1000 của ảnh màn hình.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Pt {
    pub x: f64,
    pub y: f64,
}

#[derive(Clone, Debug, PartialEq)]
pub enum Action {
    Click {
        at: Pt,
        button: Button,
        count: u8,
        target: String,
        risky: bool,
        switch: Option<Switch>,
    },
    Type {
        text: String,
        enter: bool,
        clear: bool,
        risky: bool,
    },
    Keys {
        combo: Combo,
        times: u8,
        risky: bool,
    },
    Scroll {
        at: Pt,
        dir: Dir,
        amount: u8,
    },
    Drag {
        from: Pt,
        to: Pt,
    },
    OpenApp(String),
    OpenUrl(String),
    Window {
        op: WindowOp,
        title: String,
    },
    Volume(u8),
    Wait(u64),
    Show {
        at: Pt,
        mark: Mark,
        text: String,
    },
    ClearMarks,
    /// `left` là phần AI tự khai chưa làm được hoặc chưa tìm thấy.
    Done {
        message: String,
        left: String,
    },
}

impl Action {
    /// Hành động dựa vào tọa độ thì phải kiểm tra màn hình còn giống ảnh AI đã xem.
    pub fn point(&self) -> Option<Pt> {
        match self {
            Action::Click { at, .. } | Action::Scroll { at, .. } | Action::Show { at, .. } => Some(*at),
            Action::Drag { from, .. } => Some(*from),
            _ => None,
        }
    }

    /// Có tác động lên máy, khác với chỉ nói hay chỉ vẽ.
    pub fn touches_pc(&self) -> bool {
        !matches!(self, Action::Done { .. } | Action::Show { .. } | Action::ClearMarks | Action::Wait(_))
    }

    pub fn parse(name: &str, a: &Value) -> Result<Action, String> {
        let s = |k: &str| a.get(k).and_then(Value::as_str).unwrap_or("").to_string();
        let b = |k: &str| a.get(k).and_then(Value::as_bool).unwrap_or(false);
        let n = |k: &str| a.get(k).and_then(num);
        let need = |k: &str| {
            let v = s(k);
            if v.trim().is_empty() { Err(format!("missing {k}")) } else { Ok(v) }
        };
        let pt = |x: &str, y: &str| -> Result<Pt, String> {
            // Đôi khi model gộp tọa độ thành mảng [x, y].
            if let Some([px, py]) = a.get(x).and_then(Value::as_array).map(Vec::as_slice)
                && let (Some(x), Some(y)) = (num(px), num(py))
            {
                return Ok(Pt { x, y });
            }
            match (n(x), n(y)) {
                (Some(x), Some(y)) if (0.0..=1000.0).contains(&x) && (0.0..=1000.0).contains(&y) => Ok(Pt { x, y }),
                _ => Err(format!("{x} and {y} must be integers 0-1000")),
            }
        };
        Ok(match name {
            "click" => Action::Click {
                at: pt("x", "y")?,
                button: match s("button").as_str() {
                    "right" => Button::Right,
                    "middle" => Button::Middle,
                    _ => Button::Left,
                },
                count: n("count").unwrap_or(1.0).clamp(1.0, 3.0) as u8,
                target: s("target"),
                risky: b("risky"),
                switch: on_off(&s("switch_to")).map(|want| Switch { now: on_off(&s("switch_now")), want }),
            },
            "type_text" => {
                Action::Type { text: need("text")?, enter: b("enter"), clear: b("clear"), risky: b("risky") }
            }
            "press_keys" => Action::Keys {
                combo: Combo::parse(&need("keys")?).ok_or("unknown key name")?,
                times: n("times").unwrap_or(1.0).clamp(1.0, 50.0) as u8,
                risky: b("risky"),
            },
            "scroll" => Action::Scroll {
                at: pt("x", "y").unwrap_or(Pt { x: 500.0, y: 500.0 }),
                dir: match s("direction").as_str() {
                    "up" => Dir::Up,
                    "left" => Dir::Left,
                    "right" => Dir::Right,
                    _ => Dir::Down,
                },
                amount: n("amount").unwrap_or(5.0).clamp(1.0, 30.0) as u8,
            },
            "drag" => Action::Drag { from: pt("x1", "y1")?, to: pt("x2", "y2")? },
            "open_app" => Action::OpenApp(need("name")?),
            "open_url" => Action::OpenUrl(web_url(&need("url")?).ok_or("only http and https links are allowed")?),
            "window" => Action::Window {
                op: match s("op").as_str() {
                    "minimize" => WindowOp::Minimize,
                    "maximize" => WindowOp::Maximize,
                    "restore" | "focus" => WindowOp::Restore,
                    "close" => WindowOp::Close,
                    "show_desktop" => WindowOp::ShowDesktop,
                    _ => return Err("unknown op".into()),
                },
                title: s("title"),
            },
            "set_volume" => Action::Volume(n("percent").ok_or("missing percent")?.clamp(0.0, 100.0) as u8),
            "wait" => Action::Wait(n("ms").unwrap_or(500.0).clamp(50.0, 5000.0) as u64),
            "show" => Action::Show {
                at: pt("x", "y")?,
                mark: match s("mark").as_str() {
                    "arrow" => Mark::Arrow,
                    "note" => Mark::Note,
                    _ => Mark::Circle,
                },
                text: s("text"),
            },
            "clear_marks" => Action::ClearMarks,
            "done" => Action::Done { message: s("message"), left: s("unfinished") },
            _ => return Err(format!("unknown tool {name}")),
        })
    }

    /// Mô tả ngắn để hiện trong bong bóng lúc đang làm.
    pub fn label(&self) -> String {
        match self {
            Action::Click { target, count, button, .. } => {
                let v = match (button, count) {
                    (Button::Right, _) => "Bấm chuột phải",
                    (_, 2) => "Bấm đúp",
                    _ => "Bấm",
                };
                if target.is_empty() { v.into() } else { format!("{v} {target}") }
            }
            Action::Type { text, .. } => format!("Gõ “{}”", shorten(text, 40)),
            Action::Keys { combo, .. } => format!("Nhấn {}", combo_label(combo)),
            Action::Scroll { dir, .. } => match dir {
                Dir::Up => "Cuộn lên".into(),
                Dir::Down => "Cuộn xuống".into(),
                _ => "Cuộn ngang".into(),
            },
            Action::Drag { .. } => "Kéo thả".into(),
            Action::OpenApp(n) => format!("Mở {n}"),
            Action::OpenUrl(u) => format!("Mở {}", shorten(u.trim_start_matches("https://"), 40)),
            Action::Window { op, .. } => match op {
                WindowOp::Minimize => "Thu nhỏ cửa sổ",
                WindowOp::Maximize => "Phóng to cửa sổ",
                WindowOp::Restore => "Chuyển cửa sổ",
                WindowOp::Close => "Đóng cửa sổ",
                WindowOp::ShowDesktop => "Hiện màn hình nền",
            }
            .into(),
            Action::Volume(p) => format!("Âm lượng {p}%"),
            Action::Wait(_) => "Đợi một chút".into(),
            Action::Show { text, .. } => text.clone(),
            Action::ClearMarks => "Xóa ghi chú".into(),
            Action::Done { message, .. } => message.clone(),
        }
    }
}

fn on_off(s: &str) -> Option<bool> {
    match s {
        "on" => Some(true),
        "off" => Some(false),
        _ => None,
    }
}

fn num(v: &Value) -> Option<f64> {
    v.as_f64().or_else(|| v.as_str()?.trim().parse().ok())
}

pub fn shorten(s: &str, max: usize) -> String {
    if s.chars().count() <= max {
        return s.to_string();
    }
    s.chars().take(max - 1).collect::<String>().trim_end().to_string() + "…"
}

fn combo_label(c: &Combo) -> String {
    use crate::keys::Key::*;
    c.0.iter()
        .map(|k| match k {
            Char(c) => c.to_uppercase().to_string(),
            F(n) => format!("F{n}"),
            k => format!("{k:?}"),
        })
        .collect::<Vec<_>>()
        .join("+")
}

/// Chỉ nhận liên kết web. Chặn `file:`, `ms-settings:`, `javascript:` và các giao thức lạ.
pub fn web_url(s: &str) -> Option<String> {
    let s = s.trim();
    if s.is_empty() || s.chars().any(|c| c.is_control() || c.is_whitespace() || c == '"') {
        return None;
    }
    let l = s.to_ascii_lowercase();
    if l.starts_with("https://") || l.starts_with("http://") {
        return Some(s.to_string());
    }
    let host = s.split(['/', '?', '#']).next()?;
    let port_ok = host.split_once(':').is_none_or(|(_, p)| !p.is_empty() && p.bytes().all(|b| b.is_ascii_digit()));
    (host.contains('.') && port_ok).then(|| format!("https://{s}"))
}

/// Khai báo công cụ gửi cho Gemini. Khi người dùng nói, mỗi lệnh có thêm ô `heard` để AI ghi lại lời đã nghe.
/// Không làm thành một công cụ riêng: có model gọi xong công cụ đó là dừng, mất thêm hẳn một lượt mới chịu làm.
pub fn declarations(voice: bool) -> Value {
    let mut all = every_tool();
    if voice && let Some(a) = all.as_array_mut() {
        for d in a {
            let p = &mut d["parameters"];
            p["type"] = json!("OBJECT");
            p["properties"]["heard"] = json!({"type": "STRING", "description":
                "What the user said, word for word, in the language they spoke. From the second call on just write -"});
            match p["required"].as_array_mut() {
                Some(r) => r.insert(0, json!("heard")),
                None => p["required"] = json!(["heard"]),
            }
        }
    }
    all
}

fn every_tool() -> Value {
    let int = |d: &str| json!({"type": "INTEGER", "description": d});
    let text = |d: &str| json!({"type": "STRING", "description": d});
    let flag = |d: &str| json!({"type": "BOOLEAN", "description": d});
    let pick = |d: &str, v: &[&str]| json!({"type": "STRING", "description": d, "enum": v});
    let f = |name: &str, desc: &str, props: Value, req: &[&str]| json!({"name": name, "description": desc, "parameters": {"type": "OBJECT", "properties": props, "required": req}});
    let bare = |name: &str, desc: &str| json!({"name": name, "description": desc});
    let x = || int("0-1000 from the left edge of the screenshot");
    let y = || int("0-1000 from the top edge of the screenshot");
    let risky = || {
        flag(
            "true if this sends, posts, buys, pays, submits, installs, or deletes something. The user is asked to confirm.",
        )
    };
    json!([
        f(
            "open_app",
            "Open or switch to an installed app. Always prefer this over clicking icons or the Start menu. Never call it for the app that is already the active window.",
            json!({"name": text("app name, e.g. notepad, chrome, word, cài đặt")}),
            &["name"]
        ),
        f(
            "open_url",
            "Open a web page in the default browser. Prefer this over typing in the address bar. For a web search use https://www.google.com/search?q=...",
            json!({"url": text("https link")}),
            &["url"]
        ),
        f(
            "click",
            "Click the exact center of something visible in the latest screenshot.",
            json!({"x": x(), "y": y(), "target": text("short name of the thing, in the user's language"), "button": pick("default left", &["left", "right", "middle"]), "count": int("2 for double click"), "switch_now": pick("REQUIRED for toggles and checkboxes: the state you see right now", &["on", "off"]), "switch_to": pick("REQUIRED for toggles and checkboxes: the state the user wants", &["on", "off"]), "risky": risky()}),
            &["x", "y", "target"]
        ),
        f(
            "type_text",
            "Type into the field that already has focus. Click the field first if needed. Write everything in ONE call, lists and paragraphs included: put \\n between lines.",
            json!({"text": text("the complete text, may contain line breaks"), "clear": flag("select all and replace what is there"), "enter": flag("press Enter afterwards"), "risky": risky()}),
            &["text"]
        ),
        f(
            "press_keys",
            "Press a key or shortcut such as ctrl+s, alt+tab, enter, win+d.",
            json!({"keys": text("keys joined by +"), "times": int("repeat count"), "risky": risky()}),
            &["keys"]
        ),
        f(
            "scroll",
            "Scroll at a point.",
            json!({"x": x(), "y": y(), "direction": pick("", &["up", "down", "left", "right"]), "amount": int("wheel notches, default 5")}),
            &["direction"]
        ),
        f(
            "drag",
            "Drag from one point to another, e.g. to move a slider or select text.",
            json!({"x1": x(), "y1": y(), "x2": x(), "y2": y()}),
            &["x1", "y1", "x2", "y2"]
        ),
        f(
            "window",
            "Manage a window.",
            json!({"op": pick("", &["minimize", "maximize", "restore", "close", "show_desktop"]), "title": text("part of the window title; empty means the active window")}),
            &["op"]
        ),
        f("set_volume", "Set the system volume.", json!({"percent": int("0-100")}), &["percent"]),
        f("wait", "Wait for something slow to load.", json!({"ms": int("milliseconds")}), &["ms"]),
        f(
            "show",
            "Draw on the screen to teach or point something out without clicking it.",
            json!({"x": x(), "y": y(), "mark": pick("", &["circle", "arrow", "note"]), "text": text("very short label in the user's language")}),
            &["x", "y", "mark", "text"]
        ),
        bare("clear_marks", "Remove everything drawn with show."),
        f(
            "done",
            "The task is finished, or you are only answering. This ends the turn.",
            json!({"message": text("one short friendly sentence for the user, in their language")}),
            &["message"]
        ),
    ])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn doc_lenh_bam() {
        let a = Action::parse("click", &json!({"x": 584, "y": "440", "target": "nút Áp dụng"})).unwrap();
        assert_eq!(a.point(), Some(Pt { x: 584.0, y: 440.0 }));
        assert_eq!(a.label(), "Bấm nút Áp dụng");
        assert!(Action::parse("click", &json!({"x": 1500, "y": 2})).is_err());
        assert!(Action::parse("click", &json!({"x": 10})).is_err());
        assert!(Action::parse("format_disk", &json!({})).is_err());
    }

    #[test]
    fn chi_mo_lien_ket_web() {
        assert_eq!(web_url("youtube.com/feed").as_deref(), Some("https://youtube.com/feed"));
        assert_eq!(web_url("localhost.dev:8080").as_deref(), Some("https://localhost.dev:8080"));
        for bad in
            ["file:///C:/x", "javascript:alert(1)", "ms-settings:display", "a b.com", "", "x.exe\" /c", "c.d:evil"]
        {
            assert_eq!(web_url(bad), None, "{bad}");
        }
    }

    #[test]
    fn moi_cong_cu_khai_bao_deu_doc_duoc() {
        let sample = json!({"text": "a", "name": "a", "url": "a.vn", "x": 1, "y": 1, "x1": 1, "y1": 1, "x2": 1, "y2": 1, "keys": "a", "op": "close", "percent": 5, "ms": 5, "mark": "note", "message": "a", "direction": "up", "target": "a"});
        for d in declarations(true).as_array().unwrap() {
            let n = d["name"].as_str().unwrap();
            assert_eq!(d["parameters"]["required"][0], "heard", "{n}");
            assert!(Action::parse(n, &sample).is_ok(), "{n}");
        }
    }
}
