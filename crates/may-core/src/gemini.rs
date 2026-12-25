//! Gọi Gemini qua HTTP, nhận trả lời dạng luồng.

use crate::cancel::Cancel;
use base64::{Engine as _, engine::general_purpose::STANDARD as B64};
use serde_json::{Value, json};
use std::collections::{HashMap, VecDeque};
use std::io::{BufRead, BufReader, Read};
use std::sync::mpsc::{RecvTimeoutError, Sender, channel};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};
use ureq::tls::{RootCerts, TlsConfig, TlsProvider};

pub const HOST: &str = "https://generativelanguage.googleapis.com";

/// Thứ tự ưu tiên. Mỗi model có hạn mức miễn phí riêng.
pub const DEFAULT_MODELS: &[&str] = &["gemini-3.5-flash-lite", "gemini-3.1-flash-lite", "gemini-3-flash-preview"];
pub const TTS_MODELS: &[&str] = &["gemini-3.8-flash-lite-tts", "gemini-3.8-flash-tts", "gemini-3.1-flash-tts-preview"];

/// Quá thời gian này chưa có chữ nào thì gọi thêm model kế tiếp chạy song song.
const HEDGE: Duration = Duration::from_millis(1000);
/// Nghe tiếng Việt nói nhỏ hoặc ồn chắc nhất trong các model đủ nhanh.
const LISTENER: &str = "gemini-3.1-flash-lite";
/// Chỉ những model này đủ nhanh và đủ giỏi để thay nhau đứng đầu.
const FRONT: usize = 2;

#[derive(Clone, Debug, PartialEq, Eq)]
pub enum ApiError {
    /// Khóa sai hoặc hết hiệu lực.
    Auth,
    /// Hết lượt miễn phí, kèm thời gian nên đợi.
    Quota(Duration),
    /// Máy chủ quá tải.
    Busy,
    Network(String),
    Bad(String),
    Cancelled,
}

impl std::fmt::Display for ApiError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            ApiError::Auth => write!(f, "Khóa Gemini không dùng được. Bạn kiểm tra lại trong Cài đặt nhé."),
            ApiError::Quota(d) if d.as_secs() < 90 => {
                write!(f, "Hết lượt miễn phí trong phút này. Bạn thử lại sau {} giây nhé.", d.as_secs().max(1))
            }
            ApiError::Quota(_) => write!(f, "Hôm nay đã hết lượt miễn phí của Gemini. Mai Mây lại giúp bạn nhé."),
            ApiError::Busy => write!(f, "Máy chủ Gemini đang quá tải. Bạn thử lại sau ít giây nhé."),
            ApiError::Network(_) => write!(f, "Mây không kết nối được mạng. Bạn kiểm tra Internet nhé."),
            ApiError::Bad(m) => write!(f, "Gemini báo lỗi: {}", crate::action::shorten(m, 120)),
            ApiError::Cancelled => write!(f, "Đã dừng."),
        }
    }
}

pub struct Client {
    agent: ureq::Agent,
    base: String,
    key: String,
    /// Đặt khóa ở địa chỉ thay vì ở header. Chỉ dùng khi proxy ghi đè header.
    key_in_query: bool,
    pub models: Vec<String>,
    /// Mức suy nghĩ thay cho mặc định, dùng khi đo đạc.
    pub thinking: Option<String>,
    /// Trung bình trượt của thời gian chờ chữ đầu tiên, tính bằng mili giây.
    speed: Mutex<HashMap<String, f32>>,
    resting: Mutex<HashMap<String, Instant>>,
    /// Các lượt gọi trong phút vừa rồi.
    recent: Mutex<VecDeque<Instant>>,
}

pub struct Reply {
    pub parts: Vec<Value>,
    pub model: String,
    pub first: Duration,
}

enum Ev {
    Part(Value),
    End,
    Fail(ApiError),
}

