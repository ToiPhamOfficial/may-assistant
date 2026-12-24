//! Hỏi Windows xem dưới một điểm có gì: tên nút, loại, trạng thái công tắc, ô mật khẩu.

use may_core::policy::{Element, Role};
use std::sync::Mutex;
use std::sync::mpsc::{Receiver, Sender, channel};
use std::time::Duration;
use windows::Win32::Foundation::POINT;
use windows::Win32::System::Com::{CLSCTX_INPROC_SERVER, CoCreateInstance};
use windows::Win32::UI::Accessibility::*;
use windows::core::Interface;

enum Req {
    At(i32, i32),
    Focus,
}

type Job = (Req, Sender<Option<Element>>);

/// Chạy trên luồng riêng: ứng dụng bị treo cũng không làm Mây treo theo.
#[derive(Default)]
pub struct Uia(Mutex<Option<Sender<Job>>>);

const PATIENCE: Duration = Duration::from_millis(350);

impl Uia {
    fn ask(&self, r: Req) -> Option<Element> {
        let (tx, rx) = channel();
        {
            let mut g = self.0.lock().unwrap();
            if g.is_none() {
                *g = Some(spawn());
            }
            if g.as_ref()?.send((r, tx)).is_err() {
                *g = None;
                return None;
            }
        }
        match rx.recv_timeout(PATIENCE) {
            Ok(e) => e,
            Err(_) => {
                // Bỏ luồng đang kẹt, lần sau mở luồng mới.
                *self.0.lock().unwrap() = None;
                None
            }
        }
    }
    pub fn at(&self, x: i32, y: i32) -> Option<Element> {
        self.ask(Req::At(x, y))
    }
    pub fn focused(&self) -> Option<Element> {
        self.ask(Req::Focus)
    }
    /// Khởi động sẵn cho lần hỏi đầu khỏi chậm.
    pub fn warm(&self) {
        self.focused();
    }
}

fn spawn() -> Sender<Job> {
    let (tx, rx) = channel::<Job>();
    let _ = std::thread::Builder::new().name("uia".into()).stack_size(512 * 1024).spawn(move || run(rx));
    tx
}

fn run(rx: Receiver<Job>) {
    crate::com();
    let Ok(ui) = open() else { return };
    let Ok(cache) = cache(&ui) else { return };
    let walker = unsafe { ui.ControlViewWalker() }.ok();
    while let Ok((req, tx)) = rx.recv() {
        let el = unsafe {
            match req {
                Req::At(x, y) => ui.ElementFromPointBuildCache(POINT { x, y }, &cache),
                Req::Focus => ui.GetFocusedElementBuildCache(&cache),
            }
        };
        let out = el.ok().and_then(|el| {
            let first = read(&el);
            let Req::At(..) = req else { return first };
            // Chữ và hình thường nằm trong nút. Đi lên vài cấp để lấy đúng cái nút.
            let (mut cur, mut found) = (el, first.clone());
            for _ in 0..4 {
                if found.as_ref().is_some_and(|f| f.role != Role::Other) {
                    break;
                }
                let Some(up) = walker.as_ref().and_then(|w| unsafe { w.GetParentElementBuildCache(&cur, &cache) }.ok())
                else {
                    break;
                };
                found = read(&up);
                cur = up;
            }
            match found {
                Some(f) if f.role != Role::Other => {
                    let name =
                        if f.name.is_empty() { first.map(|e| e.name).unwrap_or_default() } else { f.name.clone() };
                    Some(Element { name, ..f })
                }
                _ => first,
            }
        });
        let _ = tx.send(out);
    }
}

fn open() -> windows::core::Result<IUIAutomation> {
    unsafe {
        let ui: IUIAutomation = CoCreateInstance(&CUIAutomation8, None, CLSCTX_INPROC_SERVER)
            .or_else(|_| CoCreateInstance(&CUIAutomation, None, CLSCTX_INPROC_SERVER))?;
        if let Ok(u2) = ui.cast::<IUIAutomation2>() {
            let _ = u2.SetConnectionTimeout(300);
            let _ = u2.SetTransactionTimeout(300);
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
            UIA_ToggleToggleStatePropertyId,
            UIA_IsTogglePatternAvailablePropertyId,
        ] {
            c.AddProperty(p)?;
        }
        Ok(c)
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
        })
    }
}
