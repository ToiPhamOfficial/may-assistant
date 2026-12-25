//! Chạy động cơ thật với máy chủ Gemini giả lập và màn hình giả lập.

use may_core::action::Button;
use may_core::cancel::{Cancel, Gate};
use may_core::config::Pace;
use may_core::engine::*;
use may_core::gemini::{ApiError, Client};
use may_core::geom::{Rect, Thumb};
use may_core::intent;
use may_core::policy::{AskLevel, Element, Question, Role};
use may_test::{Canned, Server, calls, says, serve, serve_with};
use serde_json::{Value, json};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex};
use std::time::{Duration, Instant};

#[derive(Default)]
struct Fake {
    ops: Mutex<Vec<Op>>,
    element: Mutex<Option<Element>>,
    window: Mutex<String>,
    /// Đổi hình màn hình sau mỗi lần chụp.
    covered: Mutex<bool>,
    idle: Mutex<Option<Duration>>,
    broken: Mutex<bool>,
    /// Bấm gì màn hình cũng không đổi.
    frozen: bool,
}

impl Desktop for Fake {
    fn shot(&self) -> Result<Shot, String> {
        Ok(Shot {
            jpeg: vec![1, 2, 3],
            area: Rect::new(0, 0, 2000, 1000),
            thumb: if *self.covered.lock().unwrap() {
                Thumb { w: 320, h: 180, px: vec![200; 320 * 180] }
            } else {
                self.thumb()?
            },
            window: self.window.lock().unwrap().clone(),
            process: "x.exe".into(),
            controls: self.element.lock().unwrap().iter().cloned().collect(),
            scroll: None,
        })
    }
    fn thumb(&self) -> Result<Thumb, String> {
        let v = if *self.covered.lock().unwrap() { 10 } else { 200 };
        let mut px = vec![v; 320 * 180];
        // Mỗi thao tác làm đổi một góc nhỏ của màn hình.
        let n = if self.frozen { 0 } else { self.ops.lock().unwrap().len() };
        px[..n * 5].fill(0);
        Ok(Thumb { w: 320, h: 180, px })
    }
    fn element_at(&self, _: i32, _: i32) -> Option<Element> {
        self.element.lock().unwrap().clone()
    }
    fn focused(&self) -> Option<Element> {
        self.element.lock().unwrap().clone()
    }
    fn foreground(&self) -> (String, String) {
        (self.window.lock().unwrap().clone(), "x.exe".into())
    }
    fn perform(&self, op: &Op) -> Result<(), String> {
        self.ops.lock().unwrap().push(op.clone());
        if *self.broken.lock().unwrap() { Err("hỏng".into()) } else { Ok(()) }
    }
    fn installed(&self, n: &str) -> bool {
        n.to_lowercase() == "notepad"
    }
    fn user_idle(&self) -> Duration {
        self.idle.lock().unwrap().unwrap_or(Duration::from_secs(99))
    }
    fn now(&self) -> String {
        "07:00".into()
    }
}

#[derive(Default)]
struct Log {
    events: Mutex<Vec<UiEvent>>,
    asked: Mutex<Vec<String>>,
    yes: bool,
}

impl Ui for Log {
    fn emit(&self, e: UiEvent) {
        self.events.lock().unwrap().push(e);
    }
    fn confirm(&self, q: &Question, _: &Cancel) -> bool {
        self.asked.lock().unwrap().push(q.text.clone());
        self.yes
    }
}

struct Rig {
    eng: Engine,
    desk: Arc<Fake>,
    ui: Arc<Log>,
}

fn rig(s: &Server, yes: bool) -> Rig {
    rig_with(s, yes, Fake::default())
}

fn rig_with(s: &Server, yes: bool, desk: Fake) -> Rig {
    let desk = Arc::new(desk);
    let ui = Arc::new(Log { yes, ..Default::default() });
    let eng = Engine {
        client: Arc::new(Client::new("k", Some(&s.url), false)),
        desk: desk.clone(),
        ui: ui.clone(),
        ask: AskLevel::Risky,
        pace: Pace::Fast,
        notes: String::new(),
        memory: Default::default(),
    };
    Rig { eng, desk, ui }
}

impl Rig {
    fn text(&self, t: &str) -> Report {
        self.eng.run(Input::Text(t.into()), &Cancel::default(), &Gate::opened())
    }
    fn ops(&self) -> Vec<Op> {
        self.desk.ops.lock().unwrap().clone()
    }
}

