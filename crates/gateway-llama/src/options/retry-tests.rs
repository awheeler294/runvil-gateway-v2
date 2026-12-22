//! Out-of-memory retry steps (S-12.38) and their option effects (S-11.8).

use super::Hold;
use super::Inputs;
use super::LoadOptions;
use crate::fit::Step;
use crate::help::Help;
use crate::scratch::TestModel as LocalModel;
use std::path::PathBuf;
use std::sync::Arc;

const HELP: &str = "\
-ngl,  --gpu-layers, --n-gpu-layers N   max. number of layers to store in VRAM
--fit [on|off]                          fit unset arguments to the device memory
-fa,   --flash-attn [on|off|auto]       set Flash Attention use
-ctk,  --cache-type-k TYPE              KV cache data type for K
-ctv,  --cache-type-v TYPE              KV cache data type for V
-kvu,  --kv-unified                     use a single unified KV buffer
";

const BARE_HELP: &str = "\
--fit [on|off]                          fit unset arguments to the device memory
-fa,   --flash-attn                     enable Flash Attention (default: disabled)
-ctv,  --cache-type-v TYPE              KV cache data type for V
";

const NO_FLASH_HELP: &str = "\
--fit [on|off]                          fit unset arguments to the device memory
-ctv,  --cache-type-v TYPE              KV cache data type for V
";

const NO_SLOTS_HELP: &str = "\
--fit [on|off]                          fit unset arguments to the device memory
-fa,   --flash-attn [on|off|auto]       set Flash Attention use
-ctv,  --cache-type-v TYPE              KV cache data type for V
";

const NO_FIT_HELP: &str = "\
-fa,   --flash-attn [on|off|auto]       set Flash Attention use
-ctv,  --cache-type-v TYPE              KV cache data type for V
";

fn load_inputs(help: &str) -> Inputs {
    Inputs {
        help: Arc::new(Help::parse(help)),
        hold: Hold::default(),
        slots: None,
        home: PathBuf::from("C:/home"),
        templates: PathBuf::from("C:/home/.runvil/runtime/chat-templates"),
        embedding: false,
        rerank: false,
        helper_layers: None,
        ..Inputs::default()
    }
}

fn load_model(lines: &str) -> LocalModel {
    toml::from_str(&format!(
        "name = \"m\"\nsource = \"C:/models/m.gguf\"\n{lines}"
    ))
    .unwrap()
}

fn words(options: &LoadOptions) -> Vec<String> {
    options
        .args
        .iter()
        .map(|arg| arg.to_string_lossy().into_owned())
        .collect()
}

fn has(args: &[String], pair: [&str; 2]) -> bool {
    args.windows(2).any(|window| window == pair)
}

#[test]
fn s12_38_retry_steps_change_the_options_and_keep_the_earlier_ones() {
    let model = load_model(
        "context = 8192\nparallel = 2\ncache_type_k = \"q8_0\"\ncache_type_v = \"q8_0\"\n",
    );
    let inputs = load_inputs(HELP);
    let spec = model.spec();
    let base = words(&inputs.options_with(&spec, &[]));
    assert!(has(&base, ["--parallel", "2"]), "{base:?}");
    assert!(has(&base, ["--fit", "on"]), "{base:?}");
    assert!(has(&base, ["--flash-attn", "on"]), "{base:?}");
    assert!(has(&base, ["--cache-type-k", "q8_0"]), "{base:?}");
    assert!(has(&base, ["--cache-type-v", "q8_0"]), "{base:?}");

    let fit_off = words(&inputs.options_with(&spec, &[Step::FitOff]));
    assert!(has(&fit_off, ["--fit", "off"]), "{fit_off:?}");
    assert!(!has(&fit_off, ["--fit", "on"]), "{fit_off:?}");
    assert!(has(&fit_off, ["--parallel", "2"]), "{fit_off:?}");
    assert!(has(&fit_off, ["--flash-attn", "on"]), "{fit_off:?}");
    assert!(has(&fit_off, ["--cache-type-v", "q8_0"]), "{fit_off:?}");

    let one_slot = words(&inputs.options_with(&spec, &[Step::FitOff, Step::OneSlot]));
    assert!(has(&one_slot, ["--fit", "off"]), "{one_slot:?}");
    assert!(has(&one_slot, ["--parallel", "1"]), "{one_slot:?}");
    assert!(!has(&one_slot, ["--parallel", "2"]), "{one_slot:?}");
    assert!(has(&one_slot, ["--flash-attn", "on"]), "{one_slot:?}");
    assert!(has(&one_slot, ["--cache-type-v", "q8_0"]), "{one_slot:?}");

    let all = words(&inputs.options_with(
        &spec,
        &[Step::FitOff, Step::OneSlot, Step::FlashAttentionOff],
    ));
    assert!(has(&all, ["--fit", "off"]), "{all:?}");
    assert!(has(&all, ["--parallel", "1"]), "{all:?}");
    assert!(has(&all, ["--flash-attn", "off"]), "{all:?}");
    assert!(!has(&all, ["--flash-attn", "on"]), "{all:?}");
    assert!(has(&all, ["--cache-type-k", "q8_0"]), "{all:?}");
    assert!(has(&all, ["--cache-type-v", "f16"]), "{all:?}");
    assert!(!has(&all, ["--cache-type-v", "q8_0"]), "{all:?}");
}

