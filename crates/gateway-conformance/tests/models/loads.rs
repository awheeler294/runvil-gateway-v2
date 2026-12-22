//! Loading and unloading models while the Gateway runs, from outside:
//! `POST /admin/load-model` (S-10.5), `POST /admin/unload-model` (S-10.8)
//! and `GET /admin/load-progress` (S-10.22), what Workshop's model list
//! shows meanwhile (S-9.1, C-5.1), making room (S-10.11), cancelling a load
//! (S-10.9) and a model answering a request (S-10.10), with the key and
//! with the sign-in cookie (S-3.3, S-3.9, C-8.5).

use std::fmt::Write as _;
use std::fs;
use std::thread;

use gateway_conformance::discovery::{Discovery, settings_path};
use gateway_conformance::http::{RawResponse, post, request, send_post};
use gateway_fakes::llama::{self, Control, Hold, Reply, Start};
use serde_json::{Value, json};

use super::tests::{
    NAME, Setup, finish, get, launch, listening, model_file, runs, setup, toml_path, wait_for_list,
    wait_for_log, wait_for_runs, wait_until, wait_until_closed,
};

/// The model the profile does not load.
const OTHER: &str = "other";

/// A second profile model.
const SECOND: &str = "second";

/// What the fake writes as a model file.
const FILE_BYTES: &[u8] = b"GGUF for the fake";

/// A home whose profile loads `profile` models, with [`OTHER`] beside them
/// and `gone`, whose file is missing; the fake told `control`.
pub(super) fn with_other(name: &str, control: &Control, profile: &[(&str, &str)]) -> Setup {
    let setup = setup(name, control, profile, "");
    let other = model_file(&setup.home, OTHER);
    fs::write(&other, FILE_BYTES).unwrap();
    let gone = setup.home.root().join("gguf").join("gone.gguf");
    let settings = settings_path(&setup.home);
    let mut text = fs::read_to_string(&settings).unwrap();
    write!(
        text,
        "\n[[local_model]]\nname = \"{OTHER}\"\nsource = \"{}\"\n\n\
         [[local_model]]\nname = \"gone\"\nsource = \"{}\"\n",
        toml_path(&other),
        toml_path(&gone)
    )
    .unwrap();
    fs::write(&settings, text).unwrap();
    setup
}

/// `POST path` with `body` and `headers`.
pub(super) fn send(found: &Discovery, path: &str, headers: &[&str], body: &str) -> RawResponse {
    post(found.port, path, headers, body).unwrap()
}

/// `POST path` with the key and `body`: the status and the JSON body.
pub(super) fn call(found: &Discovery, path: &str, body: &Value) -> (u16, Value) {
    let answer = send(found, path, &[&found.bearer()], &body.to_string());
    if answer.status == 200 {
        assert_eq!(answer.header("content-type"), Some("application/json"));
    }
    (answer.status, answer.json().unwrap())
}

pub(super) fn load(found: &Discovery, model: &str) -> (u16, Value) {
    call(found, "/admin/load-model", &json!({"model": model}))
}

pub(super) fn unload(found: &Discovery, model: &str) -> (u16, Value) {
    call(found, "/admin/unload-model", &json!({"model": model}))
}

/// The load progress of `model`, with the key.
fn progress(found: &Discovery, model: &str) -> Value {
    get(found, &format!("/admin/load-progress?model={model}"))
}

/// The sign-in cookie `/auth` sets, as a `Cookie` header.
fn cookie(found: &Discovery) -> String {
    let path = format!("/auth?key={}", found.api_key);
    let answer = request(found.port, "GET", &path, &[]).unwrap();
    assert_eq!(answer.status, 302);
    let set = answer.header("set-cookie").unwrap();
    format!("Cookie: {}", set.split(';').next().unwrap())
}

/// The port of the fake's start number `index`.
fn port_of(setup: &Setup, index: usize) -> u16 {
    runs(setup)[index].args.port.unwrap()
}

