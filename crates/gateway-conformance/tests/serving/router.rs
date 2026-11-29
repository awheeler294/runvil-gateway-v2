//! llama-server's router routes from outside (S-4.13), and the models
//! `/health` names (S-4.15): `GET /models` lists every local model by its
//! public name with its state; `POST /models/load` and `/models/unload`
//! load and unload as the Gateway's own routes do, take a location code
//! back (S-3.11) and answer the public name; a model whose server died is
//! started again by the load (S-1.17), and an unload cancels a load in
//! progress (S-10.9).

use std::fs;
use std::time::{Duration, Instant};

use gateway_conformance::TestHome;
use gateway_conformance::http::{post, request};
use gateway_fakes::llama::{Control, Start};
use serde_json::{Value, json};

use super::setup::{Setup, error};

const NAME: &str = "tiny";

/// A configured model never loaded, before the profile's.
const IDLE: &str = "[[local_model]]\nname = \"idle\"\nsource = \"org/idle-GGUF:Q4_K_M\"\n";

/// The public name of the file put into the models folder by hand.
const HAND: &str = "Hand-Q4_K_M";

/// Puts [`HAND`]'s file into the test home's models folder.
fn hand_file(home: &TestHome) {
    let models = home.home().join(".runvil").join("models");
    fs::create_dir_all(&models).unwrap();
    fs::write(models.join(format!("{HAND}.gguf")), b"GGUF for the fake").unwrap();
}

/// The Gateway with `idle`, the loaded `tiny` and the hand-put file.
fn setup(test: &str) -> Setup {
    Setup::prepared(test, &Control::default(), &[NAME], IDLE, hand_file)
}

/// The rows of `GET /models`, without a key, as `(id, value)`.
fn router_rows(setup: &Setup) -> Vec<(String, String)> {
    let answer = setup.get("/models", false);
    assert_eq!(answer.status, 200, "{}", answer.text());
    assert!(answer.header("content-length").is_some());
    let list = answer.json().unwrap();
    assert_eq!(list["object"], "list");
    list["data"]
        .as_array()
        .unwrap()
        .iter()
        .map(|row| {
            assert_eq!(row["object"], "model");
            (
                row["id"].as_str().unwrap().to_owned(),
                row["status"]["value"].as_str().unwrap().to_owned(),
            )
        })
        .collect()
}

fn rows(list: &[(&str, &str)]) -> Vec<(String, String)> {
    list.iter()
        .map(|(id, value)| ((*id).to_owned(), (*value).to_owned()))
        .collect()
}

/// The hand-put file's location code, as the library gives it to the key.
fn hand_code(setup: &Setup) -> String {
    let library = setup.get("/admin/library", true).json().unwrap();
    library["models"]
        .as_array()
        .unwrap()
        .iter()
        .find(|row| row["title"] == HAND)
        .and_then(|row| row["name"].as_str())
        .unwrap()
        .to_owned()
}

/// `/health`'s `models`, without a key.
fn health_models(setup: &Setup) -> Value {
    let answer = setup.get("/health", false);
    assert_eq!(answer.status, 200);
    answer.json().unwrap()["models"].clone()
}

#[test]
fn s4_13_s4_15_get_models_and_health_list_the_local_models_with_their_states() {
    let setup = setup("s4_13_s4_15_get_models_and_health_list_the_local_models_with_their_states");
    // The library has looked at the disk once (the hand-put file).
    assert!(hand_code(&setup).starts_with("loc:"));
    assert_eq!(
        router_rows(&setup),
        rows(&[("idle", "unloaded"), (NAME, "loaded"), (HAND, "unloaded")])
    );
    // `/health`: the entries in the file's order, then the others not
    // unloaded (none).
    assert_eq!(
        health_models(&setup),
        json!([{"id": "idle", "state": "unloaded"}, {"id": NAME, "state": "ready"}])
    );
    let health = setup.get("/health", false).json().unwrap();
    assert!(
        health["hf_relay"]
            .as_str()
            .unwrap()
            .starts_with("/admin/hf/relay/"),
        "{health}"
    );
    // Another site's page is refused (S-3.18).
    let port = setup.found.port;
    for path in ["/models", "/health"] {
        let answer = request(port, "GET", path, &["Origin: https://evil.example"]).unwrap();
        assert_eq!(answer.status, 403, "{path}");
    }
    setup.finish();
}