#[test]
fn lam_nhieu_viec_trong_mot_luot() {
    let s = serve(|_, _| {
        calls(&[
            ("open_app", json!({"name": "notepad"})),
            ("type_text", json!({"text": "xin chào"})),
            ("done", json!({"message": "Xong rồi nè."})),
        ])
    });
    let r = rig(&s, true);
    let rep = r.text("mở notepad gõ xin chào");
    assert!(rep.ok && rep.steps == 1 && rep.actions == 2, "{rep:?}");
    assert_eq!(r.ops(), [Op::OpenApp("notepad".into()), Op::Type { text: "xin chào".into(), clear: false }]);
    let ev = r.ui.events.lock().unwrap();
    assert_eq!(ev.last(), Some(&UiEvent::Said { text: "Xong rồi nè.".into(), ok: true }));
}

#[test]
fn nhin_lai_sau_moi_luot_va_chi_gui_anh_moi() {
    let s = serve(|_, i| match i {
        0 => calls(&[("click", json!({"x": 500, "y": 500, "target": "ô"}))]),
        _ => calls(&[("done", json!({"message": "xong"}))]),
    });
    let r = rig_with(&s, true, Fake { frozen: true, ..Default::default() });
    assert_eq!(r.text("bấm ô").steps, 2);
    assert_eq!(r.ops(), [Op::Click { x: 1000, y: 500, button: Button::Left, count: 1 }]);
    let seen = s.seen.lock().unwrap();
    let body = seen[1].1.to_string();
    assert_eq!(body.matches("image/jpeg").count(), 1);
    assert_eq!(seen[1].1["contents"][2]["parts"][0]["functionResponse"]["id"], "c0");
    assert!(body.contains("did NOT change"));
}

#[test]
fn canh_giua_nut_va_hoi_truoc_khi_gui() {
    let s = serve(|_, i| match i {
        0 => calls(&[
            ("click", json!({"x": 500, "y": 500, "target": "nút đóng"})),
            ("type_text", json!({"text": "tiếp"})),
        ]),
        _ => calls(&[("done", json!({"message": "thôi"}))]),
    });
    let send =
        Element { name: "Gửi".into(), role: Role::Button, rect: Rect::new(990, 480, 60, 30), ..Default::default() };
    let no = rig(&s, false);
    *no.desk.element.lock().unwrap() = Some(send.clone());
    assert!(no.text("x").ok);
    assert!(no.ops().is_empty(), "từ chối thì không được làm gì, kể cả lệnh đi sau");
    assert!(no.ui.asked.lock().unwrap()[0].contains("Gửi"));

    s.seen.lock().unwrap().clear();
    let yes = rig(&s, true);
    *yes.desk.element.lock().unwrap() = Some(send);
    yes.text("x");
    assert_eq!(yes.ops()[0], Op::Click { x: 1020, y: 495, button: Button::Left, count: 1 });
}

#[test]
fn man_hinh_vua_doi_thi_khong_bam_bua() {
    let s = serve(|_, i| match i {
        0 => calls(&[("click", json!({"x": 500, "y": 500, "target": "a"})), ("type_text", json!({"text": "b"}))]),
        _ => calls(&[("done", json!({"message": "ok"}))]),
    });
    let r = rig(&s, true);
    *r.desk.covered.lock().unwrap() = true;
    r.text("x");
    assert!(r.ops().is_empty());
}

#[test]
fn het_luot_thi_doi_model_ke_tiep() {
    let s = serve(|p, _| {
        if p.contains("3.5-flash-lite") {
            Canned(429, 0, json!({"error": {"message": "Please retry in 20s."}}).to_string())
        } else {
            calls(&[("done", json!({"message": "ok"}))])
        }
    });
    let r = rig(&s, true);
    assert!(r.text("x").ok);
    assert!(r.text("y").ok);
    let seen = s.seen.lock().unwrap();
    // Lần thứ hai bỏ qua luôn model đang nghỉ.
    assert_eq!(seen.iter().filter(|(p, _)| p.contains("3.5-flash-lite")).count(), 1);
}

#[test]
fn may_chu_cham_thi_goi_them_model_du_phong() {
    let s = serve(|p, _| {
        let mut c = calls(&[("done", json!({"message": if p.contains("3.5") { "chậm" } else { "nhanh" }}))]);
        c.1 = if p.contains("3.5") { 6000 } else { 50 };
        c
    });
    let t = Instant::now();
    let rep = rig(&s, true).text("x");
    assert_eq!(rep.message, "nhanh");
    assert!(t.elapsed() < Duration::from_secs(4), "{:?}", t.elapsed());
}

