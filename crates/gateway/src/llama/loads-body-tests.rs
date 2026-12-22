use super::Call;
use super::LoadRequest;
use super::Loads;
use super::settings;
use crate::hf::Whose;
use crate::llama::models::Given;
use crate::llama::models::Models;
use crate::llama::models::State;
use crate::settings::GpuLayers;
use crate::settings::LocalModel;
use crate::settings::Written;
use axum::http::StatusCode;
use serde_json::Value;
use serde_json::json;
use std::path::PathBuf;
use std::sync::Arc;
/// The settings `body` gives.
fn call(body: &Value) -> Call {
    settings(body.as_object().unwrap())
}

/// The layers `value` gives for `gpu_layers`, or its problem.
fn layers(value: &Value) -> Result<GpuLayers, Vec<String>> {
    let call = call(&json!({ "model": "m", "gpu_layers": value }));
    if call.problems.is_empty() {
        Ok(call.layers)
    } else {
        Err(call.problems)
    }
}

const LAYERS: &str = "`gpu_layers` must be \"auto\" or a whole number from -1 to 2147483647";

#[test]
fn s11_2_every_problem_is_listed_in_s11_1_s_order() {
    let call = call(&json!({
        "model": "m",
        "chat_template": 5,
        "memory_mapping": "swap",
        "cache_ram": -2,
        "ctx_checkpoints": 257,
        "n_ubatch": true,
        "n_batch": 0,
        "cache_type_v": [],
        "cache_type_k": 1,
        "gpu_layers": "many",
    }));
    assert_eq!(
        call.problems,
        [
            LAYERS,
            "`cache_type_k` must be a string",
            "`cache_type_v` must be a string",
            "`n_batch` must be a whole number from 1 to 65536",
            "`n_ubatch`: Expected a number, got a boolean.",
            "`ctx_checkpoints` must be a whole number from 0 to 256",
            "`cache_ram` must be a whole number from -1 to 1048576",
            "`memory_mapping` must be one of auto, none, mmap, mlock, mmap-mlock, direct-io",
            "`chat_template` must be a string",
        ]
    );
    let call = super::settings(
        json!({ "gpu_layers": true, "n_batch": 70_000, "n_ubatch": 7.0, "chat_template": "x".repeat(524_289) })
            .as_object()
            .unwrap(),
    );
    assert_eq!(
        call.problems,
        [
            "`gpu_layers`: Expected a number, got a boolean.",
            "`n_batch` must be a whole number from 1 to 65536",
            "`n_ubatch` must be a whole number from 1 to 65536",
            "Chat template exceeds the 524288-byte limit.",
        ]
    );
}

#[test]
fn s11_1_the_load_route_takes_its_yes_keys_and_ignores_the_others() {
    let call = call(&json!({
        "model": "m",
        "gpu_layers": 7,
        "cache_type_k": " Q8_0 ",
        "cache_type_v": "turbo",
        "n_batch": 65_536,
        "n_ubatch": 1,
        "ctx_checkpoints": 0,
        "cache_ram": -1,
        "memory_mapping": " MMAP ",
        "chat_template": "{{ messages }}",
        "context": "not a number",
        "flash_attention": "no",
        "extra_args": 3,
    }));
    assert!(call.problems.is_empty(), "{:?}", call.problems);
    assert_eq!(call.layers, GpuLayers::Layers(7));
    let text = |text: &str| Some(Written::Text(text.to_owned()));
    assert_eq!(
        call.given,
        Some(Given {
            cache_type_k: text(" Q8_0 "),
            cache_type_v: text("turbo"),
            n_batch: Some(65_536),
            n_ubatch: Some(1),
            ctx_checkpoints: Some(0),
            cache_ram: Some(-1),
            memory_mapping: text(" MMAP "),
            chat_template: text("{{ messages }}"),
            gpus: None,
            tensor_split: None,
        })
    );
}

