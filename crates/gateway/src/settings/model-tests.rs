use std::path::Path;

use super::{GpuLayers, LocalModel};
use crate::settings::parse;

/// The one `[[local_model]]` entry of a settings file, written `lines`
/// after its name and source.
fn entry(lines: &str) -> LocalModel {
    let text = format!(
        "config-version = 0\n[server]\napi_key = \"k\"\n\
         [[local_model]]\nname = \"m\"\nsource = \"C:/m.gguf\"\n{lines}"
    );
    parse(Path::new("s.toml"), &text)
        .unwrap()
        .local_models
        .remove(0)
}

#[test]
fn s11_1_left_out_keys_take_this_specs_defaults() {
    // Left out: the model server's own slots, automatic placement, flash
    // attention on, and no longest reply; not the existing Gateway's own
    // defaults (99 layers, compressed memory).
    let plain = entry("");
    assert_eq!(plain.parallel, None);
    assert_eq!(plain.gpu_layers, GpuLayers::Auto);
    assert!(plain.flash_attention());
    assert_eq!(plain.n_predict, None);
    assert_eq!((plain.key_format(), plain.value_format()), (None, None));
    // `"auto"` is the same as leaving it out.
    assert_eq!(entry("gpu_layers = \"auto\"\n").gpu_layers, GpuLayers::Auto);
    // Each key as written.
    let told = entry(
        "parallel = 2\ngpu_layers = 99\nflash_attention = false\nn_predict = 512\n\
         cache_type_k = \"q8_0\"\ncache_type_v = \"q4_0\"\n",
    );
    assert_eq!(told.parallel, Some(2));
    assert_eq!(told.gpu_layers, GpuLayers::Layers(99));
    assert!(!told.flash_attention());
    assert_eq!(told.n_predict, Some(512));
    assert_eq!(
        (told.key_format(), told.value_format()),
        (Some("q8_0"), Some("q4_0"))
    );
    assert_eq!(entry("gpu_layers = 0\n").gpu_layers, GpuLayers::Layers(0));
    assert_eq!(entry("gpu_layers = -1\n").gpu_layers, GpuLayers::LlamaCpp);
    assert!(entry("flash_attention = true\n").flash_attention());
    assert_eq!(entry("n_predict = -1\n").n_predict, Some(-1));
    // The default entry is the same as one with every key left out.
    assert_eq!(
        LocalModel {
            name: "m".to_owned(),
            source: "C:/m.gguf".to_owned(),
            ..LocalModel::default()
        },
        plain
    );
}
