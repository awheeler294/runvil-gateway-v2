//! Tests of the fake llama-server: starting, loading, the key, its records,
//! `--help`, `--version` and its zip; chats are in `chat`.

#[cfg(test)]
mod chat;
#[cfg(test)]
mod harness;

// Helpers unwrap like the tests do, so they sit in a test module, where
// clippy allows it.
#[cfg(test)]
mod tests {
    use std::time::Duration;

    use crate::harness::{self, Installed, KEY, client, eventually};
    use gateway_fakes::TestDir;
    use gateway_fakes::llama::{self, Args, Control, Mode, Start};

    #[tokio::test]
    async fn stays_loading_until_released_and_records_the_start() {
        let control = Control::every_start(Start {
            load_until_released: true,
            ..Start::default()
        });
        let fake = Installed::new("loads-until-released", &control);
        let running = fake.start(&["-c", "16384", "--frobnicate", "7"]);
        assert_eq!(running.wait_listening().await, 503);
        let body = client()
            .get(running.url("/health"))
            .send()
            .await
            .unwrap()
            .text()
            .await
            .unwrap();
        assert!(body.contains("Loading model"), "{body}");
        eventually("progress lines", || {
            running.process.stdout().contains("loading model tensors")
        })
        .await;
        assert_eq!(running.get_status("/health").await, Some(503));
        llama::release_load(&fake.state).unwrap();
        running.wait_ready().await;
        eventually("the listening line", || {
            running.process.stdout().contains("server is listening")
        })
        .await;

        let runs = llama::runs(&fake.state).unwrap();
        assert_eq!(runs.len(), 1);
        let run = &runs[0];
        assert_eq!(run.start, Some(0));
        assert_eq!(run.pid, running.process.id());
        assert_eq!(run.api_key.as_deref(), Some(KEY));
        assert_eq!(run.args.port, Some(running.port));
        assert_eq!(run.args.ctx_size, Some(16384));
        assert_eq!(run.args.alias.as_deref(), Some("test-model"));
        assert_eq!(run.args.unknown_flags, vec!["--frobnicate"]);
        assert_eq!(run.args.argv[0], "-m");
        assert!(llama::requests(&fake.state).unwrap().len() >= 2);
        running.stop();
        fake.remove();
    }

    #[tokio::test]
    async fn a_slow_load_is_ready_no_sooner_than_told() {
        let control = Control::every_start(Start {
            load_ms: 700,
            ..Start::default()
        });
        let fake = Installed::new("loads-slowly", &control);
        let started = std::time::Instant::now();
        let running = fake.start(&[]);
        running.wait_ready().await;
        assert!(started.elapsed() >= Duration::from_millis(700));
        running.stop();
        fake.remove();
    }

    #[tokio::test]
    async fn needs_the_key_except_for_health() {
        let fake = Installed::new("needs-key", &Control::default());
        let running = fake.start(&["-c", "8192", "-np", "2"]);
        running.wait_ready().await;
        let refused = client().get(running.url("/props")).send().await.unwrap();
        assert_eq!(refused.status().as_u16(), 401);
        let wrong = client()
            .get(running.url("/props"))
            .bearer_auth("wrong")
            .send()
            .await
            .unwrap();
        assert_eq!(wrong.status().as_u16(), 401);
        let health = client().get(running.url("/health")).send().await.unwrap();
        assert_eq!(health.status().as_u16(), 200);

        let props: serde_json::Value = serde_json::from_str(
            &client()
                .get(running.url("/props"))
                .bearer_auth(KEY)
                .send()
                .await
                .unwrap()
                .text()
                .await
                .unwrap(),
        )
        .unwrap();
        assert_eq!(props["default_generation_settings"]["n_ctx"], 8192);
        assert_eq!(props["total_slots"], 2);
        assert_eq!(props["model_alias"], "test-model");
        assert!(
            props["chat_template"]
                .as_str()
                .unwrap()
                .contains("enable_thinking")
        );
        let models = client()
            .get(running.url("/v1/models"))
            .bearer_auth(KEY)
            .send()
            .await
            .unwrap()
            .text()
            .await
            .unwrap();
        assert!(models.contains("\"id\":\"test-model\""), "{models}");
        assert_eq!(running.get_status("/nothing").await, Some(404));
        let recorded = llama::requests(&fake.state).unwrap();
        assert!(recorded.iter().any(|request| request.path() == "/props"
            && request.header("authorization") == Some(&format!("Bearer {KEY}"))));
        running.stop();
        fake.remove();
    }

    #[tokio::test]
    async fn crashes_at_start_then_starts_normally() {
        let control = Control {
            starts: vec![
                Start {
                    crash_at_start: Some(7),
                    ..Start::default()
                },
                Start::default(),
            ],
            ..Control::default()
        };
        let fake = Installed::new("crash-at-start", &control);
        let mut first = fake.start(&[]);
        let status = first.process.wait(Duration::from_secs(60)).unwrap();
        assert_eq!(status.code(), Some(7));
        assert!(first.process.stderr().contains("crashing at start"));
        let second = fake.start(&[]);
        second.wait_ready().await;
        let starts: Vec<_> = llama::runs(&fake.state)
            .unwrap()
            .iter()
            .map(|run| run.start)
            .collect();
        assert_eq!(starts, vec![Some(0), Some(1)]);
        second.stop();
        fake.remove();
    }

    #[tokio::test]
    async fn hangs_at_start_when_never_ready() {
        let control = Control::every_start(Start {
            never_ready: true,
            quiet_load: true,
            ..Start::default()
        });
        let fake = Installed::new("never-ready", &control);
        let running = fake.start(&[]);
        running.wait_listening().await;
        tokio::time::sleep(Duration::from_millis(500)).await;
        assert_eq!(running.get_status("/health").await, Some(503));
        assert_eq!(running.get_status("/props").await, Some(503));
        assert!(!running.process.stdout().contains("loading model tensors"));
        running.stop();
        fake.remove();
    }

