use std::path::Path;

use super::{CoResidency, Loading};
use crate::settings::parse;

/// A settings file with `local` as its `[local]` section.
fn read(local: &str) -> Loading {
    let text = format!(
        "config-version = 0\n[server]\nbind = \"127.0.0.1:0\"\napi_key = \"loading-key-0123456789\"\n[local]\n{local}"
    );
    parse(Path::new("s.toml"), &text).unwrap().loading
}

#[test]
fn s2_23_the_loading_keys_left_out_have_their_defaults() {
    let loading = read("");
    assert_eq!(loading, Loading::default());
    assert_eq!(loading.max_loaded_models, 1);
    assert_eq!(loading.co_residency, CoResidency::Off);
    assert!(!loading.load_on_request);
    assert_eq!(loading.idle_unload_seconds, 0);
    assert!(loading.idle_unload_save_slots);
    assert!(!loading.idle_unload_requested_only);
}

#[test]
fn s2_23_the_loading_keys_written_are_read() {
    let loading = read(
        "max_loaded_models = 3\nco_residency = \"fit\"\nload_on_request = true\n\
         idle_unload_seconds = 90\nidle_unload_save_slots = false\nidle_unload_requested_only = true\n",
    );
    assert_eq!(loading.max_loaded_models, 3);
    assert_eq!(loading.co_residency, CoResidency::Fit);
    assert!(loading.load_on_request);
    assert_eq!(loading.idle_unload_seconds, 90);
    assert!(!loading.idle_unload_save_slots);
    assert!(loading.idle_unload_requested_only);
}

#[test]
fn s2_23_s10_11_zero_loaded_models_means_no_limit_and_always_is_read() {
    let loading = read("max_loaded_models = 0\nco_residency = \"always\"\n");
    assert_eq!(loading.max_loaded_models, 0);
    assert_eq!(loading.co_residency, CoResidency::Always);
    assert_eq!(CoResidency::Always.name(), "always");
    assert_eq!(CoResidency::Fit.name(), "fit");
    assert_eq!(CoResidency::Off.name(), "off");
}
