//! A model's batch sizes, checkpoints and prompt cache (S-11.9), how its
//! file is held in memory (S-11.10, with `[local] pin_in_memory` and
//! `reserve_ram`, S-2.23), each as the build's help allows (S-11.13), and
//! the model server refusing an option at start (S-11.17), checked through
//! the command lines and the named variables the fake llama-server records,
//! the log and the load route.

use gateway_conformance::GatewayCommand;
use gateway_conformance::RunningGateway;
use gateway_conformance::discovery::{Discovery, start_live};
use gateway_conformance::http::post;
use gateway_fakes::llama::{Control, Start};
use serde_json::{Value, json};

use super::applied::{revised, send};
use super::tests::{
    Setup, finish, get, model_file, runs, setup, slots_dir, toml_path, wait_for_list, wait_for_log,
    wait_for_runs,
};

/// The memory variables S-11.10 names, and one it does not.
const NAMED: [&str; 7] = [
    "LLAMA_ARG_MLOCK",
    "LLAMA_ARG_MMAP",
    "LLAMA_ARG_NO_MMAP",
    "LLAMA_ARG_LOAD_MODE",
    "LLAMA_ARG_DIO",
    "LLAMA_ARG_DIRECT_IO",
    "RGW_OTHER_VAR",
];

/// A control file that records [`NAMED`], its `--help` printing `help`
/// (the fake's own when `None`).
fn recording(help: Option<&str>) -> Control {
    Control {
        record_env: NAMED.iter().map(|name| (*name).to_owned()).collect(),
        help: help.map(str::to_owned),
        ..Control::every_start(Start::default())
    }
}

/// Starts the Gateway with `vars` added to its own environment.
fn launch_with(setup: &Setup, vars: &[(&str, &str)]) -> (RunningGateway, Discovery) {
    let mut command = GatewayCommand::new(&setup.home).env("RUNVIL_LLAMA_SERVER", &setup.program);
    for (name, value) in vars {
        command = command.env(name, value);
    }
    start_live(&setup.home, command).unwrap()
}

/// What each serving start was given after the fixed start (S-1.7).
fn after_fixed(setup: &Setup) -> Vec<Vec<String>> {
    runs(setup)
        .into_iter()
        .map(|run| {
            let argv: Vec<String> = run
                .args
                .argv
                .iter()
                .map(|arg| arg.replace('\\', "/"))
                .collect();
            let fixed = argv.iter().position(|arg| arg == "--no-webui").unwrap();
            argv[fixed + 1..].to_vec()
        })
        .collect()
}

/// Every memory variable of [`NAMED`] set in the Gateway's environment,
/// and the other one.
const INHERITED: [(&str, &str); 7] = [
    ("LLAMA_ARG_MLOCK", "1"),
    ("LLAMA_ARG_MMAP", "0"),
    ("LLAMA_ARG_NO_MMAP", "1"),
    ("LLAMA_ARG_LOAD_MODE", "mlock"),
    ("LLAMA_ARG_DIO", "1"),
    ("LLAMA_ARG_DIRECT_IO", "1"),
    ("RGW_OTHER_VAR", "kept"),
];

#[test]
fn s11_9_s11_10_s11_13_load_settings_reach_the_model_server() {
    // The fake's own help lists `--batch-size`, `--ubatch-size`,
    // `--ctx-checkpoints`, `--cache-ram`, `--mlock` and `--no-mmap`, but
    // neither `--load-mode` nor `--kv-unified`.
    let setup = setup(
        "load_settings_reach_the_model_server",
        &recording(None),
        &[
            (
                "m",
                "parallel = 3\nn_batch = 1\nn_ubatch = 64\nctx_checkpoints = 2\ncache_ram = 128\n\
                 memory_mapping = \"mmap-mlock\"\n",
            ),
            ("own-slots", "n_batch = 1\nmemory_mapping = \"none\"\n"),
        ],
        "",
    );
    let (gateway, found) = launch_with(&setup, &INHERITED);
    wait_for_list(&found, &["m", "own-slots"]);
    let slots = toml_path(&slots_dir(&setup.home));
    let tail = [
        "--metrics",
        "--no-context-shift",
        "--slot-save-path",
        &slots,
    ];
    let mut first = vec![
        "--parallel",
        "3",
        "--fit",
        "on",
        "--flash-attn",
        "on",
        "--batch-size",
        "3",
        "--ubatch-size",
        "64",
        "--ctx-checkpoints",
        "2",
        "--cache-ram",
        "128",
        "--mlock",
    ];
    first.extend(tail);
    // `parallel` left out: the model server's own slots, 1 without
    // `--kv-unified`, so the batch is 2.
    let mut second = vec![
        "--fit",
        "on",
        "--flash-attn",
        "on",
        "--batch-size",
        "2",
        "--no-mmap",
    ];
    second.extend(tail);
    assert_eq!(after_fixed(&setup), [first, second]);
    // Neither setting of `[local]` is on: every variable is inherited.
    for run in runs(&setup) {
        assert_eq!(run.env.len(), INHERITED.len(), "{:?}", run.env);
    }
    finish(setup, gateway);
}

