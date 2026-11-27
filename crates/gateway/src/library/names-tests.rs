use std::fs;

use crate::library::Library;
use crate::llama::models::Models;
use crate::llama::scratch::Scratch;
use crate::settings::LocalModel;

fn entry(name: &str) -> LocalModel {
    LocalModel {
        name: name.to_owned(),
        source: format!("C:/elsewhere/{name}.gguf"),
        ..LocalModel::default()
    }
}

#[test]
fn s9_1_s9_7_the_order_is_the_entries_then_the_last_list_read_without_reading_the_disk() {
    let scratch = Scratch::new("library-order");
    let models_dir = scratch.join("models");
    fs::create_dir_all(&models_dir).unwrap();
    fs::write(models_dir.join("b.gguf"), b"b").unwrap();
    fs::write(models_dir.join("a.gguf"), b"a").unwrap();
    let entries = vec![entry("z"), entry("y")];
    let library = Library::new(models_dir.clone(), entries, Models::new(Vec::new(), 0)).unwrap();
    // Before any look at the disk: the entries alone.
    assert_eq!(library.order(), ["z", "y"]);
    library.update_now();
    let a = models_dir.join("a.gguf").to_string_lossy().into_owned();
    let b = models_dir.join("b.gguf").to_string_lossy().into_owned();
    let found: Vec<String> = library
        .last_names()
        .into_iter()
        .filter(|name| name == &a || name == &b)
        .collect();
    assert_eq!(found.len(), 2, "{found:?}");
    let mut expected = vec!["z".to_owned(), "y".to_owned()];
    expected.extend(found);
    assert_eq!(library.order(), expected);
    // A file added since is not known until the library looks again
    // (decision 505); the entries follow an apply at once.
    fs::write(models_dir.join("c.gguf"), b"c").unwrap();
    library.set_local_models(vec![entry("y"), entry("x")]);
    let order = library.order();
    assert_eq!(order[..2], ["y", "x"]);
    assert_eq!(order.len(), 4, "{order:?}");
}
