// RMChat — bản dựng lại MChat bằng Rust (wry + tao). Xem SPEC.md.
// Windows bản release: ứng dụng GUI, không bật kèm cửa sổ console đen.
#![cfg_attr(all(windows, not(debug_assertions)), windows_subsystem = "windows")]

mod assets;
mod blocker;
mod catalog;
mod clipboard;
mod history;
mod ipc;
#[cfg(target_os = "macos")]
mod macos;
mod notify;
mod platform;
mod state;
mod tray;
mod webviews;

use std::collections::{HashMap, HashSet};
use tao::dpi::LogicalSize;
use tao::event::{Event, StartCause, WindowEvent};
use tao::event_loop::{ControlFlow, EventLoop, EventLoopProxy};
#[cfg(target_os = "macos")]
use tao::platform::macos::WindowBuilderExtMacOS;
use tao::window::{Window, WindowBuilder};

/// Báo lỗi dựng UI rồi thoát: thiếu WebView2 Runtime (Windows) / WebKitGTK
/// hỏng (Linux) — báo rõ thay vì tắt im lặng. Dùng chung cho lần thử đầu và
/// lần thử lại sau khi dọn webview mồ côi.
fn ui_fatal(e: wry::Error) -> ! {
    #[cfg(not(target_os = "macos"))]
    let _ = rfd::MessageDialog::new()
        .set_title("RMChat không khởi động được")
        .set_level(rfd::MessageLevel::Error)
        .set_description(format!(
            "Không tạo được trình duyệt nhúng: {e}\n\nWindows: cài Microsoft Edge WebView2 Runtime.\nLinux: cài libwebkit2gtk-4.1."
        ))
        .show();
    eprintln!("[rmchat] không dựng được UI: {e}");
    std::process::exit(1);
}
use wry::{WebContext, WebView};

/// Số đang hiện trên badge thanh tác vụ/dock (Windows/Linux), tránh gọi lại khi không đổi.
#[cfg(not(target_os = "macos"))]
pub static BADGE_SHOWN: std::sync::atomic::AtomicU32 = std::sync::atomic::AtomicU32::new(0);

pub static ASKS_DOWNLOAD_LOCATION: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

#[derive(Debug)]
pub enum Ev {
    Ipc { src: ipc::Src, url: String, body: String },
    NotifClick(notify::NotifRef),
    TrayToggle,
    TrayActivate,
    /// Menu bar action (tag từ NSMenuItem).
    Menu(u32),
    /// Audit: JS cần chạy trên trang sau khi load xong ("RAIL ..." = chạy trên rail).
    Audit(String),
    /// Thoát từ tray (Windows/Linux): đi đúng luồng CloseRequested.
    Quit,
}

pub struct App {
    pub window: Window,
    pub proxy: EventLoopProxy<Ev>,
    pub p: state::Persisted,
    pub ui: WebView,
    /// Context chung của sidebar + sheet (xem webviews::ui_context).
    pub ui_ctx: WebContext,
    pub overlay: Option<WebView>,
    pub overlay_kind: String,
    pub webviews: HashMap<u32, WebView>,
    pub unread: HashMap<u32, ipc::Unread>,
    /// Dòng xem trước gần nhất của từng account (cho sidebar).
    pub previews: HashMap<u32, String>,
    /// Account có ô mật khẩu đang focus (để tắt Secure Input đúng lúc).
    pub pw_accounts: HashSet<u32>,
    /// Kiểm tra Telegram hẹn trước: (lúc chạy, account, js id).
    pub pending_check: Option<(std::time::Instant, u32, String)>,
    /// Ghi state.json gộp: kéo/co giãn cửa sổ sinh hàng chục sự kiện mỗi giây,
    /// ghi đĩa mỗi lần là thừa; ghi một lần khi dừng tay.
    pub save_at: Option<std::time::Instant>,
    /// Đang ở màn khoá (xem App::lock).
    pub locked: bool,
    /// Mức zoom hiện tại của trang.
    pub zoom: f64,
    pub db: history::DbHandle,
}

