//! Cài đặt của người dùng, lưu thành JSON.

use crate::policy::AskLevel;
use serde::{Deserialize, Serialize};

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Pace {
    Fast,
    #[default]
    Normal,
    Slow,
}

impl Pace {
    /// Thời gian Mây con bay tới chỗ sắp bấm, để người dùng kịp nhìn.
    pub fn travel_ms(self) -> u64 {
        match self {
            Pace::Fast => 60,
            Pace::Normal => 180,
            Pace::Slow => 600,
        }
    }
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Motor {
    #[default]
    Fast,
    Live,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(default)]
pub struct Config {
    /// Khóa đã mã hóa bằng DPAPI, dạng base64. Không bao giờ lưu khóa thô.
    pub key_sealed: String,
    pub hotkey: String,
    pub ask: AskLevel,
    pub pace: Pace,
    pub motor: Motor,
    /// Mây trả lời thành tiếng.
    pub speak: bool,
    pub voice: String,
    /// Bật micro ngay khi gọi Mây.
    pub listen_on_open: bool,
    pub autostart: bool,
    /// Dặn dò riêng của người dùng.
    pub notes: String,
    pub models: Vec<String>,
    /// Vị trí bé Mây, tính theo phần nghìn màn hình.
    pub pos: Option<(i32, i32)>,
    pub onboarded: bool,
    /// Bé Mây luôn hiện trên màn hình, hay chỉ hiện khi được gọi.
    pub show_bot: bool,
}

impl Default for Config {
    fn default() -> Self {
        Config {
            key_sealed: String::new(),
            hotkey: "ctrl+shift+space".into(),
            ask: AskLevel::default(),
            pace: Pace::default(),
            motor: Motor::default(),
            speak: true,
            voice: "Leda".into(),
            listen_on_open: true,
            autostart: false,
            notes: String::new(),
            models: vec![],
            pos: None,
            onboarded: false,
            show_bot: true,
        }
    }
}

impl Config {
    /// Tệp hỏng hoặc thiếu mục thì dùng giá trị mặc định, không làm ứng dụng chết.
    pub fn from_json(s: &str) -> Config {
        serde_json::from_str(s.trim_start_matches('\u{feff}')).unwrap_or_default()
    }
    pub fn to_json(&self) -> String {
        serde_json::to_string_pretty(self).unwrap_or_default()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn luu_va_doc_lai() {
        let c = Config { notes: "gọi tôi là Tới".into(), pace: Pace::Slow, ..Default::default() };
        assert_eq!(Config::from_json(&c.to_json()), c);
    }

    #[test]
    fn tep_cu_hoac_hong_van_chay() {
        assert_eq!(Config::from_json("{hỏng"), Config::default());
        assert!(!Config::from_json(r#"{"speak":false,"muc_la":1}"#).speak);
    }
}
