//! Card choice rules: S-12.11's shared choice merge, S-12.12 without the
//! cards, and S-12.13 against the cards, message by message.

use super::against_cards;
use super::choice_over;
use super::gpus_problem;
use super::tensor_choice_problem;
use super::tensor_count_problem;
use super::tensor_split_problem;
use gateway_platform::Card;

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
fn s12_11_choice_over_replaces_fields_and_clears_on_empty_gpus() {
    assert_eq!(
        choice_over(&[0, 1], Some(&[3.0, 1.5]), Some(&[]), None),
        (Vec::new(), None)
    );
    // A field not given keeps the base value.
    assert_eq!(
        choice_over(&[0, 1], Some(&[3.0, 1.5]), None, None),
        (vec![0, 1], Some(vec![3.0, 1.5]))
    );
    assert_eq!(
        choice_over(&[0, 1], Some(&[3.0, 1.5]), Some(&[2]), None),
        (vec![2], Some(vec![3.0, 1.5]))
    );
    assert_eq!(
        choice_over(&[0, 1], Some(&[3.0, 1.5]), None, Some(&[2.0])),
        (vec![0, 1], Some(vec![2.0]))
    );
    // A split given with empty gpus is kept, not cleared.
    assert_eq!(
        choice_over(&[0, 1], Some(&[3.0, 1.5]), Some(&[]), Some(&[2.0])),
        (Vec::new(), Some(vec![2.0]))
    );
    // Empty base gpus are not a given clearing when no gpus field is given.
    assert_eq!(
        choice_over(&[], Some(&[3.0]), None, None),
        (Vec::new(), Some(vec![3.0]))
    );
    assert_eq!(choice_over(&[0], None, Some(&[1]), None), (vec![1], None));
}
