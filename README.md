# Flow Native 0.4

Trình biên tập workflow bằng Rust và wgpu cho Linux. Bản này gồm mã nguồn native, công cụ Claude, adapter Higgsfield và bản vá cho [Flow](https://github.com/galElmalah/flow/tree/b4aa132). Giấy phép của Flow gốc nằm trong [LICENSE-upstream](LICENSE-upstream).

## Build và chạy thử

Cần Rust, Node.js, Python 3 và driver đồ họa tương thích với wgpu.

```bash
bash flow-wgpu-native/install.sh
./start.sh --demo
```

Để kết nối backend, xem [hướng dẫn cập nhật và khôi phục](README-VI.md). Bản trên GitHub cần build trước khi chạy.