impl Client {
    pub fn new(key: &str, base: Option<&str>, key_in_query: bool) -> Client {
        let tls = TlsConfig::builder().provider(TlsProvider::NativeTls).root_certs(RootCerts::PlatformVerifier).build();
        let base = base.unwrap_or(HOST).trim_end_matches('/').to_string();
        // Máy chủ thử nghiệm trên chính máy này thì không đi qua proxy.
        let proxy = if base.starts_with("http://127.") { None } else { ureq::Proxy::try_from_env() };
        let agent = ureq::Agent::config_builder()
            .proxy(proxy)
            .tls_config(tls)
            .http_status_as_error(false)
            .user_agent("may-assistant")
            .max_idle_connections(4)
            .max_idle_age(Duration::from_secs(120))
            .timeout_connect(Some(Duration::from_secs(8)))
            .timeout_recv_response(Some(Duration::from_secs(30)))
            .timeout_global(Some(Duration::from_secs(60)))
            .build()
            .new_agent();
        Client {
            agent,
            base,
            key: key.trim().to_string(),
            key_in_query,
            models: DEFAULT_MODELS.iter().map(|s| s.to_string()).collect(),
            thinking: None,
            speed: Default::default(),
            resting: Default::default(),
            recent: Default::default(),
        }
    }

    fn url(&self, path: &str) -> String {
        let mut u = format!("{}/v1beta/{path}", self.base);
        if self.key_in_query {
            u += if u.contains('?') { "&key=" } else { "?key=" };
            u += &self.key;
        }
        u
    }

    /// Kiểm tra khóa. Cũng dùng để mở sẵn kết nối cho lần gọi sau nhanh hơn.
    pub fn check(&self) -> Result<(), ApiError> {
        let mut r = self.agent.get(self.url("models?pageSize=1"));
        if !self.key_in_query {
            r = r.header("x-goog-api-key", &self.key);
        }
        let mut res = r.call().map_err(net)?;
        let code = res.status().as_u16();
        let body = res.body_mut().read_to_string().unwrap_or_default();
        if code == 200 {
            return Ok(());
        }
        crate::log::write(|| {
            let v: Value = serde_json::from_str(&body).unwrap_or_default();
            format!("Google trả lời {code}: {}", v["error"]["message"].as_str().unwrap_or("(không có lời giải thích)"))
        });
        Err(classify(code, &body))
    }

    fn post(&self, model: &str, body: &Value) -> Result<impl Read + use<>, ApiError> {
        let mut r = self
            .agent
            .post(self.url(&format!("models/{model}:streamGenerateContent?alt=sse")))
            .header("content-type", "application/json");
        if !self.key_in_query {
            r = r.header("x-goog-api-key", &self.key);
        }
        let mut res = r.send(body.to_string()).map_err(net)?;
        let code = res.status().as_u16();
        if code != 200 {
            let b = res.body_mut().read_to_string().unwrap_or_default();
            return Err(classify(code, &b));
        }
        Ok(res.into_body().into_reader())
    }

    fn rest(&self, model: &str, e: &ApiError) {
        let d = match e {
            ApiError::Quota(d) => *d,
            ApiError::Busy => Duration::from_secs(3),
            ApiError::Bad(m) if m.contains("no longer available") || m.contains("not found") => {
                Duration::from_secs(3600)
            }
            _ => return,
        };
        self.resting.lock().unwrap().insert(model.to_string(), Instant::now() + d);
    }

    /// Các model đang dùng được, theo thứ tự ưu tiên. Nếu tất cả đang nghỉ thì trả về rỗng.
    fn awake(&self, models: &[String]) -> Vec<String> {
        let r = self.resting.lock().unwrap();
        let now = Instant::now();
        models.iter().filter(|m| r.get(*m).is_none_or(|t| *t <= now)).cloned().collect()
    }

    /// Ghi lại tốc độ sau một cuộc đua. `took` là thời gian mỗi model đã chạy cho tới lúc bên thắng trả lời.
    fn clock(&self, running: &[String], took: &[Duration], winner: usize) {
        let mut s = self.speed.lock().unwrap();
        for (i, (m, d)) in running.iter().zip(took).enumerate() {
            let ms = d.as_millis() as f32;
            // Bên thua chỉ biết là chậm hơn chừng này. Nó mới được gọi thì con số ấy chẳng nói lên điều gì.
            if i == winner || *d >= took[winner] && s.get(m).is_none_or(|v| ms > *v) {
                s.entry(m.clone()).and_modify(|v| *v += (ms - *v) * 0.4).or_insert(ms);
            }
        }
    }

