//! Making room and several models side by side, from outside
//! (milestone 24.3, feature 11): `[local] max_loaded_models` (S-10.11),
//! `co_residency` with `keep_loaded` (S-10.12), `evicted` in the load
//! route's answer (S-10.5), the list holding what is loaded (S-9.1, S-9.5)
//! and the start-up profile naming more models than the limit (S-10.32).

use std::fmt::Write as _;
use std::fs;

use gateway_conformance::discovery::{Discovery, settings_path};
use gateway_fakes::llama::{self, Control, Hold, Reply, Start};
use serde_json::{Value, json};

use super::loads::{call, load, send, with_other};
use super::tests::{NAME, Setup, finish, launch, wait_for_list, wait_until};

/// A second profile model of `with_other`'s, and the one outside it.
const SECOND: &str = "second";
const OTHER: &str = "other";

/// The settings with `lines` under `[local]`.
pub(super) fn local(setup: &Setup, lines: &str) {
    let settings = settings_path(&setup.home);
    let mut text = fs::read_to_string(&settings).unwrap();
    write!(text, "\n[local]\n{lines}\n").unwrap();
    fs::write(&settings, text).unwrap();
}

/// A chat to `model` that is answered.
fn chat(found: &Discovery, model: &str) {
    let body = json!({"model": model, "messages": [{"role": "user", "content": "hi"}]});
    let answer = send(
        found,
        "/v1/chat/completions",
        &[&found.bearer()],
        &body.to_string(),
    );
    assert_eq!(answer.status, 200, "{}", answer.text());
}

/// The load route with `body`.
fn load_with(found: &Discovery, body: &Value) -> (u16, Value) {
    call(found, "/admin/load-model", body)
}

#[test]
fn s10_11_s10_5_s9_5_s10_32_a_limit_of_two_keeps_two_and_the_least_recently_used_gives_way() {
    let setup = with_other(
        "room_limit_two",
        &Control::default(),
        &[(NAME, ""), (SECOND, "")],
    );
    local(&setup, "max_loaded_models = 2");
    let (gateway, found) = launch(&setup);
    // The profile names two: both load at start (S-10.32).
    wait_for_list(&found, &[NAME, SECOND]);
    // NAME is used after SECOND was loaded, so SECOND is the one to go.
    chat(&found, NAME);
    let (status, loaded) = load(&found, OTHER);
    assert_eq!(status, 200, "{loaded}");
    assert_eq!(loaded["evicted"], json!([SECOND]));
    // The list holds the two loaded now (S-9.5).
    wait_for_list(&found, &[NAME, OTHER]);
    // Loading one that is ready evicts nothing.
    let (status, again) = load(&found, OTHER);
    assert_eq!((status, &again["evicted"]), (200, &json!([])));
    finish(setup, gateway);
}

#[test]
fn s10_11_s2_23_a_limit_of_zero_is_no_limit() {
    let setup = with_other(
        "room_limit_zero",
        &Control::default(),
        &[(NAME, ""), (SECOND, "")],
    );
    local(&setup, "max_loaded_models = 0");
    let (gateway, found) = launch(&setup);
    wait_for_list(&found, &[NAME, SECOND]);
    let (status, loaded) = load(&found, OTHER);
    assert_eq!((status, &loaded["evicted"]), (200, &json!([])), "{loaded}");
    wait_for_list(&found, &[NAME, SECOND, OTHER]);
    finish(setup, gateway);
}

#[test]
fn s10_12_s10_5_fit_unloads_the_others_unless_the_load_keeps_them() {
    let setup = with_other(
        "room_fit_keep",
        &Control::default(),
        &[(NAME, ""), (SECOND, "")],
    );
    local(&setup, "max_loaded_models = 0\nco_residency = \"fit\"");
    let (gateway, found) = launch(&setup);
    wait_for_list(&found, &[NAME, SECOND]);
    // Asked to keep them (the card cannot be measured: no more is done).
    let (status, kept) = load_with(&found, &json!({"model": OTHER, "keep_loaded": true}));
    assert_eq!((status, &kept["evicted"]), (200, &json!([])), "{kept}");
    wait_for_list(&found, &[NAME, SECOND, OTHER]);
    // Not asked: every other loaded model goes (S-10.12 step 2).
    let (status, fresh) = load_with(&found, &json!({"model": OTHER, "reload": true}));
    assert_eq!(status, 200, "{fresh}");
    assert_eq!(fresh["evicted"], json!([NAME, SECOND]));
    wait_for_list(&found, &[OTHER]);
    // `allow_partial_fit` ends the steps early, still not asked to keep.
    let (status, _) = load_with(
        &found,
        &json!({"model": NAME, "keep_loaded": true, "allow_partial_fit": true}),
    );
    assert_eq!(status, 200);
    wait_for_list(&found, &[NAME, OTHER]);
    finish(setup, gateway);
}