#[test]
fn s11_7_gpu_layers_is_read_loosely_as_a_whole_number() {
    for (value, want) in [
        (json!(7), 7),
        (json!(0), 0),
        (json!(7.0), 7),
        (json!(1e3), 1000),
        (json!(" 7 "), 7),
        (json!("7.00"), 7),
        (json!("+7"), 7),
        (json!("1_000"), 1000),
        (json!("2147483647"), 2_147_483_647),
    ] {
        assert_eq!(layers(&value), Ok(GpuLayers::Layers(want)), "{value}");
    }
    for value in [
        json!(7.5),
        json!("7.5"),
        json!("7.01"),
        json!("seven"),
        json!(""),
        json!("1__0"),
        json!("_1"),
        json!("1_"),
        json!("1e3"),
        json!("0x7"),
        json!(".0"),
        json!("99999999999999999999"),
        json!(1e20),
        json!(2_147_483_648_u64),
        json!(-2),
        json!("-2"),
        json!("AUTO"),
        json!([]),
        json!({}),
    ] {
        assert_eq!(layers(&value), Err(vec![LAYERS.to_owned()]), "{value}");
    }
}

#[test]
fn s10_29_s11_7_minus_one_auto_null_and_left_out() {
    assert_eq!(layers(&json!(-1)), Ok(GpuLayers::LlamaCpp));
    assert_eq!(layers(&json!("-1")), Ok(GpuLayers::LlamaCpp));
    assert_eq!(layers(&json!(-1.0)), Ok(GpuLayers::LlamaCpp));
    assert_eq!(layers(&json!("auto")), Ok(GpuLayers::Auto));
    assert_eq!(layers(&Value::Null), Ok(GpuLayers::Auto));
    assert_eq!(call(&json!({ "model": "m" })).layers, GpuLayers::Auto);
}

#[test]
fn s10_6_a_call_gives_settings_only_when_it_sets_one_besides_the_layers() {
    for body in [
        json!({ "model": "m" }),
        json!({ "model": "m", "gpu_layers": 3 }),
        json!({ "model": "m", "n_batch": null, "cache_type_k": null }),
        // Blank: not set (S-11.18).
        json!({ "model": "m", "chat_template": "  \n" }),
    ] {
        let call = call(&body);
        assert!(call.problems.is_empty(), "{body}");
        assert_eq!(call.given, None, "{body}");
    }
    let given = call(&json!({ "model": "m", "n_batch": 8 })).given;
    assert_eq!(given.and_then(|given| given.n_batch), Some(8));
}

#[test]
fn e2_2_the_documented_body_reads_as_the_route_reads_it() {
    let body = json!({
        "model": "m",
        "reload": true,
        "keep_loaded": false,
        "allow_partial_fit": false,
        "gpu_layers": 12,
        "cache_type_k": "q8_0",
        "cache_type_v": "q8_0",
        "n_batch": 512,
        "n_ubatch": 128,
        "ctx_checkpoints": 4,
        "cache_ram": 0,
        "memory_mapping": "mmap",
        "chat_template": "{{ messages }}",
        "gpus": [1, 0],
        "tensor_split": [3, 1.5],
    });
    let typed: LoadRequest = serde_json::from_value(body.clone()).unwrap();
    let call = call(&body);
    let given = call.given.unwrap();
    let text = |text: Option<String>| text.map(Written::Text);
    assert!(matches!(typed.gpu_layers, Some(super::Layers::Number(12))));
    assert_eq!(call.layers, GpuLayers::Layers(12));
    assert_eq!(text(typed.cache_type_k), given.cache_type_k);
    assert_eq!(text(typed.cache_type_v), given.cache_type_v);
    assert_eq!(typed.n_batch, given.n_batch);
    assert_eq!(typed.n_ubatch, given.n_ubatch);
    assert_eq!(typed.ctx_checkpoints, given.ctx_checkpoints);
    assert_eq!(typed.cache_ram, given.cache_ram);
    assert_eq!(text(typed.memory_mapping), given.memory_mapping);
    assert_eq!(text(typed.chat_template), given.chat_template);
    assert_eq!(typed.gpus, Some(vec![1, 0]));
    assert_eq!(typed.tensor_split, Some(vec![3.0, 1.5]));
    assert_eq!(given.gpus, typed.gpus);
    assert_eq!(given.tensor_split, typed.tensor_split);
    let typed: LoadRequest =
        serde_json::from_value(json!({"model": "m", "gpu_layers": "auto"})).unwrap();
    assert!(matches!(typed.gpu_layers, Some(super::Layers::Text(text)) if text == "auto"));
}