#[test]
fn s11_9_s11_10_s11_13_an_older_build_leaves_out_what_it_lacks() {
    // A build with `--swa-checkpoints` only, no `--cache-ram`, and no
    // memory options at all.
    let help = "\
-b,    --batch-size N                   logical maximum batch size
--swa-checkpoints N                     max number of SWA checkpoints per slot
--metrics                               enable prometheus compatible metrics endpoint
";
    let setup = setup(
        "an_older_build_leaves_out_what_it_lacks",
        &recording(Some(help)),
        &[(
            "m",
            "ctx_checkpoints = 4\ncache_ram = 0\nmemory_mapping = \"direct-io\"\n",
        )],
        "",
    );
    let (gateway, found) = launch_with(&setup, &[]);
    wait_for_list(&found, &["m"]);
    // `direct-io` gives nothing on a build without `--load-mode`.
    assert_eq!(
        after_fixed(&setup)[0],
        ["--swa-checkpoints", "4", "--metrics"]
    );
    wait_for_log(
        &setup.home,
        "model \"m\": cache_ram is not passed: this llama-server has no --cache-ram",
    );
    finish(setup, gateway);
    // A build with neither checkpoints name.
    let help =
        "--metrics                               enable prometheus compatible metrics endpoint\n";
    let setup = setup_bare(help);
    let (gateway, found) = launch_with(&setup, &[]);
    wait_for_list(&found, &["bare"]);
    assert_eq!(after_fixed(&setup)[0], ["--metrics"]);
    wait_for_log(
        &setup.home,
        "model \"bare\": ctx_checkpoints is not passed: this llama-server has neither --ctx-checkpoints nor --swa-checkpoints",
    );
    finish(setup, gateway);
}

/// A home whose one model `bare` sets `ctx_checkpoints`, on a build whose
/// help is `help`.
fn setup_bare(help: &str) -> Setup {
    setup(
        "a_build_without_checkpoints",
        &recording(Some(help)),
        &[("bare", "ctx_checkpoints = 1\n")],
        "",
    )
}

#[test]
fn s11_10_s2_23_a_pinned_model_is_locked_its_memory_options_and_variables_taken_out() {
    let setup = setup(
        "a_pinned_model_is_locked",
        &recording(None),
        &[(
            "m",
            "memory_mapping = \"none\"\n\
             extra_args = [\"--no-mmap\", \"-lm\", \"none\", \"--threads\", \"2\", \"--mmap\"]\n\
             env = { LLAMA_ARG_MMAP = \"from the entry\" }\n",
        )],
        "[local]\npin_in_memory = true\n",
    );
    let (gateway, found) = launch_with(&setup, &INHERITED);
    wait_for_list(&found, &["m"]);
    let slots = toml_path(&slots_dir(&setup.home));
    // The help was read and lists no `--load-mode`: `--mlock`, and the
    // memory options of `extra_args` taken out.
    assert_eq!(
        after_fixed(&setup),
        [[
            "--fit",
            "on",
            "--flash-attn",
            "on",
            "--mlock",
            "--metrics",
            "--no-context-shift",
            "--slot-save-path",
            slots.as_str(),
            "--threads",
            "2",
        ]]
    );
    // The inherited memory variables are removed; the entry's `env` still
    // sets one (S-11.23); another variable is inherited.
    let env = &runs(&setup)[0].env;
    assert_eq!(
        env.iter()
            .map(|(name, value)| (name.as_str(), value.as_str()))
            .collect::<Vec<_>>(),
        [
            ("LLAMA_ARG_MMAP", "from the entry"),
            ("RGW_OTHER_VAR", "kept")
        ]
    );
    finish(setup, gateway);
}

