//! Nghe hiểu: chép lại lời người dùng và hiểu ý trong mạch câu chuyện, trước khi được phép chọn hành động.
//!
//! Trước đây AI vừa nghe vừa ra lệnh trong một lượt. Nó viết tên lệnh trước rồi mới tới lời nghe được, nên khi nghe
//! không rõ thì hay bỏ qua lời nói và lặp lại việc vừa làm. Tách riêng ra thì nó buộc phải nghe trước.

use crate::cancel::Cancel;
use crate::gemini::{ApiError, Client, inline};
use crate::vad;
use serde::Deserialize;
use serde_json::{Value, json};
use std::sync::Arc;

const RULES: &str = "You are the ears of Mây, a voice assistant that operates a Windows PC. \
Listen to the user's latest utterance (usually Vietnamese, often casual, short or mumbled) and work out what they want NOW. \
You do not act; another part of Mây acts on what you write.
- heard: exactly the words in the audio, nothing else. Names that are visible on screen are likely spelled the way they appear there. If there are no intelligible words, leave it empty. Never fill it with words from the conversation.
- link: how it relates to the conversation. new = a fresh request. not_done = the user says the last action did not work or they cannot see its result (\"chưa thấy\", \"đâu rồi\", \"có thấy gì đâu\"). correction = Mây did the wrong thing or misheard. follow_up = continues or refers back to the last request. answer = answers a question Mây just asked. chat = thanks, small talk, or a question that needs no action.
- request: one complete, standalone instruction in the user's language saying what Mây should do now, with every \"it\", \"that one\", \"again\" replaced by what it refers to. Keep the user's own meaning and add nothing. Never repeat the last action unless they ask for it. If they answer a question Mây asked, combine it with the original request. For chat, say what they mean.
- sure: yes = you clearly heard it and know what they want. no = words are missing or garbled, or something essential was not said and several choices are possible, for example \"open the playlist\" while several playlists are on screen. nothing = silence, noise, music, or people not talking to Mây.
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
    pub sure: Sure,
    pub ask: String,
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
            "responseSchema": {"type": "OBJECT", "required": ["heard", "link", "request", "sure"],
                // Thứ tự này là mấu chốt: phải chép lời trước, hiểu ý sau.
                "propertyOrdering": ["heard", "link", "request", "sure", "ask"],
                "properties": {
                    "heard": text("the exact words in the audio"),
                    "link": {"type": "STRING", "enum": ["new", "not_done", "correction", "follow_up", "answer", "chat"]},
                    "request": text("what Mây should do now, standalone"),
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