    /// Hôm nay model nào nhanh hơn hẳn thì cho đứng trước. Chênh ít thì giữ thứ tự ưu tiên.
    fn fastest_first(&self, mut models: Vec<String>) -> Vec<String> {
        let s = self.speed.lock().unwrap();
        let front = |m: &String| self.models.iter().take(FRONT).any(|f| f == m);
        if let [a, b, ..] = &models[..]
            && front(a)
            && front(b)
            && let (Some(x), Some(y)) = (s.get(a), s.get(b))
            && *y < x * 0.8
        {
            models.swap(0, 1);
        }
        models
    }

    fn shortest_rest(&self, models: &[String]) -> Duration {
        let r = self.resting.lock().unwrap();
        let now = Instant::now();
        models.iter().filter_map(|m| r.get(m)).map(|t| t.saturating_duration_since(now)).min().unwrap_or_default()
    }

    /// Gọi AI. `on_part` nhận từng mảnh ngay khi về tới, trả về `false` để dừng nhận.
    /// Model chính chậm hoặc lỗi thì gọi model kế tiếp; bên nào có kết quả trước thì dùng bên đó.
    /// `race`: cho hai model đầu chạy đua ngay từ đầu, đổi một lượt gọi lấy vài trăm mili giây.
    pub fn stream(
        self: &Arc<Self>,
        body: &Value,
        cancel: &Cancel,
        race: bool,
        on_part: impl FnMut(&Value) -> bool,
    ) -> Result<Reply, ApiError> {
        self.stream_from(self.fastest_first(self.awake(&self.models)), body, cancel, race, true, on_part)
    }

    /// Như `stream` nhưng ưu tiên model nghe giỏi nhất thay vì model nhanh nhất.
    pub fn listen(
        self: &Arc<Self>,
        body: &Value,
        cancel: &Cancel,
        on_part: impl FnMut(&Value) -> bool,
    ) -> Result<Reply, ApiError> {
        let mut models = self.awake(&self.models);
        models.sort_by_key(|m| m != LISTENER);
        self.stream_from(models, body, cancel, false, true, on_part)
    }

    /// Như `listen` nhưng cố tình dùng model khác, để có hai lần nghe độc lập mà so với nhau.
    pub fn listen_twice(
        self: &Arc<Self>,
        body: &Value,
        cancel: &Cancel,
        on_part: impl FnMut(&Value) -> bool,
    ) -> Result<Reply, ApiError> {
        let other = self.awake(&self.models).into_iter().find(|m| m != LISTENER);
        self.stream_from(other.into_iter().collect(), body, cancel, false, false, on_part)
    }

    /// Sắp chạm hạn mức miễn phí mỗi phút: bỏ những lượt gọi thêm cho nhanh hay cho chắc, để dành cho việc chính.
    pub fn thrifty(&self) -> bool {
        // Một model chính đang nghỉ vì hết lượt thì model kia phải gánh thay. Không tính model dự phòng: nó chỉ có
        // 20 lượt mỗi ngày, tính cả nó thì hết 20 lượt là mất tai thứ hai tới tận hôm sau.
        let front = &self.models[..self.models.len().min(FRONT)];
        if self.awake(front).len() < front.len() {
            return true;
        }
        let mut r = self.recent.lock().unwrap();
        while r.front().is_some_and(|t| t.elapsed() > Duration::from_secs(60)) {
            r.pop_front();
        }
        r.len() >= 14
    }