/// Loads of `m`, a `[[local_model]]` whose file is missing, with batch 64.
fn loads(models: &Models) -> Arc<Loads> {
    let entry = LocalModel {
        name: "m".to_owned(),
        source: "C:/missing/m.gguf".to_owned(),
        n_batch: Some(64),
        ..LocalModel::default()
    };
    let library = Arc::new(
        crate::library::Library::new(PathBuf::new(), vec![entry], models.clone()).unwrap(),
    );
    Arc::new(Loads::for_tests(models.clone(), library))
}

/// The batch size `m`'s next load uses.
fn batch(models: &Models) -> Option<u32> {
    let entry = LocalModel {
        n_batch: Some(64),
        ..LocalModel::default()
    };
    models.in_effect("m", entry).n_batch
}

#[tokio::test]
async fn s11_2_s10_6_refused_settings_stop_load_and_remember_nothing() {
    let models = Models::new(["m".to_owned()], 0);
    let loads = loads(&models);
    let earlier = models.called("m", GpuLayers::Layers(2), None);
    earlier.end(true);
    let refused = loads
        .load_calling(
            "m",
            (false, Whose::Nobody),
            (
                call(&json!({ "model": "m", "n_batch": 0, "gpu_layers": false })),
                false,
            ),
        )
        .await
        .unwrap_err();
    assert_eq!(refused.status(), StatusCode::BAD_REQUEST);
    assert_eq!(
        refused.object(),
        json!({
            "message": "`gpu_layers`: Expected a number, got a boolean.; `n_batch` must be a whole number from 1 to 65536",
            "type": "invalid_request_error",
            "code": "invalid_load_settings",
        })
    );
    assert_eq!(
        models.in_effect("m", LocalModel::default()).gpu_layers,
        GpuLayers::Layers(2)
    );
    assert_eq!(
        models.state("m").map(|(state, _)| state),
        Some(State::Unloaded)
    );
    // The model is found first (S-10.5's order).
    let missing = loads
        .load_calling(
            "nope",
            (false, Whose::Nobody),
            (call(&json!({ "model": "nope", "n_batch": 0 })), false),
        )
        .await
        .unwrap_err();
    assert_eq!(missing.code(), "model_not_found");
}

#[tokio::test]
async fn s11_21_a_call_s_template_that_cannot_be_used_is_one_of_its_problems() {
    let models = Models::new(["m".to_owned()], 0);
    let loads = loads(&models);
    let refused = loads
        .load_calling(
            "m",
            (false, Whose::Nobody),
            (
                call(&json!({
                    "model": "m",
                    "n_ubatch": 0,
                    "chat_template": "{% with x = 1 %}{{ x }}{% endwith %}",
                })),
                false,
            ),
        )
        .await
        .unwrap_err();
    assert_eq!(refused.code(), "invalid_load_settings");
    let message = refused.object()["message"].as_str().unwrap().to_owned();
    assert!(
        message.starts_with(
            "`n_ubatch` must be a whole number from 1 to 65536; Chat template can't be used: Line 1: 'with' can't be used"
        ),
        "{message}"
    );
    assert_eq!(batch(&models), Some(64));
    assert_eq!(
        models.state("m").map(|(state, _)| state),
        Some(State::Unloaded)
    );
}

