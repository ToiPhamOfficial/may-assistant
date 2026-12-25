//! Danh sách ứng dụng lấy từ thư mục ảo AppsFolder: gồm cả ứng dụng thường lẫn ứng dụng từ Store.

use crate::wins;
use may_core::intent::{app_alias, best_app};
use may_core::text::fold;
use std::sync::Mutex;
use std::time::{Duration, Instant};
use windows::Win32::Foundation::HWND;
use windows::Win32::System::Com::{CoTaskMemFree, IBindCtx};
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::{ASFW_ANY, AllowSetForegroundWindow, GetForegroundWindow, SW_SHOWNORMAL};
use windows::core::{PCWSTR, PWSTR, w};

#[derive(Clone, Debug)]
pub struct App {
    pub name: String,
    pub id: String,
}

/// Cửa sổ Mây vừa mở: tên ứng dụng, cửa sổ, lúc mở.
type Recent = Option<(String, isize, Instant)>;

#[derive(Default)]
pub struct Apps(Mutex<Option<(Instant, Vec<App>)>>, Mutex<Recent>);

const FRESH: Duration = Duration::from_secs(600);
/// Chờ cửa sổ hiện ra lâu nhất chừng này. Ứng dụng nặng lần đầu mở cũng mất vài giây.
const APPEAR: Duration = Duration::from_secs(8);
/// Ứng dụng chỉ chạy một bản thì không có cửa sổ mới, đợi chừng này rồi tìm cửa sổ sẵn có của nó.
const REUSE: Duration = Duration::from_millis(1200);
/// Vừa mở xong mà người dùng bảo mở lại thì thường là họ chưa thấy, chứ không phải muốn có hai cái.
const AGAIN: Duration = Duration::from_secs(120);

impl Apps {
    pub fn list(&self) -> Vec<App> {
        let mut g = self.0.lock().unwrap();
        if g.as_ref().is_none_or(|(t, v)| t.elapsed() > FRESH || v.is_empty()) {
            crate::com();
            *g = Some((Instant::now(), scan().unwrap_or_default()));
        }
        g.as_ref().map(|g| g.1.clone()).unwrap_or_default()
    }

    pub fn find(&self, want: &str) -> Option<App> {
        let mut list = self.list();
        let names: Vec<String> = list.iter().map(|a| a.name.clone()).collect();
        let i = best_app(want, &names).or_else(|| best_app(app_alias(&fold(want))?, &names))?;
        Some(list.swap_remove(i))
    }

    /// Mở rồi đưa cửa sổ lên trước mặt người dùng. Chỉ báo xong khi cửa sổ thật sự đã hiện.
    pub fn open(&self, want: &str, stopped: impl Fn() -> bool) -> Result<(), String> {
        let app = self.find(want);
        let name = app.as_ref().map_or(want, |a| &a.name).to_string();
        if let Some((n, w, t)) = &*self.1.lock().unwrap()
            && *n == name
            && t.elapsed() < AGAIN
        {
            let w = HWND(*w as *mut _);
            if wins::usable(w) && unsafe { GetForegroundWindow() } != w && wins::focus(w) {
                may_core::log::write(|| format!("đưa {name} đã mở lên trước"));
                return Ok(());
            }
        }
        let before = wins::list();
        let front = unsafe { GetForegroundWindow() };
        wins::claim();
        let _ = unsafe { AllowSetForegroundWindow(ASFW_ANY) };
        self.start(want, app)?;
        let begin = Instant::now();
        while begin.elapsed() < APPEAR {
            if stopped() {
                return Ok(());
            }
            let now = wins::list();
            let new = now.iter().filter(|w| !before.contains(w));
            // Cửa sổ cũ vừa tự nhảy lên trước, hoặc đợi mãi mà không có cửa sổ mới.
            let up = unsafe { GetForegroundWindow() };
            let old = now
                .iter()
                .filter(|w| (**w == up && up != front || begin.elapsed() > REUSE) && wins::belongs(**w, &name));
            // Ưu tiên cửa sổ mang đúng tên, vì có ứng dụng khác cũng có thể bật cửa sổ lên cùng lúc.
            let mut all: Vec<HWND> = new.chain(old).copied().collect();
            all.sort_by_key(|w| !wins::belongs(*w, &name));
            if let Some(w) = all.first().copied().filter(|w| begin.elapsed() > REUSE || wins::belongs(*w, &name)) {
                let front = wins::focus(w);
                may_core::log::write(|| {
                    format!("{name}: cửa sổ hiện sau {} ms, lên trước: {front}", begin.elapsed().as_millis())
                });
                *self.1.lock().unwrap() = Some((name, w.0 as isize, Instant::now()));
                return Ok(());
            }
            std::thread::sleep(Duration::from_millis(30));
        }
        Err(format!("Mây đã mở {name} nhưng chưa thấy cửa sổ hiện ra, có thể máy còn đang tải"))
    }

