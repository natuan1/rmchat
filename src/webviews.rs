// Tạo/quản lý webview: UI sidebar (custom protocol, nền trong cho vibrancy)
// và webview từng account (build_as_child + data store riêng + shim/probe
// chèn lúc documentStart + download về Tải về + proxy riêng).

use http::Response;
use std::borrow::Cow;
use std::collections::HashMap;
use std::path::PathBuf;
use tao::event_loop::EventLoopProxy;
use tao::window::Window;
use wry::dpi::{LogicalPosition, LogicalSize, Position, Size};
use wry::ProxyConfig;
use wry::{Rect, WebContext, WebView, WebViewBuilder};

use crate::catalog::{self, Service};
use crate::ipc::Src;
use crate::state::{Account, Persisted};
use crate::Ev;

/// Bề rộng sidebar: rail thu gọn 74px (mặc định) / mở rộng 260px.
pub const SIDEBAR_W_COLLAPSED: f64 = 74.0;
pub const SIDEBAR_W_EXPANDED: f64 = 260.0;

/// Khung nội dung của cửa sổ, toạ độ logic.
///
/// Cửa sổ KHÔNG dùng fullsize content view: đó chính là thứ làm cửa sổ không
/// resize được. Khi content view phủ cả khung thì mouseDown ở mép rơi vào
/// content view, NSThemeFrame bên dưới không bao giờ nhận được nên không khởi
/// động resize — đo thực tế: y hệt thao tác đó TextEdit co giãn đúng 118px,
/// còn RMChat đứng im. Bỏ fullsize content view là có lại cả resize ở mép lẫn
/// dải titlebar thật để kéo cửa sổ.
fn inner_frame(window: &Window) -> (f64, f64) {
    let scale = window.scale_factor();
    let size = window.inner_size().to_logical::<f64>(scale);
    (size.width.max(1.0), size.height.max(1.0))
}

pub fn sidebar_w(collapsed: bool) -> f64 {
    if collapsed { SIDEBAR_W_COLLAPSED } else { SIDEBAR_W_EXPANDED }
}

const SHIM_JS: &str = include_str!("shim.js");
const PROBE_JS: &str = include_str!("probe.js");
const UI_HTML: &str = include_str!("ui/index.html");
const MODAL_HTML: &str = include_str!("ui/modal.html");
/// Phím tắt Ctrl cho Windows/Linux (macOS có menu AppKit).
#[cfg(not(target_os = "macos"))]
const KEYS_JS: &str = include_str!("keys.js");

/// Cho UI biết nền tảng để hiện đúng chữ (⌘ hay Ctrl, Dock hay thanh tác vụ).
const PLATFORM_JS: &str = if cfg!(target_os = "macos") {
    "window.RM_PLATFORM = 'macos';"
} else if cfg!(target_os = "windows") {
    "window.RM_PLATFORM = 'windows';"
} else {
    "window.RM_PLATFORM = 'linux';"
};

/// Lớp đặt webview: nền (sidebar + account) hay lớp trên (sheet/modal).
#[derive(Clone, Copy, PartialEq, Eq)]
pub enum Layer {
    Base,
    Top,
}

/// Nơi gắn webview vào cửa sổ.
///
/// macOS/Windows: `build_as_child` (NSView / HWND con) — đúng chuẩn của wry.
///
/// Linux: KHÔNG dùng `build_as_child`. Trên GTK nó tạo một cửa sổ X11 con +
/// một gtk::Window riêng cho mỗi webview; khi webview bị huỷ (đóng sheet, cho
/// account ngủ, xoá account) lúc con trỏ chuột đang nằm trên nó, GDK vẫn gọi
/// XIQueryPointer lên cửa sổ đã chết → "BadWindow (XInputExtension)" → GTK
/// abort cả tiến trình. Nó cũng không chạy được trên Wayland. Thay vào đó
/// webview là widget GTK thật nằm trong cây widget của cửa sổ tao:
///
///   default_vbox ▸ Layout ▸ Overlay ▸ Fixed (Base: sidebar + account)
///                                   └ Fixed (Top: sheet, lớp overlay)
///
/// - gtk::Fixed: wry đặt vị trí/kích thước webview bằng set_bounds.
/// - Mỗi Fixed có GdkWindow riêng: WebKitWebView có cửa sổ GDK riêng, và cửa
///   sổ mới sinh ra nằm trên mọi anh em của nó. Nếu Fixed không có cửa sổ,
///   webview account được dựng/hiện lần đầu SAU khi sheet đã mở sẽ thành anh
///   em và nằm đè lên lớp sheet (mảng trang account phủ lên sheet). Có cửa sổ
///   riêng thì webview chỉ chồng nhau trong lớp của mình.
/// - gtk::Overlay: lớp Top luôn trên lớp Base.
/// - gtk::Layout: không đẩy size request của webview lên cửa sổ (cửa sổ thu
///   nhỏ được) và — khác ScrolledWindow trước đó — không bao giờ cuộn. Với
///   ScrolledWindow, cuộn touchpad quá mép một trang dội lên khung ngoài, nó
///   trượt/nảy (overshoot) và để lộ một mảng nền trắng.
#[cfg(target_os = "linux")]
pub mod host {
    use gtk::prelude::*;
    use std::cell::RefCell;
    use tao::platform::unix::WindowExtUnix;

