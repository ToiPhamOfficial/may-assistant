//! Lệnh nhanh: hiểu ngay trên máy, không tốn lượt gọi AI, không cần mạng.
//! Chỉ nhận câu khớp trọn vẹn. Câu nào còn phân vân thì nhường cho AI.

use crate::action::{Action, WindowOp};
use crate::keys::Combo;
use crate::text::fold;

#[derive(Clone, Debug, PartialEq)]
pub enum Local {
    Do(Action),
    /// Chỉnh âm lượng theo bước.
    VolumeStep(i8),
    /// Mở ứng dụng, chỉ khi máy có ứng dụng tên đó.
    OpenIfInstalled(String),
    /// Tắt hoặc mở tiếng của cả máy.
    Mute(bool),
    Stop,
    Clock,
}

const SITES: &[(&str, &str)] = &[
    ("youtube", "https://www.youtube.com"),
    ("google", "https://www.google.com"),
    ("gmail", "https://mail.google.com"),
    ("facebook", "https://www.facebook.com"),
    ("tiktok", "https://www.tiktok.com"),
    ("github", "https://github.com"),
    ("google drive", "https://drive.google.com"),
    ("google docs", "https://docs.google.com"),
    ("chatgpt", "https://chatgpt.com"),
    ("gemini", "https://gemini.google.com"),
    ("shopee", "https://shopee.vn"),
    ("google maps", "https://maps.google.com"),
    ("google dich", "https://translate.google.com"),
];

/// Từ nối cho biết câu có nhiều việc, phải để AI lo.
const MULTI: &[&str] = &[" roi ", " va ", " sau do ", " xong ", " then ", " and ", " giup minh go", ",", ";"];

pub fn parse(input: &str) -> Option<Local> {
    use Local::*;
    let f = fold(input);
    let mut s = f.trim_matches(|c: char| !c.is_alphanumeric());
    for p in ["may oi", "nay may", "e may", "hey may"] {
        if let Some(r) = s.strip_prefix(p).filter(|r| r.starts_with([',', ' '])) {
            s = r.trim_start_matches([',', ' ']);
        }
    }
    for p in ["hay ", "please ", "lam on "] {
        s = s.strip_prefix(p).unwrap_or(s);
    }
    for t in [
        " giup minh voi",
        " giup minh",
        " giup toi",
        " cho minh",
        " cho toi",
        " di nhe",
        " nhe",
        " nha",
        " voi",
        " di",
        " please",
    ] {
        s = s.strip_suffix(t).unwrap_or(s).trim_end();
    }
    if s.is_empty() || MULTI.iter().any(|m| s.contains(m)) {
        return None;
    }
    let key = |k: &str| Do(Action::Keys { combo: Combo::parse(k).unwrap(), times: 1, risky: false });
    let win = |op| Do(Action::Window { op, title: String::new() });
    Some(match s {
        "dung" | "dung lai" | "thoi" | "stop" | "huy" | "cancel" | "ngung" => Stop,
        "tang am luong" | "to len" | "cho to len" | "volume up" | "van to len" => VolumeStep(10),
        "giam am luong" | "nho lai" | "cho nho lai" | "volume down" | "van nho lai" => VolumeStep(-10),
        "tat tieng" | "mute" | "tat am" => Mute(true),
        "mo tieng" | "bat tieng" | "unmute" => Mute(false),
        "tam dung nhac" | "dung nhac" | "phat nhac" | "tiep tuc nhac" | "play" | "pause" => key("playpause"),
        "bai tiep theo" | "chuyen bai" | "next" | "bai tiep" => key("nexttrack"),
        "bai truoc" | "bai truoc do" => key("prevtrack"),
        "thu nho cua so" | "thu nho" | "minimize" => win(WindowOp::Minimize),
        "phong to cua so" | "phong to" | "maximize" => win(WindowOp::Maximize),
        "dong cua so" | "dong cua so nay" | "close window" => win(WindowOp::Close),
        "hien man hinh nen" | "ve man hinh nen" | "ve desktop" | "show desktop" => win(WindowOp::ShowDesktop),
        "chup man hinh" | "screenshot" => key("win+shift+s"),
        "may gio roi" | "may gio" | "bay gio la may gio" => Clock,
        _ => return more(s, input),
    })
}

