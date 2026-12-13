// Trạng thái ứng dụng: account, workspace, cài đặt. Toàn bộ truy cập trên main thread.

use crate::catalog;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::PathBuf;

#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize, Default)]
pub enum AccState {
    #[default]
    /// Webview đang chạy (hiện hoặc nền).
    Awake,
    /// Không có webview; dữ liệu đăng nhập còn trên đĩa.
    Asleep,
}

fn d_true() -> bool {
    true
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AccountSettings {
    #[serde(default = "d_true")]
    pub notifications: bool,
    #[serde(default = "d_true")]
    pub sound: bool,
    /// Đọc tên người gửi và dòng xem trước trong trang. Bật sẵn: tắt thì hộp thư báo
    /// chỉ còn "Messenger / Bạn có tin nhắn mới". Dữ liệu không rời máy.
    #[serde(default = "d_true")]
    pub read_names: bool,
    /// Không bao giờ cho ngủ.
    #[serde(default)]
    pub always_awake: bool,
    #[serde(default)]
    pub invert: bool,
    /// Ẩn quảng cáo/vùng quảng bá trong feed của trang (recipe CSS theo dịch vụ).
    #[serde(default = "d_true")]
    pub hide_feed_ads: bool,
    #[serde(default)]
    pub custom_css: String,
}

// `#[serde(default = "d_true")]` chỉ áp khi field vắng mặt lúc đọc JSON, nó
// không đổi `Default::default()`. Dẫn xuất Default sẽ cho false hết, mà
// add_account (ipc.rs) dựng settings bằng Default — tài khoản mới thêm sẽ im
// lặng hoàn toàn, không có thông báo nào. Phải viết tay cho khớp serde.
impl Default for AccountSettings {
    fn default() -> Self {
        Self {
            notifications: true,
            sound: true,
            read_names: true,
            always_awake: false,
            invert: false,
            hide_feed_ads: true,
            custom_css: String::new(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Account {
    pub id: u32,
    pub service: String,
    pub url: String,
    pub label: String,
    pub workspace: u32,
    /// UUID 16 byte làm định danh WKWebsiteDataStore (session đăng nhập).
    pub store: [u8; 16],
    #[serde(default)]
    pub settings: AccountSettings,
    /// Màu riêng (CSS hex). Không đặt thì lấy màu catalog.
    #[serde(default)]
    pub color: Option<String>,
    /// Proxy riêng của account (http://host:port hoặc socks5://host:port).
    #[serde(default)]
    pub proxy: Option<String>,
    #[serde(skip)]
    pub state: AccState,
    /// Số unread đang hiện.
    #[serde(skip)]
    pub unread: u32,
    /// Số unread đã thấy gần nhất.
    #[serde(skip)]
    pub seen_unread: u32,
    /// Lần gần nhất account được dùng (cho LRU ngủ).
    #[serde(skip)]
    pub last_used_ms: u128,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Workspace {
    pub id: u32,
    pub name: String,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct QuietHours {
    #[serde(default)]
    pub enabled: bool,
    pub from_h: u32,
    pub from_m: u32,
    pub to_h: u32,
    pub to_m: u32,
    /// Bật thủ công, bỏ qua khung giờ.
    #[serde(default)]
    pub manual: bool,
}

impl Default for QuietHours {
    fn default() -> Self {
        QuietHours { enabled: false, from_h: 22, from_m: 0, to_h: 7, to_m: 0, manual: false }
    }
}

impl QuietHours {
    /// Đang trong giờ lặng? (manual hoặc khung giờ qua đêm)
    pub fn active(&self, _now: std::time::SystemTime) -> bool {
        if self.manual {
            return true;
        }
        if !self.enabled {
            return false;
        }
        // Giờ địa phương của máy (trước đây cứng UTC+7: sai với người ở múi khác).
        let mins_local = local_minutes_of_day();
        let from = self.from_h * 60 + self.from_m;
        let to = self.to_h * 60 + self.to_m;
        if from <= to {
            mins_local >= from && mins_local < to
        } else {
            // khung giờ qua đêm (vd 22:00–7:00)
            mins_local >= from || mins_local < to
        }
    }
}

/// Số phút từ 0h theo giờ địa phương của máy.
pub fn local_minutes_of_day() -> u32 {
    #[cfg(unix)]
    {
        let t = std::time::SystemTime::now()
            .duration_since(std::time::UNIX_EPOCH)
            .map(|d| d.as_secs() as libc::time_t)
            .unwrap_or(0);
        let mut tm: libc::tm = unsafe { std::mem::zeroed() };
        // SAFETY: localtime_r chỉ ghi vào tm do ta cấp, thread-safe.
        if unsafe { libc::localtime_r(&t, &mut tm) }.is_null() {
            return ((t / 60) % 1440) as u32;
        }
        (tm.tm_hour * 60 + tm.tm_min) as u32
    }
    #[cfg(windows)]
    {
        // SAFETY: GetLocalTime chỉ trả về SYSTEMTIME theo giá trị.
        let st = unsafe { windows::Win32::System::SystemInformation::GetLocalTime() };
        st.wHour as u32 * 60 + st.wMinute as u32
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct GlobalSettings {
    /// Số account tối đa giữ webview thức; 0 = không giới hạn.
    pub awake_limit: u32,
    pub dock_badge: bool,
    pub sound: bool,
    /// Chế độ tập trung: không hiện banner, chỉ ghi hộp thư báo.
    #[serde(default)]
    pub focus: bool,
    /// Đếm trên biểu tượng menu bar.
    #[serde(default = "d_true")]
    pub menubar_count: bool,
    /// Hiện nội dung tin trong thông báo.
    #[serde(default = "d_true")]
    pub shows_content: bool,
    /// Chặn máy chủ quảng cáo & theo dõi (content rule list).
    #[serde(default = "d_true")]
    pub block_trackers: bool,
    /// Ẩn quảng cáo feed theo mặc định cho tài khoản mới.
    #[serde(default = "d_true")]
    pub hide_feed_ads_default: bool,
    /// Giờ lặng.
    #[serde(default)]
    pub quiet: QuietHours,
    /// Cho phép khoá bằng mật khẩu.
    #[serde(default)]
    pub lock_enabled: bool,
    /// Mật khẩu khoá (file cục bộ, máy của người dùng).
    #[serde(default)]
    pub lock_password: Option<String>,
    /// Hộp thư giữ bao nhiêu ngày.
    #[serde(default = "d30")]
    pub inbox_keep_days: i64,
    /// "system" | "light" | "dark"
    #[serde(default = "d_system")]
    pub appearance: String,
    /// Hỏi trước khi thoát.
    #[serde(default)]
    pub asks_before_quit: bool,
    /// Hỏi nơi lưu khi tải file.
    #[serde(default)]
    pub asks_download_location: bool,
}

fn d_system() -> String {
    "system".into()
}

fn d30() -> i64 {
    30
}

impl Default for GlobalSettings {
    fn default() -> Self {
        GlobalSettings {
            awake_limit: 0,
            dock_badge: true,
            sound: true,
            focus: false,
            menubar_count: true,
            shows_content: true,
            block_trackers: true,
            hide_feed_ads_default: true,
            quiet: Default::default(),
            lock_enabled: false,
            lock_password: None,
            inbox_keep_days: 30,
            appearance: "system".into(),
            asks_before_quit: false,
            asks_download_location: false,
        }
    }
}

#[derive(Debug, Default, Serialize, Deserialize)]
pub struct Persisted {
    pub settings: GlobalSettings,
    pub workspaces: Vec<Workspace>,
    pub accounts: Vec<Account>,
    pub current_workspace: u32,
    #[serde(default)]
    pub next_account_id: u32,
    #[serde(default)]
    pub next_ws_id: u32,
    pub active_account: Option<u32>,
    /// Phiên bản mà người dùng đã xem "Có gì mới".
    #[serde(default)]
    pub seen_version: Option<String>,
    /// Sidebar đang thu gọn (rail 74px)?
    #[serde(default = "d_true")]
    pub sidebar_collapsed: bool,
    /// Đã qua màn chào mừng?
    #[serde(default)]
    pub welcome_done: bool,
    /// Khung cửa sổ đã lưu (x, y, w, h) theo điểm logic.
    #[serde(default)]
    pub window_frame: Option<(f64, f64, f64, f64)>,
}

impl Persisted {
    pub fn default_state() -> Persisted {
        Persisted {
            settings: GlobalSettings::default(),
            workspaces: vec![Workspace { id: 1, name: "Cá nhân".into() }],
            accounts: Vec::new(),
            current_workspace: 1,
            next_account_id: 1,
            next_ws_id: 2,
            active_account: None,
            seen_version: None,
            sidebar_collapsed: true,
            welcome_done: false,
            window_frame: None,
        }
    }
}

pub fn data_dir() -> PathBuf {
    let dir = directories::ProjectDirs::from("", "", "rmchat")
        .expect("không tạo được thư mục dữ liệu");
    std::fs::create_dir_all(dir.data_dir()).ok();
    dir.data_dir().to_path_buf()
}

/// Thư mục phiên trình duyệt (cookie, cache, IndexedDB) của mọi webview.
/// Windows đặt ở %LOCALAPPDATA%: data_dir() là %APPDATA% (Roaming), mà cache
/// WebView2 vài trăm MB nằm trong Roaming thì máy domain đồng bộ nó mỗi lần
/// đăng nhập/đăng xuất Windows. macOS/Linux: như cũ, trong data_dir().
pub fn webstores_dir() -> PathBuf {
    #[cfg(target_os = "windows")]
    {
        let dir = directories::ProjectDirs::from("", "", "rmchat")
            .expect("không tạo được thư mục dữ liệu");
        let p = dir.data_local_dir().join("webstores");
        std::fs::create_dir_all(&p).ok();
        p
    }
    #[cfg(not(target_os = "windows"))]
    {
        data_dir().join("webstores")
    }
}

pub fn config_path() -> PathBuf {
    data_dir().join("state.json")
}

pub fn load() -> Persisted {
    let path = config_path();
    let mut p = match std::fs::read_to_string(&path) {
        Ok(s) => match serde_json::from_str::<Persisted>(&s) {
            Ok(p) => p,
            Err(e) => {
                // File hỏng/không đọc được: giữ lại bản gốc trước khi lần save()
                // đầu tiên ghi đè (trước đây mất sạch tài khoản không dấu vết).
                eprintln!("[state] state.json lỗi ({e}); lưu bản gốc thành state.json.bad");
                let _ = std::fs::copy(&path, path.with_extension("json.bad"));
                Persisted::default_state()
            }
        },
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => Persisted::default_state(),
        Err(e) => {
            eprintln!("[state] không đọc được state.json ({e}); lưu bản sao thành state.json.bad");
            let _ = std::fs::copy(&path, path.with_extension("json.bad"));
            Persisted::default_state()
        }
    };
    p.repair();
    p
}

impl Persisted {
    /// Sửa state cũ/không nhất quán: id kế tiếp phải lớn hơn mọi id đang có
    /// (state cũ thiếu trường → 0 → trùng id), workspace hiện tại phải tồn
    /// tại, tài khoản đang mở phải còn.
    fn repair(&mut self) {
        if self.workspaces.is_empty() {
            self.workspaces.push(Workspace { id: 1, name: "Cá nhân".into() });
        }
        let max_acc = self.accounts.iter().map(|a| a.id).max().unwrap_or(0);
        self.next_account_id = self.next_account_id.max(max_acc + 1);
        let max_ws = self.workspaces.iter().map(|w| w.id).max().unwrap_or(0);
        self.next_ws_id = self.next_ws_id.max(max_ws + 1);
        if !self.workspaces.iter().any(|w| w.id == self.current_workspace) {
            self.current_workspace = self.workspaces[0].id;
        }
        let ws: Vec<u32> = self.workspaces.iter().map(|w| w.id).collect();
        let fallback = self.workspaces[0].id;
        for a in &mut self.accounts {
            if !ws.contains(&a.workspace) {
                a.workspace = fallback;
            }
        }
        if let Some(id) = self.active_account {
            if !self.accounts.iter().any(|a| a.id == id) {
                self.active_account = None;
            }
        }
    }
}

pub fn save(p: &Persisted) {
    use std::io::Write;
    if let Ok(s) = serde_json::to_string_pretty(p) {
        let tmp = config_path().with_extension("json.tmp");
        // Ghi file tạm + fsync rồi mới đổi tên: mất điện giữa chừng không để
        // lại state.json rỗng/dở.
        let ok = std::fs::File::create(&tmp)
            .and_then(|mut f| {
                f.write_all(s.as_bytes())?;
                f.sync_all()
            })
            .is_ok();
        if ok {
            let _ = std::fs::rename(&tmp, config_path());
        }
    }
}

/// Sinh UUID v4 (đủ tốt cho định danh data store).
pub fn new_store_id() -> [u8; 16] {
    let mut b = [0u8; 16];
    getrandom_fill(&mut b);
    b[6] = (b[6] & 0x0f) | 0x40;
    b[8] = (b[8] & 0x3f) | 0x80;
    b
}

/// Byte ngẫu nhiên không cần thêm crate: RandomState lấy khoá SipHash từ
/// nguồn ngẫu nhiên của hệ điều hành (getrandom / BCryptGenRandom) mỗi lần
/// tạo. Trước đây đọc /dev/urandom — không tồn tại trên Windows nên thêm tài
/// khoản là panic.
fn getrandom_fill(buf: &mut [u8]) {
    use std::hash::{BuildHasher, Hasher};
    for (i, chunk) in buf.chunks_mut(8).enumerate() {
        let mut h = std::collections::hash_map::RandomState::new().build_hasher();
        h.write_usize(i);
        h.write_u128(
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .map(|d| d.as_nanos())
                .unwrap_or(0),
        );
        let v = h.finish().to_le_bytes();
        chunk.copy_from_slice(&v[..chunk.len()]);
    }
}

/// Trạng thái gửi sang UI.
/// Băm mật khẩu khoá để lưu ("sha256:<hex>"). state.json không giữ mật khẩu thật.
pub fn hash_password(pw: &str) -> String {
    use sha2::{Digest, Sha256};
    let d = Sha256::digest(format!("rmchat-lock:{pw}").as_bytes());
    format!("sha256:{}", d.iter().map(|b| format!("{b:02x}")).collect::<String>())
}

/// So mật khẩu nhập với giá trị đã lưu (dạng băm; bản cũ lưu chữ thường).
pub fn password_matches(stored: &str, pw: &str) -> bool {
    if stored.starts_with("sha256:") {
        stored == hash_password(pw)
    } else {
        stored == pw
    }
}

pub fn ui_state(
    p: &Persisted,
    unread: &HashMap<u32, u32>,
    states: &HashMap<u32, AccState>,
    preview: &HashMap<u32, String>,
) -> serde_json::Value {
    // Mật khẩu khoá không bao giờ sang webview: chỉ báo "đã đặt" hay chưa.
    let mut settings = serde_json::to_value(&p.settings).unwrap_or_default();
    if let Some(obj) = settings.as_object_mut() {
        let set = p.settings.lock_password.is_some();
        obj.insert("lock_password".into(), if set { "set".into() } else { serde_json::Value::Null });
    }
    serde_json::json!({
        "inboxUnread": unread.values().sum::<u32>(),
        "workspaces": p.workspaces,
        "currentWorkspace": p.current_workspace,
        "activeAccount": p.active_account,
        "settings": settings,
        "version": crate::assets::APP_VERSION,
        "seenVersion": p.seen_version,
        "collapsed": p.sidebar_collapsed,
        "appearance": p.settings.appearance,
        "welcomeDone": p.welcome_done,
        "services": catalog::SERVICES.iter().map(|s| serde_json::json!({
            "id": s.id, "name": s.name,
        })).collect::<Vec<_>>(),
        "accounts": p.accounts.iter().map(|a| serde_json::json!({
            "id": a.id,
            "service": a.service,
            "label": a.label,
            "workspace": a.workspace,
            "unread": unread.get(&a.id).copied().unwrap_or(0),
            "color": a.color,
            "preview": preview.get(&a.id).cloned().unwrap_or_default(),
            "state": match states.get(&a.id).copied().unwrap_or(AccState::Awake) {
                AccState::Awake => "awake",
                AccState::Asleep => "asleep",
            },
            "settings": a.settings,
        })).collect::<Vec<_>>(),
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    // Tài khoản mới phải có thông báo bật: đây từng là lỗi im lặng vì
    // #[serde(default = "d_true")] không chạm tới Default::default().
    #[test]
    fn new_account_defaults_are_loud() {
        let d = AccountSettings::default();
        assert!(d.notifications, "tài khoản mới phải bật thông báo");
        assert!(d.sound, "tài khoản mới phải bật âm thanh");
        assert!(d.hide_feed_ads, "tài khoản mới phải ẩn quảng cáo feed");
        // Mặc định phải trùng với lúc serde đọc một object rỗng, nếu không thì
        // account thêm mới và account đọc từ state.json cũ sẽ khác nhau.
        let from_json: AccountSettings = serde_json::from_str("{}").unwrap();
        assert_eq!(from_json.notifications, d.notifications);
        assert_eq!(from_json.sound, d.sound);
        assert_eq!(from_json.read_names, d.read_names);
        assert_eq!(from_json.always_awake, d.always_awake);
        assert_eq!(from_json.invert, d.invert);
        assert_eq!(from_json.hide_feed_ads, d.hide_feed_ads);
    }

    #[test]
    fn state_roundtrip() {
        let mut p = Persisted::default_state();
        p.accounts.push(Account {
            id: 1,
            service: "zalo".into(),
            url: "https://chat.zalo.me/".into(),
            label: "Zalo".into(),
            workspace: 1,
            store: new_store_id(),
            settings: AccountSettings { read_names: true, ..Default::default() },
            color: Some("#0068ff".into()),
            proxy: None,
            state: AccState::Awake,
            unread: 0,
            seen_unread: 0,
            last_used_ms: 0,
        });
        let json = serde_json::to_string(&p).unwrap();
        let back: Persisted = serde_json::from_str(&json).unwrap();
        assert_eq!(back.accounts.len(), 1);
        assert_eq!(back.accounts[0].settings.read_names, true);
        assert_eq!(back.accounts[0].label, "Zalo");
        assert_eq!(back.workspaces[0].name, "Cá nhân");
    }

    #[test]
    fn old_state_loads_with_defaults() {
        // state.json đời đầu không có next_account_id → mặc định 0 vẫn dùng được.
        let p: Persisted = serde_json::from_str(
            r#"{"settings":{"awake_limit":3,"dock_badge":true,"sound":true},"workspaces":[{"id":1,"name":"A"}],"accounts":[],"current_workspace":1,"active_account":null}"#,
        )
        .unwrap();
        assert_eq!(p.next_account_id, 0);
        assert_eq!(p.workspaces.len(), 1);
    }

    #[test]
    fn store_id_là_uuid_v4() {
        let b = new_store_id();
        assert_eq!(b[6] >> 4, 4);
        assert_eq!(b[8] >> 6, 2);
    }
}

impl Account {
    /// Webview của account có gắn luật chặn tracker không — quyết định lúc dựng.
    /// Global settings được truyền riêng khi dựng; helper này chỉ dùng cho kiểu.
    pub fn settings_always_block(&self) -> bool {
        true
    }
}