    struct Layers {
        overlay: gtk::Overlay,
        base: gtk::Fixed,
        top: gtk::Fixed,
    }

    thread_local! {
        static LAYERS: RefCell<Option<Layers>> = const { RefCell::new(None) };
    }

    pub fn init(window: &tao::window::Window) {
        let vbox = window.default_vbox().expect("cửa sổ tao thiếu default vbox");
        let layout = gtk::Layout::new(None::<&gtk::Adjustment>, None::<&gtk::Adjustment>);
        let overlay = gtk::Overlay::new();
        let base = gtk::Fixed::new();
        let top = gtk::Fixed::new();
        base.set_has_window(true);
        top.set_has_window(true);
        // Cửa sổ của lớp Top trong suốt ở chỗ không có webview (vd. empty
        // state chừa rail) — không thì nó tô nền theme che lớp dưới.
        top.connect_screen_changed(|w, _| set_rgba(w.upcast_ref()));
        set_rgba(top.upcast_ref());
        top.set_app_paintable(true);
        // Cửa sổ riêng của lớp Top phủ cả cửa sổ: phải để chuột đi xuyên chỗ
        // trống (con của nó — webview sheet — vẫn nhận chuột bình thường).
        // overlay_pass_through bên dưới chỉ áp cho cửa sổ của Overlay, không
        // cho cửa sổ của chính Fixed này.
        top.connect_realize(|w| {
            if let Some(win) = w.window() {
                win.set_pass_through(true);
            }
        });
        overlay.add(&base);
        overlay.add_overlay(&top);
        // Vùng trống của lớp trên để chuột đi xuyên xuống account bên dưới.
        overlay.set_overlay_pass_through(&top, true);
        layout.put(&overlay, 0, 0);
        vbox.pack_start(&layout, true, true, 0);
        layout.show_all();
        LAYERS.with(|l| *l.borrow_mut() = Some(Layers { overlay, base, top }));
    }

    fn set_rgba(w: &gtk::Widget) {
        if let Some(visual) = WidgetExt::screen(w).and_then(|s| s.rgba_visual()) {
            w.set_visual(Some(&visual));
        }
    }

    /// Kích thước vùng nội dung (logic). Layout không tự co giãn con theo nó.
    pub fn resize(w: f64, h: f64) {
        LAYERS.with(|l| {
            if let Some(l) = l.borrow().as_ref() {
                l.overlay.set_size_request(w.round().max(1.0) as i32, h.round().max(1.0) as i32);
            }
        });
    }

    /// RMCHAT_DEBUG: in kích thước khung ngoài và lớp webview (soát lệch bố cục).
    pub fn dump(tag: &str) {
        if std::env::var_os("RMCHAT_DEBUG").is_none() {
            return;
        }
        LAYERS.with(|l| {
            if let Some(Layers { base, top, .. }) = l.borrow().as_ref() {
                let a = |w: &gtk::Widget| {
                    let r = w.allocation();
                    format!("{}x{}", r.width(), r.height())
                };
                let outer = base.parent().and_then(|o| o.parent());
                eprintln!(
                    "[host] {tag}: khung={} base={} (min {:?}) top={} (min {:?})",
                    outer.as_ref().map(a).unwrap_or_default(),
                    a(base.upcast_ref()),
                    { let r = base.preferred_size().0; (r.width, r.height) },
                    a(top.upcast_ref()),
                    { let r = top.preferred_size().0; (r.width, r.height) },
                );
            }
        });
    }

    pub fn container(layer: super::Layer) -> gtk::Fixed {
        LAYERS.with(|l| {
            let l = l.borrow();
            let l = l.as_ref().expect("host::init chưa chạy");
            match layer {
                super::Layer::Base => l.base.clone(),
                super::Layer::Top => l.top.clone(),
            }
        })
    }
}

/// Dựng webview vào cửa sổ theo cách đúng của từng hệ điều hành (xem `host`).
fn attach(builder: WebViewBuilder, window: &Window, layer: Layer) -> wry::Result<WebView> {
    #[cfg(target_os = "linux")]
    {
        use wry::WebViewBuilderExtUnix;
        let _ = window;
        builder.build_gtk(&host::container(layer))
    }
    #[cfg(not(target_os = "linux"))]
    {
        let _ = layer;
        builder.build_as_child(window)
    }
}

