//! Chạy động cơ thật với máy chủ Gemini giả lập và màn hình giả lập.

use may_core::action::Button;
use may_core::cancel::{Cancel, Gate};
use may_core::config::Pace;
use may_core::engine::*;
use may_core::gemini::{ApiError, Client};
use may_core::geom::{Rect, Thumb};
use may_core::intent;
use may_core::policy::{AskLevel, Element, Question, Role};
use may_test::{Canned, Server, calls, serve};
use serde_json::json;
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
        n == "notepad"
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
fn khoa_sai_bao_ngay() {
    let s = serve(|_, _| Canned(400, 0, json!({"error": {"details": [{"reason": "API_KEY_INVALID"}]}}).to_string()));
    let rep = rig(&s, true).text("x");
    assert_eq!(rep.message, ApiError::Auth.to_string());
    assert_eq!(s.seen.lock().unwrap().len(), 1);
}

#[test]
fn chua_noi_xong_thi_chua_dong_tay() {
    let s = serve(|_, _| calls(&[("open_app", json!({"name": "notepad"})), ("done", json!({"message": "ok"}))]));
    let r = Arc::new(rig(&s, true));
    let (c, g) = (Cancel::default(), Gate::default());
    let h = {
        let (r, c, g) = (r.clone(), c.clone(), g.clone());
        std::thread::spawn(move || r.eng.run(Input::Voice(vec![0; 1600]), &c, &g))
    };
    std::thread::sleep(Duration::from_millis(500));
    assert!(r.ops().is_empty(), "cổng chưa mở");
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
    let rep = r.eng.run_local(&intent::parse("mở notepad").unwrap()).unwrap();
    assert!(rep.ok && rep.first_action.unwrap() < Duration::from_millis(50));
    assert_eq!(r.ops(), [Op::OpenApp("notepad".into())]);
    assert!(r.eng.run_local(&intent::parse("mở photoshop").unwrap()).is_none(), "không có thì nhường cho AI");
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

#[test]
fn nghe_va_lam_trong_cung_mot_luot() {
    let s = serve(|_, _| {
        calls(&[
            ("open_app", json!({"heard": "Mở Notepad giúp mình", "name": "notepad"})),
            ("done", json!({"heard": "-", "message": "Xong rồi nè."})),
        ])
    });
    let r = rig(&s, false);
    let rep = r.eng.run(Input::Voice(vec![0; 1600]), &Cancel::default(), &Gate::opened());
    assert_eq!((rep.asked.as_str(), rep.steps, rep.actions), ("Mở Notepad giúp mình", 1, 1));
    assert_eq!(r.ops(), [Op::OpenApp("notepad".into())]);
    let heard: Vec<_> =
        r.ui.events.lock().unwrap().iter().filter(|e| matches!(e, UiEvent::Heard(_))).cloned().collect();
    assert_eq!(heard, [UiEvent::Heard("Mở Notepad giúp mình".into())]);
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