#[test]
fn s12_38_retry_plan_reads_the_start_options_and_extra_args() {
    let inputs = load_inputs(HELP);
    let plain = load_model("parallel = 2\ncache_type_v = \"q8_0\"\n");
    assert_eq!(
        inputs.retry_plan(&plain.spec()).steps(),
        [Step::FitOff, Step::OneSlot, Step::FlashAttentionOff]
    );
    // Layers by hand already give `--fit off`: no `fit_off` step.
    let by_hand = load_model("gpu_layers = 5\nparallel = 2\n");
    assert_eq!(
        inputs.retry_plan(&by_hand.spec()).steps(),
        [Step::OneSlot, Step::FlashAttentionOff]
    );
    // `-1` uses the model server's own fitting like `auto`.
    let llama_cpp = load_model("gpu_layers = -1\nparallel = 2\n");
    assert_eq!(
        inputs.retry_plan(&llama_cpp.spec()).steps()[..1],
        [Step::FitOff]
    );
    // `extra_args` setting the layers or turning fitting off leaves out
    // `fit_off` (S-11.3); setting fitting on keeps it, and extra_args then
    // wins on the command line.
    for (written, expected) in [
        (
            "extra_args = [\"--fit\", \"on\"]\nparallel = 2\n",
            vec![Step::FitOff, Step::OneSlot, Step::FlashAttentionOff],
        ),
        (
            "extra_args = [\"--fit\", \"off\"]\nparallel = 2\n",
            vec![Step::OneSlot, Step::FlashAttentionOff],
        ),
        (
            "extra_args = [\"-ngl\", \"5\"]\nparallel = 2\n",
            vec![Step::OneSlot, Step::FlashAttentionOff],
        ),
    ] {
        let told = load_model(written);
        assert_eq!(
            inputs.retry_plan(&told.spec()).steps(),
            expected,
            "{written}"
        );
    }
    // `extra_args` setting the slots: the model server takes theirs, and
    // `one_slot` still applies while that number is above 1 (S-11.3).
    let given_slots = load_model("parallel = 2\nextra_args = [\"--parallel\", \"6\"]\n");
    assert_eq!(
        inputs.retry_plan(&given_slots.spec()).steps(),
        [Step::FitOff, Step::OneSlot, Step::FlashAttentionOff]
    );
    // A build without `--fit`: no `fit_off` step.
    let no_fit = load_inputs(NO_FIT_HELP);
    assert_eq!(
        no_fit.retry_plan(&plain.spec()).steps(),
        [Step::OneSlot, Step::FlashAttentionOff]
    );
    let args = words(&no_fit.options_with(&plain.spec(), &[Step::FitOff]));
    assert!(!args.iter().any(|arg| arg == "--fit"), "{args:?}");
    // One slot in effect: no `one_slot` step.
    let one = load_model("parallel = 1\n");
    assert_eq!(
        inputs.retry_plan(&one.spec()).steps(),
        [Step::FitOff, Step::FlashAttentionOff]
    );
    // Left out: the build's own default (4 with `--kv-unified`, else 1).
    let default_model = load_model("");
    assert_eq!(
        inputs.retry_plan(&default_model.spec()).steps(),
        [Step::FitOff, Step::OneSlot, Step::FlashAttentionOff]
    );
    let no_slots = load_inputs(NO_SLOTS_HELP);
    assert_eq!(
        no_slots.retry_plan(&default_model.spec()).steps(),
        [Step::FitOff, Step::FlashAttentionOff]
    );
    // Flash attention already off, or absent from the build: no step.
    let off = load_model("flash_attention = false\nparallel = 2\n");
    assert_eq!(
        inputs.retry_plan(&off.spec()).steps(),
        [Step::FitOff, Step::OneSlot]
    );
    let no_flash = load_inputs(NO_FLASH_HELP);
    assert_eq!(
        no_flash.retry_plan(&plain.spec()).steps(),
        [Step::FitOff, Step::OneSlot]
    );
    // `extra_args` turning flash attention off leaves out the step; on
    // keeps it (and still wins on the command line, S-11.3).
    for (written, expected) in [
        (
            "extra_args = [\"--flash-attn\", \"off\"]\nparallel = 2\n",
            vec![Step::FitOff, Step::OneSlot],
        ),
        (
            "extra_args = [\"--flash-attn\", \"on\"]\nparallel = 2\n",
            vec![Step::FitOff, Step::OneSlot, Step::FlashAttentionOff],
        ),
    ] {
        let told = load_model(written);
        assert_eq!(
            inputs.retry_plan(&told.spec()).steps(),
            expected,
            "{written}"
        );
    }
}

