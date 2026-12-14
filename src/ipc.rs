// Định tuyến tin nhắn từ webview: shim/probe (account) và lệnh từ UI.

use serde_json::Value;
use std::collections::HashMap;
use tao::event_loop::EventLoopWindowTarget;
#[cfg(target_os = "macos")]
use tao::platform::macos::EventLoopWindowTargetExtMacOS;

use crate::history::{DbCmd, Entry};
#[cfg(target_os = "macos")]
use crate::macos;
#[allow(unused_imports)]
use crate::platform;
use crate::notify::{self, NotifRef};
use crate::state::{Account, AccountSettings, AccState};
use crate::webviews;
use crate::{App, Ev};

#[derive(Debug, Clone)]
pub enum Src {
    Ui,
    Account(u32),
}

#[derive(Default, Debug, Clone, Copy)]
pub struct Unread {
    pub title: u32,
    pub badge: u32,
    pub list: u32,
    /// Số thông báo trang phát ra kể từ lần xem account gần nhất.
    pub notif: u32,
}

impl Unread {
    pub fn total(&self) -> u32 {
        self.notif.max(self.title).max(self.badge).max(self.list)
    }
}

pub fn handle(app: &mut App, src: Src, url: String, body: String) {
    let debug = std::env::var("RMCHAT_DEBUG").is_ok();
    let msg: Value = match serde_json::from_str(&body) {
        Ok(v) => v,
        Err(e) => {
            if debug {
                eprintln!("[ipc] {src:?} {url}: JSON lỗi: {e}");
            }
            return;
        }
    };
    if debug {
        let t = msg.get("type").and_then(|v| v.as_str()).unwrap_or("");
        let cmd = msg.get("cmd").and_then(|v| v.as_str()).unwrap_or("");
        if !t.is_empty() || !cmd.is_empty() {
            eprintln!("[ipc] {src:?} {url}: type={t}{cmd}");
        }
    }
    // Phím tắt Ctrl (keys.js, Windows/Linux) — đến từ bất kỳ webview nào.
    if msg.get("type").and_then(|v| v.as_str()) == Some("shortcut") {
        if msg.get("quit").and_then(|v| v.as_bool()) == Some(true) {
            let _ = app.proxy.send_event(Ev::Quit);
        } else if let Some(tag) = msg.get("tag").and_then(|v| v.as_u64()) {
            handle_menu(app, tag as u32);
        }
        return;
    }
    match src {
        Src::Ui => handle_ui(app, msg),
        Src::Account(id) => handle_page(app, id, msg),
    }
}

