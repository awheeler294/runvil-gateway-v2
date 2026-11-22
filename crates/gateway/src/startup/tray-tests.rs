use std::cell::RefCell;
use std::fs;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, mpsc};
use std::time::{Duration, Instant};

use super::{
    Actions, Choice, Entry, Feed, Gateway, Phase, Tray, WORKSHOP_PROGRAM, layout, react,
    shows_tray, status_line, workshop_beside,
};
use crate::llama::scratch::Scratch;
use crate::progress::{Progress, Summary};
use crate::startup::cli::Launch;
use crate::startup::places::{HOME_VARIABLE, Places};
use crate::startup::registry::{self, Registry as _, StandIn};
use crate::startup::stop::Stop;

fn busy(text: &str) -> Summary {
    Summary {
        busy: true,
        text: text.to_owned(),
    }
}

fn item(choice: Choice, text: &'static str, enabled: bool) -> Entry {
    Entry::Item {
        choice,
        text,
        enabled,
    }
}

#[test]
fn c3_9_c3_10_the_menu_has_the_contracts_items_in_its_order() {
    let cases = [(true, false), (false, true), (true, true), (false, false)];
    for ((workshop, login), serving) in cases
        .into_iter()
        .flat_map(|case| [(case, true), (case, false)])
    {
        assert_eq!(
            layout("Running - ready".to_owned(), workshop, login, serving),
            [
                Entry::Status("Running - ready".to_owned()),
                item(Choice::Workshop, "Workshop", workshop),
                // Greyed once serving stopped: its page is not served
                // (OVERNIGHT-DECISIONS.md 126).
                item(Choice::Settings, "Settings", serving),
                Entry::Separator,
                // Ticked when the login entry is there (C-3.10).
                Entry::Check {
                    choice: Choice::LaunchAtLogin,
                    text: "Launch at Login",
                    enabled: true,
                    checked: login,
                },
                Entry::Separator,
                item(Choice::Quit, "Quit", true),
            ]
        );
    }
}

#[test]
fn c3_10_the_trays_launch_at_login_toggles_the_entry() {
    let folder = Scratch::new("c3_10_tray_toggle");
    let program = folder.join("runvil-gateway.exe");
    let stand_in = Arc::new(StandIn::default());
    let gateway = Gateway {
        stop: Stop::new(),
        settings_url: String::new(),
        places: places_in(&folder),
        workshop: None,
        registry: stand_in.clone(),
        program: Some(program.clone()),
    };
    assert!(!gateway.launches_at_login());
    react(Choice::LaunchAtLogin, &gateway);
    assert!(gateway.launches_at_login());
    assert_eq!(
        stand_in
            .get(registry::RUN_KEY, registry::RUN_VALUE)
            .unwrap(),
        Some(registry::Value::Text(registry::login_entry(&program)))
    );
    react(Choice::LaunchAtLogin, &gateway);
    assert!(!gateway.launches_at_login());
    assert_eq!(stand_in.len(), 0);
    // Nothing else happened.
    assert!(!*gateway.stop.watch().borrow());
    assert!(!folder.join("home").exists());
}

#[test]
fn c3_10_with_no_program_path_ticking_writes_nothing() {
    let folder = Scratch::new("c3_10_no_program");
    let stand_in = Arc::new(StandIn::default());
    let gateway = Gateway {
        stop: Stop::new(),
        settings_url: String::new(),
        places: places_in(&folder),
        workshop: None,
        registry: stand_in.clone(),
        program: None,
    };
    react(Choice::LaunchAtLogin, &gateway);
    assert_eq!(stand_in.len(), 0);
}

#[test]
fn c3_9_each_choice_has_its_own_id_and_is_found_by_it() {
    let all = [
        Choice::Workshop,
        Choice::Settings,
        Choice::LaunchAtLogin,
        Choice::Quit,
    ];
    for choice in all {
        assert_eq!(Choice::from_id(choice.id()), Some(choice));
    }
    let mut ids: Vec<_> = all.iter().map(|choice| choice.id()).collect();
    ids.dedup();
    assert_eq!(ids.len(), all.len());
    assert_eq!(Choice::from_id("something else"), None);
}

