//! Chuột và bàn phím qua SendInput.

use may_core::action::{Button, Dir};
use may_core::keys::{Combo, Key};
use std::thread::sleep;
use std::time::Duration;
use windows::Win32::UI::Input::KeyboardAndMouse::*;
use windows::Win32::UI::WindowsAndMessaging::*;

/// Dấu riêng gắn vào mọi thao tác của Mây để phân biệt với thao tác thật của người dùng.
pub const MARK: usize = 0x4D41_5931;

fn ms(n: u64) {
    sleep(Duration::from_millis(n));
}

fn send(list: &[INPUT]) -> Result<(), String> {
    if list.is_empty() {
        return Ok(());
    }
    let n = unsafe { SendInput(list, size_of::<INPUT>() as i32) };
    if n as usize == list.len() {
        Ok(())
    } else {
        // Hay gặp nhất: cửa sổ đang dùng chạy bằng quyền quản trị viên.
        Err("Windows chặn thao tác này, có thể cửa sổ đang mở bằng quyền quản trị viên".into())
    }
}

/// Không di chuyển gì cả, chỉ để Windows biết Mây là chương trình vừa thao tác.
pub fn nudge() -> Result<(), String> {
    send(&[mouse(MOUSEEVENTF_MOVE, 0, 0, 0)])
}

fn mouse(flags: MOUSE_EVENT_FLAGS, dx: i32, dy: i32, data: i32) -> INPUT {
    INPUT {
        r#type: INPUT_MOUSE,
        Anonymous: INPUT_0 {
            mi: MOUSEINPUT { dx, dy, mouseData: data as u32, dwFlags: flags, time: 0, dwExtraInfo: MARK },
        },
    }
}

fn key(vk: u16, scan: u16, flags: KEYBD_EVENT_FLAGS) -> INPUT {
    INPUT {
        r#type: INPUT_KEYBOARD,
        Anonymous: INPUT_0 {
            ki: KEYBDINPUT { wVk: VIRTUAL_KEY(vk), wScan: scan, dwFlags: flags, time: 0, dwExtraInfo: MARK },
        },
    }
}

/// Đưa con trỏ tới pixel thật, đúng trên mọi màn hình.
pub fn move_to(x: i32, y: i32) -> Result<(), String> {
    let (vx, vy, vw, vh) = unsafe {
        (
            GetSystemMetrics(SM_XVIRTUALSCREEN),
            GetSystemMetrics(SM_YVIRTUALSCREEN),
            GetSystemMetrics(SM_CXVIRTUALSCREEN).max(1),
            GetSystemMetrics(SM_CYVIRTUALSCREEN).max(1),
        )
    };
    let norm = |v: i32, o: i32, n: i32| (((v - o) as i64 * 65536 + 32768) / n as i64) as i32;
    send(&[mouse(
        MOUSEEVENTF_MOVE | MOUSEEVENTF_ABSOLUTE | MOUSEEVENTF_VIRTUALDESK,
        norm(x, vx, vw),
        norm(y, vy, vh),
        0,
    )])
}

fn button(b: Button) -> (MOUSE_EVENT_FLAGS, MOUSE_EVENT_FLAGS) {
    // Người thuận tay trái đảo nút chuột thì "trái" của họ nằm ở nút phải.
    let swap = unsafe { GetSystemMetrics(SM_SWAPBUTTON) } != 0;
    let l = (MOUSEEVENTF_LEFTDOWN, MOUSEEVENTF_LEFTUP);
    let r = (MOUSEEVENTF_RIGHTDOWN, MOUSEEVENTF_RIGHTUP);
    match (b, swap) {
        (Button::Middle, _) => (MOUSEEVENTF_MIDDLEDOWN, MOUSEEVENTF_MIDDLEUP),
        (Button::Left, false) | (Button::Right, true) => l,
        _ => r,
    }
}

