//! The speech load's failures and stops from outside (S-23.4, S-23.5,
//! S-1.24, S-1.2): each failure is logged at error level naming its step
//! and leaves the Gateway serving; a checksum mismatch removes the file; a
//! stop cancels the downloads and the next start resumes them; speech loads
//! beside a start-up local model's download.

use std::fs;
use std::path::PathBuf;
use std::time::{Duration, Instant};

use gateway_conformance::discovery::start_live;
use gateway_conformance::http::{post_shutdown, request};
use gateway_conformance::{GatewayCommand, fake_exe};
use gateway_fakes::hf::{self, FileOptions, HfConfig};
use gateway_fakes::llama::{Control, Start};
use gateway_fakes::sha256_hex;
use serde_json::json;

use super::kit::{
    ACCURATE_FILE, BACKGROUND, FAST_FILE, Plan, accurate, command, cpu_build, finish, gets_ending,
    hf_root, launch, model_place, pinned, read, runvil, vad_key, wait_for_log, wait_for_ready,
    wait_for_status, zip_key, zip_name, zip_place,
};
use super::load::holding;

/// Waits until the speech load has ended without speech, and checks the
/// Gateway still serves.
fn ended_unavailable(found: &gateway_conformance::discovery::Discovery) {
    let status = wait_for_status(found, "done loading", |status| {
        status["endpoints"][3]["provisioning"] == false
    });
    assert_eq!(status["speech"]["ready"], false, "{status}");
    assert_eq!(
        request(found.port, "GET", "/health", &[]).unwrap().status,
        200
    );
    assert_eq!(read(found, "/v1/models")["data"], json!([]));
}

#[test]
fn s23_5_each_failure_is_logged_naming_its_step_and_the_gateway_stays_up() {
    // Opening the program's files: the speech folder's place is a file.
    let kit = super::kit::kit("s23_5_fails_opening", &Plan::default(), "speech");
    fs::create_dir_all(runvil(&kit.home)).unwrap();
    fs::write(runvil(&kit.home).join("whisper.cpp"), b"in the way").unwrap();
    let (gateway, found) = launch(&kit);
    let log = wait_for_log(
        &kit.home,
        "speech failed to load while opening the program's files: ",
    );
    assert!(log.contains(" ERROR "), "{log}");
    ended_unavailable(&found);
    assert!(gets_ending(&kit.home, ".zip").is_empty());
    finish(kit, gateway);

    // Getting the speech runtime: the zip fails its pin and is removed.
    let kit = super::kit::kit("s23_5_fails_runtime", &Plan::default(), "speech");
    let wrong = format!("{},{}", "0".repeat(64), sha256_hex(super::kit::VAD));
    let command = command(&kit).env("RUNVIL_GATEWAY_TEST_SPEECH_STAND_IN", wrong);
    let (gateway, found) = start_live(&kit.home, command).unwrap();
    let log = wait_for_log(
        &kit.home,
        "speech failed to load while getting the speech runtime: ",
    );
    assert!(log.contains("failed its checksum"), "{log}");
    ended_unavailable(&found);
    let zip = zip_place(&kit.home, cpu_build());
    assert!(!zip.exists());
    assert!(!PathBuf::from(format!("{}.part", zip.display())).exists());
    assert!(gets_ending(&kit.home, FAST_FILE).is_empty());
    finish(kit, gateway);

    // Getting a named speech model: a link elsewhere without a pin.
    let plan = Plan {
        models: Some(
            "[[stt_model]]\nname = \"fast-ears\"\nrole = \"interim\"\n\
             source = \"https://files.example/ears.bin\"\n\n"
                .to_owned()
                + &pinned("slow-ears", "final", ACCURATE_FILE, &accurate()),
        ),
        ..Plan::default()
    };
    let kit = super::kit::kit("s23_5_fails_model", &plan, "speech");
    let (gateway, found) = launch(&kit);
    wait_for_log(
        &kit.home,
        "speech failed to load while getting the speech model \"fast-ears\": stt_model \"fast-ears\": an https source needs a sha256 pin",
    );
    ended_unavailable(&found);
    finish(kit, gateway);

    // Loading the speech engine, with an explicit cuda (D-121): the fast
    // model's file is no script.
    let plan = Plan {
        stt: "whisper_backend = \"cuda\"".to_owned(),
        fast: b"not a script".to_vec(),
        ..Plan::default()
    };
    let kit = super::kit::kit("s23_5_fails_engine", &plan, "speech");
    let (gateway, found) = launch(&kit);
    wait_for_log(
        &kit.home,
        "speech failed to load while loading the speech engine: The CUDA build of the speech runtime could not start on this computer (",
    );
    ended_unavailable(&found);
    // Never retried while it runs.
    std::thread::sleep(Duration::from_millis(500));
    let log = super::kit::log(&kit.home);
    assert!(
        log.contains("). Set [stt] whisper_backend to \"auto\" or \"cpu\"."),
        "{log}"
    );
    assert_eq!(log.matches("speech failed to load").count(), 1, "{log}");
    finish(kit, gateway);
}