#[test]
fn s12_38_s11_3_retry_plan_names_the_extra_args_that_override_a_step() {
    let inputs = load_inputs(HELP);
    // No `extra_args`, or unrelated ones: no step is overridden.
    for written in [
        "parallel = 2\n",
        "parallel = 2\nextra_args = [\"--threads\", \"3\"]\n",
    ] {
        let plan = inputs.retry_plan(&load_model(written).spec());
        for step in [Step::FitOff, Step::OneSlot, Step::FlashAttentionOff] {
            assert_eq!(plan.overridden_option(step), None, "{written}: {step:?}");
        }
    }
    // `fit_off` is overridden when `extra_args` turns fitting on.
    for flag in ["--fit", "-fit"] {
        let model = load_model(&format!(
            "parallel = 2\nextra_args = [\"{flag}\", \"on\"]\n"
        ));
        let plan = inputs.retry_plan(&model.spec());
        assert_eq!(
            plan.overridden_option(Step::FitOff),
            Some("--fit"),
            "{flag}"
        );
        assert_eq!(plan.overridden_option(Step::OneSlot), None, "{flag}");
        assert_eq!(
            plan.overridden_option(Step::FlashAttentionOff),
            None,
            "{flag}"
        );
    }
    // `one_slot` is overridden when `extra_args` sets more than one slot.
    for (flag, value) in [("-np", "3"), ("--parallel", "6"), ("--n-parallel", "2")] {
        let model = load_model(&format!(
            "parallel = 2\nextra_args = [\"{flag}\", \"{value}\"]\n"
        ));
        let plan = inputs.retry_plan(&model.spec());
        assert_eq!(
            plan.overridden_option(Step::OneSlot),
            Some("--parallel"),
            "{flag}"
        );
        assert_eq!(plan.overridden_option(Step::FitOff), None, "{flag}");
        assert_eq!(
            plan.overridden_option(Step::FlashAttentionOff),
            None,
            "{flag}"
        );
    }
    let attached = load_model("parallel = 2\nextra_args = [\"--n-parallel=2\"]\n");
    assert_eq!(
        inputs
            .retry_plan(&attached.spec())
            .overridden_option(Step::OneSlot),
        Some("--parallel")
    );
    // `flash_attention_off` is overridden when `extra_args` turns it on.
    for flag in ["-fa", "--flash-attn"] {
        let model = load_model(&format!(
            "parallel = 2\nextra_args = [\"{flag}\", \"on\"]\n"
        ));
        let plan = inputs.retry_plan(&model.spec());
        assert_eq!(
            plan.overridden_option(Step::FlashAttentionOff),
            Some("--flash-attn"),
            "{flag}"
        );
        assert_eq!(plan.overridden_option(Step::FitOff), None, "{flag}");
        assert_eq!(plan.overridden_option(Step::OneSlot), None, "{flag}");
    }
    // The same values leave the steps out entirely: never overridden.
    for written in [
        "parallel = 2\nextra_args = [\"--fit\", \"off\"]\n",
        "parallel = 2\nextra_args = [\"--parallel\", \"1\"]\n",
        "parallel = 2\nextra_args = [\"--flash-attn\", \"off\"]\n",
        "gpu_layers = 5\nparallel = 2\n",
    ] {
        let plan = inputs.retry_plan(&load_model(written).spec());
        for step in [Step::FitOff, Step::OneSlot, Step::FlashAttentionOff] {
            assert_eq!(plan.overridden_option(step), None, "{written}: {step:?}");
        }
    }
}

#[test]
fn s12_38_flash_attention_off_gives_a_quantized_value_format_as_f16() {
    let model = load_model("cache_type_k = \"q8_0\"\ncache_type_v = \"q4_0\"\n");
    let inputs = load_inputs(HELP);
    let all = words(&inputs.options_with(&model.spec(), &[Step::FlashAttentionOff]));
    assert!(has(&all, ["--cache-type-k", "q8_0"]), "{all:?}");
    assert!(has(&all, ["--cache-type-v", "f16"]), "{all:?}");
    // `f16`, `bf16` and `f32` values stay as they are.
    for format in ["f16", "bf16", "f32"] {
        let model = load_model(&format!("cache_type_v = \"{format}\"\n"));
        let args = words(&inputs.options_with(&model.spec(), &[Step::FlashAttentionOff]));
        assert!(has(&args, ["--cache-type-v", format]), "{args:?}");
    }
    // An older build's bare `--flash-attn` is left out to turn it off.
    let bare = load_inputs(BARE_HELP);
    let model = load_model("cache_type_v = \"q8_0\"\n");
    let plain = words(&bare.options_with(&model.spec(), &[]));
    assert!(plain.contains(&"--flash-attn".to_owned()), "{plain:?}");
    assert!(!has(&plain, ["--flash-attn", "off"]), "{plain:?}");
    let off = words(&bare.options_with(&model.spec(), &[Step::FlashAttentionOff]));
    assert!(!off.contains(&"--flash-attn".to_owned()), "{off:?}");
    assert!(has(&off, ["--cache-type-v", "f16"]), "{off:?}");
}