#[test]
fn s10_12_co_residency_off_ignores_keep_loaded() {
    let setup = with_other("room_off", &Control::default(), &[(NAME, "")]);
    let (gateway, found) = launch(&setup);
    wait_for_list(&found, &[NAME]);
    let (status, loaded) = load_with(&found, &json!({"model": OTHER, "keep_loaded": true}));
    assert_eq!(status, 200, "{loaded}");
    assert_eq!(loaded["evicted"], json!([NAME]), "the limit of 1 decides");
    finish(setup, gateway);
}

#[test]
fn s10_5_s10_12_keep_loaded_and_allow_partial_fit_must_be_true_or_false() {
    let setup = with_other("room_flags", &Control::default(), &[(NAME, "")]);
    let (gateway, found) = launch(&setup);
    wait_for_list(&found, &[NAME]);
    for flag in ["keep_loaded", "allow_partial_fit"] {
        let (status, body) = load_with(&found, &json!({"model": OTHER, flag: "yes"}));
        assert_eq!(status, 400, "{flag}: {body}");
    }
    // Nothing was unloaded by the refused calls.
    wait_for_list(&found, &[NAME]);
    finish(setup, gateway);
}

#[test]
fn s10_7_s10_8_s10_11_a_model_answering_is_skipped_for_room_and_all_busy_gives_503() {
    let control = Control::every_start(Start {
        reply: Reply {
            hold: Some(Hold::BeforeHeaders),
            ..Reply::default()
        },
        ..Start::default()
    });
    let setup = with_other("room_busy", &control, &[(NAME, ""), (SECOND, "")]);
    local(&setup, "max_loaded_models = 2");
    let (gateway, found) = launch(&setup);
    wait_for_list(&found, &[NAME, SECOND]);
    // A reply held open on `NAME`: it is answering, so it is never chosen.
    let first = held_chat(&found, NAME);
    wait_for_chats(&setup, 1);
    let (status, loaded) = load(&found, OTHER);
    assert_eq!(status, 200, "{loaded}");
    assert_eq!(loaded["evicted"], json!([SECOND]), "{loaded}");
    // Both models now loaded are answering: no room can be made.
    let second = held_chat(&found, OTHER);
    wait_for_chats(&setup, 2);
    let answer = send(
        &found,
        "/admin/load-model",
        &[&found.bearer()],
        &json!({"model": SECOND}).to_string(),
    );
    assert_eq!(answer.status, 503, "{}", answer.text());
    assert_eq!(answer.header("retry-after"), Some("5"));
    let error = &answer.json().unwrap()["error"];
    assert_eq!(error["code"], "model_busy");
    assert_eq!(
        error["message"],
        "cannot load `second`: 2 model(s) may be loaded at once and all are busy; try again shortly"
    );
    // Nothing was unloaded by the refused call.
    wait_for_list(&found, &[NAME, OTHER]);
    llama::release(&setup.state).unwrap();
    let _ = (first.join(), second.join());
    finish(setup, gateway);
}

/// A chat to `model` that the fake holds open, on a thread of its own.
pub(super) fn held_chat(found: &Discovery, model: &str) -> std::thread::JoinHandle<u16> {
    let caller = found.clone();
    let body = json!({"model": model, "messages": [{"role": "user", "content": "hi"}]}).to_string();
    std::thread::spawn(move || {
        send(&caller, "/v1/chat/completions", &[&caller.bearer()], &body).status
    })
}

/// Waits until the fake has received `count` chats.
pub(super) fn wait_for_chats(setup: &Setup, count: usize) {
    wait_until("the chats at the model servers", || {
        let chats = llama::requests(&setup.state)
            .unwrap_or_default()
            .iter()
            .filter(|request| request.path() == "/v1/chat/completions")
            .count();
        (chats >= count).then_some(())
    });
}