#[test]
fn moi_luot_deu_ket_thi_goi_lai() {
    let s = serve(|_, i| {
        let mut c = calls(&[("done", json!({"message": "ok"}))]);
        // Ba lượt đầu, mỗi model một lượt, đều treo.
        c.1 = if i < 3 { 15_000 } else { 50 };
        c
    });
    let t = Instant::now();
    assert!(rig(&s, true).text("x").ok);
    assert!(t.elapsed() < Duration::from_secs(5), "{:?}", t.elapsed());
}

#[test]
fn khoa_sai_bao_ngay() {
    let s = serve(|_, _| Canned(400, 0, json!({"error": {"details": [{"reason": "API_KEY_INVALID"}]}}).to_string()));
    let rep = rig(&s, true).text("x");
    assert_eq!(rep.message, ApiError::Auth.to_string());
    assert_eq!(s.seen.lock().unwrap().len(), 1);
}

#[test]
fn chua_noi_xong_thi_chua_dong_tay() {
    let s = talk("", |_| hears("mở notepad", "new", "Mở notepad", "yes", ""));
    let r = Arc::new(rig(&s, true));
    let (c, g) = (Cancel::default(), Gate::default());
    let h = {
        let (r, c, g) = (r.clone(), c.clone(), g.clone());
        std::thread::spawn(move || r.eng.run(Input::Voice(vec![0; 1600]), &c, &g))
    };
    std::thread::sleep(Duration::from_millis(500));
    assert!(r.ops().is_empty() && r.heard().is_empty(), "cổng chưa mở");
    g.open();
    assert!(h.join().unwrap().ok);
    assert_eq!(r.ops().len(), 1);
}

#[test]
fn dung_la_dung_ngay() {
    let s = serve(|_, _| {
        calls(&[
            ("wait", json!({"ms": 5000})),
            ("open_app", json!({"name": "notepad"})),
            ("done", json!({"message": "ok"})),
        ])
    });
    let r = Arc::new(rig(&s, true));
    let c = Cancel::default();
    let h = {
        let (r, c) = (r.clone(), c.clone());
        std::thread::spawn(move || r.eng.run(Input::Text("x".into()), &c, &Gate::opened()))
    };
    std::thread::sleep(Duration::from_millis(400));
    let t = Instant::now();
    c.cancel();
    h.join().unwrap();
    assert!(t.elapsed() < Duration::from_millis(200), "{:?}", t.elapsed());
    assert!(r.ops().is_empty());
}

#[test]
fn nhuong_khi_nguoi_dung_tu_thao_tac() {
    let s = serve(|_, i| match i {
        0 => calls(&[("wait", json!({"ms": 700})), ("open_app", json!({"name": "notepad"}))]),
        _ => calls(&[("done", json!({"message": "ok"}))]),
    });
    let r = Arc::new(rig(&s, true));
    *r.desk.idle.lock().unwrap() = Some(Duration::from_millis(50));
    let d = r.desk.clone();
    std::thread::spawn(move || {
        std::thread::sleep(Duration::from_millis(1300));
        *d.idle.lock().unwrap() = None;
    });
    r.text("x");
    let ev = r.ui.events.lock().unwrap();
    assert!(ev.contains(&UiEvent::Yield(true)) && ev.contains(&UiEvent::Yield(false)));
    assert!(r.ops().is_empty(), "nhường xong thì nhìn lại chứ không làm tiếp lệnh cũ");
}

#[test]
fn khong_mo_cua_so_dong_lenh() {
    let s = serve(|_, i| match i {
        0 => calls(&[("open_app", json!({"name": "PowerShell"})), ("open_url", json!({"url": "file:///c:/a.exe"}))]),
        _ => calls(&[("done", json!({"message": "ok"}))]),
    });
    let r = rig(&s, true);
    r.text("x");
    assert!(r.ops().is_empty());
}

#[test]
fn lenh_nhanh_khong_goi_ai() {
    let s = serve(|_, _| panic!("không được gọi AI"));
    let r = rig(&s, true);
    let rep = r.eng.run_local(&intent::parse("mở notepad").unwrap(), "mở notepad").unwrap();
    assert!(rep.ok && rep.first_action.unwrap() < Duration::from_millis(50));
    assert_eq!(r.ops(), [Op::OpenApp("notepad".into())]);
    assert!(r.eng.run_local(&intent::parse("mở photoshop").unwrap(), "").is_none(), "không có thì nhường cho AI");
    assert!(s.seen.lock().unwrap().is_empty());
}

