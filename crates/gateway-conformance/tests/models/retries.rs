//! Out-of-memory retries (milestone 25.0: S-12.38, S-12.37, S-10.25,
//! S-10.28, S-11.8, S-13.37): a start whose model server exits with a
//! vendor out-of-memory line is retried with `fit_off`, `one_slot` and
//! `flash_attention_off` in order, the report says which steps it used,
//! and a model found on disk gets D-122's plain words when none is left.

use std::fmt::Write as _;
use std::fs;
use std::thread;
use std::time::Duration;

use gateway_conformance::discovery::{Discovery, settings_path};
use gateway_conformance::events::EventStream;
use gateway_fakes::llama::{Control, Start, VendorError};
use serde_json::{Value, json};

use super::list_names::{gguf, put_by_hand};
use super::loads::{load, unload};
use super::on_request::held;
use super::tests::{
    Setup, finish, get, launch, model_file, runs, setup, toml_path, wait_for_list, wait_for_log,
    wait_for_runs, wait_until,
};

/// The model beside the profile's, loaded by route.
const OTHER: &str = "other";

/// What a vendor's out-of-memory line looks like.
const OUT_OF_MEMORY: &str = "ggml_backend_cuda_buffer_type_alloc_buffer: allocating 4096 MiB on device 0: cudaMalloc failed: out of memory";

/// A failure that does not name out of memory.
const OTHER_FAILURE: &str = "error: failed to load model file";

/// D-122's sentence, first before the model server's output.
const D122: &str = "This model needs more memory than this computer has free at 32,768 tokens of context, the least Workshop's chat accepts. Choose a smaller model, or a smaller version (quant) of this one.";

/// A control whose first `count` starts print `line` and exit.
fn failing(count: usize, line: &str) -> Control {
    Control {
        vendor_error: Some(VendorError {
            line: line.to_owned(),
            count,
        }),
        ..Control::default()
    }
}

/// A home with an empty profile and a configured model `OTHER` (its file
/// written) with `lines` under its entry; the model's file.
fn with_other(test_name: &str, control: &Control, lines: &str) -> (Setup, std::path::PathBuf) {
    let setup = setup(test_name, control, &[], "");
    let file = model_file(&setup.home, OTHER);
    fs::create_dir_all(file.parent().unwrap()).unwrap();
    fs::write(&file, b"GGUF for the fake").unwrap();
    let settings = settings_path(&setup.home);
    let mut settings_text = fs::read_to_string(&settings).unwrap();
    writeln!(
        settings_text,
        "\n[[local_model]]\nname = \"{OTHER}\"\nsource = \"{}\"\n{lines}",
        toml_path(&file)
    )
    .unwrap();
    fs::write(&settings, settings_text).unwrap();
    (setup, file)
}

/// Every serving start's arguments, with `/` for `\`.
fn starts(setup: &Setup) -> Vec<Vec<String>> {
    runs(setup)
        .into_iter()
        .map(|run| {
            run.args
                .argv
                .iter()
                .map(|arg| arg.replace('\\', "/"))
                .collect()
        })
        .collect()
}

/// The last value given to `flag` in `argv`, the way llama-server reads
/// its command line.
fn value<'a>(argv: &'a [String], flag: &str) -> Option<&'a str> {
    argv.windows(2)
        .rev()
        .find(|pair| pair[0] == flag)
        .map(|pair| pair[1].as_str())
}

/// `GET /admin/library`'s row named `name`.
fn library_row(found: &Discovery, name: &str) -> Value {
    let listed = get(found, "/admin/library");
    let rows = listed["models"].as_array().unwrap();
    rows.iter()
        .find(|row| row["name"] == json!(name))
        .unwrap_or_else(|| panic!("no library row for {name}: {listed}"))
        .clone()
}

/// `GET /admin/status`'s entry named `name`.
fn status_entry(found: &Discovery, name: &str) -> Value {
    let status = get(found, "/admin/status");
    let rows = status["local_models"].as_array().unwrap();
    rows.iter()
        .find(|entry| entry["name"] == json!(name))
        .unwrap_or_else(|| panic!("no status entry for {name}: {status}"))
        .clone()
}

/// A start-up model with `lines`, the fake failing its first `count`
/// starts; the setup, the gateway and the discovery endpoint.
fn started(
    test: &str,
    count: usize,
    lines: &str,
) -> (Setup, gateway_conformance::RunningGateway, Discovery) {
    let setup = setup(test, &failing(count, OUT_OF_MEMORY), &[("m", lines)], "");
    let (gateway, found) = launch(&setup);
    (setup, gateway, found)
}

