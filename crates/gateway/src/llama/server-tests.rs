use std::ffi::OsString;
use std::path::Path;

use super::arguments;
use super::props::read_props;

fn texts(args: &[OsString]) -> Vec<String> {
    args.iter()
        .map(|arg| arg.to_string_lossy().into_owned())
        .collect()
}

#[test]
fn s1_7_s11_4_the_command_line_is_the_fixed_start_then_the_load_options() {
    let file = Path::new("C:/models/m.gguf");
    assert_eq!(
        texts(&arguments(
            "m:Q4",
            file,
            8123,
            Some(16_384),
            &["--metrics".into()]
        )),
        [
            "-m",
            "C:/models/m.gguf",
            "--host",
            "127.0.0.1",
            "--port",
            "8123",
            "--alias",
            "m:Q4",
            "--jinja",
            "--no-webui",
            "-c",
            "16384",
            "--fit",
            "on",
            "--metrics",
        ]
    );
    // No context set: no `-c`, the model server uses its own (S-11.4).
    let args = texts(&arguments("m", file, 9000, None, &[]));
    assert!(!args.contains(&"-c".to_owned()), "{args:?}");
    assert_eq!(args[args.len() - 2..], ["--fit", "on"]);
}

#[test]
fn s9_2_s6_21_the_context_and_template_are_read_from_props() {
    let body = br#"{"default_generation_settings": {"n_ctx": 16384}, "chat_template": "{{ x }}"}"#;
    assert_eq!(read_props(body), (Some(16_384), Some("{{ x }}".to_owned())));
    assert_eq!(
        read_props(br#"{"default_generation_settings": {"n_ctx": 0}, "chat_template": ""}"#),
        (None, None)
    );
    assert_eq!(read_props(b"not json"), (None, None));
    assert_eq!(read_props(b"{}"), (None, None));
}

#[cfg(windows)]
#[test]
fn s1_20_a_model_server_let_go_of_without_stopping_is_ended() {
    use std::io::Read as _;
    use std::process::{Command, Stdio};
    use std::sync::Mutex;
    use std::sync::atomic::AtomicBool;
    use std::time::Duration;

    use super::Server;
    use crate::llama::output::Output;

    let mut child = Command::new("ping")
        .args(["-n", "60", "127.0.0.1"])
        .stdin(Stdio::null())
        .stdout(Stdio::piped())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let mut stdout = child.stdout.take().unwrap();
    let server = Server {
        name: "m".to_owned(),
        child: Mutex::new(child),
        output: Output::default(),
        stopped: AtomicBool::new(false),
        recorded: None,
        copy: None,
    };
    drop(server);
    // Its output ends at once: the process was ended.
    let (sender, receiver) = std::sync::mpsc::channel();
    std::thread::spawn(move || {
        let mut rest = Vec::new();
        let _ = stdout.read_to_end(&mut rest);
        let _ = sender.send(());
    });
    receiver.recv_timeout(Duration::from_secs(10)).unwrap();
}

/// A [`super::Server`] named `m` for `child`.
#[cfg(windows)]
fn server_of(child: std::process::Child) -> super::Server {
    super::Server {
        name: "m".to_owned(),
        child: std::sync::Mutex::new(child),
        output: crate::llama::output::Output::default(),
        stopped: std::sync::atomic::AtomicBool::new(false),
        recorded: None,
        copy: None,
    }
}

/// What the log got, shared with the subscriber that writes it.
#[cfg(windows)]
#[derive(Clone, Default)]
struct Logs(std::sync::Arc<std::sync::Mutex<Vec<u8>>>);

#[cfg(windows)]
impl std::io::Write for Logs {
    fn write(&mut self, bytes: &[u8]) -> std::io::Result<usize> {
        self.0.lock().unwrap().extend_from_slice(bytes);
        Ok(bytes.len())
    }

    fn flush(&mut self) -> std::io::Result<()> {
        Ok(())
    }
}

#[cfg(windows)]
impl Logs {
    fn text(&self) -> String {
        String::from_utf8_lossy(&self.0.lock().unwrap()).into_owned()
    }
}

#[cfg(windows)]
#[test]
fn s1_20_stopping_one_that_already_exited_or_stopping_twice_does_nothing_more() {
    use std::process::{Command, Stdio};

    let logs = Logs::default();
    let writer = logs.clone();
    let subscriber = tracing_subscriber::fmt()
        .with_ansi(false)
        .with_writer(move || writer.clone())
        .finish();
    let _default = tracing::subscriber::set_default(subscriber);
    // One that already exited is left alone: not reported as stopped.
    let mut child = Command::new("cmd")
        .args(["/c", "exit 0"])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    child.wait().unwrap();
    let server = server_of(child);
    server.stop();
    assert!(server.was_stopped());
    assert!(
        !logs.text().contains("llama-server stopped"),
        "{}",
        logs.text()
    );
    // A second stop does nothing: it is reported stopped once.
    let child = Command::new("ping")
        .args(["-n", "60", "127.0.0.1"])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let server = server_of(child);
    server.stop();
    assert!(server.exited().is_some());
    server.stop();
    assert_eq!(
        logs.text()
            .matches("llama-server stopped for model \"m\"")
            .count(),
        1,
        "{}",
        logs.text()
    );
}

#[test]
fn s10_23_s10_22_s1_11_memory_loaded_shows_as_the_bytes_and_the_percent_below_the_total() {
    use std::time::Duration;

    use super::{Launch, Limits, loaded};
    use crate::llama::models::{Models, State};
    use crate::llama::port::Ports;
    use crate::progress::{Progress, Summary};

    let models = Models::new(["m".to_owned()], 0);
    models.try_begin("m", State::Loading);
    models.load_bytes("m", 1000);
    let (ports, progress) = (Ports::default(), Progress::new());
    let launch = Launch {
        program: Path::new("llama-server"),
        name: "m",
        file: Path::new("m.gguf"),
        context: None,
        logs_dir: Path::new("logs"),
        ports: &ports,
        limits: Limits {
            stall: Duration::from_secs(1),
            max: Duration::from_secs(1),
        },
        build_options: &[],
        bytes_total: 1000,
        progress: &progress,
        record: &crate::llama::children::Record::default(),
        card: None,
        copy: None,
    };
    loaded(&launch, &models, 427);
    assert_eq!(
        models.progress("m").map(|p| (p.loaded, p.total)),
        Some((427, 1000))
    );
    assert_eq!(
        progress.snapshot(),
        Summary {
            busy: true,
            text: "Starting m 42%".to_owned()
        }
    );
    // Past the total, the bytes still count but the text has no percent.
    progress.set(Summary::default());
    loaded(&launch, &models, 1500);
    assert_eq!(models.progress("m").map(|p| p.loaded), Some(1500));
    assert_eq!(progress.snapshot(), Summary::default());
}

#[test]
#[cfg(windows)]
fn s1_14_s1_20_a_stopped_or_let_go_model_server_leaves_the_record() {
    use crate::llama::children::{Entry, Record};
    use crate::llama::scratch::Scratch;
    use std::process::{Command, Stdio};

    let scratch = Scratch::new("server-record");
    let record = Record::in_folder(scratch.path());
    let program = Path::new("ping");
    let start = || {
        Command::new("ping")
            .args(["-n", "60", "127.0.0.1"])
            .stdin(Stdio::null())
            .stdout(Stdio::null())
            .spawn()
            .unwrap()
    };
    let (first, second) = (start(), start());
    let (first_entry, second_entry) = (Entry::of(&first, program), Entry::of(&second, program));
    record.add(&first_entry);
    record.add(&second_entry);
    let mut stopped = server_of(first);
    stopped.recorded = Some((record.clone(), first_entry));
    let mut let_go = server_of(second);
    let_go.recorded = Some((record.clone(), second_entry.clone()));
    stopped.stop();
    assert_eq!(record.entries(), vec![second_entry]);
    drop(let_go);
    assert_eq!(record.entries(), Vec::new());
}

#[test]
#[cfg(windows)]
fn s1_14_s1_20_a_model_server_that_did_not_exit_keeps_its_entry_for_the_next_start() {
    use crate::llama::children::{Entry, Record};
    use crate::llama::scratch::Scratch;
    use std::process::{Command, Stdio};

    let scratch = Scratch::new("server-record-stuck");
    let record = Record::in_folder(scratch.path());
    let child = Command::new("ping")
        .args(["-n", "60", "127.0.0.1"])
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .spawn()
        .unwrap();
    let entry = Entry::of(&child, Path::new("ping"));
    record.add(&entry);
    let mut server = server_of(child);
    server.recorded = Some((record.clone(), entry.clone()));
    // Still running 5 seconds after being ended: the entry stays (S-1.15).
    server.stopped_after(false);
    assert_eq!(record.entries(), vec![entry]);
    server.stopped_after(true);
    assert_eq!(record.entries(), Vec::new());
    server.stop();
}