#[test]
fn s23_5_s1_24_a_stop_cancels_the_download_and_the_next_start_resumes_it() {
    // A large script, sent slowly: valid JSON followed by spaces.
    let mut fast = super::kit::script(&["ask", "not"]);
    fast.extend(std::iter::repeat_n(b' ', 400_000));
    let mut config = HfConfig::default();
    config.files.insert(
        super::kit::model_key(FAST_FILE),
        FileOptions {
            bytes_per_second: Some(50_000),
            ..FileOptions::default()
        },
    );
    let plan = Plan {
        fast: fast.clone(),
        hf: config,
        ..Plan::default()
    };
    let kit = super::kit::kit("s23_5_a_stop_cancels_the_download", &plan, "speech");
    let target = model_place(&kit.home, FAST_FILE);
    let part = PathBuf::from(format!("{}.part", target.display()));
    let (gateway, found) = launch(&kit);
    let started = Instant::now();
    while fs::metadata(&part).map_or(0, |meta| meta.len()) == 0 {
        assert!(started.elapsed() < BACKGROUND, "the download never began");
        std::thread::sleep(Duration::from_millis(20));
    }
    let answer = post_shutdown(found.port, Some(&found.api_key)).unwrap();
    assert_eq!(answer.status, 202);
    let finished = gateway.wait(Duration::from_secs(20)).unwrap();
    assert!(finished.status.success());
    let kept = fs::metadata(&part).unwrap().len();
    assert!(
        kept > 0 && kept < u64::try_from(fast.len()).unwrap(),
        "{kept}"
    );
    assert!(!target.exists());
    // The next start resumes where the stop left it.
    hf::write_config(&hf_root(&kit.home), &HfConfig::default()).unwrap();
    fs::remove_file(gateway_conformance::discovery::log_path(&kit.home)).unwrap();
    let (gateway, found) = launch(&kit);
    wait_for_ready(&found);
    let gets = gets_ending(&kit.home, FAST_FILE);
    let range = gets
        .last()
        .and_then(|get| get.header("range"))
        .unwrap_or_default();
    let from: u64 = range
        .trim_start_matches("bytes=")
        .trim_end_matches('-')
        .parse()
        .unwrap_or(0);
    assert!(from >= kept, "{range}");
    assert_eq!(fs::read(&target).unwrap(), fast);
    finish(kit, gateway);
}

/// The model the profile also loads, from the fake Hugging Face.
const LOCAL: &str = "Qwen/Qwen3-4B-GGUF:Q4_K_M";
const LOCAL_FILE: &str = "Qwen3-4B-Q4_K_M.gguf";

/// A kit whose profile `speech` also loads [`LOCAL`] from the fake, which
/// runs as `hf` says, with the fake llama-server installed (its state
/// folder returned), so the local load starts at once.
fn with_local(test: &str, hf: HfConfig) -> (super::kit::Kit, PathBuf) {
    let plan = Plan {
        local: (
            format!(
                "[[local_model]]\nname = \"{LOCAL}\"\nsource = \"{LOCAL}\"\ncontext = 16384\n\n"
            ),
            vec![LOCAL.to_owned()],
        ),
        hf,
        ..Plan::default()
    };
    let kit = super::kit::kit(test, &plan, "speech");
    let repo = "Qwen/Qwen3-4B-GGUF";
    hf::add_file(&hf_root(&kit.home), repo, LOCAL_FILE, b"GGUF model").unwrap();
    let bin = kit.home.root().join("llama-bin");
    let state = kit.home.root().join("llama-state");
    fs::create_dir_all(&bin).unwrap();
    fs::create_dir_all(&state).unwrap();
    gateway_fakes::llama::install(&fake_exe("fake-llama-server").unwrap(), &bin, &state).unwrap();
    (kit, state)
}

/// A Gateway in `kit`'s home that finds the fake llama-server.
fn launch_with_local(
    kit: &super::kit::Kit,
) -> (
    gateway_conformance::RunningGateway,
    gateway_conformance::discovery::Discovery,
) {
    let program = kit
        .home
        .root()
        .join("llama-bin")
        .join(gateway_fakes::llama::program_name());
    let command: GatewayCommand<'_> = command(kit).env("RUNVIL_LLAMA_SERVER", program);
    start_live(&kit.home, command).unwrap()
}

