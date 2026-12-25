# Hướng dẫn dùng Mây

## Cài lần đầu (khoảng 3 phút)

1. Tải `May.exe` ở [trang phát hành](https://github.com/ToiPhamOfficial/may-assistant/releases/latest), để vào thư mục nào cũng được rồi bấm đúp.
2. Windows có thể hiện bảng xanh "Windows đã bảo vệ PC của bạn" vì tệp chưa có chữ ký số (chữ ký phải trả phí). Bấm **Thông tin thêm**, rồi **Vẫn chạy**.
3. Mây hiện màn hình chào. Bấm **Lấy khóa miễn phí**, đăng nhập Google, bấm **Create API key**, sao chép khóa rồi quay lại. Mây tự điền khóa vừa chép. Bấm **Kiểm tra khóa**, rồi **Bắt đầu dùng Mây**.

Khóa được mã hóa bằng tài khoản Windows của bạn và chỉ nằm trên máy.

## Dùng hằng ngày

| Muốn | Làm |
| --- | --- |
| Gọi Mây | `Ctrl + Shift + Space`, hoặc bấm vào bé Mây |
| Ra lệnh bằng giọng | Gọi Mây rồi nói. Nói xong cứ im lặng hơn một giây, Mây tự hiểu là hết câu |
| Nói tiếp chuyện vừa rồi | Cứ nói tự nhiên: "chưa thấy", "nhầm rồi", "cái thứ hai ấy", "tắt lại như cũ đi" |
| Trả lời khi Mây hỏi lại | Nói luôn câu trả lời, không cần gọi lại. Mây hỏi khi nghe chưa rõ hoặc có nhiều thứ giống nhau |
| Ra lệnh bằng chữ | Gọi Mây, gõ, nhấn Enter |
| Dừng ngay | Nhấn `Esc` hai lần, hoặc bấm nút đỏ |
| Đổi ý giữa chừng | Nhấn lại `Ctrl + Shift + Space`: Mây bỏ việc cũ và nghe câu mới |
| Đồng ý khi Mây hỏi | Enter, bấm **Cho phép**, hoặc nói "ừ". Việc nghiêm trọng (xóa, mua, tắt máy) phải bấm hoặc nhấn `Ctrl + Enter` |
| Từ chối | `Esc`, bấm **Không**, hoặc nói "thôi" |
| Dời bé Mây | Kéo bằng chuột |
| Ẩn bé Mây | Bấm chuột phải vào biểu tượng đám mây ở khay hệ thống, bỏ chọn **Luôn hiện bé Mây** |

Đang lúc Mây làm mà bạn chạm chuột hay gõ phím, Mây dừng tay nhường bạn rồi mới làm tiếp.

## Vài câu để thử

- "Mở YouTube tìm nhạc chill"
- "Mở Notepad ghi danh sách đi chợ: trứng, sữa, rau cải"
- "Dạy mình chụp một phần màn hình"
- "Bật chế độ tối cho Windows"
- "Giảm âm lượng còn 30 phần trăm"
- "Trang này nói gì, tóm tắt giúp mình"

Các lệnh như mở ứng dụng, chỉnh âm lượng, xem giờ được hiểu ngay trên máy khi bạn **gõ**, không tốn lượt AI. Khi bạn **nói** thì chỉ tốn lượt để nghe.

## Miễn phí tới đâu

Gemini cho dùng miễn phí với giới hạn số lượt mỗi phút và mỗi ngày, Google có thể đổi con số này. Lúc viết bản này là 15 lượt mỗi phút và 500 lượt mỗi ngày cho mỗi model chính. Mỗi việc ra lệnh bằng giọng thường tốn từ hai đến năm lượt, gõ chữ thì ít hơn. Hết lượt thì Mây báo và bạn đợi một lát. Mây không tự trừ tiền: khóa ở gói miễn phí thì không phát sinh phí.

## Riêng tư

- Mây chỉ chụp màn hình khi bạn giao việc, không quay liên tục.
- Ảnh màn hình và lời bạn nói được gửi tới Google để AI hiểu. **Ở gói miễn phí, Google có thể dùng chúng để cải thiện sản phẩm và có người xem lại.** Đừng nhờ Mây khi đang mở thứ riêng tư.
- Mây không gõ vào ô mật khẩu, không mở cửa sổ dòng lệnh, và hỏi trước khi gửi, xóa, mua, đăng.
- Nhật ký nằm ở `%APPDATA%\May\nhat-ky.txt`, chỉ trên máy bạn, không chứa khóa nhưng có thể chứa nội dung bạn đã nhờ. Xóa lúc nào cũng được.

## Khi trục trặc

| Hiện tượng | Cách xử lý |
| --- | --- |
| Bấm phím gọi mà không thấy gì | Ứng dụng khác đang giữ phím. Bấm vào bé Mây, mở Cài đặt, đổi phím |
| "Windows đang chặn micro" | Cài đặt Windows, Quyền riêng tư và bảo mật, Micro, bật cho ứng dụng trên máy tính |
| Mây không bấm được vào một cửa sổ | Cửa sổ đó chạy bằng quyền quản trị viên. Windows không cho ứng dụng thường điều khiển nó |
| Mây hay nghe nhầm hoặc hỏi lại | Để micro gần hơn, chọn đúng micro mặc định trong Cài đặt Windows, Hệ thống, Âm thanh. Câu Mây nghe được hiện ngay trên thanh lệnh để bạn đối chiếu |
| Không nghe Mây nói | Giọng Gemini hết lượt và máy chưa có giọng tiếng Việt. Thêm gói giọng nói tiếng Việt trong Cài đặt Windows, Thời gian và ngôn ngữ |
| Chuyện khác | Cài đặt, **Mở nhật ký**, rồi gửi phần cuối cho người phát triển |

Gỡ Mây: tắt "Mở cùng Windows" trong Cài đặt, thoát Mây, xóa `May.exe` và thư mục `%APPDATA%\May`.