#[test]
fn s4_13_s3_11_s10_5_s10_8_load_and_unload_answer_the_public_name() {
    let setup = setup("s4_13_s3_11_s10_5_s10_8_load_and_unload_answer_the_public_name");
    let code = hand_code(&setup);
    // Keyless: refused before anything is read (S-3.6).
    for path in ["/models/load", "/models/unload"] {
        let answer = setup.post(path, &json!({"model": NAME}).to_string(), false);
        assert_eq!(answer.status, 401, "{path}");
    }
    let unloaded = setup.post("/models/unload", &json!({"model": NAME}).to_string(), true);
    assert_eq!(unloaded.status, 200, "{}", unloaded.text());
    assert_eq!(
        unloaded.json().unwrap(),
        json!({"success": true, "model": NAME})
    );
    // By its location code; only `model` is read, so `reload` is ignored.
    let body = json!({"model": code, "reload": "yes"}).to_string();
    let loaded = setup.post("/models/load", &body, true);
    assert_eq!(loaded.status, 200, "{}", loaded.text());
    assert_eq!(
        loaded.json().unwrap(),
        json!({"success": true, "model": HAND})
    );
    assert_eq!(
        router_rows(&setup),
        rows(&[("idle", "unloaded"), (NAME, "unloaded"), (HAND, "loaded")])
    );
    assert_eq!(
        health_models(&setup),
        json!([
            {"id": "idle", "state": "unloaded"},
            {"id": NAME, "state": "unloaded"},
            {"id": HAND, "state": "ready"},
        ])
    );
    let unloaded = setup.post("/models/unload", &json!({"model": code}).to_string(), true);
    assert_eq!(
        unloaded.json().unwrap(),
        json!({"success": true, "model": HAND})
    );
    // The load and unload routes' own errors.
    let missing = setup.post("/models/load", r#"{"model": "nope"}"#, true);
    assert_eq!(
        error(&missing),
        (
            404,
            "model_not_found".to_owned(),
            "The model `nope` does not exist.".to_owned()
        )
    );
    let malformed = setup.post("/models/unload", r#"{"model": "tiny", "force": 1}"#, true);
    assert_eq!(
        error(&malformed),
        (
            400,
            "malformed_request".to_owned(),
            "`force` must be true or false".to_owned()
        )
    );
    setup.finish();
}

#[test]
fn s4_13_s1_17_loading_a_model_whose_server_died_starts_it_again() {
    // The fake's first start exits soon after it is ready.
    let control = Control {
        starts: vec![
            Start {
                exit_after_ready_ms: Some(1500),
                ..Start::default()
            },
            Start::default(),
        ],
        ..Control::default()
    };
    let setup = Setup::new(
        "s4_13_s1_17_loading_a_model_whose_server_died_starts_it_again",
        &control,
        &[NAME],
        "",
    );
    let started = Instant::now();
    while router_rows(&setup) != rows(&[(NAME, "failed")]) {
        assert!(started.elapsed() < Duration::from_secs(30), "never failed");
        std::thread::sleep(Duration::from_millis(50));
    }
    let loaded = setup.post("/models/load", &json!({"model": NAME}).to_string(), true);
    assert_eq!(loaded.status, 200, "{}", loaded.text());
    assert_eq!(
        loaded.json().unwrap(),
        json!({"success": true, "model": NAME})
    );
    assert_eq!(router_rows(&setup), rows(&[(NAME, "loaded")]));
    assert_eq!(setup.starts(), 2);
    setup.finish();
}

#[test]
fn s4_13_s10_9_unloading_through_the_router_cancels_a_load_in_progress() {
    // The second start (the hand-put file) stays loading until released.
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
    let setup = Setup::prepared(
        "s4_13_s10_9_unloading_through_the_router_cancels_a_load_in_progress",
        &control,
        &[NAME],
        IDLE,
        hand_file,
    );
    let port = setup.found.port;
    let bearer = setup.found.bearer();
    let body = json!({"model": HAND}).to_string();
    let loading =
        std::thread::spawn(move || post(port, "/models/load", &[&bearer], &body).unwrap());
    let started = Instant::now();
    while !router_rows(&setup).contains(&(HAND.to_owned(), "loading".to_owned()))
        || setup.starts() < 2
    {
        assert!(started.elapsed() < Duration::from_secs(30), "never loading");
        std::thread::sleep(Duration::from_millis(50));
    }
    let unloaded = setup.post("/models/unload", &json!({"model": HAND}).to_string(), true);
    assert_eq!(unloaded.status, 200, "{}", unloaded.text());
    assert_eq!(
        unloaded.json().unwrap(),
        json!({"success": true, "model": HAND})
    );
    // The load call ends as the load route's does (S-10.9, S-10.28).
    let cancelled = loading.join().unwrap();
    assert_eq!(cancelled.status, 503, "{}", cancelled.text());
    assert_eq!(error(&cancelled).1, "load_cancelled");
    assert!(router_rows(&setup).contains(&(HAND.to_owned(), "unloaded".to_owned())));
    setup.finish();
}