/// Linux + driver NVIDIA độc quyền: renderer DMA-BUF của WebKitGTK hay ra
/// cửa sổ trắng/đen hoặc crash GPU process (lỗi đã biết của WebKitGTK 2.42+).
/// Tắt nó trước khi WebKit khởi tạo; người dùng tự đặt biến thì tôn trọng.
#[cfg(target_os = "linux")]
fn linux_gpu_workarounds() {
    if std::env::var_os("WEBKIT_DISABLE_DMABUF_RENDERER").is_none()
        && std::path::Path::new("/proc/driver/nvidia/version").exists()
    {
        // SAFETY: gọi đầu main, chưa có thread nào khác đọc môi trường.
        unsafe { std::env::set_var("WEBKIT_DISABLE_DMABUF_RENDERER", "1") };
    }
}

/// Cổng cục bộ dùng làm khoá "chỉ một bản chạy". Hai bản cùng chạy sẽ cùng
/// ghi state.json và cùng mở thư mục phiên của từng tài khoản (WebKit/WebView2
/// không chịu hai tiến trình dùng chung một profile).
const SINGLE_INSTANCE_ADDR: &str = "127.0.0.1:47613";

/// Giữ khoá một bản chạy. None = đã có bản đang chạy (đã nhờ nó hiện cửa sổ lên), bản này thoát.
fn other_instance_running() -> Option<std::net::TcpListener> {
    match std::net::TcpListener::bind(SINGLE_INSTANCE_ADDR) {
        Ok(l) => Some(l),
        Err(_) => {
            use std::io::Write;
            let addr = SINGLE_INSTANCE_ADDR.parse().ok()?;
            match std::net::TcpStream::connect_timeout(&addr, std::time::Duration::from_millis(800)) {
                Ok(mut s) => {
                    let _ = s.write_all(b"RMCHAT-SHOW\n");
                    None
                }
                // Cổng bị chương trình khác chiếm: không khoá được thì vẫn chạy.
                Err(_) => Some(std::net::TcpListener::bind("127.0.0.1:0").ok()?),
            }
        }
    }
}

