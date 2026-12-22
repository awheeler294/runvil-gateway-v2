//! Card choices on the Gateway side: reading a body's fields, merging them
//! over a model's choice, and the shared choice operation behind validate and
//! remembered calls.

use super::RouteCards;
use super::choice_over;
use super::chooses_cards;
use super::merged_choice;
use super::route_cards;
use super::shape_problems;
use crate::llama::models::Given;
use crate::settings::LocalModel;
use serde_json::json;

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
    // Both shape problems are reported in field order, `gpus` then
    // `tensor_split`.
    let both = route_cards(
        json!({"gpus": "0", "tensor_split": "3"})
            .as_object()
            .unwrap(),
    );
    assert_eq!(
        shape_problems(&both),
        [
            "`gpus` must be a list of whole numbers",
            "`tensor_split` must be a list of numbers",
        ]
    );
    // Empty gpus is given as clearing the choice.
    let empty = route_cards(json!({"gpus": []}).as_object().unwrap());
    assert_eq!(empty.gpus, Some(vec![]));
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

#[test]
fn s12_11_validate_merge_and_remembered_apply_share_one_choice_operation() {
    let base_gpus = [0i64, 1];
    let base_split = [3.0f64, 1.5];
    for (given_gpus, given_split) in [
        (None, None),
        (Some(Vec::new()), None),
        (Some(vec![2]), None),
        (None, Some(vec![2.0])),
        (Some(vec![2]), Some(vec![2.0])),
        (Some(Vec::new()), Some(vec![2.0])),
    ] {
        let route = RouteCards {
            gpus: given_gpus.clone(),
            tensor_split: given_split.clone(),
            ..RouteCards::default()
        };
        let shared = choice_over(
            &base_gpus,
            Some(&base_split),
            given_gpus.as_deref(),
            given_split.as_deref(),
        );
        assert_eq!(
            merged_choice(&base_gpus, Some(&base_split), &route),
            (Some(shared.0.clone()), shared.1.clone()),
            "{given_gpus:?} {given_split:?}"
        );

        let mut model = LocalModel {
            gpus: base_gpus.to_vec(),
            tensor_split: Some(base_split.to_vec()),
            ..LocalModel::default()
        };
        Given {
            gpus: given_gpus,
            tensor_split: given_split,
            ..Given::default()
        }
        .apply(&mut model);
        assert_eq!((model.gpus, model.tensor_split), shared);
    }
}

#[test]
fn s12_13_a_choice_asks_for_detection_only_when_gpus_or_split_is_given() {
    assert!(!chooses_cards(&[], None));
    assert!(chooses_cards(&[0], None));
    assert!(chooses_cards(&[], Some(&[1.0])));
    assert!(chooses_cards(&[0], Some(&[1.0])));
}
