//! Whose Hugging Face token each call carries, and where it may go
//! (S-17.4, S-17.5, S-3.8), that it never reaches the log (S-3.15), and
//! that the sign-in cookie counts only from the page itself (S-3.3).

use std::fs;

use gateway_conformance::discovery::log_path;
use gateway_fakes::hf::{self, HfConfig};
use gateway_fakes::rule::Rule;

use super::tests::{OWNER_TOKEN, cookie, finish, get, hf_root, refusal, sent, setup};

#[test]
fn s17_5_s17_4_s3_8_each_caller_s_token_goes_only_to_hugging_face() {
    let hop = Rule::new("/api/models", 302, "").times(1);
    let mut config = HfConfig::default();
    config.rules.push(hop);
    let setup = setup("s17_5_s17_4_s3_8_tokens", &config, &[]);
    // The first search is sent on to another host (`localhost`), which
    // must not get the token.
    let port = setup.hf.as_ref().unwrap().port();
    let config_file = hf_root(&setup.home).join(hf::CONFIG_FILE);
    let mut config: HfConfig = serde_json::from_slice(&fs::read(&config_file).unwrap()).unwrap();
    config.rules[0] = config.rules[0].clone().header(
        "location",
        &format!("http://localhost:{port}/api/models?search=x"),
    );
    hf::write_config(&hf_root(&setup.home), &config).unwrap();
    let cookie = cookie(&setup.found);
    let site = "Sec-Fetch-Site: same-origin";
    let answer = get(&setup.found, "/admin/hf/search?q=x", &[&cookie, site]);
    assert_eq!(answer.status, 200, "{}", answer.text());
    let searches = sent(&setup, "/api/models");
    assert_eq!(searches.len(), 2);
    let bearer = format!("Bearer {OWNER_TOKEN}");
    assert_eq!(searches[0].header("authorization"), Some(bearer.as_str()));
    assert_eq!(
        searches[1].header("host"),
        Some(format!("localhost:{port}").as_str())
    );
    assert_eq!(searches[1].header("authorization"), None);

    // The key: no token. The page's cookie: the owner's.
    let key = setup.found.bearer();
    get(&setup.found, "/admin/hf/model/Qwen/Qwen3-4B-GGUF", &[&key]);
    get(
        &setup.found,
        "/admin/hf/model/Qwen/Qwen3-4B-GGUF",
        &[&cookie, site],
    );
    // A caller's own token, for either.
    let own = "X-Runvil-HF-Token:   caller-token  ";
    get(
        &setup.found,
        "/admin/hf/model/Qwen/Qwen3-4B-GGUF",
        &[&key, own],
    );
    get(
        &setup.found,
        "/admin/hf/model/Qwen/Qwen3-4B-GGUF/versions",
        &[&cookie, site, own],
    );
    let pages = sent(&setup, "/api/models/Qwen");
    let tokens: Vec<Option<&str>> = pages
        .iter()
        .map(|page| page.header("authorization"))
        .collect();
    assert_eq!(
        tokens,
        [
            None,
            Some(bearer.as_str()),
            Some("Bearer caller-token"),
            Some("Bearer caller-token")
        ]
    );

    // A gated repo: refused with the key, read with the owner's cookie.
    let answer = get(
        &setup.found,
        "/admin/hf/model/acme/Locked-GGUF/versions",
        &[&key],
    );
    assert_eq!(refusal(&answer).0, 403);
    let answer = get(
        &setup.found,
        "/admin/hf/model/acme/Locked-GGUF/versions",
        &[&cookie, site],
    );
    assert_eq!(answer.status, 200, "{}", answer.text());

    // A bad header is refused before anything is sent.
    let before = sent(&setup, "/").len();
    let long = format!("X-Runvil-HF-Token: {}", "t".repeat(513));
    for path in [
        "/admin/hf/search",
        "/admin/hf/model/Qwen/Qwen3-4B-GGUF",
        "/admin/hf/model/Qwen/Qwen3-4B-GGUF/versions",
    ] {
        let answer = get(&setup.found, path, &[&key, &long]);
        assert_eq!(
            refusal(&answer),
            (
                400,
                "malformed_request".to_owned(),
                "The X-Runvil-HF-Token header must be text of at most 512 characters.".to_owned()
            ),
            "{path}"
        );
    }
    assert_eq!(sent(&setup, "/").len(), before);
    finish(setup);
}

#[test]
fn s3_15_s17_5_a_caller_s_token_never_reaches_the_log() {
    let setup = setup(
        "s3_15_s17_5_token_not_logged",
        &HfConfig::default(),
        &[("RUST_LOG", "trace")],
    );
    let key = setup.found.bearer();
    let own = "X-Runvil-HF-Token: caller-secret-in-header";
    for path in [
        "/admin/hf/search?q=qwen",
        "/admin/hf/model/Qwen/Qwen3-4B-GGUF",
        "/admin/hf/model/Qwen/Qwen3-4B-GGUF/versions",
        "/admin/hf/model/Qwen/Qwen3-4B-GGUF/readme",
        "/admin/hf/model/nobody/nothing/versions",
    ] {
        get(&setup.found, path, &[&key, own]);
    }
    let cookie = cookie(&setup.found);
    get(
        &setup.found,
        "/admin/hf/model/nobody/nothing",
        &[&cookie, "Sec-Fetch-Site: none"],
    );
    assert!(!sent(&setup, "/").is_empty());
    let log = fs::read_to_string(log_path(&setup.home)).unwrap();
    assert!(!log.contains("caller-secret-in-header"), "{log}");
    assert!(!log.contains(OWNER_TOKEN), "{log}");
    finish(setup);
}

#[test]
fn s3_3_the_hf_routes_take_the_cookie_only_from_the_page_itself() {
    let setup = setup("s3_3_hf_routes_cookie_sites", &HfConfig::default(), &[]);
    let cookie = cookie(&setup.found);
    for path in [
        "/admin/hf/search?q=qwen",
        "/admin/hf/model/Qwen/Qwen3-4B-GGUF",
        "/admin/hf/model/Qwen/Qwen3-4B-GGUF/versions",
        "/admin/hf/model/Qwen/Qwen3-4B-GGUF/readme",
    ] {
        for headers in [
            &[cookie.as_str()][..],
            &[cookie.as_str(), "Sec-Fetch-Site: cross-site"][..],
            &[cookie.as_str(), "Sec-Fetch-Site: same-site"][..],
            &[][..],
        ] {
            let answer = get(&setup.found, path, headers);
            assert_eq!(answer.status, 401, "{path} {headers:?}");
        }
        let answer = get(
            &setup.found,
            path,
            &[&cookie, "Sec-Fetch-Site: same-origin"],
        );
        assert_eq!(answer.status, 200, "{path}: {}", answer.text());
    }
    assert_eq!(
        sent(&setup, "/").len(),
        4,
        "only the page's own calls reach Hugging Face"
    );
    finish(setup);
}
