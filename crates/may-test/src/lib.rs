//! Máy chủ Gemini giả lập, chỉ dùng khi kiểm thử.

use serde_json::{Value, json};
use std::io::{Read, Write};
use std::net::TcpListener;
use std::sync::{Arc, Mutex};
use std::time::Duration;

/// Một câu trả lời đã soạn sẵn: mã HTTP, độ trễ, nội dung.
pub struct Canned(pub u16, pub u64, pub String);

/// Lượt trả lời gồm các lệnh gọi công cụ.
pub fn calls(list: &[(&str, Value)]) -> Canned {
    let lines: String = list
        .iter()
        .enumerate()
        .map(|(i, (n, a))| {
            let p = json!({"functionCall": {"name": n, "args": a, "id": format!("c{i}")}});
            format!("data: {}\n\n", json!({"candidates": [{"content": {"parts": [p]}}]}))
        })
        .collect();
    Canned(200, 0, lines)
}

/// Lượt trả lời bằng chữ, dùng cho bước nghe hiểu.
pub fn says(v: Value) -> Canned {
    let p = json!({"text": v.to_string()});
    Canned(200, 0, format!("data: {}\n\n", json!({"candidates": [{"content": {"parts": [p]}}]})))
}

pub struct Server {
    pub url: String,
    /// Mọi yêu cầu đã nhận: đường dẫn và nội dung.
    pub seen: Arc<Mutex<Vec<(String, Value)>>>,
}

/// `answer(đường dẫn, số thứ tự)` trả về câu trả lời.
pub fn serve(answer: impl Fn(&str, usize) -> Canned + Send + Sync + 'static) -> Server {
    serve_with(move |path, _, i| answer(path, i))
}

/// Như `serve` nhưng xem được cả nội dung yêu cầu.
pub fn serve_with(answer: impl Fn(&str, &Value, usize) -> Canned + Send + Sync + 'static) -> Server {
    let l = TcpListener::bind("127.0.0.1:0").unwrap();
    let url = format!("http://{}", l.local_addr().unwrap());
    let seen: Arc<Mutex<Vec<(String, Value)>>> = Default::default();
    let (s2, answer) = (seen.clone(), Arc::new(answer));
    std::thread::spawn(move || {
        for c in l.incoming() {
            let (mut c, seen, answer) = (c.unwrap(), s2.clone(), answer.clone());
            std::thread::spawn(move || {
                let mut buf = vec![];
                let mut tmp = [0; 65536];
                let (head, len) = loop {
                    let n = c.read(&mut tmp).unwrap_or(0);
                    if n == 0 {
                        return;
                    }
                    buf.extend(&tmp[..n]);
                    if let Some(p) = buf.windows(4).position(|w| w == b"\r\n\r\n") {
                        let h = String::from_utf8_lossy(&buf[..p]).to_string();
                        let len = h
                            .lines()
                            .find_map(|l| l.to_lowercase().strip_prefix("content-length:")?.trim().parse().ok())
                            .unwrap_or(0usize);
                        break (h, p + 4 + len);
                    }
                };
                while buf.len() < len {
                    let n = c.read(&mut tmp).unwrap();
                    buf.extend(&tmp[..n]);
                }
                let path = head.split(' ').nth(1).unwrap_or("").to_string();
                let body = buf[..len].windows(4).position(|w| w == b"\r\n\r\n").map(|p| &buf[p + 4..len]).unwrap();
                let body: Value = serde_json::from_slice(body).unwrap_or_default();
                let i = {
                    let mut s = seen.lock().unwrap();
                    s.push((path.clone(), body.clone()));
                    s.len() - 1
                };
                let Canned(code, ms, text) = answer(&path, &body, i);
                std::thread::sleep(Duration::from_millis(ms));
                let _ =
                    write!(c, "HTTP/1.1 {code} X\r\ncontent-length: {}\r\nconnection: close\r\n\r\n{text}", text.len());
            });
        }
    });
    Server { url, seen }
}