fn handle_ui(app: &mut App, msg: Value) {
    let cmd = msg.get("cmd").and_then(|v| v.as_str()).unwrap_or("");
    if std::env::var("RMCHAT_DEBUG").is_ok() && msg.get("type").and_then(|v| v.as_str()) == Some("debug-tiles") {
        eprintln!("[audit] tiles={} services={}", msg.get("n").and_then(|v| v.as_u64()).unwrap_or(0), msg.get("services").and_then(|v| v.as_u64()).unwrap_or(0));
    }
    match cmd {
        "ui-ready" => {
            let keep = app.p.settings.inbox_keep_days;
            let _ = app.db.tx.send(DbCmd::Prune { keep_days: keep });
            // Thứ tự: khoá → onboarding → "Có gì mới", rồi mới refresh. Trước
            // đây refresh chạy trước, với 0 tài khoản nó mở empty state nên
            // onboarding không bao giờ hiện ở lần cài mới. Empty state được
            // phép bị thay (nó tự quay lại khi sheet đóng mà vẫn 0 tài khoản).
            let free = app.overlay_kind.is_empty() || app.overlay_kind == "empty";
            if app.p.settings.lock_enabled && !app.locked {
                app.lock();
            } else if !app.p.welcome_done && free {
                app.open_overlay("welcome");
            } else if app.p.seen_version.as_deref() != Some(crate::assets::APP_VERSION) && free {
                // Lần cài mới (chưa qua onboarding) không cần "Có gì mới".
                app.open_overlay("whatsnew");
            }
            app.refresh();
        }
        "whatnew-seen" => {
            app.p.seen_version = Some(crate::assets::APP_VERSION.to_string());
            app.save();
        }
        // Sheet vừa dựng xong: đẩy state sang để nó vẽ (nó chờ mới vẽ).
        "modal-ready" => app.refresh(),
        "open-picker" => app.open_overlay("picker"),
        "open-workspace" => app.open_overlay("workspace"),
        "open-settings" => app.open_overlay("settings"),
        "open-inbox" => app.open_overlay("inbox"),
        "open-whatsnew" => app.open_overlay("whatsnew"),
        "open-account" => {
            let id = msg.get("id").and_then(|v| v.as_u64()).unwrap_or(0) as u32;
            // Id đi theo URL: gọi evaluate_script ngay sau khi dựng thì trang
            // chưa load xong, sheet sẽ trống.
            app.open_overlay_arg("account", Some(id));
        }
        "whatsnew-ready" => {
            if let Some(wv) = app.overlay.as_ref() {
                let _ = wv.evaluate_script(&format!(
                    "window.rmShowWhatsNew && rmShowWhatsNew({})",
                    crate::assets::VERSION_HISTORY
                ));
            }
        }
        // Đang khoá thì chỉ mở khoá đúng mật khẩu mới đóng được màn khoá.
        "modal-close" => {
            if !app.locked {
                app.close_overlay();
            }
        }
        "welcome-done" => {
            app.p.welcome_done = true;
            // Lần cài mới đã thấy onboarding: không bật thêm "Có gì mới".
            app.p.seen_version = Some(crate::assets::APP_VERSION.to_string());
            app.save();
            app.close_overlay();
            app.refresh();
        }
        "sidebar-toggle" => {
            let collapsed = msg.get("collapsed").and_then(|v| v.as_bool()).unwrap_or(app.p.sidebar_collapsed);
            if collapsed != app.p.sidebar_collapsed {
                app.p.sidebar_collapsed = collapsed;
                app.save();
                webviews::relayout(&app.window, &app.ui, &app.webviews, collapsed);
                crate::platform::resize_vibrancy(&app.window, collapsed);
                // Empty state chừa đúng bề rộng sidebar mới.
                app.relayout_overlay();
                // Rail cần biết để vẽ lại (lệnh có thể đến từ sheet cài đặt).
                app.refresh();
            }
        }
        "unlock-check" => {
            let pw = msg.get("password").and_then(|v| v.as_str()).unwrap_or("");
            let ok = app
                .p
                .settings
                .lock_password
                .as_deref()
                .map(|stored| crate::state::password_matches(stored, pw))
                .unwrap_or(true); // chưa đặt mật khẩu thì mở tự do
            if ok {
                // Mật khẩu cũ lưu chữ thường: nâng lên dạng băm ngay khi khớp.
                if app.p.settings.lock_password.as_deref().is_some_and(|s| !s.starts_with("sha256:")) {
                    app.p.settings.lock_password = Some(crate::state::hash_password(pw));
                    app.save();
                }
                // Rust tự đóng màn khoá: không tin vào lệnh đóng từ trang.
                app.locked = false;
                app.close_overlay();
                app.refresh();
            } else {
                app.eval_sheet("window.rmUnlockResult && rmUnlockResult(false)");
            }
        }
        "activate" => {
            if let Some(id) = msg.get("id").and_then(|v| v.as_u64()) {
                app.activate(id as u32);
            }
        }
        "add-account" => {
            let service = msg.get("service").and_then(|v| v.as_str()).unwrap_or("custom").to_string();
            let url = msg.get("url").and_then(|v| v.as_str()).unwrap_or("").to_string();
            app.add_account(service, url);
        }
        "remove-account" => {
            if let Some(id) = msg.get("id").and_then(|v| v.as_u64()) {
                app.remove_account(id as u32);
            }
        }
        "account-update" => {
            let id = msg.get("id").and_then(|v| v.as_u64()).unwrap_or(0) as u32;
            let label = msg.get("label").and_then(|v| v.as_str()).map(|s| s.to_string());
            let url = msg.get("url").and_then(|v| v.as_str()).map(|s| s.to_string());
            let color = if msg.get("color").is_some() {
                Some(if msg["color"].is_null() { None } else { msg["color"].as_str().map(|s| s.to_string()) })
            } else {
                None
            };
            let proxy = if msg.get("proxy").is_some() {
                Some(if msg["proxy"].is_null() { None } else { msg["proxy"].as_str().map(|s| s.to_string()) })
            } else {
                None
            };
            let settings = msg.get("settings").cloned();
            app.update_account(id, label, url, color, proxy, settings);
        }
        "sleep" | "wake" => {
            if let Some(id) = msg.get("id").and_then(|v| v.as_u64()) {
                let id = id as u32;
                if cmd == "sleep" {
                    app.sleep(id);
                } else {
                    app.activate(id);
                }
            }
        }
        "reload" => {
            if let Some(id) = msg.get("id").and_then(|v| v.as_u64()) {
                if let Some(wv) = app.webviews.get(&(id as u32)) {
                    let _ = wv.reload();
                }
            }
        }
        "workspace-new" => {
            if let Some(name) = msg.get("name").and_then(|v| v.as_str()) {
                app.workspace_new(name);
            }
        }
        "workspace-switch" => {
            if let Some(id) = msg.get("id").and_then(|v| v.as_u64()) {
                app.workspace_switch(id as u32);
            }
        }
        "workspace-rename" => {
            let id = msg.get("id").and_then(|v| v.as_u64()).unwrap_or(0) as u32;
            if let Some(name) = msg.get("name").and_then(|v| v.as_str()) {
                let name = name.trim();
                if !name.is_empty() {
                    if let Some(w) = app.p.workspaces.iter_mut().find(|w| w.id == id) {
                        w.name = name.to_string();
                        app.save();
                        app.refresh();
                    }
                }
            }
        }
        "workspace-delete" => {
            if let Some(id) = msg.get("id").and_then(|v| v.as_u64()) {
                app.workspace_delete(id as u32);
            }
        }
        "focus-toggle" => {
            app.p.settings.focus = !app.p.settings.focus;
            app.save();
            app.refresh();
        }
        "global-update" => {
            if let Some(s) = msg.get("settings") {
                if let Ok(mut g) = serde_json::from_value::<crate::state::GlobalSettings>(s.clone()) {
                    // Ô trống / "set" (giá trị che từ ui_state) = giữ mật khẩu cũ;
                    // mật khẩu mới thì lưu dạng băm. Tắt khoá thì xoá hẳn.
                    match g.lock_password.as_deref() {
                        None | Some("set") => g.lock_password = app.p.settings.lock_password.clone(),
                        Some("") => g.lock_password = None,
                        Some(pw) => g.lock_password = Some(crate::state::hash_password(pw)),
                    }
                    if !g.lock_enabled {
                        g.lock_password = None;
                    }
                    app.p.settings = g;
                    crate::ASKS_DOWNLOAD_LOCATION.store(
                        app.p.settings.asks_download_location,
                        std::sync::atomic::Ordering::Relaxed,
                    );
                    crate::platform::set_appearance(&app.window, &app.p.settings.appearance);
                    app.enforce_awake_limit();
                    app.save();
                    app.refresh();
                }
            }
        }
        "inbox-request" => {
            let limit = msg.get("limit").and_then(|v| v.as_u64()).unwrap_or(60) as i64;
            let (tx, rx) = std::sync::mpsc::sync_channel::<Vec<Entry>>(1);
            let _ = app.db.tx.send(DbCmd::Recent { limit, resp: tx });
            if let Ok(entries) = rx.recv_timeout(std::time::Duration::from_millis(600)) {
                let js = format!(
                    "window.rmInbox && rmInbox({})",
                    serde_json::to_string(&entries).unwrap_or_else(|_| "[]".into())
                );
                // Cả rail (đếm trên nút Hộp thư) lẫn sheet đang mở đều cần.
                let _ = app.ui.evaluate_script(&js);
                app.eval_sheet(&js);
            }
        }
        "inbox-open" => {
            let seq = msg.get("seq").and_then(|v| v.as_u64()).unwrap_or(0) as i64;
            let (tx, rx) = std::sync::mpsc::sync_channel::<Vec<Entry>>(1);
            let _ = app.db.tx.send(DbCmd::Recent { limit: 200, resp: tx });
            if let Ok(entries) = rx.recv_timeout(std::time::Duration::from_millis(600)) {
                if let Some(e) = entries.iter().find(|e| e.seq == seq) {
                    let r = NotifRef {
                        account: e.account,
                        kind: e.kind.clone(),
                        ref_id: e.ref_id.clone(),
                        name: e.sender.clone(),
                    };
                    app.activate(r.account);
                    handle_notif_click(app, &r);
                    let _ = app.db.tx.send(DbCmd::MarkSeq { seq });
                }
            }
        }
        "storage-clear-all" => {
            let _ = app.db.tx.send(DbCmd::ClearAll);
            app.refresh_unread();
        }
        "storage-counts" => {
            let (tx, rx) = std::sync::mpsc::sync_channel::<(i64, i64)>(1);
            let _ = app.db.tx.send(DbCmd::Counts { resp: tx });
            if let Ok(c) = rx.recv_timeout(std::time::Duration::from_millis(600)) {
                app.eval_sheet(&format!("window.rmStorage && rmStorage([{},{}])", c.0, c.1));
            }
        }
        "storage-account-clear" => {
            if let Some(id) = msg.get("id").and_then(|v| v.as_u64()) {
                app.clear_site_data(id as u32);
            }
        }
        _ => {}
    }
}

