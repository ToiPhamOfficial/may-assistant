# Mây ☁️

Trợ lý điều khiển máy tính Windows bằng lời nói hoặc chữ. Bạn nói "mở Notepad ghi danh sách đi chợ", Mây nhìn màn hình rồi tự làm, bạn không cần chạm chuột.

![Mây đang viết vào Notepad](docs/anh/windows-lam-viec.jpg)

**[Tải May.exe](https://github.com/ToiPhamOfficial/may-assistant/releases/latest)** · [Hướng dẫn](docs/HUONG-DAN.md) · [Phân tích chức năng](docs/SPEC.md) · [Kế hoạch](docs/PLAN.md)

- **0đ.** Dùng khóa Gemini miễn phí của chính bạn. Không có máy chủ riêng. Ảnh màn hình đi thẳng tới Google, và ở gói miễn phí Google có thể dùng chúng để cải thiện sản phẩm ([chi tiết](docs/HUONG-DAN.md#riêng-tư)).
- **Nhẹ.** Một tệp khoảng 3 MB viết bằng Rust, tự vẽ giao diện, không nhúng trình duyệt.
- **Nhanh.** Lệnh từ AI về tới đâu làm tới đó, không đợi hết câu trả lời.
- **Biết hỏi.** Gửi, xóa, mua, đăng đều hỏi trước. Nhấn Esc hai lần là dừng.
- **Dạy được.** Hỏi "làm sao để..." thì Mây khoanh, vẽ mũi tên lên màn hình thay vì làm hộ.

| Hỏi trước việc rủi ro | Dạy bằng hình vẽ trên màn hình |
| --- | --- |
| ![Mây hỏi trước khi làm](docs/anh/windows-hoi-truoc.jpg) | ![Mây khoanh và vẽ mũi tên](docs/anh/windows-day.jpg) |

![Bé Mây ở các trạng thái](docs/anh/may.png)

## Tự biên dịch

Cần Rust và Visual Studio Build Tools.

```bash
cargo build --release -p may
```

| Gói | Việc |
| --- | --- |
| `may-core` | Động cơ, kết nối Gemini, hàng rào an toàn, lệnh nhanh, nhận biết tiếng nói. Không phụ thuộc hệ điều hành |
| `may-ui` | Bé Mây và toàn bộ giao diện, vẽ bằng CPU |
| `may-win` | Chụp màn hình, chuột phím, UI Automation, âm thanh |
| `may` | Ứng dụng May.exe |
| `may-sim` | Chạy động cơ thật trên màn hình Linux để đo đạc |

Mã nguồn theo giấy phép MIT. Phông [Be Vietnam Pro](https://github.com/bettergui/BeVietnamPro) theo giấy phép OFL.

Mây là dự án độc lập, không liên quan tới OpenAI hay Google.
