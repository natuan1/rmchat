// Lớp macOS: vibrancy sidebar, menu bar đầy đủ với phím tắt, About panel,
// Secure Input (giữ bộ gõ tiếng Việt hoạt động).

use objc2::rc::Retained;
use objc2::runtime::AnyObject;
use objc2::runtime::NSObject;
use objc2::{define_class, DeclaredClass, MainThreadOnly, msg_send};
use objc2_app_kit::{
    NSApplication, NSEventModifierFlags, NSMenu, NSMenuItem, NSView, NSVisualEffectBlendingMode,
    NSVisualEffectMaterial, NSVisualEffectView, NSWindowOrderingMode,
};
use objc2_foundation::{MainThreadMarker, NSString};
use tao::event_loop::EventLoopProxy;
use tao::platform::macos::WindowExtMacOS;
use tao::window::Window;

use crate::webviews::{sidebar_w, SIDEBAR_W_COLLAPSED};
use crate::Ev;

// Carbon HIToolbox: Secure Event Input. Khi trang có ô mật khẩu, WKWebView bật
// Secure Event Input; nếu cửa sổ đóng/thu nhỏ mà chưa tắt thì mọi bộ gõ tiếng
// Việt (MKey, EVKey, OpenKey) chết tới khi thoát app. App này không bao giờ tự
// bật, và chủ động tắt khi cửa sổ rời focus/đóng/ẩn.
#[link(name = "Carbon", kind = "framework")]
unsafe extern "C" {
    fn DisableSecureEventInput();
}

pub fn disable_secure_input() {
    unsafe { DisableSecureEventInput() };
}

use objc2_app_kit::NSUserInterfaceItemIdentification;

// ---------- Vibrancy ----------

fn content_view(window: &Window) -> Option<Retained<NSView>> {
    let ptr = window.ns_view();
    if ptr.is_null() {
        None
    } else {
        Some(unsafe { Retained::retain_autoreleased(ptr as *mut NSView) }?)
    }
}

/// Nơi gắn dải vibrancy: theme frame, tức view cha của content view.
///
/// Gắn vào content view thì dải dừng ngay dưới titlebar, để lại một vệt khác
/// màu ở trên cùng. Theme frame phủ cả titlebar nên dải chạy lên tận đỉnh cửa
/// sổ, liền một màu với sidebar.
fn vibrancy_host(window: &Window) -> Option<Retained<NSView>> {
    let content = content_view(window)?;
    Some(unsafe { content.superview() }.unwrap_or(content))
}

/// Nhận dạng hai dải vibrancy để resize_vibrancy biết dải nào là dải nào.
const VIB_SIDEBAR: &str = "rmchat.vibrancy.sidebar";
const VIB_TITLEBAR: &str = "rmchat.vibrancy.titlebar";

fn make_effect(mtm: MainThreadMarker, id: &str) -> Retained<NSVisualEffectView> {
    let effect = NSVisualEffectView::new(mtm);
    effect.setMaterial(NSVisualEffectMaterial::Sidebar);
    effect.setBlendingMode(NSVisualEffectBlendingMode::BehindWindow);
    effect.setIdentifier(Some(&objc2_foundation::NSString::from_str(id)));
    effect
}

pub fn setup_vibrancy(window: &Window) {
    let Some(mtm) = MainThreadMarker::new() else { return };
    let Some(content) = content_view(window) else { return };
    let host = vibrancy_host(window).unwrap_or_else(|| content.clone());
    let hb = host.bounds();
    // Titlebar không nằm trong content view, nên chênh lệch chiều cao giữa hai
    // view chính là độ cao dải titlebar.
    let titlebar_h = (hb.size.height - content.bounds().size.height).max(0.0);

    // Dải sidebar chạy suốt chiều cao cửa sổ. Khung NSView tính bằng điểm,
    // không phải pixel: nhân scale_factor sẽ làm dải rộng gấp đôi trên Retina.
    let side = make_effect(mtm, VIB_SIDEBAR);
    side.setFrame(objc2_foundation::NSRect::new(
        objc2_foundation::NSPoint::new(0.0, 0.0),
        objc2_foundation::NSSize::new(SIDEBAR_W_COLLAPSED, hb.size.height),
    ));
    side.setAutoresizingMask(objc2_app_kit::NSAutoresizingMaskOptions::ViewHeightSizable);
    host.addSubview_positioned_relativeTo(&side, NSWindowOrderingMode::Below, None);
    std::mem::forget(side);

    // Dải titlebar phủ hết bề ngang: nếu không, phần titlebar phía trên vùng
    // nội dung vẫn là nền cửa sổ trơn, lệch màu với sidebar ngay cạnh nó.
    if titlebar_h > 0.0 {
        let top = make_effect(mtm, VIB_TITLEBAR);
        top.setFrame(objc2_foundation::NSRect::new(
            objc2_foundation::NSPoint::new(0.0, hb.size.height - titlebar_h),
            objc2_foundation::NSSize::new(hb.size.width, titlebar_h),
        ));
        top.setAutoresizingMask(
            objc2_app_kit::NSAutoresizingMaskOptions::ViewWidthSizable
                | objc2_app_kit::NSAutoresizingMaskOptions::ViewMinYMargin,
        );
        host.addSubview_positioned_relativeTo(&top, NSWindowOrderingMode::Below, None);
        std::mem::forget(top);
    }
}