    fn stream_from(
        self: &Arc<Self>,
        models: Vec<String>,
        body: &Value,
        cancel: &Cancel,
        race: bool,
        // Kẹt thì gọi lại một lượt mới.
        insist: bool,
        mut on_part: impl FnMut(&Value) -> bool,
    ) -> Result<Reply, ApiError> {
        let start = Instant::now();
        let mut queue = models.into_iter();
        let mut begun: Vec<Instant> = vec![];
        let (tx, rx) = channel::<(usize, Ev)>();
        let abandon = Cancel::default();
        let mut running: Vec<String> = vec![];
        let mut alive = 0;
        let mut winner: Option<usize> = None;
        let mut last_err: Option<ApiError> = None;
        let mut parts = vec![];
        let mut first = Duration::ZERO;
        let mut hedge_at = Instant::now();
        let mut retries = 0;
        let mut again = !insist;
        let out = loop {
            if cancel.is() {
                break Err(ApiError::Cancelled);
            }
            if winner.is_none() && Instant::now() >= hedge_at && alive < 4 {
                // Quá tải thường chỉ kéo dài vài trăm mili giây, thử lại model chính trước khi chịu thua.
                let next = queue.next().or_else(|| {
                    // Mọi lượt đều kẹt: gọi lại một lượt mới, vì thường chỉ kẹt đúng lượt đó chứ không phải cả máy chủ.
                    if alive > 0 && !again && begun.last().is_some_and(|t| t.elapsed() >= HEDGE) {
                        again = true;
                        return self.awake(&running).into_iter().next();
                    }
                    if alive > 0 || last_err != Some(ApiError::Busy) || retries >= 3 {
                        return None;
                    }
                    let m = self.models.first()?.clone();
                    retries += 1;
                    cancel.sleep(Duration::from_millis(400 * retries));
                    Some(m)
                });
                if let Some(m) = next {
                    self.launch(running.len(), &m, body, &tx, &abandon);
                    running.push(m);
                    begun.push(Instant::now());
                    alive += 1;
                    hedge_at = Instant::now() + if race && running.len() < FRONT { Duration::ZERO } else { HEDGE };
                } else if alive == 0 {
                    break Err(last_err.unwrap_or_else(|| ApiError::Quota(self.shortest_rest(&self.models))));
                }
            }
            match rx.recv_timeout(Duration::from_millis(20)) {
                Ok((i, _)) if winner.is_some_and(|w| w != i) => {}
                Ok((i, Ev::Part(p))) => {
                    if winner.is_none() {
                        winner = Some(i);
                        first = start.elapsed();
                        self.clock(&running, &begun.iter().map(|t| t.elapsed()).collect::<Vec<_>>(), i);
                    }
                    let go = on_part(&p);
                    parts.push(p);
                    if !go {
                        break Ok(i);
                    }
                }
                Ok((i, Ev::End)) => {
                    if winner == Some(i) {
                        break Ok(i);
                    }
                    // Kết thúc mà không có nội dung: thử model khác.
                    alive -= 1;
                    last_err = Some(ApiError::Bad("câu trả lời trống".into()));
                    hedge_at = Instant::now();
                }
                Ok((i, Ev::Fail(e))) => {
                    self.rest(&running[i], &e);
                    if winner == Some(i) {
                        // Đứt giữa chừng: giữ phần đã nhận, vòng lặp ngoài sẽ nhìn lại màn hình.
                        break Ok(i);
                    }
                    alive -= 1;
                    if e == ApiError::Auth {
                        break Err(e);
                    }
                    let keep = matches!((&last_err, &e), (Some(ApiError::Quota(_)), ApiError::Busy));
                    if !keep {
                        last_err = Some(e);
                    }
                    hedge_at = Instant::now();
                }
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => break Err(last_err.unwrap_or(ApiError::Busy)),
            }
        };
        abandon.cancel();
        crate::log::write(|| {
            let how = match &out {
                Ok(i) => format!("{} trả lời sau {} ms", running[*i], first.as_millis()),
                Err(e) => format!("không trả lời: {e}"),
            };
            format!("AI: {how}, xong sau {} ms, đã gọi {running:?}", start.elapsed().as_millis())
        });
        out.map(|i| Reply { parts, model: running[i].clone(), first })
    }

