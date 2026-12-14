// Lớp trừu tượng đa nền tảng. Trên macOS mọi hàm route sang macos.rs (vibrancy,
// menu AppKit, Secure Input, NSAlert/NSSavePanel). Trên Windows/Linux: hộp thoại
// dùng rfd, giao diện theo hệ thống, Secure Input là khái niệm riêng của macOS
// nên không cần.

#[cfg(target_os = "macos")]
pub use crate::macos::{
    confirm_quit, disable_secure_input, resize_vibrancy, save_panel, setup_menu, setup_vibrancy,
};

/// Giao diện sáng/tối: macOS ép AppKit; Windows ép dark titlebar; Linux để GTK
/// theo hệ thống (HTML tự đổi qua prefers-color-scheme).
#[cfg(target_os = "macos")]
pub fn set_appearance(window: &tao::window::Window, mode: &str) {
    let _ = window;
    crate::macos::set_appearance(mode);
}

// ==================== Windows ====================

#[cfg(target_os = "windows")]
pub fn set_appearance(window: &tao::window::Window, mode: &str) {
    use tao::platform::windows::WindowExtWindows;
    use windows::Win32::Graphics::Dwm::{DwmSetWindowAttribute, DWMWA_USE_IMMERSIVE_DARK_MODE};
    use windows::Win32::Foundation::HWND;
    use windows::Win32::UI::WindowsAndMessaging::{
        SetWindowPos, SWP_FRAMECHANGED, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOSIZE, SWP_NOZORDER,
    };

    let dark = match mode {
        "light" => false,
        "dark" => true,
        // "system": đọc registry AppsUseLightTheme; lỗi thì coi là sáng.
        _ => {
            use windows::Win32::System::Registry::{RegGetValueW, RRF_RT_REG_DWORD, HKEY_CURRENT_USER};
            let key: Vec<u16> = "Software\\Microsoft\\Windows\\CurrentVersion\\Themes\\Personalize\0"
                .encode_utf16()
                .collect();
            let value: Vec<u16> = "AppsUseLightTheme\0".encode_utf16().collect();
            let mut data: u32 = 1;
            let mut size = std::mem::size_of::<u32>() as u32;
            let light = unsafe {
                RegGetValueW(
                    HKEY_CURRENT_USER,
                    windows::core::PCWSTR::from_raw(key.as_ptr()),
                    windows::core::PCWSTR::from_raw(value.as_ptr()),
                    RRF_RT_REG_DWORD,
                    None,
                    Some(&mut data as *mut u32 as _),
                    Some(&mut size),
                )
            };
            light.is_err() || data != 0
        }
    };
    let hwnd = HWND(window.hwnd() as _);
    let val = windows::core::BOOL::from(dark);
    unsafe {
        let _ = DwmSetWindowAttribute(
            hwnd,
            DWMWA_USE_IMMERSIVE_DARK_MODE,
            &val as *const _ as *const _,
            std::mem::size_of::<windows::core::BOOL>() as u32,
        );
        // Nhiều bản Windows chỉ áp dụng sau một lần set position. Bắt buộc
        // giữ nguyên hình học (NOMOVE|NOSIZE) — thiếu cờ thì lệnh này kéo
        // cửa sổ về 0x0 ở góc (0,0) và app mở lên "không thấy chạy".
        let _ = SetWindowPos(
            hwnd,
            None,
            0,
            0,
            0,
            0,
            SWP_NOMOVE | SWP_NOSIZE | SWP_FRAMECHANGED | SWP_NOZORDER | SWP_NOACTIVATE,
        );
    }
}

/// AUMID riêng cho toast. Windows chỉ hiện toast của app chưa đóng gói (không
/// MSIX) khi AUMID có đăng ký: trước đây mượn AUMID của PowerShell nên mọi
/// thông báo hiện tên "Windows PowerShell". Đăng ký vào
/// HKCU\Software\Classes\AppUserModelId\<AUMID> (DisplayName + IconUri) là
/// cách Microsoft hướng dẫn cho app Win32 không có shortcut mang AUMID.
#[cfg(target_os = "windows")]
pub const AUMID: &str = "RMChat.RMChat";

/// Gán AUMID cho cả tiến trình (gọi một lần lúc khởi động, trước khi dựng
/// window/tray). Không có dòng này thì toast mang đúng tên + icon RMChat
/// (nhờ đăng ký registry bên dưới) nhưng cửa sổ lại mang định danh ngầm theo
/// đường dẫn exe: taskbar không gộp với shortcut đã pin, badge số chưa đọc
/// và toast rơi vào hai "app" khác nhau trên thanh tác vụ.
#[cfg(target_os = "windows")]
pub fn set_process_aumid() {
    use windows::core::PCWSTR;
    use windows::Win32::UI::Shell::SetCurrentProcessExplicitAppUserModelID;
    let wide: Vec<u16> = AUMID
        .encode_utf16()
        .chain(std::iter::once(0))
        .collect();
    unsafe {
        // Trả S_FALSE nếu đã đặt trước đó — vô hại.
        let _ = SetCurrentProcessExplicitAppUserModelID(PCWSTR::from_raw(wide.as_ptr()));
    }
}

