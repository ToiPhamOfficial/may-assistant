//! Nối động cơ của Mây với Windows thật.

use crate::{apps, input, screen, uia, wins};
use may_core::cancel::Cancel;
use may_core::engine::{Desktop, Op, Shot};
use may_core::geom::{Rect, Thumb};
use may_core::policy::Element;
use std::sync::Mutex;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::{Duration, Instant};
use windows::Win32::Foundation::HWND;
use windows::Win32::System::SystemInformation::{GetLocalTime, GetTickCount64};
use windows::Win32::UI::WindowsAndMessaging::GetForegroundWindow;

/// Chạy một thao tác chuột với các cửa sổ của Mây tạm cho xuyên qua.
pub type Through = Box<dyn Fn(bool) + Send + Sync>;

#[derive(Default)]
pub struct WinDesk {
    pub screen: screen::Screen,
    pub uia: uia::Uia,
    pub apps: apps::Apps,
    area: Mutex<Rect>,
    /// Danh sách nút hỏi trước lúc người dùng vừa gọi Mây, kèm ảnh thu nhỏ để biết nó còn đúng không.
    early: Mutex<Option<(isize, Thumb, uia::Outline)>>,
    /// Mốc `GetTickCount64` của lần cuối người dùng tự chạm chuột hay phím.
    pub touched: AtomicU64,
    pub through: Mutex<Option<Through>>,
    pub stop: Mutex<Cancel>,
}

impl WinDesk {
    /// Gọi khi người dùng vừa mở Mây, còn đang nói hoặc gõ. Ứng dụng nào được hỏi lần đầu cũng chậm, trình duyệt
    /// còn phải dựng cả danh sách từ đầu, nên hỏi từ lúc này thì tới khi cần đã có sẵn.
    pub fn peek(&self) {
        let w = under();
        if w.is_invalid() {
            return;
        }
        let area = screen::monitor_rects(screen::monitor_of(w)).0;
        let begin = Instant::now();
        while begin.elapsed() < Duration::from_secs(3) {
            let Ok(before) = self.screen.thumb(area) else { return };
            let o = self.uia.outline(w).get(Duration::from_secs(2)).unwrap_or_default();
            let ready = !o.hollow && !o.controls.is_empty();
            *self.early.lock().unwrap() = Some((w.0 as isize, before, o));
            if ready {
                break;
            }
            std::thread::sleep(Duration::from_millis(150));
        }
        may_core::log::write(|| format!("hỏi trước danh sách nút: {} ms", begin.elapsed().as_millis()));
    }
    /// Danh sách nút của `w`, chờ có hạn để không làm chậm Mây.
    fn controls(&self, w: HWND, begin: Instant, first: Option<uia::Later<uia::Outline>>, now: &Thumb) -> uia::Outline {
        let left = |max: Duration| max.saturating_sub(begin.elapsed()).max(Duration::from_millis(1));
        let mut o = first.and_then(|o| o.get(left(OUTLINE))).unwrap_or_default();
        if o.hollow || o.controls.is_empty() {
            // Màn hình chưa đổi từ lúc hỏi trước thì danh sách đó vẫn đúng.
            if let Some((h, then, early)) = self.early.lock().unwrap().take()
                && h == w.0 as isize
                && !early.hollow
                && early.controls.len() > o.controls.len()
                && then.diff(now) < 0.01
            {
                return early;
            }
        }
        while o.hollow && begin.elapsed() < OUTLINE_WEB {
            std::thread::sleep(Duration::from_millis(40));
            match self.uia.outline(w).get(left(OUTLINE_WEB)) {
                Some(more) => o = more,
                None => break,
            }
        }
        o
    }
    pub fn touch(&self) {
        self.touched.store(unsafe { GetTickCount64() }, Ordering::Relaxed);
    }
    fn pass(&self, on: bool) {
        if let Some(f) = &*self.through.lock().unwrap() {
            f(on);
        }
    }
    fn mouse(&self, f: impl FnOnce() -> Result<(), String>) -> Result<(), String> {
        self.pass(true);
        let r = f();
        // Chờ Windows giao xong cú bấm rồi mới nhận chuột trở lại.
        std::thread::sleep(Duration::from_millis(25));
        self.pass(false);
        r
    }
}

