//! Feature 12's load settings with the real llama-server (milestone 19.9):
//! a model's `extra_args`, `env` and batch and memory settings reach the
//! real model server and it starts with them (S-11.3, S-11.4, S-11.9,
//! S-11.10, S-11.23); a `chat_template` is written at launch, used, and
//! deleted when the model unloads (S-11.18); an option the real build
//! refuses gives S-11.17's message; `GET /admin/llama/options` reads the
//! real build's help (S-11.13, S-11.14); and the load route starts a ready
//! model again only when its start would differ (S-10.7, S-11.3, S-11.7),
//! the model's details showing what it loads with (S-9.17). Shapes only,
//! never the model's wording.

use std::fs;
use std::time::Duration;

use gateway_conformance::discovery::{Discovery, log_path};
use gateway_conformance::http::{RawResponse, post, request, send_post};
use serde_json::{Value, json};

use super::super::tests::{toml_path, wait_until, wait_until_closed};
use super::{
    CONTEXT, Launched, NAME, finish, launch, program_and_model, server_log_files, server_logs,
    start_with,
};

/// How long a load route call or a chat may take.
const READ: Duration = Duration::from_secs(600);

/// The command line in a model server's log text (its first line,
/// `# <command line>`), `/` for `\`, with a space at each end.
fn command_line(log: &str) -> String {
    let first = log.lines().next().unwrap_or_default();
    let line = first.strip_prefix("# ").unwrap_or(first);
    format!(" {} ", line.replace('\\', "/"))
}

/// The names of the model server's log files, one per start.
fn log_names(launched: &Launched) -> Vec<String> {
    server_log_files(&launched.home)
        .into_iter()
        .map(|(name, _)| name)
        .collect()
}

/// The command line of the start whose log is not among `before`.
fn new_command_line(launched: &Launched, before: &[String]) -> String {
    let files = server_log_files(&launched.home);
    let fresh: Vec<_> = files
        .iter()
        .filter(|(name, _)| !before.contains(name))
        .collect();
    assert_eq!(fresh.len(), 1, "{before:?} then {files:?}");
    command_line(&fresh[0].1)
}

/// The load route's answer to `body`.
fn load(found: &Discovery, body: &Value) -> RawResponse {
    let mut connection = send_post(
        found.port,
        "/admin/load-model",
        &[&found.bearer()],
        &body.to_string(),
    )
    .unwrap();
    connection.set_read_timeout(READ).unwrap();
    connection.read_response().unwrap()
}

/// `GET <path>` with the key, which must answer 200.
fn get(found: &Discovery, path: &str) -> Value {
    let answer = request(found.port, "GET", path, &[&found.bearer()]).unwrap();
    assert_eq!(answer.status, 200, "{path}: {}", answer.text());
    answer.json().unwrap()
}

/// The model's `reload_required` in `GET /admin/library`.
fn reload_required(found: &Discovery) -> Value {
    let library = get(found, "/admin/library");
    let row = library["models"]
        .as_array()
        .unwrap()
        .iter()
        .find(|row| row["name"] == NAME)
        .unwrap_or_else(|| panic!("{library}"))
        .clone();
    row["reload_required"].clone()
}

/// `model` as a [`Launched`], with its entry in `/v1/models`.
fn into_launched(model: super::RealModel) -> (Launched, Value) {
    let super::RealModel {
        gateway,
        found,
        entry,
        home,
    } = model;
    (
        Launched {
            gateway,
            found,
            home,
        },
        entry,
    )
}

/// Stops the Gateway, checks every model server it started is gone, and
/// removes the home.
fn stop(launched: Launched) {
    let ports: Vec<u16> = log_names(&launched)
        .iter()
        .filter_map(|name| name.strip_suffix(".log")?.rsplit('-').next()?.parse().ok())
        .collect();
    launched.gateway.kill().unwrap();
    for port in ports {
        wait_until_closed(port, Duration::from_secs(30));
    }
    launched.home.remove().unwrap();
}