fn handle_page(app: &mut App, id: u32, msg: Value) {
    let Some(kind) = msg.get("type").and_then(|v| v.as_str()).map(|s| s.to_string()) else { return };
    // Cầu nối dán ảnh clipboard (Linux): shim nhờ app đọc hộ ảnh qua GTK.
    // Không cần metadata account, xử lý trước bước tra account bên dưới.
    if kind == "paste-clip-image" {
        crate::clipboard::bridge(app, id);
        return;
    }
    let account_meta = app.p.accounts.iter().find(|a| a.id == id).map(|a| {
        (a.label.clone(), a.service.clone(), a.settings.notifications, a.settings.sound, a.settings.read_names)
    });
    let Some((account_label, service_id, notifications_on, sound_on, read_names)) = account_meta else { return };
    let global_sound = app.p.settings.sound;
    let focus = app.p.settings.focus;
    let quiet = app.p.settings.quiet.active(std::time::SystemTime::now());
    let shows_content = app.p.settings.shows_content;
    const HIDDEN_BODY: &str = "Bạn có tin nhắn mới";

    match kind.as_str() {
        // Trang phát Notification (hoặc SW message kiểu Telegram).
        "notification" => {
            let title = msg.get("title").and_then(|v| v.as_str()).unwrap_or("").to_string();
            let body = msg.get("body").and_then(|v| v.as_str()).unwrap_or("").to_string();
            let js_id = msg.get("id").and_then(|v| v.as_str()).unwrap_or("").to_string();
            let icon = msg.get("icon").and_then(|v| v.as_str()).unwrap_or("").to_string();
            let silent = msg.get("silent").and_then(|v| v.as_bool()).unwrap_or(false);
            let service = app.p.accounts.iter().find(|a| a.id == id).map(|a| a.service.clone()).unwrap_or_default();

            // Đang nhìn đúng tài khoản này (cửa sổ có focus, không sheet nào che)
            // thì tin đã được thấy: không cộng vào số chưa đọc.
            let viewing = app.p.active_account == Some(id) && app.window.is_focused() && app.overlay.is_none();
            if !viewing {
                app.unread.entry(id).or_default().notif += 1;
            }

            let _ = app.db.tx.send(DbCmd::Insert {
                account: id,
                service,
                sender: title.clone(),
                body: body.clone(),
                kind: "notif",
                ref_id: js_id.clone(),
            });

            if notifications_on && !focus && !quiet {
                // "Hiện nội dung tin": tắt thì banner chỉ báo có tin, tên người
                // gửi vẫn giữ (tiêu đề), nội dung vẫn vào hộp thư.
                // Trang gửi thông báo thiếu tiêu đề/nội dung: không đăng banner trống.
                let shown_title = if shows_content && !title.trim().is_empty() { title.clone() } else { account_label.clone() };
                let shown_body = if shows_content && !body.trim().is_empty() { body.clone() } else { HIDDEN_BODY.to_string() };
                let r = NotifRef { account: id, kind: "notif".into(), ref_id: js_id, name: title.clone() };
                notify::post(id, &shown_title, &shown_body, sound_on && global_sound && !silent, &icon, &r);
            }
            app.refresh_unread();
        }
        // Trang xin đóng thông báo đã đăng.
        "close" => {
            let js_id = msg.get("id").and_then(|v| v.as_str()).unwrap_or("").to_string();
            if !js_id.is_empty() {
                notify::remove(id, &js_id);
            }
        }
        // Số unread từ ba nguồn của probe.
        "title-count" => {
            let c = msg.get("count").and_then(|v| v.as_u64()).unwrap_or(0) as u32;
            // Trang có danh sách hội thoại đếm riêng (Messenger) thì số trong tiêu đề là
            // thông báo chung của cả Facebook (chuông, lời mời…), không phải tin nhắn.
            let counts_own = crate::catalog::service_by_id(&service_id).and_then(|s| s.list.as_ref()).is_some_and(|l| l.count_unread);
            app.unread.entry(id).or_default().title = if counts_own { 0 } else { c };
            app.refresh_unread();
        }
        "badge" => {
            let c = msg.get("count").and_then(|v| v.as_u64()).unwrap_or(0) as u32;
            app.unread.entry(id).or_default().badge = c;
            app.refresh_unread();
        }
        "list-count" => {
            let c = msg.get("count").and_then(|v| v.as_u64()).unwrap_or(0) as u32;
            app.unread.entry(id).or_default().list = c;
            app.refresh_unread();
        }
        // Hàng hội thoại vừa có tin (Messenger: không tự phát Notification).
        "thread" => {
            let key = msg.get("key").and_then(|v| v.as_str()).unwrap_or("").to_string();
            let name = msg.get("name").and_then(|v| v.as_str()).unwrap_or("").to_string();
            let preview = msg.get("preview").and_then(|v| v.as_str()).unwrap_or("").to_string();
            if key.is_empty() {
                return;
            }
            if read_names && !preview.is_empty() {
                app.previews.insert(id, format!("{name}: {preview}"));
            }
            let service = app.p.accounts.iter().find(|a| a.id == id).map(|a| a.service.clone()).unwrap_or_default();
            let _ = app.db.tx.send(DbCmd::Insert {
                account: id,
                service,
                sender: name.clone(),
                body: preview.clone(),
                kind: "thread",
                ref_id: key.clone(),
            });
            if notifications_on && !focus && !quiet {
                let show = read_names && shows_content;
                let title = if show && !name.is_empty() { name } else { account_label.clone() };
                let body = if show && !preview.is_empty() { preview } else { HIDDEN_BODY.to_string() };
                let r = NotifRef { account: id, kind: "thread".into(), ref_id: key, name: title.clone() };
                notify::post(id, &title, &body, sound_on && global_sound, "", &r);
            }
            app.refresh_unread();
        }
        // Tiếng trang tự phát bị làm im: nếu đang xem account đó thì kêu thay bằng beep macOS.
        "sound" => {
            let quieted = msg.get("quieted").and_then(|v| v.as_bool()).unwrap_or(false);
            let typing = msg.get("typing").and_then(|v| v.as_bool()).unwrap_or(false);
            let visible = msg.get("visibility").and_then(|v| v.as_str()) == Some("visible");
            if quieted && !typing && visible && sound_on && global_sound && app.p.active_account == Some(id) {
                #[cfg(target_os = "macos")]
                objc2_app_kit::NSBeep();
            }
        }
        // Ô mật khẩu có focus: nhớ để tắt Secure Input đúng lúc.
        "password-focus" => {
            app.pw_accounts.insert(id);
        }
        // Người dùng vào lại account (bấm sidebar): số chưa đọc là số có sẵn.
        "visible" => {}
        _ => {}
    }
}