/// Chỉ dải sidebar cần đặt lại khung khi thu gọn/mở rộng; dải titlebar đã tự
/// co theo autoresizing mask.
pub fn resize_vibrancy(window: &Window, collapsed: bool) {
    let Some(host) = vibrancy_host(window) else { return };
    let width = sidebar_w(collapsed);
    let bounds = host.bounds();
    for sv in host.subviews().iter() {
        let Ok(effect) = sv.downcast::<NSVisualEffectView>() else { continue };
        let is_sidebar = effect.identifier()
            .map(|id: Retained<objc2_foundation::NSString>| id.to_string() == VIB_SIDEBAR)
            .unwrap_or(false);
        if !is_sidebar {
            continue;
        }
        effect.setFrame(objc2_foundation::NSRect::new(
            objc2_foundation::NSPoint::new(0.0, 0.0),
            objc2_foundation::NSSize::new(width, bounds.size.height),
        ));
    }
}

/// Ép giao diện sáng/tối cho lớp AppKit (vibrancy sidebar, hộp thoại, menu).
/// Không có bước này thì chọn "Sáng" chỉ đổi HTML, dải sidebar vẫn tối.
pub fn set_appearance(mode: &str) {
    let Some(mtm) = MainThreadMarker::new() else { return };
    let app = NSApplication::sharedApplication(mtm);
    let name = match mode {
        "light" => Some(unsafe { objc2_app_kit::NSAppearanceNameAqua }),
        "dark" => Some(unsafe { objc2_app_kit::NSAppearanceNameDarkAqua }),
        _ => None, // theo hệ thống
    };
    let appearance = name.and_then(objc2_app_kit::NSAppearance::appearanceNamed);
    app.setAppearance(appearance.as_deref());
}

// ---------- Menu ----------

define_class!(
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[ivars = EventLoopProxy<Ev>]
    struct MenuTarget;

    impl MenuTarget {
        #[unsafe(method(fire:))]
        fn fire(&self, sender: *mut AnyObject) {
            if std::env::var("RMCHAT_DEBUG").is_ok() {
                eprintln!("[fire] fire: được gọi");
            }
            // sender là NSMenuItem; đọc tag rồi bắn Ev::Menu.
            let item = unsafe { (sender as *mut objc2_app_kit::NSMenuItem).as_ref() };
            let tag = item.map(|i| i.tag()).unwrap_or(0) as u32;
            let _ = self.ivars().send_event(Ev::Menu(tag));
        }
    }
);

fn item(
    mtm: MainThreadMarker,
    title: &str,
    action: Option<objc2::runtime::Sel>,
    key: &str,
    target: Option<&MenuTarget>,
    tag: isize,
) -> Retained<NSMenuItem> {
    unsafe {
        let it = NSMenuItem::initWithTitle_action_keyEquivalent(
            NSMenuItem::alloc(mtm),
            &NSString::from_str(title),
            action,
            &NSString::from_str(key),
        );
        if let Some(t) = target {
            let any: &AnyObject = &*t;
            it.setTarget(Some(any));
            it.setAction(Some(objc2::sel!(fire:)));
        }
        it.setTag(tag);
        it
    }
}