#[test]
fn c3_9_c7_4_the_status_line_follows_the_gateways_state() {
    let idle = Summary::default();
    let downloading = busy("Downloading Qwen/Qwen3-4B-GGUF:Q4_K_M 42%");
    for (phase, progress, expected) in [
        (Phase::Starting, &idle, "Starting"),
        (Phase::Running, &idle, "Running - ready"),
        (
            Phase::Running,
            &downloading,
            "Running - Downloading Qwen/Qwen3-4B-GGUF:Q4_K_M 42%",
        ),
        // Busy while starting: the progress text, as Workshop's status bar.
        (
            Phase::Starting,
            &busy("Installing llama.cpp"),
            "Running - Installing llama.cpp",
        ),
        // Busy with no words says nothing more.
        (Phase::Running, &busy(""), "Running - ready"),
        (Phase::Starting, &busy(""), "Starting"),
        (Phase::Stopped, &idle, "Error - serving stopped"),
        (Phase::Stopped, &downloading, "Error - serving stopped"),
    ] {
        assert_eq!(
            status_line(phase, progress),
            expected,
            "{phase:?} {progress:?}"
        );
    }
}

#[test]
fn c3_9_c7_4_the_feed_reads_the_progress_the_start_up_and_a_failure() {
    let progress = Progress::new();
    let stop = Stop::new();
    let feed = Feed::new(&progress);
    assert_eq!(feed.line(), "Starting");
    feed.started().done();
    assert_eq!(feed.line(), "Running - ready");
    progress.set(busy("Starting Qwen3 12%"));
    assert_eq!(feed.line(), "Running - Starting Qwen3 12%");
    assert!(!feed.closing());
    assert!(feed.serving());
    feed.serving_stopped();
    assert_eq!(feed.line(), "Error - serving stopped");
    assert!(!feed.serving());
    // The icon stays with the error (the owner's answer, 2026-11-21: B).
    assert!(!feed.closing());
    // A stop keeps it too, with its line unchanged, until the process
    // exits (12.10).
    stop.request();
    assert!(!feed.closing());
    assert_eq!(feed.line(), "Error - serving stopped");
}

#[test]
fn c3_9_s1_24_a_stop_keeps_the_icon_unchanged_until_the_exit() {
    // The owner's bug of 2026-11-22 (12.10): a Gateway still running must
    // never be left without its icon, so a stop no longer removes it at
    // once (it replaces OVERNIGHT-DECISIONS.md 119's "at once"). C-3.9
    // allows no other status line, so the line and menu stay as they were.
    let progress = Progress::new();
    let stop = Stop::new();
    let feed = Feed::new(&progress);
    feed.started().done();
    progress.set(busy("Downloading Qwen3 12%"));
    let tray = Tray::spawn(&feed, |feed| {
        while !feed.closing() {
            std::thread::sleep(Duration::from_millis(10));
        }
    })
    .unwrap();
    stop.request();
    assert_eq!(feed.line(), "Running - Downloading Qwen3 12%");
    assert!(feed.serving());
    assert!(!feed.closing());
    std::thread::sleep(Duration::from_millis(300));
    assert!(
        !tray.thread.is_finished(),
        "the icon went when the stop began"
    );
    // It goes only when the process exits.
    assert!(tray.end_now(Duration::from_secs(5)));
}

#[test]
fn c3_9_the_start_up_counts_as_done_when_its_mark_is_dropped_unused() {
    let feed = Feed::new(&Progress::new());
    drop(feed.started());
    assert_eq!(feed.line(), "Running - ready");
}

#[test]
fn c3_9_workshop_is_found_only_beside_the_gateway() {
    let folder = Scratch::new("c3_9_workshop_probe");
    assert_eq!(workshop_beside(folder.path()), None);
    // A folder of that name is not the program.
    fs::create_dir(folder.join(WORKSHOP_PROGRAM)).unwrap();
    assert_eq!(workshop_beside(folder.path()), None);
    fs::remove_dir(folder.join(WORKSHOP_PROGRAM)).unwrap();
    fs::write(folder.join(WORKSHOP_PROGRAM), b"").unwrap();
    assert_eq!(
        workshop_beside(folder.path()),
        Some(folder.join(WORKSHOP_PROGRAM))
    );
    assert_eq!(
        WORKSHOP_PROGRAM,
        if cfg!(windows) {
            "runvil-workshop.exe"
        } else {
            "runvil-workshop"
        }
    );
}