#[test]
fn c8_5_s10_5_s10_8_s10_11_s10_22_s10_32_s9_1_loading_a_model_replaces_the_ones_before_and_unloading_removes_it()
 {
    let setup = with_other(
        "loading_replaces",
        &Control::default(),
        &[(NAME, "context = 16384\n"), (SECOND, "")],
    );
    let (gateway, found) = launch(&setup);
    // The start-up profile loads both, more than one at a time (S-10.32).
    wait_for_list(&found, &[NAME, SECOND]);
    let (first, second) = (port_of(&setup, 0), port_of(&setup, 1));

    // Loading another unloads both, least recently used first (S-10.11).
    let (status, loaded) = load(&found, OTHER);
    assert_eq!(status, 200, "{loaded}");
    assert_eq!(
        loaded,
        json!({
            "status": "loaded", "model": OTHER, "evicted": [NAME, SECOND],
            "context": 4096, "max_context": null, "memory_warning": null,
            "fit_retries": [], "cpu_fallback": null,
        })
    );
    assert_eq!(get(&found, "/v1/models")["data"][0]["id"], OTHER);
    wait_for_list(&found, &[OTHER]);
    assert!(!listening(first) && !listening(second));
    let log = wait_for_log(&setup.home, "to make room for \"other\"");
    assert!(
        log.contains("unloading model \"qwen3:test\" to make room"),
        "{log}"
    );

    // Its progress (S-10.22): the file's size, all of it loaded.
    let size = FILE_BYTES.len();
    assert_eq!(
        progress(&found, OTHER),
        json!({
            "model": OTHER, "phase": "ready", "bytes_loaded": size,
            "bytes_total": size, "fraction": 1.0, "error": null,
        })
    );
    // An unloaded model keeps its numbers (S-10.22).
    let unloaded = progress(&found, NAME);
    assert_eq!(unloaded["phase"], "unloaded");
    assert_eq!(unloaded["fraction"], 1.0);

    // Already loaded: answered at once, nothing started (S-10.5).
    let starts = runs(&setup).len();
    let (status, again) = load(&found, OTHER);
    assert_eq!(status, 200, "{again}");
    assert_eq!(again["evicted"], json!([]));
    assert_eq!(runs(&setup).len(), starts);

    // Unloading (S-10.8): out of Workshop's list; a second time is no harm.
    let port = port_of(&setup, starts - 1);
    let (status, body) = unload(&found, OTHER);
    assert_eq!(status, 200, "{body}");
    assert_eq!(
        body,
        json!({"status": "unloaded", "model": OTHER, "was_loaded": true})
    );
    assert_eq!(
        get(&found, "/v1/models"),
        json!({"object": "list", "data": []})
    );
    wait_until_closed(port, std::time::Duration::from_secs(10));
    let (status, body) = unload(&found, OTHER);
    assert_eq!((status, &body["was_loaded"]), (200, &json!(false)));
    let status = get(&found, "/admin/status");
    assert_eq!(status["models"], json!([]));
    assert_eq!(status["loading_models"], json!([]));

    // Loading one back, then the next replaces it with nothing evicted twice.
    let (status, body) = load(&found, NAME);
    assert_eq!((status, &body["evicted"]), (200, &json!([])), "{body}");
    assert_eq!(body["context"], 16384);
    wait_for_list(&found, &[NAME]);
    finish(setup, gateway);
}

#[test]
fn s10_5_s10_8_s10_22_s10_28_s3_3_s3_10_refusals_name_their_reason() {
    let setup = with_other("refusals", &Control::default(), &[(NAME, "")]);
    let (gateway, found) = launch(&setup);
    wait_for_list(&found, &[NAME]);
    let expect = |path: &str, body: &str, status: u16, code: &str, message: &str| {
        let answer = send(&found, path, &[&found.bearer()], body);
        let error = &answer.json().unwrap()["error"];
        assert_eq!(answer.status, status, "{path} {body}: {error}");
        assert_eq!(error["code"], code, "{path} {body}");
        assert_eq!(error["message"], message, "{path} {body}");
    };
    for path in ["/admin/load-model", "/admin/unload-model"] {
        expect(
            path,
            "not json",
            400,
            "malformed_request",
            "expected {\"model\": \"<name>\"}: expected ident at line 1 column 2",
        );
        expect(
            path,
            "{}",
            400,
            "malformed_request",
            "expected {\"model\": \"<name>\"}: `model` is missing",
        );
        expect(
            path,
            "{\"model\": \"nobody\"}",
            404,
            "model_not_found",
            "The model `nobody` does not exist.",
        );
    }
    expect(
        "/admin/load-model",
        "{\"model\": \"other\", \"reload\": 1}",
        400,
        "malformed_request",
        "`reload` must be true or false",
    );
    expect(
        "/admin/unload-model",
        "{\"model\": \"other\", \"force\": \"yes\"}",
        400,
        "malformed_request",
        "`force` must be true or false",
    );
    // A file that is missing (S-1.7, S-10.28): `failed`, its path hidden
    // from the key (S-3.10) and shown to the sign-in cookie. Room is made
    // first, in S-10.5's order, so the loaded model is gone too.
    let gone = toml_path(&setup.home.root().join("gguf").join("gone.gguf"));
    let message = format!("model \"gone\": file not found: {gone}");
    expect(
        "/admin/load-model",
        "{\"model\": \"gone\"}",
        400,
        "model_file_missing",
        &message,
    );
    assert_eq!(
        get(&found, "/v1/models"),
        json!({"object": "list", "data": []})
    );
    let failed = progress(&found, "gone");
    assert_eq!(failed["phase"], "failed");
    assert_eq!(failed["error"], "model \"gone\": file not found: <path>");
    let by_cookie = request(
        found.port,
        "GET",
        "/admin/load-progress?model=gone",
        &[&cookie(&found), "Sec-Fetch-Site: same-origin"],
    )
    .unwrap();
    assert_eq!(by_cookie.json().unwrap()["error"], message);
    let answer = request(
        found.port,
        "GET",
        "/admin/load-progress",
        &[&found.bearer()],
    )
    .unwrap();
    assert_eq!(answer.status, 400);
    assert_eq!(
        answer.json().unwrap()["error"]["message"],
        "`model` is required when more than one model is configured"
    );
    finish(setup, gateway);
}

