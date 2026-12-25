//! Hủy việc đang chạy và chờ người dùng nói xong.

use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Condvar, Mutex};
use std::time::{Duration, Instant};

#[derive(Clone, Default)]
pub struct Cancel(Arc<AtomicBool>);

impl Cancel {
    pub fn cancel(&self) {
        self.0.store(true, Ordering::Release);
    }
    pub fn is(&self) -> bool {
        self.0.load(Ordering::Acquire)
    }
    /// Ngủ nhưng thức dậy sớm nếu bị hủy. Trả về `false` khi đã bị hủy.
    pub fn sleep(&self, d: Duration) -> bool {
        let end = Instant::now() + d;
        while !self.is() {
            let left = end.saturating_duration_since(Instant::now());
            if left.is_zero() {
                return true;
            }
            std::thread::sleep(left.min(Duration::from_millis(15)));
        }
        false
    }
}

/// Cổng chắn: gọi AI trước khi người dùng nói xong, nhưng chỉ được động tay khi cổng mở.
#[derive(Clone, Default)]
pub struct Gate(Arc<(Mutex<bool>, Condvar)>);

impl Gate {
    pub fn opened() -> Gate {
        let g = Gate::default();
        g.open();
        g
    }
    pub fn open(&self) {
        *self.0.0.lock().unwrap() = true;
        self.0.1.notify_all();
    }
    pub fn is_open(&self) -> bool {
        *self.0.0.lock().unwrap()
    }
    /// Đợi cổng mở. Trả về `false` khi việc bị hủy.
    pub fn wait(&self, c: &Cancel) -> bool {
        let mut g = self.0.0.lock().unwrap();
        while !*g {
            if c.is() {
                return false;
            }
            g = self.0.1.wait_timeout(g, Duration::from_millis(20)).unwrap().0;
        }
        !c.is()
    }
}