/// "âm lượng 50", "giảm âm lượng còn 30%", "tăng âm lượng thêm 20".
fn volume(s: &str) -> Option<Local> {
    let s = s.replace('%', " ");
    let (up, rest) = match s.split_once(' ')? {
        ("tang", r) => (Some(true), r),
        ("giam" | "ha", r) => (Some(false), r),
        ("dat" | "chinh" | "de" | "cho", r) => (None, r),
        _ => (None, s.as_str()),
    };
    let rest = rest.strip_prefix("am luong").or_else(|| rest.strip_prefix("volume"))?;
    let (mut target, mut step, mut n) = (up.is_none(), false, None);
    for w in rest.split_whitespace() {
        match w {
            "con" | "xuong" | "len" | "toi" | "den" | "o" | "muc" | "bang" | "thanh" => target = true,
            "them" | "bot" => step = true,
            "phan" | "tram" => {}
            _ if n.is_none() => n = Some(w.parse::<u8>().ok().filter(|n| *n <= 100)?),
            _ => return None,
        }
    }
    let n = n?;
    if target && !step {
        return Some(Local::Do(Action::Volume(n)));
    }
    Some(Local::VolumeStep(if up? { n as i8 } else { -(n as i8) }))
}

fn more(s: &str, original: &str) -> Option<Local> {
    if let Some(l) = volume(s) {
        return Some(l);
    }
    for (p, base) in [
        ("tim tren youtube ", "https://www.youtube.com/results?search_query="),
        ("tim tren google ", "https://www.google.com/search?q="),
        ("mo youtube tim ", "https://www.youtube.com/results?search_query="),
        ("mo google tim ", "https://www.google.com/search?q="),
        ("google ", "https://www.google.com/search?q="),
    ] {
        if s.starts_with(p) && !SITES.iter().any(|(n, _)| *n == s) {
            // Lấy lại câu gốc để giữ dấu tiếng Việt trong từ khóa.
            let n = p.split_whitespace().count();
            let words: Vec<&str> = original.split_whitespace().collect();
            let q = (words.len() > n).then(|| words[n..].join(" "))?;
            // Câu gốc có lời gọi phía trước thì không chắc vị trí, để AI lo.
            if !fold(original).starts_with(p) {
                return None;
            }
            return Some(Local::Do(Action::OpenUrl(format!("{base}{}", percent(&q)))));
        }
    }
    for p in ["mo trang ", "vao trang ", "mo ung dung ", "mo app ", "mo ", "vao ", "bat ", "open ", "khoi dong "] {
        let Some(name) = s.strip_prefix(p) else { continue };
        if name.is_empty() || name.split(' ').count() > 4 {
            return None;
        }
        if let Some((_, u)) = SITES.iter().find(|(n, _)| *n == name) {
            return Some(Local::Do(Action::OpenUrl(u.to_string())));
        }
        if p == "mo trang " || p == "vao trang " {
            return crate::action::web_url(name).map(|u| Local::Do(Action::OpenUrl(u)));
        }
        return Some(Local::OpenIfInstalled(spoken(original, name)));
    }
    None
}

/// Tìm lại `name` trong câu gốc để giữ dấu tiếng Việt, vì Mây sẽ đọc tên này lên.
fn spoken(original: &str, name: &str) -> String {
    let words: Vec<&str> =
        original.split_whitespace().map(|w| w.trim_matches(|c: char| !c.is_alphanumeric())).collect();
    let n = name.split(' ').count();
    words.windows(n).map(|w| w.join(" ")).find(|w| fold(w) == name).unwrap_or_else(|| name.to_string())
}

pub fn percent(s: &str) -> String {
    let mut o = String::new();
    for b in s.bytes() {
        match b {
            b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => o.push(b as char),
            b' ' => o.push('+'),
            _ => o.push_str(&format!("%{b:02X}")),
        }
    }
    o
}

/// Tên gọi tiếng Việt và tên hay dùng của ứng dụng có sẵn trong Windows.
pub fn app_alias(folded: &str) -> Option<&'static str> {
    Some(match folded {
        "notepad" | "so ghi chu" | "note pad" => "notepad.exe",
        "may tinh" | "calculator" | "calc" | "may tinh bo tui" => "calc.exe",
        "paint" | "ve" => "mspaint.exe",
        "file explorer" | "explorer" | "thu muc" | "quan ly tap tin" | "quan ly file" | "my computer" | "this pc" => {
            "explorer.exe"
        }
        "task manager" | "quan ly tac vu" => "taskmgr.exe",
        "cai dat" | "settings" | "cai dat windows" => "ms-settings:",
        "word" | "microsoft word" => "winword.exe",
        "excel" | "microsoft excel" => "excel.exe",
        "powerpoint" | "power point" | "microsoft powerpoint" => "powerpnt.exe",
        "chrome" | "google chrome" => "chrome.exe",
        "edge" | "microsoft edge" => "msedge.exe",
        "firefox" => "firefox.exe",
        "coc coc" => "browser.exe",
        "camera" | "may anh" => "microsoft.windows.camera:",
        _ => return None,
    })
}

