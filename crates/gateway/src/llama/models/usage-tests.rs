use super::Unload;
use crate::llama::models::{Listing, Models, State, Upstream};
use crate::llama::template::Thinking;

fn ready(models: &Models, name: &str) -> bool {
    models.ready(
        name,
        Listing {
            context: Some(4096),
            thinking: Thinking::Never,
            own_limit: None,
        },
        Upstream {
            port: 1,
            key: "k".to_owned(),
            template: None,
        },
    )
}

#[test]
fn s10_10_s10_8_requests_in_progress_are_counted_until_dropped_and_refuse_an_unload() {
    let models = Models::new(["a".to_owned(), "b".to_owned()], 0);
    models.try_begin("a", State::Loading);
    assert!(ready(&models, "a"));
    let first = models.request("a");
    let second = models.request("a");
    assert!(matches!(models.unload("a", false), Unload::Busy(2)));
    drop(first);
    assert!(matches!(models.unload("a", false), Unload::Busy(1)));
    drop(second);
    // Ready with no model server of its own here: nothing to stop.
    assert!(matches!(models.unload("a", false), Unload::Nothing));
    assert_eq!(models.state("a"), Some((State::Unloaded, None)));
    // `force` unloads a model answering requests.
    assert!(ready(&models, "b"));
    let _held = models.request("b");
    assert!(matches!(models.unload("b", true), Unload::Nothing));
    assert_eq!(
        models.state("b").map(|(state, _)| state),
        Some(State::Unloaded)
    );
}

#[test]
fn s10_9_s10_1_an_unload_cancels_a_load_which_then_cannot_become_ready() {
    let models = Models::new(["a".to_owned()], 0);
    models.try_begin("a", State::Downloading);
    assert!(!models.is_cancelled("a"));
    assert!(matches!(models.unload("a", false), Unload::Cancel(None)));
    assert!(models.is_cancelled("a"));
    models.loading("a");
    assert!(
        models.is_cancelled("a"),
        "the cancel outlives the step to loading"
    );
    assert!(!ready(&models, "a"), "a cancelled load is never ready");
    models.cancelled("a", false);
    assert_eq!(models.state("a"), Some((State::Unloaded, None)));
    assert!(!models.is_cancelled("a"));
    // A new load starts uncancelled.
    models.try_begin("a", State::Loading);
    assert!(ready(&models, "a"));
}

#[test]
fn s10_22_load_progress_follows_the_load_and_is_kept_after_an_unload() {
    let models = Models::new(["a".to_owned()], 0);
    assert_eq!(
        models.progress("a").map(|p| (p.loaded, p.total)),
        Some((0, 0))
    );
    assert_eq!(models.progress("nobody"), None);
    models.try_begin("a", State::Downloading);
    models.download_progress("a", 3, 10);
    let progress = models.progress("a").unwrap();
    assert_eq!(
        (progress.state, progress.loaded, progress.total),
        (State::Downloading, 3, 10)
    );
    models.loading("a");
    models.load_bytes("a", 100);
    models.loaded_bytes("a", 40);
    assert_eq!(
        models.progress("a").map(|p| (p.loaded, p.total)),
        Some((40, 100))
    );
    assert!(ready(&models, "a"));
    assert_eq!(
        models.progress("a").map(|p| (p.loaded, p.total)),
        Some((100, 100))
    );
    assert_eq!(models.context("a"), Some(4096));
    models.unload("a", false);
    let progress = models.progress("a").unwrap();
    assert_eq!(
        (progress.state, progress.loaded, progress.total),
        (State::Unloaded, 100, 100)
    );
    assert_eq!(models.context("a"), None);
}

#[test]
fn s10_11_models_ready_loading_or_downloading_occupy_room() {
    let models = Models::new(["a".to_owned(), "b".to_owned(), "c".to_owned()], 0);
    assert_eq!(models.occupying("a"), 0);
    models.try_begin("b", State::Loading);
    models.try_begin("c", State::Downloading);
    assert_eq!(models.occupying("a"), 2);
    assert_eq!(models.occupying("b"), 1);
    models.failed("c", "no");
    assert_eq!(models.occupying("a"), 1, "a failed model occupies no room");
    // A loading model is never a candidate to make room.
    assert!(models.evict("a").is_none());
}

#[test]
fn s10_4_s10_1_a_load_begins_only_when_none_runs_and_reads_loading_at_once() {
    let models = Models::new(["a".to_owned()], 0);
    assert!(models.try_begin("a", State::Loading));
    assert_eq!(
        models.state("a").map(|(state, _)| state),
        Some(State::Loading)
    );
    // A second start, from the start-up profile or the route, finds it begun.
    assert!(!models.try_begin("a", State::Loading));
    assert!(!models.try_begin("a", State::Downloading));
    assert!(ready(&models, "a"));
    assert!(
        !models.try_begin("a", State::Loading),
        "ready: nothing to begin"
    );
    models.failed("a", "no");
    assert!(
        models.try_begin("a", State::Downloading),
        "a failed model loads again"
    );
}

#[test]
fn s10_8_s10_9_a_cancelled_load_tells_whether_it_stopped_a_model_server() {
    let models = Models::new(["a".to_owned()], 0);
    assert!(models.try_begin("a", State::Loading));
    models.unload("a", false);
    models.cancelled("a", true);
    assert!(models.take_cancel_stopped("a"));
    assert!(!models.take_cancel_stopped("a"), "told once");
    assert!(models.try_begin("a", State::Downloading));
    models.unload("a", false);
    models.cancelled("a", false);
    assert!(!models.take_cancel_stopped("a"));
}

#[test]
fn s10_22_s1_11_loaded_bytes_never_go_backwards_during_a_load() {
    let models = Models::new(["a".to_owned()], 0);
    assert!(models.try_begin("a", State::Loading));
    models.load_bytes("a", 100);
    models.loaded_bytes("a", 60);
    models.loaded_bytes("a", 30);
    assert_eq!(models.progress("a").map(|p| p.loaded), Some(60));
}

#[test]
fn s18_16_loads_fetching_files_are_listed_until_their_bytes_have_come() {
    let models = Models::new(["a".to_owned(), "b".to_owned(), "c".to_owned()], 0);
    assert!(models.fetching().is_empty());
    models.try_begin("a", State::Loading);
    // Loading, not downloading: not listed.
    assert!(models.fetching().is_empty());
    models.downloading("a");
    // The file list not read yet: listed with no bytes.
    let listed = models.fetching();
    assert_eq!(listed.len(), 1);
    assert_eq!(
        (listed[0].name.as_str(), listed[0].done, listed[0].total),
        ("a", 0, 0)
    );
    models.download_progress("a", 5, 10);
    let since = models.fetching()[0].since;
    models.download_progress("a", 7, 10);
    let listed = models.fetching();
    assert_eq!((listed[0].done, listed[0].total), (7, 10));
    // It began fetching at its first progress.
    assert_eq!(listed[0].since, since);
    // Every byte there: no longer listed.
    models.download_progress("a", 10, 10);
    assert!(models.fetching().is_empty());
    // A later load starts its own time.
    models.cancelled("a", false);
    models.try_begin("a", State::Downloading);
    models.download_progress("a", 1, 10);
    assert!(models.fetching()[0].since >= since);
}
