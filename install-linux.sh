#!/bin/bash
# Cài RMChat vào ~/.local (không cần sudo) — chạy từ trong tarball đã giải nén.
#
# Cài gì:
#   ~/.local/bin/rmchat                                   — lệnh chạy (nằm trong PATH)
#   ~/.local/share/applications/rmchat.desktop            — mục menu ứng dụng
#   ~/.local/share/icons/hicolor/{128,256}/apps/rmchat.png — icon
#
# Dữ liệu app nằm ở ~/.local/share/rmchat (do chính app tạo), không đụng vào.
#
# Tuỳ chọn:   ./install.sh --desktop    (thêm shortcut ngoài Desktop)
#             ./install.sh --uninstall  (gỡ cài, giữ nguyên dữ liệu người dùng)

set -euo pipefail
cd "$(dirname "$0")"
BIN=rmchat

PREFIX=${XDG_DATA_HOME:-$HOME/.local}
BIN_DIR=$HOME/.local/bin
APP_DIR=$PREFIX/share/applications
ICON_ROOT=$PREFIX/share/icons/hicolor

DESKTOP=0
UNINSTALL=0
for arg in "$@"; do
	case "$arg" in
	--desktop) DESKTOP=1 ;;
	--uninstall) UNINSTALL=1 ;;
	*) echo "Tuỳ chọn không biết: $arg (hỗ trợ: --desktop, --uninstall)" >&2; exit 1 ;;
	esac
done

if [ "$UNINSTALL" = 1 ]; then
	rm -f "$BIN_DIR/$BIN" "$APP_DIR/$BIN.desktop"
	rm -f "$ICON_ROOT"/{128x128,256x256,scalable}/apps/$BIN.png "$HOME/Desktop/RMChat.desktop"
	update-desktop-database "$APP_DIR" 2>/dev/null || true
	gtk-update-icon-cache -q -t -f "$ICON_ROOT" 2>/dev/null || true
	echo "Đã gỡ cài RMChat. Dữ liệu người dùng giữ lại ở $PREFIX/share/$BIN — xoá tay nếu muốn."
	exit 0
fi

[ -x "$BIN" ] || { echo "Không tìm thấy ./$BIN — chạy install.sh từ thư mục đã giải nén." >&2; exit 1; }

# Thư viện lúc chạy: thiếu WebKitGTK thì app không mở được; thiếu appindicator
# thì chỉ mất icon khay. Chỉ cảnh báo, không chặn cài.
if command -v ldconfig >/dev/null 2>&1; then
	LIBS=$(ldconfig -p 2>/dev/null || true)
	echo "$LIBS" | grep -q 'libwebkit2gtk-4\.1\.so' ||
		echo "⚠ Thiếu WebKitGTK — cài: sudo apt install libwebkit2gtk-4.1-0 (Fedora: webkit2gtk4.1)" >&2
	echo "$LIBS" | grep -Eq 'lib(ayatana-)?appindicator3\.so' ||
		echo "ⓘ Không có libayatana-appindicator3 — RMChat chạy không có icon khay (sudo apt install libayatana-appindicator3-1)" >&2
fi

# Bản cũ đang chạy vẫn dùng file cũ tới khi thoát.
if pgrep -x "$BIN" >/dev/null 2>&1; then
	echo "ⓘ RMChat đang chạy — thoát (Ctrl+Q) rồi mở lại để dùng bản mới." >&2
fi

mkdir -p "$BIN_DIR" "$APP_DIR"
install -m 0755 "$BIN" "$BIN_DIR/$BIN"

# Icon mọi cỡ mà assets có sẵn
for size in 256 128; do
	src="app-icon-$size.png"
	[ -f "$src" ] && { mkdir -p "$ICON_ROOT/${size}x${size}/apps"; install -m 0644 "$src" "$ICON_ROOT/${size}x${size}/apps/$BIN.png"; }
done

# .desktop dùng đường dẫn tuyệt đối cho chắc chắn chạy được từ launcher
sed "s|^Exec=.*|Exec=$BIN_DIR/$BIN|" rmchat.desktop > "$APP_DIR/$BIN.desktop"

update-desktop-database "$APP_DIR" 2>/dev/null || true
gtk-update-icon-cache -q -t -f "$ICON_ROOT" 2>/dev/null || true

if [ "$DESKTOP" = 1 ] && [ -d "$HOME/Desktop" ]; then
	cp "$APP_DIR/$BIN.desktop" "$HOME/Desktop/RMChat.desktop"
	chmod +x "$HOME/Desktop/RMChat.desktop"
	gio set "$HOME/Desktop/RMChat.desktop" metadata::trusted true 2>/dev/null || true
	echo "Đã tạo shortcut trên Desktop."
fi

echo "Cài xong RMChat:"
echo "  • Chạy:   rmchat  (hoặc tìm 'RMChat' trong menu ứng dụng)"
echo "  • Gỡ:     ./install.sh --uninstall"
echo "  • Dữ liệu: $PREFIX/share/$BIN"