#[tokio::test]
async fn s10_6_a_failed_call_puts_the_earlier_settings_back() {
    let models = Models::new(["m".to_owned()], 0);
    let loads = loads(&models);
    loads.program_found(Err("no llama-server was found".to_owned()));
    let earlier = models.called(
        "m",
        GpuLayers::Layers(2),
        Some(Given {
            n_batch: Some(512),
            ..Given::default()
        }),
    );
    earlier.end(true);
    let failed = loads
        .load_calling(
            "m",
            (false, Whose::Nobody),
            (call(&json!({ "model": "m", "n_batch": 8 })), false),
        )
        .await
        .unwrap_err();
    assert_eq!(failed.code(), "model_load_failed");
    assert_eq!(batch(&models), Some(512));
    assert_eq!(
        models.in_effect("m", LocalModel::default()).gpu_layers,
        GpuLayers::Layers(2)
    );
}

/// Waits until `m`'s next load would use the batch `size`.
async fn until_batch(models: &Models, size: u32) {
    for _ in 0..500 {
        if batch(models) == Some(size) {
            return;
        }
        tokio::time::sleep(std::time::Duration::from_millis(10)).await;
    }
    panic!("never batch {size}");
}

#[tokio::test]
async fn s10_9_s10_4_an_unload_ends_calls_that_are_only_waiting() {
    let models = Models::new(["m".to_owned()], 0);
    let loads = loads(&models);
    // Start-up has not found the program yet: no load runs; the first
    // call waits for it, the second behind the first.
    let calling = |batch: u32| {
        let loads = Arc::clone(&loads);
        tokio::spawn(async move {
            loads
                .load_calling(
                    "m",
                    (false, Whose::Nobody),
                    (call(&json!({ "model": "m", "n_batch": batch })), false),
                )
                .await
        })
    };
    let first = calling(128);
    until_batch(&models, 128).await;
    let second = calling(256);
    until_batch(&models, 256).await;
    assert_eq!(
        loads.unload("m", false).await.unwrap(),
        ("m".to_owned(), false)
    );
    let second = second.await.unwrap().unwrap_err();
    assert_eq!(second.code(), "load_cancelled");
    loads.program_found(Ok(PathBuf::from("C:/missing/llama-server.exe")));
    let first = first.await.unwrap().unwrap_err();
    assert_eq!(first.code(), "load_cancelled");
    assert_eq!(
        first.object()["message"],
        "model \"m\": loading was cancelled"
    );
    // Nothing loaded; both calls' settings dropped.
    assert_eq!(
        models.state("m").map(|(state, _)| state),
        Some(State::Unloaded)
    );
    assert_eq!(batch(&models), Some(64));
}

#[tokio::test]
async fn s10_7_s10_6_a_call_that_would_restart_a_model_answering_is_refused_and_keeps_nothing() {
    use crate::llama::models::{Fields, FileFacts, Listing, Upstream};
    let models = Models::new(["m".to_owned()], 0);
    let loads = loads(&models);
    loads.program_found(Ok(PathBuf::from("llama-server")));
    let entry = LocalModel {
        name: "m".to_owned(),
        source: "C:/missing/m.gguf".to_owned(),
        n_batch: Some(64),
        ..LocalModel::default()
    };
    models.launched("m", &entry);
    let listing = Listing {
        context: Some(4096),
        thinking: crate::llama::template_check::Thinking::Never,
        own_limit: None,
        fields: Fields::of(&entry, false),
        file: FileFacts::default(),
    };
    let upstream = Upstream {
        port: 4321,
        key: "server-key".to_owned(),
        template: None,
        words: crate::llama::words::Cell::default(),
    };
    assert!(models.ready("m", listing, upstream));
    let answering = models.request("m");
    // Its start would differ: refused, nothing stopped or kept.
    let refused = loads
        .load_calling(
            "m",
            (false, Whose::Nobody),
            (call(&json!({ "model": "m", "n_batch": 128 })), false),
        )
        .await
        .unwrap_err();
    assert_eq!(refused.status(), StatusCode::CONFLICT);
    assert_eq!(refused.code(), "model_busy");
    assert_eq!(batch(&models), Some(64));
    assert_eq!(
        models.state("m").map(|(state, _)| state),
        Some(State::Ready)
    );
    // The same start: answered at once, even while it answers.
    let same = loads
        .load_calling(
            "m",
            (false, Whose::Nobody),
            (call(&json!({ "model": "m" })), false),
        )
        .await
        .unwrap();
    assert_eq!(same.name, "m");
    drop(answering);
}

