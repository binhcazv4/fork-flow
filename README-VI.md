# Flow 0.4 cho Linux x86-64

Giải nén và chạy `./start.sh --demo` trong thư mục Flow-0.4 để xem thử bằng dữ liệu mẫu. Chế độ này không cần backend. Bản dựng dùng Rust và wgpu, cần driver đồ họa tương thích. Có thể biên dịch lại bằng `bash flow-wgpu-native/install.sh`. Cài FFmpeg, ffprobe và ffplay để xem video có âm thanh.

## Dùng với Flow có sẵn

1. Đợi job hoàn tất, dừng server, sao lưu thư mục dữ liệu và mã nguồn. Cần Git, Node.js và các dependency của backend đã có trong gói Flow. Đã thử với Node 24.
2. Đặt FLOW_ROOT trỏ tới thư mục chứa package.json và server/graph.mjs. Chạy từ thư mục Flow-0.4.

```bash
export FLOW_ROOT="$HOME/.local/share/flow"
./update-backend.sh
./start.sh
```

Trình cập nhật kiểm tra bản vá trước khi ghi. Nếu gặp xung đột, giữ nguyên mã cục bộ và đối chiếu với bản gốc b4aa132. Launcher mặc định dùng http://127.0.0.1:4310 và có thể tự khởi động backend cục bộ bằng npm run serve. Với FLOW_ORIGIN khác, tự khởi động lại server đó sau khi cập nhật.

Thư mục claude-tools chứa flowgraph.py và flowlive.py đi cùng nhau. Khi dùng riêng, đặt FG_PROJECT và FG_WF theo ID dự án và workflow, FG_ROOT theo đường dẫn dự án và FLOW_ORIGIN theo server. Nếu Claude dùng đường dẫn cố định, trỏ tới cặp script mới. Thư mục harnesses là bộ adapter Higgsfield tùy chọn, cần trỏ cấu hình provider hiện có đến bản mới để dùng thay đổi retry. Trình cập nhật không ghi đè cấu hình cá nhân.

## Cách dùng

- Tạo một project cho mỗi video và một workflow trong project đó. Dữ liệu cũ được giữ nguyên. Giới hạn 1.000 tính cả section và node tham chiếu. Các cặp mới dùng prompt trong Generate, kết quả và nút Chọn nằm ở Output. Prompt rời cũ vẫn đọc được.
- Dùng Ctrl+F tìm node, Shift+F tập trung vào kết nối, nhấp đúp section để thu gọn. Ctrl+1 đến Ctrl+9 lưu góc nhìn, phím số gọi lại. Khi thu nhỏ, mã ảnh/video được ưu tiên. Nếu thẻ quá hẹp, rê chuột để đọc mã.
- Kéo cạnh hoặc góc preview để đổi kích thước. Mở Storyboard để chỉnh cảnh, thứ tự, thời lượng và ghi chú. So sánh A/B dành cho ảnh. Xuất từ menu Canvas. Bản xuất nằm trong thư mục boards của vùng trạng thái flow-wgpu-native, mặc định ở ~/.local/state.
- Claude điều phối, Codex mặc định tạo ảnh, video dùng provider video đã cấu hình. Kiểm tra kế hoạch và chi phí trước khi chạy. Không có Timeline.

## Quay lại bản cũ

Dừng server. Nếu đã lưu workflow vượt 150 node hoặc dùng prompt tích hợp, giữ riêng bản mới và dùng bản sao dữ liệu tương thích trước khi quay lại. Chạy từ Flow-0.4 với FLOW_ROOT đã đặt như trên.

```bash
git -C "$FLOW_ROOT" apply --reverse --check "$PWD/flow-backend.patch" &&
git -C "$FLOW_ROOT" apply --reverse "$PWD/flow-backend.patch"
```

Khởi động lại server và client cũ. Lệnh này chỉ gỡ thay đổi mã nguồn.

## Kiểm tra

17 test Rust, 5 test Agent Bridge và 87 test backend được chọn đã qua. API đã nhận 1.000 node, từ chối 1.001 và lập kế hoạch riêng cho một đầu ra. Đã thử mở demo trong môi trường Linux dùng GPU phần mềm. Chưa đo FPS trên máy đích, chưa xác minh đồng bộ âm thanh thực tế hoặc chạy job trả phí.