#[test]
fn s3_3_s3_6_only_the_key_or_the_pages_own_cookie_loads_and_unloads() {
    let setup = with_other("only_key_or_cookie", &Control::default(), &[(NAME, "")]);
    let (gateway, found) = launch(&setup);
    wait_for_list(&found, &[NAME]);
    // Without the key, or with the cookie from another site or without
    // `Sec-Fetch-Site`, nothing is loaded or unloaded (S-3.3, S-3.6).
    let cookie = cookie(&found);
    for headers in [
        vec![],
        vec![cookie.as_str(), "Sec-Fetch-Site: cross-site"],
        vec![cookie.as_str()],
    ] {
        for path in ["/admin/load-model", "/admin/unload-model"] {
            let answer = send(&found, path, &headers, "{\"model\": \"other\"}");
            assert_eq!(answer.status, 401, "{path} {headers:?}");
        }
    }
    for path in ["/admin/load-model", "/admin/unload-model"] {
        let answer = send(
            &found,
            path,
            &[&cookie, "Sec-Fetch-Site: same-origin"],
            &format!("{{\"model\": \"{NAME}\"}}"),
        );
        assert_eq!(answer.status, 200, "{path}");
        assert_eq!(answer.json().unwrap()["model"], NAME);
    }
    finish(setup, gateway);
}

#[test]
fn s10_9_s10_3_s10_23_s9_1_an_unload_cancels_a_load_in_progress() {
    let control = Control {
        starts: vec![
            Start::default(),
            Start {
                load_until_released: true,
                ..Start::default()
            },
        ],
        ..Control::default()
    };
    let setup = with_other("an_unload_cancels", &control, &[(NAME, "")]);
    let (gateway, found) = launch(&setup);
    wait_for_list(&found, &[NAME]);
    let caller = found.clone();
    let loading = thread::spawn(move || load(&caller, OTHER));
    wait_for_runs(&setup, 2);
    let status = wait_until("the other model loading", || {
        let status = get(&found, "/admin/status");
        (status["loading_models"] == json!([OTHER])).then_some(status)
    });
    assert!(
        status["progress"]["text"]
            .as_str()
            .unwrap()
            .starts_with("Starting other"),
        "{status}"
    );
    // While it loads: not in Workshop's list, and a chat is told to wait.
    assert_eq!(
        get(&found, "/v1/models"),
        json!({"object": "list", "data": []})
    );
    let chat = send(
        &found,
        "/v1/chat/completions",
        &[&found.bearer()],
        "{\"model\": \"other\", \"messages\": [{\"role\": \"user\", \"content\": \"hi\"}]}",
    );
    assert_eq!(chat.status, 503);
    assert_eq!(chat.json().unwrap()["error"]["code"], "model_loading");
    assert_eq!(progress(&found, OTHER)["phase"], "loading");

    let (status, body) = unload(&found, OTHER);
    assert_eq!(status, 200, "{body}");
    // Its half-started model server was running, and was stopped (S-10.8).
    assert_eq!(body["was_loaded"], true);
    let (status, cancelled) = loading.join().unwrap();
    assert_eq!(status, 503, "{cancelled}");
    assert_eq!(cancelled["error"]["code"], "load_cancelled");
    assert_eq!(
        cancelled["error"]["message"],
        "model \"other\": loading was cancelled"
    );
    assert_eq!(progress(&found, OTHER)["phase"], "unloaded");
    wait_until_closed(port_of(&setup, 1), std::time::Duration::from_secs(10));
    assert_eq!(
        get(&found, "/admin/status")["progress"],
        json!({"busy": false, "text": ""})
    );
    finish(setup, gateway);
}

