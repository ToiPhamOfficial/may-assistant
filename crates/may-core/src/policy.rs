//! Hàng rào an toàn chạy ngay trên máy. AI nói gì cũng phải qua đây trước khi chạm vào máy tính.

use crate::action::{Action, WindowOp, shorten};
use crate::geom::Rect;
use crate::keys::Key;
use crate::text::fold;

/// Thứ thật sự nằm dưới điểm sắp bấm, hoặc đang được chọn, do UI Automation cho biết.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Element {
    pub name: String,
    pub role: Role,
    pub rect: Rect,
    pub password: bool,
    /// Trạng thái thật của công tắc hoặc ô chọn, nếu là loại đó.
    pub on: Option<bool>,
    /// Nút đang mờ, bấm vào không có tác dụng.
    pub disabled: bool,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Role {
    Button,
    Link,
    MenuItem,
    ListItem,
    Toggle,
    Edit,
    #[default]
    Other,
}

/// Bối cảnh lúc sắp làm.
#[derive(Clone, Debug, Default)]
pub struct Scene {
    /// Thứ dưới con trỏ với lệnh bấm, ô đang chọn với lệnh gõ.
    pub element: Option<Element>,
    pub window: String,
    pub process: String,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, serde::Serialize, serde::Deserialize, Default)]
#[serde(rename_all = "snake_case")]
pub enum AskLevel {
    /// Hỏi trước mọi lần bấm và gõ.
    Always,
    /// Chỉ hỏi khi gửi, xóa, mua, đăng, cài đặt.
    #[default]
    Risky,
}

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Verdict {
    Allow,
    Ask(Question),
    Deny(String),
}

#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Question {
    pub text: String,
    /// Mất tiền hoặc mất dữ liệu: phải bấm hay nhấn phím, không nhận đồng ý bằng giọng nói vì có thể nghe nhầm.
    pub grave: bool,
}

/// Cụm từ trên nút (đã bỏ dấu) cho biết hành động khó rút lại.
const RISKY: &[(&str, &[&str])] = &[
    (
        "gửi",
        &[
            "gui",
            "gui di",
            "gui tin nhan",
            "gui tin",
            "gui email",
            "gui ngay",
            "send",
            "send now",
            "send message",
            "submit",
            "nop bai",
            "nop",
        ],
    ),
    (
        "xóa",
        &[
            "xoa",
            "xoa vinh vien",
            "xoa tat ca",
            "xoa het",
            "delete",
            "delete permanently",
            "delete all",
            "remove",
            "erase",
            "empty recycle bin",
            "don sach thung rac",
            "do thung rac",
            "format",
            "dinh dang",
            "uninstall",
            "go cai dat",
        ],
    ),
    (
        "mua hoặc trả tiền",
        &[
            "mua",
            "mua ngay",
            "mua hang",
            "dat hang",
            "thanh toan",
            "tra tien",
            "chuyen tien",
            "chuyen khoan",
            "nap tien",
            "buy",
            "buy now",
            "purchase",
            "checkout",
            "place order",
            "place your order",
            "pay",
            "pay now",
            "subscribe",
            "dang ky mua",
            "dat ve",
            "dat phong",
            "book now",
            "reserve",
        ],
    ),
    ("đăng công khai", &["dang", "dang bai", "chia se ngay", "post", "publish", "tweet", "xuat ban", "phat hanh"]),
    ("cài phần mềm", &["install", "install now", "cai dat ngay"]),
    ("tắt máy", &["shut down", "restart", "tat may", "khoi dong lai", "sign out", "dang xuat"]),
];

/// Ứng dụng nhắn tin: ở đây phím Enter nghĩa là gửi.
const CHAT: &[&str] = &[
    "zalo",
    "messenger",
    "telegram",
    "discord",
    "slack",
    "teams",
    "whatsapp",
    "viber",
    "skype",
    "signal",
    "instagram",
];

/// Những từ chỉ tính khi đứng một mình: "Đăng nhập", "Mua sắm", "Pay attention" là vô hại.
const ALONE: &[&str] = &["dang", "mua", "pay", "dat ve"];

