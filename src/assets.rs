// Tài nguyên nhúng: icon dịch vụ, glyph dự phòng, VersionHistory.
// Icon app do `tools/gen-assets.py` vẽ ra; icon dịch vụ là logo hãng dựng bởi
// `tools/brand-icons.swift`. Xem README "Ghi chú tài nguyên".

pub static SERVICE_ICONS: &[(&str, &[u8])] = &[
    ("discord", include_bytes!("../assets/services/service-discord.png")),
    ("facebook", include_bytes!("../assets/services/service-facebook.png")),
    ("gmail", include_bytes!("../assets/services/service-gmail.png")),
    ("calendar", include_bytes!("../assets/services/service-google-calendar.png")),
    ("instagram", include_bytes!("../assets/services/service-instagram.png")),
    ("lark", include_bytes!("../assets/services/service-lark.png")),
    ("lazada-seller", include_bytes!("../assets/services/service-lazada-seller.png")),
    ("linkedin", include_bytes!("../assets/services/service-linkedin.png")),
    ("messenger", include_bytes!("../assets/services/service-messenger.png")),
    ("meta-business", include_bytes!("../assets/services/service-meta-business.png")),
    ("outlook", include_bytes!("../assets/services/service-outlook.png")),
    ("pancake", include_bytes!("../assets/services/service-pancake.png")),
    ("shopee-seller", include_bytes!("../assets/services/service-shopee-seller.png")),
    ("slack", include_bytes!("../assets/services/service-slack.png")),
    ("teams", include_bytes!("../assets/services/service-teams.png")),
    ("telegram", include_bytes!("../assets/services/service-telegram.png")),
    ("threads", include_bytes!("../assets/services/service-threads.png")),
    ("tiktok-shop", include_bytes!("../assets/services/service-tiktok-shop.png")),
    ("tiktok", include_bytes!("../assets/services/service-tiktok.png")),
    ("whatsapp", include_bytes!("../assets/services/service-whatsapp.png")),
    ("x", include_bytes!("../assets/services/service-x.png")),
    ("youtube", include_bytes!("../assets/services/service-youtube.png")),
    ("zalo-oa", include_bytes!("../assets/services/service-zalo-oa.png")),
    ("zalo", include_bytes!("../assets/services/service-zalo.png")),
];

/// Hiện khi id dịch vụ không có icon riêng.
pub static MENUBAR_GLYPH: &[u8] = include_bytes!("../assets/menubar-glyph.svg");

/// Icon ứng dụng 128px (đặt lên cửa sổ trên Windows/Linux; macOS dùng icns
/// trong bundle nên không cần).
pub static APP_ICON_128: &[u8] = include_bytes!("../assets/app-icon-128.png");

pub fn service_icon(id: &str) -> Option<&'static [u8]> {
    SERVICE_ICONS.iter().find(|(k, _)| *k == id).map(|(_, v)| *v)
}

pub const APP_VERSION: &str = env!("CARGO_PKG_VERSION");

