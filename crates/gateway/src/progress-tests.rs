use std::time::Duration;

use futures_util::StreamExt as _;

use super::{HEARTBEAT, Progress, Summary};
use crate::startup::stop::Stop;

/// Long enough that a test never waits for a heartbeat it does not want.
const NEVER: Duration = Duration::from_secs(3600);
/// How long a test waits for a block it does expect.
const LIMIT: Duration = Duration::from_secs(10);

fn busy(text: &str) -> Summary {
    Summary {
        busy: true,
        text: text.to_owned(),
    }
}

async fn next(
    stream: &mut (impl futures_util::Stream<Item = Result<String, std::convert::Infallible>> + Unpin),
) -> Option<String> {
    tokio::time::timeout(LIMIT, stream.next())
        .await
        .expect("no block within the limit")
        .map(|block| block.unwrap_or_else(|never| match never {}))
}

#[test]
fn the_heartbeat_is_every_15_seconds() {
    assert_eq!(HEARTBEAT, Duration::from_secs(15));
}

#[tokio::test]
async fn the_stream_starts_with_the_summary_now() {
    let progress = Progress::new();
    let stop = Stop::new();
    let mut events = Box::pin(progress.events(&stop, NEVER));
    assert_eq!(
        next(&mut events).await.as_deref(),
        Some("data: {\"busy\":false,\"text\":\"\"}\n\n")
    );
    progress.set(busy("Downloading"));
    let mut later = Box::pin(progress.events(&stop, NEVER));
    assert_eq!(
        next(&mut later).await.as_deref(),
        Some("data: {\"busy\":true,\"text\":\"Downloading\"}\n\n")
    );
}

#[tokio::test]
async fn each_change_is_one_event_and_an_unchanged_summary_none() {
    let progress = Progress::new();
    let stop = Stop::new();
    let mut events = Box::pin(progress.events(&stop, NEVER));
    next(&mut events).await;
    progress.set(busy("Starting a"));
    assert_eq!(
        next(&mut events).await.as_deref(),
        Some("data: {\"busy\":true,\"text\":\"Starting a\"}\n\n")
    );
    // The same summary again is no change; the next event is the next
    // change.
    progress.set(busy("Starting a"));
    progress.set(Summary::default());
    assert_eq!(
        next(&mut events).await.as_deref(),
        Some("data: {\"busy\":false,\"text\":\"\"}\n\n")
    );
    assert_eq!(progress.snapshot(), Summary::default());
}

#[tokio::test]
async fn a_quiet_stream_sends_heartbeat_comments() {
    let progress = Progress::new();
    let stop = Stop::new();
    let mut events = Box::pin(progress.events(&stop, Duration::from_millis(20)));
    next(&mut events).await;
    assert_eq!(next(&mut events).await.as_deref(), Some(": heartbeat\n\n"));
    assert_eq!(next(&mut events).await.as_deref(), Some(": heartbeat\n\n"));
}

#[tokio::test]
async fn the_stream_ends_when_the_stop_is_asked_for() {
    let progress = Progress::new();
    let stop = Stop::new();
    let mut events = Box::pin(progress.events(&stop, NEVER));
    next(&mut events).await;
    stop.request();
    assert_eq!(next(&mut events).await, None);
    // A stream opened after the stop sends its snapshot, then ends.
    let mut late = Box::pin(progress.events(&stop, NEVER));
    assert!(next(&mut late).await.is_some());
    assert_eq!(next(&mut late).await, None);
}