pub fn setup_menu(proxy: EventLoopProxy<Ev>) {
    let Some(mtm) = MainThreadMarker::new() else { return };
    let target = mtm.alloc::<MenuTarget>().set_ivars(proxy.clone());
    let target: Retained<MenuTarget> = unsafe { msg_send![super(target), init] };

    let app = NSApplication::sharedApplication(mtm);
    let main = NSMenu::initWithTitle(NSMenu::alloc(mtm), &NSString::from_str(""));
    let t = &*target;

    // Menu ứng dụng
    let app_item = unsafe {
        NSMenuItem::initWithTitle_action_keyEquivalent(
            NSMenuItem::alloc(mtm),
            &NSString::from_str("RMChat"),
            None,
            &NSString::from_str(""),
        )
    };
    let app_menu = NSMenu::initWithTitle(NSMenu::alloc(mtm), &NSString::from_str("RMChat"));
    unsafe {
        let about = NSMenuItem::initWithTitle_action_keyEquivalent(
            NSMenuItem::alloc(mtm),
            &NSString::from_str("Giới thiệu RMChat"),
            Some(objc2::sel!(orderFrontStandardAboutPanel:)),
            &NSString::from_str(""),
        );
        app_menu.addItem(&about);
        std::mem::forget(about);
        app_menu.addItem(&NSMenuItem::separatorItem(mtm));
        app_menu.addItem(&item(mtm, "Cài đặt…", None, ",", Some(t), 2));
        app_menu.addItem(&NSMenuItem::separatorItem(mtm));
        app_menu.addItem(&item(mtm, "Ẩn RMChat", Some(objc2::sel!(hide:)), "h", None, 0));
        app_menu.addItem(&NSMenuItem::separatorItem(mtm));
        app_menu.addItem(&item(mtm, "Khoá RMChat ngay", None, "l", Some(t), 30));
        app_menu.addItem(&NSMenuItem::separatorItem(mtm));
        app_menu.addItem(&item(mtm, "Thoát RMChat", Some(objc2::sel!(terminate:)), "q", None, 0));
        app_item.setSubmenu(Some(&app_menu));
        main.addItem(&app_item);

        // Menu Tài khoản
        let acct_item = NSMenuItem::initWithTitle_action_keyEquivalent(
            NSMenuItem::alloc(mtm),
            &NSString::from_str("Tài khoản"),
            None,
            &NSString::from_str(""),
        );
        let acct_menu = NSMenu::initWithTitle(NSMenu::alloc(mtm), &NSString::from_str("Tài khoản"));
        for n in 1..=9u32 {
            acct_menu.addItem(&item(
                mtm,
                &format!("Chuyển đến tài khoản {n}"),
                None,
                &n.to_string(),
                Some(t),
                10 + n as isize,
            ));
        }
        acct_menu.addItem(&NSMenuItem::separatorItem(mtm));
        acct_menu.addItem(&item(mtm, "Thu gọn/mở rộng sidebar", None, "\\", Some(t), 4));
        acct_menu.addItem(&item(mtm, "Tải lại trang", None, "r", Some(t), 1));
        acct_menu.addItem(&item(mtm, "Hộp thư báo", None, "i", Some(t), 25));
        // Phím tắt Cmd+Shift+I cho hộp thư báo.
        if let Some(inbox) = acct_menu.itemAtIndex(acct_menu.numberOfItems() - 1) {
            inbox.setKeyEquivalentModifierMask(NSEventModifierFlags::Command | NSEventModifierFlags::Shift);
        }
        // DEBUG: kiểm tra target/action của item có target tuỳ chỉnh
        if std::env::var("RMCHAT_DEBUG").is_ok() {
            if let Some(inbox) = acct_menu.itemAtIndex(acct_menu.numberOfItems() - 1) {
                let any: &AnyObject = &*target;
                eprintln!(
                    "[menu-debug] action_is_fire={} target_is_us={} responds_fire={}",
                    inbox.action().map(|s| s.name().to_string_lossy().contains("fire")).unwrap_or(false),
                    inbox.target().map(|t| { let r: bool = objc2::msg_send![&t, isEqual: any]; r }).unwrap_or(false),
                    {
                        let responds: bool = objc2::msg_send![any, respondsToSelector: objc2::sel!(fire:)];
                        responds
                    }
                );
            }
        }
        acct_item.setSubmenu(Some(&acct_menu));
        main.addItem(&acct_item);

        // Menu Chỉnh sửa: không có menu này thì ⌘C/⌘V/⌘X/⌘Z không tới được
        // WKWebView (không dán được cả chữ lẫn ảnh). target=None → gửi tới
        // first responder, tức webview đang focus.
        let edit_item = NSMenuItem::initWithTitle_action_keyEquivalent(
            NSMenuItem::alloc(mtm),
            &NSString::from_str("Chỉnh sửa"),
            None,
            &NSString::from_str(""),
        );
        let edit_menu = NSMenu::initWithTitle(NSMenu::alloc(mtm), &NSString::from_str("Chỉnh sửa"));
        edit_menu.addItem(&item(mtm, "Hoàn tác", Some(objc2::sel!(undo:)), "z", None, 0));
        edit_menu.addItem(&item(mtm, "Làm lại", Some(objc2::sel!(redo:)), "Z", None, 0));
        edit_menu.addItem(&NSMenuItem::separatorItem(mtm));
        edit_menu.addItem(&item(mtm, "Cắt", Some(objc2::sel!(cut:)), "x", None, 0));
        edit_menu.addItem(&item(mtm, "Sao chép", Some(objc2::sel!(copy:)), "c", None, 0));
        edit_menu.addItem(&item(mtm, "Dán", Some(objc2::sel!(paste:)), "v", None, 0));
        edit_menu.addItem(&item(mtm, "Chọn tất cả", Some(objc2::sel!(selectAll:)), "a", None, 0));
        edit_item.setSubmenu(Some(&edit_menu));
        main.addItem(&edit_item);

        // Menu Cửa sổ
        let win_item = NSMenuItem::initWithTitle_action_keyEquivalent(
            NSMenuItem::alloc(mtm),
            &NSString::from_str("Cửa sổ"),
            None,
            &NSString::from_str(""),
        );
        let win_menu = NSMenu::initWithTitle(NSMenu::alloc(mtm), &NSString::from_str("Cửa sổ"));
        win_menu.addItem(&item(mtm, "Thu nhỏ", None, "m", None, 0));
        {
            let mini = win_menu.itemAtIndex(win_menu.numberOfItems() - 1);
            if let Some(mini) = mini {
                mini.setAction(Some(objc2::sel!(performMiniaturize:)));
            }
        }
        win_menu.addItem(&item(mtm, "Phóng to/Nhỏ", None, "", None, 0));
        {
            let zoom_it = win_menu.itemAtIndex(win_menu.numberOfItems() - 1);
            if let Some(z) = zoom_it {
                z.setAction(Some(objc2::sel!(performZoom:)));
            }
        }
        win_menu.addItem(&NSMenuItem::separatorItem(mtm));
        win_menu.addItem(&item(mtm, "Đóng cửa sổ", None, "w", Some(t), 3));
        win_menu.addItem(&NSMenuItem::separatorItem(mtm));
        win_menu.addItem(&item(mtm, "Phóng to chữ", None, "+", Some(t), 20));
        win_menu.addItem(&item(mtm, "Thu nhỏ chữ", None, "-", Some(t), 21));
        win_menu.addItem(&item(mtm, "Kích thước chữ gốc", None, "0", Some(t), 22));
        win_item.setSubmenu(Some(&win_menu));
        main.addItem(&win_item);
        app.setMainMenu(Some(&main));
    }

    // Giữ target sống suốt đời app.
    std::mem::forget(target);
}

