//! Lightweight Native Windows Notification helper (`asInvoker`, Zero PowerShell, Zero external crates).
//!
//! Uses Win32 `Shell_NotifyIconW` (`NIF_INFO`) to surface Guardian 24/7 storage alerts directly in
//! Windows Action Center / Notification Toast area without spawning child shells.

use windows::core::PCWSTR;
use windows::Win32::Foundation::HWND;
use windows::Win32::UI::Shell::{
    Shell_NotifyIconW, NIF_INFO, NIF_TIP, NIIF_INFO, NIIF_WARNING, NIM_ADD, NIM_DELETE,
    NOTIFYICONDATAW,
};
use windows::Win32::UI::WindowsAndMessaging::{MessageBoxW, MB_ICONERROR, MB_OK};

use crate::win_api::to_wide_null;

/// Displays a native Win32 modal error box (`MB_ICONERROR`) so fatal startup errors
/// (e.g. locked or corrupt SQLite state) never fail silently under `panic = "abort"`.
pub fn show_fatal_error_dialog(title: &str, body: &str) {
    let w_title = to_wide_null(title);
    let w_body = to_wide_null(body);
    unsafe {
        let _ = MessageBoxW(
            HWND::default(),
            PCWSTR(w_body.as_ptr()),
            PCWSTR(w_title.as_ptr()),
            MB_OK | MB_ICONERROR,
        );
    }
}

/// Shows a native Windows balloon / Action Center notification (`asInvoker`).
/// Fails silently in headless or service sessions without impacting Guardian execution.
pub fn show_windows_notification(title: &str, body: &str, is_warning: bool) -> bool {
    let mut nid = NOTIFYICONDATAW {
        cbSize: std::mem::size_of::<NOTIFYICONDATAW>() as u32,
        hWnd: HWND::default(),
        uID: 0x4453_4734, // "DSG4"
        uFlags: NIF_INFO | NIF_TIP,
        dwInfoFlags: if is_warning { NIIF_WARNING } else { NIIF_INFO },
        ..Default::default()
    };

    write_wide_fixed(&mut nid.szTip, "DriveShift Storage Guardian");
    write_wide_fixed(&mut nid.szInfoTitle, title);
    write_wide_fixed(&mut nid.szInfo, body);

    let added = unsafe { Shell_NotifyIconW(NIM_ADD, &nid) }.as_bool();
    if added {
        // Keep the transient icon briefly so Windows Shell queues the toast into Action Center
        std::thread::sleep(std::time::Duration::from_millis(80));
        let _ = unsafe { Shell_NotifyIconW(NIM_DELETE, &nid) };
    }
    added
}

fn write_wide_fixed(dst: &mut [u16], text: &str) {
    if dst.is_empty() {
        return;
    }
    let max_chars = dst.len() - 1;
    let mut i = 0;
    for unit in text.encode_utf16().take(max_chars) {
        dst[i] = unit;
        i += 1;
    }
    dst[i] = 0;
}