fn risk_of(name: &str) -> Option<&'static str> {
    let f = fold(name);
    let f = f.trim_matches(|c: char| !c.is_alphanumeric());
    // Bỏ phần phím tắt mà nhiều ứng dụng ghi kèm: "Gửi (Ctrl+Enter)".
    let head = f.split(['(', '\t', '|']).next().unwrap_or(f).trim();
    if head.is_empty() || head.chars().count() > 40 {
        return None;
    }
    RISKY.iter().find_map(|(why, words)| {
        words
            .iter()
            .any(|w| {
                head == *w
                    || (!ALONE.contains(w)
                        && head.strip_prefix(w).is_some_and(|r| r.starts_with(' '))
                        && head.split(' ').count() <= 4)
            })
            .then_some(*why)
    })
}

fn is_chat(s: &Scene) -> bool {
    let (w, p) = (fold(&s.window), fold(&s.process));
    CHAT.iter().any(|c| p.contains(c) || w.split(|c: char| !c.is_alphanumeric()).any(|t| t == *c))
}

pub fn assess(a: &Action, s: &Scene, level: AskLevel) -> Verdict {
    let place = if s.window.is_empty() { String::new() } else { format!(" trong “{}”", shorten(&s.window, 40)) };
    if let Action::Type { .. } = a
        && s.element.as_ref().is_some_and(|e| e.password)
    {
        return Verdict::Deny("Đây là ô mật khẩu, bạn tự gõ giúp Mây nhé.".into());
    }
    let put = |why: String, grave| Verdict::Ask(Question { text: why + &place + "?", grave });
    let ask = |why: String| put(why, false);
    let grave = |why: &str| ["xóa", "mua hoặc trả tiền", "tắt máy"].contains(&why);
    match a {
        Action::Click { target, risky, .. } => {
            let real = s.element.as_ref().filter(|e| e.role != Role::Edit).map(|e| e.name.as_str()).unwrap_or("");
            if let Some(why) = risk_of(real).or_else(|| risk_of(target)) {
                let name = if real.is_empty() { target } else { real };
                return put(format!("Bấm “{}” để {why}", shorten(name, 40)), grave(why));
            }
            if *risky {
                return ask(format!("Bấm “{}”", shorten(if target.is_empty() { real } else { target }, 40)));
            }
        }
        Action::Type { text, enter, risky, .. } => {
            // Xuống dòng trong khung chat cũng là gửi.
            if (*enter || text.contains('\n')) && is_chat(s) {
                return ask(format!("Gửi “{}”", shorten(text.trim(), 120)));
            }
            if *risky {
                return ask(format!("Gõ “{}”", shorten(text.trim(), 120)));
            }
        }
        Action::Keys { combo, risky, .. } => {
            if combo.has(Key::Enter) && is_chat(s) {
                return ask("Nhấn Enter để gửi tin".into());
            }
            if combo.has(Key::Enter)
                && let Some(why) = s.element.as_ref().and_then(|e| risk_of(&e.name))
            {
                return put(format!("Nhấn Enter để {why}"), grave(why));
            }
            if combo.has(Key::Delete) && combo.has(Key::Shift) {
                return put("Xóa vĩnh viễn".into(), true);
            }
            if combo.has(Key::Win) && combo.has(Key::Char('r')) {
                return Verdict::Deny("Mây không dùng hộp Run để chạy lệnh.".into());
            }
            if *risky {
                return ask(a.label());
            }
        }
        _ => {}
    }
    if level == AskLevel::Always
        && matches!(
            a,
            Action::Click { .. }
                | Action::Type { .. }
                | Action::Keys { .. }
                | Action::Drag { .. }
                | Action::Window { op: WindowOp::Close, .. }
        )
    {
        return ask(a.label());
    }
    Verdict::Allow
}