pub static VERSION_HISTORY: &str = r#"{
  "schemaVersion": 1,
  "releases": [
    {
      "version": "0.5.1",
      "build": "6",
      "releasedAt": "2026-12-11",
      "notes": {
        "vi": [
          "macOS: sửa lỗi không build được ở 0.5.0; app chạy lại bình thường trên Mac.",
          "Messenger: không còn hiện số tin chưa đọc ảo — tiêu đề \"Đoạn chat\" từng bị đếm nhầm là một hội thoại chưa đọc.",
          "Hộp thư báo và banner không còn hiện ô trống \"không tên / không có nội dung\": thiếu tên thì hiện tên tài khoản, thiếu nội dung thì hiện \"Bạn có tin nhắn mới\".",
          "Icon dịch vụ dùng logo của chính từng dịch vụ (Zalo, Messenger, Slack, Instagram…) thay cho bộ icon tự vẽ.",
          "Dải thu gọn: nền hàng đang mở không còn bè ngang, thành ô vuông đều bốn phía."
        ],
        "en": [
          "macOS: fixed the build failure in 0.5.0; the app runs normally on Mac again.",
          "Messenger: no more phantom unread counts — the \"Chats\" heading was being counted as an unread conversation.",
          "The notification inbox and banners no longer show empty \"no name / no content\" entries: a missing name falls back to the account name, missing text to \"You have a new message\".",
          "Service icons now use each service's own logo (Zalo, Messenger, Slack, Instagram…) instead of the self-drawn set.",
          "Collapsed rail: the open row's highlight is now an even square instead of stretched sideways."
        ]
      }
    },
    {
      "version": "0.5.0",
      "build": "5",
      "releasedAt": "2026-12-11",
      "notes": {
        "vi": [
          "Linux: sửa lỗi app tự thoát khi đóng một sheet (Cài đặt, Chào mừng, Có gì mới…) lúc chuột đang nằm trên nó. Lỗi này làm màn Chào mừng hiện lại mỗi lần mở app và thêm trùng tài khoản.",
          "Linux: webview nằm thẳng trong cửa sổ GTK, không còn cửa sổ X11 con — chạy được trên cả Wayland, co giãn cửa sổ mượt hơn.",
          "Windows: sửa lỗi sidebar, sheet và các trang không gửi được tin nhắn về app (bấm không phản hồi, không đếm tin chưa đọc, không có thông báo), và icon dịch vụ không hiện.",
          "Windows: tài khoản mới dùng chung một bộ tiến trình WebView2, tách phiên bằng profile — tốn ít RAM hơn hẳn khi có nhiều tài khoản; tài khoản ẩn được hạ mức dùng bộ nhớ.",
          "Windows/Linux: phím tắt Ctrl (Ctrl+1…9, Ctrl+R, Ctrl+, …), số tin chưa đọc trên thanh tác vụ/dock, thông báo Windows mang tên RMChat thay vì PowerShell.",
          "Sheet mở nhanh hơn: dùng lại tiến trình của sidebar thay vì khởi động tiến trình trình duyệt mới mỗi lần.",
          "Linux: sửa khoảng trắng đè lên sheet khi cuộn tới đầu/cuối trang; sheet luôn nằm trên trang tài khoản.",
          "Windows: sửa lỗi thêm tài khoản bị văng app; toast có âm báo và bấm vào mở đúng tài khoản.",
          "Khoá: mật khẩu lưu dạng băm; khi khoá, phím tắt và bấm thông báo không vượt qua được màn khoá.",
          "Chỉ một bản RMChat chạy cùng lúc; giờ yên lặng theo múi giờ của máy; lần cài mới hiện đúng màn Chào mừng; state.json hỏng được giữ lại thành state.json.bad."
        ],
        "en": [
          "Linux: fixed the app quitting when a sheet (Settings, Welcome, What's new…) closed under the mouse pointer; it made Welcome reappear on every launch and duplicated accounts.",
          "Linux: webviews live directly in the GTK window instead of child X11 windows, so it runs on Wayland and resizes smoothly.",
          "Windows: fixed the sidebar, sheets and pages being unable to message the app (no clicks, no unread counts, no notifications) and missing service icons.",
          "Windows: new accounts share one WebView2 process set and are separated by profile, using far less memory with many accounts; hidden accounts drop to low memory usage.",
          "Windows/Linux: Ctrl shortcuts (Ctrl+1…9, Ctrl+R, Ctrl+, …), unread count on the taskbar/dock, Windows notifications branded RMChat instead of PowerShell.",
          "Sheets open faster by reusing the sidebar's processes instead of starting a fresh browser process each time.",
          "Linux: fixed a white block covering sheets when scrolling to the top/bottom; sheets always stay above account pages.",
          "Windows: fixed a crash when adding an account; toasts play the sound and clicking them opens the right account.",
          "Lock: the password is stored hashed; while locked, shortcuts and notification clicks can no longer get past the lock screen.",
          "Only one RMChat runs at a time; quiet hours follow the computer's time zone; a fresh install shows Welcome correctly; a corrupt state.json is kept as state.json.bad."
        ]
      }
    },
    {
      "version": "0.3.0",
      "build": "3",
      "releasedAt": "2026-12-10",
      "notes": {
        "vi": [
          "Cửa sổ kéo và co giãn được: bỏ fullsize content view, thứ khiến mọi thao tác ở mép rơi vào webview nên macOS không kéo hay resize được.",
          "Dải titlebar liền màu với sidebar, nút thu gọn sidebar nằm ngay header, icon tài khoản có chiều sâu và vòng đánh dấu tài khoản đang mở.",
          "Sửa lỗi khởi động xong vùng nội dung trống trơn khi tài khoản đang mở không đứng đầu danh sách.",
          "Toàn bộ icon và icon ứng dụng được vẽ lại bằng bộ sinh riêng, không còn dùng tài nguyên của bên khác.",
          "Tài khoản mới thêm giờ bật sẵn thông báo, âm báo và ẩn quảng cáo feed — trước đó mọi công tắc đều tắt nên tài khoản vừa thêm im lặng hoàn toàn."
        ],
        "en": [
          "The window can be moved and resized again: dropped fullsize content view, which sent every edge click into the webview so macOS could neither drag nor resize it.",
          "Titlebar now matches the sidebar, the collapse button sits in the header, account icons gained depth and the active account is ringed.",
          "Fixed a blank content pane at launch when the active account was not first in the list.",
          "All service icons and the app icon are redrawn by our own generator; no third-party assets remain.",
          "Newly added accounts now start with notifications, sound and feed-ad hiding on; every switch used to default to off, leaving a fresh account completely silent."
        ]
      }
    },
    {
      "version": "0.2.0",
      "build": "2",
      "releasedAt": "2026-12-08",
      "notes": {
        "vi": [
          "Dựng lại đầy đủ trên lõi Rust: thông báo có ảnh người gửi, menu macOS với phím tắt, hộp thư báo, tải file về Tải về, fix bộ gõ tiếng Việt (Secure Input), proxy từng tài khoản, tập trung, lưu trữ."
        ],
        "en": [
          "Full rebuild on a Rust core: notification sender avatars, macOS menu with shortcuts, notification inbox, downloads to Downloads, Vietnamese input fix (Secure Input), per-account proxy, focus mode, storage."
        ]
      }
    }
  ]
}"#;
