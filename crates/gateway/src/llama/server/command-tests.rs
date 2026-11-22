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