/// Các nền tảng khác: macOS/Linux không dùng AUMID — giữ để gọi mà không cần cfg.
#[cfg(not(target_os = "windows"))]
pub fn set_process_aumid() {}

/// Đăng ký AUMID (idempotent, gọi lúc khởi động). Lỗi thì trả false để
/// notify quay về AUMID PowerShell — có thông báo vẫn hơn không.
#[cfg(target_os = "windows")]
pub fn register_aumid() -> bool {
    use windows::core::PCWSTR;
    use windows::Win32::System::Registry::{
        RegCloseKey, RegCreateKeyExW, RegSetValueExW, HKEY, HKEY_CURRENT_USER, KEY_WRITE, REG_OPTION_NON_VOLATILE, REG_SZ,
    };

    // Icon phải là file trên đĩa: chép PNG nhúng sẵn ra thư mục dữ liệu local.
    let icon = crate::state::webstores_dir().with_file_name("toast-icon.png");
    if !icon.exists() && std::fs::write(&icon, crate::assets::APP_ICON_128).is_err() {
        return false;
    }
    let wide = |s: &str| s.encode_utf16().chain(std::iter::once(0)).collect::<Vec<u16>>();
    let subkey = wide(&format!("Software\\Classes\\AppUserModelId\\{AUMID}"));
    let mut key = HKEY::default();
    unsafe {
        let rc = RegCreateKeyExW(
            HKEY_CURRENT_USER,
            PCWSTR::from_raw(subkey.as_ptr()),
            None,
            PCWSTR::null(),
            REG_OPTION_NON_VOLATILE,
            KEY_WRITE,
            None,
            &mut key,
            None,
        );
        if rc.is_err() {
            return false;
        }
        let mut ok = true;
        for (name, value) in [("DisplayName", "RMChat".to_string()), ("IconUri", icon.to_string_lossy().into_owned())] {
            let n = wide(name);
            let v = wide(&value);
            let bytes = std::slice::from_raw_parts(v.as_ptr() as *const u8, v.len() * 2);
            ok &= RegSetValueExW(key, PCWSTR::from_raw(n.as_ptr()), None, REG_SZ, Some(bytes)).is_ok();
        }
        let _ = RegCloseKey(key);
        ok
    }
}

// ==================== Linux ====================

#[cfg(target_os = "linux")]
pub fn set_appearance(_window: &tao::window::Window, _mode: &str) {}

/// Badge số chưa đọc trên dock: Ubuntu Dock / KDE / Plank đọc qua
/// com.canonical.Unity.LauncherEntry, khớp theo tên file .desktop mà
/// install.sh cài (rmchat.desktop).
#[cfg(target_os = "linux")]
pub fn set_badge(window: &tao::window::Window, count: u32) {
    use tao::platform::unix::WindowExtUnix;
    window.set_badge_count((count > 0).then_some(count as i64), Some("rmchat.desktop".into()));
}

/// Badge trên nút taskbar: overlay icon 16px — chấm đỏ có số (1–9, "9+").
#[cfg(target_os = "windows")]
pub fn set_badge(window: &tao::window::Window, count: u32) {
    use tao::platform::windows::WindowExtWindows;
    if count == 0 {
        window.set_overlay_icon(None);
        return;
    }
    let (rgba, n) = badge_icon(count);
    if let Ok(icon) = tao::window::Icon::from_rgba(rgba, n, n) {
        window.set_overlay_icon(Some(&icon));
    }
}

/// Vẽ chấm đỏ 16x16 + số bằng font bitmap 3x5 (không kéo thêm thư viện font).
#[cfg(target_os = "windows")]
fn badge_icon(count: u32) -> (Vec<u8>, u32) {
    const N: usize = 16;
    const FONT: [[u8; 5]; 11] = [
        [7, 5, 5, 5, 7], [2, 6, 2, 2, 7], [7, 1, 7, 4, 7], [7, 1, 7, 1, 7], [5, 5, 7, 1, 1],
        [7, 4, 7, 1, 7], [7, 4, 7, 5, 7], [7, 1, 1, 1, 1], [7, 5, 7, 5, 7], [7, 5, 7, 1, 7],
        [0, 2, 7, 2, 0], // '+'
    ];
    let mut px = vec![0u8; N * N * 4];
    let c = (N as f64 - 1.0) / 2.0;
    for y in 0..N {
        for x in 0..N {
            let d = ((x as f64 - c).powi(2) + (y as f64 - c).powi(2)).sqrt();
            let a = (c + 0.5 - d).clamp(0.0, 1.0);
            if a > 0.0 {
                let i = (y * N + x) * 4;
                px[i..i + 4].copy_from_slice(&[229, 57, 53, (a * 255.0) as u8]);
            }
        }
    }
    let glyphs: Vec<usize> = if count > 9 { vec![9, 10] } else { vec![count as usize] };
    // Mỗi glyph 3 cột, phóng 2x (6x10), cách nhau 1px; căn giữa.
    let scale = if glyphs.len() == 1 { 2 } else { 1 };
    let gw = 3 * scale;
    let total_w = glyphs.len() * gw + (glyphs.len() - 1);
    let gh = 5 * scale;
    let (ox, oy) = ((N - total_w) / 2, (N - gh) / 2);
    for (gi, g) in glyphs.iter().enumerate() {
        for row in 0..5 {
            for col in 0..3 {
                if FONT[*g][row] & (4 >> col) == 0 {
                    continue;
                }
                for sy in 0..scale {
                    for sx in 0..scale {
                        let x = ox + gi * (gw + 1) + col * scale + sx;
                        let y = oy + row * scale + sy;
                        let i = (y * N + x) * 4;
                        px[i..i + 4].copy_from_slice(&[255, 255, 255, 255]);
                    }
                }
            }
        }
    }
    (px, N as u32)
}