/// WebContext dùng chung cho sidebar và mọi sheet. Một context = một bộ tiến
/// trình trình duyệt: sheet mở ra dùng lại tiến trình của sidebar thay vì
/// khởi động cả cụm msedgewebview2 (Windows) / WebKitWebProcess +
/// NetworkProcess (Linux) mới mỗi lần bấm Cài đặt. Thư mục nằm trong data dir
/// của app — mặc định của WebView2 là cạnh file .exe, không ghi được khi bản
/// portable nằm ở thư mục chỉ đọc.
pub fn ui_context() -> WebContext {
    #[cfg(target_os = "macos")]
    {
        WebContext::new(None)
    }
    #[cfg(not(target_os = "macos"))]
    {
        WebContext::new(Some(crate::state::webstores_dir().join("ui")))
    }
}

/// Windows: nhận diện lỗi khóa user data folder của WebView2 — 0x800700AA
/// "resource is in use" (ERROR_BUSY): thư mục phiên đang bị một process giữ,
/// thường là webview mồ côi của instance đã chết (host bị taskkill /F hay
/// crash) chưa nhả khóa.
#[cfg(target_os = "windows")]
pub fn is_lock_error(e: &wry::Error) -> bool {
    // Display của WebView2 error chứa "code: HRESULT(0x800700AA)".
    format!("{e}").contains("0x800700AA")
}

/// Dọn webview mồ côi giữ khóa webstores (xem is_lock_error): dò msedgewebview2.exe
/// có --user-data-dir nằm trong webstores của app rồi kết thúc chúng. Khớp đúng
/// thư mục của RMChat nên không đụng webview của ứng dụng khác (Widgets,
/// Outlook…). Chạy bằng PowerShell -EncodedCommand để khỏi lo quoting đường
/// dẫn; chỉ gọi sau lỗi khóa, không chạy thường trực.
#[cfg(target_os = "windows")]
pub fn kill_orphan_webviews() {
    use base64::Engine as _;
    use std::os::windows::process::CommandExt;
    let root = crate::state::webstores_dir().to_string_lossy().replace('\'', "");
    let ps = format!(
        "Get-CimInstance Win32_Process -Filter \"Name='msedgewebview2.exe'\" | \
         Where-Object {{ $_.CommandLine -like '*--user-data-dir=*{root}*' }} | \
         ForEach-Object {{ Stop-Process -Id $_.ProcessId -Force -ErrorAction SilentlyContinue }}"
    );
    let encoded = base64::engine::general_purpose::STANDARD
        .encode(ps.encode_utf16().flat_map(|u| u.to_le_bytes()).collect::<Vec<u8>>());
    let _ = std::process::Command::new("powershell")
        .args(["-NoProfile", "-NonInteractive", "-EncodedCommand", &encoded])
        // CREATE_NO_WINDOW: không nháy cửa sổ console khi dọn dẹp.
        .creation_flags(0x0800_0000)
        .output();
}

#[cfg(not(target_os = "macos"))]
fn store_hex(store: [u8; 16]) -> String {
    store.iter().map(|b| format!("{b:02x}")).collect()
}

/// Thư mục phiên riêng của một account (Windows: chỉ account không dùng
/// profile chung; Linux: mọi account).
#[cfg(not(target_os = "macos"))]
fn own_store_dir(acc: &Account) -> PathBuf {
    let hex = store_hex(acc.store);
    #[cfg(target_os = "windows")]
    {
        // Bản 0.4.0 đặt phiên trong %APPDATA%\rmchat\webstores: còn thì dùng
        // tiếp để không mất đăng nhập.
        let roaming = crate::state::data_dir().join("webstores").join(&hex);
        if roaming.exists() {
            return roaming;
        }
    }
    crate::state::webstores_dir().join(hex)
}

/// Windows: account mới dùng chung một WebView2 environment (một thư mục,
/// một browser process + GPU process + network service) và tách phiên bằng
/// *profile* (cookie/storage riêng theo tên profile). Trước đây mỗi account
/// một user data folder = mỗi account một cụm 5–6 tiến trình Edge, ~100MB+
/// mỗi cụm. Ngoại lệ giữ thư mục riêng:
/// - account có proxy: WebView2 chỉ nhận proxy qua tham số dòng lệnh của
///   environment, nên proxy riêng bắt buộc environment riêng;
/// - account cũ đã có thư mục riêng (giữ phiên đăng nhập, không bắt đăng
///   nhập lại sau khi cập nhật).
#[cfg(target_os = "windows")]
fn uses_shared_profile(acc: &Account) -> bool {
    acc.proxy.as_deref().map(str::trim).unwrap_or("").is_empty() && !own_store_dir(acc).exists()
}

#[cfg(target_os = "windows")]
fn shared_root() -> PathBuf {
    crate::state::webstores_dir().join("shared")
}

