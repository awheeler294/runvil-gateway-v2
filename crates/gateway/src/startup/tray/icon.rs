//! Showing the tray icon and its menu with `tray-icon` (and its menu
//! library, muda) on Windows, on a thread of its own: Windows sends the
//! icon's clicks to the thread that made it, so this thread runs a message
//! loop. Every [`TICK`] it also acts on chosen items, refreshes the status
//! line (adding the reason line right under it once serving stopped,
//! S-1.28) and checks whether the icon should go (only as the process exits);
//! the icon is removed when the loop ends. Its window refuses another
//! program's request to close it ([`keep_open`]), and `tray-icon` adds the
//! icon back when Explorer starts again (`TaskbarCreated`). While the menu
//! is open, Windows runs the menu's own loop on this thread instead, so a
//! timer closes the menu once the icon should go: the exit never waits for
//! the owner to close it. Nothing here panics: a
//! failure is logged and the Gateway serves on without an icon.
//!
//! The picture is the Runvil icon (`web/src/icons/runvil-icon.png`) scaled
//! to 32 by 32 pixels with Windows' own picture library and kept as plain
//! RGBA bytes, so no image library is needed.

#[cfg(windows)]
mod keep_open;

use super::{Feed, Gateway};

/// How often the loop looks at the menu, the status line and the stop.
#[cfg_attr(
    not(windows),
    expect(dead_code, reason = "the tray is built only for Windows")
)]
const TICK: std::time::Duration = std::time::Duration::from_millis(100);

/// The icon's picture: 32 by 32 RGBA pixels.
#[cfg_attr(
    all(not(windows), not(test)),
    expect(dead_code, reason = "the tray is built only for Windows")
)]
const PICTURE: &[u8; 32 * 32 * 4] = include_bytes!("runvil-icon-32.rgba");

/// The tooltip shown over the icon.
#[cfg_attr(
    not(windows),
    expect(dead_code, reason = "the tray is built only for Windows")
)]
const TOOLTIP: &str = "Runvil Gateway";

/// `text` as a Windows menu shows it as written: `&` marks a shortcut
/// letter there, so it is doubled, and a tab would start a shortcut column.
#[cfg_attr(
    all(not(windows), not(test)),
    expect(dead_code, reason = "the tray is built only for Windows")
)]
fn menu_text(text: &str) -> String {
    text.replace('&', "&&").replace('\t', " ")
}

/// Shows the icon until `feed` says it should go.
#[cfg(windows)]
pub(super) fn run(feed: &Feed, gateway: &Gateway) {
    if let Err(error) = windows::run(feed, gateway) {
        tracing::warn!("cannot show the tray icon: {error}");
    }
}

/// The tray is built only for Windows (C-3.1; other systems are stage 6).
#[cfg(not(windows))]
pub(super) fn run(_: &Feed, _: &Gateway) {
    tracing::info!("no tray icon: the tray is built only for Windows");
}

#[cfg(windows)]
mod windows {
    use std::cell::RefCell;

    use tray_icon::menu::{
        CheckMenuItem, IsMenuItem, Menu, MenuEvent, MenuItem, PredefinedMenuItem,
    };
    use tray_icon::{Icon, TrayIconBuilder, TrayIconEvent};
    use windows_sys::Win32::Foundation::HWND;

    use super::super::{Choice, Entry, Feed, Gateway, layout, react};
    use super::{PICTURE, TICK, TOOLTIP, menu_text};

