use crate::llama::models::Fields;
use crate::llama::models::Listing;
use crate::llama::models::Models;
use crate::llama::models::State;
use crate::llama::models::Upstream;
use crate::llama::template_check::Thinking;
use crate::settings::LocalModel;
fn ready(models: &Models, name: &str) {
    let listing = Listing {
        context: Some(4096),
        thinking: Thinking::Never,
        own_limit: None,
        fields: Fields::default(),
        file: crate::llama::models::FileFacts::default(),
    };
    let upstream = Upstream {
        port: 1,
        key: "k".to_owned(),
        template: None,
        words: crate::llama::words::Cell::default(),
    };
    models.try_begin(name, State::Loading);
    assert!(models.ready(name, listing, upstream));
}

#[test]
fn s10_25_a_model_never_loaded_has_nothing_running() {
    let models = Models::new(["a".to_owned()], 0);
    let row = models.status_row("a");
    assert_eq!(row.state, State::Unloaded);
    assert_eq!(row.error, None);
    assert!(!row.loaded);
    assert_eq!(row.pid, None);
    assert_eq!(row.in_progress, 0);
    assert_eq!(row.restarts, 0);
    assert_eq!((row.bytes_loaded, row.bytes_total), (0, 0));
    assert_eq!(row.slots, None);
    assert_eq!(row.context, None);
    // A name the states do not know yet reads the same.
    assert_eq!(models.status_row("unknown").state, State::Unloaded);
}

#[test]
fn s10_25_s10_10_a_ready_model_shows_its_context_requests_and_idle_time() {
    let models = Models::new(["a".to_owned()], 0);
    models.load_bytes("a", 1000);
    models.launched(
        "a",
        &LocalModel {
            name: "a".to_owned(),
            parallel: Some(3),
            ..LocalModel::default()
        },
    );
    ready(&models, "a");
    let row = models.status_row("a");
    assert_eq!(row.state, State::Ready);
    assert!(row.loaded);
    assert_eq!(row.context, Some(4096));
    assert_eq!((row.bytes_loaded, row.bytes_total), (1000, 1000));
    assert_eq!(
        (row.slots, row.running, row.waiting),
        (Some(3), Some(0), Some(0))
    );
    assert!(row.idle_seconds < 5);
    let first = models.request("a");
    let second = models.request("a");
    let row = models.status_row("a");
    assert_eq!(row.in_progress, 2);
    assert_eq!(row.running, Some(2));
    drop((first, second));
    assert_eq!(models.status_row("a").in_progress, 0);
}

#[test]
fn s12_37_s10_25_a_ready_model_shows_its_fit_retries_and_clears_them() {
    use crate::llama::fit::RetryStep;
    use crate::llama::models::Unload;
    let models = Models::new(["a".to_owned()], 0);
    models.try_begin("a", State::Loading);
    let listing = Listing {
        context: Some(4096),
        thinking: Thinking::Never,
        own_limit: None,
        fields: Fields::default(),
        file: crate::llama::models::FileFacts::default(),
    };
    let upstream = Upstream {
        port: 1,
        key: "k".to_owned(),
        template: None,
        words: crate::llama::words::Cell::default(),
    };
    let steps = vec![RetryStep::FitOff, RetryStep::OneSlot];
    assert!(models.ready_after("a", listing.clone(), upstream.clone(), steps.clone()));
    assert_eq!(models.fit_retries("a"), steps);
    assert_eq!(models.status_row("a").fit_retries, ["fit_off", "one_slot"]);
    // Not running: empty.
    assert!(matches!(models.unload("a", false), Unload::Nothing));
    assert!(models.fit_retries("a").is_empty());
    assert!(models.status_row("a").fit_retries.is_empty());
    models.try_begin("a", State::Loading);
    assert!(models.ready_after("a", listing, upstream, steps));
    models.failed("a", "it did not load");
    assert!(models.fit_retries("a").is_empty());
}

