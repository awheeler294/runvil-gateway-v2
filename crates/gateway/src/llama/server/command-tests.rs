use std::ffi::{OsStr, OsString};
use std::path::Path;

use super::command;

#[test]
fn s1_7_s11_6_the_key_and_the_loads_environment_are_set() {
    let env = [(OsString::from("CUDA_VISIBLE_DEVICES"), OsString::from("-1"))];
    let args = [OsString::from("--metrics")];
    let built = command(
        Path::new("llama-server"),
        &args,
        "k".repeat(64).as_str(),
        &env,
    );
    let set: Vec<(&OsStr, Option<&OsStr>)> = built.get_envs().collect();
    let key = "k".repeat(64);
    assert!(
        set.contains(&(OsStr::new("LLAMA_API_KEY"), Some(OsStr::new(&key)))),
        "{set:?}"
    );
    assert!(
        set.contains(&(OsStr::new("CUDA_VISIBLE_DEVICES"), Some(OsStr::new("-1")))),
        "{set:?}"
    );
    assert_eq!(set.len(), 2, "{set:?}");
    let given: Vec<&OsStr> = built.get_args().collect();
    assert_eq!(given, [OsStr::new("--metrics")]);
    // Without a load environment, only the key.
    let built = command(Path::new("llama-server"), &args, "k", &[]);
    assert_eq!(built.get_envs().count(), 1);
}

#[test]
fn s9_9_s1_7_the_model_server_is_started_with_the_public_name() {
    let file = r"C:\Users\someone\.runvil\models\Hand-Q4_K_M.gguf";
    let given = super::arguments(file, Path::new(file), 8123, &[]);
    let at = given.iter().position(|arg| arg == "--alias").unwrap();
    assert_eq!(given[at + 1], "Hand-Q4_K_M");
    assert!(
        !given
            .iter()
            .skip(at + 1)
            .any(|arg| arg.to_string_lossy().contains("someone")),
        "{given:?}"
    );
    // Other names are their own public names.
    for name in ["m:Q4", "acme/Tiny-GGUF:Q4_K_M"] {
        let given = super::arguments(name, Path::new("C:/m.gguf"), 1, &[]);
        assert_eq!(given[7], name);
        assert_eq!(super::server_name(name), name);
    }
    assert_eq!(super::server_name(file), "Hand-Q4_K_M");
}