// ==================== Windows/Linux chung (rfd + menu) ====================

#[cfg(not(target_os = "macos"))]
pub fn confirm_quit() -> bool {
    // Linux: rfd 0.15 dùng xdg-portal, hộp thoại tin nhắn phải nhờ zenity —
    // máy không có zenity thì trả "No" và nút Thoát không bao giờ thoát được.
    // Dùng thẳng GTK (đã chạy sẵn trong tiến trình).
    #[cfg(target_os = "linux")]
    {
        use gtk::prelude::*;
        let d = gtk::MessageDialog::new(
            None::<&gtk::Window>,
            gtk::DialogFlags::MODAL,
            gtk::MessageType::Warning,
            gtk::ButtonsType::None,
            "Thoát RMChat?",
        );
        d.add_button("Huỷ", gtk::ResponseType::No);
        d.add_button("Thoát", gtk::ResponseType::Yes);
        d.set_default_response(gtk::ResponseType::Yes);
        d.set_position(gtk::WindowPosition::Center);
        d.set_secondary_text(Some("Các tài khoản đang thức sẽ ngủ và không nhận thông báo cho tới khi bạn mở lại."));
        d.set_keep_above(true);
        let r = d.run();
        d.close();
        return r == gtk::ResponseType::Yes;
    }
    #[cfg(not(target_os = "linux"))]
    return rfd::MessageDialog::new()
        .set_title("Thoát RMChat?")
        .set_level(rfd::MessageLevel::Warning)
        .set_description("Các tài khoản đang thức sẽ ngủ và không nhận thông báo cho tới khi bạn mở lại.")
        .set_buttons(rfd::MessageButtons::YesNo)
        .show()
        == rfd::MessageDialogResult::Yes;
}

#[cfg(not(target_os = "macos"))]
pub fn save_panel(default_name: &str) -> Option<std::path::PathBuf> {
    #[cfg(target_os = "linux")]
    {
        // Cùng lý do với confirm_quit: hộp thoại GTK có sẵn, không phụ thuộc
        // portal. None = người dùng huỷ → tải về thư mục mặc định.
        use gtk::prelude::*;
        let d = gtk::FileChooserDialog::with_buttons(
            Some("Lưu tệp"),
            None::<&gtk::Window>,
            gtk::FileChooserAction::Save,
            &[("Huỷ", gtk::ResponseType::Cancel), ("Lưu", gtk::ResponseType::Accept)],
        );
        d.set_current_name(default_name);
        d.set_do_overwrite_confirmation(true);
        if let Some(dl) = dirs_download() {
            let _ = d.set_current_folder(dl);
        }
        let r = d.run();
        let path = if r == gtk::ResponseType::Accept { d.filename() } else { None };
        d.close();
        return path;
    }
    #[cfg(not(target_os = "linux"))]
    return rfd::FileDialog::new().set_file_name(default_name).save_file();
}

#[cfg(target_os = "linux")]
fn dirs_download() -> Option<std::path::PathBuf> {
    let home = std::env::var_os("HOME").map(std::path::PathBuf::from)?;
    let d = home.join("Downloads");
    d.is_dir().then_some(d)
}

/// Trên Windows/Linux không có menubar hệ thống: các chức năng của menu AppKit
/// đã nằm trong menu tray (xem tray::init).
#[cfg(not(target_os = "macos"))]
pub fn setup_menu(_proxy: tao::event_loop::EventLoopProxy<crate::Ev>) {}

#[cfg(not(target_os = "macos"))]
pub fn setup_vibrancy(_window: &tao::window::Window) {}

#[cfg(not(target_os = "macos"))]
pub fn resize_vibrancy(_window: &tao::window::Window, _collapsed: bool) {}

#[cfg(not(target_os = "macos"))]
pub fn disable_secure_input() {}

/// Icon ứng dụng 128px cho cửa sổ (taskbar) trên Windows/Linux.
#[cfg(not(target_os = "macos"))]
pub fn app_icon() -> Option<tao::window::Icon> {
    let rgba = crate::assets::APP_ICON_128;
    let img = image::load_from_memory(rgba).ok()?;
    let img = img.to_rgba8();
    let (w, h) = img.dimensions();
    tao::window::Icon::from_rgba(img.into_raw(), w, h).ok()
}

#[cfg(target_os = "macos")]
pub fn app_icon() -> Option<tao::window::Icon> {
    None
}
