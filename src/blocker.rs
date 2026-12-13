// Chặn máy chủ quảng cáo & theo dõi: WKContentRuleList cho mỗi webview.
// Danh sách tên máy chủ tracker/quảng cáo phổ biến (analytics, doubleclick, criteo…).
// Chỉ khả dụng trên macOS (WKContentRuleList); Windows/Linux chưa có cơ chế
// thay thế tương đương trong wry nên init/attach là no-op.

#[cfg(target_os = "macos")]
use objc2::rc::Retained;
#[cfg(target_os = "macos")]
use objc2::MainThreadMarker;
#[cfg(target_os = "macos")]
use objc2_foundation::NSString;
#[cfg(target_os = "macos")]
use objc2_web_kit::{
    WKContentRuleList, WKContentRuleListStore, WKWebView,
};
#[cfg(target_os = "macos")]
use std::sync::Mutex;

#[cfg(target_os = "macos")]
const TRACKER_DOMAINS: &[&str] = &[
    "doubleclick.net",
    "google-analytics.com",
    "googleadservices.com",
    "googlesyndication.com",
    "analytics.twitter.com",
    "ads-twitter.com",
    "mc.yandex.ru",
    "moatads.com",
    "px.ads.linkedin.com",
    "scorecardresearch.com",
    "quantserve.com",
    "criteo.com",
    "criteo.net",
    "taboola.com",
    "outbrain.com",
];

#[cfg(target_os = "macos")]
fn rules_json() -> String {
    let mut parts = Vec::new();
    for d in TRACKER_DOMAINS {
        parts.push(format!(
            r#"{{"trigger":{{"url-filter":"[^/]*{d}.*","resource-type":["image","script","stylesheet","raw"]}},"action":{{"type":"block"}}}}"#,
            d = d.replace('.', r"\.")
        ));
    }
    format!("[{}]", parts.join(","))
}

// WKContentRuleList chỉ dùng trên main thread; lưu con trỏ thô và truy cập
// từ main thread duy nhất (init + attach đều chạy main).
#[cfg(target_os = "macos")]
static COMPILED: Mutex<usize> = Mutex::new(0);

/// Biên dịch luật một lần lúc khởi động (bất đồng bộ, xong thì mọi webview mới gắn được).
#[cfg(target_os = "macos")]
pub fn init() {
    let Some(mtm) = MainThreadMarker::new() else { return };
    let json = rules_json();
    let Some(store) = (unsafe { WKContentRuleListStore::defaultStore(mtm) }) else { return };
    let done = block2::RcBlock::new(move |list: *mut WKContentRuleList, _err: *mut objc2_foundation::NSError| {
        if !list.is_null() {
            let list = unsafe { Retained::retain_autoreleased(list) };
            if let Some(list) = list {
                *COMPILED.lock().unwrap() = Retained::as_ptr(&list) as usize;
                // Giữ bản Retained sống: forget để không release.
                std::mem::forget(list);
                eprintln!("[blocker] compiled tracker rules");
            }
        }
    });
    unsafe {
        store.compileContentRuleListForIdentifier_encodedContentRuleList_completionHandler(
            Some(&NSString::from_str("rmchat-trackers")),
            Some(&NSString::from_str(&json)),
            Some(&done),
        );
    }
}

/// Gắn luật đã biên dịch vào content controller của webview (no-op nếu chưa xong).
#[cfg(target_os = "macos")]
pub fn attach(wv: &wry::WebView) {
    use wry::WebViewExtMacOS;
    let ptr = *COMPILED.lock().unwrap();
    if ptr == 0 {
        return;
    }
    let list = unsafe { &*(ptr as *const WKContentRuleList) };
    let wk = wv.webview();
    let controller = unsafe { wk.configuration().userContentController() };
    unsafe { controller.addContentRuleList(list) };
}

#[cfg(not(target_os = "macos"))]
pub fn init() {}

#[cfg(not(target_os = "macos"))]
pub fn attach(_wv: &wry::WebView) {}
