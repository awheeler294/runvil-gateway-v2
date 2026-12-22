use super::{MAX_RETRIES, Plan, Step, out_of_memory};

fn lines(lines: &[&str]) -> Vec<String> {
    lines.iter().map(|line| (*line).to_owned()).collect()
}

#[test]
fn s12_38_a_line_matches_when_it_holds_a_word_from_each_list() {
    // Lower-casing: the vendors print these in capitals or mixed case.
    for line in [
        "CUDA ERROR: out of memory",
        "ggml_vulkan: VK_ERROR_OUT_OF_DEVICE_MEMORY",
        "ggml_cuda_host_malloc: CUDAMALLOC FAILED",
        "failed to allocate 123 MiB on the GPU",
        "hipErrorOutOfMemory (ROCm)",
        "ggml_backend_hip: out of memory",
        "SYC: failed to allocate device memory",
        "ggml_backend_vk: vk_error_out_of_device_memory",
        "Metal: out of memory while allocating buffers",
    ] {
        assert!(out_of_memory(&lines(&[line])), "{line}");
    }
    // One matching line among others is enough.
    assert!(out_of_memory(&lines(&[
        "starting up",
        "CUDA error: out of memory",
        "done",
    ])));
}

#[test]
fn s12_38_one_list_alone_or_words_on_different_lines_is_not_out_of_memory() {
    for line in [
        "out of memory",
        "failed to allocate 4096 bytes",
        "cuda: invalid argument",
        "vulkan: no suitable device",
        "device memory",
        "rocm init",
        "out of cheese",
    ] {
        assert!(!out_of_memory(&lines(&[line])), "{line}");
    }
    // Each word on its own line: no one line holds both.
    assert!(!out_of_memory(&lines(&["out of memory", "cuda"])));
    assert!(!out_of_memory(&lines(&["vulkan", "failed to allocate"])));
    assert!(!out_of_memory(&[]));
}

#[test]
fn s12_38_the_steps_are_in_the_specs_order_and_at_most_three() {
    let all = Plan::new(true, 4, true);
    assert_eq!(
        all.steps(),
        [Step::FitOff, Step::OneSlot, Step::FlashAttentionOff]
    );
    assert_eq!(all.next(0), Some(Step::FitOff));
    assert_eq!(all.next(1), Some(Step::OneSlot));
    assert_eq!(all.next(2), Some(Step::FlashAttentionOff));
    assert_eq!(all.next(3), None);
    assert_eq!(all.next(MAX_RETRIES), None);
    assert_eq!(
        [
            Step::FitOff.name(),
            Step::OneSlot.name(),
            Step::FlashAttentionOff.name()
        ],
        ["fit_off", "one_slot", "flash_attention_off"]
    );
}

#[test]
fn s12_38_overridden_steps_report_their_option() {
    let plan = Plan::with_overrides(true, 4, true, [Step::FitOff, Step::OneSlot]);
    assert_eq!(plan.overridden_option(Step::FitOff), Some("--fit"));
    assert_eq!(plan.overridden_option(Step::OneSlot), Some("--parallel"));
    assert_eq!(plan.overridden_option(Step::FlashAttentionOff), None);
    // A step not in the plan is not overridden.
    let skipped = Plan::with_overrides(false, 4, true, [Step::FitOff]);
    assert_eq!(skipped.overridden_option(Step::FitOff), None);
    assert_eq!(
        Plan::new(true, 4, true).overridden_option(Step::FitOff),
        None
    );
}

#[test]
fn s12_38_every_word_in_each_list_can_pair_with_the_other_list() {
    const MEMORY: [&str; 5] = [
        "out of memory",
        "failed to allocate",
        "cudamalloc failed",
        "hiperroroutofmemory",
        "vk_error_out_of_device_memory",
    ];
    const VENDOR: [&str; 13] = [
        "cuda",
        "hiperror",
        "hipmalloc",
        "ggml_backend_hip",
        "rocm",
        "vulkan",
        "vk_",
        "metal",
        "sycl",
        "oneapi",
        "musa",
        "gpu",
        "device memory",
    ];
    for memory in MEMORY {
        let paired = vec![format!("{memory} cuda")];
        assert!(out_of_memory(&paired), "{memory}");
    }
    for vendor in VENDOR {
        let paired = vec![format!("out of memory: {vendor}")];
        assert!(out_of_memory(&paired), "{vendor}");
    }
}

#[test]
fn s12_38_each_step_applies_only_when_its_setting_is_in_effect() {
    // No step applies.
    assert_eq!(Plan::new(false, 1, false).next(0), None);
    // `fit_off` alone.
    let fit = Plan::new(true, 1, false);
    assert_eq!(fit.steps(), [Step::FitOff]);
    assert_eq!(fit.next(1), None);
    // `one_slot` alone.
    let slots = Plan::new(false, 2, false);
    assert_eq!(slots.steps(), [Step::OneSlot]);
    assert_eq!(slots.next(1), None);
    // `flash_attention_off` alone.
    let flash = Plan::new(false, 1, true);
    assert_eq!(flash.steps(), [Step::FlashAttentionOff]);
    assert_eq!(flash.next(1), None);
    // A skipped step is not counted: the later step is the first retry.
    let skip_fit = Plan::new(false, 4, true);
    assert_eq!(skip_fit.steps(), [Step::OneSlot, Step::FlashAttentionOff]);
    assert_eq!(skip_fit.next(0), Some(Step::OneSlot));
    assert_eq!(skip_fit.next(1), Some(Step::FlashAttentionOff));
    assert_eq!(skip_fit.next(2), None);
}
