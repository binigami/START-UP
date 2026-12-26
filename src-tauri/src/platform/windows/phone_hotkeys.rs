//! Windows global hotkeys for the Phone Clipboard Vault.
//! - `Ctrl+Shift+V`: restore-safe paste of the latest Phone Clipboard item (text or screenshot).
//! - `Ctrl+Alt+V`: expand the Notch directly into the Phone Clipboard Vault sub-tab.

use std::ptr::null_mut;
use tauri::{AppHandle, Emitter};
use windows_sys::Win32::{
    System::Threading::GetCurrentThreadId,
    UI::{
        Input::KeyboardAndMouse::{
            RegisterHotKey, UnregisterHotKey, MOD_ALT, MOD_CONTROL, MOD_NOREPEAT, MOD_SHIFT,
        },
        WindowsAndMessaging::{
            DispatchMessageW, GetMessageW, PeekMessageW, TranslateMessage, MSG, PM_NOREMOVE,
            WM_HOTKEY,
        },
    },
};

const HOTKEY_PASTE_LATEST: i32 = 0x51A1;
const HOTKEY_OPEN_VAULT: i32 = 0x51A2;
const VK_V_KEY: u32 = 0x56;

pub fn listen(app: AppHandle, ready: std::sync::mpsc::Sender<Result<u32, String>>) {
    unsafe {
        let mut msg = MSG::default();
        // Materialize Win32 message queue before exposing `tid` so WM_QUIT never races startup.
        let _ = PeekMessageW(&mut msg, null_mut(), 0, 0, PM_NOREMOVE);
        let tid = GetCurrentThreadId();
        let reg_paste = RegisterHotKey(
            null_mut(),
            HOTKEY_PASTE_LATEST,
            MOD_CONTROL | MOD_SHIFT | MOD_NOREPEAT,
            VK_V_KEY,
        ) != 0;
        let reg_vault = RegisterHotKey(
            null_mut(),
            HOTKEY_OPEN_VAULT,
            MOD_CONTROL | MOD_ALT | MOD_NOREPEAT,
            VK_V_KEY,
        ) != 0;

        if !reg_paste && !reg_vault {
            let _ = ready.send(Err("Phone clipboard hotkeys are already registered.".into()));
            return;
        }
        let _ = ready.send(Ok(tid));

        while GetMessageW(&mut msg, null_mut(), 0, 0) > 0 {
            if msg.message == WM_HOTKEY {
                match msg.wParam as i32 {
                    HOTKEY_PASTE_LATEST => {
                        let handle = app.clone();
                        let target = super::transfer::foreground_id();
                        let _ = std::thread::Builder::new()
                            .name("phone-paste-hotkey".into())
                            .spawn(move || {
                                crate::phone_bridge::paste_latest_from_hotkey(&handle, target);
                            });
                    }
                    HOTKEY_OPEN_VAULT => {
                        let _ = app.emit_to(
                            "notch",
                            "phone:open_clipboard_vault",
                            serde_json::json!({}),
                        );
                    }
                    _ => {}
                }
            } else {
                TranslateMessage(&msg);
                DispatchMessageW(&msg);
            }
        }

        if reg_paste {
            UnregisterHotKey(null_mut(), HOTKEY_PASTE_LATEST);
        }
        if reg_vault {
            UnregisterHotKey(null_mut(), HOTKEY_OPEN_VAULT);
        }
    }
}