#[test]
fn viec_hong_thi_khong_duoc_bao_xong() {
    let s = serve(|_, i| match i {
        0 => calls(&[("type_text", json!({"text": "a"})), ("done", json!({"message": "xong giả"}))]),
        _ => calls(&[("done", json!({"message": "không gõ được"}))]),
    });
    let r = rig(&s, true);
    *r.desk.broken.lock().unwrap() = true;
    let rep = r.text("x");
    assert_eq!((rep.steps, rep.message.as_str()), (2, "không gõ được"));
}

#[test]
fn bam_khong_an_thua_thi_phai_nhin_lai() {
    let s =
        serve(|_, _| calls(&[("click", json!({"x": 5, "y": 5, "target": "a"})), ("done", json!({"message": "ok"}))]));
    let miss = rig_with(&s, true, Fake { frozen: true, ..Default::default() }).text("x");
    assert_eq!((miss.ok, miss.steps), (true, 2), "nghi ngờ đúng một lần");
    assert_eq!(rig(&s, true).text("x").steps, 1);
}

#[test]
fn con_viec_do_thi_bi_nhac_lam_not() {
    let s = serve(|_, i| match i {
        0 => calls(&[("done", json!({"message": "Trang này không hiển thị số điện thoại.", "unfinished": ""}))]),
        1 => calls(&[("scroll", json!({"direction": "down"}))]),
        _ => calls(&[("done", json!({"message": "0238 123 456", "unfinished": ""}))]),
    });
    let rep = rig(&s, true).text("số điện thoại quán là gì");
    assert_eq!((rep.steps, rep.message.as_str()), (3, "0238 123 456"));
    // Tìm mãi không ra thì vẫn phải được phép dừng.
    let s = serve(|_, _| calls(&[("done", json!({"message": "chịu", "unfinished": "x"}))]));
    assert_eq!(rig(&s, true).text("x").steps, 3);
}

#[test]
fn cong_tac_da_dung_y_thi_khong_bam() {
    let s = serve(|_, _| {
        calls(&[
            ("click", json!({"x": 500, "y": 500, "target": "Vị trí", "switch_now": "on", "switch_to": "off"})),
            ("done", json!({"message": "ok"})),
        ])
    });
    // AI nhìn nhầm là đang bật, nhưng Windows cho biết công tắc đang tắt.
    let r = rig(&s, true);
    *r.desk.element.lock().unwrap() = Some(Element { role: Role::Toggle, on: Some(false), ..Default::default() });
    assert!(r.text("tắt vị trí").ok);
    assert!(r.ops().is_empty());
    let r = rig(&s, true);
    *r.desk.element.lock().unwrap() = Some(Element { role: Role::Toggle, on: Some(true), ..Default::default() });
    r.text("tắt vị trí");
    assert_eq!(r.ops().len(), 1);

    // AI quên nói muốn bật hay tắt: không bấm bừa, cho nó biết trạng thái thật rồi hỏi lại.
    let s = serve(|_, i| match i {
        0 => calls(&[("click", json!({"x": 500, "y": 500, "target": "Vị trí"})), ("done", json!({"message": "ok"}))]),
        _ => calls(&[("done", json!({"message": "Vị trí đang bật sẵn rồi."}))]),
    });
    let r = rig(&s, true);
    r.desk.element.lock().unwrap().replace(Element { role: Role::Toggle, on: Some(true), ..Default::default() });
    assert!(r.text("bật vị trí").ok);
    assert!(r.ops().is_empty());
    assert!(s.seen.lock().unwrap().last().unwrap().1.to_string().contains("it is ON right now"));
}

#[test]
fn may_chu_qua_tai_thi_tu_thu_lai() {
    // Bốn model đều báo bận một lần, sau đó mới chạy.
    let s =
        serve(|_, i| if i < 4 { Canned(503, 0, "{}".into()) } else { calls(&[("done", json!({"message": "ok"}))]) });
    assert!(rig(&s, true).text("x").ok);
    let s = serve(|_, _| Canned(503, 0, "{}".into()));
    let rep = rig(&s, true).text("x");
    assert_eq!(rep.message, ApiError::Busy.to_string());
    assert!(s.seen.lock().unwrap().len() <= 7);
}

