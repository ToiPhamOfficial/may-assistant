//! Hỏi Windows xem dưới một điểm có gì: tên nút, loại, trạng thái công tắc, ô mật khẩu.

use may_core::geom::Rect;
use may_core::policy::{Element, Role};
use std::sync::Mutex;
use std::sync::mpsc::{Receiver, RecvTimeoutError, Sender, channel};
use std::time::Duration;
use windows::Win32::Foundation::{HWND, LPARAM, POINT, WPARAM};
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance};
use windows::Win32::System::Variant::VARIANT;
use windows::Win32::UI::Accessibility::*;
use windows::Win32::UI::WindowsAndMessaging::*;
use windows::core::{BOOL, Interface};

/// Những thứ luồng UI Automation cần giữ.
struct Ctx {
    ui: IUIAutomation,
    cache: IUIAutomationCacheRequest,
    walker: Option<IUIAutomationTreeWalker>,
}

type Job = Box<dyn FnOnce(&Ctx) + Send>;

/// Chạy trên luồng riêng: ứng dụng bị treo cũng không làm Mây treo theo.
#[derive(Default)]
pub struct Uia(Mutex<Option<Sender<Job>>>);

const PATIENCE: Duration = Duration::from_millis(350);

/// Nội dung cửa sổ theo cách Windows mô tả cho trình đọc màn hình.
#[derive(Clone, Debug, Default)]
pub struct Outline {
    pub controls: Vec<Element>,
    pub scroll: Option<u8>,
}

/// Lời hẹn trả kết quả. Quá giờ thì thôi, coi như không có.
pub struct Later<'a, T>(&'a Uia, Receiver<T>);

impl<T> Later<'_, T> {
    pub fn get(self, patience: Duration) -> Option<T> {
        match self.1.recv_timeout(patience) {
            Ok(v) => Some(v),
            Err(RecvTimeoutError::Disconnected) => None,
            Err(RecvTimeoutError::Timeout) => {
                // Bỏ luồng đang kẹt, lần sau mở luồng mới.
                *self.0.0.lock().unwrap() = None;
                None
            }
        }
    }
}

impl Uia {
    fn ask<T: Send + 'static>(&self, f: impl FnOnce(&Ctx) -> T + Send + 'static) -> Later<'_, T> {
        let (tx, rx) = channel();
        let mut g = self.0.lock().unwrap();
        let job: Job = Box::new(move |c| {
            let _ = tx.send(f(c));
        });
        if g.as_ref().is_none_or(|q| q.send(Box::new(|_| {})).is_err()) {
            *g = Some(spawn());
        }
        if let Some(q) = g.as_ref() {
            let _ = q.send(job);
        }
        drop(g);
        Later(self, rx)
    }
    pub fn at(&self, x: i32, y: i32) -> Option<Element> {
        self.ask(move |c| at(c, x, y)).get(PATIENCE).flatten()
    }
    pub fn focused(&self) -> Option<Element> {
        self.ask(|c| {
            let e = unsafe { c.ui.GetFocusedElementBuildCache(&c.cache) }.ok()?;
            let mut found = read(&e)?;
            // Ô bảng tính cũng là một mục dữ liệu, nhưng gõ được.
            if found.role == Role::ListItem && cell(&e) {
                found.role = Role::Edit;
            }
            Some(found)
        })
        .get(PATIENCE)
        .flatten()
    }
    /// Liệt kê các nút trong một cửa sổ.
    pub fn outline(&self, w: HWND) -> Later<'_, Outline> {
        let w = w.0 as isize;
        self.ask(move |c| outline(c, HWND(w as *mut _)).unwrap_or_default())
    }
    /// Khởi động sẵn cho lần hỏi đầu khỏi chậm.
    pub fn warm(&self) {
        self.focused();
    }
}

fn spawn() -> Sender<Job> {
    let (tx, rx) = channel::<Job>();
    let _ = std::thread::Builder::new().name("uia".into()).stack_size(512 * 1024).spawn(move || {
        crate::com();
        let Ok(ui) = open() else { return };
        let Ok(cache) = cache(&ui) else { return };
        let walker = unsafe { ui.ControlViewWalker() }.ok();
        let c = Ctx { ui, cache, walker };
        while let Ok(job) = rx.recv() {
            job(&c);
        }
    });
    tx
}

