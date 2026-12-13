// Menubar: icon vẽ tay (template), menu đầy đủ: cửa sổ, cài đặt, tập trung, thoát.

use muda::{Menu, MenuItem, PredefinedMenuItem};
use std::sync::{Arc, Mutex};
use tao::event_loop::EventLoopProxy;
use tray_icon::{TrayIcon, TrayIconBuilder};

use crate::Ev;

/// Wrapper chỉ dùng trên main thread: TrayIcon không Sync nhưng mọi truy cập
/// đều trong event loop chính.
#[derive(Clone, Copy)]
struct MainTray(*const TrayIcon);
unsafe impl Send for MainTray {}
unsafe impl Sync for MainTray {}

static TRAY: Mutex<Option<MainTray>> = Mutex::new(None);

/// Có icon khay hay không (Linux thiếu libayatana-appindicator thì không).
/// Không có khay thì "ẩn cửa sổ" thành thu nhỏ — ẩn đi là không còn đường
/// nào gọi cửa sổ lên lại.
static AVAILABLE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

pub fn available() -> bool {
    AVAILABLE.load(std::sync::atomic::Ordering::Relaxed)
}

/// Vẽ icon bong bóng chat 22x22. macOS: trắng trong suốt (template menubar,
/// hệ thống tự tô màu). Windows/Linux: thêm viền tối quanh bong bóng để thấy
/// rõ trên taskbar sáng lẫn tối.
fn draw_icon() -> tray_icon::Icon {
    let w = 22usize;
    let h = 22usize;
    let mut rgba = vec![0u8; w * h * 4];
    let inside = |x: usize, y: usize| {
        // Thân bong bóng: bo 4px trong khung (2,3)-(19,15); đuôi ở dưới-trái.
        let (x, y) = (x as f64, y as f64);
        let r = 4.0;
        let (x0, y0, x1, y1) = (2.0, 3.0, 19.0, 15.0);
        let in_box = x >= x0 && x <= x1 && y >= y0 && y <= y1;
        if !in_box {
            return false;
        }
        let near_l = x < x0 + r;
        let near_t = y < y0 + r;
        let near_r = x > x1 - r;
        let near_b = y > y1 - r;
        let corner = |cx: f64, cy: f64| (x - cx).hypot(y - cy) <= r;
        let corner_ok = !(near_l && near_t && !corner(x0 + r, y0 + r))
            && !(near_r && near_t && !corner(x1 - r, y0 + r))
            && !(near_l && near_b && !corner(x0 + r, y1 - r))
            && !(near_r && near_b && !corner(x1 - r, y1 - r));
        let tail = x >= 3.0 && x <= 7.0 && y >= y1 && y <= 20.0 && (x - 3.0) >= (y - y1);
        corner_ok || tail
    };
    let near = |x: usize, y: usize| -> bool {
        for dy in -1i32..=1 {
            for dx in -1i32..=1 {
                let nx = x as i32 + dx;
                let ny = y as i32 + dy;
                if nx >= 0 && ny >= 0 && (nx as usize) < w && (ny as usize) < h && inside(nx as usize, ny as usize) {
                    return true;
                }
            }
        }
        false
    };
    for y in 0..h {
        for x in 0..w {
            if inside(x, y) {
                let i = (y * w + x) * 4;
                rgba[i] = 255;
                rgba[i + 1] = 255;
                rgba[i + 2] = 255;
                rgba[i + 3] = 255;
            } else if near(x, y) {
                // Viền tối chỉ vẽ ngoài shape để cạnh không hòa với nền.
                let i = (y * w + x) * 4;
                rgba[i] = 30;
                rgba[i + 1] = 30;
                rgba[i + 2] = 32;
                rgba[i + 3] = 200;
            }
        }
    }
    tray_icon::Icon::from_rgba(rgba, w as u32, h as u32).expect("icon không hợp lệ")
}

pub fn init(proxy: EventLoopProxy<Ev>) {
    // libappindicator nạp động lúc chạy và panic nếu máy không có: bắt lại,
    // app chạy tiếp không có khay thay vì chết ngay khi mở.
    let ok = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| build(proxy))).unwrap_or(false);
    AVAILABLE.store(ok, std::sync::atomic::Ordering::Relaxed);
    if !ok {
        eprintln!("[tray] không dựng được icon khay (thiếu libayatana-appindicator3?) — chạy không có khay");
    }
}