/// S-1.2: speech loads beside a start-up local model's download, not after
/// it. The first half of runvil-workshop#16
/// (https://github.com/cppalliance/runvil-workshop/issues/16).
#[test]
fn s1_2_speech_loads_beside_a_local_model_s_download() {
    let gate = "release-the-local-model";
    let hf = holding(&format!("Qwen/Qwen3-4B-GGUF/{LOCAL_FILE}"), gate);
    let (kit, _) = with_local("s1_2_speech_beside_a_local_download", hf);
    let (gateway, found) = launch_with_local(&kit);
    super::kit::wait_for_get(&kit.home, LOCAL_FILE);
    let status = wait_for_ready(&found);
    assert_eq!(status["loading_models"], json!([LOCAL]), "{status}");
    assert!(!gets_ending(&kit.home, &zip_name(cpu_build())).is_empty());
    fs::write(hf_root(&kit.home).join(gate), b"").unwrap();
    finish(kit, gateway);
}

/// S-1.2, S-10.23, C-7.4: while a local model and speech load together the
/// text is that of the one that began last (the local model's, whatever
/// speech does meanwhile); when the local load ends, speech's text shows.
#[test]
fn s1_2_c7_4_a_local_load_ending_leaves_the_speech_load_s_text() {
    let (runtime_gate, vad_gate) = ("release-the-runtime", "release-the-vad");
    let mut hf = holding(&zip_key(cpu_build()), runtime_gate);
    hf.files.insert(
        vad_key(),
        FileOptions {
            wait_for: Some(vad_gate.to_owned()),
            ..FileOptions::default()
        },
    );
    let (kit, state) = with_local("s1_2_a_local_load_leaves_speech_text", hf);
    let held = Start {
        load_until_released: true,
        ..Start::default()
    };
    gateway_fakes::llama::write_control(&state, &Control::every_start(held)).unwrap();
    let (gateway, found) = launch_with_local(&kit);
    let starting = format!("Starting {LOCAL}");
    wait_for_status(&found, "starting the local model", |status| {
        status["progress"]["text"] == starting.as_str()
    });
    fs::write(hf_root(&kit.home).join(runtime_gate), b"").unwrap();
    let speech = "Getting the voice-activity model";
    // Speech goes on to its next step (its voice-activity file is asked
    // for, and held), but the local load began last, so its text stays
    // while it loads. Were the last writer to win, the status would now
    // be speech's.
    super::kit::wait_for_get(&kit.home, super::kit::VAD_FILE);
    let status = read(&found, "/admin/status");
    assert_eq!(status["progress"]["text"], starting.as_str(), "{status}");
    gateway_fakes::llama::release_load(&state).unwrap();
    let status = wait_for_status(&found, "done loading the local model", |status| {
        status["loading_models"] == json!([]) && status["progress"]["text"] == speech
    });
    assert_eq!(
        status["progress"],
        json!({"busy": true, "text": speech}),
        "{status}"
    );
    fs::write(hf_root(&kit.home).join(vad_gate), b"").unwrap();
    wait_for_ready(&found);
    finish(kit, gateway);
}

/// S-23.5: dictation works while a start-up local model is still
/// downloading: a session opens, hears speech and completes its item. The
/// second half of runvil-workshop#16
/// (https://github.com/cppalliance/runvil-workshop/issues/16).
#[test]
fn s23_5_dictation_works_while_a_model_downloads() {
    use super::live::{append, block_on, loud, next_event, open_keyed, until};
    let gate = "release-the-local-model";
    let hf = holding(&format!("Qwen/Qwen3-4B-GGUF/{LOCAL_FILE}"), gate);
    let (kit, _) = with_local("s23_5_dictation_while_a_model_downloads", hf);
    let (gateway, found) = launch_with_local(&kit);
    super::kit::wait_for_get(&kit.home, LOCAL_FILE);
    wait_for_ready(&found);
    block_on(async {
        let mut socket = open_keyed(&found).await;
        assert_eq!(next_event(&mut socket).await["type"], "session.created");
        append(&mut socket, &loud(1_000)).await;
        let commit = json!({"type": "input_audio_buffer.commit"});
        super::live::send(&mut socket, &commit).await;
        let (done, _) = until(
            &mut socket,
            "conversation.item.input_audio_transcription.completed",
        )
        .await;
        assert_eq!(done["transcript"], "ask", "{done}");
    });
    let status = read(&found, "/admin/status");
    assert_eq!(
        status["loading_models"],
        json!([LOCAL]),
        "still downloading: {status}"
    );
    fs::write(hf_root(&kit.home).join(gate), b"").unwrap();
    finish(kit, gateway);
}