/// Chờ danh sách nút tối đa chừng này rồi thôi, để không làm chậm Mây.
const OUTLINE: Duration = Duration::from_millis(400);
/// Trang web vừa mở thì trình duyệt cần thêm chút thời gian. Có danh sách thì AI bấm trúng hơn hẳn, đáng để đợi.
const OUTLINE_WEB: Duration = Duration::from_millis(900);

/// Cửa sổ người dùng đang làm việc. Nếu là cửa sổ của chính Mây thì lấy cái ngay bên dưới.
fn under() -> HWND {
    let w = unsafe { GetForegroundWindow() };
    if !w.is_invalid() && !wins::mine(w) { w } else { wins::list().first().copied().unwrap_or_default() }
}

impl Desktop for WinDesk {
    fn shot(&self) -> Result<Shot, String> {
        let w = under();
        let begin = Instant::now();
        // Hỏi danh sách nút song song với lúc chụp và nén ảnh.
        let outline = (!w.is_invalid()).then(|| self.uia.outline(w));
        let (f, area) = self.screen.shot(w)?;
        *self.area.lock().unwrap() = area;
        let (window, process) = self.foreground();
        let o = self.controls(w, begin, outline, &f.thumb);
        may_core::log::write(|| {
            format!(
                "chụp {window:?}: {} ms, {} nút, cuộn {:?}",
                begin.elapsed().as_millis(),
                o.controls.len(),
                o.scroll
            )
        });
        Ok(Shot { jpeg: f.jpeg, area, thumb: f.thumb, window, process, controls: o.controls, scroll: o.scroll })
    }
    fn thumb(&self) -> Result<Thumb, String> {
        let mut a = *self.area.lock().unwrap();
        if a.w == 0 {
            a = screen::monitor_rects(screen::monitor_of(under())).0;
        }
        self.screen.thumb(a)
    }
    fn element_at(&self, x: i32, y: i32) -> Option<Element> {
        self.pass(true);
        let e = self.uia.at(x, y);
        self.pass(false);
        e
    }
    fn focused(&self) -> Option<Element> {
        self.uia.focused()
    }
    fn foreground(&self) -> (String, String) {
        let w = under();
        if w.is_invalid() { Default::default() } else { (wins::title(w), wins::process(w)) }
    }
    fn perform(&self, op: &Op) -> Result<(), String> {
        let stop = self.stop.lock().unwrap().clone();
        match op {
            Op::Click { x, y, button, count } => self.mouse(|| input::click(*x, *y, *button, *count)),
            Op::Drag { from, to } => self.mouse(|| input::drag(*from, *to)),
            Op::Scroll { x, y, dir, amount } => self.mouse(|| input::scroll(*x, *y, *dir, *amount)),
            Op::Type { text, clear } => input::text(text, *clear, || stop.is()),
            Op::Keys { combo, times } => input::keys(combo, *times),
            Op::OpenApp(n) => self.apps.open(n, || stop.is()),
            Op::OpenUrl(u) => apps::browse(u, || stop.is()),
            Op::Window { op, title } => wins::act(*op, title),
            Op::Volume(v) => crate::sys::set_volume(*v as f32 / 100.0),
            Op::Mute(on) => crate::sys::set_muted(*on),
            Op::VolumeStep(d) => crate::sys::volume().and_then(|v| crate::sys::set_volume(v + *d as f32 / 100.0)),
        }
    }
    fn muted(&self) -> Option<bool> {
        crate::sys::muted()
    }
    fn installed(&self, name: &str) -> bool {
        self.apps.find(name).is_some()
    }
    fn user_idle(&self) -> Duration {
        let now = unsafe { GetTickCount64() };
        Duration::from_millis(now.saturating_sub(self.touched.load(Ordering::Relaxed)))
    }
    fn now(&self) -> String {
        let t = unsafe { GetLocalTime() };
        const D: [&str; 7] = ["Chủ nhật", "Thứ hai", "Thứ ba", "Thứ tư", "Thứ năm", "Thứ sáu", "Thứ bảy"];
        format!(
            "{:02}:{:02} {}, {:02}/{:02}/{}",
            t.wHour,
            t.wMinute,
            D[t.wDayOfWeek as usize % 7],
            t.wDay,
            t.wMonth,
            t.wYear
        )
    }
}