/// WebContext cho phiên riêng của một account. macOS dùng data_store_identifier
/// (WKWebsiteDataStore per id) nên ctx ở đây chỉ là placeholder; Windows xem
/// `uses_shared_profile`; Linux (WebKitGTK WebsiteDataManager) dùng thư mục
/// trên đĩa theo id.
pub fn make_store_ctx(acc: &Account) -> WebContext {
    #[cfg(target_os = "macos")]
    {
        let _ = acc;
        WebContext::new(None)
    }
    #[cfg(target_os = "windows")]
    {
        if uses_shared_profile(acc) {
            return WebContext::new(Some(shared_root()));
        }
        WebContext::new(Some(own_store_dir(acc)))
    }
    #[cfg(target_os = "linux")]
    {
        WebContext::new(Some(own_store_dir(acc)))
    }
}

/// Bước 1 của xoá phiên (đăng xuất / xoá tài khoản), khi webview còn sống:
/// xoá qua API của engine. Windows profile chung chỉ xoá được kiểu này vì
/// browser process chung đang giữ file; các trường hợp khác làm cho chắc,
/// phòng khi bước xoá thư mục sau đó vướng file đang mở.
pub fn clear_store_live(wv: &WebView) {
    let _ = wv.clear_all_browsing_data();
}

/// Bước 2, sau khi đã huỷ webview của account: xoá thư mục phiên.
/// `removing`: tài khoản bị xoá hẳn — thư mục chưa xoá được (tiến trình
/// trình duyệt chưa thoát hẳn, hay profile chung đang mở) thì hẹn xoá ở lần
/// khởi động sau. Đăng xuất (không xoá tài khoản) thì không hẹn: người dùng
/// đăng nhập lại ngay trong phiên này, lần sau dọn sẽ xoá mất phiên mới.
pub fn clear_store_files(acc: &Account, removing: bool) {
    #[cfg(target_os = "macos")]
    {
        let _ = removing;
        use wry::WebViewExtDarwin;
        wry::WebView::remove_data_store(&acc.store, |_| {});
    }
    #[cfg(target_os = "windows")]
    {
        if uses_shared_profile(acc) {
            if removing {
                queue_purge(&format!("p:{}", store_hex(acc.store)));
            }
            return;
        }
    }
    #[cfg(not(target_os = "macos"))]
    {
        let dir = own_store_dir(acc);
        if std::fs::remove_dir_all(&dir).is_err() && dir.exists() && removing {
            queue_purge(&format!("d:{}", dir.display()));
        }
    }
}

#[cfg(not(target_os = "macos"))]
fn purge_list() -> PathBuf {
    crate::state::webstores_dir().join("purge.txt")
}

#[cfg(not(target_os = "macos"))]
fn queue_purge(line: &str) {
    use std::io::Write;
    let _ = std::fs::create_dir_all(crate::state::webstores_dir());
    if let Ok(mut f) = std::fs::OpenOptions::new().create(true).append(true).open(purge_list()) {
        let _ = writeln!(f, "{line}");
    }
}

/// Gọi một lần lúc khởi động, trước khi dựng webview nào: dọn phiên của tài
/// khoản đã xoá mà lần trước chưa xoá được. Dòng nào vẫn chưa xoá được thì
/// giữ lại cho lần sau.
pub fn purge_pending_stores() {
    #[cfg(not(target_os = "macos"))]
    {
        let Ok(list) = std::fs::read_to_string(purge_list()) else { return };
        let root = crate::state::webstores_dir();
        let mut left = Vec::new();
        for line in list.lines().map(str::trim).filter(|l| !l.is_empty()) {
            let target = if let Some(hex) = line.strip_prefix("p:") {
                // WebView2: dữ liệu profile ở <user data folder>\EBWebView\<tên profile>.
                if hex.len() != 32 || !hex.chars().all(|c| c.is_ascii_hexdigit()) {
                    continue;
                }
                root.join("shared").join("EBWebView").join(hex)
            } else if let Some(dir) = line.strip_prefix("d:") {
                let dir = PathBuf::from(dir);
                // Chỉ xoá thư mục phiên thật sự của app, không bao giờ chỗ khác.
                let legacy = crate::state::data_dir().join("webstores");
                if !(dir.starts_with(&root) || dir.starts_with(&legacy)) || dir == root || dir == legacy {
                    continue;
                }
                dir
            } else {
                continue;
            };
            if target.exists() && std::fs::remove_dir_all(&target).is_err() {
                left.push(line.to_string());
            }
        }
        if left.is_empty() {
            let _ = std::fs::remove_file(purge_list());
        } else {
            let _ = std::fs::write(purge_list(), left.join("\n") + "\n");
        }
    }
}

