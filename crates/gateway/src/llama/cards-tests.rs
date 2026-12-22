//! Card choice checks: S-12.12 without the cards and S-12.13 against the
//! cards, message by message.

use super::RouteCards;
use super::against_cards;
use super::gpus_problem;
use super::merged_choice;
use super::route_cards;
use super::tensor_choice_problem;
use super::tensor_count_problem;
use super::tensor_split_problem;
use gateway_platform::Card;
use serde_json::json;

fn card(index: u32) -> Card {
    Card {
        index,
        device: format!("Vulkan{index}"),
        vendor: "other",
        backend: "vulkan",
        name: format!("Card {index}"),
        total_bytes: 8 << 30,
        free_bytes: 7 << 30,
        integrated: None,
    }
}

#[test]
fn s12_12_gpus_and_tensor_split_messages_without_the_cards() {
    assert_eq!(
        gpus_problem(&[0, 0]),
        Some("Invalid gpus [0, 0]: duplicate GPU IDs are not allowed.".to_owned())
    );
    // Duplicates are checked first, even when a number is negative too.
    assert_eq!(
        gpus_problem(&[-1, -1]),
        Some("Invalid gpus [-1, -1]: duplicate GPU IDs are not allowed.".to_owned())
    );
    assert_eq!(
        gpus_problem(&[-1, 2, -3]),
        Some(
            "Invalid gpus [-1, 2, -3]: GPU IDs must be non-negative. Rejected IDs: [-1, -3]."
                .to_owned()
        )
    );
    assert_eq!(gpus_problem(&[2, 0]), None);
    assert_eq!(gpus_problem(&[]), None);

    for bad in [f64::NAN, f64::INFINITY, f64::NEG_INFINITY, -0.5] {
        assert_eq!(
            tensor_split_problem(&[bad, 1.0]),
            Some("tensor_split entries must be finite and non-negative".to_owned()),
            "{bad}"
        );
    }
    for zero in [&[][..], &[0.0][..], &[0.0, -0.0][..]] {
        assert_eq!(
            tensor_split_problem(zero),
            Some("tensor_split must have a positive total".to_owned()),
            "{zero:?}"
        );
    }
    assert_eq!(tensor_split_problem(&[0.0, 3.0]), None);

    assert_eq!(
        tensor_count_problem(&[0, 1], 1),
        Some("tensor_split must have one entry per GPU in gpus (2)".to_owned())
    );
    assert_eq!(tensor_count_problem(&[0, 1], 2), None);
    assert_eq!(tensor_count_problem(&[], 3), None);

    // Order: tensor split entries, then total, then count.
    assert_eq!(
        tensor_choice_problem(&[0, 1], Some(&[-1.0])),
        Some("tensor_split entries must be finite and non-negative".to_owned())
    );
    assert_eq!(
        tensor_choice_problem(&[0, 1], Some(&[0.0])),
        Some("tensor_split must have a positive total".to_owned())
    );
    assert_eq!(
        tensor_choice_problem(&[0, 1], Some(&[3.0])),
        Some("tensor_split must have one entry per GPU in gpus (2)".to_owned())
    );
    assert_eq!(tensor_choice_problem(&[0], Some(&[3.0])), None);
    assert_eq!(
        tensor_choice_problem(&[0, 0], Some(&[0.0])),
        Some("tensor_split must have a positive total".to_owned())
    );
}

#[test]
fn s12_12_route_fields_are_read_as_written() {
    let route = route_cards(
        json!({
            "gpus": [1, 0],
            "tensor_split": [3, 1.5],
        })
        .as_object()
        .unwrap(),
    );
    assert_eq!(route.gpus, Some(vec![1, 0]));
    assert_eq!(route.tensor_split, Some(vec![3.0, 1.5]));
    assert_eq!(route.gpus_shape_problem, None);
    assert_eq!(route.tensor_shape_problem, None);
    // Null and absent are not given.
    let none = route_cards(
        json!({"gpus": null, "tensor_split": null})
            .as_object()
            .unwrap(),
    );
    assert_eq!(none, RouteCards::default());
    // Shapes.
    for value in [json!("0"), json!([0.5]), json!([true]), json!({"0": 1})] {
        let route = route_cards(json!({"gpus": value}).as_object().unwrap());
        assert_eq!(
            route.gpus_shape_problem.as_deref(),
            Some("`gpus` must be a list of whole numbers"),
            "{value}"
        );
        assert_eq!(route.gpus, None);
    }
    for value in [json!("3"), json!([3, "1"]), json!([true]), json!(3)] {
        let route = route_cards(json!({"tensor_split": value}).as_object().unwrap());
        assert_eq!(
            route.tensor_shape_problem.as_deref(),
            Some("`tensor_split` must be a list of numbers"),
            "{value}"
        );
        assert_eq!(route.tensor_split, None);
    }
    // Empty gpus is given as clearing the choice.
    let empty = route_cards(json!({"gpus": []}).as_object().unwrap());
    assert_eq!(empty.gpus, Some(vec![]));
}

