// Catalog dịch vụ nhắn tin + recipe cho từng dịch vụ.
// URL và các selector là thông tin quan sát được từ bản gốc; cấu trúc code tự viết.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct Service {
    pub id: &'static str,
    pub name: &'static str,
    pub url: &'static str,
    /// Đổi user agent (một số trang kiểm tra).
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub user_agent: Option<&'static str>,
    /// Selector đọc số unread trực tiếp từ DOM (Instagram: chấm đỏ trong inbox).
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub badge_selector: Option<&'static str>,
    /// Cấu hình quét danh sách hội thoại (Messenger và tương tự).
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub list: Option<ListSpec>,
    /// Bắt message service worker kiểu Telegram (showMessageNotification).
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub sw_message: Option<&'static str>,
    /// Host không chèn script (trang đăng nhập Google).
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub quiet_hosts: Option<&'static str>,
    /// Cho phép khớp display-mode: standalone.
    #[serde(default)]
    pub standalone: bool,
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct ListSpec {
    /// Regex đường dẫn liên kết cuộc hội thoại, ví dụ `^/messages/t/`.
    pub pattern: &'static str,
    /// Chế độ quét: "link" (hàng là <a>) hoặc "avatar" (hàng theo ảnh đại diện).
    pub mode: &'static str,
    /// Vùng chứa danh sách (avatar mode).
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub scope: Option<&'static str>,
    /// Selector dấu tắt tiếng trong hàng.
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub mute_selector: Option<&'static str>,
    /// Báo tổng số unread từ danh sách (dịch vụ title đếm cả thứ không phải tin).
    #[serde(default)]
    pub count_unread: bool,
    /// Regex mã cuộc hội thoại dùng cho openThread (bấm thông báo).
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub list_open: Option<&'static str>,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub interval_ms: Option<u64>,
    #[serde(skip_serializing_if = "Option::is_none", default)]
    pub settle_ms: Option<u64>,
}

