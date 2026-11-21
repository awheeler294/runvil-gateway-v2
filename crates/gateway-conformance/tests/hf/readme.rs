//! A repo's model card through the Gateway, checked from outside
//! (`GET /admin/hf/model/{owner}/{name}/readme`, S-17.14, C-8.5): as
//! Markdown, cut at 1 MiB, 404 with an empty body without a card, Hugging
//! Face's refusals as the search's (S-17.13, C-11.2), bad names refused
//! before anything is sent, and the token of S-17.5.

use gateway_conformance::http::request_within;
use gateway_fakes::hf::{self, HfConfig};
use gateway_fakes::rule::Rule;

use super::tests::{OWNER_TOKEN, REPO, cookie, finish, get, hf_root, refusal, sent, setup};

const CARD: &str = "/admin/hf/model/Qwen/Qwen3-4B-GGUF/readme";

#[test]
fn c8_5_s17_14_a_model_card_comes_back_as_markdown() {
    let setup = setup("c8_5_s17_14_model_card", &HfConfig::default(), &[]);
    let key = setup.found.bearer();
    let answer = get(&setup.found, CARD, &[&key]);
    assert_eq!(answer.status, 200, "{}", answer.text());
    assert_eq!(
        answer.header("content-type"),
        Some("text/markdown; charset=utf-8")
    );
    assert_eq!(answer.header("x-content-type-options"), Some("nosniff"));
    assert_eq!(answer.body, b"# Qwen3-4B");
    let cards = sent(&setup, "/Qwen/");
    assert_eq!(cards.len(), 1);
    assert_eq!(cards[0].target, format!("/{REPO}/raw/main/README.md"));
    // Passed on as it is, whatever it holds: the page cleans it (S-3.14).
    let hostile = "---\nlicense: mit\n---\n<script>alert(1)</script>\n";
    hf::add_file(&hf_root(&setup.home), REPO, "README.md", hostile.as_bytes()).unwrap();
    let answer = get(&setup.found, CARD, &[&key]);
    assert_eq!(answer.body, hostile.as_bytes());
    finish(setup);
}

#[test]
fn s17_14_a_longer_card_is_cut_at_1_mib() {
    let setup = setup("s17_14_card_cut", &HfConfig::default(), &[]);
    let key = setup.found.bearer();
    let mut long = vec![b'a'; 1_048_576];
    long.extend_from_slice(b"the part that is cut off");
    hf::add_file(&hf_root(&setup.home), REPO, "README.md", &long).unwrap();
    let answer = request_within(setup.found.port, "GET", CARD, &[&key], 2 * 1_048_576).unwrap();
    assert_eq!(answer.status, 200);
    assert_eq!(answer.body.len(), 1_048_576);
    assert_eq!(answer.body, &long[..1_048_576]);
    finish(setup);
}

#[test]
fn s17_14_a_repo_without_a_card_answers_404_with_an_empty_body() {
    let setup = setup("s17_14_no_card", &HfConfig::default(), &[]);
    let key = setup.found.bearer();
    hf::add_file(
        &hf_root(&setup.home),
        "acme/Plain-GGUF",
        "Plain-Q4_K_M.gguf",
        &[5; 10],
    )
    .unwrap();
    let answer = get(
        &setup.found,
        "/admin/hf/model/acme/Plain-GGUF/readme",
        &[&key],
    );
    assert_eq!(answer.status, 404);
    assert!(answer.body.is_empty(), "{}", answer.text());
    finish(setup);
}

#[test]
fn s17_14_s17_13_c11_2_hugging_face_s_refusals_and_failures() {
    let config = HfConfig {
        rules: vec![
            Rule::new("/Qwen/Qwen3-4B-GGUF/raw", 503, "busy").times(1),
            Rule::new("/Qwen/Qwen3-4B-GGUF/raw", 429, "slow down").times(1),
        ],
        ..HfConfig::default()
    };
    let mut setup = setup("s17_14_c11_2_card_refusals", &config, &[]);
    let key = setup.found.bearer();
    assert_eq!(
        refusal(&get(&setup.found, CARD, &[&key])),
        (
            502,
            "upstream_error".to_owned(),
            "Hugging Face answered 503: busy".to_owned()
        )
    );
    assert_eq!(
        refusal(&get(&setup.found, CARD, &[&key])),
        (
            429,
            "upstream_rate_limited".to_owned(),
            "Hugging Face answered 429: slow down".to_owned()
        )
    );
    // A missing repo: Hugging Face's own 401, kept as a 4xx, not "no card".
    let answer = get(
        &setup.found,
        "/admin/hf/model/nobody/nothing/readme",
        &[&key],
    );
    assert_eq!(refusal(&answer).0, 401);
    assert_eq!(refusal(&answer).1, "upstream_client_error");
    // Nobody there.
    setup.hf.take().unwrap().stop().unwrap();
    let (status, code, message) = refusal(&get(&setup.found, CARD, &[&key]));
    assert_eq!((status, code.as_str()), (502, "upstream_transport"));
    assert!(
        message.starts_with("Hugging Face could not be reached: "),
        "{message}"
    );
    finish(setup);
}

#[test]
fn s17_14_bad_owners_and_names_are_refused_before_anything_is_sent() {
    let setup = setup("s17_14_card_bad_names", &HfConfig::default(), &[]);
    let key = setup.found.bearer();
    for (owner, name) in [
        ("Qwen%2FQwen3-4B-GGUF", "x"),
        ("Qwen", "..%2F..%2Fx"),
        ("..", "x"),
        ("...", "x"),
        ("Qwen", "a%5Cb"),
        ("Qwen", "a%20b"),
    ] {
        let answer = get(
            &setup.found,
            &format!("/admin/hf/model/{owner}/{name}/readme"),
            &[&key],
        );
        assert_eq!(
            refusal(&answer),
            (
                400,
                "malformed_request".to_owned(),
                format!("repo `{owner}/{name}` is not an owner/name pair of path-safe segments")
            ),
            "{owner}/{name}"
        );
    }
    assert!(sent(&setup, "/").is_empty());
    finish(setup);
}

#[test]
fn s17_14_s17_5_s3_8_the_card_carries_the_token_of_the_caller() {
    let setup = setup("s17_14_s17_5_card_tokens", &HfConfig::default(), &[]);
    let key = setup.found.bearer();
    let cookie = cookie(&setup.found);
    let site = "Sec-Fetch-Site: same-origin";
    let own = "X-Runvil-HF-Token:  caller-token ";
    for headers in [
        &[key.as_str()][..],
        &[cookie.as_str(), site][..],
        &[key.as_str(), own][..],
    ] {
        let answer = get(&setup.found, CARD, headers);
        assert_eq!(answer.status, 200, "{headers:?}: {}", answer.text());
    }
    let bearer = format!("Bearer {OWNER_TOKEN}");
    let tokens: Vec<Option<String>> = sent(&setup, "/Qwen/")
        .iter()
        .map(|card| card.header("authorization").map(str::to_owned))
        .collect();
    assert_eq!(
        tokens,
        [None, Some(bearer), Some("Bearer caller-token".to_owned())]
    );
    // A bad header is refused before anything is sent.
    let long = format!("X-Runvil-HF-Token: {}", "t".repeat(513));
    let answer = get(&setup.found, CARD, &[&key, &long]);
    assert_eq!(refusal(&answer).0, 400);
    assert_eq!(sent(&setup, "/").len(), 3);
    finish(setup);
}
