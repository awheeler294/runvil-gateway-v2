//! Keeping the tray icon's window open (C-3.9; the owner's bug of
//! 2026-11-22, milestone 12.10).
//!
//! The icon lives as long as its hidden window. `tray-icon` hands a
//! request to close that window (`WM_CLOSE`, what a polite "end task" or
//! another program's clean-up sends to every window of a process) to
//! Windows' default handling, which destroys the window and so takes the
//! icon away, while the Gateway, which needs no window to serve, runs on
//! with no way to reach or quit it. So the window refuses that request and
//! logs it (the first at once, then at most once a minute, with a count):
//! the Gateway and its icon stay. The Gateway stops only by the
//! tray's Quit, `POST /shutdown`, Ctrl+C or its console closing (S-1.24,
//! S-1.26). Every other message goes on to the window as before, the
//! `TaskbarCreated` one included: Explorer sends it when it starts again,
//! and `tray-icon` then adds the icon back.

use std::cell::RefCell;
use std::time::{Duration, Instant};

use windows_sys::Win32::Foundation::{HWND, LPARAM, LRESULT, WPARAM};
use windows_sys::Win32::UI::Shell::{DefSubclassProc, RemoveWindowSubclass, SetWindowSubclass};
use windows_sys::Win32::UI::WindowsAndMessaging::{WM_CLOSE, WM_NCDESTROY};

/// The guard's id among the window's message handlers ("RGWK").
const GUARD: usize = 0x5247_574B;

/// How often refused close requests are noted in the log at most.
const NOTE_EVERY: Duration = Duration::from_secs(60);

/// Counts refused close requests and says when to note them in the log:
/// the first at once, then at most once every [`NOTE_EVERY`], so a program
/// asking again and again cannot fill the log.
#[derive(Debug, Default)]
struct Notes {
    /// Refusals not noted yet.
    since_noted: u64,
    /// When the last note was made.
    noted_at: Option<Instant>,
}

impl Notes {
    /// A close request was refused at `now`: the number of refusals to
    /// note (this one and those not noted yet), or `None` to stay quiet.
    fn refused(&mut self, now: Instant) -> Option<u64> {
        self.since_noted = self.since_noted.saturating_add(1);
        if self
            .noted_at
            .is_some_and(|at| now.saturating_duration_since(at) < NOTE_EVERY)
        {
            return None;
        }
        self.noted_at = Some(now);
        Some(std::mem::take(&mut self.since_noted))
    }
}

std::thread_local! {
    /// The notes of this thread's guarded window (the tray's one thread).
    static NOTES: RefCell<Notes> = RefCell::new(Notes::default());
}

/// Notes a refused close request in the log, as [`Notes`] allows.
fn note_refused() {
    let Some(count) = NOTES.with_borrow_mut(|notes| notes.refused(Instant::now())) else {
        return;
    };
    let what = if count == 1 {
        "another program asked the tray icon's window to close".to_owned()
    } else {
        format!("{count} requests from other programs to close the tray icon's window")
    };
    tracing::info!(
        "{what}; it stays open, with the Gateway (only Quit, POST /shutdown, Ctrl+C or closing its console stop it; such requests are noted at most once a minute)"
    );
}

/// Makes `window`, of this thread, refuse requests to close it. Its own
/// ending (the Gateway exiting) still destroys it.
#[expect(
    unsafe_code,
    reason = "a window's messages are watched only through the Windows API (windows-sys)"
)]
pub(super) fn keep_open(window: HWND) -> Result<(), String> {
    // SAFETY: `window` is a window of this thread (Windows refuses one of
    // another thread), and `refuse_close` reads nothing through its
    // reference data, which is 0.
    if unsafe { SetWindowSubclass(window, Some(refuse_close), GUARD, 0) } == 0 {
        return Err(std::io::Error::last_os_error().to_string());
    }
    Ok(())
}

/// The guard: refuses `WM_CLOSE` and logs it; hands every other message
/// on, and takes itself off as the window is destroyed.
#[expect(
    unsafe_code,
    reason = "a window's messages are handed on only through the Windows API (windows-sys)"
)]
extern "system" fn refuse_close(
    window: HWND,
    message: u32,
    wparam: WPARAM,
    lparam: LPARAM,
    _: usize,
    _: usize,
) -> LRESULT {
    if message == WM_CLOSE {
        note_refused();
        return 0;
    }
    if message == WM_NCDESTROY {
        // SAFETY: takes this guard, added by `keep_open`, off `window`,
        // which is being destroyed on this thread.
        unsafe { RemoveWindowSubclass(window, Some(refuse_close), GUARD) };
    }
    // SAFETY: hands the message on, unchanged, to the window's next
    // handler, from within the window's own handling of it.
    unsafe { DefSubclassProc(window, message, wparam, lparam) }
}

#[cfg(test)]
#[path = "keep_open-tests.rs"]
mod tests;
