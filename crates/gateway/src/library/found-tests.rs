use std::fs;
use std::path::{Path, PathBuf};

use super::{ENTRIES, downloads, entries, version};
use crate::llama::scratch::Scratch;

/// Writes a download of `org/repo:quant` into `models`: `files` (path in
/// the repo, bytes) and the projector, with its record unless `record` is
/// false. Returns the repo's folder.
pub(crate) fn download(
    models: &Path,
    (org, repo, quant): (&str, &str, &str),
    files: &[(&str, &[u8])],
    projector: Option<(&str, &[u8])>,
    record: bool,
) -> PathBuf {
    let repo_dir = models.join(org).join(repo);
    let entry = |(path, bytes): (&str, &[u8])| {
        let place = repo_dir.join(path);
        fs::create_dir_all(place.parent().unwrap()).unwrap();
        fs::write(&place, bytes).unwrap();
        serde_json::json!({"path": path, "size": bytes.len(), "sha256": null})
    };
    let model: Vec<_> = files.iter().map(|file| entry(*file)).collect();
    let mmproj = projector.map(entry);
    if record {
        let text = serde_json::json!({"model": model, "mmproj": mmproj, "helpers": []});
        fs::write(
            repo_dir.join(format!(".runvil-{quant}.json")),
            serde_json::to_vec_pretty(&text).unwrap(),
        )
        .unwrap();
    }
    repo_dir
}

#[test]
fn s19_7_a_recorded_download_with_every_file_is_a_model() {
    let scratch = Scratch::new("found-recorded");
    let models = scratch.join("models");
    let repo_dir = download(
        &models,
        ("acme", "Tiny-GGUF", "Q8_0"),
        &[("Tiny-Q8_0.gguf", b"model bytes")],
        Some(("mmproj-Tiny-f16.gguf", b"eyes")),
        true,
    );
    let found = downloads(&models);
    assert_eq!(found.len(), 1);
    let version = &found[0];
    assert_eq!(version.name(), "acme/Tiny-GGUF:Q8_0");
    assert_eq!(version.files, [repo_dir.join("Tiny-Q8_0.gguf")]);
    assert_eq!(
        version.projector,
        Some(repo_dir.join("mmproj-Tiny-f16.gguf"))
    );
    assert_eq!(version.size, 11 + 4);
    assert_eq!(version.all_files().len(), 2);
}

#[test]
fn s19_7_missing_or_wrong_sized_files_and_marks_leave_a_version_out() {
    let scratch = Scratch::new("found-incomplete");
    let models = scratch.join("models");
    let repo_dir = download(
        &models,
        ("acme", "Split-GGUF", "Q4_K_M"),
        &[
            ("Q4_K_M/S-00001-of-00002.gguf", b"one"),
            ("Q4_K_M/S-00002-of-00002.gguf", b"two"),
        ],
        None,
        true,
    );
    assert_eq!(downloads(&models).len(), 1);
    assert_eq!(downloads(&models)[0].files.len(), 2);
    fs::write(repo_dir.join("Q4_K_M/S-00002-of-00002.gguf"), b"cut").unwrap();
    fs::write(repo_dir.join("Q4_K_M/S-00002-of-00002.gguf"), b"tw").unwrap();
    assert!(downloads(&models).is_empty(), "a wrong size is not a copy");
    fs::write(repo_dir.join("Q4_K_M/S-00002-of-00002.gguf"), b"two").unwrap();
    fs::write(repo_dir.join(".runvil-q4_k_m.cancelled"), b"{}").unwrap();
    assert!(
        downloads(&models).is_empty(),
        "a download mark, any letter case"
    );
}

#[test]
fn s19_7_records_that_lead_outside_or_are_not_records_are_ignored() {
    let scratch = Scratch::new("found-hostile");
    let models = scratch.join("models");
    let repo_dir = models.join("acme").join("Bad-GGUF");
    fs::create_dir_all(&repo_dir).unwrap();
    fs::write(scratch.join("outside.gguf"), b"x").unwrap();
    let escape = serde_json::json!({"model": [{"path": "../../../outside.gguf", "size": 1, "sha256": null}], "mmproj": null, "helpers": []});
    fs::write(repo_dir.join(".runvil-Q1.json"), escape.to_string()).unwrap();
    fs::write(repo_dir.join(".runvil-Q2.json"), b"not json").unwrap();
    let empty = serde_json::json!({"model": [], "mmproj": null, "helpers": []});
    fs::write(repo_dir.join(".runvil-Q3.json"), empty.to_string()).unwrap();
    fs::write(repo_dir.join(".runvil-.json"), empty.to_string()).unwrap();
    fs::create_dir_all(models.join("not a repo").join("x")).unwrap();
    fs::write(models.join("loose.gguf"), b"x").unwrap();
    assert!(downloads(&models).is_empty());
    assert!(downloads(&scratch.join("missing")).is_empty());
}

#[test]
fn s19_7_a_settings_version_without_a_record_is_found_by_its_files() {
    let scratch = Scratch::new("found-unrecorded");
    let models = scratch.join("models");
    download(
        &models,
        ("Qwen", "Qwen3-4B-GGUF", "Q4_K_M"),
        &[
            ("Qwen3-4B-Q4_K_M.gguf", b"weights"),
            ("Qwen3-4B-Q8_0.gguf", b"w"),
        ],
        None,
        false,
    );
    assert!(
        downloads(&models).is_empty(),
        "no record: not listed as a download"
    );
    let found = version(&models, "Qwen", "Qwen3-4B-GGUF", "Q4_K_M").unwrap();
    assert_eq!(found.files.len(), 1);
    assert!(found.files[0].ends_with("Qwen3-4B-Q4_K_M.gguf"));
    assert_eq!(found.size, 7);
    assert_eq!(version(&models, "Qwen", "Qwen3-4B-GGUF", "Q6_K"), None);
    assert_eq!(version(&models, "..", "x", "Q4_K_M"), None);
}

#[test]
fn s19_7_a_folder_gives_its_first_entries_in_name_order() {
    let scratch = Scratch::new("found-entries");
    let folder = scratch.join("many");
    fs::create_dir_all(&folder).unwrap();
    for n in (0..ENTRIES + 5).rev() {
        fs::write(folder.join(format!("{n:05}")), b"").unwrap();
    }
    let listed = entries(&folder);
    let expected: Vec<String> = (0..ENTRIES).map(|n| format!("{n:05}")).collect();
    assert_eq!(listed, expected);
}