pub fn click(x: i32, y: i32, b: Button, count: u8) -> Result<(), String> {
    free_modifiers()?;
    move_to(x, y)?;
    ms(12);
    let (down, up) = button(b);
    for i in 0..count.max(1) {
        if i > 0 {
            ms(35);
        }
        send(&[mouse(down, 0, 0, 0)])?;
        ms(14);
        send(&[mouse(up, 0, 0, 0)])?;
    }
    Ok(())
}

pub fn drag(from: (i32, i32), to: (i32, i32)) -> Result<(), String> {
    free_modifiers()?;
    move_to(from.0, from.1)?;
    ms(40);
    let (down, up) = button(Button::Left);
    send(&[mouse(down, 0, 0, 0)])?;
    ms(70);
    const N: i32 = 18;
    let mut moved = Ok(());
    for i in 1..=N {
        moved = move_to(from.0 + (to.0 - from.0) * i / N, from.1 + (to.1 - from.1) * i / N);
        ms(11);
    }
    ms(70);
    // Luôn thả nút chuột, kể cả khi di chuyển bị chặn giữa chừng.
    send(&[mouse(up, 0, 0, 0)])?;
    moved
}

pub fn scroll(x: i32, y: i32, dir: Dir, amount: u8) -> Result<(), String> {
    free_modifiers()?;
    move_to(x, y)?;
    ms(12);
    let (flag, step) = match dir {
        Dir::Up => (MOUSEEVENTF_WHEEL, 120),
        Dir::Down => (MOUSEEVENTF_WHEEL, -120),
        Dir::Left => (MOUSEEVENTF_HWHEEL, -120),
        Dir::Right => (MOUSEEVENTF_HWHEEL, 120),
    };
    for _ in 0..amount.clamp(1, 30) {
        send(&[mouse(flag, 0, 0, step)])?;
        ms(9);
    }
    Ok(())
}

/// Nhả các phím bổ trợ người dùng còn đang giữ, ví dụ vừa bấm phím gọi Mây.
pub fn free_modifiers() -> Result<(), String> {
    let mut list = vec![];
    for vk in [VK_LCONTROL, VK_RCONTROL, VK_LSHIFT, VK_RSHIFT, VK_LMENU, VK_RMENU, VK_LWIN, VK_RWIN] {
        if unsafe { GetAsyncKeyState(vk.0 as i32) } < 0 {
            list.push(tap(vk.0, true));
        }
    }
    send(&list)
}

fn extended(vk: u16) -> bool {
    use windows::Win32::UI::Input::KeyboardAndMouse as k;
    [
        k::VK_LEFT,
        k::VK_RIGHT,
        k::VK_UP,
        k::VK_DOWN,
        k::VK_HOME,
        k::VK_END,
        k::VK_PRIOR,
        k::VK_NEXT,
        k::VK_INSERT,
        k::VK_DELETE,
        k::VK_LWIN,
        k::VK_RWIN,
        k::VK_RCONTROL,
        k::VK_RMENU,
        k::VK_APPS,
        k::VK_SNAPSHOT,
        k::VK_DIVIDE,
        k::VK_VOLUME_UP,
        k::VK_VOLUME_DOWN,
        k::VK_VOLUME_MUTE,
        k::VK_MEDIA_PLAY_PAUSE,
        k::VK_MEDIA_NEXT_TRACK,
        k::VK_MEDIA_PREV_TRACK,
    ]
    .contains(&VIRTUAL_KEY(vk))
}

fn tap(vk: u16, up: bool) -> INPUT {
    let scan = unsafe { MapVirtualKeyW(vk as u32, MAPVK_VK_TO_VSC) } as u16;
    let mut f = KEYBD_EVENT_FLAGS(0);
    if extended(vk) {
        f |= KEYEVENTF_EXTENDEDKEY;
    }
    if up {
        f |= KEYEVENTF_KEYUP;
    }
    key(vk, scan, f)
}