#[test]
fn s12_38_s12_37_s10_25_the_first_start_failing_is_retried_with_fit_off() {
    let (setup, gateway, found) = started("retry_first", 1, "");
    wait_for_list(&found, &["m"]);
    let args = starts(&setup);
    assert_eq!(args.len(), 2, "{args:?}");
    assert_eq!(value(&args[0], "--fit"), Some("on"));
    assert_eq!(value(&args[1], "--fit"), Some("off"));
    assert_eq!(value(&args[0], "--flash-attn"), Some("on"));
    assert_eq!(value(&args[1], "--flash-attn"), Some("on"));
    assert_eq!(value(&args[0], "--parallel"), None);
    assert_eq!(value(&args[1], "--parallel"), None);

    // The load route's answer and the model's two listings carry it.
    let (status, answer) = load(&found, "m");
    assert_eq!(status, 200, "{answer}");
    assert_eq!(answer["fit_retries"], json!(["fit_off"]));
    assert_eq!(starts(&setup).len(), 2, "already loaded: nothing started");
    assert_eq!(status_entry(&found, "m")["fit_retries"], json!(["fit_off"]));
    assert_eq!(library_row(&found, "m")["fit_retries"], json!(["fit_off"]));
    finish(setup, gateway);
}

#[test]
fn s12_38_s12_37_s10_25_the_first_two_starts_failing_add_one_slot() {
    let (setup, gateway, found) = started("retry_second", 2, "parallel = 2\n");
    wait_for_list(&found, &["m"]);
    let args = starts(&setup);
    assert_eq!(args.len(), 3, "{args:?}");
    assert_eq!(value(&args[0], "--fit"), Some("on"));
    assert_eq!(value(&args[0], "--parallel"), Some("2"));
    assert_eq!(value(&args[1], "--fit"), Some("off"));
    assert_eq!(value(&args[1], "--parallel"), Some("2"));
    assert_eq!(value(&args[2], "--fit"), Some("off"));
    assert_eq!(value(&args[2], "--parallel"), Some("1"));
    assert_eq!(value(&args[2], "--flash-attn"), Some("on"));
    let (status, answer) = load(&found, "m");
    assert_eq!(status, 200, "{answer}");
    assert_eq!(answer["fit_retries"], json!(["fit_off", "one_slot"]));
    assert_eq!(
        status_entry(&found, "m")["fit_retries"],
        json!(["fit_off", "one_slot"])
    );
    assert_eq!(
        library_row(&found, "m")["fit_retries"],
        json!(["fit_off", "one_slot"])
    );
    finish(setup, gateway);
}

#[test]
fn s12_38_s12_37_s11_8_the_first_three_starts_failing_drop_flash_attention_and_give_f16() {
    let (setup, gateway, found) = started(
        "retry_third",
        3,
        "parallel = 2\ncache_type_k = \"q8_0\"\ncache_type_v = \"q8_0\"\n",
    );
    wait_for_list(&found, &["m"]);
    let args = starts(&setup);
    assert_eq!(args.len(), 4, "{args:?}");
    for (index, (fit, parallel, flash, key, val)) in [
        ("on", "2", "on", "q8_0", "q8_0"),
        ("off", "2", "on", "q8_0", "q8_0"),
        ("off", "1", "on", "q8_0", "q8_0"),
        ("off", "1", "off", "q8_0", "f16"),
    ]
    .into_iter()
    .enumerate()
    {
        let start = &args[index];
        assert_eq!(value(start, "--fit"), Some(fit), "start {index}: {start:?}");
        assert_eq!(
            value(start, "--parallel"),
            Some(parallel),
            "start {index}: {start:?}"
        );
        assert_eq!(
            value(start, "--flash-attn"),
            Some(flash),
            "start {index}: {start:?}"
        );
        assert_eq!(
            value(start, "--cache-type-k"),
            Some(key),
            "start {index}: {start:?}"
        );
        assert_eq!(
            value(start, "--cache-type-v"),
            Some(val),
            "start {index}: {start:?}"
        );
    }
    let (status, answer) = load(&found, "m");
    assert_eq!(status, 200, "{answer}");
    assert_eq!(
        answer["fit_retries"],
        json!(["fit_off", "one_slot", "flash_attention_off"])
    );
    assert_eq!(
        status_entry(&found, "m")["fit_retries"],
        json!(["fit_off", "one_slot", "flash_attention_off"])
    );
    assert_eq!(
        library_row(&found, "m")["fit_retries"],
        json!(["fit_off", "one_slot", "flash_attention_off"])
    );
    finish(setup, gateway);
}