#[test]
fn s12_13_against_cards_checks_in_order() {
    let cards = vec![card(0), card(1)];
    // Vulkan: only S-12.12's plain checks apply.
    assert_eq!(
        against_cards(&[9], &cards, "vulkan", Some("GPU-uuid")),
        None
    );
    assert_eq!(
        against_cards(&[0, 0], &cards, "vulkan", None),
        Some("Invalid gpus [0, 0]: duplicate GPU IDs are not allowed.".to_owned())
    );
    assert_eq!(
        against_cards(&[-1, 0], &cards, "vulkan", None),
        Some("Invalid gpus [-1, 0]: GPU IDs must be non-negative. Rejected IDs: [-1].".to_owned())
    );

    // Rule 1: non-numeric or subdevice entries in the Gateway's
    // CUDA_VISIBLE_DEVICES, on cuda and rocm.
    for backend in ["cuda", "rocm"] {
        assert_eq!(
            against_cards(&[0], &cards, backend, Some("0,GPU-uuid")),
            Some(
                "Invalid gpus [0]: explicit physical GPU IDs are unsupported when CUDA_VISIBLE_DEVICES uses non-numeric or subdevice entries (\"0,GPU-uuid\"). Omit gpus to use the parent-visible devices.".to_owned()
            ),
            "{backend}"
        );
        // Rule 1 comes before duplicate/negative and outside checks.
        assert_eq!(
            against_cards(&[0, 0], &cards, backend, Some("0,x")),
            Some(
                "Invalid gpus [0, 0]: explicit physical GPU IDs are unsupported when CUDA_VISIBLE_DEVICES uses non-numeric or subdevice entries (\"0,x\"). Omit gpus to use the parent-visible devices.".to_owned()
            )
        );
        assert_eq!(
            against_cards(&[-1, 0], &cards, backend, Some("0,x")),
            Some(
                "Invalid gpus [-1, 0]: explicit physical GPU IDs are unsupported when CUDA_VISIBLE_DEVICES uses non-numeric or subdevice entries (\"0,x\"). Omit gpus to use the parent-visible devices.".to_owned()
            )
        );
        // An empty value is a set variable with an entry that is not a
        // whole number.
        assert_eq!(
            against_cards(&[0], &cards, backend, Some("")),
            Some(
                "Invalid gpus [0]: explicit physical GPU IDs are unsupported when CUDA_VISIBLE_DEVICES uses non-numeric or subdevice entries (\"\"). Omit gpus to use the parent-visible devices.".to_owned()
            )
        );
        // Whole-number entries are fine.
        assert_eq!(against_cards(&[0], &cards, backend, Some("0,1")), None);
        // No gpus: rule 1 does not apply.
        assert_eq!(against_cards(&[], &cards, backend, Some("x")), None);
    }
    // Other builds do not apply rule 1.
    assert_eq!(against_cards(&[0], &cards, "sycl", Some("GPU-uuid")), None);

    // Rule 2: duplicate or negative, with the parent-visible indexes.
    assert_eq!(
        against_cards(&[0, 0], &cards, "cuda", None),
        Some(
            "Invalid gpus [0, 0]: duplicate GPU IDs are not allowed. Parent-visible GPUs: [0, 1]"
                .to_owned()
        )
    );
    assert_eq!(
        against_cards(&[-2, 0], &cards, "unknown", None),
        Some(
            "Invalid gpus [-2, 0]: GPU IDs must be non-negative. Rejected IDs: [-2]. Parent-visible GPUs: [0, 1]"
                .to_owned()
        )
    );

    // Rule 3: outside the parent-visible set.
    assert_eq!(
        against_cards(&[3, 1], &cards, "cuda", None),
        Some(
            "Invalid gpus [3, 1]: requested GPUs [3] are outside the parent-visible set [0, 1]"
                .to_owned()
        )
    );
    assert_eq!(
        against_cards(&[2], &[], "unknown", None),
        Some(
            "Invalid gpus [2]: requested GPUs [2] are outside the parent-visible set []".to_owned()
        )
    );
    // Metal: only card 0.
    assert_eq!(
        against_cards(&[1], &cards, "metal", None),
        Some(
            "Invalid gpus [1]: requested GPUs [1] are outside the parent-visible set [0]"
                .to_owned()
        )
    );
    assert_eq!(against_cards(&[0], &cards, "metal", None), None);
    assert_eq!(against_cards(&[0, 1], &cards, "unknown", None), None);
}

#[test]
fn s12_11_route_choice_over_base_clears_with_empty_gpus_and_no_split() {
    let base = [0i64, 1];
    let base_split = [3.0f64, 1.5];
    let empty = RouteCards {
        gpus: Some(vec![]),
        ..RouteCards::default()
    };
    let (gpus, split) = merged_choice(&base, Some(&base_split), &empty);
    assert_eq!(gpus, Some(vec![]));
    assert_eq!(split, None);

    let none = RouteCards::default();
    let (gpus, split) = merged_choice(&base, Some(&base_split), &none);
    assert_eq!(gpus, Some(base.to_vec()));
    assert_eq!(split, Some(base_split.to_vec()));

    let split_only = RouteCards {
        tensor_split: Some(vec![2.0]),
        ..RouteCards::default()
    };
    let (gpus, split) = merged_choice(&base, Some(&base_split), &split_only);
    assert_eq!(gpus, Some(base.to_vec()));
    assert_eq!(split, Some(vec![2.0]));

    let broken = RouteCards {
        gpus_shape_problem: Some("bad".to_owned()),
        tensor_shape_problem: Some("bad".to_owned()),
        ..RouteCards::default()
    };
    assert_eq!(
        merged_choice(&base, Some(&base_split), &broken),
        (None, None)
    );
}