/// Mã phím ảo, kèm việc có cần giữ Shift để ra đúng ký hiệu không.
pub fn vk(k: Key) -> Option<(u16, bool)> {
    let v = match k {
        Key::Ctrl => VK_LCONTROL,
        Key::Shift => VK_LSHIFT,
        Key::Alt => VK_LMENU,
        Key::Win => VK_LWIN,
        Key::Enter => VK_RETURN,
        Key::Esc => VK_ESCAPE,
        Key::Tab => VK_TAB,
        Key::Space => VK_SPACE,
        Key::Backspace => VK_BACK,
        Key::Delete => VK_DELETE,
        Key::Insert => VK_INSERT,
        Key::Home => VK_HOME,
        Key::End => VK_END,
        Key::PageUp => VK_PRIOR,
        Key::PageDown => VK_NEXT,
        Key::Up => VK_UP,
        Key::Down => VK_DOWN,
        Key::Left => VK_LEFT,
        Key::Right => VK_RIGHT,
        Key::PrintScreen => VK_SNAPSHOT,
        Key::Menu => VK_APPS,
        Key::CapsLock => VK_CAPITAL,
        Key::VolumeUp => VK_VOLUME_UP,
        Key::VolumeDown => VK_VOLUME_DOWN,
        Key::VolumeMute => VK_VOLUME_MUTE,
        Key::MediaPlay => VK_MEDIA_PLAY_PAUSE,
        Key::MediaNext => VK_MEDIA_NEXT_TRACK,
        Key::MediaPrev => VK_MEDIA_PREV_TRACK,
        Key::F(n) => VIRTUAL_KEY(VK_F1.0 + n as u16 - 1),
        Key::Char(c) if c.is_ascii_alphanumeric() => VIRTUAL_KEY(c.to_ascii_uppercase() as u16),
        Key::Char(c) => {
            let mut b = [0u16; 2];
            let r = unsafe { VkKeyScanW(c.encode_utf16(&mut b)[0]) };
            if r == -1 {
                return None;
            }
            return Some(((r & 0xFF) as u16, r & 0x100 != 0));
        }
    };
    Some((v.0, false))
}

pub fn keys(c: &Combo, times: u8) -> Result<(), String> {
    free_modifiers()?;
    let mut codes = vec![];
    for k in &c.0 {
        let (v, shift) = vk(*k).ok_or("bàn phím hiện tại không có phím này")?;
        if shift && !c.has(Key::Shift) {
            codes.insert(0, VK_LSHIFT.0);
        }
        codes.push(v);
    }
    let press: Vec<INPUT> =
        codes.iter().map(|v| tap(*v, false)).chain(codes.iter().rev().map(|v| tap(*v, true))).collect();
    for i in 0..times.clamp(1, 50) {
        if i > 0 {
            ms(22);
        }
        send(&press)?;
    }
    Ok(())
}

/// Gõ chữ bằng mã Unicode nên không phụ thuộc bộ gõ hay ngôn ngữ bàn phím.
pub fn text(s: &str, clear: bool, stop: impl Fn() -> bool) -> Result<(), String> {
    free_modifiers()?;
    if clear {
        keys(&Combo(vec![Key::Ctrl, Key::Char('a')]), 1)?;
        ms(30);
        if s.is_empty() {
            return keys(&Combo(vec![Key::Delete]), 1);
        }
    }
    let mut list = vec![];
    let mut n = 0;
    for c in s.replace("\r\n", "\n").chars() {
        match c {
            '\n' | '\r' => list.extend([tap(VK_RETURN.0, false), tap(VK_RETURN.0, true)]),
            '\t' => list.extend([tap(VK_TAB.0, false), tap(VK_TAB.0, true)]),
            _ => {
                let mut b = [0u16; 2];
                for u in c.encode_utf16(&mut b) {
                    list.push(key(0, *u, KEYEVENTF_UNICODE));
                    list.push(key(0, *u, KEYEVENTF_UNICODE | KEYEVENTF_KEYUP));
                }
            }
        }
        n += 1;
        // Chia nhỏ để ứng dụng chậm không rơi chữ, và để dừng được giữa chừng.
        if n % 12 == 0 {
            send(&std::mem::take(&mut list))?;
            if stop() {
                return Err("đã dừng".into());
            }
            ms(7);
        }
    }
    send(&list)
}
