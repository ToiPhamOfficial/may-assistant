//! Nhật ký đơn giản. Ứng dụng quyết định ghi vào đâu; không đặt thì không ghi gì.

use std::sync::OnceLock;

type Sink = Box<dyn Fn(&str) + Send + Sync>;
static SINK: OnceLock<Sink> = OnceLock::new();

pub fn set(f: impl Fn(&str) + Send + Sync + 'static) {
    let _ = SINK.set(Box::new(f));
}

pub fn write(s: impl FnOnce() -> String) {
    if let Some(f) = SINK.get() {
        f(&s());
    }
}