#[test]
fn day_xong_thi_de_hinh_ve_lai() {
    // AI hay tự xóa hình ngay trước khi nói xong, người dùng chưa kịp nhìn.
    let s = serve(|_, i| match i {
        0 => calls(&[("show", json!({"x": 100, "y": 100, "mark": "circle", "text": "Bấm đây"}))]),
        _ => calls(&[("clear_marks", json!({})), ("done", json!({"message": "Bạn bấm chỗ đó nhé."}))]),
    });
    let r = rig(&s, false);
    assert!(r.text("dạy mình").ok);
    let seen = r.ui.events.lock().unwrap();
    assert!(seen.iter().any(|e| matches!(e, UiEvent::Mark { .. })));
    assert!(!seen.contains(&UiEvent::ClearMarks), "{seen:?}");
}

#[test]
fn danh_sach_nut_bot_o_lap_lai() {
    let e = |name: &str, role, y, w| Element {
        name: name.into(),
        role,
        rect: Rect::new(0, y, w, 20),
        ..Default::default()
    };
    let mut controls = vec![e("Ô tìm", Role::Edit, 0, 90)];
    for i in 1..40 {
        controls.push(e(&format!("tệp {i}"), Role::ListItem, i * 20, 900));
        controls.push(e("Name", Role::Edit, i * 20, 300));
        controls.push(e("Size", Role::Edit, i * 20, 90));
    }
    controls.push(e("New", Role::Button, 900, 50));
    let t = controls_text(&Shot { area: Rect::new(0, 0, 1000, 1000), controls, ..Default::default() }).unwrap();
    assert_eq!((t.matches("\"Name\"").count(), t.matches("\"Size\"").count()), (1, 1), "{t}");
    assert!(t.contains("tệp 39") && t.contains("button \"New\"") && t.contains("Ô tìm"), "{t}");
}

fn is_second(body: &Value) -> bool {
    body["systemInstruction"].to_string().contains("Write down exactly")
}

/// Máy chủ cho các bài nói bằng giọng. `second` là câu tai thứ hai chép được, để trống là nó không trả lời.
fn talk(second: &'static str, answer: impl Fn(usize) -> Canned + Send + Sync + 'static) -> Server {
    let n = AtomicUsize::new(0);
    serve_with(move |_, body, _| {
        if is_second(body) {
            let p = json!({"candidates": [{"content": {"parts": [{"text": second}]}}]});
            return Canned(if second.is_empty() { 503 } else { 200 }, 0, format!("data: {p}\n\n"));
        }
        answer(n.fetch_add(1, Ordering::SeqCst))
    })
}

/// Các lượt gọi chính, không tính tai thứ hai.
fn main_calls(s: &Server) -> Vec<Value> {
    s.seen.lock().unwrap().iter().map(|r| r.1.clone()).filter(|b| !is_second(b)).collect()
}

/// Mây nghe ra `heard` và hiểu là `request`.
fn hears(heard: &str, link: &str, request: &str, sure: &str, ask: &str) -> Canned {
    says(json!({"heard": heard, "link": link, "request": request, "sure": sure, "ask": ask}))
}

impl Rig {
    fn voice(&self) -> Report {
        self.eng.run(Input::Voice(vec![0; 1600]), &Cancel::default(), &Gate::opened())
    }
    fn heard(&self) -> Vec<String> {
        let ev = self.ui.events.lock().unwrap();
        ev.iter().filter_map(|e| if let UiEvent::Heard(s) = e { Some(s.clone()) } else { None }).collect()
    }
}

#[test]
fn nghe_truoc_roi_moi_chon_viec() {
    let s = talk("", |i| match i {
        0 => hears("Mở Nhạc hay vl đi", "new", "Mở danh sách phát Nhạc hay vl", "yes", ""),
        _ => calls(&[("click", json!({"x": 500, "y": 500})), ("done", json!({"message": "Xong rồi nè."}))]),
    });
    let r = rig(&s, false);
    let rep = r.voice();
    assert_eq!((rep.asked.as_str(), rep.end), ("Mở Nhạc hay vl đi", End::Done), "{rep:?}");
    assert_eq!((r.heard(), r.ops().len()), (vec!["Mở Nhạc hay vl đi".to_string()], 1));
    let seen = main_calls(&s);
    let (ear, hand) = (seen[0].to_string(), seen[1].to_string());
    // Bước nghe chỉ có tiếng, bước làm chỉ có chữ và ảnh. Trộn vào một thì AI hay làm trước khi nghe xong.
    assert!(ear.contains("audio/wav") && !ear.contains("image/jpeg") && !ear.contains("functionDeclarations"));
    assert!(!hand.contains("audio/wav") && hand.contains("image/jpeg"));
    assert!(hand.contains("Mở danh sách phát Nhạc hay vl"), "{hand}");
}

