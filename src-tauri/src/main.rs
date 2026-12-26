// Prevents an extra console window on Windows in release builds.
#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]

fn main() {
    #[cfg(windows)]
    if startup_lib::watchdog() { return; }
    // Set before Tauri initializes its first WebView or starts worker threads.
    #[cfg(windows)]
    if std::env::var_os("WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS").is_none() {
        std::env::set_var(
            "WEBVIEW2_ADDITIONAL_BROWSER_ARGUMENTS",
            startup_lib::WEBVIEW2_LOW_MEM_ARGS,
        );
    }
    startup_lib::run()
}
