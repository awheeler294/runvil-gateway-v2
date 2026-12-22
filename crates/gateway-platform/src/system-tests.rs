use super::System;
use crate::scratch::Scratch;
use serde_json::json;
#[tokio::test]
async fn s12_10_without_a_model_server_there_are_no_cards_and_the_hub_is_hugging_face() {
    let scratch = Scratch::new("system-report");
    let system = System::new(vec![scratch.join("models")]);
    let report = serde_json::to_value(system.report(true).await).unwrap();
    let keys: Vec<&str> = report
        .as_object()
        .unwrap()
        .keys()
        .map(String::as_str)
        .collect();
    assert_eq!(
        keys,
        [
            "cpu",
            "ram",
            "disk",
            "gpu_backend",
            "gpu_source",
            "gpu_note",
            "gpus",
            "hub"
        ]
    );
    assert_eq!(report["gpu_backend"], json!("unknown"));
    assert_eq!(report["gpu_source"], json!("none"));
    assert_eq!(report["gpu_note"], json!(null));
    assert_eq!(report["gpus"], json!([]));
    assert_eq!(report["hub"], json!("huggingface"));
    #[cfg(any(windows, target_os = "linux"))]
    {
        assert_eq!(
            report["disk"]["path"],
            json!(scratch.path().to_string_lossy()),
            "the models folder is located at its nearest existing parent"
        );
        let hidden = serde_json::to_value(system.report(false).await).unwrap();
        assert_eq!(hidden["disk"]["path"], json!(""));
    }
}

#[test]
fn s12_5_s12_9_a_probe_reading_is_none_without_a_vulkan_program() {
    let scratch = Scratch::new("probe-reading-none");
    let system = System::new(Vec::new());
    assert_eq!(system.vulkan_reading(&scratch.join("llama-server")), None);
    // A build without `ggml-vulkan` is a no-op too.
    let folder = scratch.join("cpu");
    std::fs::create_dir_all(&folder).unwrap();
    std::fs::write(folder.join("ggml-cpu.dll"), b"").unwrap();
    let program = folder.join("llama-server");
    system.use_program(Some(program.clone()));
    assert_eq!(system.vulkan_reading(&program), None);
}

#[test]
fn s12_5_s12_9_a_reading_updates_the_cache_only_while_its_program_is_in_use() {
    use super::VulkanReading;
    use super::vulkan::{Device, Read};

    let scratch = Scratch::new("probe-reading-cache");
    let system = System::new(Vec::new());
    let a = scratch.join("a/llama-server");
    let b = scratch.join("b/llama-server");
    let devices = Read {
        reading: VulkanReading::Devices,
        devices: vec![Device {
            index: 0,
            integrated: Some(true),
            free: 10,
            total: 20,
            name: "Chip".to_owned(),
        }],
        note: None,
    };
    let none = Read {
        reading: VulkanReading::NoDevice,
        devices: Vec::new(),
        note: None,
    };
    // No program in use yet: nothing is kept.
    system.remember_reading(&a, &devices);
    assert!(super::locked(&system.detections).last.is_none());
    // Another program is in use: `a`'s reading is not kept.
    system.use_program(Some(b.clone()));
    system.remember_reading(&a, &devices);
    assert!(super::locked(&system.detections).last.is_none());
    // `a` is in use: its devices become the last detection.
    system.use_program(Some(a.clone()));
    system.remember_reading(&a, &devices);
    {
        let detections = super::locked(&system.detections);
        let last = detections.last.as_ref().expect("last detection");
        assert_eq!(last.program, a);
        assert_eq!(last.found.cards.len(), 1);
        assert_eq!(last.found.cards[0].name, "Chip");
    }
    // A stale program's non-devices reading does not clear the cache.
    system.use_program(Some(b.clone()));
    system.remember_reading(&b, &devices);
    system.remember_reading(&a, &none);
    {
        let detections = super::locked(&system.detections);
        let last = detections.last.as_ref().expect("last detection");
        assert_eq!(last.program, b);
    }
    // The current program's non-devices reading clears it.
    system.use_program(Some(a.clone()));
    system.remember_reading(&a, &none);
    assert!(super::locked(&system.detections).last.is_none());
}

#[tokio::test]
async fn s12_10_a_program_that_cannot_run_gives_no_cards_and_its_reason() {
    let scratch = Scratch::new("system-no-program");
    let system = System::new(Vec::new());
    system.use_program(Some(scratch.join("llama-server.exe")));
    let report = serde_json::to_value(system.report(false).await).unwrap();
    assert_eq!(report["gpu_source"], json!("none"));
    assert_eq!(report["gpus"], json!([]));
    let note = report["gpu_note"].as_str().unwrap();
    assert!(
        note.starts_with("llama-server --list-devices failed ("),
        "{note}"
    );
    assert_eq!(
        report["disk"],
        json!({"path": null, "total_gb": null, "free_gb": null, "percent_used": null})
    );
}