#[test]
fn s12_38_s10_25_a_model_retried_to_one_slot_reports_one_slot() {
    use crate::llama::fit::RetryStep;
    use crate::llama::models::Launched;
    use crate::llama::options::Inputs;
    use std::path::Path;
    let models = Models::new(["a".to_owned()], 0);
    let model = LocalModel {
        name: "a".to_owned(),
        parallel: Some(3),
        ..LocalModel::default()
    };
    let inputs = Inputs::default();
    let steps = vec![RetryStep::FitOff, RetryStep::OneSlot];
    let options = inputs.options_with(&model.args_spec(), &steps);
    let launched = Launched::new(
        &model,
        inputs,
        options,
        (Path::new(""), Path::new("")),
        steps.clone(),
    );
    models.try_begin("a", State::Loading);
    models.launched_as("a", launched);
    assert!(models.ready_after(
        "a",
        Listing {
            context: Some(4096),
            thinking: Thinking::Never,
            own_limit: None,
            fields: Fields::default(),
            file: crate::llama::models::FileFacts::default(),
        },
        Upstream {
            port: 1,
            key: "k".to_owned(),
            template: None,
            words: crate::llama::words::Cell::default(),
        },
        steps,
    ));
    let row = models.status_row("a");
    assert_eq!(
        (row.slots, row.running, row.waiting),
        (Some(1), Some(0), Some(0))
    );
    assert_eq!(models.serving(), [("a".to_owned(), Some(4096), 1)]);
    // The retried start's options still match the same model's settings, so
    // it is not marked as needing a reload (S-10.7).
    assert!(!models.reload_required("a", Some(&model)));
}

#[test]
fn s12_38_s11_3_reported_slots_follow_the_last_slot_option() {
    use crate::llama::fit::RetryStep;
    use crate::llama::models::Launched;
    use crate::llama::options::Inputs;
    use std::path::Path;
    type Case = (
        Option<u32>,
        &'static [&'static str],
        &'static [RetryStep],
        u32,
    );
    let cases: [Case; 5] = [
        // `extra_args` win over `one_slot`.
        (
            Some(2),
            &["--parallel", "6"],
            &[RetryStep::FitOff, RetryStep::OneSlot],
            6,
        ),
        // `extra_args` win over the configured parallel.
        (Some(3), &["--parallel", "1"], &[], 1),
        // Attached values and the other option names count too.
        (Some(3), &["--n-parallel=2"], &[], 2),
        (None, &["-np", "5"], &[], 5),
        // Left to the model server: 1 until S-8.11 reads its count.
        (Some(3), &["--parallel", "-1"], &[], 1),
    ];
    for (parallel, extra, steps, expected) in cases {
        let model = LocalModel {
            name: "a".to_owned(),
            parallel,
            extra_args: extra.iter().map(|arg| (*arg).to_owned()).collect(),
            ..LocalModel::default()
        };
        let inputs = Inputs::default();
        let options = inputs.options_with(&model.args_spec(), steps);
        let launched = Launched::new(
            &model,
            inputs,
            options,
            (Path::new(""), Path::new("")),
            steps.to_vec(),
        );
        assert_eq!(
            launched.slots(),
            expected,
            "parallel={parallel:?}, extra={extra:?}, steps={steps:?}"
        );
    }
}

#[test]
fn s10_25_s1_18_a_failed_model_shows_its_error_and_no_context() {
    let models = Models::new(["a".to_owned()], 0);
    ready(&models, "a");
    models.failed("a", "it did not start");
    let row = models.status_row("a");
    assert_eq!(row.state, State::Failed);
    assert_eq!(row.error.as_deref(), Some("it did not start"));
    assert!(!row.loaded);
    assert_eq!(row.context, None);
}

#[test]
fn s10_24_the_others_listed_are_the_known_models_not_unloaded_in_order() {
    let models = Models::new(["a".to_owned(), "b".to_owned(), "c".to_owned()], 0);
    ready(&models, "c");
    models.try_begin("b", State::Loading);
    // A model found on disk, never configured.
    ready(&models, "z");
    assert_eq!(
        models.not_unloaded_beside(&["a".to_owned()]),
        ["b", "c", "z"]
    );
    assert_eq!(
        models.not_unloaded_beside(&["b".to_owned(), "c".to_owned()]),
        ["z"]
    );
}