#[test]
fn s12_38_s11_3_extra_args_overriding_retry_steps_warn_and_still_count() {
    let (setup, gateway, found) = started(
        "retry_extra_args",
        3,
        "parallel = 2\n\
         extra_args = [\"--fit\", \"on\", \"--parallel\", \"2\", \"--flash-attn\", \"on\"]\n",
    );
    wait_for_list(&found, &["m"]);
    let args = starts(&setup);
    assert_eq!(args.len(), 4, "{args:?}");
    // `extra_args` win over each step on every start, and the last three
    // steps still count among the retries.
    for (index, start) in args.iter().enumerate() {
        assert_eq!(
            value(start, "--fit"),
            Some("on"),
            "start {index}: {start:?}"
        );
        assert_eq!(
            value(start, "--parallel"),
            Some("2"),
            "start {index}: {start:?}"
        );
        assert_eq!(
            value(start, "--flash-attn"),
            Some("on"),
            "start {index}: {start:?}"
        );
    }
    let (status, answer) = load(&found, "m");
    assert_eq!(status, 200, "{answer}");
    assert_eq!(
        answer["fit_retries"],
        json!(["fit_off", "one_slot", "flash_attention_off"])
    );
    for (step, option) in [
        ("fit_off", "--fit"),
        ("one_slot", "--parallel"),
        ("flash_attention_off", "--flash-attn"),
    ] {
        let message = format!(
            "model \"m\": the {option} option for out-of-memory retry step {step} could not be tried because extra_args overrides it"
        );
        let log = wait_for_log(&setup.home, &message);
        assert!(
            log.lines()
                .any(|line| line.contains(" WARN ") && line.contains(&message)),
            "{log}"
        );
    }
    finish(setup, gateway);
}

#[test]
fn s12_38_s10_28_all_three_retries_failing_is_502_with_the_last_output() {
    let (setup, _) = with_other("retry_fourth", &failing(4, OUT_OF_MEMORY), "parallel = 2\n");
    let (gateway, found) = launch(&setup);
    let (status, answer) = load(&found, OTHER);
    assert_eq!(status, 502, "{answer}");
    assert_eq!(answer["error"]["code"], "model_load_failed");
    let message = answer["error"]["message"].as_str().unwrap();
    assert!(message.contains(OUT_OF_MEMORY), "{message}");
    assert!(!message.contains(D122), "{message}");
    assert_eq!(runs(&setup).len(), 4, "at most 3 retries, 4 starts");
    // The failed load leaves no fit_retries and empty listings.
    assert_eq!(status_entry(&found, OTHER)["fit_retries"], json!([]));
    assert_eq!(library_row(&found, OTHER)["fit_retries"], json!([]));
    finish(setup, gateway);
}

#[test]
fn s12_38_s10_28_a_failure_that_is_not_out_of_memory_is_not_retried() {
    let setup = setup(
        "retry_not_oom",
        &failing(1, OTHER_FAILURE),
        &[("m", "parallel = 2\n")],
        "",
    );
    let (gateway, found) = launch(&setup);
    wait_for_log(&setup.home, OTHER_FAILURE);
    wait_until("the failed start to settle", || {
        let status = get(&found, "/admin/status");
        (status["progress"] == json!({"busy": false, "text": ""})).then_some(())
    });
    assert_eq!(runs(&setup).len(), 1, "one start, no retry");
    finish(setup, gateway);
}

#[test]
fn s12_38_s10_28_a_found_model_at_32768_gets_d122_before_the_output_but_one_below_does_not() {
    // Its file's own context is above 32,768: it loads with 32,768 (S-11.4).
    let control = failing(3, OUT_OF_MEMORY);
    let big_setup = setup("retry_found_32768", &control, &[], "");
    let big = put_by_hand(
        &big_setup.home,
        "Big-Q4_K_M.gguf",
        &gguf("qwen3", 15, 40_960, None),
    );
    let (gateway, found) = launch(&big_setup);
    let (status, answer) = load(&found, &big.to_string_lossy());
    assert_eq!(status, 502, "{answer}");
    assert_eq!(answer["error"]["code"], "model_load_failed");
    let message = answer["error"]["message"].as_str().unwrap();
    assert!(
        message.starts_with(D122),
        "the D-122 sentence comes first: {message}"
    );
    assert!(message.contains(OUT_OF_MEMORY), "{message}");
    assert_eq!(runs(&big_setup).len(), 3);
    finish(big_setup, gateway);

    // Its file's own context is 8,192: below 32,768, so no D-122 sentence.
    let control = failing(3, OUT_OF_MEMORY);
    let small_setup = setup("retry_found_8192", &control, &[], "");
    let small = put_by_hand(
        &small_setup.home,
        "Small-Q4_K_M.gguf",
        &gguf("qwen3", 15, 8_192, None),
    );
    let (gateway, found) = launch(&small_setup);
    let (status, answer) = load(&found, &small.to_string_lossy());
    assert_eq!(status, 502, "{answer}");
    let message = answer["error"]["message"].as_str().unwrap();
    assert!(!message.contains(D122), "{message}");
    assert!(message.contains(OUT_OF_MEMORY), "{message}");
    assert_eq!(runs(&small_setup).len(), 3);
    finish(small_setup, gateway);
}