    fn start(&self, want: &str, app: Option<App>) -> Result<(), String> {
        if let Some(a) = app {
            return launch(&format!("shell:AppsFolder\\{}", a.id));
        }
        // Chương trình có sẵn của Windows không nằm trong danh sách, ví dụ "calc" hay "ms-settings:".
        let f = fold(want);
        let name = app_alias(&f).unwrap_or(&f).trim();
        if !name.is_empty() && name.chars().all(|c| c.is_ascii_alphanumeric() || "-_. ".contains(c)) {
            let exe = if name.ends_with(".exe") { name.to_string() } else { format!("{name}.exe") };
            if launch(&exe).is_ok() {
                return Ok(());
            }
        }
        Err(format!("không tìm thấy ứng dụng {want} trên máy này"))
    }
}

fn take(p: windows::core::Result<PWSTR>) -> Option<String> {
    let p = p.ok()?;
    let s = unsafe { p.to_string() }.ok();
    unsafe { CoTaskMemFree(Some(p.0.cast())) };
    s
}

fn scan() -> windows::core::Result<Vec<App>> {
    unsafe {
        let dir: IShellItem = SHCreateItemFromParsingName(w!("shell:AppsFolder"), None::<&IBindCtx>)?;
        let en: IEnumShellItems = dir.BindToHandler(None::<&IBindCtx>, &BHID_EnumItems)?;
        let mut out = vec![];
        loop {
            let mut got = [None];
            let mut n = 0;
            if en.Next(&mut got, Some(&mut n)).is_err() || n == 0 {
                break;
            }
            let Some(it) = got[0].take() else { break };
            let name = take(it.GetDisplayName(SIGDN_NORMALDISPLAY));
            let id = take(it.GetDisplayName(SIGDN_PARENTRELATIVEPARSING));
            if let (Some(name), Some(id)) = (name, id) {
                out.push(App { name, id });
            }
        }
        Ok(out)
    }
}

/// Mở trang web. Trình duyệt đang nằm sau cửa sổ khác thì đưa nó lên trước.
pub fn browse(url: &str, stopped: impl Fn() -> bool) -> Result<(), String> {
    let before: Vec<(HWND, String)> = wins::list().into_iter().map(|w| (w, wins::title(w))).collect();
    wins::claim();
    let _ = unsafe { AllowSetForegroundWindow(ASFW_ANY) };
    launch(url)?;
    let begin = Instant::now();
    while begin.elapsed() < Duration::from_millis(2500) && !stopped() {
        if wins::browser(unsafe { GetForegroundWindow() }) {
            return Ok(());
        }
        // Thẻ mới mở ra thì tiêu đề cửa sổ trình duyệt đổi theo.
        let changed = |w: &HWND| before.iter().find(|b| b.0 == *w).is_none_or(|b| b.1 != wins::title(*w));
        if let Some(w) = wins::list().into_iter().filter(|w| wins::browser(*w)).find(changed) {
            wins::focus(w);
            return Ok(());
        }
        std::thread::sleep(Duration::from_millis(40));
    }
    Ok(())
}

/// Mở bằng vỏ Windows, giống bấm đúp chuột.
pub fn launch(target: &str) -> Result<(), String> {
    crate::com();
    let t = crate::wide(target);
    let mut i = SHELLEXECUTEINFOW {
        cbSize: size_of::<SHELLEXECUTEINFOW>() as u32,
        fMask: SEE_MASK_FLAG_NO_UI | SEE_MASK_NOASYNC,
        lpFile: PCWSTR(t.as_ptr()),
        nShow: SW_SHOWNORMAL.0,
        ..Default::default()
    };
    unsafe { ShellExecuteExW(&mut i) }.map_err(crate::err("không mở được"))
}
