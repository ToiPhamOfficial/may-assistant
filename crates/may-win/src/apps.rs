//! Danh sách ứng dụng lấy từ thư mục ảo AppsFolder: gồm cả ứng dụng thường lẫn ứng dụng từ Store.

use may_core::intent::{app_alias, best_app};
use may_core::text::fold;
use std::sync::Mutex;
use std::time::{Duration, Instant};
use windows::Win32::System::Com::{CoTaskMemFree, IBindCtx};
use windows::Win32::UI::Shell::*;
use windows::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
use windows::core::{PCWSTR, PWSTR, w};

#[derive(Clone, Debug)]
pub struct App {
    pub name: String,
    pub id: String,
}

#[derive(Default)]
pub struct Apps(Mutex<Option<(Instant, Vec<App>)>>);

const FRESH: Duration = Duration::from_secs(600);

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

    pub fn open(&self, want: &str) -> Result<(), String> {
        if let Some(a) = self.find(want) {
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
