# AGENTS.md — RMChat

RMChat là một sản phẩm của [Indie Vibe](https://indievibe.net) (indie product engineer natuan1):
app desktop Rust (tao + wry) nhúng webview hệ thống, gom Zalo/Messenger/Gmail/… vào một cửa sổ,
mỗi tài khoản một phiên riêng. Repo này là **mã nguồn sản phẩm**; landing page + bộ cài phát hành
nằm ở repo sibling `../indievibe` (Next.js, deploy Cloudflare Workers qua OpenNext —
**push `main` là Cloudflare tự build, không chạy `bun run deploy` thủ công**).

## Lệnh hay dùng

```bash
./docker-build.sh check        # cargo check trong ubuntu:22.04 (máy host không có dev headers GTK)
./docker-build.sh              # build release Linux → target/docker/release/rmchat
./bundle-linux.sh              # release + đóng dist/RMChat-<ver>-linux-x64.tar.gz (tự rơi vào Docker nếu thiếu pkg)
./bundle-linux.sh --skip-build # đóng gói lại binary sẵn (chỉ sửa phần đóng gói)

# Windows: cross-compile từ Linux (mingw)
cargo build --release --target x86_64-pc-windows-gnu
(cd dist && makensis rmchat.nsi)   # → dist/RMChat-Setup-<ver>-x64.exe

# macOS (trên máy Mac): ./bundle.sh (RMChat.app), ./release.sh (.dmg, ký ad-hoc)
```

Cargo target Windows/macos không build được trên máy Linux — chỉ `cargo check --target x86_64-pc-windows-gnu` là dùng được ở đây; phần objc2 (macos.rs, clipboard.rs) phải đối chiếu chữ ký API với source crate trong `~/.cargo/registry/src/…/objc2-app-kit-<ver>/` rồi build thử trên Mac.

## Quy trình phát hành (Windows + Linux)

1. Bump `version` trong `Cargo.toml` (APP_VERSION tự theo `CARGO_PKG_VERSION`).
2. Commit + push `main` lên GitHub (`natuan1/rmchat`).
3. Build bộ cài: `./bundle-linux.sh` (tar.gz), Windows như trên + zip portable
   (`RMChat.exe` + `README.txt` — lấy README từ trong tarball Linux).
4. Copy 3 file vào `../indievibe/public/downloads/`.
5. Sửa `../indievibe/lib/content-data-rmchat.ts`: hằng `VERSION` (Windows/Linux) và
   `MACOS_VERSION` **đánh số riêng cho Mac, có thể lệch**; thêm changelog mới ở cả
   `rmchatEn` lẫn `rmchatVi`; FAQ/support dùng template `${VERSION}` nên tự theo.
6. Commit + push `../indievibe` → Cloudflare tự build.

Bản macOS: chỉ build trên máy Mac (`release.sh`), chưa đưa vào flow ở trên.

## Bẫy kỹ thuật — đọc trước khi sửa

- **Linux: webview nằm trong GTK `gtk::Fixed`** (`webviews.rs::host`), KHÔNG dùng
  `build_as_child` của wry — nó tạo cửa sổ X11 con và crash `BadWindow` khi đóng
  webview lúc chuột nằm trên đó; cũng không chạy trên Wayland.
- **WebKitGTK và WKWebView nhúng KHÔNG đẩy ảnh clipboard hệ thống vào trang**
  (paste event rỗng, `navigator.clipboard.read()` bị chặn) → cầu nối
  `clipboard.rs` + shim.js (`paste-clip-image` → `__rmchatShim.pasteImage(base64)`):
  app đọc clipboard (GTK Pixbuf / NSPasteboard), phát lại `ClipboardEvent` tự dựng
  có `File image/png`. Windows/WebView2 native tốt, bridge không bật (`CFG.clipboardBridge`).
- **`shim.js` chỉ quan sát + chuyển tiếp** (Notification, SW, âm báo, focus) — không bấm
  trong trang, không sửa DOM, không đụng localStorage. `keys.js` bắt Ctrl-phím tắt
  (KHÔNG có Ctrl+V/C/X) rồi gửi tag menu về Rust.
- HTML/JS nhúng bằng `include_str!` → sửa `src/*.js`/`*.html` xong **phải build lại**,
  binary cũ vẫn chứa bản cũ.
- Comment trong code viết tiếng Việt, giải thích *lý do* (không mô tả cái món).

## Kiểm thử nhanh khi đụng clipboard/webview

Harness Python + `gi` (WebKit2 4.x) + `xclip` + `execute_editing_command('Paste')`
đã dùng để đo hành vi engine thật — dựng lại khi cần: trang test bắt `paste`, stub
`window.ipc.postMessage`, mô phỏng đúng chuỗi sản xuất shim → Rust → `evaluate_script`.