fn main() {
    // Windows: chốt định danh app (AUMID) trước khi dựng window/tray để
    // toast + badge + taskbar gộp chung một nhóm (xem platform::set_process_aumid).
    platform::set_process_aumid();

    #[cfg(target_os = "linux")]
    linux_gpu_workarounds();

    let Some(listener) = other_instance_running() else {
        eprintln!("RMChat đang chạy — đưa cửa sổ đang mở lên.");
        return;
    };

    let event_loop: EventLoop<Ev> = tao::event_loop::EventLoopBuilder::<Ev>::with_user_event().build();
    let proxy = event_loop.create_proxy();
    {
        let p = proxy.clone();
        std::thread::spawn(move || {
            use std::io::Read;
            for s in listener.incoming().flatten() {
                let mut buf = [0u8; 16];
                let _ = s.set_read_timeout(Some(std::time::Duration::from_millis(500)));
                let mut s = s;
                if s.read(&mut buf).map(|n| buf[..n].starts_with(b"RMCHAT-SHOW")).unwrap_or(false) {
                    let _ = p.send_event(Ev::TrayActivate);
                }
            }
        });
    }


    // Thông báo + tray + menu (menu AppKit trên macOS; tray menu mở rộng trên
    // Windows/Linux; vibrancy dựng sau khi có cửa sổ).
    blocker::init();
    let proxy_keep = proxy.clone();
    notify::init(proxy.clone());
    tray::init(proxy.clone());
    platform::setup_menu(proxy.clone());


    let boot = state::load();
    ASKS_DOWNLOAD_LOCATION.store(boot.settings.asks_download_location, std::sync::atomic::Ordering::Relaxed);
    let frame = boot.window_frame;
    let builder = WindowBuilder::new()
        .with_title("RMChat")
        .with_inner_size(LogicalSize::new(
            frame.map(|f| f.2).unwrap_or(1160.0),
            frame.map(|f| f.3).unwrap_or(700.0),
        ))
        .with_min_inner_size(LogicalSize::new(700.0, 500.0));
    // macOS: titlebar trong suốt + ẩn (vibrancy + traffic lights riêng); hệ
    // điều hành khác giữ titlebar chuẩn.
    #[cfg(target_os = "macos")]
    let builder = builder.with_titlebar_transparent(true).with_title_hidden(true);
    let window = builder.build(&event_loop).expect("không dựng được cửa sổ");
    if let Some((x, y, w, _)) = frame {
        // Chỉ khôi phục vị trí nếu thanh tiêu đề vẫn nằm trên một màn hình đang
        // cắm (tháo màn hình phụ → cửa sổ mở ra ngoài tầm nhìn).
        let on_screen = window.available_monitors().any(|m| {
            let s = m.scale_factor();
            let p = m.position().to_logical::<f64>(s);
            let z = m.size().to_logical::<f64>(s);
            let cx = x + w.min(200.0) / 2.0;
            cx >= p.x && cx <= p.x + z.width && y + 10.0 >= p.y && y + 10.0 <= p.y + z.height
        });
        if on_screen {
            window.set_outer_position(tao::dpi::LogicalPosition::new(x, y));
        }
    }
    // Icon cửa sổ / taskbar trên Windows và Linux.
    #[cfg(not(target_os = "macos"))]
    {
        if let Some(icon) = platform::app_icon() {
            window.set_window_icon(Some(icon));
        }
    }

    platform::setup_vibrancy(&window);
    platform::set_appearance(&window, &boot.settings.appearance);


    #[cfg(target_os = "linux")]
    webviews::host::init(&window);
    webviews::purge_pending_stores();

    let db = history::DbHandle::spawn();
    let mut ui_ctx = webviews::ui_context();
    let ui = match webviews::build_ui(&window, &proxy, boot.sidebar_collapsed, &mut ui_ctx) {
        Ok(ui) => ui,
        // Windows: webview mồ côi của instance chết còn giữ khóa user data
        // folder (0x800700AA) — dọn rồi thử lại đúng một lần trước khi báo
        // lỗi thật (không có nhánh này người dùng phải mở Task Manager thủ công).
        #[cfg(target_os = "windows")]
        Err(e) if webviews::is_lock_error(&e) => {
            webviews::kill_orphan_webviews();
            std::thread::sleep(std::time::Duration::from_millis(600));
            ui_ctx = webviews::ui_context();
            match webviews::build_ui(&window, &proxy, boot.sidebar_collapsed, &mut ui_ctx) {
                Ok(ui) => ui,
                Err(e) => ui_fatal(e),
            }
        }
        Err(e) => ui_fatal(e),
    };

    let p = boot;
    let webviews: HashMap<u32, WebView> = HashMap::new();

    let active = p
        .active_account
        .filter(|id| p.accounts.iter().any(|a| a.id == *id && a.workspace == p.current_workspace));
    let target_active = active.or_else(|| {
        p.accounts.iter().find(|a| a.workspace == p.current_workspace).map(|a| a.id)
    });

    let mut app = App {
        window,
        proxy,
        p,
        ui,
        ui_ctx,
        overlay: None,
        overlay_kind: String::new(),
        webviews,
        unread: HashMap::new(),
        previews: HashMap::new(),
        pw_accounts: HashSet::new(),
        pending_check: None,
        save_at: None,
        locked: false,
        zoom: 1.0,
        db,
    };

    // Khôi phục: dựng webview cho account của workspace hiện tại, tới awake_limit.
    let in_ws: Vec<u32> = app
        .p
        .accounts
        .iter()
        .filter(|a| a.workspace == app.p.current_workspace)
        .map(|a| a.id)
        .collect();
    // awake_limit == 0 là "không giới hạn" (xem enforce_awake_limit). max(1) ở
    // đây hiểu ngược thành "chỉ 1 account", nên chỉ account đầu danh sách được
    // dựng webview.
    let limit = if app.p.settings.awake_limit == 0 {
        in_ws.len()
    } else {
        app.p.settings.awake_limit as usize
    };
    let active_before = target_active;
    // Account đang mở phải nằm trong số được dựng dù nó đứng thứ mấy: thiếu nó
    // là khởi động xong vùng nội dung trống trơn, không có gì hiện.
    let mut boot_ids: Vec<u32> = in_ws.iter().copied().take(limit).collect();
    if let Some(id) = active_before {
        if !boot_ids.contains(&id) {
            if boot_ids.len() >= limit.max(1) {
                boot_ids.pop();
            }
            boot_ids.push(id);
        }
    }
    for id in boot_ids.iter() {
        let acc = app.p.accounts.iter().find(|a| a.id == *id).cloned().unwrap();
        let bounds = webviews::account_rect(&app.window, app.p.sidebar_collapsed);
        let visible = active_before == Some(acc.id);
        let mut ctx = webviews::make_store_ctx(&acc);
        if let Ok(wv) = webviews::build_account(&app.window, &app.proxy, &acc, bounds, visible, &mut ctx) {
            app.webviews.insert(acc.id, wv);
        }
    }
    if let Some(id) = active_before {
        app.p.active_account = Some(id);
    }
    webviews::relayout(&app.window, &app.ui, &app.webviews, app.p.sidebar_collapsed);
    platform::resize_vibrancy(&app.window, app.p.sidebar_collapsed);
    if let Ok(kind) = std::env::var("RMCHAT_AUDIT") {
        // "account:<id>" mở sheet của đúng tài khoản đó; các kind khác không có tham số.
        match kind.split_once(':') {
            Some((k, arg)) => {
                let id = arg.parse().ok();
                app.open_overlay_arg(k, id);
            }
            None => app.open_overlay(&kind),
        }
    }
    if std::env::var("RMCHAT_AUDIT_CLICK").as_deref() == Ok("rail") {
        let proxy2 = proxy_keep.clone();
        std::thread::spawn(move || {
            std::thread::sleep(std::time::Duration::from_millis(3500));
            let _ = proxy2.send_event(Ev::Audit(
                "RAIL setTimeout(() => { ['add','inbox-btn','collapse','settings','ws-btn','ws-add'].forEach((id, i) => setTimeout(() => { const b = document.getElementById(id); if (b) b.click(); }, i * 800)); }, 300); true".to_string(),
            ));
        });
    }

    event_loop.run(move |event, target, control_flow| {
        // Mặc định chờ; các nhánh đặc biệt (hẹn Telegram) đổi sang WaitUntil.
        match event {
            Event::NewEvents(StartCause::Init) => {
                *control_flow = ControlFlow::Wait;
                // GTK (Linux): bounds đặt trước khi cửa sổ map chỉ thành size
                // request; hẹn một lần relayout lại sau khi expose.
                #[cfg(not(target_os = "macos"))]
                {
                    let p2 = app.proxy.clone();
                    std::thread::spawn(move || {
                        std::thread::sleep(std::time::Duration::from_millis(1500));
                        let _ = p2.send_event(Ev::Menu(499));
                    });
                }
            }
            Event::MainEventsCleared => {
                let now = std::time::Instant::now();
                // Hẹn kiểm tra Telegram: chạy ở đây (không chỉ khi
                // ResumeTimeReached) vì sự kiện khác có thể đánh thức vòng lặp
                // đúng lúc và nuốt mất mốc hẹn.
                if app.pending_check.as_ref().is_some_and(|p| p.0 <= now) {
                    ipc::run_pending_check(&mut app);
                }
                if app.save_at.is_some_and(|t| t <= now) {
                    app.save_at = None;
                    app.save();
                }
                // Đặt lại mỗi vòng: trước đây chỉ gán WaitUntil mà không trả về
                // Wait, nên sau khi hẹn Telegram chạy xong vòng lặp kẹt ở một
                // WaitUntil đã qua → thức liên tục, ăn CPU tới lúc thoát.
                let next = [app.pending_check.as_ref().map(|p| p.0), app.save_at]
                    .into_iter()
                    .flatten()
                    .filter(|t| *t > now)
                    .min();
                // Exit (đóng cửa sổ/Thoát) đặt trong cùng vòng thì giữ nguyên.
                if *control_flow != ControlFlow::Exit {
                    *control_flow = match next {
                        Some(t) => ControlFlow::WaitUntil(t),
                        None => ControlFlow::Wait,
                    };
                }
            }
            Event::LoopDestroyed => {
                if app.save_at.take().is_some() {
                    app.save();
                }
            }
            Event::UserEvent(Ev::Ipc { src, url, body }) => {
                ipc::handle(&mut app, src, url, body);
                ipc::update_dock(&app, target);
            }
            Event::UserEvent(Ev::NotifClick(r)) => {
                ipc::handle_notif_click(&mut app, &r);
                ipc::update_dock(&app, target);
                if let Some((at, _, _)) = app.pending_check {
                    *control_flow = ControlFlow::WaitUntil(at);
                }
            }
            Event::UserEvent(Ev::Audit(js)) => {
                if std::env::var("RMCHAT_DEBUG").is_ok() {
                    eprintln!("[audit] chạy JS audit");
                }
                if let Some(rest) = js.strip_prefix("RAIL ") {
                    let _ = app.ui.evaluate_script(rest);
                } else if let Some(rest) = js.strip_prefix("OVERLAY:") {
                    // chỉ chạy nếu overlay hiện tại đúng kind đã hẹn
                    let want = rest.split('\u{1}').next().unwrap_or("");
                    let script = rest.split('\u{1}').nth(1).unwrap_or("");
                    if app.overlay_kind == want {
                        if let Some(wv) = app.overlay.as_ref() {
                            let _ = wv.evaluate_script(script);
                        }
                    }
                }
            }
            Event::UserEvent(Ev::Menu(tag)) => {
                if std::env::var("RMCHAT_DEBUG").is_ok() {
                    eprintln!("[menu] tag={tag}");
                }
                ipc::handle_menu(&mut app, tag);
            }
            Event::UserEvent(Ev::TrayToggle) => {
                // Windows: cửa sổ thu nhỏ xuống taskbar vẫn is_visible() == true,
                // nên "Hiện/Ẩn" trên tray lại ẩn hẳn nó thay vì đưa lên. Thu nhỏ
                // thì coi như đang ẩn: khôi phục.
                #[cfg(target_os = "windows")]
                if app.window.is_minimized() {
                    app.window.set_visible(true);
                    app.window.set_minimized(false);
                    app.window.set_focus();
                    return;
                }
                let v = !app.window.is_visible();
                app.window.set_visible(v);
                if v {
                    app.window.set_focus();
                } else {
                    platform::disable_secure_input();
                }
            }
            Event::UserEvent(Ev::TrayActivate) => {
                app.window.set_visible(true);
                app.window.set_minimized(false);
                app.window.set_focus();
            }
            Event::UserEvent(Ev::Quit) => {
                // Thoát từ tray: đi cùng luồng CloseRequested (hỏi + lưu).
                platform::disable_secure_input();
                if app.p.settings.asks_before_quit && !platform::confirm_quit() {
                    *control_flow = ControlFlow::Wait;
                    return;
                }
                app.remember_frame();
                app.save();
                *control_flow = ControlFlow::Exit;
            }
            Event::WindowEvent { event: WindowEvent::CloseRequested, .. } => {
                platform::disable_secure_input();
                if app.p.settings.asks_before_quit && !platform::confirm_quit() {
                    *control_flow = ControlFlow::Wait;
                    return;
                }
                app.remember_frame();
                app.save();
                *control_flow = ControlFlow::Exit;
            }
            Event::WindowEvent { event: WindowEvent::Resized(_size), .. } => {
                // Windows: thu nhỏ cửa sổ bắn Resized(0x0). Ép mọi webview về
                // 1x1 rồi phóng lại khi khôi phục làm trang chat reflow — mất
                // vị trí cuộn, Zalo/Messenger nhảy về cuối. Bỏ qua lần này;
                // khôi phục sẽ có Resized với kích thước thật.
                #[cfg(target_os = "windows")]
                if _size.width == 0 || _size.height == 0 {
                    return;
                }
                webviews::relayout(&app.window, &app.ui, &app.webviews, app.p.sidebar_collapsed);
                platform::resize_vibrancy(&app.window, app.p.sidebar_collapsed);
                app.relayout_overlay();
                // ⌘Q đi qua NSApp terminate: và không sinh CloseRequested, nên
                // khung cửa sổ phải được ghi lại khi nó đổi — gộp 400ms (xem save_at).
                app.remember_frame();
                app.save_at = Some(std::time::Instant::now() + std::time::Duration::from_millis(400));
            }
            Event::WindowEvent { event: WindowEvent::Moved(_), .. } => {
                app.remember_frame();
                app.save_at = Some(std::time::Instant::now() + std::time::Duration::from_millis(400));
            }
            // Rời focus/ẩn cửa sổ: tắt Secure Input để bộ gõ tiếng Việt không bị chặn
            // (giữ bộ gõ tiếng Việt hoạt động). Chỉ có ý nghĩa trên macOS.
            Event::WindowEvent { event: WindowEvent::Focused(false), .. } => {
                platform::disable_secure_input();
                app.pw_accounts.clear();
            }
            Event::WindowEvent { event: WindowEvent::Focused(true), .. } => {
                if let Some(id) = app.p.active_account {
                    if let Some(a) = app.p.accounts.iter_mut().find(|a| a.id == id) {
                        a.last_used_ms = webviews::now_ms();
                    }
                    // Quay lại cửa sổ = đã thấy tin của tài khoản đang mở.
                    if !app.locked {
                        if let Some(u) = app.unread.get_mut(&id) {
                            if u.notif > 0 {
                                u.notif = 0;
                                app.refresh_unread();
                                ipc::update_dock(&app, target);
                            }
                        }
                    }
                }
            }
            _ => {}
        }
    });
}