/// Xử lý cú bấm thông báo: kích hoạt account rồi điều hướng trong trang.
pub fn handle_notif_click(app: &mut App, r: &NotifRef) {
    app.window.set_visible(true);
    app.window.set_minimized(false);
    app.window.set_focus();
    // Đang khoá: chỉ đưa cửa sổ lên, không mở/điều hướng tài khoản nào.
    if app.locked {
        return;
    }
    app.activate(r.account);
    let Some(wv) = app.webviews.get(&r.account) else { return };
    match r.kind.as_str() {
        "notif" => {
            let id_json = serde_json::to_string(&r.ref_id).unwrap_or_default();
            let _ = wv.evaluate_script(&format!("window.__rmchatShim && __rmchatShim.click({id_json})"));
            // Telegram: trang có thể không tự cuộn tới hội thoại — hẹn kiểm tra rồi
            // dùng phương án lùi (đặt #chatId và tải lại).
            if app.p.accounts.iter().find(|a| a.id == r.account).map(|a| a.service.as_str()) == Some("telegram") {
                app.pending_check = Some((std::time::Instant::now() + std::time::Duration::from_millis(900), r.account, r.ref_id.clone()));
            }
        }
        "thread" => {
            let id_json = serde_json::to_string(&r.ref_id).unwrap_or_default();
            let name_json = serde_json::to_string(&r.name).unwrap_or_default();
            let _ = wv.evaluate_script(&format!("window.__rmchatProbe && __rmchatProbe.openThread({id_json}, {name_json})"));
        }
        _ => {}
    }
}

/// Gọi từ main: chạy kiểm tra Telegram hẹn trước đó.
pub fn run_pending_check(app: &mut App) {
    let Some((at, account, ref_id)) = app.pending_check.clone() else { return };
    if std::time::Instant::now() < at {
        return;
    }
    app.pending_check = None;
    let Some(wv) = app.webviews.get(&account) else { return };
    let id_json = serde_json::to_string(&ref_id).unwrap_or_default();
    let _ = wv.evaluate_script(&format!(
        "(function(){{ try {{ if (window.__rmchatShim && !__rmchatShim.arrived({id_json})) __rmchatShim.reloadTo({id_json}); }} catch(e){{}} }})()"
    ));
}

impl App {
    /// Chạy JS trên sheet đang mở (các câu trả lời chỉ sheet mới cần).
    pub fn eval_sheet(&self, js: &str) {
        if let Some(wv) = self.overlay.as_ref() {
            let _ = wv.evaluate_script(js);
        }
    }

    /// Mở overlay sheet với kind cho trước (đóng cái cũ).
    pub fn open_overlay(&mut self, kind: &str) {
        self.open_overlay_arg(kind, None);
    }

