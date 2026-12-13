// Thông báo: macOS dùng UNUserNotificationCenter (banner kèm ảnh đại diện,
// nhận cú bấm qua delegate). Windows/Linux dùng notify-rust (toast/winrt và
// dbus) — bấm banner gửi sự kiện NotifClick y như macOS trên Linux; trên
// Windows toast chưa bắt được cú bấm (giới hạn của winrt-notification).

#[cfg(target_os = "macos")]
mod imp {
use objc2::rc::Retained;
use objc2::runtime::ProtocolObject;
use objc2::runtime::{AnyObject, NSObject};
use objc2::{define_class, MainThreadOnly, msg_send};
use objc2::runtime::NSObjectProtocol;
use objc2_foundation::{ns_string, NSDictionary, MainThreadMarker, NSString, NSURL};
use objc2_user_notifications::{
    UNAuthorizationOptions, UNMutableNotificationContent, UNNotification,
    UNNotificationAttachment, UNNotificationPresentationOptions, UNNotificationRequest,
    UNNotificationResponse, UNNotificationSound, UNUserNotificationCenter,
    UNUserNotificationCenterDelegate,
};
use std::sync::Mutex;
use tao::event_loop::EventLoopProxy;

use crate::Ev;

/// Proxy dùng chung cho delegate (đặt một lần lúc khởi động, main thread).
static CLICK_PROXY: Mutex<Option<EventLoopProxy<Ev>>> = Mutex::new(None);

pub fn init(proxy: EventLoopProxy<Ev>) {
    *CLICK_PROXY.lock().unwrap() = Some(proxy);
    let center = UNUserNotificationCenter::currentNotificationCenter();
    let mtm = MainThreadMarker::new().expect("phải ở main thread");
    let delegate = mtm.alloc::<NotifDelegate>().set_ivars(());
    let delegate: Retained<NotifDelegate> = unsafe { msg_send![super(delegate), init] };
    let obj = ProtocolObject::from_ref(&*delegate);
    center.setDelegate(Some(&obj));
    let block = block2::RcBlock::new(|_granted: objc2::runtime::Bool, _err: *mut objc2_foundation::NSError| {});
    center.requestAuthorizationWithOptions_completionHandler(
        UNAuthorizationOptions::from_iter([
            UNAuthorizationOptions::Badge,
            UNAuthorizationOptions::Sound,
            UNAuthorizationOptions::Alert,
        ]),
        &block,
    );
    // Giữ delegate sống suốt đời app (center giữ tham chiếu yếu).
    std::mem::forget(delegate);
}

/// Thông tin cần điều hướng khi người dùng bấm banner.
#[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
pub struct NotifRef {
    pub account: u32,
    /// "notif" → gọi __rmchatShim.click(js_id); "thread" → __rmchatProbe.openThread(key, name).
    pub kind: String,
    pub ref_id: String,
    pub name: String,
}

/// Thông số đăng thông báo: sound/focus đã được caller tính sẵn.
pub fn post(account: u32, title: &str, body: &str, sound: bool, icon: &str, r: &NotifRef) {
    let mtm = match MainThreadMarker::new() {
        Some(m) => m,
        None => return,
    };
    let _ = mtm;
    let center = UNUserNotificationCenter::currentNotificationCenter();
    let ident = format!("rmchat-{}-{}", account, r.ref_id);
    let content = UNMutableNotificationContent::new();
    content.setTitle(&NSString::from_str(title));
    if !body.is_empty() {
        content.setBody(&NSString::from_str(body));
    }
    content.setThreadIdentifier(&NSString::from_str(&format!("acct-{account}")));
    if sound {
        content.setSound(Some(&UNNotificationSound::defaultSound()));
    }
    {
        let dict = NSDictionary::from_slices(
            &[ns_string!("account"), ns_string!("kind"), ns_string!("ref_id"), ns_string!("name")],
            &[
                &*NSString::from_str(&account.to_string()),
                &*NSString::from_str(&r.kind),
                &*NSString::from_str(&r.ref_id),
                &*NSString::from_str(&r.name),
            ],
        );
        // NSDictionary<NSString, NSString> → NSDictionary (generic mặc định).
        let dict: Retained<NSDictionary> = unsafe { Retained::cast_unchecked(dict) };
        // setUserInfo yêu cầu unsafe (dictionary phải giữ kiểu đúng).
        unsafe { content.setUserInfo(&dict) };
    }

    // Ảnh đại diện: tải đồng bộ (timeout 4s) rồi gắn attachment. Nếu lỗi thì
    // vẫn đăng banner không ảnh.
    if let Some(path) = fetch_icon(icon) {
        unsafe {
            let url = NSURL::fileURLWithPath(&NSString::from_str(&path.to_string_lossy()));
            if let Ok(att) = UNNotificationAttachment::attachmentWithIdentifier_URL_options_error(
                &NSString::from_str("avatar"),
                &url,
                None,
            ) {
                let arr = objc2_foundation::NSArray::from_retained_slice(&[att]);
                let arr: Retained<objc2_foundation::NSArray<UNNotificationAttachment>> =
                    Retained::cast_unchecked(arr);
                content.setAttachments(&arr);
            }
        }
    }
    let req = UNNotificationRequest::requestWithIdentifier_content_trigger(
        &NSString::from_str(&ident),
        &content,
        None,
    );
    let done = block2::RcBlock::new(|_err: *mut objc2_foundation::NSError| {});
    center.addNotificationRequest_withCompletionHandler(&req, Some(&done));
}

/// Xoá banner đã đăng (trang gọi close()).
pub fn remove(account: u32, ref_id: &str) {
    let center = UNUserNotificationCenter::currentNotificationCenter();
    let ident = NSString::from_str(&format!("rmchat-{}-{}", account, ref_id));
    let arr = objc2_foundation::NSArray::from_retained_slice(&[ident]);
    center.removeDeliveredNotificationsWithIdentifiers(&arr);
    center.removePendingNotificationRequestsWithIdentifiers(&arr);
}

/// Tải ảnh đại diện về file PNG trong thư mục tạm; lỗi thì trả None (không sao).
fn fetch_icon(icon: &str) -> Option<std::path::PathBuf> {
    use std::io::Read;
    let bytes: Vec<u8> = if let Some(rest) = icon.strip_prefix("data:image/") {
        // data:image/png;base64,XXXX
        let b64 = rest.split(',').nth(1)?;
        use base64::Engine;
        base64::engine::general_purpose::STANDARD.decode(b64).ok()?
    } else if icon.starts_with("https://") {
        let resp = ureq::get(icon)
            .timeout(std::time::Duration::from_secs(4))
            .call()
            .ok()?;
        if resp.status() != 200 {
            return None;
        }
        let mut buf = Vec::new();
        resp.into_reader().take(2_000_000).read_to_end(&mut buf).ok()?;
        buf
    } else {
        return None; // blob: và http: bỏ qua
    };
    if bytes.is_empty() {
        return None;
    }
    // Chuyển về PNG cho chắc ăn (attachment không nhận mọi định dạng).
    let img = image::load_from_memory(&bytes).ok()?;
    let png = {
        let mut out = std::io::Cursor::new(Vec::new());
        img.write_to(&mut out, image::ImageFormat::Png).ok()?;
        out.into_inner()
    };
    let dir = std::env::temp_dir().join("rmchat-notif");
    std::fs::create_dir_all(&dir).ok();
    let hash = fnv1a(icon);
    let path = dir.join(format!("{hash}.png"));
    std::fs::write(&path, png).ok()?;
    Some(path)
}

fn fnv1a(s: &str) -> u64 {
    let mut h: u64 = 0xcbf29ce484222325;
    for b in s.bytes() {
        h ^= b as u64;
        h = h.wrapping_mul(0x100000001b3);
    }
    h
}

define_class!(
    #[unsafe(super(NSObject))]
    #[thread_kind = MainThreadOnly]
    #[ivars = ()]
    struct NotifDelegate;

    unsafe impl NSObjectProtocol for NotifDelegate {}

    unsafe impl UNUserNotificationCenterDelegate for NotifDelegate {
        #[unsafe(method(userNotificationCenter:willPresentNotification:withCompletionHandler:))]
        #[allow(non_snake_case)]
        unsafe fn userNotificationCenter_willPresentNotification_withCompletionHandler(
            &self,
            _center: &UNUserNotificationCenter,
            _notification: &UNNotification,
            completion_handler: &block2::DynBlock<dyn Fn(UNNotificationPresentationOptions)>,
        ) {
            let opts = UNNotificationPresentationOptions::from_iter([
                UNNotificationPresentationOptions::Banner,
                UNNotificationPresentationOptions::List,
                UNNotificationPresentationOptions::Sound,
            ]);
            completion_handler.call((opts,));
        }

        #[unsafe(method(userNotificationCenter:didReceiveNotificationResponse:withCompletionHandler:))]
        #[allow(non_snake_case)]
        unsafe fn userNotificationCenter_didReceiveNotificationResponse_withCompletionHandler(
            &self,
            _center: &UNUserNotificationCenter,
            response: &UNNotificationResponse,
            completion_handler: &block2::DynBlock<dyn Fn()>,
        ) {
            let ui: Retained<NSDictionary<NSString, AnyObject>> = unsafe {
                Retained::cast_unchecked(response.notification().request().content().userInfo())
            };
            let get = |k: &NSString| -> String {
                ui.objectForKey(k)
                    .and_then(|v| v.downcast::<NSString>().ok())
                    .map(|s| s.to_string())
                    .unwrap_or_default()
            };
            let account: u32 = get(ns_string!("account")).parse().unwrap_or(0);
            let kind = get(ns_string!("kind"));
            let ref_id = get(ns_string!("ref_id"));
            let name = get(ns_string!("name"));
            if account != 0 {
                if let Some(p) = CLICK_PROXY.lock().unwrap().as_ref() {
                    let _ = p.send_event(Ev::NotifClick(NotifRef { account, kind, ref_id, name }));
                }
            }
            completion_handler.call(());
        }
    }
);
} // mod imp (macOS)

