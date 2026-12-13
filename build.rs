// Nhúng icon + version info vào exe trên Windows (windres/winresource).
fn main() {
    if std::env::var("CARGO_CFG_TARGET_OS").as_deref() == Ok("windows") {
        let mut res = winresource::WindowsResource::new();
        res.set_icon("assets/app.ico");
        res.set("FileDescription", "RMChat — every chat, mail and inbox in one window");
        res.set("ProductName", "RMChat");
        let v = env!("CARGO_PKG_VERSION");
        res.set("FileVersion", &format!("{v}.0"));
        res.set("ProductVersion", &format!("{v}.0"));
        res.compile().expect("không nhúng được resource Windows");
    }
}