    fn launch(self: &Arc<Self>, id: usize, model: &str, body: &Value, tx: &Sender<(usize, Ev)>, abandon: &Cancel) {
        self.recent.lock().unwrap().push_back(Instant::now());
        let (me, tx, abandon, model) = (self.clone(), tx.clone(), abandon.clone(), model.to_string());
        let mut body = body.clone();
        set_thinking(&mut body, &model);
        if let Some(t) = &self.thinking {
            body["generationConfig"]["thinkingConfig"] = json!({"thinkingLevel": t});
        }
        std::thread::Builder::new()
            .name("gemini".into())
            .stack_size(256 * 1024)
            .spawn(move || {
                let mut res = me.post(&model, &body);
                if matches!(&res, Err(ApiError::Bad(m)) if m.to_lowercase().contains("thinking")) {
                    // Mỗi đời model nhận kiểu cấu hình suy nghĩ khác nhau; bỏ đi là chắc chắn chạy.
                    if let Some(g) = body["generationConfig"].as_object_mut() {
                        g.remove("thinkingConfig");
                    }
                    res = me.post(&model, &body);
                }
                let ev = match res {
                    Err(e) => Ev::Fail(e),
                    Ok(r) => {
                        let mut ok = Ev::End;
                        let r = read_sse(r, |v| {
                            for p in take_parts(v) {
                                let _ = tx.send((id, Ev::Part(p)));
                            }
                            !abandon.is()
                        });
                        if let Err(e) = r {
                            ok = Ev::Fail(ApiError::Network(e.to_string()));
                        }
                        ok
                    }
                };
                let _ = tx.send((id, ev));
            })
            .expect("tạo luồng");
    }

    /// Đọc thành tiếng, trả về từng đoạn PCM 24 kHz.
    pub fn speak(
        &self,
        text: &str,
        voice: &str,
        cancel: &Cancel,
        mut on_pcm: impl FnMut(&[i16]),
    ) -> Result<(), ApiError> {
        let models: Vec<String> = TTS_MODELS.iter().map(|s| s.to_string()).collect();
        let body = json!({
            "contents": [{"role": "user", "parts": [{"text": text}]}],
            "generationConfig": {"responseModalities": ["AUDIO"],
                "speechConfig": {"voiceConfig": {"prebuiltVoiceConfig": {"voiceName": voice}}}}
        });
        let mut err = ApiError::Quota(self.shortest_rest(&models));
        for m in self.awake(&models) {
            match self.post(&m, &body) {
                Err(e) => {
                    self.rest(&m, &e);
                    err = e;
                }
                Ok(r) => {
                    let mut half: Option<u8> = None;
                    let mut any = false;
                    let _ = read_sse(r, |v| {
                        for p in take_parts(v) {
                            let Some(d) = p["inlineData"]["data"].as_str() else { continue };
                            let mut raw: Vec<u8> = half.take().into_iter().collect();
                            raw.extend(B64.decode(d).unwrap_or_default());
                            if raw.len() % 2 == 1 {
                                half = raw.pop();
                            }
                            let pcm: Vec<i16> = raw.as_chunks().0.iter().map(|b| i16::from_le_bytes(*b)).collect();
                            any |= !pcm.is_empty();
                            if !cancel.is() {
                                on_pcm(&pcm);
                            }
                        }
                        !cancel.is()
                    });
                    if any || cancel.is() {
                        return Ok(());
                    }
                }
            }
            if cancel.is() {
                return Err(ApiError::Cancelled);
            }
        }
        Err(err)
    }
}

pub fn inline(mime: &str, data: &[u8]) -> Value {
    json!({"inlineData": {"mimeType": mime, "data": B64.encode(data)}})
}

/// Việc bấm nút cần nhanh hơn cần nghĩ, nên đặt mức suy nghĩ thấp nhất mà model cho phép.
fn set_thinking(body: &mut Value, model: &str) {
    let cfg = if model.contains("2.5") {
        json!({"thinkingBudget": 0})
    } else if model.contains("flash-lite") || model.contains("gemini-3-flash") {
        json!({"thinkingLevel": "minimal"})
    } else {
        json!({"thinkingLevel": "low"})
    };
    body["generationConfig"]["thinkingConfig"] = cfg;
}

fn take_parts(mut v: Value) -> Vec<Value> {
    match v.pointer_mut("/candidates/0/content/parts").map(Value::take) {
        Some(Value::Array(a)) => a,
        _ => vec![],
    }
}

fn read_sse(r: impl Read, mut on: impl FnMut(Value) -> bool) -> std::io::Result<()> {
    let mut r = BufReader::with_capacity(16 * 1024, r);
    let mut line = Vec::new();
    loop {
        line.clear();
        if r.read_until(b'\n', &mut line)? == 0 {
            return Ok(());
        }
        if let Some(d) = line.strip_prefix(b"data:")
            && let Ok(v) = serde_json::from_slice::<Value>(d)
            && !on(v)
        {
            return Ok(());
        }
    }
}

fn net(e: ureq::Error) -> ApiError {
    ApiError::Network(e.to_string())
}