#[test]
fn s12_11_s12_12_load_route_reads_and_checks_cards() {
    let parsed = call(&json!({
        "model": "m",
        "gpus": [1, 0],
        "tensor_split": [3, 1.5],
    }));
    assert!(parsed.problems.is_empty(), "{:?}", parsed.problems);
    assert!(
        parsed.card_problems.is_empty(),
        "{:?}",
        parsed.card_problems
    );
    let given = parsed.given.unwrap();
    assert_eq!(given.gpus, Some(vec![1, 0]));
    assert_eq!(given.tensor_split, Some(vec![3.0, 1.5]));

    // Empty `gpus` is given, so it clears the remembered choice.
    let cleared = call(&json!({ "model": "m", "gpus": [] }));
    assert!(cleared.problems.is_empty());
    assert!(cleared.card_problems.is_empty());
    assert_eq!(cleared.given.unwrap().gpus, Some(vec![]));

    for (body, want) in [
        (
            json!({ "model": "m", "gpus": 1 }),
            "`gpus` must be a list of whole numbers",
        ),
        (
            json!({ "model": "m", "gpus": [1.5] }),
            "`gpus` must be a list of whole numbers",
        ),
        (
            json!({ "model": "m", "tensor_split": "3" }),
            "`tensor_split` must be a list of numbers",
        ),
        (
            json!({ "model": "m", "tensor_split": [3, "1"] }),
            "`tensor_split` must be a list of numbers",
        ),
        (
            json!({ "model": "m", "tensor_split": [0, 0] }),
            "tensor_split must have a positive total",
        ),
        (
            json!({ "model": "m", "gpus": [0, 1], "tensor_split": [3] }),
            "tensor_split must have one entry per GPU in gpus (2)",
        ),
    ] {
        let call = call(&body);
        assert!(call.problems.is_empty(), "{body}");
        assert_eq!(call.card_problems, [want.to_owned()], "{body}");
    }
    // Duplicate and negative numbers are kept for the checks against the
    // cards (S-12.13).
    for (body, gpus) in [
        (json!({ "model": "m", "gpus": [0, 0] }), vec![0, 0]),
        (json!({ "model": "m", "gpus": [-1] }), vec![-1]),
    ] {
        let call = call(&body);
        assert!(call.problems.is_empty(), "{body}");
        assert!(call.card_problems.is_empty(), "{body}");
        assert_eq!(call.given.unwrap().gpus, Some(gpus), "{body}");
    }
}

#[tokio::test]
async fn s12_12_a_load_route_call_with_bad_cards_answers_invalid_gpus_and_changes_nothing() {
    let models = Models::new(["m".to_owned()], 0);
    let loads = loads(&models);
    // The build is not Vulkan and no card is detected, so S-12.13's
    // duplicate and negative messages name an empty parent-visible list.
    loads.program_found(Ok(PathBuf::from("missing-card-check/llama-server")));
    let earlier = models.called(
        "m",
        GpuLayers::Layers(2),
        Some(Given {
            gpus: Some(vec![1]),
            tensor_split: Some(vec![1.0]),
            ..Given::default()
        }),
    );
    earlier.end(true);
    for (body, want) in [
        (
            json!({ "model": "m", "gpus": [0, 0], "tensor_split": [1, 1] }),
            "Invalid gpus [0, 0]: duplicate GPU IDs are not allowed. Parent-visible GPUs: []",
        ),
        (
            json!({ "model": "m", "gpus": [-1], "tensor_split": [1] }),
            "Invalid gpus [-1]: GPU IDs must be non-negative. Rejected IDs: [-1]. Parent-visible GPUs: []",
        ),
        (
            json!({ "model": "m", "tensor_split": [0, 0] }),
            "tensor_split must have a positive total",
        ),
        (
            json!({ "model": "m", "gpus": [0, 1], "tensor_split": [3] }),
            "tensor_split must have one entry per GPU in gpus (2)",
        ),
    ] {
        let refused = loads
            .load_calling("m", (false, Whose::Nobody), (call(&body), false))
            .await
            .unwrap_err();
        assert_eq!(refused.status(), StatusCode::BAD_REQUEST, "{body}");
        assert_eq!(
            refused.object(),
            json!({
                "message": want,
                "type": "invalid_request_error",
                "code": "invalid_gpus",
            }),
            "{body}"
        );
        // Nothing stopped, loaded or remembered.
        assert_eq!(
            models.state("m").map(|(state, _)| state),
            Some(State::Unloaded)
        );
        let effective = models.in_effect("m", LocalModel::default());
        assert_eq!(effective.gpu_layers, GpuLayers::Layers(2));
        assert_eq!(effective.gpus, vec![1]);
        assert_eq!(effective.tensor_split, Some(vec![1.0]));
    }
}

