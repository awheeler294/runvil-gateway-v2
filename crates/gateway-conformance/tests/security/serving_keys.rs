//! Who may call the model server's own routes and the token count (S-3.2,
//! S-3.6, S-4.5, S-4.10 to S-4.12): a program on this computer without a
//! key may count, tokenize and read `/props`, but `/metrics` and `/slots`
//! need the key or the sign-in cookie, checked before any model is chosen.

use super::tests::{cookie, finish, send, start};

#[test]
fn s3_6_s4_12_metrics_and_slots_need_the_key_before_the_model_is_chosen() {
    let (home, gateway, found) =
        start("s3_6_s4_12_metrics_and_slots_need_the_key_before_the_model_is_chosen");
    for path in ["/metrics", "/metrics/", "/slots", "/slots/?model=nope"] {
        let answer = send(&found, "GET", path, &[], None);
        assert_eq!(answer.status, 401, "{path}");
        assert_eq!(answer.header("www-authenticate"), Some("Bearer"));
        assert_eq!(
            answer.json().unwrap()["error"]["message"],
            "This route needs the Gateway's API key: send Authorization: Bearer <key>, or open the Settings page from the tray.",
            "{path}"
        );
        // With the key or the cookie the route runs: no model is loaded.
        let bearer = found.bearer();
        let answer = send(&found, "GET", path, &[&bearer], None);
        assert_ne!(answer.status, 401, "{path}");
        let cookie = cookie(&found);
        let answer = send(
            &found,
            "GET",
            path,
            &[&cookie, "Sec-Fetch-Site: same-origin"],
            None,
        );
        assert_ne!(answer.status, 401, "{path}");
    }
    finish(home, gateway);
}

#[test]
fn s3_2_s4_5_s4_10_s4_11_a_program_here_counts_tokenizes_and_reads_props_without_a_key() {
    let (home, gateway, found) = start(
        "s3_2_s4_5_s4_10_s4_11_a_program_here_counts_tokenizes_and_reads_props_without_a_key",
    );
    let hello = r#"{"messages": [{"role": "user", "content": "Hi"}]}"#;
    for (method, path, body) in [
        ("POST", "/v1/chat/completions/count_tokens", Some(hello)),
        ("POST", "/tokenize", Some(r#"{"content": "hi"}"#)),
        ("POST", "/detokenize", Some(r#"{"tokens": [1]}"#)),
        ("GET", "/props", None),
        ("GET", "/props/", None),
    ] {
        let answer = send(&found, method, path, &[], body);
        // No model here: the route itself answers, never 401.
        assert_ne!(answer.status, 401, "{path}: {}", answer.text());
        assert!(answer.status == 400 || answer.status == 503, "{path}");
        // A browser's request from another site still needs the key.
        let answer = send(&found, method, path, &["Sec-Fetch-Site: cross-site"], body);
        assert_eq!(answer.status, 401, "{path}");
    }
    finish(home, gateway);
}