fn classify(code: u16, body: &str) -> ApiError {
    let v: Value = serde_json::from_str(body).unwrap_or_default();
    let err = if v.is_array() { &v[0]["error"] } else { &v["error"] };
    let msg = err["message"].as_str().unwrap_or("").to_string();
    match code {
        401 | 403 => ApiError::Auth,
        400 if body.contains("API_KEY_INVALID") => ApiError::Auth,
        429 => {
            // Hết lượt theo ngày thì đợi vài giây cũng vô ích, dù máy chủ vẫn gợi ý thử lại sớm.
            if body.contains("PerDay") || msg.contains("per day") {
                return ApiError::Quota(Duration::from_secs(3600));
            }
            let s = err["details"]
                .as_array()
                .and_then(|d| d.iter().find_map(|x| x["retryDelay"].as_str()))
                .and_then(|s| s.trim_end_matches('s').parse::<f64>().ok())
                .or_else(|| {
                    msg.split("retry in ").nth(1)?.split(|c: char| !c.is_ascii_digit() && c != '.').next()?.parse().ok()
                })
                .unwrap_or(30.0);
            ApiError::Quota(Duration::from_secs_f64(s.clamp(1.0, 3600.0)))
        }
        500..=599 => ApiError::Busy,
        _ => ApiError::Bad(if msg.is_empty() { format!("HTTP {code}") } else { msg }),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn chi_tiet_kiem_khi_model_chinh_het_luot() {
        let c = Client::new("k", None, false);
        assert!(!c.thrifty());
        let day = ApiError::Quota(Duration::from_secs(3600));
        c.rest(&c.models[2], &day);
        assert!(!c.thrifty(), "model dự phòng hết 20 lượt mỗi ngày thì vẫn phải giữ tai thứ hai");
        c.rest(&c.models[1], &day);
        assert!(c.thrifty());
    }

    #[test]
    fn xep_hang_theo_toc_do() {
        let c = Client::new("k", None, false);
        let two: Vec<String> = c.models[..2].to_vec();
        let ms = |v: [u64; 2]| v.map(Duration::from_millis);
        // Model dự phòng vừa được gọi 50 ms thì model chính trả lời: chưa chứng tỏ được là nó nhanh.
        c.clock(&two, &ms([1050, 50]), 0);
        assert_eq!(c.fastest_first(two.clone()), two);
        // Model chính im 1,5 giây, model dự phòng trả lời sau nửa giây: đổi chỗ.
        c.clock(&two, &ms([1500, 500]), 1);
        assert_eq!(c.fastest_first(two.clone())[0], two[1]);
        // Model chính nhanh trở lại thì lại đứng đầu.
        (0..4).for_each(|_| c.clock(&two, &ms([400, 400]), 0));
        assert_eq!(c.fastest_first(two.clone()), two);
    }

    #[test]
    fn phan_loai_loi() {
        let q =
            r#"{"error":{"code":429,"message":"Quota exceeded... limit: 15, per minute. Please retry in 20.6869s."}}"#;
        assert_eq!(classify(429, q), ApiError::Quota(Duration::from_secs_f64(20.6869)));
        let d = r#"{"error":{"message":"x","details":[{"violations":[{"quotaId":"GenerateRequestsPerDayPerProjectPerModel-FreeTier"}]},{"retryDelay":"5s"}]}}"#;
        assert_eq!(classify(429, d), ApiError::Quota(Duration::from_secs(3600)));
        assert_eq!(classify(401, "{}"), ApiError::Auth);
        assert_eq!(classify(503, ""), ApiError::Busy);
        assert_eq!(classify(400, r#"[{"error":{"message":"hỏng"}}]"#), ApiError::Bad("hỏng".into()));
    }

    #[test]
    fn doc_luong_sse() {
        let s = "data: {\"candidates\":[{\"content\":{\"parts\":[{\"text\":\"a\"}]}}]}\r\n\r\n: ping\ndata: {\"usageMetadata\":{}}\n";
        let mut n = vec![];
        read_sse(s.as_bytes(), |v| {
            n.extend(take_parts(v));
            true
        })
        .unwrap();
        assert_eq!(n, [json!({"text": "a"})]);
    }
}
