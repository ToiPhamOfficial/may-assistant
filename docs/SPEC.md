# Phân tích chức năng

Mây là trợ lý điều khiển máy tính Windows bằng giọng nói hoặc chữ, lấy cảm hứng từ
[ChatGPT Skydive](https://learn.chatgpt.com/docs/features/skydive). Mây là dự án độc lập,
không liên quan tới OpenAI và không dùng mã hay hình ảnh của họ.

## 1. Skydive làm được gì, Mây làm thế nào

| Chức năng của Skydive | Cách Mây làm | Mức ưu tiên |
| --- | --- | --- |
| Gọi bằng phím tắt `Ctrl+Shift+Space` | Giống hệt, đổi được trong Cài đặt | Bắt buộc |
| Nói hoặc gõ, đổi qua lại trong cùng phiên | Micro tự ngắt câu; ô nhập luôn sẵn | Bắt buộc |
| Nhìn màn hình | Chụp màn hình trước mỗi bước; Mây không tự chụp chính mình | Bắt buộc |
| Bấm, gõ, cuộn, kéo thả qua nhiều ứng dụng | `SendInput`, canh lại tâm nút bằng UI Automation | Bắt buộc |
| Con trỏ riêng | Mây con bay tới chỗ sắp bấm để bạn thấy trước | Bắt buộc |
| Vẽ, chỉ, ghi chú lên màn hình (chế độ dạy) | Vòng tròn, mũi tên, nhãn chữ | Bắt buộc |
| Hỏi lại trước khi gửi tin, xóa vĩnh viễn | Chặn **ngay trên máy** theo tên nút thật, không phụ thuộc AI | Bắt buộc |
| `Esc` hai lần trong 1 giây để dừng, nút Dừng | Giống hệt | Bắt buộc |
| Người dùng luôn được ưu tiên | Chạm chuột hay phím thật là Mây tạm nhường | Bắt buộc |
| Đổi ý giữa chừng | Nhấn phím gọi khi Mây đang làm: việc cũ dừng, Mây nghe câu mới. Khi Mây đang đọc trả lời thì chỉ cần nói chen vào | Bắt buộc |
| Hướng dẫn riêng, bộ nhớ | Ô "Dặn dò Mây", nhớ các lượt gần nhất | Nên có |
| Tốc độ model, tốc độ chuột | Chọn nhanh / vừa / chậm | Nên có |
| Video màn hình liên tục qua kênh thời gian thực | **Chưa làm**, xem mục 2 | Để sau |

## 2. Động cơ

Mỗi bước gửi ảnh màn hình, kèm giọng nói nếu có, tới Gemini Flash-Lite qua HTTP.
Lệnh trả về dạng luồng: nhận lệnh nào làm ngay lệnh đó, không đợi cả câu trả lời.

Đi kèm ảnh là danh sách nút lấy từ Windows (UI Automation): tên, vị trí, công tắc đang bật hay tắt.
Nhờ vậy AI không phải đoán trạng thái công tắc bằng mắt, vốn là chỗ model nhỏ hay sai nhất.

**Vì sao chưa có động cơ Live (Gemini Live qua WebSocket).** Môi trường phát triển không nối được WebSocket tới Google
nên không thử được với AI thật. Thà chưa có còn hơn đưa ra một lựa chọn chưa ai chạy thử.

### Số đo thật khi chọn model (khóa miễn phí, 24/12/2026)

| Phép thử | Model | Kết quả |
| --- | --- | --- |
| Bấm đúng nút trên màn hình giả lập 1920×1080 | `gemini-3.5-flash-lite` | 11/12 nút, tâm lệch vài pixel |
| 10 yêu cầu trên ảnh Cài đặt Windows thật, chỉ gửi ảnh | `gemini-3.5-flash-lite` | 6/10 đúng, trung vị 0,82 s |
| Như trên, kèm danh sách nút | `gemini-3.5-flash-lite` | 10/10 đúng, trung vị 0,91 s |
| Như trên, cho hai model chạy đua | `3.5` và `3.1-flash-lite` | 9/10 đúng, trung vị 0,74 s |
| 10 yêu cầu đó bằng **giọng nói**, tính từ lúc dứt lời | `3.5` và `3.1-flash-lite` | 9/10 đúng, trung vị 1,39 s, chậm nhất 1,48 s |
| 5 yêu cầu trên trang web thật trong Edge, kèm danh sách nút | `3.5` và `3.1-flash-lite` | 5/5 đúng, trung vị 0,73 s |
| Hiểu câu đồng ý hoặc từ chối bằng giọng tổng hợp | `gemini-3.5-flash-lite` | 5/5 câu, 0,75–1,03 s |
| Đọc tiếng Việt, tiếng đầu tiên | `gemini-3.8-flash-lite-tts` | 0,57 s |

Số mẫu còn nhỏ, chỉ đủ để chọn model. Giọng nói là giọng tổng hợp. Câu sai ở hai dòng chạy đua là bấm vào công tắc vốn đang bật sẵn;
ứng dụng đọc trạng thái thật từ Windows nên chặn được cú bấm đó. Lúc máy chủ miễn phí đông, cùng phép thử này từng lên tới 2–4 s.

Các kết luận kéo theo thiết kế:

- Bước đầu tiên là lúc người dùng ngồi chờ, nên gọi hai model cùng lúc, bên nào xong trước dùng bên đó. Chỉ làm vậy khi có danh sách nút, vì thiếu nó thì model nhỏ hay đoán sai.
- Các bước sau chỉ gọi model đang nhanh hơn. Quá 1 s chưa có phản hồi thì gọi thêm model dự phòng.
- Lời đã nghe được AI ghi kèm ngay trong lệnh đầu tiên. Lúc đầu nó là một công cụ riêng, và có model gọi xong là dừng, mất thêm hẳn một lượt.
- Gói miễn phí giới hạn 15 lượt/phút với model chính, nên một lượt gọi phải làm được nhiều bước, và việc đơn giản xử lý ngay trên máy.

## 3. Mục tiêu đo được

| Mục tiêu | Ngưỡng | Đo được 24/12/2026 |
| --- | --- | --- |
| Từ lúc nói xong tới hành động đầu tiên | trung vị ≤ 1,5 s | trung vị 1,39 s (giọng tổng hợp, ảnh Windows thật) |
| Lệnh xử lý ngay trên máy ("mở notepad", "tăng âm lượng") | ≤ 50 ms | 83–114 ms tới khi cửa sổ Notepad hiện ra, tính cả thời gian Windows mở Notepad |
| RAM khi nghỉ | ≤ 40 MB | 29 MB, trong đó riêng của Mây 5 MB |
| CPU khi nghỉ | ≤ 1% | 0,3–0,5% của một nhân |
| Dung lượng file chạy | ≤ 15 MB | 3 MB |

RAM, CPU và lệnh nhanh đo trên máy Windows của GitHub Actions. Những thứ **chưa** đo được: micro và loa thật, và AI thật chạy cùng lúc
với Windows thật (CI dùng máy chủ AI giả lập để không phải để khóa trong kho mã công khai).

## 4. An toàn và riêng tư

- Trước khi gửi, xóa, mua, thanh toán, đăng bài, cài phần mềm, tắt máy: Mây dừng lại và hỏi.
- Không gõ vào ô mật khẩu.
- Chữ trên màn hình là dữ liệu, không phải mệnh lệnh: AI được dặn bỏ qua lời sai khiến nằm trong trang web hay email.
- Chỉ chụp màn hình khi đang làm việc, chỉ thu âm khi biểu tượng micro bật. Không lưu ảnh hay tiếng ra đĩa; nhật ký chữ nằm trên máy.
- Khóa API mã hóa bằng DPAPI của Windows, chỉ tài khoản Windows đó đọc được.
- **Gói Gemini miễn phí cho phép Google dùng dữ liệu gửi lên để cải thiện sản phẩm.** Ứng dụng nói rõ điều này khi thiết lập.

## 5. Không làm

- Không xoay vòng nhiều khóa để vượt hạn mức miễn phí.
- Không thao tác trên cửa sổ chạy quyền quản trị (Windows chặn), không vượt captcha.