#[tokio::test]
async fn s12_12_an_effective_count_mismatch_is_invalid_gpus() {
    let models = Models::new(["m".to_owned()], 0);
    let entry = LocalModel {
        name: "m".to_owned(),
        source: "C:/missing/m.gguf".to_owned(),
        gpus: vec![0, 1],
        ..LocalModel::default()
    };
    let library = Arc::new(
        crate::library::Library::new(PathBuf::new(), vec![entry], models.clone()).unwrap(),
    );
    let loads = Arc::new(Loads::for_tests(models.clone(), library));
    // The entry names two cards; a call gives tensor_split with one entry.
    let refused = loads
        .load_calling(
            "m",
            (false, Whose::Nobody),
            (call(&json!({ "model": "m", "tensor_split": [3] })), false),
        )
        .await
        .unwrap_err();
    assert_eq!(
        refused.object(),
        json!({
            "message": "tensor_split must have one entry per GPU in gpus (2)",
            "type": "invalid_request_error",
            "code": "invalid_gpus",
        })
    );
    let earlier = models.called(
        "m",
        GpuLayers::Auto,
        Some(Given {
            gpus: Some(vec![0, 1]),
            ..Given::default()
        }),
    );
    earlier.end(true);
    // A later call giving only tensor_split leaves the remembered gpus.
    let refused = loads
        .load_calling(
            "m",
            (false, Whose::Nobody),
            (call(&json!({ "model": "m", "tensor_split": [3] })), false),
        )
        .await
        .unwrap_err();
    assert_eq!(
        refused.object(),
        json!({
            "message": "tensor_split must have one entry per GPU in gpus (2)",
            "type": "invalid_request_error",
            "code": "invalid_gpus",
        })
    );
    // A route call's refusal leaves the model's state unchanged (S-10.28).
    assert_eq!(
        models.state("m").map(|(state, _)| state),
        Some(State::Unloaded)
    );
}

