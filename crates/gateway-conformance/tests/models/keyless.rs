//! Programs on this computer without a key (C-10.2, S-3.2), from outside:
//! the Harness client's keyless mode (the one it picks for a loopback
//! address with no key, C-1.6) runs a round and reads the model list, a
//! raw request with no key chats and lists, and a browser's cross-site
//! request still needs the key.

use gateway_conformance::http::{post, request};
use gateway_fakes::llama::Reply;
use harness_gateway_client::{GatewayChat, GatewayEndpoint};
use runvil::model::{CompletionOptions, CompletionResult, Message};
use serde_json::{Value, json};

use super::chat::ready_model;
use super::harness_client::{api_root, round};
use super::tests::{NAME, finish};

#[test]
fn c10_2_c17_1_s3_2_a_program_here_chats_and_lists_without_a_key() {
    let reply = Reply {
        content: "Hello without a key.".to_owned(),
        ..Reply::default()
    };
    let (setup, gateway, found) = ready_model("keyless_round", reply, "");
    let client = GatewayChat::keyless(GatewayEndpoint::new(&api_root(&found)).unwrap());
    let options = CompletionOptions::new(NAME);
    let (completion, _) = round(&client, &[Message::user("Say hello.")], &options);
    assert_eq!(
        completion.unwrap().result(),
        &CompletionResult::Text("Hello without a key.".to_owned())
    );
    let list = request(found.port, "GET", "/v1/models", &[]).unwrap();
    assert_eq!(list.status, 200, "{}", list.text());
    assert_eq!(list.json().unwrap()["data"][0]["id"], NAME);
    let body = json!({"model": NAME, "messages": [{"role": "user", "content": "hi"}]});
    let chat = post(found.port, "/v1/chat/completions", &[], &body.to_string()).unwrap();
    assert_eq!(chat.status, 200, "{}", chat.text());
    // Exact names only, and nothing is fetched (S-3.2).
    let other = json!({"model": "Qwen/Qwen3-4B-GGUF:Q4_K_M", "messages": [{"role": "user", "content": "hi"}]});
    let missing = post(found.port, "/v1/chat/completions", &[], &other.to_string()).unwrap();
    assert_eq!(missing.status, 404, "{}", missing.text());
    // A browser's request from another site still needs the key.
    for (method, path) in [("GET", "/v1/models"), ("POST", "/v1/chat/completions")] {
        let refused = if method == "GET" {
            request(found.port, method, path, &["Sec-Fetch-Site: cross-site"]).unwrap()
        } else {
            post(
                found.port,
                path,
                &["Sec-Fetch-Site: cross-site"],
                &body.to_string(),
            )
            .unwrap()
        };
        assert_eq!(refused.status, 401, "{path}");
        let error: Value = refused.json().unwrap();
        assert_eq!(
            error["error"]["message"],
            "An API key is required: cross-site browser requests need a key."
        );
    }
    finish(setup, gateway);
}