#[test]
fn s11_3_s11_4_s11_9_s11_10_s11_23_s11_26_extra_args_env_and_batch_settings_reach_a_real_model_server()
 {
    // `parallel` is left out, so the model's `env` sets the model server's
    // request slots; `extra_args` set the context and the threads.
    let Some(model) = start_with(
        "real_extra_args_env_batch",
        CONTEXT,
        "",
        "n_batch = 256\nn_ubatch = 128\nctx_checkpoints = 4\ncache_ram = 512\n\
         memory_mapping = \"mmap\"\nextra_args = [\"-c\", \"4096\", \"--threads\", \"3\"]\n\
         env = { LLAMA_ARG_N_PARALLEL = \"2\" }\n",
    ) else {
        return;
    };
    let files = server_log_files(&model.home);
    assert_eq!(files.len(), 1, "{files:?}");
    let (_, log) = &files[0];
    let command = command_line(log);
    // S-11.9 and S-11.10 with the real build's help, which lists
    // `--load-mode`; `extra_args` last, as written (S-11.3), and the
    // Gateway's own `-c` left out (S-11.4); never `--kv-unified` (S-11.26).
    for option in [
        " --batch-size 256 ",
        " --ubatch-size 128 ",
        " --ctx-checkpoints 4 ",
        " --cache-ram 512 ",
        " --load-mode mmap ",
        " --flash-attn on ",
    ] {
        assert!(command.contains(option), "{option:?} missing: {command}");
    }
    assert!(
        command.trim_end().ends_with(" -c 4096 --threads 3"),
        "{command}"
    );
    assert_eq!(command.matches(" -c ").count(), 1, "{command}");
    assert!(!command.contains(" --ctx-size "), "{command}");
    assert!(!command.contains("--kv-unified"), "{command}");
    assert!(!command.contains("LLAMA_ARG_N_PARALLEL"), "{command}");
    // The model server took the context from `extra_args` and its two
    // slots from the model's `env` (S-11.23): the listed context is the one
    // it reports for a slot (S-11.4), 4096 shared by two slots.
    assert_eq!(model.entry["context"], 2048, "{}", model.entry);
    assert!(
        log.lines()
            .any(|line| line.contains("n_slots = 2") || line.contains("n_slots: 2")),
        "the model's env did not reach the model server:\n{log}"
    );
    finish(model);
}

/// A ChatML template S-11.20 accepts, with no way to think.
const TEMPLATE: &str = "{% for message in messages %}<|im_start|>{{ message.role }}\n{{ message.content }}<|im_end|>\n{% endfor %}{% if add_generation_prompt %}<|im_start|>assistant\n{% endif %}";

#[test]
fn s11_18_s11_19_a_real_model_uses_a_template_written_at_launch_and_deleted_at_unload() {
    let entry = format!("chat_template = '''{TEMPLATE}'''\n");
    let Some(model) = start_with("real_template_at_launch", CONTEXT, "", &entry) else {
        return;
    };
    let folder = model
        .home
        .home()
        .join(".runvil")
        .join("runtime")
        .join("chat-templates");
    let written: Vec<_> = fs::read_dir(&folder)
        .unwrap()
        .map(|entry| entry.unwrap().path())
        .collect();
    assert_eq!(written.len(), 1, "{written:?}");
    let file = &written[0];
    assert_eq!(fs::read_to_string(file).unwrap(), TEMPLATE);
    let files = server_log_files(&model.home);
    let (_, log) = &files[0];
    let command = command_line(log);
    let given = format!(" --chat-template-file {} ", toml_path(file));
    assert!(command.contains(&given), "{given:?} missing: {command}");
    // The real model server reports this template, not the model's own,
    // which lets a request switch thinking (S-6.14): this one cannot think.
    // A chat through it is answered.
    assert_eq!(model.entry["thinking"], "never", "{}", model.entry);
    let body = json!({
        "model": NAME,
        "messages": [{"role": "user", "content": "Say hi."}],
        "max_tokens": 8,
    });
    let mut connection = send_post(
        model.found.port,
        "/v1/chat/completions",
        &[&model.found.bearer()],
        &body.to_string(),
    )
    .unwrap();
    connection.set_read_timeout(READ).unwrap();
    let chat = connection.read_response().unwrap();
    assert_eq!(chat.status, 200, "{}", chat.text());
    let chat = chat.json().unwrap();
    assert_eq!(chat["choices"][0]["message"]["role"], "assistant", "{chat}");
    // Unloading deletes the file (S-11.18).
    let unload = json!({ "model": NAME }).to_string();
    let found = &model.found;
    let unloaded = post(
        found.port,
        "/admin/unload-model",
        &[&found.bearer()],
        &unload,
    )
    .unwrap();
    assert_eq!(unloaded.status, 200, "{}", unloaded.text());
    assert!(!file.exists(), "{}", file.display());
    finish(model);
}