    /// Khoá app: màn khoá phủ cửa sổ, mọi sheet khác bị chặn tới khi mở khoá.
    pub fn lock(&mut self) {
        self.locked = true;
        self.open_overlay("lock");
    }

    /// Như open_overlay, kèm một id truyền qua URL (sheet tài khoản).
    pub fn open_overlay_arg(&mut self, kind: &str, arg: Option<u32>) {
        // Đang khoá: phím tắt (Ctrl+,), menu khay hay rail không được mở sheet
        // nào đè lên màn khoá — trước đây Ctrl+, là vượt khoá.
        if self.locked && kind != "lock" {
            return;
        }
        if std::env::var("RMCHAT_DEBUG").is_ok() {
            eprintln!("[overlay] mở {kind}");
        }
        self.overlay = None;
        self.overlay_kind = kind.to_string();
        let proxy = self.proxy.clone();
        let collapsed = self.p.sidebar_collapsed;
        match webviews::build_modal(&self.window, &proxy, kind, arg, collapsed, &mut self.ui_ctx) {
            Ok(wv) => self.overlay = Some(wv),
            Err(e) => {
                // Không dựng được sheet thì thôi, không kéo sập cả app.
                eprintln!("[overlay] không dựng được {kind}: {e}");
                self.overlay_kind.clear();
                if kind == "lock" {
                    // Không có màn khoá thì giấu cửa sổ còn hơn để lộ nội dung.
                    self.window.set_visible(false);
                }
            }
        }
        if self.overlay.is_some() {
            // Sheet tự xin state bằng "modal-ready" khi đã load xong; đẩy sớm ở
            // đây sẽ rơi vào trang chưa tồn tại.
            // Audit tự bấm: RMCHAT_AUDIT_CLICK=1 → bấm nút chính của sheet này
            // (hẹn 2.5s cho trang load xong rồi mới chạy).
            if std::env::var("RMCHAT_AUDIT_CLICK").as_deref() == Ok("1") {
                let js: String = match kind {
                    "picker" => "setTimeout(() => { const t = document.querySelector('.tile'); window.ipc.postMessage(JSON.stringify({type:'debug-tiles', n: t ? 1 : 0})); if (t) { t.click(); setTimeout(() => { const a = document.getElementById('pa'); window.ipc.postMessage(JSON.stringify({type:'debug-tiles', n: a && !a.disabled ? 2 : -2})); if (a) a.click(); }, 400); } }, 500); true".to_string(),
                    "workspace" => "setTimeout(() => { const i = document.getElementById('ws-name'); if (i) { i.value = 'Audit'; const c = document.getElementById('ws-create'); if (c) c.click(); } }, 500); true".to_string(),
                    "settings" => "setTimeout(() => { const b = document.getElementById('g-clear-hist'); if (b) { b.click(); setTimeout(() => { const ok = document.querySelector('.rm-dialog button.danger'); if (ok) ok.click(); }, 400); } }, 500); true".to_string(),
                    "inbox" => "setTimeout(() => { const b = document.getElementById('inbox-clear'); if (b) b.click(); setTimeout(() => { const ok = document.querySelector('.rm-dialog button[data-r=\'1\']'); if (ok) ok.click(); }, 300); }, 500); true".to_string(),
                    "account" => "setTimeout(() => { const b = document.getElementById('ac-reload'); if (b) b.click(); }, 500); true".to_string(),
                    // Đi hết onboarding, bỏ chọn Zalo để không thêm tài khoản.
                    "welcome" => "setTimeout(() => { const c = id => document.getElementById(id); c('w-next').click(); setTimeout(() => { const z = document.querySelector('.tile[data-id=zalo]'); if (z) z.click(); c('w-next').click(); setTimeout(() => c('w-done').click(), 600); }, 600); }, 500); true".to_string(),
                    _ => "true".to_string(),
                };
                let proxy2 = self.proxy.clone();
                let kind2 = kind.to_string();
                std::thread::spawn(move || {
                    std::thread::sleep(std::time::Duration::from_millis(2500));
                    let _ = proxy2.send_event(Ev::Audit(format!("OVERLAY:{kind2}\u{1}{js}")));
                });
            }
        }
    }

    pub fn close_overlay(&mut self) {
        if self.locked {
            return;
        }
        self.overlay = None;
        self.overlay_kind.clear();
        // Trả focus bàn phím cho trang đang mở: không thì sau khi đóng sheet /
        // mở khoá, gõ phím và phím tắt rơi vào khoảng không.
        if let Some(wv) = self.p.active_account.and_then(|id| self.webviews.get(&id)) {
            let _ = wv.focus();
        } else {
            let _ = self.ui.focus();
        }
        // Vẫn 0 tài khoản (vd. vừa xoá tài khoản cuối, đóng picker) → empty
        // state phải quay lại, không để vùng nội dung trống trơn.
        self.refresh_unread();
    }

    /// Dựng webview cho tài khoản (đang ngủ) — mọi chỗ dựng lại đều qua đây
    /// để áp zoom hiện tại và giữ sheet/màn khoá nằm trên.
    fn build_account_webview(&mut self, id: u32, visible: bool) -> bool {
        let Some(a) = self.p.accounts.iter().find(|a| a.id == id).cloned() else { return false };
        let bounds = webviews::account_rect(&self.window, self.p.sidebar_collapsed);
        let mut ctx = webviews::make_store_ctx(&a);
        match webviews::build_account(&self.window, &self.proxy, &a, bounds, visible, &mut ctx) {
            Ok(wv) => {
                let _ = wv.zoom(self.zoom);
                self.webviews.insert(id, wv);
                if let Some(o) = self.overlay.as_ref() {
                    webviews::raise(o);
                }
                true
            }
            Err(e) => {
                eprintln!("[webview] dựng account {id}: {e}");
                false
            }
        }
    }