/// Windows: webview con (HWND) dựng sau nằm trên mọi HWND anh em — wry đặt
/// HWND_TOP lúc dựng. Account dựng lại khi sheet/màn khoá đang mở sẽ đè lên
/// sheet; gọi hàm này với webview của sheet để đưa nó lên lại trên cùng.
/// Linux không cần: mỗi lớp có GdkWindow riêng (xem `host`).
pub fn raise(wv: &WebView) {
    #[cfg(target_os = "windows")]
    {
        use windows::Win32::Foundation::HWND;
        use windows::Win32::UI::WindowsAndMessaging::{
            SetWindowPos, HWND_TOP, SWP_NOACTIVATE, SWP_NOMOVE, SWP_NOOWNERZORDER, SWP_NOSIZE,
        };
        use wry::WebViewExtWindows;
        let mut hwnd = HWND::default();
        // SAFETY: controller còn sống cùng `wv`; chỉ đọc HWND cha và đổi z-order.
        unsafe {
            if wv.controller().ParentWindow(&mut hwnd).is_ok() && !hwnd.is_invalid() {
                let _ = SetWindowPos(
                    hwnd,
                    Some(HWND_TOP),
                    0,
                    0,
                    0,
                    0,
                    SWP_NOMOVE | SWP_NOSIZE | SWP_NOACTIVATE | SWP_NOOWNERZORDER,
                );
            }
        }
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = wv;
    }
}

/// Webview account bị ẩn: Windows báo WebView2 hạ mức dùng bộ nhớ (Chromium
/// tự dọn cache/heap của trang nền); hiện lại thì trả về bình thường. Trang
/// vẫn chạy nên vẫn nhận tin/thông báo.
pub fn set_background(wv: &WebView, background: bool) {
    #[cfg(target_os = "windows")]
    {
        use wry::{MemoryUsageLevel, WebViewExtWindows};
        let _ = wv.set_memory_usage_level(if background { MemoryUsageLevel::Low } else { MemoryUsageLevel::Normal });
    }
    #[cfg(not(target_os = "windows"))]
    {
        let _ = (wv, background);
    }
}

/// Handler dùng chung cho scheme rmui:// (index, modal, icon, logo).
fn rmui_handler(_id: wry::WebViewId, request: http::Request<Vec<u8>>) -> http::Response<Cow<'static, [u8]>> {
    let path = request.uri().path().to_string();
    let (ctype, body): (&str, Cow<'static, [u8]>) = if path == "/" || path == "/index.html" {
        ("text/html; charset=utf-8", UI_HTML.as_bytes().into())
    } else if path == "/modal.html" {
        ("text/html; charset=utf-8", MODAL_HTML.as_bytes().into())
    } else if let Some(id) = path.strip_prefix("/icon/") {
        let id = id.trim_end_matches(".png");
        match crate::assets::service_icon(id) {
            Some(bytes) => ("image/png", bytes.into()),
            None => ("image/svg+xml", Cow::Borrowed(crate::assets::MENUBAR_GLYPH)),
        }
    } else {
        ("text/plain", Vec::new().into())
    };
    Response::builder().header("Content-Type", ctype).body(body).unwrap()
}

/// CSS đính thêm cho UI trên Windows/Linux: sidebar không có vibrancy macOS
/// nên nền phải tô đặc bằng --sheet (tự đổi sáng/tối theo data-theme).
/// Init script chạy trước khi head/documentElement tồn tại — appendChild
/// ngay lập tức sẽ ném exception và mất style (trước đây sidebar thành
/// trong suốt, dark mode hiện chữ trắng trên nền trắng cửa sổ) — phải chờ
/// DOM sẵn sàng rồi mới gắn.
#[cfg(not(target_os = "macos"))]
const SOLID_UI_CSS: &str =
    "(() => { const add = () => { const s = document.createElement('style'); s.textContent = 'html, body { background: var(--sheet) !important; }'; (document.head || document.documentElement).appendChild(s); }; if (document.readyState === 'loading') document.addEventListener('DOMContentLoaded', add); else add(); })(); true";

/// Webview UI (sidebar), scheme rmui://, nền trong cho vibrancy (macOS) / tô
/// đặc bằng CSS (Windows/Linux).
pub fn build_ui(window: &Window, proxy: &EventLoopProxy<Ev>, collapsed: bool, ctx: &mut WebContext) -> wry::Result<WebView> {
    let p = proxy.clone();
    let builder = WebViewBuilder::new_with_web_context(ctx)
        .with_custom_protocol("rmui".into(), rmui_handler)
        .with_url("rmui://app/index.html")
        .with_transparent(true)
        .with_ipc_handler(move |req| {
            let body = req.body().clone();
            let _ = p.send_event(Ev::Ipc { src: Src::Ui, url: req.uri().to_string(), body });
        })
        .with_bounds(content_rect(0.0, 0.0, sidebar_w(collapsed), 0.0))
        .with_accept_first_mouse(true)
        .with_initialization_script(PLATFORM_JS);
    #[cfg(not(target_os = "macos"))]
    let builder = builder.with_initialization_script(SOLID_UI_CSS).with_initialization_script(KEYS_JS);
    attach(builder, window, Layer::Base)
}

