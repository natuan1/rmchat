#!/bin/bash
# Đóng .app thành .dmg để phát hành trên indievibe.net.
#
# Máy này chỉ có chứng chỉ "Apple Development", loại đó chỉ chạy trên thiết bị
# nằm trong provisioning profile nên vô dụng khi phát hành. Vì vậy bản dmg chỉ
# được ký ad-hoc: Gatekeeper sẽ chặn ở lần mở đầu, người dùng phải chuột phải >
# Mở (xem trang hỗ trợ). Có "Developer ID Application" thì đặt DEVID rồi chạy
# lại, script sẽ ký và notarize được.
set -e
cd "$(dirname "$0")"

APP=RMChat.app
VERSION=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
OUT=dist
DMG="$OUT/RMChat-$VERSION.dmg"

./bundle.sh release

if [ -n "${DEVID:-}" ]; then
	echo "Ký bằng: $DEVID"
	codesign --force --deep --options runtime --timestamp -s "$DEVID" "$APP"
else
	echo "Không có DEVID — ký ad-hoc (Gatekeeper sẽ chặn lần mở đầu)."
	codesign --force --deep -s - "$APP"
fi
codesign --verify --strict "$APP" && echo "Chữ ký hợp lệ."

mkdir -p "$OUT"
rm -f "$DMG"
STAGE=$(mktemp -d)
trap 'rm -rf "$STAGE"' EXIT
cp -R "$APP" "$STAGE/"
# Kéo vào đây là cài: thư mục Applications ngay trong ảnh đĩa.
ln -s /Applications "$STAGE/Applications"
hdiutil create -volname "RMChat $VERSION" -srcfolder "$STAGE" \
	-ov -format UDZO -quiet "$DMG"

echo
echo "$DMG"
echo "  $(du -h "$DMG" | cut -f1)"
echo "  sha256 $(shasum -a 256 "$DMG" | cut -d' ' -f1)"
