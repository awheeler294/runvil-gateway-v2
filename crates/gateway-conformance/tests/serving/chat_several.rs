//! Several answers to a chat to a local model, from outside (feature 15,
//! milestone 24.17; S-5.27 to S-5.29): the model server is asked once per
//! answer with no `n` and counting seeds, and the reply joins the answers.

use std::collections::BTreeMap;

use gateway_fakes::llama::{BackendError, Control, Start};
use serde_json::{Value, json};

use super::setup::{Setup, error};

const NAME: &str = "tiny";
const ROUTE: &str = "/v1/chat/completions";

#[test]
fn s5_27_s5_28_s5_29_n_answers_come_back_as_one_reply_with_n_choices() {
    let setup = Setup::new("s5_27_to_s5_29_n_answers", &Control::default(), &[NAME], "");
    let body = json!({"model": NAME, "n": 3, "seed": 7,
        "messages": [{"role": "user", "content": "hi"}]});
    let answer = setup.post_whole(ROUTE, &body.to_string(), true);
    assert_eq!(answer.status, 200, "{}", answer.text());
    let reply: Value = answer.json().unwrap();
    let choices = reply["choices"].as_array().unwrap();
    assert_eq!(choices.len(), 3, "{reply}");
    for (index, choice) in choices.iter().enumerate() {
        assert_eq!(choice["index"], index);
    }
    assert!(reply.get("timings").is_none());
    let usage = &reply["usage"];
    assert_eq!(
        usage["total_tokens"].as_u64().unwrap(),
        usage["prompt_tokens"].as_u64().unwrap() + usage["completion_tokens"].as_u64().unwrap()
    );
    let seen: Vec<Value> = setup
        .received(ROUTE)
        .iter()
        .map(|seen| seen.json().unwrap())
        .collect();
    assert_eq!(seen.len(), 3);
    let seeds: Vec<&Value> = seen.iter().map(|sent| &sent["seed"]).collect();
    assert_eq!(seeds, [&json!(7), &json!(8), &json!(9)]);
    assert!(seen.iter().all(|sent| sent.get("n").is_none()));
    assert!(seen.iter().all(|sent| sent["cache_prompt"] == false));
    setup.finish();
}

#[test]
fn s5_30_an_error_to_an_answer_is_the_whole_reply() {
    let control = Control::every_start(Start {
        errors: [(
            ROUTE.to_owned(),
            BackendError::new(500, "server_error", "boom"),
        )]
        .into_iter()
        .collect::<BTreeMap<_, _>>(),
        ..Start::default()
    });
    let setup = Setup::new("s5_30_an_error_answer", &control, &[NAME], "");
    let body = json!({"model": NAME, "n": 2,
        "messages": [{"role": "user", "content": "hi"}]});
    let answer = setup.post_whole(ROUTE, &body.to_string(), true);
    assert_eq!(error(&answer).0, 500);
    assert_eq!(setup.received(ROUTE).len(), 1);
    setup.finish();
}