    /// Overlay phủ cửa sổ — đổi kích thước theo cửa sổ.
    pub fn relayout_overlay(&mut self) {
        let Some(wv) = self.overlay.as_ref() else { return };
        // Cùng khung lúc dựng: empty state chừa sidebar, sheet khác phủ cả cửa sổ.
        let _ = wv.set_bounds(webviews::modal_rect(&self.window, &self.overlay_kind, self.p.sidebar_collapsed));
    }

    pub fn refresh_unread(&mut self) {
        let state = crate::state::ui_state(&self.p, &self.unread_total_map(), &self.states_map(), &self.previews);
        if let Ok(js) = serde_json::to_string(&state) {
            let _ = self.ui.evaluate_script(&format!("window.rmUpdate && window.rmUpdate({js})"));
            if let Some(wv) = self.overlay.as_ref() {
                let _ = wv.evaluate_script(&format!("window.rmUpdate && window.rmUpdate({js})"));
            }
        }
        crate::tray::set_count(if self.p.settings.menubar_count {
            self.unread.values().map(|u| u.total()).sum()
        } else {
            0
        });
        // Empty state: overlay tự duy trì khi chưa có tài khoản nào.
        if self.p.accounts.is_empty() && self.overlay_kind.is_empty() {
            self.open_overlay("empty");
        } else if !self.p.accounts.is_empty() && self.overlay_kind == "empty" {
            self.close_overlay();
        }
    }

    pub fn refresh(&mut self) {
        self.refresh_unread();
    }

    fn unread_total_map(&self) -> HashMap<u32, u32> {
        self.unread.iter().map(|(k, v)| (*k, v.total())).collect()
    }

    fn states_map(&self) -> HashMap<u32, AccState> {
        self.p
            .accounts
            .iter()
            .map(|a| {
                (
                    a.id,
                    if self.webviews.contains_key(&a.id) {
                        AccState::Awake
                    } else {
                        AccState::Asleep
                    },
                )
            })
            .collect()
    }

    pub fn activate(&mut self, id: u32) {
        if self.locked {
            return;
        }
        let Some(ws) = self.p.accounts.iter().find(|a| a.id == id).map(|a| a.workspace) else { return };
        // Tài khoản ở workspace khác (mở từ hộp thư / thông báo): chuyển hẳn
        // sang workspace đó, không để sidebar một nơi nội dung một nẻo.
        if ws != self.p.current_workspace {
            self.p.current_workspace = ws;
            self.drop_other_workspaces();
        }
        let proxy = self.proxy.clone();
        let zoom = self.zoom;
        let collapsed = self.p.sidebar_collapsed;
        let had = self.webviews.contains_key(&id);
        let focus = self.overlay.is_none();
        webviews::activate(&self.window, &proxy, &mut self.p, &mut self.webviews, id, zoom, collapsed, focus);
        if !had {
            if let Some(o) = self.overlay.as_ref() {
                webviews::raise(o);
            }
        }
        self.enforce_awake_limit();
        if let Some(u) = self.unread.get_mut(&id) {
            u.notif = 0;
        }
        let _ = self.db.tx.send(DbCmd::MarkRead { account: id });
        if let Some(a) = self.p.accounts.iter().find(|a| a.id == id) {
            if let Some(wv) = self.webviews.get(&id) {
                let v = a.settings.read_names;
                let _ = wv.evaluate_script(&format!("window.__rmchatProbe && __rmchatProbe.setReadNames({v})"));
            }
        }
        self.save();
        self.refresh();
    }

    pub fn add_account(&mut self, service: String, url: String) {
        let svc = crate::catalog::service_by_id(&service);
        let label = svc.map(|s| s.name.to_string()).unwrap_or_else(|| "Trang web".into());
        let url = if service == "custom" { url.trim().to_string() } else { svc.map(|s| s.url.to_string()).unwrap_or(url) };
        // Trang web tuỳ chỉnh phải có địa chỉ http(s): không thì là một tài
        // khoản không bao giờ tải được gì.
        if !(url.starts_with("http://") || url.starts_with("https://")) {
            return;
        }
        let mut settings = AccountSettings::default();
        settings.hide_feed_ads = self.p.settings.hide_feed_ads_default;
        let id = self.p.next_account_id;
        self.p.next_account_id += 1;
        let acc = Account {
            id,
            service,
            url,
            label,
            workspace: self.p.current_workspace,
            store: crate::state::new_store_id(),
            settings,
            color: None,
            proxy: None,
            state: AccState::Awake,
            unread: 0,
            seen_unread: 0,
            last_used_ms: webviews::now_ms(),
        };
        self.p.accounts.push(acc);
        self.activate(id);
    }

    pub fn remove_account(&mut self, id: u32) {
        // Xoá cả dữ liệu trang (data store) của account này.
        if let Some(acc) = self.p.accounts.iter().find(|a| a.id == id).cloned() {
            if let Some(wv) = self.webviews.get(&id) {
                webviews::clear_store_live(wv);
            }
            self.webviews.remove(&id);
            webviews::clear_store_files(&acc, true);
        }
        self.unread.remove(&id);
        self.previews.remove(&id);
        self.p.accounts.retain(|a| a.id != id);
        if self.p.active_account == Some(id) {
            self.p.active_account = self.p.accounts.iter().find(|a| a.workspace == self.p.current_workspace).map(|a| a.id);
            if let Some(nid) = self.p.active_account {
                self.activate(nid);
            }
        }
        let _ = self.db.tx.send(DbCmd::ClearAccount { account: id });
        self.save();
        self.refresh();
    }