/// Chặn các chương trình chạy lệnh: một trang web xấu có thể dụ AI mở chúng rồi gõ lệnh.
pub fn is_shell(app: &str) -> bool {
    let f = fold(app);
    let f = f.trim_end_matches(".exe");
    [
        "cmd",
        "powershell",
        "pwsh",
        "terminal",
        "command prompt",
        "dau nhac lenh",
        "wsl",
        "regedit",
        "registry editor",
        "windows powershell",
        "windows terminal",
    ]
    .contains(&f)
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;

    fn act(n: &str, v: serde_json::Value) -> Action {
        Action::parse(n, &v).unwrap()
    }
    fn on(name: &str, role: Role) -> Scene {
        Scene { element: Some(Element { name: name.into(), role, ..Default::default() }), ..Default::default() }
    }
    fn click(target: &str, s: &Scene) -> Verdict {
        assess(&act("click", json!({"x": 1, "y": 1, "target": target})), s, AskLevel::Risky)
    }

    #[test]
    fn ten_nut_that_quan_trong_hon_loi_ai() {
        // AI bảo là "nút đóng" nhưng dưới con trỏ là nút Xóa vĩnh viễn.
        assert!(matches!(click("nút đóng", &on("Xóa vĩnh viễn", Role::Button)), Verdict::Ask(_)));
        assert!(matches!(click("", &on("Send (Ctrl+Enter)", Role::Button)), Verdict::Ask(_)));
        assert!(matches!(click("Thanh toán", &Scene::default()), Verdict::Ask(_)));
        assert!(matches!(click("Place order now", &Scene::default()), Verdict::Ask(_)));
    }

    #[test]
    fn khong_hoi_nhung_nut_vo_hai() {
        for ok in [
            "Cài đặt",
            "Áp dụng",
            "Hủy",
            "OK",
            "Đăng nhập",
            "Guitar",
            "Gửi lời chào tới các bạn học sinh lớp 12",
            "Posts",
            "Đang tải",
            "Payload",
            "Settings",
        ] {
            assert_eq!(click(ok, &on(ok, Role::Button)), Verdict::Allow, "{ok}");
        }
    }

    #[test]
    fn enter_trong_khung_chat_la_gui() {
        let chat = Scene { window: "Zalo - Nhóm lớp".into(), ..Default::default() };
        let doc = Scene { window: "Không có tiêu đề - Notepad".into(), ..Default::default() };
        let t = act("type_text", json!({"text": "mai đi học nhé", "enter": true}));
        assert!(
            matches!(assess(&t, &chat, AskLevel::Risky), Verdict::Ask(q) if q.text.contains("mai đi học nhé") && !q.grave)
        );
        assert_eq!(assess(&t, &doc, AskLevel::Risky), Verdict::Allow);
        let e = act("press_keys", json!({"keys": "enter"}));
        assert!(matches!(assess(&e, &chat, AskLevel::Risky), Verdict::Ask(_)));
        let nl = act("type_text", json!({"text": "a\nb"}));
        assert!(matches!(assess(&nl, &chat, AskLevel::Risky), Verdict::Ask(_)));
    }

    #[test]
    fn khong_go_vao_o_mat_khau() {
        let mut s = on("Mật khẩu", Role::Edit);
        s.element.as_mut().unwrap().password = true;
        assert!(matches!(assess(&act("type_text", json!({"text": "123"})), &s, AskLevel::Risky), Verdict::Deny(_)));
    }

    #[test]
    fn phim_nguy_hiem() {
        let k = |k: &str| assess(&act("press_keys", json!({"keys": k})), &Scene::default(), AskLevel::Risky);
        assert!(matches!(k("shift+delete"), Verdict::Ask(q) if q.grave));
        assert!(matches!(k("win+r"), Verdict::Deny(_)));
        assert_eq!(k("ctrl+s"), Verdict::Allow);
        assert!(is_shell("PowerShell") && is_shell("cmd.exe") && !is_shell("notepad"));
    }

    #[test]
    fn muc_hoi_moi_lan() {
        let s = Scene::default();
        assert!(matches!(
            assess(&act("click", json!({"x":1,"y":1,"target":"OK"})), &s, AskLevel::Always),
            Verdict::Ask(_)
        ));
        assert_eq!(assess(&act("scroll", json!({"direction":"up"})), &s, AskLevel::Always), Verdict::Allow);
    }
}