#[allow(dead_code)]
pub fn open_about() {
    let Some(mtm) = MainThreadMarker::new() else { return };
    let app = NSApplication::sharedApplication(mtm);
    unsafe {
        let _: () = msg_send![&app, orderFrontStandardAboutPanel: objc2::ffi::Nil];
    }
}

// ---------- Hộp hỏi + hộp lưu ----------

/// Hỏi trước khi thoát (asksBeforeQuit). true = thoát.
pub fn confirm_quit() -> bool {
    let Some(mtm) = MainThreadMarker::new() else { return true };
    {
        let alert = objc2_app_kit::NSAlert::new(mtm);
        alert.setMessageText(&NSString::from_str("Thoát RMChat?"));
        alert.setInformativeText(&NSString::from_str(
            "Các tài khoản đang thức sẽ ngủ và không nhận thông báo cho tới khi bạn mở lại.",
        ));
        alert.addButtonWithTitle(&NSString::from_str("Thoát"));
        alert.addButtonWithTitle(&NSString::from_str("Ở lại"));
        alert.setAlertStyle(objc2_app_kit::NSAlertStyle::Warning);
        let r = alert.runModal();
        r == objc2_app_kit::NSAlertFirstButtonReturn
    }
}

/// Hỏi nơi lưu file khi tải về (asksDownloadLocation). Trả về đường dẫn đã chọn.
pub fn save_panel(default_name: &str) -> Option<std::path::PathBuf> {
    let Some(mtm) = MainThreadMarker::new() else { return None };
    {
        let panel = objc2_app_kit::NSSavePanel::savePanel(mtm);
        panel.setNameFieldStringValue(&NSString::from_str(default_name));
        if panel.runModal() == objc2_app_kit::NSModalResponseOK {
            let url = panel.URL()?;
            url.path().map(|p| std::path::PathBuf::from(p.to_string()))
        } else {
            None
        }
    }
}