#[allow(dead_code)]
fn is_light_ui() -> bool {
    false
}

/// Vùng nội dung (bên phải sidebar), tọa độ logic.
pub fn content_rect(x: f64, y: f64, w: f64, h: f64) -> Rect {
    Rect {
        position: Position::Logical(LogicalPosition::new(x, y)),
        size: Size::Logical(LogicalSize::new(w.max(1.0), h.max(1.0))),
    }
}

/// Cấu hình JS chèn vào shim/probe cho một account.
fn page_config(svc: Option<&Service>, acc: &Account) -> String {
    let (quiet_hosts, sw_message, standalone, badge_selector, list) = match svc {
        Some(s) => (s.quiet_hosts, s.sw_message, s.standalone, s.badge_selector, s.list.as_ref()),
        None => (None, None, false, None, None),
    };
    let mut cfg = serde_json::json!({
        "quietHosts": quiet_hosts,
        "swMessage": sw_message,
        "readNames": acc.settings.read_names,
        "traceSockets": false,
        "standalone": standalone,
        "badgeSelector": badge_selector,
        // WebKitGTK và WKWebView nhúng không đẩy ảnh clipboard hệ thống vào
        // trang: shim bật cầu nối dán ảnh (clipboard.rs) ở Linux + macOS.
        // Windows/WebView2 native tốt nên không bật.
        "clipboardBridge": cfg!(any(target_os = "linux", target_os = "macos")),
    });
    if let Some(list) = list {
        cfg["list"] = serde_json::json!({
            "pattern": list.pattern,
            "mode": list.mode,
            "scope": list.scope,
            "muteSelector": list.mute_selector,
            "countUnread": list.count_unread,
            "listOpen": list.list_open,
            "intervalMs": list.interval_ms,
            "settleMs": list.settle_ms,
        });
    } else {
        cfg["list"] = serde_json::Value::Null;
    }
    serde_json::to_string(&cfg).unwrap_or_else(|_| "{}".into())
}

/// Script CSS tuỳ biến + đảo màu (chèn <style> khi DOM sẵn sàng).
fn css_script(acc: &Account) -> Option<String> {
    let feed_ads: Option<&'static str> = if acc.settings.hide_feed_ads {
        Some(crate::catalog::feed_ads_css(&acc.service))
    } else {
        None
    };
    let invert = if acc.settings.invert {
        Some("html { filter: invert(1) hue-rotate(180deg); } img, video, [style*=\"background-image\"] { filter: invert(1) hue-rotate(180deg); }")
    } else {
        None
    };
    let custom = if acc.settings.custom_css.trim().is_empty() {
        None
    } else {
        Some(acc.settings.custom_css.trim())
    };
    let (i, c, f) = (invert, custom, feed_ads);
    if i.is_none() && c.is_none() && f.is_none() {
        return None;
    }
    let css = [i.map(|s| s.to_string()), c.map(|s| s.to_string()), f.map(|s| s.to_string())]
        .into_iter()
        .flatten()
        .collect::<Vec<_>>()
        .join("\n");
    let safe = serde_json::to_string(&css).unwrap_or_default();
    Some(format!(
        "(() => {{ const add = () => {{ try {{ const s = document.createElement('style'); s.textContent = {safe}; (document.head || document.documentElement).appendChild(s); }} catch (e) {{}} }};
         if (document.head) add(); else document.addEventListener('DOMContentLoaded', add); }})();"
    ))
}

/// Thư mục Tải về của người dùng.
fn downloads_dir() -> PathBuf {
    directories::UserDirs::new()
        .and_then(|d| d.download_dir().map(|p| p.to_path_buf()))
        .unwrap_or_else(|| {
            std::env::var_os("HOME")
                .or_else(|| std::env::var_os("USERPROFILE"))
                .map(PathBuf::from)
                .unwrap_or_else(|| std::env::temp_dir())
        })
}

/// Trả về đường dẫn đích không trùng (a.png → a (1).png).
fn unique_path(dir: &PathBuf, name: &str) -> PathBuf {
    let stem = PathBuf::from(name);
    let ext = stem.extension().and_then(|e| e.to_str()).map(|e| e.to_string());
    let base = stem.file_stem().and_then(|e| e.to_str()).unwrap_or("file").to_string();
    let mut candidate = dir.join(&name);
    let mut n = 1;
    while candidate.exists() {
        let name = match &ext {
            Some(e) => format!("{base} ({n}).{e}"),
            None => format!("{base} ({n})"),
        };
        candidate = dir.join(name);
        n += 1;
    }
    candidate
}