/// Chọn ứng dụng khớp nhất trong danh sách tên đã cài. Trả về vị trí.
pub fn best_app(want: &str, names: &[String]) -> Option<usize> {
    let w = fold(want);
    let w = w.trim_end_matches(".exe");
    if w.is_empty() {
        return None;
    }
    let mut best: Option<(i32, usize, usize)> = None;
    for (i, n) in names.iter().enumerate() {
        let f = fold(n);
        let tokens: Vec<&str> = f.split(|c: char| !c.is_alphanumeric()).filter(|t| !t.is_empty()).collect();
        let score = if f == w {
            100
        } else if f.starts_with(w) && f[w.len()..].starts_with([' ', '-', '.']) {
            80
        } else if w.split(' ').all(|t| tokens.contains(&t)) {
            60
        } else if w.len() >= 4 && f.replace(' ', "") == w.replace(' ', "") {
            95
        } else if w.len() >= 4 && tokens.iter().any(|t| t.starts_with(w)) {
            40
        } else {
            continue;
        };
        // "Uninstall Zalo" không phải là Zalo.
        if ["uninstall", "go cai dat", "readme", "help", "website"].iter().any(|b| f.contains(b) && !w.contains(b)) {
            continue;
        }
        let cand = (score, f.len(), i);
        if best.is_none_or(|b| cand.0 > b.0 || (cand.0 == b.0 && cand.1 < b.1)) {
            best = Some(cand);
        }
    }
    best.map(|b| b.2)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lenh_don_gian() {
        assert_eq!(parse("Tăng âm lượng giúp mình với"), Some(Local::VolumeStep(10)));
        assert_eq!(parse("Mây ơi, âm lượng 50%"), Some(Local::Do(Action::Volume(50))));
        assert_eq!(parse("Giảm âm lượng còn 30%"), Some(Local::Do(Action::Volume(30))));
        assert_eq!(parse("tăng âm lượng lên 80 phần trăm"), Some(Local::Do(Action::Volume(80))));
        assert_eq!(parse("tăng âm lượng thêm 20%"), Some(Local::VolumeStep(20)));
        assert_eq!(parse("giảm âm lượng 15"), Some(Local::VolumeStep(-15)));
        assert_eq!(
            parse("Mở YouTube tìm nhạc chill"),
            Some(Local::Do(Action::OpenUrl("https://www.youtube.com/results?search_query=nh%E1%BA%A1c+chill".into())))
        );
        assert_eq!(parse("mở Notepad đi"), Some(Local::OpenIfInstalled("Notepad".into())));
        assert_eq!(parse("mở máy tính giúp mình"), Some(Local::OpenIfInstalled("máy tính".into())));
        assert_eq!(parse("Dừng lại!"), Some(Local::Stop));
        assert_eq!(parse("mở youtube"), Some(Local::Do(Action::OpenUrl("https://www.youtube.com".into()))));
        assert_eq!(
            parse("tìm trên google thời tiết Hà Nội"),
            Some(Local::Do(Action::OpenUrl(
                "https://www.google.com/search?q=th%E1%BB%9Di+ti%E1%BA%BFt+H%C3%A0+N%E1%BB%99i".into()
            )))
        );
    }

    #[test]
    fn viec_phuc_tap_nhuong_cho_ai() {
        for s in [
            "mở Notepad rồi gõ xin chào",
            "mở chrome và vào facebook",
            "tắt chế độ tối",
            "bấm vào nút Áp dụng",
            "âm lượng 500",
            "giảm âm lượng của Zalo",
            "giảm âm lượng còn một nửa",
            "",
            "???",
            "mở file báo cáo tuần trước mình vừa làm",
        ] {
            assert_eq!(parse(s), None, "{s}");
        }
    }

    #[test]
    fn chon_ung_dung() {
        let names: Vec<String> =
            ["Uninstall Zalo", "Zalo", "Google Chrome", "Visual Studio Code", "Visual Studio Installer", "Word"]
                .map(String::from)
                .into();
        let f = |w: &str| best_app(w, &names).map(|i| names[i].as_str());
        assert_eq!(f("zalo"), Some("Zalo"));
        assert_eq!(f("chrome"), Some("Google Chrome"));
        assert_eq!(f("visual studio code"), Some("Visual Studio Code"));
        assert_eq!(f("photoshop"), None);
    }
}
