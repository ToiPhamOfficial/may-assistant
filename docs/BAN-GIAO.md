# Bàn giao

Dành cho người, hoặc phiên Claude, làm tiếp dự án mà không có mặt từ đầu. Viết ngày 25/12/2026, lúc vừa phát hành 0.2.0.

> Bản này cùng bộ đo `do-dac/` đang nằm ở nhánh tạm `tam/ban-giao`, chưa merge vào `main`. Mã của May.exe trên hai nhánh giống hệt nhau.

## 1. Đang ở đâu

Bản 0.2.0 đã phát hành. `main` luôn chạy được, CI xanh trên Linux và Windows.

Người dùng thử 0.1.0 chấm "khá", tốc độ chấp nhận được, nhưng chê hai điểm: phải nói thật rõ Mây mới hiểu, và Mây hay làm sai nội dung yêu cầu.
0.2.0 sửa hai điểm đó. **Chưa ai xác nhận bản 0.2.0 với micro và giọng người thật.** Đó là việc đầu tiên cần làm.

Mục tiêu người dùng đặt ra: 0đ, viết bằng Rust, nhẹ, giao diện đẹp, bé bot dễ thương, làm đúng trên 90% yêu cầu, độ trễ ngang Skydive hoặc chậm hơn chút.

| Cần biết | Đọc |
| --- | --- |
| Mây làm được gì, vì sao thiết kế như vậy, số đo | [SPEC.md](SPEC.md) |
| Kiến trúc các gói, quy trình PR | [PLAN.md](PLAN.md) |
| Cách dùng | [HUONG-DAN.md](HUONG-DAN.md) |
| Ghi chú hiện trên trang phát hành | [PHAT-HANH.md](PHAT-HANH.md) |

## 2. Bắt đầu

Trên Linux, chạy được lõi, giao diện và các phép đo:

```bash
sudo apt-get install -y libssl-dev pkg-config
```

```bash
cargo fmt --all --check && cargo clippy --workspace --all-targets -- -D warnings && cargo test --workspace
```

