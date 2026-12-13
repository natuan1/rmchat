#!/bin/bash
# Đóng gói binary thành .app (UserNotifications và TCC cần bundle).
set -e
cd "$(dirname "$0")"
APP=RMChat.app
MODE=${1:-release}
BIN=target/$MODE/rmchat
# Luôn build: HTML/JS nhúng bằng include_str!, chỉ kiểm tra file binary tồn tại
# thì sửa giao diện xong đóng gói lại vẫn ra bản cũ.
if [ "$MODE" = "release" ]; then cargo build --release; else cargo build; fi
rm -rf "$APP"
mkdir -p "$APP/Contents/MacOS" "$APP/Contents/Resources"
cp "$BIN" "$APP/Contents/MacOS/RMChat"
cp assets/AppIcon.icns "$APP/Contents/Resources/AppIcon.icns"
VERSION=$(sed -n 's/^version = "\(.*\)"/\1/p' Cargo.toml | head -1)
cat > "$APP/Contents/Info.plist" <<EOF
<?xml version="1.0" encoding="UTF-8"?>
<!DOCTYPE plist PUBLIC "-//Apple//DTD PLIST 1.0//EN" "http://www.apple.com/DTDs/PropertyList-1.0.dtd">
<plist version="1.0">
<dict>
	<key>CFBundleIconFile</key>
	<string>AppIcon</string>
	<key>CFBundleName</key>
	<string>RMChat</string>
	<key>CFBundleDisplayName</key>
	<string>RMChat</string>
	<key>CFBundleExecutable</key>
	<string>RMChat</string>
	<key>CFBundleIdentifier</key>
	<string>vn.local.rmchat</string>
	<key>CFBundleInfoDictionaryVersion</key>
	<string>6.0</string>
	<key>CFBundlePackageType</key>
	<string>APPL</string>
	<key>CFBundleShortVersionString</key>
	<string>$VERSION</string>
	<key>CFBundleVersion</key>
	<string>1</string>
	<key>LSApplicationCategoryType</key>
	<string>public.app-category.social-networking</string>
	<key>LSMinimumSystemVersion</key>
	<string>13.0</string>
	<key>NSCameraUsageDescription</key>
	<string>RMChat cần camera khi bạn gọi video trong một dịch vụ nhắn tin.</string>
	<key>NSMicrophoneUsageDescription</key>
	<string>RMChat cần micro khi bạn gọi hoặc gửi tin nhắn thoại trong một dịch vụ nhắn tin.</string>
	<key>NSDownloadsFolderUsageDescription</key>
	<string>RMChat lưu file bạn tải từ các dịch vụ nhắn tin vào thư mục Tải về.</string>
</dict>
</plist>
EOF
echo "$(cd "$APP" && du -sh .)"
echo "Xong: $APP"