#[test]
fn noi_lenh_nhanh_thi_khong_can_goi_ai_lan_hai() {
    let s = talk("", |_| hears("mở Notepad giúp mình", "new", "Mở Notepad", "yes", ""));
    let r = rig(&s, false);
    assert!(r.voice().ok);
    assert_eq!((r.ops(), main_calls(&s).len()), (vec![Op::OpenApp("Notepad".into())], 1));
}

#[test]
fn noi_chua_thay_thi_hieu_la_viec_vua_roi() {
    let s = talk("", |_| hears("chưa thấy", "not_done", "Mở Notepad", "yes", ""));
    let r = rig(&s, false);
    // Lệnh nhanh gõ tay cũng phải được nhớ.
    r.eng.run_local(&intent::parse("mở notepad").unwrap(), "mở notepad").unwrap();
    let rep = r.voice();
    assert_eq!(rep.asked, "chưa thấy");
    assert_eq!(r.ops(), [Op::OpenApp("notepad".into()), Op::OpenApp("Notepad".into())]);
    let ear = main_calls(&s)[0].to_string();
    assert!(ear.contains("mở notepad") && ear.contains("Mây did: Mở notepad"), "{ear}");
}

#[test]
fn chua_chac_thi_hoi_lai_roi_noi_tiep_cau_tra_loi() {
    let ask = "Bạn muốn mở danh sách nào, Nhạc chill hay Nhạc hay vl?";
    let s = talk("", move |i| match i {
        0 => hears("mở cái danh sách phát", "new", "Mở danh sách phát", "no", ask),
        1 => hears("cái thứ hai", "answer", "Mở danh sách phát Nhạc hay vl", "yes", ""),
        _ => calls(&[("click", json!({"x": 500, "y": 500})), ("done", json!({"message": "Xong."}))]),
    });
    let r = rig(&s, false);
    let rep = r.voice();
    assert_eq!((rep.message.as_str(), rep.end, r.ops().len()), (ask, End::Asked, 0));
    assert_eq!(r.ui.events.lock().unwrap().last(), Some(&UiEvent::Said { text: ask.into(), ok: true }));
    assert_eq!((r.voice().end, r.ops().len()), (End::Done, 1));
    let ear = main_calls(&s)[1].to_string();
    assert!(ear.contains("Nhạc chill hay Nhạc hay vl") && ear.contains("is waiting for the answer"), "{ear}");
}

#[test]
fn khong_nghe_ra_loi_nao_thi_khong_doan() {
    // Không chép được chữ nào mà vẫn bảo là hiểu: đó là đoán theo việc cũ, đúng lỗi của bản 0.1.0.
    let s = talk("", |_| hears(" - ", "follow_up", "Bật tiếng", "yes", ""));
    let r = rig(&s, false);
    let rep = r.voice();
    assert!(rep.end == End::Asked && rep.message.contains("nói lại") && r.ops().is_empty(), "{rep:?}");
    // AI trả lời linh tinh thì cũng hỏi lại.
    let s = talk("", |_| says(json!("hả?")));
    let r = rig(&s, false);
    assert!(r.voice().end == End::Asked && r.ops().is_empty());
}

#[test]
fn tieng_on_thi_im_lang() {
    let s = talk("", |_| hears("", "new", "", "nothing", ""));
    let r = rig(&s, false);
    assert!(r.voice().ok && r.ops().is_empty() && r.heard().is_empty());
    assert_eq!(r.ui.events.lock().unwrap().last(), Some(&UiEvent::Said { text: String::new(), ok: true }));
    assert!(r.eng.memory.lock().unwrap().is_empty(), "tiếng ồn thì không có gì để nhớ");
}