#[tokio::test]
async fn s10_6_s12_11_a_call_replaces_the_previous_calls_card_settings() {
    let models = Models::new(["m".to_owned()], 0);
    let entry = LocalModel {
        name: "m".to_owned(),
        source: "C:/missing/m.gguf".to_owned(),
        gpus: vec![0, 1],
        ..LocalModel::default()
    };
    let library = Arc::new(
        crate::library::Library::new(PathBuf::new(), vec![entry], models.clone()).unwrap(),
    );
    let loads = Arc::new(Loads::for_tests(models.clone(), library));
    loads.program_found(Err("no llama-server was found".to_owned()));
    // The first successful call chose card 0 with a split.
    let earlier = models.called(
        "m",
        GpuLayers::Auto,
        Some(Given {
            gpus: Some(vec![0]),
            tensor_split: Some(vec![3.0]),
            ..Given::default()
        }),
    );
    earlier.end(true);
    // The next call gives only cards: the old split is gone, so the call
    // gets past the card check and fails only when the program is missing.
    let failed = loads
        .load_calling(
            "m",
            (false, Whose::Nobody),
            (call(&json!({ "model": "m", "gpus": [0, 1] })), false),
        )
        .await
        .unwrap_err();
    assert_eq!(failed.code(), "model_load_failed");
    // A failed call changes nothing: the first call's settings are back.
    let effective = models.in_effect(
        "m",
        LocalModel {
            gpus: vec![0, 1],
            ..LocalModel::default()
        },
    );
    assert_eq!(effective.gpus, vec![0]);
    assert_eq!(effective.tensor_split, Some(vec![3.0]));

    // Reverse: a call giving only a split, then a call giving only cards.
    let models = Models::new(["n".to_owned()], 0);
    let entry = LocalModel {
        name: "n".to_owned(),
        source: "C:/missing/n.gguf".to_owned(),
        gpus: vec![0, 1],
        ..LocalModel::default()
    };
    let library = Arc::new(
        crate::library::Library::new(PathBuf::new(), vec![entry], models.clone()).unwrap(),
    );
    let loads = Arc::new(Loads::for_tests(models.clone(), library));
    loads.program_found(Err("no llama-server was found".to_owned()));
    let earlier = models.called(
        "n",
        GpuLayers::Auto,
        Some(Given {
            tensor_split: Some(vec![3.0, 1.0]),
            ..Given::default()
        }),
    );
    earlier.end(true);
    let failed = loads
        .load_calling(
            "n",
            (false, Whose::Nobody),
            (call(&json!({ "model": "n", "gpus": [0] })), false),
        )
        .await
        .unwrap_err();
    assert_eq!(failed.code(), "model_load_failed");
}

#[tokio::test]
async fn s12_13_a_request_load_with_an_invalid_effective_choice_fails_the_model() {
    let models = Models::new(["m".to_owned()], 0);
    let entry = LocalModel {
        name: "m".to_owned(),
        source: "C:/missing/m.gguf".to_owned(),
        gpus: vec![0],
        ..LocalModel::default()
    };
    let library = Arc::new(
        crate::library::Library::new(PathBuf::new(), vec![entry], models.clone()).unwrap(),
    );
    // A successful load route call remembered a split for the one card.
    let earlier = models.called(
        "m",
        GpuLayers::Auto,
        Some(Given {
            tensor_split: Some(vec![3.0]),
            ..Given::default()
        }),
    );
    earlier.end(true);
    // An apply now chooses two cards; the remembered split no longer matches.
    library.set_local_models(vec![LocalModel {
        name: "m".to_owned(),
        source: "C:/missing/m.gguf".to_owned(),
        gpus: vec![0, 1],
        ..LocalModel::default()
    }]);
    let loads = Arc::new(Loads::for_tests(models.clone(), library));
    let refused = loads
        .load_noting("m", (false, Whose::Nobody), &|| {})
        .await
        .unwrap_err();
    let message = "tensor_split must have one entry per GPU in gpus (2)";
    assert_eq!(refused.status(), StatusCode::BAD_REQUEST);
    assert_eq!(
        refused.object(),
        json!({
            "message": message,
            "type": "invalid_request_error",
            "code": "invalid_gpus",
        })
    );
    assert_eq!(
        models.state("m"),
        Some((State::Failed, Some(message.to_owned())))
    );
}