// ==================== Windows + Linux ====================

#[cfg(not(target_os = "macos"))]
mod imp {
    use std::sync::Mutex;
    use tao::event_loop::EventLoopProxy;

    use crate::Ev;

    static CLICK_PROXY: Mutex<Option<EventLoopProxy<Ev>>> = Mutex::new(None);

    /// Windows: AUMID riêng đã đăng ký được chưa (xem platform::register_aumid).
    #[cfg(target_os = "windows")]
    static OWN_AUMID: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);

    pub fn init(proxy: EventLoopProxy<Ev>) {
        *CLICK_PROXY.lock().unwrap() = Some(proxy);
        #[cfg(target_os = "windows")]
        OWN_AUMID.store(crate::platform::register_aumid(), std::sync::atomic::Ordering::Relaxed);
    }

    /// Thông tin cần điều hướng khi người dùng bấm banner.
    #[derive(Debug, Clone, serde::Serialize, serde::Deserialize)]
    pub struct NotifRef {
        pub account: u32,
        /// "notif" → gọi __rmchatShim.click(js_id); "thread" → __rmchatProbe.openThread(key, name).
        pub kind: String,
        pub ref_id: String,
        pub name: String,
    }

    /// Đăng toast/banner. Chạy trong thread riêng để không chặn event loop
    /// (dbus gọi đồng bộ, winrt hiển thị nhanh nhưng cứ tách cho chắc).
    pub fn post(_account: u32, title: &str, body: &str, sound: bool, _icon: &str, r: &NotifRef) {
        let title = title.to_string();
        let body = body.to_string();
        let r = r.clone();
        std::thread::spawn(move || {
            let mut n = notify_rust::Notification::new();
            n.summary(&title).body(&body).appname("RMChat").timeout(notify_rust::Timeout::Default);
            let click = move || {
                if let Some(p) = CLICK_PROXY.lock().ok().and_then(|g| g.clone()) {
                    let _ = p.send_event(Ev::NotifClick(r));
                }
            };
            #[cfg(target_os = "windows")]
            {
                // AUMID riêng (tên + icon RMChat) nếu đăng ký được; không thì
                // mượn AUMID PowerShell để banner vẫn hiện.
                if OWN_AUMID.load(std::sync::atomic::Ordering::Relaxed) {
                    n.app_id(crate::platform::AUMID);
                } else {
                    n.app_id("{1AC14E77-02E7-4E5D-B744-2EB1AE5198B7}\\WindowsPowerShell\\v1.0\\powershell.exe");
                }
                // Không đặt sound_name thì winrt ghi <audio silent="true"/>:
                // toast luôn câm, bỏ qua công tắc Âm báo.
                if sound {
                    n.sound_name("Default");
                }
                // Bấm thân toast = NotificationResponse::Default (không cần nút).
                if let Ok(handle) = n.show() {
                    let _ = handle.wait_for_response(|resp: &notify_rust::NotificationResponse| {
                        if matches!(resp, notify_rust::NotificationResponse::Default) {
                            click();
                        }
                    });
                }
            }
            #[cfg(target_os = "linux")]
            {
                n.hint(notify_rust::Hint::SuppressSound(!sound));
                if sound {
                    n.sound_name("message-new-instant");
                }
                // "default" = bấm vào thân banner (server hỗ trợ actions).
                if let Ok(handle) = n.action("default", "Mở").show() {
                    handle.wait_for_action(|action| {
                        if action == "default" {
                            click();
                        }
                    });
                }
            }
        });
    }

    /// Xoá banner đã đăng: dbus/winrt không xoá toast theo id được một cách
    /// chắc chắn, nên bỏ qua (banner tự tắt theo timeout hệ thống).
    pub fn remove(_account: u32, _ref_id: &str) {}
}

// Route: mọi call site gọi notify::imp::* qua lại tên cũ.
#[cfg(target_os = "macos")]
pub use imp::{init, post, remove, NotifRef};
#[cfg(not(target_os = "macos"))]
pub use imp::{init, post, remove, NotifRef};