fn proxy_config(acc: &Account) -> Option<ProxyConfig> {
    let raw = acc.proxy.as_deref()?.trim().to_string();
    if raw.is_empty() {
        return None;
    }
    // dạng scheme://host:port
    let (scheme, rest) = raw.split_once("://").unwrap_or(("http", raw.as_str()));
    let (host, port) = rest.rsplit_once(':')?;
    let port = port.trim_end_matches('/').to_string();
    match scheme {
        "socks5" => Some(ProxyConfig::Socks5(wry::ProxyEndpoint { host: host.to_string(), port })),
        _ => Some(ProxyConfig::Http(wry::ProxyEndpoint { host: host.to_string(), port })),
    }
}

/// Tạo webview cho account. Trả về WebView (chưa hiện nếu không active).
pub fn build_account(
    window: &Window,
    proxy: &EventLoopProxy<Ev>,
    acc: &Account,
    bounds: Rect,
    visible: bool,
    ctx: &mut WebContext,
) -> wry::Result<WebView> {
    let svc = catalog::service_by_id(&acc.service);
    let url = if acc.service == "custom" { acc.url.clone() } else { svc.map(|s| s.url.to_string()).unwrap_or(acc.url.clone()) };

    let shim = SHIM_JS.replacen("/*%CONFIG%*/{}", &page_config(svc, acc), 1);
    let probe = PROBE_JS.replacen("/*%CONFIG%*/{}", &page_config(svc, acc), 1);

    // Phiên riêng theo account: macOS dùng data store của WKWebView (theo id);
    // Windows/Linux dùng thư mục riêng của WebContext (WebView2 user data
    // folder / WebKitGTK WebsiteDataManager).
    #[cfg(target_os = "macos")]
    let builder = {
        use wry::WebViewBuilderExtDarwin;
        WebViewBuilder::new().with_data_store_identifier(acc.store)
    };
    #[cfg(target_os = "macos")]
    let _ = ctx;
    #[cfg(not(target_os = "macos"))]
    let builder = WebViewBuilder::new_with_web_context(ctx);
    #[cfg(target_os = "windows")]
    let builder = if uses_shared_profile(acc) {
        use wry::WebViewBuilderExtWindows;
        builder.with_profile_name(store_hex(acc.store))
    } else {
        builder
    };

    let mut builder = builder
        .with_url(url)
        .with_ipc_handler({
            let p = proxy.clone();
            let id = acc.id;
            move |req| {
                let body = req.body().clone();
                let _ = p.send_event(Ev::Ipc { src: Src::Account(id), url: req.uri().to_string(), body });
            }
        })
        .with_initialization_script(shim)
        .with_initialization_script_for_main_only(probe, true)
        .with_bounds(bounds)
        .with_visible(visible)
        .with_accept_first_mouse(true)
        .with_back_forward_navigation_gestures(true)
        // Tải file về Tải về như trình duyệt (NSDownloadsFolderUsageDescription).
        .with_download_started_handler({
            move |_url, path: &mut PathBuf| {
                let name = path
                    .file_name()
                    .and_then(|n| n.to_str())
                    .map(|s| s.to_string())
                    .unwrap_or_else(|| "file".into());
                if crate::ASKS_DOWNLOAD_LOCATION.load(std::sync::atomic::Ordering::Relaxed) {
                    match crate::platform::save_panel(&name) {
                        Some(p2) => *path = p2,
                        None => return false, // người dùng huỷ
                    }
                } else {
                    *path = unique_path(&downloads_dir(), &name);
                }
                true // cho tải
            }
        })
        .with_download_completed_handler(|_url, _path, success| {
            if !success {
                // Lỗi tải: chỉ ghi log, không làm phiền.
                eprintln!("[download] lỗi tải {_url:?}");
            }
        });

    #[cfg(not(target_os = "macos"))]
    {
        builder = builder.with_initialization_script(KEYS_JS);
    }
    if let Some(css) = css_script(acc) {
        builder = builder.with_initialization_script_for_main_only(css, true);
    }
    if let Some(ua) = svc.and_then(|s| s.user_agent) {
        builder = builder.with_user_agent(ua);
    }
    if let Some(pc) = proxy_config(acc) {
        builder = builder.with_proxy_config(pc);
    }
    let wv = attach(builder, window, Layer::Base)?;
    if !visible {
        set_background(&wv, true);
    }
    if acc.settings_always_block() {
        crate::blocker::attach(&wv);
    }
    Ok(wv)
}

/// Đổi bố cục khi cửa sổ đổi kích thước hoặc đổi trạng thái sidebar.
pub fn relayout(window: &Window, ui: &WebView, accounts: &HashMap<u32, WebView>, collapsed: bool) {
    let (w, h) = inner_frame(window);
    let sw = sidebar_w(collapsed);
    #[cfg(target_os = "linux")]
    {
        host::resize(w, h);
        host::dump(&format!("relayout cửa sổ {w}x{h}"));
    }
    let _ = ui.set_bounds(content_rect(0.0, 0.0, sw, h));
    for wv in accounts.values() {
        let _ = wv.set_bounds(content_rect(sw, 0.0, (w - sw).max(1.0), h));
    }
}

