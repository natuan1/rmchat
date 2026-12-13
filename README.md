# RMChat

Hộp thư đa dịch vụ cho máy tính, viết bằng Rust: gom Zalo (nhiều tài khoản song song), Zalo OA, Messenger,
Telegram, Gmail, Slack, Shopee/Lazada/TikTok Shop Seller, Pancake… vào một cửa sổ. Lõi `wry` + `tao`
(WebView hệ thống, không Electron), nhẹ RAM, không tài khoản, không telemetry.

*A lightweight multi-account messenger hub for macOS, Windows and Linux, written in Rust on top of the system WebView. No account, no telemetry.*

- Trang sản phẩm / tải bản dựng sẵn: https://indievibe.net/vi/apps/rmchat
- Giấy phép: [MIT](LICENSE)

## Tính năng chính

- 24 dịch vụ + địa chỉ tuỳ ý, nhiều tài khoản mỗi dịch vụ, workspace, session riêng từng tài khoản
- Thông báo hệ thống có ảnh đại diện người gửi, đếm tin chưa đọc, hộp thư báo, giờ lặng, chế độ tập trung
- Ngủ/tỉnh tab để tiết kiệm RAM, proxy riêng từng tài khoản, chặn tracker, ẩn quảng cáo feed, khoá app
- Giữ bộ gõ tiếng Việt hoạt động trên macOS (nhả Secure Input khi cửa sổ rời focus)

## Chạy

### macOS

```bash
./bundle.sh          # build release + đóng gói RMChat.app (~2.4MB)
open RMChat.app
```

Dev: `cargo run` (thông báo macOS cần bundle — chạy qua `./bundle.sh`).

Debug ipc: `RMCHAT_DEBUG=1 ./RMChat.app/Contents/MacOS/RMChat`.

### Linux

Cần dev headers khi build (chỉ runtime thì đủ `libwebkit2gtk-4.1-0` + `libgtk-3-0`,
hầu hết desktop Linux có sẵn):

```bash
sudo apt install libglib2.0-dev libgtk-3-dev libwebkit2gtk-4.1-dev  # Ubuntu/Debian
./bundle-linux.sh    # build release + đóng dist/RMChat-<ver>-linux-x64.tar.gz
```

Máy không có dev headers: `bundle-linux.sh` tự build trong Docker
(`./docker-build.sh`, ubuntu:22.04 → glibc 2.35, chạy được trên nhiều distro).

### Windows (cross-compile từ Linux)

```bash
cargo build --release --target x86_64-pc-windows-gnu   # cờ mingw nằm trong .cargo/config.toml
(cd dist && makensis rmchat.nsi)                        # → RMChat-Setup-<ver>-x64.exe
```

Người dùng cuối giải nén tarball rồi:

```bash
./install.sh          # cài lệnh rmchat + menu + icon vào ~/.local (không sudo)
rmchat                # hoặc chạy thẳng ./rmchat (portable)
```

`./install.sh --desktop` thêm shortcut ngoài Desktop; `--uninstall` gỡ cài
(dữ liệu người dùng ở `~/.local/share/rmchat` giữ lại).

## Kiến trúc

```
src/
  main.rs      — event loop tao, App state, khôi phục trạng thái
  catalog.rs   — 24 dịch vụ + recipe (selector, swMessage, quietHosts)
  webviews.rs  — webview con từng account, data store riêng, injection;
                 Linux nhúng webview vào cây widget GTK (Overlay ▸ Fixed), không
                 dùng cửa sổ X11 con (crash BadWindow, không chạy Wayland);
                 Windows: account chung một WebView2 environment, tách bằng profile
  keys.js      — phím tắt Ctrl cho Windows/Linux (macOS dùng menu AppKit)
  shim.js      — polyfill Notification, chặn tiếng tự phát, SW Telegram, passkey
  probe.js     — đếm unread: title (N), badge DOM, quét danh sách hội thoại
  ipc.rs       — định tuyến tin nhắn webview → unread/thông báo/DB
  notify.rs    — UNUserNotificationCenter + delegate nhận cú bấm
  tray.rs      — menubar icon (vẽ tay) + menu
  history.rs   — SQLite worker (entries)
  state.rs     — account/workspace/settings, lưu state.json
  ui/          — sidebar (vanilla HTML/CSS/JS, scheme rmui://)
```

Dữ liệu: macOS `~/Library/Application Support/rmchat/`, Linux
`~/.local/share/rmchat/` (`state.json`, `history.db`, data store webview
từng account — session đăng nhập sống sót qua restart).

## Cơ chế chính

- **Thông báo**: trang gọi `new Notification(...)` → shim chặn → ipc → banner
  macOS (UNUserNotificationCenter) + ghi DB + tăng unread. Bấm banner → kích hoạt
  account → `__rmchatShim.click(js_id)` (trang tự xử lý onclick) hoặc với Telegram
  phát lại `openPushNotification` cho service worker của chính trang.
- **Đếm unread** 3 nguồn: regex `(N)` trong title, `badgeSelector` (Instagram),
  quét danh sách hội thoại theo hàng đậm + mute selector (Messenger). Tổng =
  max các nguồn; badge Dock + sidebar.
- **Ngủ/tỉnh**: quá `awake_limit` thì webview lâu dùng nhất bị thả; data store
  giữ session — tỉnh lại là dựng webview mới với store cũ.
- **Âm báo**: shim làm im `<audio>`/WebAudio tự phát (chặn AirPods giành kênh);
  đang xem đúng account thì beep macOS thay.

## Ghi chú tài nguyên

Icon ứng dụng (`AppIcon.icns`, `app.ico`, `app-icon-*.png`) do `tools/gen-assets.py` sinh ra, không lấy từ gói của bên nào khác.
Icon dịch vụ trong `assets/services/` là icon/logo của chính các dịch vụ đó (nhãn hiệu thuộc về từng hãng):
phần lớn ghép bằng `python3 tools/app-icons.py <thư mục png> assets/services` từ bộ Dashboard Icons (homarr-labs/dashboard-icons);
Shopee Seller, TikTok Shop, Zalo OA dựng bằng `swift tools/brand-icons.swift` từ Simple Icons (CC0). Lazada Seller và Pancake
không có nguồn nên vẫn dùng icon tự vẽ của `gen-assets.py`.
**Chạy lại `gen-assets.py` sẽ ghi đè icon dịch vụ bằng bản tự vẽ** — chạy `brand-icons.swift` lại sau đó.

```
python3 tools/gen-assets.py     # cần Pillow; iconutil có sẵn trên macOS
```

- **AppIcon.icns** — squircle gradient xanh–tím, hai bong bóng chat chồng nhau.
- **assets/services/** — mỗi dịch vụ là một ô màu thương hiệu kèm chữ lồng
  (`Z`, `Tg`, `Wa`…). Cố ý **không** mô phỏng logo của các dịch vụ: màu lo phần
  nhận diện, chữ lồng lo phần phân biệt. Muốn đổi màu hay chữ thì sửa
  `SERVICES_SPEC` trong script rồi chạy lại.
- **menubar-glyph.svg** — bong bóng chat ba chấm, dùng khi id dịch vụ chưa có icon.

Icon menu bar vẽ thẳng bằng Rust trong `src/tray.rs` (`draw_icon`), không qua file.

Nếu muốn dùng logo thật của từng dịch vụ, hãy lấy từ brand kit chính chủ của dịch vụ đó và tự kiểm tra điều kiện sử dụng.

## Đóng góp

Issue và pull request đều được hoan nghênh. Báo lỗi nên kèm hệ điều hành, phiên bản RMChat và dịch vụ gặp vấn đề.