#[test]
fn s10_10_s10_8_s10_11_a_model_answering_a_request_is_kept_unless_forced() {
    let control = Control::every_start(Start {
        reply: Reply {
            hold: Some(Hold::BeforeHeaders),
            ..Reply::default()
        },
        ..Start::default()
    });
    let setup = with_other("answering_is_kept", &control, &[(NAME, "")]);
    let (gateway, found) = launch(&setup);
    wait_for_list(&found, &[NAME]);
    let caller = found.clone();
    let chat = thread::spawn(move || {
        send(
            &caller,
            "/v1/chat/completions",
            &[&caller.bearer()],
            &format!("{{\"model\": \"{NAME}\", \"messages\": [{{\"role\": \"user\", \"content\": \"hi\"}}]}}"),
        )
        .status
    });
    wait_until("the chat at the model server", || {
        llama::requests(&setup.state)
            .unwrap_or_default()
            .iter()
            .any(|request| request.path() == "/v1/chat/completions")
            .then_some(())
    });
    let (status, busy) = unload(&found, NAME);
    assert_eq!(status, 409, "{busy}");
    assert_eq!(busy["error"]["code"], "model_busy");
    assert_eq!(
        busy["error"]["message"],
        "`qwen3:test` is answering 1 request(s); wait, or unload with force"
    );
    let answer = send(
        &found,
        "/admin/load-model",
        &[&found.bearer()],
        "{\"model\": \"other\"}",
    );
    assert_eq!(answer.status, 503);
    assert_eq!(answer.header("retry-after"), Some("5"));
    let error = &answer.json().unwrap()["error"];
    assert_eq!(error["code"], "model_busy");
    assert_eq!(
        error["message"],
        "cannot load `other`: 1 model(s) may be loaded at once and all are busy; try again shortly"
    );
    // The refused model went back to `unloaded` (S-10.11).
    assert_eq!(progress(&found, OTHER)["phase"], "unloaded");
    // Once the reply has been sent, the model can go.
    llama::release(&setup.state).unwrap();
    assert_eq!(chat.join().unwrap(), 200);
    let (status, body) = wait_until("the model idle", || {
        let (status, body) = unload(&found, NAME);
        (status != 409).then_some((status, body))
    });
    assert_eq!((status, &body["was_loaded"]), (200, &json!(true)), "{body}");

    // With `force`, a model answering is unloaded all the same.
    fs::remove_file(setup.state.join(llama::RELEASE_FILE)).unwrap();
    let (status, _) = load(&found, NAME);
    assert_eq!(status, 200);
    let caller = found.clone();
    let chat = thread::spawn(move || {
        send(
            &caller,
            "/v1/chat/completions",
            &[&caller.bearer()],
            &format!("{{\"model\": \"{NAME}\", \"messages\": [{{\"role\": \"user\", \"content\": \"hi\"}}]}}"),
        )
        .status
    });
    wait_until("the second chat at the model server", || {
        let chats = llama::requests(&setup.state)
            .unwrap_or_default()
            .iter()
            .filter(|request| request.path() == "/v1/chat/completions")
            .count();
        (chats >= 2).then_some(())
    });
    let (status, body) = call(
        &found,
        "/admin/unload-model",
        &json!({"model": NAME, "force": true}),
    );
    assert_eq!((status, &body["was_loaded"]), (200, &json!(true)), "{body}");
    assert_ne!(chat.join().unwrap(), 200);
    finish(setup, gateway);
}

#[test]
fn s10_5_s10_22_a_load_keeps_going_when_its_caller_goes_away() {
    // OVERNIGHT-DECISIONS.md, entry 14: Workshop's panel stops waiting after
    // 30 seconds, and the page follows the load with its progress.
    let control = Control {
        starts: vec![
            Start::default(),
            Start {
                load_until_released: true,
                ..Start::default()
            },
        ],
        ..Control::default()
    };
    let setup = with_other("caller_goes_away", &control, &[(NAME, "")]);
    let (gateway, found) = launch(&setup);
    wait_for_list(&found, &[NAME]);
    let connection = send_post(
        found.port,
        "/admin/load-model",
        &[&found.bearer()],
        "{\"model\": \"other\"}",
    )
    .unwrap();
    wait_for_runs(&setup, 2);
    wait_until("the other model loading", || {
        (progress(&found, OTHER)["phase"] == "loading").then_some(())
    });
    drop(connection);
    // Long enough for the Gateway to see the caller gone.
    thread::sleep(std::time::Duration::from_millis(500));
    assert_eq!(progress(&found, OTHER)["phase"], "loading");
    llama::release_load(&setup.state).unwrap();
    wait_for_list(&found, &[OTHER]);
    assert_eq!(progress(&found, OTHER)["fraction"], 1.0);
    finish(setup, gateway);
}