/// Records which action each choice called; opens and starts nothing.
#[derive(Default)]
struct Recorded(RefCell<Vec<&'static str>>);

impl Actions for Recorded {
    fn workshop(&self) {
        self.0.borrow_mut().push("workshop");
    }
    fn settings(&self) {
        self.0.borrow_mut().push("settings");
    }
    fn quit(&self) {
        self.0.borrow_mut().push("quit");
    }
    fn launch_at_login(&self) {
        self.0.borrow_mut().push("launch at login");
    }
}

#[test]
fn c3_9_each_item_calls_its_own_action() {
    for (choice, expected) in [
        (Choice::Workshop, vec!["workshop"]),
        (Choice::Settings, vec!["settings"]),
        (Choice::Quit, vec!["quit"]),
        (Choice::LaunchAtLogin, vec!["launch at login"]),
    ] {
        let recorded = Recorded::default();
        react(choice, &recorded);
        assert_eq!(*recorded.0.borrow(), expected, "{choice:?}");
    }
}

#[test]
fn c3_2_c3_6_the_tray_shows_unless_the_launch_serves_headless() {
    let launch = |print_url, browser, login, no_tray| Launch {
        print_url,
        browser,
        login,
        no_tray,
    };
    // Workshop's launch has no arguments (C-3.2).
    assert!(shows_tray(Launch::default()));
    assert!(shows_tray(launch(false, true, false, false)));
    assert!(shows_tray(launch(false, false, true, false)));
    assert!(!shows_tray(launch(false, false, false, true)));
    assert!(!shows_tray(launch(true, false, false, false)));
    assert!(!shows_tray(launch(false, true, true, true)));
}

/// The places of a home inside `folder`.
fn places_in(folder: &Scratch) -> Places {
    let home = folder.join("home");
    Places::from_env(|name| (name == HOME_VARIABLE).then(|| home.clone().into_os_string())).unwrap()
}

#[test]
fn s1_26_c3_7_the_trays_quit_asks_for_the_same_stop_as_shutdown() {
    let folder = Scratch::new("s1_26_tray_quit");
    let stop = Stop::new();
    let gateway = Gateway {
        stop: stop.clone(),
        settings_url: "http://127.0.0.1:1/auth?key=k".to_owned(),
        places: places_in(&folder),
        workshop: None,
        registry: Arc::new(StandIn::default()),
        program: None,
    };
    assert!(!*stop.watch().borrow());
    react(Choice::Quit, &gateway);
    assert!(*stop.watch().borrow());
}

#[test]
fn c8_3_s3_3_the_trays_settings_item_opens_the_settings_url() {
    let folder = Scratch::new("c8_3_tray_settings");
    let places = places_in(&folder);
    let url = crate::auth::settings_url(4321, "the-key");
    let gateway = Gateway {
        stop: Stop::new(),
        settings_url: url.clone(),
        places: places.clone(),
        workshop: None,
        registry: Arc::new(StandIn::default()),
        program: None,
    };
    react(Choice::Settings, &gateway);
    // Test builds record the URL in place of opening a browser (R-41).
    let opened = fs::read_to_string(places.opened_urls()).unwrap();
    assert_eq!(opened, format!("{url}\n"));
    assert_eq!(url, "http://127.0.0.1:4321/auth?key=the-key");
    // The same opener as `--browser` and a second launch (the owner's bug
    // of 2026-11-21: not Explorer).
    let command = fs::read_to_string(places.opened_commands()).unwrap();
    let (program, args) = crate::startup::detached::browser(&url).unwrap();
    assert!(program.ends_with("rundll32.exe"), "{}", program.display());
    let expected = format!(
        "{}\turl.dll,FileProtocolHandler\t{url}\n",
        program.display()
    );
    assert_eq!(args.len(), 2);
    assert_eq!(command, expected);
}

#[test]
fn c3_9_choosing_workshop_with_none_beside_starts_nothing() {
    let folder = Scratch::new("c3_9_no_workshop");
    let gateway = Gateway {
        stop: Stop::new(),
        settings_url: String::new(),
        places: places_in(&folder),
        workshop: None,
        registry: Arc::new(StandIn::default()),
        program: None,
    };
    react(Choice::Workshop, &gateway);
    assert!(!*gateway.stop.watch().borrow());
    assert!(!folder.join("home").exists());
}

#[test]
fn s1_24_c3_9_the_icon_goes_when_the_gateway_ends() {
    let feed = Feed::new(&Progress::new());
    // Stands in for the icon's loop, which ends once the feed says so.
    let tray = Tray::spawn(&feed, |feed| {
        while !feed.closing() {
            std::thread::sleep(Duration::from_millis(10));
        }
    })
    .unwrap();
    assert!(tray.end_now(Duration::from_secs(5)));
}

#[test]
fn s1_24_c3_9_a_stop_goes_on_when_the_icon_does_not_go_in_time() {
    let feed = Feed::new(&Progress::new());
    let (release, held) = mpsc::channel::<()>();
    // Stands in for a menu that stays open: the thread does not end.
    let tray = Tray::spawn(&feed, move |_| {
        let _ = held.recv();
    })
    .unwrap();
    let began = Instant::now();
    assert!(!tray.end_now(Duration::from_millis(200)));
    assert!(began.elapsed() < Duration::from_secs(3));
    drop(release);
}

#[tokio::test]
async fn c3_9_s1_24_after_serving_stops_the_stop_work_runs_and_the_error_stays_until_quit() {
    // The owner's answer, 2026-11-21: B (OVERNIGHT-DECISIONS.md 116).
    let folder = Scratch::new("c3_9_error_stays_until_quit");
    let stop = Stop::new();
    let feed = Feed::new(&Progress::new());
    let tray = Tray::spawn(&feed, |feed| {
        while !feed.closing() {
            std::thread::sleep(Duration::from_millis(10));
        }
    })
    .unwrap();
    let gateway = Gateway {
        stop: stop.clone(),
        settings_url: "http://127.0.0.1:1/auth?key=k".to_owned(),
        places: places_in(&folder),
        workshop: None,
        registry: Arc::new(StandIn::default()),
        program: None,
    };
    let worked = AtomicBool::new(false);
    {
        // Stands in for the stop's work: downloads cancelled, model
        // servers and start-up loads stopped. It runs with the error shown.
        let work = async {
            assert_eq!(feed.line(), "Error - serving stopped");
            worked.store(true, Ordering::Relaxed);
        };
        let held = tray.hold_error(work, stop.requested());
        tokio::pin!(held);
        // It stays: no time limit ends it.
        let waited = tokio::time::timeout(Duration::from_millis(300), &mut held).await;
        assert!(waited.is_err(), "the error did not stay");
        assert!(
            worked.load(Ordering::Relaxed),
            "the stop's work did not run"
        );
        assert_eq!(feed.line(), "Error - serving stopped");
        assert!(!feed.serving());
        assert!(!feed.closing());
        // Quit ends it with the usual stop, and the icon goes.
        react(Choice::Quit, &gateway);
        tokio::time::timeout(Duration::from_secs(5), held)
            .await
            .unwrap();
    }
    // The icon stays, unchanged, until the process exits (12.10).
    assert!(!feed.closing());
    assert_eq!(feed.line(), "Error - serving stopped");
    assert!(tray.end_now(Duration::from_secs(5)));
}

#[tokio::test]
async fn c3_9_s1_24_a_serving_error_does_not_wait_for_an_icon_that_is_gone() {
    // The icon's thread ended (it could not be shown): no Quit can come,
    // so the Gateway goes on to exit instead of waiting unseen.
    let feed = Feed::new(&Progress::new());
    let tray = Tray::spawn(&feed, |_| {}).unwrap();
    let never = std::future::pending::<()>();
    tokio::time::timeout(Duration::from_secs(5), tray.hold_error(async {}, never))
        .await
        .unwrap();
    assert!(tray.end_now(Duration::from_secs(5)));
}