#[test]
fn s12_38_s10_9_a_cancel_during_a_retry_ends_the_load_and_starts_no_more() {
    let control = Control {
        starts: vec![Start::default(), held()],
        vendor_error: Some(VendorError {
            line: OUT_OF_MEMORY.to_owned(),
            count: 1,
        }),
        ..Control::default()
    };
    let (setup, _) = with_other("retry_cancel", &control, "");
    let (gateway, found) = launch(&setup);
    let caller = found.clone();
    let loading = thread::spawn(move || load(&caller, OTHER));
    wait_for_runs(&setup, 2);
    wait_until("the retried load to be underway", || {
        let status = get(&found, "/admin/status");
        (status["loading_models"] == json!([OTHER])).then_some(())
    });
    let (status, body) = unload(&found, OTHER);
    assert_eq!(status, 200, "{body}");
    let (status, cancelled) = loading.join().unwrap();
    assert_eq!(status, 503, "{cancelled}");
    assert_eq!(cancelled["error"]["code"], "load_cancelled");
    assert_eq!(runs(&setup).len(), 2, "no start after the cancel");
    wait_until("the progress to be idle", || {
        let status = get(&found, "/admin/status");
        (status["progress"] == json!({"busy": false, "text": ""})).then_some(())
    });
    finish(setup, gateway);
}

#[test]
fn s12_38_s10_23_the_busy_summary_stays_one_task_across_retries() {
    let control = Control {
        starts: vec![held()],
        vendor_error: Some(VendorError {
            line: OUT_OF_MEMORY.to_owned(),
            count: 1,
        }),
        ..Control::default()
    };
    let (setup, _) = with_other("retry_progress", &control, "");
    let (gateway, found) = launch(&setup);
    // Open the stream before the load starts, so an idle moment or an ended
    // task between the failed first start and the retry is seen.
    let mut stream = EventStream::open(found.port, "/admin/progress", &[&found.bearer()]).unwrap();
    assert_eq!(stream.head().status, 200);
    let caller = found.clone();
    let loading = thread::spawn(move || load(&caller, OTHER));
    wait_for_runs(&setup, 2);
    let status = wait_until("the retried start loading", || {
        let status = get(&found, "/admin/status");
        (status["loading_models"] == json!([OTHER])).then_some(status)
    });
    assert_eq!(status["progress"]["busy"], json!(true));
    assert!(
        status["progress"]["text"]
            .as_str()
            .unwrap()
            .starts_with("Starting other"),
        "{status}"
    );
    gateway_fakes::llama::release_load(&setup.state).unwrap();
    let (status, answer) = loading.join().unwrap();
    assert_eq!(status, 200, "{answer}");
    wait_for_list(&found, &[OTHER]);
    wait_until("the progress to be idle", || {
        let status = get(&found, "/admin/status");
        (status["progress"] == json!({"busy": false, "text": ""})).then_some(())
    });
    // One task, ending with the idle summary: nothing says two loads ran.
    // The stream may first send the idle state from before the load began.
    let mut busy_events = 0;
    let mut saw_idle = false;
    while let Some(event) = next_event(&mut stream) {
        if event["busy"] == json!(true) {
            busy_events += 1;
            assert!(
                !saw_idle,
                "a second busy task began after the first ended: {event}"
            );
            assert!(
                event["text"]
                    .as_str()
                    .unwrap()
                    .starts_with("Starting other"),
                "{event}"
            );
        } else {
            assert_eq!(event, json!({"busy": false, "text": ""}));
            if busy_events > 0 {
                saw_idle = true;
            }
        }
    }
    assert!(busy_events > 0, "the busy task was seen");
    assert!(saw_idle, "the load ended its busy task");
    drop(stream);
    finish(setup, gateway);
}

/// The next `data:` event on `stream`, or `None` when the stream goes quiet.
fn next_event(stream: &mut EventStream) -> Option<Value> {
    loop {
        let Ok(Some(block)) = stream.next_block(Duration::from_millis(500)) else {
            return None;
        };
        if let Some(json) = block.strip_prefix("data: ") {
            return Some(serde_json::from_str(json.trim()).unwrap());
        }
    }
}