#[test]
fn s12_38_extra_args_wins_over_a_retry_step_built_as_written() {
    // The step is built as written before `extra_args`, which wins last
    // (S-11.3); the value format follows the effective flash attention.
    let model = load_model(
        "parallel = 2\ncache_type_v = \"q8_0\"\nextra_args = [\"--flash-attn\", \"on\"]\n",
    );
    let inputs = load_inputs(HELP);
    let args = words(&inputs.options_with(
        &model.spec(),
        &[Step::FitOff, Step::OneSlot, Step::FlashAttentionOff],
    ));
    let at = args
        .iter()
        .position(|arg| arg == "--flash-attn")
        .unwrap_or_else(|| panic!("{args:?}"));
    assert_eq!(args[at + 1], "off", "{args:?}");
    assert_eq!(args.last().map(String::as_str), Some("on"), "{args:?}");
    assert_eq!(
        args.iter().filter(|arg| *arg == "on").count(),
        1,
        "{args:?}"
    );
    assert!(has(&args, ["--cache-type-v", "q8_0"]), "{args:?}");
    // A flash attention setting of the model version without the override.
    let model = load_model("cache_type_v = \"q8_0\"\n");
    let args = words(&inputs.options_with(&model.spec(), &[Step::FlashAttentionOff]));
    let at = args
        .iter()
        .position(|arg| arg == "--flash-attn")
        .unwrap_or_else(|| panic!("{args:?}"));
    assert_eq!(args[at + 1], "off", "{args:?}");
    assert!(has(&args, ["--cache-type-v", "f16"]), "{args:?}");
    // `--fit on` in `extra_args`: the step is built before it and wins not.
    let model = load_model("extra_args = [\"--fit\", \"on\"]\n");
    let args = words(&inputs.options_with(&model.spec(), &[Step::FitOff]));
    assert!(has(&args, ["--fit", "off"]), "{args:?}");
    assert_eq!(args[args.len() - 2..], ["--fit", "on"], "{args:?}");
}

#[test]
fn s12_38_s11_9_one_slot_lowers_the_batch_size_to_one_slot() {
    let inputs = load_inputs(HELP);
    let model = load_model("parallel = 4\nn_batch = 2\n");
    let base = words(&inputs.options_with(&model.spec(), &[]));
    assert!(has(&base, ["--batch-size", "4"]), "{base:?}");
    let retried = words(&inputs.options_with(&model.spec(), &[Step::OneSlot]));
    assert!(has(&retried, ["--parallel", "1"]), "{retried:?}");
    assert!(has(&retried, ["--batch-size", "2"]), "{retried:?}");
    // `n_batch` larger than one slot still wins.
    let large = load_model("parallel = 4\nn_batch = 8\n");
    let retried = words(&inputs.options_with(&large.spec(), &[Step::OneSlot]));
    assert!(has(&retried, ["--batch-size", "8"]), "{retried:?}");
    // `extra_args` slots win over `one_slot`, for the batch size too.
    let given = load_model("parallel = 4\nn_batch = 2\nextra_args = [\"--parallel\", \"6\"]\n");
    let retried = words(&inputs.options_with(&given.spec(), &[Step::OneSlot]));
    assert!(has(&retried, ["--batch-size", "6"]), "{retried:?}");
    let last_parallel = retried
        .windows(2)
        .rfind(|pair| pair[0] == "--parallel")
        .unwrap_or_else(|| panic!("{retried:?}"));
    assert_eq!(last_parallel[1], "6", "{retried:?}");
}

#[test]
fn s12_38_fit_off_keeps_hand_chosen_layers_alone() {
    let model = load_model("gpu_layers = 5\nparallel = 2\n");
    let inputs = load_inputs(HELP);
    let args = words(&inputs.options_with(&model.spec(), &[Step::OneSlot]));
    assert!(has(&args, ["--n-gpu-layers", "5"]), "{args:?}");
    assert!(has(&args, ["--fit", "off"]), "{args:?}");
    assert!(has(&args, ["--parallel", "1"]), "{args:?}");
}
