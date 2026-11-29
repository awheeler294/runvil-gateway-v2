//! A model's `extra_args` and `env` reaching its model server (S-1.7,
//! S-11.3, S-11.23), and each option the Gateway adds left out when
//! `extra_args` set it (S-11.4, S-11.6, S-11.8, S-11.11, S-11.19), checked
//! through the command lines and the named variables the fake llama-server
//! records. The fake records only the variables a test names, never the
//! whole environment.

use gateway_conformance::GatewayCommand;
use gateway_conformance::RunningGateway;
use gateway_conformance::discovery::{Discovery, start_live};
use gateway_fakes::llama::{Control, Start};

use super::tests::{Setup, finish, runs, setup, slots_dir, toml_path, wait_for_list};

/// The variables these tests name; only they are recorded.
const NAMED: [&str; 5] = [
    "RGW_MODEL_VAR",
    "RGW_REPLACED_VAR",
    "RGW_INHERITED_VAR",
    "LLAMA_API_KEY",
    "CUDA_VISIBLE_DEVICES",
];

/// A control file that records [`NAMED`].
fn recording() -> Control {
    Control {
        record_env: NAMED.iter().map(|name| (*name).to_owned()).collect(),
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

#[test]
fn s11_3_s1_7_s11_23_s11_4_extra_args_and_env_reach_the_model_server() {
    let setup = setup(
        "extra_args_and_env_reach_the_model_server",
        &recording(),
        &[(
            "m",
            "context = 8192\nextra_args = [\"-c\", \"4096\", \"--threads\", \"3\", \"--no-metrics\"]\n\
             env = { RGW_MODEL_VAR = \"from the entry\", RGW_REPLACED_VAR = \"replaced\" }\n",
        )],
        "",
    );
    let (gateway, found) = launch_with(
        &setup,
        &[
            ("RGW_REPLACED_VAR", "from the gateway"),
            ("RGW_INHERITED_VAR", "inherited"),
        ],
    );
    let list = wait_for_list(&found, &["m"]);
    // `-c` in `extra_args` is the context: the Gateway's own is left out.
    assert_eq!(list["data"][0]["context"], 4096, "{list}");
    let slots = toml_path(&slots_dir(&setup.home));
    assert_eq!(
        after_fixed(&setup),
        [[
            "--fit",
            "on",
            "--flash-attn",
            "on",
            "--no-context-shift",
            "--slot-save-path",
            slots.as_str(),
            "-c",
            "4096",
            "--threads",
            "3",
            "--no-metrics",
        ]]
    );
    let run = &runs(&setup)[0];
    assert_eq!(run.env["RGW_MODEL_VAR"], "from the entry");
    assert_eq!(run.env["RGW_REPLACED_VAR"], "replaced");
    assert_eq!(run.env["RGW_INHERITED_VAR"], "inherited");
    // The model server's own key, never on its command line.
    let key = &run.env["LLAMA_API_KEY"];
    assert_eq!(key.len(), 64);
    assert!(!run.args.argv.iter().any(|arg| arg.contains(key.as_str())));
    assert!(
        !run.env.contains_key("CUDA_VISIBLE_DEVICES"),
        "{:?}",
        run.env
    );
    finish(setup, gateway);
}

#[test]
fn s11_6_s11_23_layers_and_cuda_visible_devices_give_way() {
    let setup = setup(
        "layers_and_cuda_visible_devices_give_way",
        &recording(),
        &[
            (
                "own-cuda",
                "gpu_layers = 0\nenv = { CUDA_VISIBLE_DEVICES = \"0\" }\n",
            ),
            (
                "by-args",
                "gpu_layers = 0\nextra_args = [\"-ngl\", \"12\"]\n",
            ),
        ],
        "",
    );
    let (gateway, found) = launch_with(&setup, &[]);
    wait_for_list(&found, &["own-cuda", "by-args"]);
    let given = after_fixed(&setup);
    let runs = runs(&setup);
    // The entry's `env` sets the variable: its value, not -1.
    assert_eq!(given[0][..4], ["--n-gpu-layers", "0", "--fit", "off"]);
    assert_eq!(runs[0].env["CUDA_VISIBLE_DEVICES"], "0");
    // Layers in `extra_args` are chosen by hand: no layer or `--fit`
    // option of the Gateway's; the entry's 0 layers still hide NVIDIA
    // cards (S-11.6).
    assert!(
        !given[1][..given[1].len() - 2]
            .iter()
            .any(|arg| arg == "--fit" || arg == "--n-gpu-layers"),
        "{:?}",
        given[1]
    );
    assert_eq!(given[1][given[1].len() - 2..], ["-ngl", "12"]);
    assert_eq!(runs[1].env["CUDA_VISIBLE_DEVICES"], "-1");
    finish(setup, gateway);
}

#[test]
fn s11_8_s11_11_s11_19_s11_26_options_in_extra_args_leave_out_the_gateways() {
    let template = "~/templates/mine.jinja";
    let setup = setup(
        "options_in_extra_args_leave_out_the_gateways",
        &Control::default(),
        &[(
            "m",
            &format!(
                "parallel = 4\ncache_type_k = \"q8_0\"\ncache_type_v = \"q8_0\"\n\
                 chat_template_file = \"{template}\"\n\
                 extra_args = [\"-fa\", \"off\", \"-ctk\", \"q4_0\", \"--context-shift\", \"--metrics\", \"--chat-template\", \"chatml\"]\n"
            ),
        )],
        "",
    );
    let (gateway, found) = launch_with(&setup, &[]);
    wait_for_list(&found, &["m"]);
    let slots = toml_path(&slots_dir(&setup.home));
    // Flash attention turned off by `extra_args`: the value format as
    // `f16`; no key format, `--metrics`, `--no-context-shift` or template
    // file of the Gateway's; never `--kv-unified` (S-11.26).
    assert_eq!(
        after_fixed(&setup),
        [[
            "--parallel",
            "4",
            "--fit",
            "on",
            "--cache-type-v",
            "f16",
            "--slot-save-path",
            slots.as_str(),
            "-fa",
            "off",
            "-ctk",
            "q4_0",
            "--context-shift",
            "--metrics",
            "--chat-template",
            "chatml",
        ]]
    );
    finish(setup, gateway);
}
