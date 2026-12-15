# Lộ trình backend cho Flow

## Đã có trong bản vá

Giới hạn dùng chung 1.000 node và 8.000 dây, kiểm tra đồ thị và lập kế hoạch theo kết nối, hỗ trợ prompt tích hợp cùng prompt rời cũ, kiểm tra phiên bản workflow trước khi chạy, chặn đường chạy khi thiếu giá và hỗ trợ thumbnail nhiều mức. Luồng tạo mới của native yêu cầu một workflow cho mỗi project. Các client cũ vẫn cần được tính đến.

## P0 — Tránh trả tiền hai lần và bảo vệ bản dựng

1. Ghi một mã duy nhất cho từng lần người dùng xác nhận Run. Lưu mã, phiên bản graph, đầu vào, báo giá có hạn dùng và biên nhận của provider trước khi cho phép thử lại. Khi mất mạng sau khi gửi, tra cứu trạng thái bằng biên nhận. Nếu provider không hỗ trợ đối soát, đánh dấu chờ kiểm tra. Thử bằng cách ngắt kết nối ngay sau khi provider nhận job và bấm Run hai lần. Chỉ một job được tính phí.
2. Đặt quy tắc provider ở server theo loại tác vụ. Claude điều phối và xử lý văn bản, Codex chỉ tạo ảnh, video dùng provider được chọn. Nếu hết hạn mức thì tạm dừng và báo nguyên nhân. Không âm thầm đổi provider. Tách credit trả phí khỏi phần trăm quota theo thời gian.
3. Kiểm kê project cũ có nhiều workflow. Cho chọn workflow chính, giữ các bản còn lại ở chế độ lưu trữ. Sau khi kiểm kê, dùng giao dịch và ràng buộc duy nhất cho workflow đang hoạt động theo project. Thử tạo đồng thời từ Claude và native, bảo đảm chỉ có một bản chính.

## P1 — Làm việc trên một workflow lớn

4. Gửi thay đổi node và dây theo revision. Dùng SSE có con trỏ để nối lại sau mất mạng và chỉ tải toàn bộ khi thiếu phiên bản. Nếu Claude sửa prompt trong lúc người dùng kéo node, giữ cả hai thay đổi. Khi cùng sửa prompt, cho chọn phiên bản. Đo lưu lượng, thời gian lưu p95 và thời gian mở dự án với 1.000 node.
5. Chạy tác vụ tạo thumbnail và proxy video trong hàng đợi giới hạn tài nguyên. Khóa cache theo nội dung, kích thước và phiên bản bộ mã hóa. Ưu tiên cảnh đang xem, dọn cache theo dung lượng và bảo vệ bản gốc. Kiểm tra khi cuộn nhanh qua 500 kết quả và khi ổ đĩa gần đầy.
6. Lưu số hiệu ảnh/video ổn định ở server, tách khỏi thứ tự storyboard. Mỗi take lưu liên kết đến prompt, model, seed, ảnh tham chiếu và file gốc. Khi đổi thứ tự hoặc mở trên máy khác, mã tìm kiếm và take đã chọn vẫn giữ nguyên.

## P2 — Khôi phục và kiểm thử dài hạn

7. Tạo checkpoint trước thao tác hàng loạt. Cho xem trước phần thay đổi và phục hồi riêng một cảnh. Kiểm tra bằng cách đóng ứng dụng giữa lúc lưu và mở lại.
8. Thêm kiểm thử tự động cho 1.000 node với nhiều nhánh dùng chung, sát 8.000 dây, 1.001 node và hai client sửa đồng thời. Theo dõi RAM, độ trễ lập kế hoạch, dung lượng cache và số lần gọi provider giả. Chỉ đặt ngưỡng hiệu năng sau khi đo trên máy đích.
