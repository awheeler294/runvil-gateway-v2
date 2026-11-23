//! The Hugging Face relay, from outside (milestone 14.9): `GET
//! /admin/hf/relay/{tag}/{path}` answers only this start's tag of the
//! Hugging Face address (S-17.11, S-4.15). `/health` does not publish the
//! tag yet (D-107), so from outside only its refusals can be seen; the
//! relaying itself is tested inside the code.

use gateway_fakes::hf::HfConfig;

use super::tests::{cookie, finish, get, refusal, sent, setup};

#[test]
fn s17_11_a_tag_that_is_not_current_is_409_and_nothing_is_sent() {
    let setup = setup(
        "s17_11_a_tag_that_is_not_current_is_409",
        &HfConfig::default(),
        &[],
    );
    let key = setup.found.bearer();
    let cookie = cookie(&setup.found);
    for path in [
        "/admin/hf/relay/000000000000/api/models",
        "/admin/hf/relay/000000000000/api/models?search=qwen",
        // The tag is checked before the path.
        "/admin/hf/relay/000000000000/api/../x",
        "/admin/hf/relay/not-a-tag/Qwen/Qwen3-4B-GGUF/resolve/main/README.md",
    ] {
        for credential in [
            vec![key.as_str()],
            vec![cookie.as_str(), "Sec-Fetch-Site: same-origin"],
        ] {
            let answer = get(&setup.found, path, &credential);
            assert_eq!(
                refusal(&answer),
                (
                    409,
                    "hf_address_changed".to_owned(),
                    "The Hugging Face address changed. Reload to browse it.".to_owned()
                ),
                "{path}"
            );
            assert_eq!(answer.header("x-runvil-hf-upstream"), None);
        }
    }
    // Without the key or the cookie, it is the Gateway's own refusal.
    let answer = get(&setup.found, "/admin/hf/relay/000000000000/api/models", &[]);
    assert_eq!(refusal(&answer).0, 401);
    assert!(sent(&setup, "/").is_empty());
    finish(setup);
}