#[test]
fn hai_tai_nghe_khac_nhau_thi_hoi_lai() {
    let answer = |i| match i {
        0 => hears("mở ứng dụng Zoom", "new", "Mở ứng dụng Zoom", "yes", ""),
        1 => calls(&[("open_app", json!({"name": "zoom"})), ("done", json!({"message": "Xong."}))]),
        2 => hears("ừ", "answer", "Mở ứng dụng Zoom", "yes", ""),
        _ => calls(&[("open_app", json!({"name": "zoom"})), ("done", json!({"message": "Xong."}))]),
    };
    let s = talk("cho ứng dụng dùng camera đi", answer);
    let r = rig(&s, false);
    let rep = r.voice();
    assert_eq!((rep.end, r.ops().len()), (End::Asked, 0), "{rep:?}");
    assert!(rep.message.contains("“Mở ứng dụng Zoom” phải không"), "{rep:?}");
    // Người dùng gật thì làm, không hỏi vòng vòng dù tai thứ hai vẫn nghe khác.
    assert_eq!((r.voice().end, r.ops()), (End::Done, vec![Op::OpenApp("zoom".into())]));

    // Hai bên nghe gần giống nhau thì làm luôn.
    let s = talk("Mở ứng dụng Zoom đi.", answer);
    let r = rig(&s, false);
    assert_eq!((r.voice().end, r.ops().len()), (End::Done, 1));

    // Lệnh nhanh cũng phải qua bước này.
    let s = talk("Đóng cửa sổ", |_| hears("mở notepad", "new", "Mở Notepad", "yes", ""));
    let r = rig(&s, false);
    assert_eq!((r.voice().end, r.ops().len()), (End::Asked, 0));
}

#[test]
fn chi_can_bam_mot_nut_thi_bam_luon() {
    let press = |i| match i {
        0 => says(json!({"heard": "mở nhạc hay vl", "link": "new", "request": "Mở Nhạc hay vl",
            "press": "Nhạc hay vl", "sure": "yes"})),
        _ => calls(&[("done", json!({"message": "AI làm tiếp."}))]),
    };
    let link = |role, on| {
        Some(Element {
            name: "Nhạc hay vl".into(), role, rect: Rect::new(100, 200, 60, 20), on, ..Default::default()
        })
    };
    let s = talk("mở nhạc hay vl", press);
    let r = rig(&s, false);
    *r.desk.element.lock().unwrap() = link(Role::Link, None);
    let rep = r.voice();
    assert_eq!((rep.message.as_str(), rep.end), ("Bấm Nhạc hay vl xong rồi nè.", End::Done));
    assert_eq!(r.ops(), [Op::Click { x: 130, y: 210, button: Button::Left, count: 1 }]);
    assert_eq!((main_calls(&s).len(), rep.did, r.heard().len()), (1, vec!["Bấm Nhạc hay vl".to_string()], 1));

    // Bấm mà màn hình đứng im thì nhờ AI nhìn lại, và nói rõ là đã bấm rồi.
    let s = talk("", press);
    let r = rig_with(&s, false, Fake { frozen: true, ..Default::default() });
    *r.desk.element.lock().unwrap() = link(Role::Link, None);
    assert_eq!(r.voice().message, "AI làm tiếp.");
    assert!(main_calls(&s)[1].to_string().contains("nothing visible changed"));

    // Công tắc thì phải nhìn trạng thái, không bấm thẳng.
    let s = talk("", press);
    let r = rig(&s, false);
    *r.desk.element.lock().unwrap() = link(Role::Toggle, Some(true));
    assert!(r.voice().message == "AI làm tiếp." && r.ops().is_empty());
    assert!(main_calls(&s)[0].to_string().contains("Nhạc hay vl (ON)"));

    // Người dùng chỉ nói "danh sách phát" mà tai tự chọn giùm một cái: không bấm thẳng.
    let s = talk("", |i| match i {
        0 => says(json!({"heard": "mở cái danh sách phát", "link": "new", "request": "Mở Nhạc hay vl",
            "press": "Nhạc hay vl", "sure": "yes"})),
        _ => calls(&[("done", json!({"message": "Bạn muốn mở danh sách nào?"}))]),
    });
    let r = rig(&s, false);
    *r.desk.element.lock().unwrap() = link(Role::Link, None);
    assert!(r.voice().end == End::Asked && r.ops().is_empty());

    // Hai tai nghe khác nhau thì hỏi lại, không bấm.
    let s = talk("tắt máy tính đi", press);
    let r = rig(&s, false);
    *r.desk.element.lock().unwrap() = link(Role::Link, None);
    assert!(r.voice().end == End::Asked && r.ops().is_empty());

    // Nút quan trọng vẫn phải xin phép như thường.
    let s = talk("", |_| {
        says(json!({"heard": "gửi đi", "link": "new", "request": "Bấm Gửi", "press": "Gửi", "sure": "yes"}))
    });
    let r = rig(&s, false);
    *r.desk.element.lock().unwrap() =
        Some(Element { name: "Gửi".into(), role: Role::Button, rect: Rect::new(9, 9, 60, 20), ..Default::default() });
    assert!(r.voice().message.contains("chưa bấm") && r.ops().is_empty());
    assert_eq!(r.ui.asked.lock().unwrap().len(), 1);
}