/// Vùng webview account.
pub fn account_rect(window: &Window, collapsed: bool) -> Rect {
    let (w, h) = inner_frame(window);
    let sw = sidebar_w(collapsed);
    content_rect(sw, 0.0, (w - sw).max(1.0), h)
}

/// Bật một account lên trước: hiện, focus, webview ngủ thì dựng lại.
pub fn activate(
    window: &Window,
    proxy: &EventLoopProxy<Ev>,
    p: &mut Persisted,
    webviews: &mut HashMap<u32, WebView>,
    id: u32,
    zoom: f64,
    collapsed: bool,
    focus: bool,
) {
    let Some(acc) = p.accounts.iter_mut().find(|a| a.id == id) else { return };
    acc.last_used_ms = now_ms();
    if !webviews.contains_key(&id) {
        let bounds = account_rect(window, collapsed);
        let mut ctx = make_store_ctx(acc);
        match build_account(window, proxy, acc, bounds, false, &mut ctx) {
            Ok(wv) => {
                let _ = wv.zoom(zoom);
                webviews.insert(id, wv);
            }
            Err(e) => eprintln!("[webview] dựng lại account {id}: {e}"),
        }
    }
    for (aid, wv) in webviews.iter() {
        let on = *aid == id;
        let _ = wv.set_visible(on);
        set_background(wv, !on);
    }
    // Đang có sheet/màn khoá thì không giật focus bàn phím về trang nằm dưới
    // (gõ phím sẽ lọt vào khung chat bị che).
    if focus {
        if let Some(wv) = webviews.get(&id) {
            let _ = wv.focus();
        }
    }
    p.active_account = Some(id);
}

pub fn now_ms() -> u128 {
    std::time::SystemTime::now()
        .duration_since(std::time::UNIX_EPOCH)
        .map(|d| d.as_millis())
        .unwrap_or(0)
}

/// Overlay phủ toàn cửa sổ cho sheet/modal (picker, cài đặt, hộp thư, khoá,
/// empty state) — tương đương native sheet. Nền trong, không chặn
/// phần không vẽ (empty/lock tự vẽ nền riêng).
pub fn build_modal(
    window: &Window,
    proxy: &EventLoopProxy<Ev>,
    kind: &str,
    arg: Option<u32>,
    collapsed: bool,
    ctx: &mut WebContext,
) -> wry::Result<WebView> {
    let p = proxy.clone();
    let query = match arg {
        Some(id) => format!("?kind={kind}&id={id}"),
        None => format!("?kind={kind}"),
    };
    let builder = WebViewBuilder::new_with_web_context(ctx);
    // WebKitGTK đăng ký scheme theo WebContext, không theo webview: sidebar đã
    // đăng ký rmui:// trên context chung, đăng ký lần nữa là lỗi
    // ContextDuplicateCustomProtocol. Handler không có state nên dùng chung được.
    #[cfg(not(target_os = "linux"))]
    let builder = builder.with_custom_protocol("rmui".into(), rmui_handler);
    let builder = builder
        .with_url(format!("rmui://app/modal.html{query}"))
        .with_transparent(true)
        .with_ipc_handler(move |req| {
            let body = req.body().clone();
            let _ = p.send_event(Ev::Ipc { src: Src::Ui, url: req.uri().to_string(), body });
        })
        .with_bounds(modal_rect(window, kind, collapsed))
        .with_accept_first_mouse(true)
        .with_initialization_script(PLATFORM_JS);
    // KHÔNG chèn SOLID_UI_CSS ở đây: modal là lớp phủ trong suốt toàn cửa sổ
    // (.modal-bg tự vẽ lớp mờ, empty/lock tự vẽ nền). modal.html cũng định
    // nghĩa --sheet nên tô đặc html/body sẽ biến mọi sheet thành tấm nền
    // đặc che kín sidebar + trang account phía sau.
    #[cfg(not(target_os = "macos"))]
    let builder = builder.with_initialization_script(KEYS_JS);
    attach(builder, window, Layer::Top)
}

/// Khung của sheet: phủ toàn cửa sổ; riêng empty state chỉ phủ vùng content,
/// chừa sidebar (đúng bề rộng hiện tại — rail hay cột mở rộng).
pub fn modal_rect(window: &Window, kind: &str, collapsed: bool) -> Rect {
    let (iw, ih) = inner_frame(window);
    let full = kind != "empty";
    let x = if full { 0.0 } else { sidebar_w(collapsed) };
    let w = if full { iw } else { (iw - x).max(1.0) };
    content_rect(x, 0.0, w, ih)
}
