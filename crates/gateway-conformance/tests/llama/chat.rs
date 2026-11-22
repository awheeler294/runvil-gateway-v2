//! A chat naming a start-up model that waits for the llama.cpp install
//! (C-11.3, S-1.2, S-10.3, S-13.41).

use std::fs;
use std::time::{Duration, Instant};

use gateway_conformance::NO_HF;
use gateway_conformance::discovery::settings_path;
use gateway_conformance::http::post;
use serde_json::json;

use super::tests::{BACKGROUND, finish, launch, with_github};

#[test]
fn c11_3_s1_2_s13_41_a_start_up_model_waiting_for_the_llama_cpp_install_answers_model_provisioning()
{
    // About six seconds of install download.
    let (home, server, _) = with_github("c11_3_waiting_for_the_install", |asset, size| {
        asset.bytes_per_second = Some((size / 6).max(1));
    });
    let gguf = home.root().join("gguf").join("waiting.gguf");
    fs::create_dir_all(gguf.parent().unwrap()).unwrap();
    fs::write(&gguf, b"GGUF for the fake").unwrap();
    let settings = settings_path(&home);
    fs::create_dir_all(settings.parent().unwrap()).unwrap();
    fs::write(
        &settings,
        format!(
            "config-version = 0\n\n[server]\nbind = \"127.0.0.1:0\"\napi_key = \"waiting-test-key\"\n\n\
             [hf]\nbase_url = \"{NO_HF}\"\n\n\
             [[local_model]]\nname = \"waiting\"\nsource = \"{}\"\n\n\
             [[profile]]\nname = \"default\"\nmodels = [\"waiting\"]\n",
            gguf.display().to_string().replace('\\', "/")
        ),
    )
    .unwrap();
    gateway_conformance::select_profile(&settings, "default").unwrap();
    let (gateway, found) = launch(&home, &server);
    let body = json!({"model": "waiting", "messages": [{"role": "user", "content": "hi"}], "stream": true})
        .to_string();
    // Before the install begins (start-up step 6) it is still starting;
    // once the install runs, llama.cpp is being installed (S-13.41).
    let started = Instant::now();
    let answer = loop {
        let answer = post(
            found.port,
            "/v1/chat/completions",
            &[&found.bearer()],
            &body,
        )
        .unwrap();
        assert_eq!(answer.status, 503, "{}", answer.text());
        assert_eq!(answer.header("retry-after"), Some("5"));
        let value = answer.json().unwrap();
        if value["error"]["code"] != "model_loading" {
            break value;
        }
        assert!(started.elapsed() < BACKGROUND, "never provisioning");
        std::thread::sleep(Duration::from_millis(20));
    };
    assert_eq!(
        answer,
        json!({"error": {"message": "llama.cpp is being installed; try again shortly", "type": "server_error", "code": "model_provisioning"}})
    );
    // Once installed and started, it answers.
    let started = Instant::now();
    loop {
        let answer = post(
            found.port,
            "/v1/chat/completions",
            &[&found.bearer()],
            &json!({"model": "waiting", "messages": [{"role": "user", "content": "hi"}]})
                .to_string(),
        )
        .unwrap();
        if answer.status == 200 {
            break;
        }
        assert_eq!(answer.status, 503, "{}", answer.text());
        assert!(started.elapsed() < BACKGROUND, "never ready");
        std::thread::sleep(Duration::from_millis(100));
    }
    finish(home, server, gateway);
}
