use std::fs;

use super::bytes_total;
use crate::llama::scratch::Scratch;

#[test]
fn s10_22_the_bytes_to_load_add_up_a_split_models_parts_and_its_projector() {
    let scratch = Scratch::new("bytes_total");
    let folder = scratch.path();
    let write = |name: &str, len: usize| {
        let path = folder.join(name);
        fs::write(&path, vec![0u8; len]).unwrap();
        path
    };
    let single = write("one.gguf", 10);
    let projector = write("mmproj-f16.gguf", 7);
    assert_eq!(bytes_total(&single, None), 10);
    assert_eq!(bytes_total(&single, Some(&projector)), 17);
    let first = write("Big-Q4-00001-of-00003.GGUF", 5);
    write("Big-Q4-00002-of-00003.GGUF", 6);
    write("Big-Q4-00003-of-00003.GGUF", 7);
    write("Big-Q4-00004-of-00003.GGUF", 100);
    assert_eq!(bytes_total(&first, Some(&projector)), 25);
    // A missing part, and a missing file, count as 0.
    let gap = write("Gap-00001-of-00002.gguf", 3);
    assert_eq!(bytes_total(&gap, None), 3);
    assert_eq!(bytes_total(&folder.join("none.gguf"), None), 0);
    // Only the first part names the others.
    let second = folder.join("Big-Q4-00002-of-00003.GGUF");
    assert_eq!(bytes_total(&second, None), 6);
}