#[test]
fn s11_17_options_the_real_build_refuses_are_explained() {
    // The profile's model has an option the build does not know; a second
    // entry gives `--batch-size` a value that is not a number.
    let Some((_, gguf)) = program_and_model() else {
        return;
    };
    let other = format!(
        "[[local_model]]\nname = \"bad-value\"\nsource = \"{}\"\ncontext = 4096\n\
         extra_args = [\"--batch-size\", \"lots\"]\n",
        toml_path(&gguf)
    );
    let Some(launched) = launch(
        "real_refused_options",
        CONTEXT,
        &other,
        "extra_args = [\"--rgw-no-such-option\"]\n",
    ) else {
        return;
    };
    let unknown = "llama-server does not recognise the argument '--rgw-no-such-option'. Check it in this model's extra arguments, or reinstall llama.cpp if you did not set it. Last output:";
    let log = wait_until("the start-up load to fail", || {
        let log = fs::read_to_string(log_path(&launched.home)).unwrap_or_default();
        log.contains("Last output:").then_some(log)
    });
    assert!(
        log.contains(unknown),
        "{log}\n{}",
        server_logs(&launched.home)
    );
    let found = &launched.found;
    for (model, message) in [
        (NAME, unknown),
        (
            "bad-value",
            "llama-server rejected the value for '--batch-size': the value is not a number. Fix it in the extra arguments for this model. Last output:",
        ),
    ] {
        let answer = load(found, &json!({ "model": model }));
        assert_eq!(answer.status, 502, "{model}: {}", answer.text());
        let answer = answer.json().unwrap();
        assert_eq!(answer["error"]["code"], "model_load_failed", "{answer}");
        let text = answer["error"]["message"].as_str().unwrap();
        assert!(
            text.starts_with(message),
            "{model}: {text}\n{}",
            server_logs(&launched.home)
        );
    }
    let list = get(found, "/v1/models");
    assert_eq!(list["data"], json!([]), "{list}");
    stop(launched);
}

#[test]
fn s11_14_s11_13_the_options_route_reads_the_real_builds_help() {
    let Some(launched) = launch("real_options_route", CONTEXT, "", "") else {
        return;
    };
    let answer = get(&launched.found, "/admin/llama/options");
    assert_eq!(answer["probe_ok"], true, "{answer}");
    let flags = answer["flags"].as_object().unwrap();
    for name in [
        "-c",
        "--ctx-size",
        "--batch-size",
        "--load-mode",
        "--metrics",
    ] {
        let description = flags.get(name).and_then(Value::as_str).unwrap_or_default();
        assert!(!description.is_empty(), "{name}: {answer}");
    }
    let context = flags["--ctx-size"].as_str().unwrap();
    assert!(context.contains("context"), "{context}");
    assert_eq!(flags["-c"], flags["--ctx-size"]);
    let switches: Vec<&str> = answer["switch_flags"]
        .as_array()
        .unwrap()
        .iter()
        .map(|name| name.as_str().unwrap())
        .collect();
    assert!(switches.contains(&"--metrics"), "{answer}");
    assert!(!switches.contains(&"--ctx-size"), "{answer}");
    // The real help lists `--kv-unified`: the model server's own four
    // slots (ruling 4).
    assert_eq!(answer["default_parallel_slots"], 4, "{answer}");
    stop(launched);
}

#[test]
fn s10_7_s11_3_s11_7_s9_17_a_real_model_starts_again_only_when_its_start_differs() {
    let Some(model) = start_with("real_load_route_restart", CONTEXT, "", "") else {
        return;
    };
    let (launched, _) = into_launched(model);
    let found = &launched.found;
    let loaded = |body: Value| -> Value {
        let answer = load(found, &body);
        assert_eq!(
            answer.status,
            200,
            "{body}: {}\n{}",
            answer.text(),
            server_logs(&launched.home)
        );
        answer.json().unwrap()
    };
    // A plain call decides fitting, as the entry does: the same start,
    // answered at once (S-11.3, S-11.7).
    let first = log_names(&launched);
    assert_eq!(first.len(), 1);
    let answer = loaded(json!({ "model": NAME }));
    assert_eq!(answer["status"], "loaded", "{answer}");
    assert_eq!(log_names(&launched), first);
    assert_eq!(reload_required(found), false);
    // Another batch size: started again with it (S-10.7).
    loaded(json!({ "model": NAME, "n_batch": 256 }));
    let command = new_command_line(&launched, &first);
    assert!(command.contains(" --batch-size 256 "), "{command}");
    let old_port: u16 = first[0]
        .strip_suffix(".log")
        .and_then(|stem| stem.rsplit('-').next())
        .and_then(|port| port.parse().ok())
        .unwrap();
    wait_until_closed(old_port, Duration::from_secs(30));
    let second = log_names(&launched);
    assert_eq!(second.len(), 2);
    // The same again: nothing started; `reload: true` starts it again.
    loaded(json!({ "model": NAME, "n_batch": 256 }));
    assert_eq!(log_names(&launched), second);
    loaded(json!({ "model": NAME, "n_batch": 256, "reload": true }));
    let command = new_command_line(&launched, &second);
    assert!(command.contains(" --batch-size 256 "), "{command}");
    assert_eq!(reload_required(found), false);
    let list = get(found, "/v1/models");
    assert_eq!(list["data"][0]["id"], NAME, "{list}");
    assert_eq!(list["data"][0]["context"], CONTEXT, "{list}");
    // The details show what it loads with now (S-9.17).
    let details = get(found, &format!("/admin/model-info?model={NAME}"));
    assert_eq!(
        details["load_settings"],
        json!({
            "context": CONTEXT, "gpu_layers": "auto", "parallel": null,
            "extra_args": [], "gpus": null, "tensor_split": null,
        }),
        "{details}"
    );
    stop(launched);
}