    pub fn clear_site_data(&mut self, id: u32) {
        let Some(acc) = self.p.accounts.iter().find(|a| a.id == id).cloned() else { return };
        let was_awake = self.webviews.contains_key(&id);
        let active = self.p.active_account == Some(id);
        // Xoá qua API cần webview sống: tài khoản đang ngủ thì dựng tạm (ẩn).
        if !was_awake {
            self.build_account_webview(id, false);
        }
        if let Some(wv) = self.webviews.get(&id) {
            webviews::clear_store_live(wv);
        }
        self.webviews.remove(&id);
        webviews::clear_store_files(&acc, false);
        self.unread.remove(&id);
        self.previews.remove(&id);
        // Dựng lại như trước: đang mở thì hiện, đang thức thì chạy ẩn.
        if was_awake || active {
            self.build_account_webview(id, active);
        }
        self.refresh();
    }

    #[allow(clippy::too_many_arguments)]
    pub fn update_account(
        &mut self,
        id: u32,
        label: Option<String>,
        url: Option<String>,
        color: Option<Option<String>>,
        proxy: Option<Option<String>>,
        settings: Option<Value>,
    ) {
        let Some(acc) = self.p.accounts.iter_mut().find(|a| a.id == id) else { return };
        if let Some(l) = label {
            let l = l.trim();
            if !l.is_empty() {
                acc.label = l.to_string();
            }
        }
        let mut need_reload = false;
        if let Some(u) = url {
            if acc.service == "custom" && u != acc.url && u.starts_with("http") {
                acc.url = u;
                need_reload = true;
            }
        }
        if let Some(c) = color {
            acc.color = c;
        }
        if let Some(px) = proxy {
            let normalized = px.filter(|s| !s.trim().is_empty());
            if normalized != acc.proxy {
                acc.proxy = normalized;
                // Proxy đổi cần dựng lại webview.
                need_reload = true;
            }
        }
        if let Some(s) = settings {
            if let Ok(new) = serde_json::from_value::<AccountSettings>(s) {
                need_reload |= new.custom_css != acc.settings.custom_css || new.invert != acc.settings.invert;
                acc.settings = new;
            }
        }
        let read_names = acc.settings.read_names;
        if need_reload {
            // Dựng lại webview để áp proxy/CSS/URL mới.
            self.sleep_and_rebuild(id);
        } else if let Some(wv) = self.webviews.get(&id) {
            let _ = wv.evaluate_script(&format!("window.__rmchatProbe && __rmchatProbe.setReadNames({read_names})"));
        }
        self.save();
        self.refresh();
    }

    /// Dựng lại webview của account (áp proxy/màu/CSS mới).
    fn sleep_and_rebuild(&mut self, id: u32) {
        let was_active = self.p.active_account == Some(id);
        // Chỉ dựng lại tài khoản đang thức: trước đây tài khoản không mở bị
        // cho ngủ luôn (mất thông báo) khi sửa CSS/proxy của nó.
        if self.webviews.remove(&id).is_some() || was_active {
            self.build_account_webview(id, was_active);
        }
    }

    pub fn sleep(&mut self, id: u32) {
        self.webviews.remove(&id);
        if self.p.active_account == Some(id) {
            self.p.active_account = None;
            // Không để trống vùng nội dung: chuyển sang tài khoản còn thức gần
            // nhất của workspace hiện tại.
            let ws = self.p.current_workspace;
            let next = self
                .p
                .accounts
                .iter()
                .filter(|a| a.id != id && a.workspace == ws && self.webviews.contains_key(&a.id))
                .max_by_key(|a| a.last_used_ms)
                .map(|a| a.id)
                .or_else(|| self.p.accounts.iter().find(|a| a.id != id && a.workspace == ws).map(|a| a.id));
            if let Some(n) = next {
                self.activate(n);
                return;
            }
        }
        self.save();
        self.refresh();
    }

    pub fn workspace_new(&mut self, name: &str) {
        let id = self.p.next_ws_id;
        self.p.next_ws_id += 1;
        self.p.workspaces.push(crate::state::Workspace { id, name: name.to_string() });
        self.save();
        self.refresh();
    }

    /// Xoá workspace; tài khoản trong đó dọn sang workspace còn lại đầu tiên
    /// (không xoá tài khoản theo). Workspace cuối cùng thì không xoá.
    pub fn workspace_delete(&mut self, id: u32) {
        if self.p.workspaces.len() <= 1 || !self.p.workspaces.iter().any(|w| w.id == id) {
            return;
        }
        let fallback = match self.p.workspaces.iter().find(|w| w.id != id) {
            Some(w) => w.id,
            None => return,
        };
        for a in self.p.accounts.iter_mut().filter(|a| a.workspace == id) {
            a.workspace = fallback;
        }
        self.p.workspaces.retain(|w| w.id != id);
        if self.p.current_workspace == id {
            self.workspace_switch(fallback);
        }
        self.save();
        self.refresh();
    }

    pub fn workspace_switch(&mut self, id: u32) {
        if !self.p.workspaces.iter().any(|w| w.id == id) {
            return;
        }
        self.p.current_workspace = id;
        self.drop_other_workspaces();
        let first = self.p.accounts.iter().find(|a| a.workspace == id).map(|a| a.id);
        self.p.active_account = first;
        if let Some(f) = first {
            self.activate(f);
        }
        self.save();
        self.refresh();
    }

    /// Cho ngủ webview của các workspace khác — trừ tài khoản "Luôn thức"
    /// (chạy ẩn để vẫn nhận tin; trước đây cũng bị tắt theo).
    fn drop_other_workspaces(&mut self) {
        let ws = self.p.current_workspace;
        let keep: Vec<u32> = self
            .p
            .accounts
            .iter()
            .filter(|a| a.workspace == ws || a.settings.always_awake)
            .map(|a| a.id)
            .collect();
        self.webviews.retain(|k, _| keep.contains(k));
        for wv in self.webviews.values() {
            let _ = wv.set_visible(false);
        }
    }