    /// Builds the menu from [`layout`], shows the icon and runs its loop.
    pub(super) fn run(feed: &Feed, gateway: &Gateway) -> Result<(), String> {
        let mut shown = feed.line();
        let entries = layout(
            shown.clone(),
            feed.reason(),
            gateway.workshop.is_some(),
            gateway.launches_at_login(),
            feed.serving(),
        );
        let menu = Menu::new();
        let mut status = None;
        let mut login = None;
        let mut settings = None;
        let mut note = None;
        for entry in entries {
            let item: Box<dyn IsMenuItem> = match entry {
                Entry::Status(text) => {
                    let line = MenuItem::new(menu_text(&text), false, None);
                    status = Some(line.clone());
                    Box::new(line)
                }
                Entry::Note(text) => {
                    let line = MenuItem::new(menu_text(&text), false, None);
                    note = Some(line.clone());
                    Box::new(line)
                }
                Entry::Item {
                    choice,
                    text,
                    enabled,
                } => {
                    let item = MenuItem::with_id(choice.id(), text, enabled, None);
                    if choice == Choice::Settings {
                        settings = Some(item.clone());
                    }
                    Box::new(item)
                }
                Entry::Check {
                    choice,
                    text,
                    enabled,
                    checked,
                } => {
                    let check = CheckMenuItem::with_id(choice.id(), text, enabled, checked, None);
                    login = Some(check.clone());
                    Box::new(check)
                }
                Entry::Separator => Box::new(PredefinedMenuItem::separator()),
            };
            menu.append(item.as_ref())
                .map_err(|error| format!("cannot make its menu: {error}"))?;
        }
        let icon = Icon::from_rgba(PICTURE.to_vec(), 32, 32)
            .map_err(|error| format!("cannot make its picture: {error}"))?;
        // The icon's own clicks are not needed: its menu opens by itself.
        TrayIconEvent::set_event_handler(Some(|_: TrayIconEvent| {}));
        let tray = TrayIconBuilder::new()
            .with_menu(Box::new(menu.clone()))
            .with_tooltip(TOOLTIP)
            .with_icon(icon)
            .build()
            .map_err(|error| format!("{error}"))?;
        tracing::info!("the tray icon is shown");
        // Another program asking the window to close must not take the
        // icon away while the Gateway runs (12.10, [`super::keep_open`]).
        if let Err(error) = super::keep_open::keep_open(tray.window_handle()) {
            tracing::warn!(
                "the tray icon's window cannot refuse being closed by another program: {error}"
            );
        }
        let closer = MenuCloser::start(feed);
        while !feed.closing() {
            pump();
            while let Ok(event) = MenuEvent::receiver().try_recv() {
                if let Some(choice) = Choice::from_id(event.id.as_ref()) {
                    react(choice, gateway);
                    // The tick shows the registry, not the click (C-3.10).
                    if let (Choice::LaunchAtLogin, Some(login)) = (choice, &login) {
                        login.set_checked(gateway.launches_at_login());
                    }
                }
            }
            let line = feed.line();
            if line != shown {
                if let Some(status) = &status {
                    status.set_text(menu_text(&line));
                }
                // Greyed once serving stopped (OVERNIGHT-DECISIONS.md 126).
                if let Some(settings) = &settings {
                    settings.set_enabled(feed.serving());
                }
                // The reason right under the status line (S-1.28, D-133).
                if let (None, Some(reason)) = (&note, feed.reason()) {
                    note = add_note(&menu, &reason);
                }
                shown = line;
            }
            wait();
        }
        drop(closer);
        drop(tray);
        Ok(())
    }

    /// Adds `reason` as a disabled line right under the status line of
    /// `menu`; the line, or `None` (logged) when it cannot be added.
    fn add_note(menu: &Menu, reason: &str) -> Option<MenuItem> {
        let line = MenuItem::new(menu_text(reason), false, None);
        match menu.insert(&line, 1) {
            Ok(()) => Some(line),
            Err(error) => {
                tracing::warn!("cannot add the reason line to the tray menu: {error}");
                None
            }
        }
    }

    std::thread_local! {
        /// What [`close_menu`] reads: this thread's feed while the icon is
        /// shown.
        static CLOSER_FEED: RefCell<Option<Feed>> = const { RefCell::new(None) };
    }

    /// A timer of this thread that closes the open menu once the icon
    /// should go; stopped when dropped.
    struct MenuCloser(usize);

