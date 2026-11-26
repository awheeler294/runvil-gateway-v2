use std::io;
use std::net::SocketAddr;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::Duration;

use super::{hold, reason};
use crate::llama::scratch::Scratch;
use crate::progress::Progress;
use crate::startup::StartError;
use crate::startup::places::{HOME_VARIABLE, Places};
use crate::startup::registry::StandIn;
use crate::startup::stop::Stop;
use crate::startup::tray::{Choice, Feed, Gateway, Tray, react};

fn bind_error(address: &str, kind: io::ErrorKind) -> StartError {
    StartError::Bind {
        address: address.parse::<SocketAddr>().unwrap(),
        source: io::Error::new(kind, r"C:\Users\someone\secret-key-0123 was in the way"),
    }
}

#[test]
fn s1_28_the_reason_line_is_one_short_plain_line() {
    for (error, expected) in [
        (
            bind_error("127.0.0.1:52011", io::ErrorKind::AddrInUse),
            "Port 52011 is in use",
        ),
        (
            bind_error("0.0.0.0:52011", io::ErrorKind::AddrInUse),
            "Port 52011 is in use",
        ),
        (
            bind_error("192.168.1.50:52011", io::ErrorKind::AddrNotAvailable),
            "The address 192.168.1.50 is not on this computer",
        ),
        (
            bind_error("127.0.0.1:52011", io::ErrorKind::PermissionDenied),
            "Port 52011 cannot be used: access denied",
        ),
        (
            bind_error("[::1]:52011", io::ErrorKind::Other),
            "Cannot listen on [::1]:52011",
        ),
        (
            StartError::ServerEnded("JoinError::Panic(Id(7), ...)".to_owned()),
            "The listener stopped unexpectedly",
        ),
    ] {
        let line = reason(&error);
        assert_eq!(line, expected, "{error:?}");
        // No path, no key and none of the system's own words (D-133): the
        // full reason is the log's.
        for word in ["\\", "/", "secret", "key", "Join", "\n"] {
            assert!(!line.contains(word), "{word:?} in {line:?}");
        }
    }
}

#[tokio::test]
async fn s1_28_s1_1_a_port_already_taken_reads_port_n_is_in_use() {
    let taken = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let address = taken.local_addr().unwrap();
    let source = tokio::net::TcpListener::bind(address).await.unwrap_err();
    let error = StartError::Bind { address, source };
    assert_eq!(reason(&error), format!("Port {} is in use", address.port()));
}

/// The places of a home inside `folder`.
fn places_in(folder: &Scratch) -> Places {
    let home = folder.join("home");
    Places::from_env(|name| (name == HOME_VARIABLE).then(|| home.clone().into_os_string())).unwrap()
}

/// A tray whose icon stays until the process exits.
fn staying(feed: &Feed) -> Tray {
    Tray::spawn(feed, |feed| {
        while !feed.closing() {
            std::thread::sleep(Duration::from_millis(10));
        }
    })
    .unwrap()
}

#[tokio::test]
async fn s1_28_c3_9_s1_24_after_serving_stops_the_stop_work_runs_and_the_error_stays_until_quit() {
    // D-135, the owner's answer B (OVERNIGHT-DECISIONS.md 116).
    let folder = Scratch::new("s1_28_error_stays_until_quit");
    let stop = Stop::new();
    let feed = Feed::new(&Progress::new());
    let tray = staying(&feed);
    let gateway = Gateway {
        stop: stop.clone(),
        settings_url: "http://127.0.0.1:1/auth?key=k".to_owned(),
        places: places_in(&folder),
        workshop: None,
        registry: Arc::new(StandIn::default()),
        program: None,
    };
    let worked = AtomicBool::new(false);
    let error = bind_error("127.0.0.1:52011", io::ErrorKind::AddrInUse);
    {
        // Stands in for the stop's work: downloads cancelled, model
        // servers and start-up loads stopped. It runs with the error and
        // its reason shown.
        let work = async {
            assert_eq!(feed.line(), "Error - serving stopped");
            assert_eq!(feed.reason().as_deref(), Some("Port 52011 is in use"));
            worked.store(true, Ordering::Relaxed);
        };
        let held = hold(&tray, &error, work, stop.requested());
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
    assert_eq!(feed.reason().as_deref(), Some("Port 52011 is in use"));
    assert!(tray.end_now(Duration::from_secs(5)));
}

#[tokio::test]
async fn s1_28_c3_9_s1_24_a_serving_error_does_not_wait_for_an_icon_that_is_gone() {
    // The icon's thread ended (it could not be shown): no Quit can come,
    // so the Gateway goes on to exit instead of waiting unseen.
    let feed = Feed::new(&Progress::new());
    let tray = Tray::spawn(&feed, |_| {}).unwrap();
    let never = std::future::pending::<()>();
    let error = StartError::ServerEnded("ended".to_owned());
    tokio::time::timeout(Duration::from_secs(5), hold(&tray, &error, async {}, never))
        .await
        .unwrap();
    assert_eq!(
        feed.reason().as_deref(),
        Some("The listener stopped unexpectedly")
    );
    assert!(tray.end_now(Duration::from_secs(5)));
}
