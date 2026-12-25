//! Nghe hiểu: chép lại lời người dùng và hiểu ý trong mạch câu chuyện, trước khi được phép chọn hành động.
//!
//! Trước đây AI vừa nghe vừa ra lệnh trong một lượt. Nó viết tên lệnh trước rồi mới tới lời nghe được, nên khi nghe
//! không rõ thì hay bỏ qua lời nói và lặp lại việc vừa làm. Tách riêng ra thì nó buộc phải nghe trước.

use crate::cancel::Cancel;
use crate::gemini::{ApiError, Client, inline};
use crate::text::fold;
use crate::vad;
use serde::Deserialize;
use serde_json::{Value, json};
use std::sync::Arc;
use std::sync::mpsc::{Receiver, channel};
use std::time::Duration;

const RULES: &str = "You are the ears of Mây, a voice assistant that operates a Windows PC. \
Listen to the user's latest utterance (usually Vietnamese, often casual, short or mumbled) and work out what they want NOW. \
You do not act; another part of Mây acts on what you write.
- heard: exactly the words in the audio, nothing else. Names that are visible on screen are likely spelled the way they appear there. If there are no intelligible words, leave it empty. Never fill it with words from the conversation.
- link: how it relates to the conversation. new = a fresh request. not_done = the user says the last action did not work or they cannot see its result (\"chưa thấy\", \"đâu rồi\", \"có thấy gì đâu\"). correction = Mây did the wrong thing or misheard. follow_up = continues or refers back to the last request. answer = answers a question Mây just asked. chat = thanks, small talk, or a question that needs no action.
- request: one complete, standalone instruction in the user's language saying what Mây should do now, with every \"it\", \"that one\", \"again\" replaced by what it refers to. Keep the user's own meaning and add nothing. Never repeat the last action unless they ask for it. If they answer a question Mây asked, combine it with the original request. For chat, say what they mean.
- sure: yes = you clearly heard it and know what they want. no = words are missing or garbled, or something essential was not said and several choices are possible, for example \"open the playlist\" while several playlists are on screen. nothing = silence, noise, music, or people not talking to Mây. Judge only the words and their meaning: you cannot see the screen and the list may be missing things, so a thing that is not listed is no reason to answer no, and never say that something is not there.
- press: only when sure is yes and a single left click on one thing from the on-screen list fulfils the whole request, its name copied exactly as listed. Otherwise leave it empty: when it takes typing, scrolling, several steps, a switch marked (ON) or (OFF), something that is not listed, or you are not sure which one.
- ask: only when sure is no. One short, friendly question in the user's language that offers your best guess or names the likely choices. Mây calls herself Mây and calls the user bạn.";

/// Câu nói mới liên quan thế nào tới chuyện vừa rồi.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Link {
    #[default]
    New,
    NotDone,
    Correction,
    FollowUp,
    Answer,
    Chat,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Sure {
    Yes,
    #[default]
    No,
    Nothing,
}

#[derive(Clone, Debug, Default, PartialEq, Deserialize)]
#[serde(default)]
pub struct Heard {
    pub heard: String,
    pub link: Link,
    pub request: String,
    /// Tên nút mà chỉ cần bấm một cái là xong việc. Thường để trống.
    pub press: String,
    pub sure: Sure,
    pub ask: String,
}

const COPY: &str = "Write down exactly the words spoken in the audio. The speaker is giving a short command to a \
computer assistant, usually in Vietnamese. Output only the words. If nothing intelligible is said, output a single dash.";

/// Hai bản chép giống nhau dưới mức này thì ít nhất một bên đã nghe sai.
const AGREE: f32 = 0.55;

/// Tai thứ hai: model khác chép lại lời nói mà không biết gì về câu chuyện hay màn hình.
/// AI nghe sai mà vẫn tự tin thì không tự nhận ra được, nhưng hai bên hiếm khi nghe sai giống hệt nhau.
pub struct SecondEar {
    rx: Receiver<String>,
    stop: Cancel,
}

impl SecondEar {
    pub fn start(client: &Arc<Client>, pcm: &[i16]) -> SecondEar {
        let (tx, rx) = channel();
        let (client, pcm, stop) = (client.clone(), pcm.to_vec(), Cancel::default());
        let cancel = stop.clone();
        std::thread::spawn(move || {
            let body = json!({
                "contents": [{"role": "user", "parts": [inline("audio/wav", &vad::wav(&vad::louder(&pcm), vad::RATE as u32))]}],
                "systemInstruction": {"parts": [{"text": COPY}]},
                "generationConfig": {"temperature": 0, "maxOutputTokens": 200}
            });
            let mut text = String::new();
            let r = client.listen_twice(&body, &cancel, |p| {
                if p["thought"].as_bool() != Some(true) {
                    text += p["text"].as_str().unwrap_or("");
                }
                true
            });
            if r.is_ok() && !text.trim().is_empty() {
                let _ = tx.send(text);
            }
        });
        SecondEar { rx, stop }
    }

    /// Tai thứ hai nghe ra câu khác hẳn. Nó chưa nghe xong sau `wait` thì thôi, không bắt người dùng đợi.
    pub fn disagrees(&self, heard: &str, wait: Duration) -> bool {
        let Ok(other) = self.rx.recv_timeout(wait) else { return false };
        let s = alike(heard, &other);
        crate::log::write(|| format!("tai thứ hai: {:?}, khớp {s:.2}", other.trim()));
        s < AGREE
    }
}

impl Drop for SecondEar {
    fn drop(&mut self) {
        self.stop.cancel();
    }
}

/// Hai câu giống nhau cỡ nào, từ 0 đến 1, tính theo số từ chung đúng thứ tự. Không kể dấu và chữ hoa.
fn alike(a: &str, b: &str) -> f32 {
    let words = |s: &str| -> Vec<String> {
        fold(s).split(|c: char| !c.is_alphanumeric()).filter(|w| !w.is_empty()).map(String::from).collect()
    };
    let (a, b) = (words(a), words(b));
    let mut row = vec![0; b.len() + 1];
    for x in &a {
        let mut diag = 0;
        for (j, y) in b.iter().enumerate() {
            let up = row[j + 1];
            row[j + 1] = if x == y { diag + 1 } else { up.max(row[j]) };
            diag = up;
        }
    }
    2.0 * row[b.len()] as f32 / (a.len() + b.len()).max(1) as f32
}

/// `scene` là cửa sổ đang mở, tên các nút trên màn hình và những việc vừa làm.
pub fn listen(client: &Arc<Client>, pcm: &[i16], scene: &str, cancel: &Cancel) -> Result<Heard, ApiError> {
    let text = |d: &str| json!({"type": "STRING", "description": d});
    let body = json!({
        "contents": [{"role": "user", "parts": [
            {"text": format!("{scene}\nThe user's latest utterance is the audio.")},
            inline("audio/wav", &vad::wav(&vad::louder(pcm), vad::RATE as u32)),
        ]}],
        "systemInstruction": {"parts": [{"text": RULES}]},
        "generationConfig": {"temperature": 0, "maxOutputTokens": 500, "responseMimeType": "application/json",
            "responseSchema": {"type": "OBJECT", "required": ["heard", "link", "request", "sure", "press"],
                // Thứ tự này là mấu chốt: chép lời trước, hiểu ý sau, tự hỏi có chắc không rồi mới được chỉ nút.
                "propertyOrdering": ["heard", "link", "request", "sure", "press", "ask"],
                "properties": {
                    "heard": text("the exact words in the audio"),
                    "link": {"type": "STRING", "enum": ["new", "not_done", "correction", "follow_up", "answer", "chat"]},
                    "request": text("what Mây should do now, standalone"),
                    "press": text("exact name of the one on-screen thing to click, or empty"),
                    "sure": {"type": "STRING", "enum": ["yes", "no", "nothing"]},
                    "ask": text("the question to ask back when sure is no")}}}
    });
    let (mut raw, mut out) = (String::new(), None);
    client.listen(&body, cancel, |p: &Value| {
        if p["thought"].as_bool() != Some(true) {
            raw += p["text"].as_str().unwrap_or("");
        }
        out = serde_json::from_str::<Heard>(&raw).ok();
        out.is_none()
    })?;
    crate::log::write(|| format!("nghe: {raw}"));
    // Trả lời hỏng thì coi như nghe chưa rõ, để hỏi lại chứ không đoán.
    let mut h = out.unwrap_or_default();
    h.heard = h.heard.trim().to_string();
    if !h.heard.chars().any(char::is_alphanumeric) {
        h.heard.clear();
        // Không chép được lời nào mà vẫn nói là hiểu thì đó là đoán theo chuyện cũ.
        if h.sure == Sure::Yes {
            h.sure = Sure::No;
            h.ask.clear();
            h.press.clear();
        }
    }
    if h.request.trim().is_empty() {
        h.request = h.heard.clone();
    }
    if h.ask.trim().is_empty() {
        h.ask = "Mây nghe chưa rõ, bạn nói lại giúp Mây nhé?".into();
    }
    Ok(h)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn so_hai_ban_chep() {
        assert_eq!(alike("Mở danh sách phát Nhạc hay vl", "mở danh sách phát nhạc hay VL."), 1.0);
        assert!(alike("thế mở Telegram đi", "Mở Telegram đi.") > AGREE);
        assert!(alike("cái thứ hai", "Cái thứ hai ấy ạ.") > AGREE);
        // Những câu nghe sai thật lấy từ bộ thử.
        assert!(alike("khiến mở thẻ lịch vâm đi", "Thím mở tivi giùm đi.") < AGREE);
        assert!(alike("dùng ứng dụng Zoom", "cho ứng dụng dùng camera đi") < AGREE);
        assert_eq!((alike("chưa thấy", "-"), alike("", "")), (0.0, 0.0));
    }
}