    #[tokio::test]
    async fn refuses_a_missing_model_file() {
        let fake = Installed::new("missing-model", &Control::default());
        let missing = fake.dir.join("missing.gguf");
        let (status, process) = fake.run(&["-m", &missing.to_string_lossy(), "--port", "0"]);
        assert_eq!(status.code(), Some(1));
        assert!(process.stderr().contains("failed to open GGUF file"));
        fake.remove();
    }

    #[tokio::test]
    async fn answers_help_and_version() {
        let control = Control {
            version_exit_code: 5,
            ..Control::default()
        };
        let fake = Installed::new("help-version", &control);
        let (status, help) = fake.run(&["--help"]);
        assert!(status.success());
        assert!(help.stdout().lines().any(|line| line.starts_with("-c,")));
        let (status, version) = fake.run(&["--version"]);
        assert_eq!(status.code(), Some(5));
        assert!(version.stderr().contains("version: 1 (fake)"));
        let modes: Vec<(Mode, Option<usize>)> = llama::runs(&fake.state)
            .unwrap()
            .iter()
            .map(|run| (run.args.mode, run.start))
            .collect();
        assert_eq!(modes, vec![(Mode::Help, None), (Mode::Version, None)]);
        fake.remove();
    }

    /// Packs the fake with `packing`, checks each entry's method, unpacks it
    /// and runs the unpacked program, which records into the state folder.
    fn zip_round_trip(test: &str, packing: llama::Packing, method: zip::CompressionMethod) {
        let dir = TestDir::new(test).unwrap();
        let state = dir.make_dir("state").unwrap();
        let bytes = llama::llama_zip_packed(&harness::exe(), &state, packing).unwrap();
        let unpacked = dir.make_dir("unpacked").unwrap();
        let mut archive = zip::ZipArchive::new(std::io::Cursor::new(bytes)).unwrap();
        for name in [llama::program_name(), llama::POINTER_FILE] {
            assert_eq!(
                archive.by_name(name).unwrap().compression(),
                method,
                "{name}"
            );
        }
        archive.extract(&unpacked).unwrap();
        let program = unpacked.join(llama::program_name());
        let output = std::process::Command::new(&program)
            .arg("--version")
            .output()
            .unwrap();
        assert!(output.status.success());
        let runs = llama::runs(&state).unwrap();
        assert_eq!(runs.len(), 1);
        assert_eq!(
            std::fs::canonicalize(&runs[0].program).unwrap(),
            std::fs::canonicalize(&program).unwrap()
        );
        assert_eq!(runs[0].args, Args::parse(vec!["--version".to_owned()]));
        dir.remove().unwrap();
    }

    #[tokio::test]
    async fn its_zip_is_deflated_like_llama_cpps() {
        assert_eq!(llama::Packing::default(), llama::Packing::Deflated);
        zip_round_trip(
            "zip-deflated",
            llama::Packing::Deflated,
            zip::CompressionMethod::Deflated,
        );
    }

    #[tokio::test]
    async fn its_zip_can_be_stored() {
        zip_round_trip(
            "zip-stored",
            llama::Packing::Stored,
            zip::CompressionMethod::Stored,
        );
    }

    #[tokio::test]
    async fn prints_a_device_list_its_own_or_the_one_it_is_given() {
        let fake = Installed::new("devices", &Control::default());
        let (status, devices) = fake.run(&["--list-devices"]);
        assert!(status.success());
        assert_eq!(devices.stdout().trim_end(), llama::DEVICES.trim_end());
        fake.remove();
        let control = Control {
            devices: Some("Vulkan1: Other (1 MiB, 1 MiB free)".to_owned()),
            list_devices_exit_code: 4,
            ..Control::default()
        };
        let fake = Installed::new("devices-given", &control);
        let (status, devices) = fake.run(&["--list-devices"]);
        assert_eq!(status.code(), Some(4));
        assert_eq!(
            devices.stdout().trim_end(),
            "Vulkan1: Other (1 MiB, 1 MiB free)"
        );
        let modes: Vec<(Mode, Option<usize>)> = llama::runs(&fake.state)
            .unwrap()
            .iter()
            .map(|run| (run.args.mode, run.start))
            .collect();
        assert_eq!(modes, vec![(Mode::ListDevices, None)]);
        fake.remove();
    }

    #[tokio::test]
    async fn prints_the_help_text_it_is_given() {
        let control = Control {
            help: Some("-x,    --only-this N   the one option".to_owned()),
            ..Control::default()
        };
        let fake = Installed::new("custom-help", &control);
        let (status, help) = fake.run(&["--help"]);
        assert!(status.success());
        assert_eq!(
            help.stdout().trim_end(),
            "-x,    --only-this N   the one option"
        );
        fake.remove();
    }

    #[tokio::test]
    async fn refuses_to_start_without_a_pointer_file() {
        let dir = TestDir::new("no-pointer").unwrap();
        let program = dir.join(llama::program_name());
        std::fs::copy(harness::exe(), &program).unwrap();
        let output = std::process::Command::new(&program)
            .arg("--version")
            .output()
            .unwrap();
        assert_eq!(output.status.code(), Some(2));
        let stderr = String::from_utf8_lossy(&output.stderr);
        assert!(stderr.contains(llama::POINTER_FILE), "{stderr}");
        let left: Vec<_> = std::fs::read_dir(dir.path())
            .unwrap()
            .map(|entry| entry.unwrap().file_name())
            .collect();
        assert_eq!(left, vec![std::ffi::OsString::from(llama::program_name())]);
        dir.remove().unwrap();
    }
}