/// Trình duyệt và ứng dụng viết bằng Electron chỉ mô tả nội dung bên trong khi thấy có trình đọc màn hình.
pub fn wake(w: HWND, how: u8) -> usize {
    unsafe extern "system" fn each(w: HWND, p: LPARAM) -> BOOL {
        let mut name = [0u16; 64];
        let n = unsafe { GetClassNameW(w, &mut name) } as usize;
        if String::from_utf16_lossy(&name[..n]) == "Chrome_RenderWidgetHostHWND" {
            unsafe { (*(p.0 as *mut Vec<HWND>)).push(w) };
        }
        true.into()
    }
    let mut v: Vec<HWND> = vec![];
    unsafe {
        let _ = EnumChildWindows(Some(w), Some(each), LPARAM(&raw mut v as isize));
        for h in &v {
            match how {
                0 => {}
                1 => {
                    SendMessageTimeoutW(*h, WM_GETOBJECT, WPARAM(0), LPARAM(1), SMTO_ABORTIFHUNG, 200, None);
                }
                _ => {
                    let mut p = std::ptr::null_mut();
                    if AccessibleObjectFromWindow(*h, OBJID_CLIENT.0 as u32, &IAccessible::IID, &mut p).is_ok() {
                        let a = IAccessible::from_raw(p);
                        println!("  tên: {:?}, số con: {:?}", a.get_accName(&VARIANT::from(0i32)), a.accChildCount());
                    }
                }
            }
        }
    }
    v.len()
}

fn at(c: &Ctx, x: i32, y: i32) -> Option<Element> {
    let el = unsafe { c.ui.ElementFromPointBuildCache(POINT { x, y }, &c.cache) }.ok()?;
    let first = read(&el);
    // Chữ và hình thường nằm trong nút. Đi lên vài cấp để lấy đúng cái nút.
    let (mut cur, mut found) = (el, first.clone());
    for _ in 0..4 {
        if found.as_ref().is_some_and(|f| f.role != Role::Other) {
            break;
        }
        let up = c.walker.as_ref().and_then(|w| unsafe { w.GetParentElementBuildCache(&cur, &c.cache) }.ok());
        let Some(up) = up else { break };
        found = read(&up);
        cur = up;
    }
    match found {
        Some(f) if f.role != Role::Other => {
            let name = if f.name.is_empty() { first.map(|e| e.name).unwrap_or_default() } else { f.name.clone() };
            Some(Element { name, ..f })
        }
        _ => first,
    }
}

fn outline(c: &Ctx, w: HWND) -> windows::core::Result<Outline> {
    unsafe {
        let root = c.ui.ElementFromHandle(w)?;
        let yes = |p, v: bool| c.ui.CreatePropertyCondition(p, &VARIANT::from(v));
        let cond = c
            .ui
            .CreateAndCondition(&yes(UIA_IsOffscreenPropertyId, false)?, &yes(UIA_IsControlElementPropertyId, true)?)?;
        let all = root.FindAllBuildCache(TreeScope_Subtree, &cond, &c.cache)?;
        let mut out = Outline::default();
        let mut biggest = 0i64;
        let mut bar = Rect::default();
        for i in 0..all.Length()?.min(1500) {
            let el = all.GetElement(i)?;
            let Some(e) = read(&el) else { continue };
            if e.rect.w < 3 || e.rect.h < 3 {
                continue;
            }
            let get = |p| el.GetCachedPropertyValue(p).ok();
            if get(UIA_ScrollVerticallyScrollablePropertyId).is_some_and(|v| bool::try_from(&v).unwrap_or(false)) {
                let size = e.rect.w as i64 * e.rect.h as i64;
                if size > biggest
                    && let Some(v) = get(UIA_ScrollVerticalScrollPercentPropertyId).and_then(|v| f64::try_from(&v).ok())
                {
                    biggest = size;
                    out.scroll = Some(v.clamp(0.0, 100.0) as u8);
                }
            }
            // Nút lên, xuống của thanh cuộn: đã có lệnh cuộn, kể ra chỉ thêm rối.
            if el.CachedControlType()? == UIA_ScrollBarControlTypeId {
                bar = e.rect;
            }
            let (x, y) = e.rect.center();
            if e.role == Role::Button && bar.contains(x, y) {
                continue;
            }
            if e.role != Role::Other && (!e.name.is_empty() || e.role == Role::Edit) && out.controls.len() < 400 {
                out.controls.push(e);
            }
        }
        Ok(out)
    }
}

