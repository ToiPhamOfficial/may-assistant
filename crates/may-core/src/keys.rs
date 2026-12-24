//! Đọc tổ hợp phím do AI hoặc người dùng viết, ví dụ "ctrl+shift+s".

use crate::text::fold;

#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Key {
    Ctrl,
    Shift,
    Alt,
    Win,
    Enter,
    Esc,
    Tab,
    Space,
    Backspace,
    Delete,
    Insert,
    Home,
    End,
    PageUp,
    PageDown,
    Up,
    Down,
    Left,
    Right,
    PrintScreen,
    Menu,
    CapsLock,
    VolumeUp,
    VolumeDown,
    VolumeMute,
    MediaPlay,
    MediaNext,
    MediaPrev,
    F(u8),
    /// Chữ, số hoặc ký hiệu, luôn viết thường.
    Char(char),
}

impl Key {
    pub fn is_modifier(self) -> bool {
        matches!(self, Key::Ctrl | Key::Shift | Key::Alt | Key::Win)
    }

    fn parse(s: &str) -> Option<Key> {
        use Key::*;
        Some(match s {
            "ctrl" | "control" | "ctl" => Ctrl,
            "shift" => Shift,
            "alt" | "option" => Alt,
            "win" | "windows" | "meta" | "super" | "cmd" | "command" => Win,
            "enter" | "return" => Enter,
            "esc" | "escape" => Esc,
            "tab" => Tab,
            "space" | "spacebar" | "cach" => Space,
            "backspace" | "back" => Backspace,
            "delete" | "del" => Delete,
            "insert" | "ins" => Insert,
            "home" => Home,
            "end" => End,
            "pageup" | "page_up" | "page up" | "pgup" => PageUp,
            "pagedown" | "page_down" | "page down" | "pgdn" => PageDown,
            "up" | "arrowup" | "up arrow" => Up,
            "down" | "arrowdown" | "down arrow" => Down,
            "left" | "arrowleft" | "left arrow" => Left,
            "right" | "arrowright" | "right arrow" => Right,
            "printscreen" | "prtsc" | "print screen" => PrintScreen,
            "menu" | "apps" | "contextmenu" => Menu,
            "capslock" | "caps lock" => CapsLock,
            "volumeup" => VolumeUp,
            "volumedown" => VolumeDown,
            "volumemute" => VolumeMute,
            "mediaplaypause" | "playpause" => MediaPlay,
            "medianexttrack" | "nexttrack" => MediaNext,
            "mediaprevioustrack" | "prevtrack" => MediaPrev,
            "plus" => Char('+'),
            "minus" => Char('-'),
            _ => {
                if let Some(n) = s.strip_prefix('f').and_then(|n| n.parse::<u8>().ok())
                    && (1..=24).contains(&n)
                {
                    return Some(F(n));
                }
                let mut it = s.chars();
                match (it.next(), it.next()) {
                    (Some(c), None) => Char(c),
                    _ => return None,
                }
            }
        })
    }
}

/// Một tổ hợp: các phím bổ trợ đứng trước, phím chính đứng cuối.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct Combo(pub Vec<Key>);

impl Combo {
    pub fn parse(s: &str) -> Option<Combo> {
        let s = fold(s);
        // Giữ được phím "+" khi viết "ctrl++".
        let s = if let Some(p) = s.strip_suffix("++") { format!("{p}+plus") } else { s };
        if s == "+" {
            return Some(Combo(vec![Key::Char('+')]));
        }
        let mut keys = s.split('+').map(|p| Key::parse(p.trim())).collect::<Option<Vec<_>>>()?;
        if keys.is_empty() || keys.len() > 5 {
            return None;
        }
        keys.sort_by_key(|k| !k.is_modifier());
        keys.dedup();
        Some(Combo(keys))
    }

    pub fn has(&self, k: Key) -> bool {
        self.0.contains(&k)
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use Key::*;

    #[test]
    fn doc_to_hop() {
        assert_eq!(Combo::parse("Ctrl+Shift+S").unwrap().0, [Ctrl, Shift, Char('s')]);
        assert_eq!(Combo::parse("s + ctrl").unwrap().0, [Ctrl, Char('s')]);
        assert_eq!(Combo::parse("ctrl++").unwrap().0, [Ctrl, Char('+')]);
        assert_eq!(Combo::parse("F5").unwrap().0, [F(5)]);
        assert_eq!(Combo::parse("win").unwrap().0, [Win]);
        assert!(Combo::parse("ctrl+blah").is_none());
        assert!(Combo::parse("").is_none());
        assert!(Combo::parse("f99").is_none());
    }
}
