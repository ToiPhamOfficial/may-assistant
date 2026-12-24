//! Gọi thẳng máy chủ Google với một khóa sai. Cần mạng nên chỉ chạy khi gọi rõ ràng, CI có một bước riêng cho nó.

use may_core::gemini::{ApiError, Client};
use std::sync::{Arc, Mutex};

/// Google đáp "khóa không hợp lệ" nghĩa là kết nối an toàn đã thông và khóa gửi qua header đã tới nơi.
/// Nếu header không được đọc, câu trả lời sẽ là "không có khóa".
#[test]
#[ignore = "cần mạng"]
fn google_doc_duoc_khoa_trong_header() {
    let seen = Arc::new(Mutex::new(String::new()));
    let s = seen.clone();
    may_core::log::set(move |l| *s.lock().unwrap() += l);
    let r = Client::new("khoa-sai-de-kiem-thu", None, false).check();
    let said = seen.lock().unwrap().clone();
    println!("{r:?} | {said}");
    assert_eq!(r, Err(ApiError::Auth));
    assert!(said.contains("API key not valid"), "{said}");
}