#[tokio::test]
async fn s12_13_a_waiting_request_load_rechecks_a_changed_card_choice() {
    let models = Models::new(["m".to_owned()], 0);
    let entry = LocalModel {
        name: "m".to_owned(),
        source: "C:/missing/m.gguf".to_owned(),
        ..LocalModel::default()
    };
    let library = Arc::new(
        crate::library::Library::new(PathBuf::new(), vec![entry], models.clone()).unwrap(),
    );
    let loads = Arc::new(Loads::for_tests(models.clone(), library.clone()));
    loads.program_found(Ok(PathBuf::from("missing-card-check/llama-server")));
    // Another load of the model is running: this request load waits for it.
    assert!(models.try_begin("m", State::Loading));
    let load = tokio::spawn({
        let loads = Arc::clone(&loads);
        async move { loads.load_noting("m", (false, Whose::Nobody), &|| {}).await }
    });
    tokio::time::sleep(std::time::Duration::from_millis(200)).await;
    // An apply now chooses duplicate cards while the load waits.
    library.set_local_models(vec![LocalModel {
        name: "m".to_owned(),
        source: "C:/missing/m.gguf".to_owned(),
        gpus: vec![0, 0],
        ..LocalModel::default()
    }]);
    models.cancelled("m", false);
    let refused = load.await.unwrap().unwrap_err();
    let message = "Invalid gpus [0, 0]: duplicate GPU IDs are not allowed. Parent-visible GPUs: []";
    assert_eq!(refused.status(), StatusCode::BAD_REQUEST);
    assert_eq!(
        refused.object(),
        json!({
            "message": message,
            "type": "invalid_request_error",
            "code": "invalid_gpus",
        })
    );
    assert_eq!(
        models.state("m"),
        Some((State::Failed, Some(message.to_owned())))
    );
}

#[tokio::test]
async fn s12_13_validate_skips_the_card_check_without_a_program() {
    let models = Models::new(["m".to_owned()], 0);
    let loads = loads(&models);
    loads.program_found(Err("no llama-server was found".to_owned()));
    let effective = LocalModel::default();
    for body in [
        json!({"model": "m", "gpus": [0]}),
        json!({"model": "m", "tensor_split": [1.0]}),
    ] {
        loads
            .check_validate_cards(&effective, body.as_object().unwrap())
            .await
            .unwrap();
    }
    for (body, message) in [
        (
            json!({"model": "m", "gpus": [0, 0]}),
            "Invalid gpus [0, 0]: duplicate GPU IDs are not allowed.",
        ),
        (
            json!({"model": "m", "gpus": [-1]}),
            "Invalid gpus [-1]: GPU IDs must be non-negative. Rejected IDs: [-1].",
        ),
    ] {
        let refused = loads
            .check_validate_cards(&effective, body.as_object().unwrap())
            .await
            .unwrap_err();
        assert_eq!(
            refused.object(),
            json!({
                "message": message,
                "type": "invalid_request_error",
                "code": "invalid_gpus",
            })
        );
    }
}

#[tokio::test]
async fn s12_13_a_request_load_with_duplicate_or_negative_gpus_fails_the_model() {
    for (gpus, message) in [
        (
            vec![0, 0],
            "Invalid gpus [0, 0]: duplicate GPU IDs are not allowed. Parent-visible GPUs: []",
        ),
        (
            vec![-1],
            "Invalid gpus [-1]: GPU IDs must be non-negative. Rejected IDs: [-1]. Parent-visible GPUs: []",
        ),
    ] {
        let models = Models::new(["m".to_owned()], 0);
        let entry = LocalModel {
            name: "m".to_owned(),
            source: "C:/missing/m.gguf".to_owned(),
            gpus,
            ..LocalModel::default()
        };
        let library = Arc::new(
            crate::library::Library::new(PathBuf::new(), vec![entry], models.clone()).unwrap(),
        );
        let loads = Arc::new(Loads::for_tests(models.clone(), library));
        loads.program_found(Ok(PathBuf::from("missing-card-check/llama-server")));
        let refused = loads
            .load_noting("m", (false, Whose::Nobody), &|| {})
            .await
            .unwrap_err();
        assert_eq!(refused.status(), StatusCode::BAD_REQUEST, "{message}");
        assert_eq!(
            refused.object(),
            json!({
                "message": message,
                "type": "invalid_request_error",
                "code": "invalid_gpus",
            }),
            "{message}"
        );
        assert_eq!(
            models.state("m"),
            Some((State::Failed, Some(message.to_owned()))),
            "{message}"
        );
    }
}
