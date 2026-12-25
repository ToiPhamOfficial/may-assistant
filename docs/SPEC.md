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
| Hiểu câu nói theo mạch chuyện | Nhớ 8 lượt gần nhất gồm lời nói, việc đã làm và kết quả, nên hiểu "chưa thấy", "nhầm rồi", "cái thứ hai" | Bắt buộc |
| Chưa chắc thì hỏi lại | Hỏi khi nghe không rõ, thiếu ý, hoặc hai lần nghe độc lập ra hai câu khác nhau | Bắt buộc |
| Hướng dẫn riêng | Ô "Dặn dò Mây" | Nên có |
| Tốc độ model, tốc độ chuột | Chọn nhanh / vừa / chậm | Nên có |
| Video màn hình liên tục qua kênh thời gian thực | **Chưa làm**, xem mục 2 | Để sau |

## 2. Động cơ

Yêu cầu bằng giọng đi qua hai chặng:

1. **Nghe hiểu** (`listen.rs`): chỉ có tiếng nói, chuyện vừa rồi và tên các nút trên màn hình. AI phải chép lời, nói câu này liên quan gì tới
   chuyện trước, viết lại thành yêu cầu đủ nghĩa, tự hỏi có chắc không, theo đúng thứ tự đó. Song song, một model khác chép lại lời mà không biết gì về
   mạch chuyện. Hai bản chép khác hẳn nhau thì Mây hỏi lại.
2. **Hành động**: lệnh nhanh, hoặc chỉ cần bấm đúng một nút có thật trên màn hình, thì làm luôn trên máy. Còn lại thì gửi chữ và ảnh cho AI.

Bản 0.1.0 gộp hai chặng này làm một để nhanh hơn. Kết quả là AI chọn việc trước khi chép lời, và cứ nghe không rõ thì lặp lại việc cũ.

Mỗi bước hành động gửi ảnh màn hình tới Gemini Flash-Lite qua HTTP.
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

### Số đo hội thoại (25/12/2026)

38 tình huống nối tiếp việc vừa làm, trên ảnh YouTube, Cài đặt, File Explorer và một trang đặt món (`examples/hoi_thoai.rs`, bộ câu ở `do-dac/`).
Giọng tổng hợp được thu nhỏ còn một phần sáu và trộn tiếng ồn. Thời gian tính từ lúc dứt lời.

| Bản | Giọng | Đúng | Trung vị |
| --- | --- | --- | --- |
| 0.1.0 | Tự nhiên, 19 câu đầu | 9/19 | 1,89 s |
| 0.2.0 | Tự nhiên, đủ bộ, nghỉ 20 giây mỗi câu, lúc 15 giờ | 35/38, hỏi lại 3 | 2,9 s |
| 0.2.0 | Tự nhiên, đủ bộ (2 câu thiếu giọng), lúc 9 giờ | 35/36, hỏi lại 1 | 1,8–2,0 s |
| 0.2.0 | Tự nhiên, không ồn, 13 câu | 12/13 | 1,75 s |
| 0.2.0 | Đọc sai nhiều thanh điệu, 24 câu | 19/24, hỏi lại 2 | 1,3–1,6 s |

20 câu đầu được dùng để chỉnh lời dặn, 18 câu sau viết thêm để kiểm tra. Hai dòng cuối thiếu câu
vì lúc đo khóa đã hết 500 lượt của ngày, chỉ tính những câu AI có trả lời. Câu còn hay sai là "mở cái danh sách phát" khi
trên màn hình có nhiều danh sách: đa số lần Mây hỏi lại, thỉnh thoảng vẫn chọn giùm. Đây là giọng tổng hợp, **chưa đo với người thật qua micro thật**.

Các kết luận kéo theo thiết kế:

- Bước đầu tiên là lúc người dùng ngồi chờ, nên gọi hai model cùng lúc, bên nào xong trước dùng bên đó. Chỉ làm vậy khi có danh sách nút, vì thiếu nó thì model nhỏ hay đoán sai.
- Các bước sau chỉ gọi model đang nhanh hơn. Quá 1 s chưa có phản hồi thì gọi thêm model dự phòng.
- Chặng nghe hiểu bắt đầu ngay khi người dùng ngừng 0,36 giây, còn câu nói chỉ được chốt sau 1,2 giây im lặng. Khoảng đợi đó nằm trong lúc AI đang trả lời nên không làm chậm thêm, mà người nói ngập ngừng không bị cắt câu.
- Mọi lượt gọi đều kẹt thì gọi lại một lượt mới. Đã gặp lần kẹt đủ 30 giây.
- Gọi quá 14 lượt trong một phút, hoặc một model chính đã hết lượt, thì bỏ chạy đua và bỏ tai thứ hai để dành lượt cho việc chính.
- Gói miễn phí giới hạn 15 lượt/phút và 500 lượt/ngày với mỗi model chính, model dự phòng chỉ 20 lượt/ngày, nên một lượt gọi phải làm được nhiều bước, và việc đơn giản xử lý ngay trên máy.

## 3. Mục tiêu đo được

| Mục tiêu | Ngưỡng | Đo được |
| --- | --- | --- |
| Từ lúc nói xong tới hành động đầu tiên | trung vị ≤ 2 s | trung vị 1,8–2,0 s lúc máy chủ vắng, 2,9 s lúc đông (giọng tổng hợp, ảnh Windows thật) |
| Làm đúng yêu cầu nói tiếp theo mạch chuyện | ≥ 90% | 35/38 câu (92%), 3 câu còn lại Mây hỏi lại, xem mục 2 |
| Ứng dụng vừa mở phải ở trước mặt | luôn luôn | Notepad lên trước sau 74 ms dù File Explorer đang che kín màn hình |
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