    /// Vượt awake_limit thì cho account lâu dùng nhất ngủ (trừ active + always_awake).
    pub fn enforce_awake_limit(&mut self) {
        if self.p.settings.awake_limit == 0 {
            return; // không giới hạn
        }
        let limit = self.p.settings.awake_limit as usize;
        loop {
            if self.webviews.len() <= limit {
                break;
            }
            let active = self.p.active_account;
            let lru = self
                .p
                .accounts
                .iter()
                .filter(|a| self.webviews.contains_key(&a.id) && Some(a.id) != active && !a.settings.always_awake)
                .min_by_key(|a| a.last_used_ms)
                .map(|a| a.id);
            match lru {
                Some(id) => {
                    self.webviews.remove(&id);
                }
                None => break,
            }
        }
    }

    /// Ghi nhớ vị trí/kích thước cửa sổ để lần mở sau khôi phục đúng chỗ.
    pub fn remember_frame(&mut self) {
        let Ok(pos) = self.window.outer_position() else { return };
        let scale = self.window.scale_factor();
        let pos = pos.to_logical::<f64>(scale);
        let size = self.window.inner_size().to_logical::<f64>(scale);
        if size.width < 1.0 || size.height < 1.0 {
            return;
        }
        self.p.window_frame = Some((pos.x, pos.y, size.width, size.height));
    }

    pub fn save(&mut self) {
        crate::state::save(&self.p);
    }
}

/// Dock badge qua tao (macOS); Windows/Linux không có dock badge nên ghi số
/// chưa đọc vào tiêu đề cửa sổ (thấy trên taskbar).
pub fn update_dock(app: &App, target: &EventLoopWindowTarget<Ev>) {
    let total: u32 = app.unread.values().map(|u| u.total()).sum();
    #[cfg(target_os = "macos")]
    {
        if !app.p.settings.dock_badge {
            target.set_badge_label(None);
            return;
        }
        if total == 0 {
            target.set_badge_label(None);
        } else {
            target.set_badge_label(Some(total.to_string()));
        }
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = target;
        let shown = if app.p.settings.dock_badge { total } else { 0 };
        app.window.set_title(if shown > 0 { format!("({shown}) RMChat") } else { "RMChat".to_string() }.as_str());
        // Chỉ gọi khi số đổi: Linux đi qua D-Bus, Windows dựng lại icon.
        if crate::BADGE_SHOWN.swap(shown, std::sync::atomic::Ordering::Relaxed) != shown {
            platform::set_badge(&app.window, shown);
        }
    }
}

/// Menu action tag → hành động.
pub fn handle_menu(app: &mut App, tag: u32) {
    // Đang khoá: chỉ cho ẩn cửa sổ, khoá lại và relayout — mọi phím tắt
    // khác (tải lại, zoom, chuyển tài khoản, thu sidebar...) bị chặn.
    if app.locked && !matches!(tag, 3 | 30 | 499) {
        return;
    }
    match tag {
        // 499: relayout muộn sau khi cửa sổ expose (Linux/GTK).
        499 => {
            webviews::relayout(&app.window, &app.ui, &app.webviews, app.p.sidebar_collapsed);
            platform::resize_vibrancy(&app.window, app.p.sidebar_collapsed);
            app.relayout_overlay();
        }
        1 => {
            if let Some(id) = app.p.active_account {
                if let Some(wv) = app.webviews.get(&id) {
                    let _ = wv.reload();
                }
            }
        }
        2 => {
            app.open_overlay("settings");
        }
        3 => {
            // Không có icon khay thì ẩn = mất cửa sổ: thu nhỏ thay vào đó.
            if crate::tray::available() || cfg!(target_os = "macos") {
                app.window.set_visible(false);
            } else {
                app.window.set_minimized(true);
            }
            platform::disable_secure_input();
        }
        // ⌘\ — thu gọn/mở rộng sidebar.
        4 => {
            let collapsed = !app.p.sidebar_collapsed;
            app.p.sidebar_collapsed = collapsed;
            app.save();
            webviews::relayout(&app.window, &app.ui, &app.webviews, collapsed);
            platform::resize_vibrancy(&app.window, collapsed);
            app.relayout_overlay();
            app.refresh();
        }
        20 => {
            app.zoom = (app.zoom + 0.1).min(3.0);
            for wv in app.webviews.values() {
                let _ = wv.zoom(app.zoom);
            }
        }
        21 => {
            app.zoom = (app.zoom - 0.1).max(0.3);
            for wv in app.webviews.values() {
                let _ = wv.zoom(app.zoom);
            }
        }
        22 => {
            app.zoom = 1.0;
            for wv in app.webviews.values() {
                let _ = wv.zoom(1.0);
            }
        }
        24 => {
            app.p.settings.focus = !app.p.settings.focus;
            app.save();
            app.refresh();
        }
        25 => {
            app.open_overlay("inbox");
        }
        30 => {
            if app.locked {
                // đã khoá
            } else if app.p.settings.lock_enabled {
                app.lock();
            } else {
                app.open_overlay("settings");
            }
        }
        n if (11..=19).contains(&n) => {
            // Tài khoản thứ n đúng như thứ tự sidebar: nhóm đang thức trước,
            // nhóm đang ngủ sau.
            let nth = (n - 11) as usize;
            let ws = app.p.current_workspace;
            let awake = |id: u32| app.webviews.contains_key(&id);
            let mut accs: Vec<u32> = app.p.accounts.iter().filter(|a| a.workspace == ws).map(|a| a.id).collect();
            accs.sort_by_key(|&id| !awake(id));
            if let Some(&id) = accs.get(nth) {
                app.activate(id);
            }
        }
        _ => {}
    }
}
