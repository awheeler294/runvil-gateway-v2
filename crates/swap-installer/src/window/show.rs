//! The one call into Windows that shows a message box. It is the only
//! `unsafe` code in this crate (xtask's allowlist names this file alone),
//! and it is compiled into release builds only, so no test opens a window.

use windows_sys::Win32::UI::WindowsAndMessaging::MessageBoxW;

use super::TITLE;

/// Shows a message box holding `text`, with [`TITLE`] and `style`, and
/// waits for a button; returns the button's code (0 when the box could not
/// be shown).
#[expect(
    unsafe_code,
    reason = "a message box is shown only through the Windows API (windows-sys)"
)]
pub(super) fn show(text: &str, style: u32) -> i32 {
    let text = wide(text);
    let title = wide(TITLE);
    // SAFETY: both are UTF-16 strings ending in a null, alive until the
    // call returns; no owner window (null) is allowed.
    unsafe { MessageBoxW(std::ptr::null_mut(), text.as_ptr(), title.as_ptr(), style) }
}

/// `text` as UTF-16 ending in a null.
fn wide(text: &str) -> Vec<u16> {
    text.encode_utf16().chain(std::iter::once(0)).collect()
}
