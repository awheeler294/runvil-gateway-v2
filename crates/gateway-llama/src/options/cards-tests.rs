//! Running on chosen cards: the options and environment of S-12.14 to
//! S-12.16, in S-11.23's and S-11.3's order.

use super::Inputs;
use super::LoadOptions;
use crate::scratch::TestModel as LocalModel;
use gateway_platform::Card;

fn card(index: u32, device: &str) -> Card {
    Card {
        index,
        device: device.to_owned(),
        vendor: "other",
        backend: "vulkan",
        name: format!("Card {index}"),
        total_bytes: 8 << 30,
        free_bytes: 7 << 30,
        integrated: None,
    }
}

fn cards() -> Vec<Card> {
    vec![card(0, "SYCL0"), card(1, "SYCL1"), card(2, "SYCL2")]
}

fn model(gpus: &[i64], split: Option<&[f64]>) -> LocalModel {
    LocalModel {
        name: "m".to_owned(),
        gpus: gpus.to_vec(),
        tensor_split: split.map(<[f64]>::to_vec),
        ..LocalModel::default()
    }
}

fn options_for(
    backend: &'static str,
    model: &LocalModel,
    extra: &[&str],
    env: &[(&str, &str)],
) -> LoadOptions {
    let mut model = model.clone();
    model.extra_args = extra.iter().map(|arg| (*arg).to_owned()).collect();
    model.env = crate::scratch::ModelEnv(
        env.iter()
            .map(|(name, value)| ((*name).to_owned(), (*value).to_owned()))
            .collect(),
    );
    let inputs = Inputs {
        backend,
        cards: cards(),
        ..Inputs::default()
    };
    inputs.options(&model.spec())
}

fn words(options: &LoadOptions) -> Vec<String> {
    options
        .args
        .iter()
        .map(|arg| arg.to_string_lossy().into_owned())
        .collect()
}

fn pair(args: &[String], name: &str) -> Option<String> {
    args.windows(2)
        .find(|window| window[0] == name)
        .map(|window| window[1].clone())
}

fn position(args: &[String], name: &str) -> usize {
    args.iter()
        .position(|arg| arg == name)
        .unwrap_or_else(|| panic!("no {name} in {args:?}"))
}

fn env(options: &LoadOptions, name: &str) -> Option<String> {
    options
        .environment()
        .get(&std::ffi::OsString::from(name))
        .and_then(|value| value.as_ref())
        .map(|value| value.to_string_lossy().into_owned())
}

#[test]
fn s12_14_s12_15_s12_16_each_build_s_options_and_environment() {
    let chosen = model(&[1, 0], Some(&[3.0, 1.5]));
    for (backend, device, visible, hip, order) in [
        ("vulkan", Some("Vulkan1,Vulkan0"), None, None, None),
        ("sycl", Some("SYCL1,SYCL0"), None, None, None),
        ("cpu", Some("SYCL1,SYCL0"), None, None, None),
        ("unknown", Some("SYCL1,SYCL0"), None, None, None),
        ("cuda", None, Some("1,0"), None, Some("PCI_BUS_ID")),
        ("rocm", None, Some("1,0"), Some("1,0"), None),
    ] {
        let options = options_for(backend, &chosen, &[], &[]);
        let args = words(&options);
        assert_eq!(pair(&args, "--device").as_deref(), device, "{backend}");
        assert_eq!(
            pair(&args, "--split-mode").as_deref(),
            Some("layer"),
            "{backend}"
        );
        assert_eq!(
            pair(&args, "--tensor-split").as_deref(),
            Some("3,1.5"),
            "{backend}"
        );
        assert_eq!(
            env(&options, "CUDA_VISIBLE_DEVICES").as_deref(),
            visible,
            "{backend}"
        );
        assert_eq!(
            env(&options, "HIP_VISIBLE_DEVICES").as_deref(),
            hip,
            "{backend}"
        );
        assert_eq!(
            env(&options, "CUDA_DEVICE_ORDER").as_deref(),
            order,
            "{backend}"
        );
    }
    // Metal has one card and gets no `--device`.
    let metal = options_for("metal", &model(&[0], None), &[], &[]);
    assert_eq!(pair(&words(&metal), "--device"), None);
    // One card alone: no split mode, no order.
    let one = options_for("cuda", &model(&[2], None), &[], &[]);
    assert_eq!(pair(&words(&one), "--split-mode"), None);
    assert_eq!(pair(&words(&one), "--tensor-split"), None);
    assert_eq!(env(&one, "CUDA_VISIBLE_DEVICES").as_deref(), Some("2"));
    assert_eq!(env(&one, "CUDA_DEVICE_ORDER"), None);
    // Two or more cards alone: split mode layer.
    let two = options_for("vulkan", &model(&[0, 2], None), &[], &[]);
    assert_eq!(pair(&words(&two), "--split-mode").as_deref(), Some("layer"));
    assert_eq!(pair(&words(&two), "--tensor-split"), None);
    assert_eq!(
        pair(&words(&two), "--device").as_deref(),
        Some("Vulkan0,Vulkan2")
    );
    // `tensor_split` alone: split mode layer, over every card, and on a
    // CUDA build the card order too.
    let split = options_for("cuda", &model(&[], Some(&[3.0, 1.5])), &[], &[]);
    assert_eq!(
        pair(&words(&split), "--split-mode").as_deref(),
        Some("layer")
    );
    assert_eq!(
        pair(&words(&split), "--tensor-split").as_deref(),
        Some("3,1.5")
    );
    assert_eq!(env(&split, "CUDA_VISIBLE_DEVICES"), None);
    assert_eq!(
        env(&split, "CUDA_DEVICE_ORDER").as_deref(),
        Some("PCI_BUS_ID")
    );
}

