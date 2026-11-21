//! Handing the owner the Settings page (C-3.5, C-3.6, C-8.3): printing the
//! Settings URL (`--print-url`) and opening it in the default browser
//! (`--browser`, and a second launch), once a Gateway serves.
//!
//! Test builds (the test safeguard's, R-41) never open a browser: they add
//! the URL as a line to `test-opened-urls.txt` in the Gateway v2 folder,
//! which the safeguard has checked is inside the test's temporary folder,
//! and the tests read it there.

use std::io::{self, Write as _};

use super::cli::Launch;
use super::places::Places;
use crate::auth::settings_url;

/// What a launch does with the Settings URL.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) struct Steps {
    /// Print it on standard output.
    pub(crate) print: bool,
    /// Open it in the default browser.
    pub(crate) open: bool,
}

/// When a launch hands over the Settings page.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(crate) enum When {
    /// It serves itself, and has just published `gateway.json`.
    Serving,
    /// It found another Gateway live at its first look (C-3.5).
    AlreadyLive,
    /// It waited for another Gateway that was still starting: it raced
    /// that start (as Workshop's launches may) rather than being a second
    /// launch beside a live one.
    CameLive,
}

/// What `launch` does with the Settings URL at `when`: serving, what
/// `--print-url` and `--browser` ask (C-3.6); beside a Gateway already
/// live, it opens the page unless it was asked to print the URL instead
/// (C-3.5); after waiting for one that was starting, it opens nothing; and
/// it never opens a browser under `--login`.
pub(crate) fn steps(launch: Launch, when: When) -> Steps {
    let open = match when {
        When::Serving => launch.browser,
        When::AlreadyLive => launch.browser || !launch.print_url,
        When::CameLive => false,
    };
    Steps {
        print: launch.print_url,
        open: open && !launch.login,
    }
}

/// Does what `launch` asks with the Settings URL of the Gateway serving on
/// `port` with `key` (this one when [`When::Serving`]). A failure is
/// logged, without the URL, which holds the key, and changes nothing else.
pub(crate) fn hand_off(launch: Launch, when: When, port: u16, key: &str, places: &Places) {
    let todo = steps(launch, when);
    let url = settings_url(port, key);
    if todo.print {
        match print_line(&url) {
            Ok(()) => tracing::info!("printed the Settings URL on standard output"),
            Err(error) => tracing::warn!("cannot print the Settings URL: {error}"),
        }
    }
    let unless_login = Launch {
        login: false,
        ..launch
    };
    if launch.login && steps(unless_login, when).open {
        tracing::info!("launched with --login: the Settings page is not opened");
    }
    if when == When::CameLive && steps(launch, When::AlreadyLive).open {
        tracing::info!(
            "the Gateway was still starting when this launch began: the Settings page is not opened"
        );
    }
    if todo.open {
        match open(&url, places) {
            Ok(()) => tracing::info!("opened the Settings page in the default browser"),
            Err(error) => tracing::warn!(
                "cannot open the Settings page in the default browser: {error}; `runvil-gateway --print-url` prints its address"
            ),
        }
    }
}

/// Writes `line` to standard output, on a line of its own and at once, so
/// it never mixes with a log line there.
fn print_line(line: &str) -> io::Result<()> {
    let mut out = io::stdout().lock();
    out.write_all(format!("{line}\n").as_bytes())?;
    out.flush()
}

/// Test builds: adds `url` to the record the tests read (see the module).
#[cfg(debug_assertions)]
fn open(url: &str, places: &Places) -> Result<(), String> {
    let path = places.opened_urls();
    let written = std::fs::create_dir_all(&places.state_dir).and_then(|()| {
        let mut file = std::fs::OpenOptions::new()
            .create(true)
            .append(true)
            .open(&path)?;
        file.write_all(format!("{url}\n").as_bytes())
    });
    written.map_err(|error| format!("cannot record it in {}: {error}", path.display()))
}

/// Opens `url` in the default browser.
#[cfg(not(debug_assertions))]
fn open(url: &str, _: &Places) -> Result<(), String> {
    system::open(url)
}