pub static SERVICES: &[Service] = &[
    Service {
        id: "zalo",
        name: "Zalo",
        url: "https://chat.zalo.me/",
        user_agent: None,
        badge_selector: None,
        list: None,
        sw_message: None,
        quiet_hosts: None,
        standalone: false,
    },
    Service {
        id: "zalo-oa",
        name: "Zalo OA",
        url: "https://oa.zalo.me/chat",
        user_agent: None,
        badge_selector: None,
        list: None,
        sw_message: None,
        quiet_hosts: None,
        standalone: false,
    },
    Service {
        id: "facebook",
        name: "Facebook",
        url: "https://www.facebook.com/",
        user_agent: None,
        badge_selector: None,
        list: None,
        sw_message: None,
        quiet_hosts: None,
        standalone: false,
    },
    Service {
        id: "messenger",
        name: "Messenger",
        url: "https://www.facebook.com/messages/",
        user_agent: None,
        badge_selector: None,
        // Messenger không tự phát Notification: quét danh sách hội thoại.
        // Hàng là liên kết /messages/t/..., dấu tắt tiếng theo icon loa của Caprine.
        list: Some(ListSpec {
            // Cần mã hội thoại phía sau: "/messages/t/" trần là liên kết của tiêu đề "Đoạn chat".
            pattern: "^/messages/t/[^/]+",
            mode: "link",
            scope: None,
            mute_selector: Some("path[d^=\"M29.676 7.746c.353-.352.44-.92.15-1.324\"]"),
            count_unread: true,
            list_open: Some("^[a-z]?[0-9]{6,24}$"),
            interval_ms: Some(700),
            settle_ms: Some(15000),
        }),
        sw_message: None,
        quiet_hosts: None,
        standalone: false,
    },
    Service {
        id: "instagram",
        name: "Instagram",
        url: "https://www.instagram.com/direct/inbox/",
        user_agent: None,
        badge_selector: Some("a[href^=\"/direct/inbox\"] span"),
        list: None,
        sw_message: None,
        quiet_hosts: None,
        standalone: false,
    },
    Service {
        id: "whatsapp",
        name: "WhatsApp",
        url: "https://web.whatsapp.com/",
        user_agent: None,
        badge_selector: None,
        list: None,
        sw_message: None,
        quiet_hosts: None,
        standalone: false,
    },
    Service {
        id: "telegram",
        name: "Telegram",
        url: "https://web.telegram.org/a/",
        user_agent: None,
        badge_selector: None,
        list: None,
        // Telegram Web A gửi thông điệp showMessageNotification cho service worker.
        sw_message: Some("telegram"),
        quiet_hosts: None,
        standalone: false,
    },
    Service {
        id: "discord",
        name: "Discord",
        url: "https://discord.com/app",
        user_agent: None,
        badge_selector: None,
        list: None,
        sw_message: None,
        quiet_hosts: None,
        standalone: false,
    },
    Service {
        id: "gmail",
        name: "Gmail",
        url: "https://mail.google.com/mail/u/0/",
        user_agent: None,
        badge_selector: None,
        list: None,
        sw_message: None,
        // Trang đăng nhập Google: không chèn gì.
        quiet_hosts: Some("^(accounts\\.(google\\.[a-z]{2,3}(\\.[a-z]{2})?|youtube\\.com))$"),
        standalone: false,
    },
    Service {
        id: "calendar",
        name: "Google Calendar",
        url: "https://calendar.google.com/calendar/u/0/r",
        user_agent: None,
        badge_selector: None,
        list: None,
        sw_message: None,
        quiet_hosts: Some("^(accounts\\.(google\\.[a-z]{2,3}(\\.[a-z]{2})?|youtube\\.com))$"),
        standalone: false,
    },
    Service {
        id: "lark",
        name: "Lark",
        url: "https://www.larksuite.com/messenger/",
        user_agent: None,
        badge_selector: None,
        list: None,
        sw_message: None,
        quiet_hosts: None,
        standalone: false,
    },
    Service {
        id: "slack",
        name: "Slack",
        url: "https://app.slack.com/client",
        user_agent: None,
        badge_selector: None,
        list: None,
        sw_message: None,
        quiet_hosts: None,
        standalone: false,
    },
    Service {
        id: "teams",
        name: "Microsoft Teams",
        url: "https://teams.microsoft.com/",
        user_agent: None,
        badge_selector: None,
        list: None,
        sw_message: None,
        quiet_hosts: None,
        standalone: false,
    },
    Service {
        id: "outlook",
        name: "Outlook",
        url: "https://outlook.office.com/mail/",
        user_agent: None,
        badge_selector: None,
        list: None,
        sw_message: None,
        quiet_hosts: None,
        standalone: false,
    },
    Service {
        id: "linkedin",
        name: "LinkedIn",
        url: "https://www.linkedin.com/messaging/",
        user_agent: None,
        badge_selector: None,
        list: None,
        sw_message: None,
        quiet_hosts: None,
        standalone: false,
    },
    Service {
        id: "threads",
        name: "Threads",
        url: "https://www.threads.com/",
        user_agent: None,
        badge_selector: None,
        list: None,
        sw_message: None,
        quiet_hosts: None,
        standalone: false,
    },
    Service {
        id: "tiktok",
        name: "TikTok",
        url: "https://www.tiktok.com/messages",
        user_agent: None,
        badge_selector: None,
        list: None,
        sw_message: None,
        quiet_hosts: None,
        standalone: false,
    },
    Service {
        id: "tiktok-shop",
        name: "TikTok Shop",
        url: "https://seller-vn.tiktok.com/",
        user_agent: None,
        badge_selector: None,
        list: None,
        sw_message: None,
        quiet_hosts: None,
        standalone: false,
    },
    Service {
        id: "shopee-seller",
        name: "Shopee Seller",
        url: "https://banhang.shopee.vn/",
        user_agent: None,
        badge_selector: None,
        list: None,
        sw_message: None,
        quiet_hosts: None,
        standalone: false,
    },
    Service {
        id: "lazada-seller",
        name: "Lazada Seller",
        url: "https://sellercenter.lazada.vn/",
        user_agent: None,
        badge_selector: None,
        list: None,
        sw_message: None,
        quiet_hosts: None,
        standalone: false,
    },
    Service {
        id: "meta-business",
        name: "Meta Business",
        url: "https://business.facebook.com/latest/inbox/all",
        user_agent: None,
        badge_selector: None,
        list: None,
        sw_message: None,
        quiet_hosts: None,
        standalone: false,
    },
    Service {
        id: "pancake",
        name: "Pancake",
        url: "https://pancake.vn/dashboard",
        user_agent: None,
        badge_selector: None,
        list: None,
        sw_message: None,
        quiet_hosts: None,
        standalone: false,
    },
    Service {
        id: "x",
        name: "X",
        url: "https://x.com/home",
        user_agent: None,
        badge_selector: None,
        list: None,
        sw_message: None,
        quiet_hosts: None,
        standalone: false,
    },
    Service {
        id: "youtube",
        name: "YouTube",
        url: "https://www.youtube.com/",
        user_agent: None,
        badge_selector: None,
        list: None,
        sw_message: None,
        quiet_hosts: Some("^(accounts\\.(google\\.[a-z]{2,3}(\\.[a-z]{2})?|youtube\\.com))$"),
        standalone: false,
    },
    Service {
        id: "custom",
        name: "Trang web khác",
        url: "https://example.com",
        user_agent: None,
        badge_selector: None,
        list: None,
        sw_message: None,
        quiet_hosts: None,
        standalone: false,
    },
];

pub fn service_by_id(id: &str) -> Option<&'static Service> {
    SERVICES.iter().find(|s| s.id == id)
}



/// Recipe ẩn quảng cáo/vùng quảng bá trong feed bằng CSS chèn vào trang.
/// Trả về CSS ghép cho một dịch vụ (rỗng nếu không có recipe riêng).
pub fn feed_ads_css(service: &str) -> &'static str {
    match service {
        "x" | "threads" => concat!(
            "[role=\"main\"] div[aria-labelledby]:has(a[attributionsrc]) { display: none !important; } ",
            "[role=\"complementary\"] section:has(a[attributionsrc]) { display: none !important; } ",
            "div[data-testid=\"placementTracking\"]:has(div[data-testid$=\"-impression-pixel\"]) { display: none !important; } ",
            "[role=\"banner\"] img:not([role=\"main\"] *, [role=\"dialog\"] *), [role=\"banner\"] image:not([role=\"main\"] *, [role=\"dialog\"] *) { display: none !important; }",
        ),
        "facebook" | "messenger" | "meta-business" => concat!(
            "div[role=\"banner\"]:not([role=\"main\"] *, [role=\"dialog\"] *) { display: none !important; } ",
            "div:has(> iframe[title=\"advertisement\"]) { display: none !important; } ",
            "iframe[title=\"advertisement\"] { display: none !important; }",
        ),
        "zalo" | "zalo-oa" => concat!(
            ".system-banner__container:has(.system-banner-comp > .fa-Download_24_Line) { display: none !important; }",
        ),
        _ => concat!(
            "div:has(> iframe[title=\"advertisement\"]) { display: none !important; } ",
            "iframe[title=\"advertisement\"] { display: none !important; }",
        ),
    }
}