#[test]
fn nho_ca_viec_hong_va_viec_bi_dung() {
    let s = serve(|_, _| calls(&[("open_app", json!({"name": "zalo"})), ("wait", json!({"ms": 5000}))]));
    let r = Arc::new(rig(&s, true));
    let stopped = |gate: Gate| {
        let c = Cancel::default();
        std::thread::scope(|k| {
            k.spawn(|| r.eng.run(Input::Text("mở zalo nhắn mẹ".into()), &c, &gate));
            std::thread::sleep(Duration::from_millis(500));
            c.cancel();
        });
    };
    // Người dùng còn đang nói tiếp nên lượt gọi sớm bị bỏ: coi như chưa từng có.
    stopped(Gate::default());
    assert!(r.eng.memory.lock().unwrap().is_empty());
    stopped(Gate::opened());
    *r.desk.broken.lock().unwrap() = true;
    assert!(!r.eng.run_local(&intent::parse("mở notepad").unwrap(), "mở notepad").unwrap().ok);
    let m = r.eng.memory.lock().unwrap();
    assert_eq!(m.iter().map(|p| p.end).collect::<Vec<_>>(), [End::Stopped, End::Failed]);
    assert_eq!((m[0].asked.as_str(), m[0].did.len()), ("mở zalo nhắn mẹ", 1), "{m:?}");
}

#[test]
fn tat_tieng_may_thi_noi_ro_tat_hay_mo() {
    let s = serve(|_, _| panic!("không được gọi AI"));
    let r = rig(&s, true);
    for t in ["tắt tiếng", "mở tiếng"] {
        r.eng.run_local(&intent::parse(t).unwrap(), t).unwrap();
    }
    assert_eq!(r.ops(), [Op::Mute(true), Op::Mute(false)]);
}

#[test]
fn chay_dua_o_buoc_dau_roi_uu_tien_ben_nhanh() {
    let s = serve(|p, _| {
        let mut c = calls(&[("scroll", json!({"x": 1, "y": 1, "direction": "down"}))]);
        if p.contains("3.5") {
            c.1 = 700;
        }
        c
    });
    let r = rig(&s, false);
    *r.desk.element.lock().unwrap() =
        Some(Element { name: "Nút".into(), role: Role::Button, rect: Rect::new(0, 0, 50, 50), ..Default::default() });
    let c = Cancel::default();
    let t = Instant::now();
    std::thread::scope(|k| {
        k.spawn(|| r.eng.run(Input::Text("cuộn mãi".into()), &c, &Gate::opened()));
        while s.seen.lock().unwrap().len() < 4 && t.elapsed() < Duration::from_secs(8) {
            std::thread::sleep(Duration::from_millis(5));
        }
        c.cancel();
    });
    let seen: Vec<bool> = s.seen.lock().unwrap().iter().take(4).map(|(p, _)| p.contains("3.1-flash-lite")).collect();
    // Bước một gọi cả hai, từ bước hai gọi thẳng bên nhanh hơn.
    assert_eq!(seen[..2].iter().filter(|b| **b).count(), 1);
    assert_eq!(seen[2..], [true, true], "{seen:?}");
}

#[test]
fn con_tro_khong_o_o_nhap_thi_khong_go() {
    let s = serve(|_, i| match i {
        0 => calls(&[("type_text", json!({"text": "xin chào"})), ("done", json!({"message": "Xong."}))]),
        _ => calls(&[("done", json!({"message": "Mình không thấy ô nhập."}))]),
    });
    let r = rig(&s, true);
    let on = |role| Some(Element { name: "Thư của mẹ".into(), role, ..Default::default() });
    *r.desk.element.lock().unwrap() = on(Role::ListItem);
    assert_eq!(r.text("viết xin chào").message, "Mình không thấy ô nhập.");
    assert!(r.ops().is_empty());
    assert!(s.seen.lock().unwrap().last().unwrap().1.to_string().contains("not typed: the keyboard is on item"));

    let s = serve(|_, _| calls(&[("type_text", json!({"text": "xin chào"})), ("done", json!({"message": "Xong."}))]));
    let r = rig(&s, true);
    *r.desk.element.lock().unwrap() = on(Role::Edit);
    assert_eq!((r.text("viết xin chào").message.as_str(), r.ops().len()), ("Xong.", 1));
}
