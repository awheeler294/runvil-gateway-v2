//! Proving it's the real server, from outside (S-3.17, S-3.2): a program on
//! this computer sends a challenge with no key, whether "trust programs on
//! this computer" is on or off (the owner's decision 619), and gets
//! HMAC-SHA256 of it keyed with the Gateway's key, with the discovery
//! file's `pid` and `version`. A bad challenge is 400; another website is
//! refused. That another computer gets 403 (S-3.4) is tested inside only:
//! an outside test would listen where other computers can reach it
//! (OVERNIGHT-DECISIONS.md 146).

use std::fs;

use gateway_conformance::discovery::{Discovery, settings_path, start_live};
use gateway_conformance::http::RawResponse;
use gateway_conformance::{GatewayCommand, NO_HF, RunningGateway, TestHome};
use serde_json::{Value, json};

use super::tests::send;

/// RFC 4231's test case 2: the key, the challenge and the proof.
const KEY: &str = "Jefe";
const CHALLENGE: &str = "what do ya want for nothing?";
const PROOF: &str = "5bdcc146bf60754e6a042426089575c75a003f089d2739839dec58b964ec3843";

/// A Gateway whose key is [`KEY`], with `trust_loopback`.
fn start(test: &str, trust_loopback: bool) -> (TestHome, RunningGateway, Discovery) {
    let home = TestHome::new(test).unwrap();
    let path = settings_path(&home);
    fs::create_dir_all(path.parent().unwrap()).unwrap();
    fs::write(
        &path,
        format!(
            "config-version = 0\n\n[server]\nbind = \"127.0.0.1:0\"\napi_key = \"{KEY}\"\n\
             trust_loopback = {trust_loopback}\n\n[hf]\nbase_url = \"{NO_HF}\"\n"
        ),
    )
    .unwrap();
    let (gateway, found) = start_live(&home, GatewayCommand::new(&home)).unwrap();
    (home, gateway, found)
}

/// `POST /admin/identity` with `headers` and `body`.
fn ask(found: &Discovery, headers: &[&str], body: &str) -> RawResponse {
    send(found, "POST", "/admin/identity", headers, Some(body))
}

#[test]
fn s3_17_s3_2_a_program_here_gets_the_proof_without_a_key_whatever_trust_says() {
    for trust in [true, false] {
        let (home, gateway, found) = start("s3_17_a_program_here_gets_the_proof", trust);
        let body = json!({"challenge": CHALLENGE}).to_string();
        for headers in [&[][..], &["Content-Type: application/json"][..]] {
            let answer = ask(&found, headers, &body);
            assert_eq!(answer.status, 200, "{trust}: {}", answer.text());
            assert_eq!(
                answer.json().unwrap(),
                json!({"proof": PROOF, "pid": found.pid, "version": found.version}),
                "{trust}"
            );
        }
        // Another challenge, another proof.
        let other = ask(
            &found,
            &[],
            &json!({"challenge": "x".repeat(16)}).to_string(),
        );
        let other = other.json().unwrap();
        assert_ne!(other["proof"], PROOF);
        assert_eq!(other["proof"].as_str().unwrap().len(), 64);
        gateway.kill().unwrap();
        home.remove().unwrap();
    }
}

#[test]
fn s3_17_s3_1_s3_18_a_wrong_key_or_another_website_is_refused() {
    let (home, gateway, found) = start("s3_17_a_wrong_key_is_refused", true);
    let body = json!({"challenge": CHALLENGE}).to_string();
    let wrong = ask(&found, &["Authorization: Bearer nope"], &body);
    assert_eq!(wrong.status, 401);
    assert_eq!(
        wrong.json().unwrap()["error"]["message"],
        "Incorrect API key provided."
    );
    let right = ask(&found, &[&found.bearer()], &body);
    assert_eq!(right.status, 200);
    let other = ask(&found, &["Origin: http://evil.example"], &body);
    assert_eq!(other.status, 403);
    assert_eq!(other.json().unwrap()["error"]["code"], "origin_not_allowed");
    gateway.kill().unwrap();
    home.remove().unwrap();
}

#[test]
fn s3_17_a_bad_challenge_is_400_malformed_request() {
    let (home, gateway, found) = start("s3_17_a_bad_challenge_is_400", true);
    let bodies: [Value; 5] = [
        json!({}),
        json!({"challenge": "x".repeat(15)}),
        json!({"challenge": "x".repeat(513)}),
        json!({"challenge": 1}),
        json!(["challenge"]),
    ];
    let mut sent: Vec<String> = bodies.iter().map(Value::to_string).collect();
    sent.push("not json".to_owned());
    for body in &sent {
        let answer = ask(&found, &[], body);
        assert_eq!(answer.status, 400, "{body}: {}", answer.text());
        let answer = answer.json().unwrap();
        assert_eq!(answer["error"]["code"], "malformed_request", "{body}");
        assert_eq!(answer["error"]["type"], "invalid_request_error", "{body}");
    }
    gateway.kill().unwrap();
    home.remove().unwrap();
}
