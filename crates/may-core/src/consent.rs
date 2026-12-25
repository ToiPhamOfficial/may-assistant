//! Hiểu câu trả lời bằng giọng cho câu hỏi có/không. Chỉ dùng cho việc không nghiêm trọng.

use crate::cancel::Cancel;
use crate::gemini::{ApiError, Client, inline};
use crate::vad;
use serde_json::{Value, json};
use std::sync::Arc;

const RULES: &str = "The assistant asked the user a yes/no question before acting. The audio is the user's spoken reply. \
Decide whether the user clearly agrees. Call answer with yes only for clear consent such as \"ừ\", \"được\", \"gửi đi\", \"ok\", \"đồng ý\", \"yes\". \
Use no when they refuse, want to stop or want something changed. Use unclear for noise, other people talking, hesitation, \
or anything you are not sure about.";

/// `Some(true)` là đồng ý, `Some(false)` là từ chối, `None` là chưa rõ.
pub fn consent(client: &Arc<Client>, question: &str, pcm: &[i16], cancel: &Cancel) -> Result<Option<bool>, ApiError> {
    let body = json!({
        "contents": [{"role": "user", "parts": [
            inline("audio/wav", &vad::wav(&vad::louder(pcm), vad::RATE as u32)),
            {"text": format!("The question was: {question:?}")}
        ]}],
        "systemInstruction": {"parts": [{"text": RULES}]},
        "tools": [{"functionDeclarations": [{"name": "answer", "description": "Report the user's reply.",
            "parameters": {"type": "OBJECT", "properties": {
                "heard": {"type": "STRING", "description": "exact words the user said"},
                "reply": {"type": "STRING", "enum": ["yes", "no", "unclear"]}}, "required": ["heard", "reply"]}}]}],
        "toolConfig": {"functionCallingConfig": {"mode": "ANY"}},
        "generationConfig": {"temperature": 0, "maxOutputTokens": 200}
    });
    let mut out = None;
    client.stream(&body, cancel, true, |p: &Value| {
        let a = &p["functionCall"]["args"];
        if a.is_object() {
            crate::log::write(|| format!("trả lời bằng giọng: {a}"));
            out = match a["reply"].as_str() {
                Some("yes") => Some(true),
                Some("no") => Some(false),
                _ => None,
            };
            return false;
        }
        true
    })?;
    Ok(out)
}