#[test]
fn s12_16_tensor_split_shares_are_written_shortest() {
    let options = options_for(
        "vulkan",
        &model(&[0, 1, 2], Some(&[3.0, 1.5, 0.25])),
        &[],
        &[],
    );
    let args = words(&options);
    assert_eq!(pair(&args, "--tensor-split").as_deref(), Some("3,1.5,0.25"));
    let zero = options_for("vulkan", &model(&[0, 1], Some(&[0.0, 2.0])), &[], &[]);
    assert_eq!(
        pair(&words(&zero), "--tensor-split").as_deref(),
        Some("0,2")
    );
}

#[test]
fn s12_14_s12_16_card_options_come_after_the_gateways_and_before_extra_args() {
    let extra = [
        "--device",
        "Vulkan9",
        "--split-mode",
        "row",
        "--tensor-split",
        "1,1",
    ];
    let options = options_for("vulkan", &model(&[0, 1], Some(&[3.0, 1.5])), &extra, &[]);
    let args = words(&options);
    let ours = position(&args, "Vulkan0,Vulkan1");
    let theirs = position(&args, "Vulkan9");
    assert!(ours < theirs, "{args:?}");
    // Both `--device` options are there, ours first.
    let devices: Vec<usize> = args
        .iter()
        .enumerate()
        .filter(|(_, arg)| *arg == "--device")
        .map(|(index, _)| index)
        .collect();
    assert_eq!(devices.len(), 2, "{args:?}");
    assert!(devices[0] < devices[1], "{args:?}");
    // The last of each option is the model's extra_args.
    let last_split = args.iter().rposition(|arg| arg == "--split-mode").unwrap();
    assert_eq!(args.get(last_split + 1).map(String::as_str), Some("row"));
    assert_eq!(
        args.iter().position(|arg| arg == "row").unwrap(),
        last_split + 1
    );
    assert!(position(&args, "row") > ours);
    assert!(position(&args, "1,1") > position(&args, "3,1.5"));
}

#[test]
fn s12_15_s11_23_the_model_env_comes_last_and_wins() {
    let options = options_for(
        "rocm",
        &model(&[0, 1], Some(&[3.0, 1.5])),
        &[],
        &[
            ("CUDA_VISIBLE_DEVICES", "7"),
            ("HIP_VISIBLE_DEVICES", "8"),
            ("CUDA_DEVICE_ORDER", "FASTEST_FIRST"),
        ],
    );
    assert_eq!(env(&options, "CUDA_VISIBLE_DEVICES").as_deref(), Some("7"));
    assert_eq!(env(&options, "HIP_VISIBLE_DEVICES").as_deref(), Some("8"));
    assert_eq!(
        env(&options, "CUDA_DEVICE_ORDER").as_deref(),
        Some("FASTEST_FIRST")
    );
    // On a CUDA build with layers 0 the processor's -1 still comes after
    // the card choice (S-11.23), unless the model's env sets it.
    let mut zero = model(&[1], None);
    zero.gpu_layers = super::GpuLayers::Layers(0);
    let options = options_for("cuda", &zero, &[], &[]);
    assert_eq!(env(&options, "CUDA_VISIBLE_DEVICES").as_deref(), Some("-1"));
    let options = options_for("cuda", &zero, &[], &[("CUDA_VISIBLE_DEVICES", "5")]);
    assert_eq!(env(&options, "CUDA_VISIBLE_DEVICES").as_deref(), Some("5"));
}

#[test]
fn s13_35_card_choice_is_not_an_automatic_placement() {
    // `Placement::of_load` sees the choice in every form.
    for (gpus, split, automatic) in [
        (&[][..], None, true),
        (&[0][..], None, false),
        (&[0, 1][..], None, false),
        (&[][..], Some(&[3.0, 1.0][..]), false),
    ] {
        let options = options_for("vulkan", &model(gpus, split), &[], &[]);
        let placement = crate::fallback::Placement::of_load(None, &options, &|_: &str| None);
        assert_eq!(
            crate::fallback::automatic_placement(&placement),
            automatic,
            "{gpus:?} {split:?}"
        );
    }
}

#[test]
fn s12_14_unknown_card_devices_keep_the_detected_names() {
    // The cards' `device` names, not their names or numbers.
    let inputs = Inputs {
        backend: "unknown",
        cards: vec![card(2, "ROCm2"), card(0, "ROCm0")],
        ..Inputs::default()
    };
    let options = inputs.options(&model(&[0, 2], None).spec());
    let args = words(&options);
    assert_eq!(pair(&args, "--device").as_deref(), Some("ROCm0,ROCm2"));
}
