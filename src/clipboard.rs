//! Cầu nối clipboard hệ thống → trang (Linux + macOS).
//!
//! WebKitGTK KHÔNG đưa ảnh trong clipboard hệ thống vào nội dung web: sự kiện
//! `paste` ở trang có `clipboardData` rỗng hoàn toàn (types=[], items=[],
//! files=[]) dù phía GTK vẫn đọc được `image/png`; còn
//! `navigator.clipboard.read()` bị chặn (NotAllowedError). WKWebView nhúng
//! (không phải Safari) cũng dính tương tự: ảnh từ NSPasteboard không bao giờ
//! thành File trong paste event. Vì vậy mọi trang chat đều không dán được ảnh
//! bằng Ctrl+V/⌘V. (Windows/WebView2 là Chromium: native dán ảnh tốt, không
//! cần cầu nối.)
//!
//! Luồng vá: shim.js chặn `paste` thiếu dữ liệu (`paste-clip-image`) → hàm
//! bridge đọc ảnh từ clipboard (GTK Pixbuf / NSPasteboard), nén PNG, mã hoá
//! base64 rồi gọi `__rmchatShim.pasteImage(b64)` trong webview đã gửi yêu
//! cầu; shim phát lại sự kiện paste tự dựng có File image/png cho trang (đã
//! thử nghiệm hoạt động trên WebKitGTK 2.50: ClipboardEvent với
//! clipboardData nhận DataTransfer; các trang chat không kiểm tra isTrusted).

/// Trang nhờ đọc ảnh clipboard. `id` là account của webview đã gửi yêu cầu.
pub fn bridge(app: &mut crate::App, id: u32) {
    use base64::Engine;

    let Some(wv) = app.webviews.get(&id) else { return };
    // Không có ảnh (clipboard trống/chỉ text) → trả chuỗi rỗng để shim bỏ qua.
    let png = read_clipboard_png();
    let b64 = base64::engine::general_purpose::STANDARD.encode(png.as_deref().unwrap_or(&[]));
    let _ = wv.evaluate_script(&format!(
        "window.__rmchatShim && __rmchatShim.pasteImage('{b64}')"
    ));
}

// ---------- Linux: gtk::Clipboard (WebKitGTK) ----------

#[cfg(target_os = "linux")]
fn read_clipboard_png() -> Option<Vec<u8>> {
    let display = gtk::gdk::Display::default()?;
    let clip = gtk::Clipboard::default(&display)?;
    // wait_for_image chặn vòng lặp GTK đến khi chủ clipboard trả dữ liệu —
    // với chủ ngoài (xclip, screenshot tool…) là một IPC bản địa rất nhanh.
    let px = clip.wait_for_image()?;
    pixbuf_to_png(&px)
}

/// Pixbuf GTK → PNG bytes. Tự trải hàng vì Pixbuf có thể đệm thêm byte cuối
/// mỗi dòng (rowstride); chỉ nhận 1/2/3/4 kênh (grayscale, gray+alpha, RGB, RGBA).
#[cfg(target_os = "linux")]
fn pixbuf_to_png(px: &gtk::gdk_pixbuf::Pixbuf) -> Option<Vec<u8>> {
    let (w, h) = (px.width() as u32, px.height() as u32);
    if w == 0 || h == 0 || w > 16_384 || h > 16_384 {
        return None;
    }
    let stride = px.rowstride() as usize;
    let n = px.n_channels() as usize;
    let bytes = px.pixel_bytes()?.to_vec();
    let mut rgba = Vec::with_capacity((w as usize) * (h as usize) * 4);
    for row in 0..h as usize {
        let base = row * stride;
        for col in 0..w as usize {
            let s = bytes.get(base + col * n..base + col * n + n)?;
            match n {
                3 => {
                    rgba.extend_from_slice(s);
                    rgba.push(255);
                }
                4 => rgba.extend_from_slice(s),
                1 => rgba.extend_from_slice(&[s[0], s[0], s[0], 255]),
                2 => rgba.extend_from_slice(&[s[0], s[0], s[0], s[1]]),
                _ => return None,
            }
        }
    }
    let img = image::RgbaImage::from_raw(w, h, rgba)?;
    let mut png = Vec::new();
    image::DynamicImage::ImageRgba8(img)
        .write_to(&mut std::io::Cursor::new(&mut png), image::ImageFormat::Png)
        .ok()?;
    Some(png)
}

// ---------- macOS: NSPasteboard (WKWebView nhúng) ----------

// WKWebView nhúng không đẩy ảnh NSPasteboard vào DOM như Safari. Đọc thẳng
// NSPasteboard: screenshot ⌘⇧4 và nhiều app để TIFF, "Copy Image" thường để
// PNG sẵn; TIFF chuyển PNG qua NSImage → NSBitmapImageRep.
#[cfg(target_os = "macos")]
fn read_clipboard_png() -> Option<Vec<u8>> {
    use objc2::AnyThread;
    use objc2::runtime::AnyObject;
    use objc2_app_kit::{
        NSBitmapImageFileType, NSBitmapImageRep, NSBitmapImageRepPropertyKey, NSImage,
        NSPasteboard, NSPasteboardTypePNG, NSPasteboardTypeTIFF,
    };
    use objc2_foundation::NSDictionary;

    let pb = NSPasteboard::generalPasteboard();

    // PNG sẵn trong pasteboard ("Copy Image" từ hầu hết trình duyệt).
    if let Some(data) = pb.dataForType(unsafe { NSPasteboardTypePNG }) {
        return Some(data.to_vec());
    }
    // TIFF (screenshot ⌘⇧4/⌘⇧5, nhiều app macOS) → PNG.
    let tiff = pb.dataForType(unsafe { NSPasteboardTypeTIFF })?;
    let img = NSImage::initWithData(NSImage::alloc(), &tiff)?;
    let tiff2 = img.TIFFRepresentation()?;
    let rep = NSBitmapImageRep::imageRepWithData(&tiff2)?;
    let props = NSDictionary::<NSBitmapImageRepPropertyKey, AnyObject>::new();
    // Safety: dictionary rỗng — "properties generic should be of the correct
    // type" thoả đáng, không có giá trị nào cần đúng kiểu.
    let png = unsafe { rep.representationUsingType_properties(NSBitmapImageFileType::PNG, &props) }?;
    Some(png.to_vec())
}

// ---------- Windows: WebView2 native, không cần cầu nối ----------
#[cfg(not(any(target_os = "linux", target_os = "macos")))]
fn read_clipboard_png() -> Option<Vec<u8>> {
    None
}
