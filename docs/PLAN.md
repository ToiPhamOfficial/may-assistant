# Kế hoạch

## Kiến trúc

```
crates/
  may-core   Lõi, không dính hệ điều hành: động cơ, giao thức Gemini, an toàn, lệnh nhanh, VAD, cấu hình
  may-ui     Vẽ giao diện bằng CPU (tiny-skia): bé Mây, thanh lệnh, thẻ hỏi, cài đặt
  may-win    Lớp Windows: chụp màn hình, chuột/phím, UI Automation, WASAPI, cửa sổ trong suốt
  may        Tệp chạy May.exe
  may-sim    Công cụ phát triển: chạy đúng động cơ với Gemini thật trên màn hình ảo Linux
```

**Vì sao không dùng Electron, Tauri hay wgpu:** mỗi thứ kéo theo trình duyệt hoặc ngữ cảnh GPU, tốn 80–300 MB RAM.
Mây vẽ thẳng vào ảnh nhỏ rồi đưa cho Windows bằng `UpdateLayeredWindow`. Phần vẽ không phụ thuộc Windows,
nên giao diện kiểm tra được bằng ảnh chụp trên Linux.

**Luồng chạy:** luồng giao diện · luồng động cơ · luồng thu âm (chỉ khi nghe) · luồng phát tiếng (chỉ khi nói).

## Các mốc

| Mốc | Nội dung | Điều kiện hoàn thành |
| --- | --- | --- |
| M1 | Tài liệu, khung dự án, CI | CI xanh trên Linux và Windows |
| M2 | Lõi: động cơ Nhanh, an toàn, lệnh nhanh, VAD | Test xanh; hoàn thành việc thật với Gemini trên màn hình ảo |
| M3 | Giao diện: bé Mây, thanh lệnh, cài đặt | Ảnh chụp mọi trạng thái, đủ dấu tiếng Việt |
| M4 | Lớp Windows và May.exe | Trên máy Windows của CI: chụp màn hình, mở Notepad, gõ và đọc lại đúng chữ |
| M5 | Danh sách nút thật cho AI, đồng ý bằng giọng, đổi ý giữa chừng | Test xanh trên Windows; đo lại với Gemini thật |
| M6 | Đo RAM/CPU, đóng gói, hướng dẫn | Đạt mục tiêu trong SPEC, có bản tải về |

M1–M6 đã xong, số đo ở mục 3 của [SPEC](SPEC.md). Động cơ Live dời lại, lý do ở mục 2 của [SPEC](SPEC.md).

## Quy trình

Mỗi mốc một PR. CI xanh và đủ điều kiện hoàn thành thì merge. PR xếp chồng thì chuyển PR sau về `main` trước khi merge nó.
