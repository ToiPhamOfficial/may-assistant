//! Cầu nối giữa luồng giao diện và các luồng làm việc.

use may_core::cancel::{Cancel, Gate};
use may_core::engine::{Engine, Input, Report, Ui, UiEvent};
use may_core::gemini::{ApiError, Client};
use may_core::intent::{self, Local};
use may_core::policy::Question;
use may_core::vad::{Vad, VadEvent};
use may_win::audio::{Mic, Voice, VoiceCtl, local_speech};
use std::sync::atomic::{AtomicBool, AtomicU32, Ordering};
use std::sync::mpsc::{RecvTimeoutError, Sender, channel};
use std::sync::{Arc, Mutex};
use std::time::Duration;
use windows::Win32::Foundation::{HWND, LPARAM, WPARAM};
use windows::Win32::UI::WindowsAndMessaging::{PostMessageW, WM_APP};

pub const WAKE: u32 = WM_APP + 1;

pub enum Msg {
    Ui(u32, UiEvent),
    Ask(u32, Question, Sender<bool>),
    Done(u32, Report),
    KeyChecked(String, Result<(), ApiError>),
    Mic(Result<Mic, String>),
    Vad(VadEvent),
    Voice(Arc<VoiceCtl>),
    /// Câu trả lời bằng giọng cho câu hỏi của việc số này.
    Consent(u32, Option<bool>),
}

/// Gửi tin về luồng giao diện và đánh thức nó dậy.
#[derive(Clone)]
pub struct Post {
    pub tx: Sender<Msg>,
    pub hwnd: isize,
}

impl Post {
    pub fn send(&self, m: Msg) {
        if self.tx.send(m).is_ok() {
            let _ = unsafe { PostMessageW(Some(HWND(self.hwnd as *mut _)), WAKE, WPARAM(0), LPARAM(0)) };
        }
    }
}

pub struct Bridge {
    pub post: Post,
    pub id: u32,
}

impl Ui for Bridge {
    fn emit(&self, e: UiEvent) {
        self.post.send(Msg::Ui(self.id, e));
    }
    fn confirm(&self, q: &Question, cancel: &Cancel) -> bool {
        let (tx, rx) = channel();
        self.post.send(Msg::Ask(self.id, q.clone(), tx));
        loop {
            match rx.recv_timeout(Duration::from_millis(40)) {
                Ok(yes) => return yes && !cancel.is(),
                Err(RecvTimeoutError::Timeout) if !cancel.is() => {}
                Err(_) => return false,
            }
        }
    }
}

fn thread(name: &str, f: impl FnOnce() + Send + 'static) {
    let _ = std::thread::Builder::new().name(name.into()).stack_size(1024 * 1024).spawn(f);
}

pub fn start(eng: Engine, id: u32, input: Input, cancel: Cancel, gate: Gate, post: Post) {
    thread("viec", move || {
        may_win::com();
        let local = match &input {
            Input::Text(t) => intent::parse(t).filter(|l| *l != Local::Stop),
            _ => None,
        };
        // Phải đợi giao diện trả tiêu điểm cho ứng dụng của người dùng rồi mới được động tay.
        if local.is_some() && !gate.wait(&cancel) {
            return;
        }
        let asked = if let Input::Text(t) = &input { t.clone() } else { String::new() };
        let rep = local.and_then(|l| eng.run_local(&l, &asked)).unwrap_or_else(|| eng.run(input, &cancel, &gate));
        may_core::log::write(|| format!("việc {id}: {rep:?}"));
        post.send(Msg::Done(id, rep));
    });
}

pub fn check_key(client: Client, key: String, post: Post) {
    thread("khoa", move || {
        let r = client.check();
        post.send(Msg::KeyChecked(key, r));
    });
}

/// Mở sẵn kết nối mạng, danh sách ứng dụng và UI Automation để lệnh đầu tiên không bị chậm.
pub fn warm(client: Option<Arc<Client>>, desk: Arc<may_win::desk::WinDesk>, all: bool) {
    thread("khoi-dong", move || {
        if let Some(c) = client {
            let _ = c.check();
        }
        if all {
            desk.uia.warm();
            desk.apps.list();
        }
    });
}

/// Hỏi trước cửa sổ đang mở có những nút gì, trong lúc người dùng còn đang nói hoặc gõ.
pub fn peek(desk: Arc<may_win::desk::WinDesk>) {
    thread("hoi-truoc", move || desk.peek());
}

/// Số đo micro để giao diện đọc trực tiếp, khỏi gửi tin mỗi 10 ms.
#[derive(Default)]
pub struct Ear {
    pub level: AtomicU32,
    /// Mây đang nói qua loa. Micro đọc độ to thật từ đây để khỏi nghe tiếng chính mình.
    pub voice: Mutex<Option<Arc<VoiceCtl>>>,
    /// Giữ lại giữa các lần mở micro để nhớ máy này vọng cỡ nào.
    vad: Mutex<Vad>,
    /// Đang bận việc khác, bỏ qua mọi tiếng động.
    pub deaf: AtomicBool,
}

pub fn open_mic(ear: Arc<Ear>, post: Post) {
    thread("mo-micro", move || {
        let p = post.clone();
        let mut was_deaf = true;
        let r = Mic::open(move |pcm| {
            let mut vad = ear.vad.lock().unwrap();
            let deaf = ear.deaf.load(Ordering::Relaxed);
            if deaf != was_deaf {
                vad.reset();
                was_deaf = deaf;
            }
            if deaf {
                ear.level.store(0, Ordering::Relaxed);
                return;
            }
            vad.playing = ear.voice.lock().unwrap().as_ref().map_or(0.0, |v| v.rms() * 32768.0);
            vad.push(pcm, |e| p.send(Msg::Vad(e)));
            ear.level.store(vad.level.to_bits(), Ordering::Relaxed);
        });
        post.send(Msg::Mic(r));
    });
}

/// Đọc câu trả lời: giọng Gemini trước, hết lượt thì dùng giọng của Windows.
pub fn say(
    client: Option<Arc<Client>>,
    text: String,
    voice: String,
    cancel: Cancel,
    rest: Arc<Mutex<Option<std::time::Instant>>>,
    post: Post,
) {
    thread("noi", move || {
        let resting = rest.lock().unwrap().is_some_and(|t| t.elapsed() < Duration::from_secs(120));
        if let Some(c) = client.filter(|_| !resting) {
            let v = Voice::start(24_000);
            post.send(Msg::Voice(v.ctl.clone()));
            let mut any = false;
            let r = c.speak(&text, &voice, &cancel, |pcm| {
                any = true;
                let _ = v.tx.send(pcm.to_vec());
            });
            if any || cancel.is() {
                return;
            }
            if let Err(e) = r {
                may_core::log::write(|| format!("giọng Gemini: {e}"));
                *rest.lock().unwrap() = Some(std::time::Instant::now());
            }
        }
        if let Some((rate, pcm)) = local_speech(&text)
            && !cancel.is()
        {
            let v = Voice::start(rate);
            post.send(Msg::Voice(v.ctl.clone()));
            let _ = v.tx.send(pcm);
        }
    });
}

pub fn consent(client: Arc<Client>, id: u32, question: String, pcm: Vec<i16>, cancel: Cancel, post: Post) {
    thread("dong-y", move || {
        let r = may_core::consent::consent(&client, &question, &pcm, &cancel);
        post.send(Msg::Consent(id, r.ok().flatten()));
    });
}
