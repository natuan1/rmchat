#!/bin/bash
# Build release + đóng gói tar.gz phát hành cho Linux x86_64.
#
# Gói gồm: rmchat, README.txt, rmchat.desktop, icon 128/256, install.sh
# → người dùng giải nén rồi chạy ./install.sh (hoặc chạy thẳng ./rmchat).
#
# Tương đương: bundle.sh (macOS .app), dist/rmchat.nsi (Windows Setup).
# Tuỳ chọn: --skip-build (dùng binary sẵn trong target/release — handy khi chỉ
# sửa đóng gói mà máy thiếu dev packages).

set -euo pipefail
cd "$(dirname "$0")"

SKIP_BUILD=0
for arg in "$@"; do
	case "$arg" in
	--skip-build) SKIP_BUILD=1 ;;
	*) echo "Tuỳ chọn không biết: $arg (hỗ trợ: --skip-build)" >&2; exit 1 ;;
	esac
done

VERSION=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
OUT=dist
TARBALL="$OUT/RMChat-$VERSION-linux-x64.tar.gz"
STAGE="$OUT/RMChat-$VERSION-linux-x64"

# Dev packages cần để build (runtime chỉ cần libwebkit2gtk-4.1-0 + libgtk-3-0).
# Ubuntu/Debian: sudo apt install libglib2.0-dev libgtk-3-dev libwebkit2gtk-4.1-dev
# Thiếu mà có Docker thì build trong ubuntu:22.04 (docker-build.sh) — bản đó
# còn chạy được trên nhiều distro hơn nhờ glibc cũ.
BIN=target/release/rmchat
if [ "$SKIP_BUILD" = 1 ]; then
	[ -f target/docker/release/rmchat ] && [ ! -f "$BIN" -o target/docker/release/rmchat -nt "$BIN" ] && BIN=target/docker/release/rmchat
	echo "--skip-build: dùng binary sẵn $BIN"
else
	MISSING=""
	for pc in glib-2.0 gtk+-3.0 webkit2gtk-4.1 javascriptcoregtk-4.1; do
		pkg-config --exists "$pc" 2>/dev/null || MISSING="$MISSING $pc"
	done
	# Luôn build: HTML/JS nhúng bằng include_str!, chỉ kiểm tra binary tồn tại
	# thì sửa giao diện xong đóng gói lại vẫn ra bản cũ.
	if [ -z "$MISSING" ]; then
		cargo build --release
	elif command -v docker >/dev/null 2>&1; then
		echo "Thiếu dev package cho:$MISSING — build trong Docker (ubuntu:22.04)."
		./docker-build.sh
		BIN=target/docker/release/rmchat
	else
		echo "Thiếu dev package cho:$MISSING" >&2
		echo "Ubuntu/Debian: sudo apt install libglib2.0-dev libgtk-3-dev libwebkit2gtk-4.1-dev (hoặc cài Docker)" >&2
		exit 1
	fi
fi
[ -f "$BIN" ] || { echo "Không có $BIN" >&2; exit 1; }
[ -f assets/app-icon-128.png ] && [ -f assets/app-icon-256.png ] || { echo "Thiếu assets/app-icon-*.png (chạy tools/gen-assets.py)" >&2; exit 1; }
[ -f rmchat.desktop ] || { echo "Thiếu rmchat.desktop" >&2; exit 1; }

rm -rf "$STAGE"
mkdir -p "$STAGE"
cp "$BIN" "$STAGE/rmchat"
cp assets/app-icon-128.png assets/app-icon-256.png "$STAGE/"
cp rmchat.desktop "$STAGE/"
cp install-linux.sh "$STAGE/install.sh"
chmod +x "$STAGE/install.sh"

cat > "$STAGE/README.txt" <<EOF
RMChat — every chat, mail and seller inbox in one window
========================================================

YÊU CẦU MÁY CÀI
- Windows 10 / 11 64-bit (cần WebView2 Runtime — thường có sẵn; Setup sẽ tự
  hướng dẫn tải nếu thiếu), hoặc Linux x86_64 có libwebkit2gtk-4.1
  (+ libayatana-appindicator3-1 để có icon ở khay hệ thống; thiếu thì app
  vẫn chạy, chỉ không có icon khay — Ctrl+W khi đó thu nhỏ cửa sổ)
- Chỉ một bản RMChat chạy cùng lúc: mở lần nữa sẽ đưa cửa sổ đang mở lên
- Kết nối Internet để mở các dịch vụ (Zalo, Messenger, Gmail, …)

CÀI ĐẶT (Linux)
- Cách chuẩn: giải nén tar.gz rồi chạy ./install.sh — cài lệnh rmchat,
  mục menu ứng dụng và icon vào ~/.local (không cần sudo).
  Thêm shortcut ngoài Desktop: ./install.sh --desktop
  Gỡ cài: ./install.sh --uninstall (dữ liệu người dùng giữ lại).
- Cách nhanh: chạy thẳng ./rmchat (portable, không cần cài).

CHẠY
- Windows: chạy RMChat.exe (bản portable giải nén ở đâu cũng được)
- Linux:   gõ rmchat nếu đã chạy install.sh, hoặc ./rmchat tại chỗ giải nén

DỮ LIỆU
- Windows: %APPDATA%\\rmchat (state.json, history.db); phiên đăng nhập
  trong %LOCALAPPDATA%\\rmchat\\webstores
- Linux:   ~/.local/share/rmchat
- Đặt biến môi trường XDG_DATA_HOME để ép dữ liệu sang chỗ khác (Linux)

BẢN CÀI (Setup)
- Windows: cài vào %LOCALAPPDATA%\\Programs\\RMChat, có shortcut Start Menu +
  Desktop, gỡ qua Uninstall.exe (dữ liệu người dùng giữ lại)

DỰNG BẢN CÀI
- Windows: cargo build --release --target x86_64-pc-windows-gnu, rồi chạy
           makensis dist/rmchat.nsi
- Linux:   ./bundle-linux.sh
- macOS:   ./bundle.sh (RMChat.app), ./release.sh (.dmg)

LƯU Ý THÔNG BÁO
- macOS: banner hệ thống, bấm quay lại đúng hội thoại
- Linux: banner qua hệ thống thông báo, bấm banner mở lại app
- Windows: toast mang tên + icon RMChat, có âm báo theo cài đặt, bấm toast
  mở đúng tài khoản; số chưa đọc hiện trên icon thanh tác vụ
EOF

mkdir -p "$OUT"
rm -f "$TARBALL"
tar -czf "$TARBALL" -C "$OUT" "$(basename "$STAGE")"
rm -rf "$STAGE"

echo
echo "$TARBALL"
echo "  $(du -h "$TARBALL" | cut -f1)"
echo "  sha256 $(sha256sum "$TARBALL" | cut -d' ' -f1)"