`may-win` và `may` trên Linux gần như rỗng vì mã bên trong chỉ dành cho Windows. Muốn bắt lỗi biên dịch của chúng mà không đợi CI thì cài
[`cargo-xwin`](https://github.com/rust-cross/cargo-xwin) và `clang`, rồi:

```bash
cargo xwin clippy --target x86_64-pc-windows-msvc -p may -p may-win --all-targets -- -D warnings
```

Chạy thật trên Windows thì chỉ có CI: nó mở Notepad, Cài đặt, Edge trên máy ảo rồi điều khiển bằng đúng mã của May.exe, với máy chủ AI giả lập.
Test Windows nằm ở `crates/may-win/tests/that.rs` và `crates/may/tests/ung_dung.rs`.

## 3. Một câu nói đi qua đâu

| Bước | Ở đâu |
| --- | --- |
| Micro, nhận biết lúc nói và lúc im | `may-win/src/audio.rs`, `may-core/src/vad.rs` |
| Bắt đầu xử lý khi ngừng 0,36 giây, chốt câu sau 1,2 giây im lặng (`Gate`) | `may/src/app.rs`, `may-core/src/cancel.rs` |
| Nghe hiểu: chép lời, nối với chuyện trước, tự hỏi có chắc không | `may-core/src/listen.rs` |
| Tai thứ hai: model khác chép lại độc lập, khác hẳn thì hỏi lại | `SecondEar` trong `listen.rs` |
| Im lặng, hỏi lại, lệnh nhanh, hay bấm thẳng một nút | `answer_now`, `one_press` trong `may-core/src/engine.rs` |
| Còn lại: gửi chữ, ảnh màn hình và danh sách nút cho AI, nhận lệnh nào làm lệnh đó | `drive` trong `engine.rs` |
| Hỏi trước khi gửi, xóa, mua | `may-core/src/policy.rs`, gọi từ `Turn::act` |
| Chọn model, chạy đua, gọi lại khi kẹt, tiết kiệm lượt | `may-core/src/gemini.rs` |
| Chuột, phím, mở ứng dụng, đưa cửa sổ lên trước | `may-win/src/{input,apps,wins,desk}.rs` |

Mọi thao tác lên máy đều qua `Turn::act`. Thêm đường làm việc mới thì cũng phải đi qua đó, nếu không sẽ bỏ qua hàng rào an toàn.

## 4. Đo với AI thật

Lấy khóa miễn phí riêng ở [Google AI Studio](https://aistudio.google.com/apikey) và để trong biến `GEMINI_API_KEY`. Đừng xin khóa của người khác,
đừng dán khóa vào chat, đừng ghi vào tệp trong kho mã. CI chặn commit có khóa.

Trên Claude Code bản web, lưu khóa vào mục Network secrets của môi trường: máy `generativelanguage.googleapis.com`, header `x-goog-api-key`.
Khi đó `GEMINI_API_KEY` chỉ cần một chữ bất kỳ, proxy sẽ thay bằng khóa thật. Nếu proxy ghi đè header mà khóa vẫn bị từ chối thì đặt
`MAY_KEY_IN_QUERY=1` để gửi khóa thật qua địa chỉ.

### Hội thoại nối tiếp

`do-dac/` có 38 tình huống (`tinh-huong.json` 20 câu, `tinh-huong-2.json` 18 câu), ảnh màn hình, danh sách nút và giọng nói đã tổng hợp sẵn.

```bash
NGHI=20 cargo run -p may-core --example hoi_thoai -- do-dac do-dac/tinh-huong.json on
```

| Tùy chọn | Ý nghĩa |
| --- | --- |
| `on` ở cuối | Thu nhỏ giọng còn một phần sáu và trộn tiếng ồn. Bỏ đi là giọng sạch, thay bằng `go` là gõ chữ |
| `NGHI=20` | Số giây nghỉ giữa hai câu, mặc định 5. Dưới 20 thì Mây hay phải bỏ tai thứ hai để tiết kiệm lượt, kết quả không giống lúc dùng thật |
| `CAU=3,7` | Chỉ chạy các câu đó |
| `PHAN=0/3` | Chỉ chạy một phần ba bộ câu |
| `KY=1` | In mọi điều AI trả lời |

Trong mỗi tình huống, `truoc` là những việc vừa làm, `noi` là câu mới, `dung` là các kết quả được tính đúng.
Thêm câu mới thì giọng còn thiếu được tạo tự động, nhưng gói miễn phí chỉ cho khoảng 10 câu đọc mỗi ngày.

### Trò chuyện trên màn hình ảo

Bấm chuột, gõ phím thật vào các ứng dụng giả, có nhiều câu nối tiếp nhau:

```bash
do-dac/man-hinh.sh youtube "mở notepad" do-dac/noi-Puck-chưa-thấy.pcm
```

### Nhắm trúng nút

```bash
cargo run -p may-core --example nham -- do-dac do-dac/cau-hoi.txt
```

### Kết quả gần nhất

Đo ngày 25/12/2026 bằng bản 0.2.0, đủ 38 câu, `on`, `NGHI=20`, không câu nào rơi vào chế độ tiết kiệm lượt:

- **35 đúng, 3 hỏi lại, 0 làm sai.** Có câu AI nghe "khỏi lấy đũa nha" thành "có lấy đũa nha", tai thứ hai phát hiện ra nên Mây hỏi lại.
- **Trung vị 2,9 giây** từ lúc dứt lời, đo khoảng 15 giờ Việt Nam. Cùng ngày lúc 9 giờ sáng là 1,8–2,0 giây. Đo nhanh hay thưa ở cùng một thời điểm thì chậm như nhau,
  nên chênh lệch đến từ máy chủ miễn phí: chữ đầu tiên có lúc 0,7 giây, có lúc hơn 4 giây.
- Vì vậy khi so hai bản mã về tốc độ, hãy chạy chúng **cùng một lúc**, đừng so với con số đo hôm khác.

## 5. Bài học đã trả giá

**Nghe hiểu**

- Đừng gộp nghe và làm vào một lượt gọi. AI viết tên lệnh trước rồi mới chép lời, nên nghe không rõ là nó lặp lại việc cũ. Đây là lỗi lớn nhất của 0.1.0.
- Thứ tự trường trong khuôn JSON quyết định AI nghĩ gì trước. Phải là `heard, link, request, sure, press, ask`. Đưa `press` lên trước `sure` là nó chọn bừa rồi mới tự nhận là chắc.
- AI nghe sai mà vẫn tự tin thì hỏi nó "có chắc không" cũng vô ích, và các model này không cho xem xác suất (`logprobs` trả về lỗi 400). Cách dùng được là cho model khác nghe lại rồi so.
- Bước nghe không thấy màn hình, và danh sách nút có lúc đọc hụt. Nó không được phép kết luận "không có thứ đó".
- Yêu cầu mới mà tên nút không chứa từ nào người dùng vừa nói thì không được bấm thẳng.

**Hạn mức miễn phí**

- 15 lượt mỗi phút và 500 lượt mỗi ngày cho mỗi model chính, model dự phòng chỉ 20 lượt mỗi ngày. Một câu nói tốn từ hai đến năm lượt.
- Chỉ tính hai model chính khi xét chế độ tiết kiệm. Tính cả model dự phòng thì hết 20 lượt là mất tai thứ hai tới hôm sau.
- Máy chủ có lúc kẹt đủ 30 giây. Mọi lượt đều kẹt thì gọi lại một lượt mới.

**Windows**

- Windows không cho ứng dụng nền tự đưa cửa sổ lên trước. Cách đang dùng nằm ở `claim` trong `wins.rs` và `nudge` trong `input.rs`.
- "Đã chạy lệnh mở" không có nghĩa là cửa sổ đã hiện. `apps.rs` đợi tới khi thấy cửa sổ rồi mới báo xong.
- Phải gộp thư viện Visual C++ vào May.exe, máy mới cài Windows không có sẵn.

**Đo đạc**

- Đo dồn dập là đo nhầm hạn mức. Bài đo giả cũng phải giống thật: từng có lần mọi ứng dụng đều bị coi là "đã cài", và điểm số ảo theo.
- Đừng sửa mã trong lúc phép đo đang chạy, dễ thành đo bản cũ.

## 6. Việc còn lại, theo thứ tự nên làm

1. **Thử 0.2.0 với người thật.** Dùng tự nhiên khoảng 20 câu rồi đếm. Câu sai thì xem Mây nghe ra chữ gì: chữ sai là lỗi ở phần nghe, chữ đúng mà việc sai là lỗi ở phần hiểu.
   Nhật ký (`%APPDATA%\May\nhat-ky.txt`) ghi đủ cả hai bản chép lời và quyết định của AI.
2. **Đưa các câu sai thật vào `do-dac/`** rồi mới sửa, để biết là đã sửa đúng.
3. **Câu quá chung chung.** "Mở cái danh sách phát" khi có nhiều danh sách: thường Mây hỏi lại, đôi lúc vẫn chọn giùm. Lỗi nằm ở bước hành động: tai báo chắc, rồi AI tự chọn cái đầu.
4. **Giọng địa phương và giọng đọc sai dấu** còn kém hơn hẳn giọng chuẩn, xem số đo ở SPEC.
5. **Độ trễ.** Trung vị 1,8–2,9 giây tùy giờ, chưa đạt mốc 2 giây lúc máy chủ đông. Yêu cầu cần nhìn màn hình phải gọi AI hai lần. Kênh thời gian thực (Gemini Live) có thể nhanh hơn nhưng chưa ai thử, vì môi trường phát triển chặn WebSocket.
6. **Chữ ký số** cho May.exe để hết cảnh báo xanh của Windows. Phải trả phí, trái với mục tiêu 0đ, nên mới chỉ ghi hướng dẫn.

## 7. Phát hành

1. Tăng `version` trong `Cargo.toml`, chạy `cargo update -w` để `Cargo.lock` theo kịp, viết phần "Mới trong bản" ở `docs/PHAT-HANH.md`.
2. Merge vào `main`. Chạy thử quy trình "Phát hành" bằng nút **Run workflow** trong tab Actions, tải gói về kiểm tra.
3. Mở `https://github.com/ToiPhamOfficial/may-assistant/releases/new?tag=vX.Y.Z&target=main` và bấm **Publish release**. Quy trình tự gắn `May.exe`, `SHA256.txt` và ghi chú.
   Phiên Claude trên web không đẩy tag được, nên chủ dự án phải tự bấm bước này.

## 8. Quy ước

- Chữ cho người đọc (giao diện, chú thích, tên test, tài liệu, commit) viết tiếng Việt. Tên hàm và biến viết tiếng Anh.
- Chú thích nói vì sao, không kể lại mã làm gì.
- Mỗi việc một nhánh và một PR vào `main`, merge khi CI xanh. Hai bên cùng làm thì nhắn nhau phần đang sửa, nhất là `engine.rs`, vì mọi đường đi đều qua đó.
- Kho mã công khai: không đưa vào khóa, ảnh chụp máy thật hay nhật ký của người dùng.
- Số đo trong tài liệu phải là của bản mã đang nằm trên `main`, kèm cách đo và điều chưa đo được.