/// Opening a URL through the operating system; compiled in every build,
/// so the checks see it, and called only outside test builds.
#[cfg_attr(
    debug_assertions,
    expect(dead_code, reason = "test builds record the URL instead (R-41)")
)]
mod system {
    /// Opens `url` in the default browser with `ShellExecuteW`, on a thread
    /// of its own with COM started, as Windows asks.
    #[cfg(windows)]
    #[expect(
        unsafe_code,
        reason = "the default browser is reached only through the Windows API (windows-sys)"
    )]
    pub(super) fn open(url: &str) -> Result<(), String> {
        use windows_sys::Win32::System::Com::{
            COINIT_APARTMENTTHREADED, COINIT_DISABLE_OLE1DDE, CoInitializeEx, CoUninitialize,
        };
        use windows_sys::Win32::UI::Shell::ShellExecuteW;
        use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;

        let wide = |text: &str| -> Vec<u16> { text.encode_utf16().chain([0]).collect() };
        let (verb, file) = (wide("open"), wide(url));
        let opened = std::thread::spawn(move || {
            let mode = (COINIT_APARTMENTTHREADED | COINIT_DISABLE_OLE1DDE).cast_unsigned();
            // SAFETY: a null reserved pointer and a valid mode; COM is
            // started for this thread only and stopped below.
            let started = unsafe { CoInitializeEx(std::ptr::null(), mode) };
            // SAFETY: `verb` and `file` are NUL-terminated UTF-16 that
            // outlive the call; no window, parameters or folder are given.
            let result = unsafe {
                ShellExecuteW(
                    std::ptr::null_mut(),
                    verb.as_ptr(),
                    file.as_ptr(),
                    std::ptr::null(),
                    std::ptr::null(),
                    SW_SHOWNORMAL,
                )
            };
            if started >= 0 {
                // SAFETY: pairs the successful start above, on its thread.
                unsafe { CoUninitialize() };
            }
            // ShellExecuteW's documented success: a value above 32.
            result.addr()
        })
        .join()
        .map_err(|_| "the thread opening it failed".to_owned())?;
        if opened > 32 {
            Ok(())
        } else {
            Err(format!("Windows answered {opened}"))
        }
    }

    /// Opening a browser is built only for Windows (C-3.1).
    #[cfg(not(windows))]
    pub(super) fn open(_: &str) -> Result<(), String> {
        Err("opening a browser is built only for Windows".to_owned())
    }
}

#[cfg(test)]
mod tests {
    use super::{Launch, Steps, When, steps};

    const fn launch(print_url: bool, browser: bool, login: bool) -> Launch {
        Launch {
            print_url,
            browser,
            login,
            no_tray: false,
        }
    }

    const fn did(print: bool, open: bool) -> Steps {
        Steps { print, open }
    }

    #[test]
    fn a_serving_launch_prints_and_opens_only_when_asked() {
        for (asked, expected) in [
            (launch(false, false, false), did(false, false)),
            (launch(true, false, false), did(true, false)),
            (launch(false, true, false), did(false, true)),
            (launch(true, true, false), did(true, true)),
            (launch(false, true, true), did(false, false)),
            (launch(false, false, true), did(false, false)),
        ] {
            assert_eq!(steps(asked, When::Serving), expected, "{asked:?}");
        }
    }

    #[test]
    fn a_second_launch_opens_the_page_unless_asked_to_print_or_at_login() {
        for (asked, expected) in [
            (launch(false, false, false), did(false, true)),
            (launch(false, true, false), did(false, true)),
            (launch(true, false, false), did(true, false)),
            (launch(true, true, false), did(true, true)),
            (launch(false, false, true), did(false, false)),
            (launch(false, true, true), did(false, false)),
        ] {
            assert_eq!(steps(asked, When::AlreadyLive), expected, "{asked:?}");
        }
    }

    #[test]
    fn a_launch_that_waited_for_a_starting_gateway_only_prints() {
        for print_url in [false, true] {
            for browser in [false, true] {
                for login in [false, true] {
                    let asked = launch(print_url, browser, login);
                    assert_eq!(
                        steps(asked, When::CameLive),
                        did(print_url, false),
                        "{asked:?}"
                    );
                }
            }
        }
    }
}