fn open() -> windows::core::Result<IUIAutomation> {
    unsafe {
        let ui: IUIAutomation = CoCreateInstance(&CUIAutomation8, None, CLSCTX_INPROC_SERVER)
            .or_else(|_| CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER))?;
        if let Ok(u2) = ui.cast::<IUIAutomation2>() {
            let _ = u2.SetConnectionTimeout(300);
            let _ = u2.SetTransactionTimeout(1500);
        }
        Ok(ui)
    }
}

/// Lấy mọi thuộc tính cần dùng trong một lần hỏi.
fn cache(ui: &IUIAutomation) -> windows::core::Result<IUIAutomationCacheRequest> {
    unsafe {
        let c = ui.CreateCacheRequest()?;
        for p in [
            UIA_NamePropertyId,
            UIA_ControlTypePropertyId,
            UIA_BoundingRectanglePropertyId,
            UIA_IsPasswordPropertyId,
            UIA_IsEnabledPropertyId,
            UIA_ToggleToggleStatePropertyId,
            UIA_IsTogglePatternAvailablePropertyId,
            UIA_ScrollVerticallyScrollablePropertyId,
            UIA_ScrollVerticalScrollPercentPropertyId,
        ] {
            c.AddProperty(p)?;
        }
        Ok(c)
    }
}

/// Ô trong bảng tính hay lưới dữ liệu mà người dùng sửa được.
fn cell(e: &IUIAutomationElement) -> bool {
    unsafe {
        e.CachedControlType().is_ok_and(|t| t == UIA_DataItemControlTypeId)
            && e.GetCurrentPatternAs::<IUIAutomationValuePattern>(UIA_ValuePatternId)
                .and_then(|v| v.CurrentIsReadOnly())
                .is_ok_and(|ro| !ro.as_bool())
    }
}

fn read(e: &IUIAutomationElement) -> Option<Element> {
    unsafe {
        let ct = e.CachedControlType().ok()?;
        let flag = |p| e.GetCachedPropertyValue(p).ok().and_then(|v| bool::try_from(&v).ok()).unwrap_or(false);
        let toggles = flag(UIA_IsTogglePatternAvailablePropertyId);
        let on = toggles
            .then(|| e.GetCachedPropertyValue(UIA_ToggleToggleStatePropertyId).ok())
            .flatten()
            .and_then(|v| i32::try_from(&v).ok())
            .and_then(|v| match v {
                0 => Some(false),
                1 => Some(true),
                _ => None,
            });
        #[allow(non_upper_case_globals)]
        let role = match ct {
            _ if toggles => Role::Toggle,
            UIA_ButtonControlTypeId | UIA_SplitButtonControlTypeId | UIA_TabItemControlTypeId => Role::Button,
            UIA_HyperlinkControlTypeId => Role::Link,
            UIA_MenuItemControlTypeId => Role::MenuItem,
            UIA_ListItemControlTypeId | UIA_TreeItemControlTypeId | UIA_DataItemControlTypeId => Role::ListItem,
            UIA_CheckBoxControlTypeId | UIA_RadioButtonControlTypeId => Role::Toggle,
            UIA_EditControlTypeId | UIA_ComboBoxControlTypeId | UIA_DocumentControlTypeId => Role::Edit,
            _ => Role::Other,
        };
        Some(Element {
            name: e.CachedName().map(|n| n.display().to_string()).unwrap_or_default().chars().take(200).collect(),
            role,
            rect: e.CachedBoundingRectangle().map(crate::screen::rect).unwrap_or_default(),
            password: e.CachedIsPassword().is_ok_and(|b| b.as_bool()),
            on,
            disabled: e.CachedIsEnabled().is_ok_and(|b| !b.as_bool()),
        })
    }
}