    impl MenuCloser {
        /// Starts it, reading `feed` every [`TICK`].
        #[expect(
            unsafe_code,
            reason = "thread timers are made only through the Windows API (windows-sys)"
        )]
        fn start(feed: &Feed) -> Self {
            use windows_sys::Win32::UI::WindowsAndMessaging::SetTimer;
            CLOSER_FEED.set(Some(feed.clone()));
            let millis = u32::try_from(TICK.as_millis()).unwrap_or(100);
            // SAFETY: a timer of this thread (no window, a new id) that
            // calls `close_menu`, which reads nothing through its arguments.
            let id = unsafe { SetTimer(std::ptr::null_mut(), 0, millis, Some(close_menu)) };
            if id == 0 {
                tracing::warn!(
                    "cannot start the tray menu's timer: an open menu may delay a stop until it is closed"
                );
            }
            Self(id)
        }
    }

    impl Drop for MenuCloser {
        #[expect(
            unsafe_code,
            reason = "thread timers are stopped only through the Windows API (windows-sys)"
        )]
        fn drop(&mut self) {
            use windows_sys::Win32::UI::WindowsAndMessaging::KillTimer;
            if self.0 != 0 {
                // SAFETY: the id is this thread's own timer, made in `start`.
                unsafe {
                    KillTimer(std::ptr::null_mut(), self.0);
                }
            }
            CLOSER_FEED.set(None);
        }
    }

    /// Closes this thread's open menu, if any, once the icon should go.
    /// Windows' menu loop hands timer messages on while the menu is open,
    /// so this runs there.
    #[expect(
        unsafe_code,
        reason = "a menu is closed from its own thread only through the Windows API (windows-sys)"
    )]
    extern "system" fn close_menu(_: HWND, _: u32, _: usize, _: u32) {
        use windows_sys::Win32::UI::WindowsAndMessaging::EndMenu;
        let closing = CLOSER_FEED.with_borrow(|feed| feed.as_ref().is_some_and(Feed::closing));
        if closing {
            // SAFETY: takes nothing; ends this thread's open menu, and does
            // nothing when none is open.
            unsafe {
                EndMenu();
            }
        }
    }

    /// Hands every waiting window message of this thread to its window.
    #[expect(
        unsafe_code,
        reason = "the tray icon's window messages are read only through the Windows API (windows-sys)"
    )]
    fn pump() {
        use windows_sys::Win32::UI::WindowsAndMessaging::{
            DispatchMessageW, MSG, PM_REMOVE, PeekMessageW, TranslateMessage,
        };
        let mut message = MSG::default();
        // SAFETY: `message` is a valid MSG the call writes; a null window
        // asks for every message of this thread.
        while unsafe { PeekMessageW(&raw mut message, std::ptr::null_mut(), 0, 0, PM_REMOVE) } != 0
        {
            // SAFETY: `message` was just filled in by PeekMessageW.
            unsafe {
                TranslateMessage(&raw const message);
                DispatchMessageW(&raw const message);
            }
        }
    }

    /// Waits up to [`TICK`] for a window message of this thread.
    #[expect(
        unsafe_code,
        reason = "waiting for window messages is done only through the Windows API (windows-sys)"
    )]
    fn wait() {
        use windows_sys::Win32::UI::WindowsAndMessaging::{
            MWMO_INPUTAVAILABLE, MsgWaitForMultipleObjectsEx, QS_ALLINPUT,
        };
        let millis = u32::try_from(TICK.as_millis()).unwrap_or(100);
        // SAFETY: no handles are given (count 0, null pointer); the call
        // only waits.
        unsafe {
            MsgWaitForMultipleObjectsEx(
                0,
                std::ptr::null(),
                millis,
                QS_ALLINPUT,
                MWMO_INPUTAVAILABLE,
            );
        }
    }
}

#[cfg(test)]
mod tests {
    use super::{PICTURE, menu_text};

    #[test]
    fn c3_9_progress_text_shows_in_the_menu_as_written() {
        assert_eq!(menu_text("Running - ready"), "Running - ready");
        assert_eq!(
            menu_text("Running - Downloading a&b\tc 5%"),
            "Running - Downloading a&&b c 5%"
        );
    }

    #[test]
    fn c3_9_the_picture_is_32_by_32_and_not_blank() {
        assert_eq!(PICTURE.len(), 32 * 32 * 4);
        assert!(PICTURE.chunks(4).any(|pixel| pixel[3] == 255));
    }
}