#[test]
fn s11_10_s2_23_reserve_ram_off_by_an_apply_holds_from_the_next_load() {
    let setup = setup("reserve_ram_off_by_an_apply", &recording(None), &[], "");
    let (gateway, found) = launch_with(&setup, &INHERITED);
    let file = model_file(&setup.home, "added");
    std::fs::create_dir_all(file.parent().unwrap()).unwrap();
    std::fs::write(&file, b"GGUF for the fake").unwrap();
    let mut edited = get(&found, "/admin/config")["config"].clone();
    edited["local"]["reserve_ram"] = json!(false);
    edited["local_model"] = json!([{
        "name": "added",
        "source": toml_path(&file),
        "memory_mapping": "mlock",
        "extra_args": ["--mlock", "--mmap"],
    }]);
    let body = json!({ "config": edited }).to_string();
    let staged = send(&found, "PUT", &revised(&found, "/admin/config"), &body);
    assert_eq!(staged.status, 200, "{}", staged.text());
    let applied = send(&found, "POST", &revised(&found, "/admin/config-apply"), "");
    assert_eq!(applied.status, 200, "{}", applied.text());
    let body = json!({ "model": "added" }).to_string();
    let loaded = post(found.port, "/admin/load-model", &[&found.bearer()], &body).unwrap();
    assert_eq!(loaded.status, 200, "{}", loaded.text());
    // Locking taken out of `extra_args`, `memory_mapping = "mlock"` not
    // used; `--mmap` kept, last.
    let given = &after_fixed(&setup)[0];
    assert!(!given.iter().any(|arg| arg == "--mlock"), "{given:?}");
    assert!(!given.iter().any(|arg| arg == "--no-mmap"), "{given:?}");
    assert_eq!(given.last().map(String::as_str), Some("--mmap"));
    let env = &runs(&setup)[0].env;
    assert_eq!(env.keys().collect::<Vec<_>>(), ["RGW_OTHER_VAR"]);
    finish(setup, gateway);
}

/// A home whose model `m` the model server refuses with `line` at every
/// start; its Gateway, and the load route's answer for `m` once the
/// start-up load has failed.
fn refused(test_name: &str, line: &str) -> (Setup, RunningGateway, String, Value) {
    let control = Control::every_start(Start {
        refuse_at_start: Some(line.to_owned()),
        ..Start::default()
    });
    let setup = setup(test_name, &control, &[("m", "")], "");
    let (gateway, found) = launch_with(&setup, &[]);
    wait_for_runs(&setup, 1);
    let log = wait_for_log(&setup.home, "Last output:");
    let body = json!({ "model": "m" }).to_string();
    let answer = post(found.port, "/admin/load-model", &[&found.bearer()], &body).unwrap();
    assert_eq!(answer.status, 502, "{}", answer.text());
    let answer = answer.json().unwrap();
    assert_eq!(answer["error"]["code"], "model_load_failed", "{answer}");
    (setup, gateway, log, answer)
}

#[test]
fn s11_17_an_unknown_argument_is_explained() {
    let (setup, gateway, log, answer) = refused(
        "an_unknown_argument_is_explained",
        "error: invalid argument: --frobnicate",
    );
    let message = "llama-server does not recognise the argument '--frobnicate'. Check it in this model's extra arguments, or reinstall llama.cpp if you did not set it. Last output:";
    assert!(log.contains(message), "{log}");
    let text = answer["error"]["message"].as_str().unwrap();
    assert!(text.starts_with(message), "{text}");
    assert!(
        text.contains("\nerror: invalid argument: --frobnicate"),
        "{text}"
    );
    finish(setup, gateway);
}

#[test]
fn s11_17_a_rejected_value_is_explained() {
    let (setup, gateway, log, answer) = refused(
        "a_rejected_value_is_explained",
        "error while handling argument \"--batch-size\": stoi",
    );
    let message = "llama-server rejected the value for '--batch-size': the value is not a number. Fix it in the extra arguments for this model. Last output:";
    assert!(log.contains(message), "{log}");
    let text = answer["error"]["message"].as_str().unwrap();
    assert!(text.starts_with(message), "{text}");
    finish(setup, gateway);
}