fn build(proxy: EventLoopProxy<Ev>) -> bool {
    let menu = Menu::new();
    let show = MenuItem::with_id("show", "Ẩn/hiện RMChat", true, None);
    let focus = MenuItem::with_id("focus", "Bật/tắt tập trung", true, None);
    menu.append_items(&[&show, &focus, &PredefinedMenuItem::separator()]).ok();
    // macOS: quit của hệ thống đi qua NSApp terminate như ⌘Q. Windows/Linux:
    // thoát qua Ev::Quit để đi đúng luồng CloseRequested (hỏi trước khi thoát
    // + lưu state).
    #[cfg(target_os = "macos")]
    {
        let quit = PredefinedMenuItem::quit(Some("Thoát"));
        menu.append(&quit).ok();
    }
    #[cfg(not(target_os = "macos"))]
    {
        let quit = MenuItem::with_id("quit", "Thoát RMChat", true, None);
        menu.append(&quit).ok();
    }

    // Windows/Linux không có menubar hệ thống: các chức năng của menu AppKit
    // nằm ở đây, tái dùng đúng tag mà ipc::handle_menu hiểu.
    #[cfg(not(target_os = "macos"))]
    {
        let extra: [(&str, &str); 8] = [
            ("m1", "Tải lại trang"),
            ("m2", "Cài đặt…"),
            ("m25", "Hộp thư báo"),
            ("m4", "Thu gọn/mở rộng sidebar"),
            ("m20", "Phóng to chữ"),
            ("m21", "Thu nhỏ chữ"),
            ("m22", "Kích thước chữ gốc"),
            ("m30", "Khoá RMChat ngay"),
        ];
        let items: Vec<MenuItem> = extra
            .iter()
            .map(|(id, title)| MenuItem::with_id(id, title, true, None))
            .collect();
        menu.append(&PredefinedMenuItem::separator()).ok();
        for it in &items {
            menu.append(it).ok();
        }
    }

    let tray = TrayIconBuilder::new()
        .with_menu(Box::new(menu))
        .with_tooltip("RMChat")
        .with_icon(draw_icon())
        .build();
    let tray = match tray {
        Ok(t) => t,
        Err(e) => {
            eprintln!("[tray] {e}");
            return false;
        }
    };

    // Icon template chỉ tồn tại trên macOS (hệ thống tự tô màu theo theme).
    #[cfg(target_os = "macos")]
    {
        let _ = tray.set_icon_templated(Some(draw_icon()));
    }

    // Menu event → proxy (id "m<tag>" → Ev::Menu(tag) cho đúng luồng cũ).
    let proxy1 = proxy.clone();
    muda::MenuEvent::set_event_handler(Some(Arc::new(move |e: muda::MenuEvent| {
        let id: &str = e.id.as_ref();
        match id {
            "show" => {
                let _ = proxy1.send_event(Ev::TrayToggle);
            }
            "focus" => {
                let _ = proxy1.send_event(Ev::Menu(24));
            }
            "quit" => {
                let _ = proxy1.send_event(Ev::Quit);
            }
            other => {
                if let Some(tag) = other.strip_prefix('m').and_then(|t| t.parse::<u32>().ok()) {
                    let _ = proxy1.send_event(Ev::Menu(tag));
                }
            }
        }
    })));
    // Bấm trực tiếp icon: bật/hiện cửa sổ.
    let proxy2 = proxy.clone();
    tray_icon::TrayIconEvent::set_event_handler(Some(move |e: tray_icon::TrayIconEvent| {
        if let tray_icon::TrayIconEvent::Click { button: tray_icon::MouseButton::Left, button_state: tray_icon::MouseButtonState::Up, .. } = e {
            let _ = proxy2.send_event(Ev::TrayActivate);
        }
    }));

    // Tray không Send: giữ sống bằng leak; lưu con trỏ để cập nhật đếm.
    let leaked: &'static TrayIcon = Box::leak(Box::new(tray));
    if let Ok(mut g) = TRAY.lock() {
        *g = Some(MainTray(leaked as *const TrayIcon));
    }
    true
}

/// Đặt số unread cạnh icon menu bar (tuỳ chọn đếm trên menu bar).
pub fn set_count(n: u32) {
    let Ok(guard) = TRAY.lock() else { return };
    if let Some(t) = guard.as_ref() {
        let tray: &TrayIcon = unsafe { &*t.0 };
        if n > 0 {
            tray.set_title(Some(n.to_string()));
        } else {
            tray.set_title::<&str>(None);
        }
    }
}
