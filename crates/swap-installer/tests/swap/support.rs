//! A stand-in Runvil install in a temporary folder per test, stand-in
//! Gateways and installers, and a snapshot of every file to show what
//! changed.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicUsize, Ordering};
use std::time::{Duration, Instant};

use swap_installer::ask::{self, Answer, Question};
use swap_installer::find::{BACKUP, DOT_RUNVIL, GATEWAY, WORKSHOP};
use swap_installer::payload::{self, MARK};
use swap_installer::{Environment, Outcome};

/// Workshop itself, in every stand-in install.
pub(crate) const WORKSHOP_PROGRAM: &[u8] = b"Workshop";

/// Workshop's own Gateway: no mark.
pub(crate) const WORKSHOPS: &[u8] = b"Workshop's own Gateway 0.3.1";

/// Workshop's own Gateway after a Runvil update.
pub(crate) const WORKSHOPS_UPDATED: &[u8] = b"Workshop's own Gateway 0.3.2";

/// When every stand-in installer was made: 27 November 2026, 03:15 UTC.
pub(crate) fn made() -> time::OffsetDateTime {
    time::OffsetDateTime::from_unix_timestamp(1_795_749_300).unwrap()
}

/// `installer` carrying `gateway`, made at [`made`].
pub(crate) fn append(installer: &[u8], gateway: &[u8]) -> Vec<u8> {
    payload::append(installer, gateway, made())
}

/// The answer `--yes` gives: everything that puts the new Gateway in.
pub(crate) fn yes(question: &Question) -> Answer {
    ask::put_in_answer(question.topic)
}

/// The answer that changes nothing.
pub(crate) fn declined(question: &Question) -> Answer {
    question.buttons().declined()
}

/// A stand-in new Gateway of build `build`.
pub(crate) fn ours(build: &str) -> Vec<u8> {
    [b"stand-in new Gateway, ".as_slice(), MARK, build.as_bytes()].concat()
}

/// A test's own folder, `rgw-swap-<test>-<pid>-<n>` in the temporary
/// folder, holding `local/Runvil` (the install `LOCALAPPDATA` leads to),
/// `home` (the user folder; its `.runvil` is not made unless a test makes
/// it), `Program Files` and the installer; removed, and checked gone, on
/// drop.
pub(crate) struct Stage {
    root: PathBuf,
}

impl Stage {
    pub(crate) fn new(test: &str) -> Self {
        static COUNTER: AtomicUsize = AtomicUsize::new(0);
        let count = COUNTER.fetch_add(1, Ordering::Relaxed);
        let root =
            std::env::temp_dir().join(format!("rgw-swap-{test}-{}-{count}", std::process::id()));
        fs::create_dir(&root).unwrap();
        let stage = Self { root };
        fs::create_dir_all(stage.install()).unwrap();
        stage.put(WORKSHOP, WORKSHOP_PROGRAM);
        fs::create_dir_all(stage.root.join("Program Files")).unwrap();
        fs::create_dir_all(stage.home()).unwrap();
        fs::write(stage.root.join("beside.txt"), "not Runvil's").unwrap();
        stage
    }

    /// Makes `<root>/<relative>` a Runvil install holding Workshop's own
    /// Gateway, and returns it.
    pub(crate) fn other_install(&self, relative: &str) -> PathBuf {
        let folder = self.root.join(relative);
        fs::create_dir_all(&folder).unwrap();
        fs::write(folder.join(WORKSHOP), WORKSHOP_PROGRAM).unwrap();
        fs::write(folder.join(GATEWAY), WORKSHOPS).unwrap();
        folder
    }

    pub(crate) fn root(&self) -> &Path {
        &self.root
    }

    /// The stand-in install, `<root>/local/Runvil`.
    pub(crate) fn install(&self) -> PathBuf {
        self.root.join("local").join("Runvil")
    }

    /// The stand-in user folder, `<root>/home`.
    pub(crate) fn home(&self) -> PathBuf {
        self.root.join("home")
    }

    /// The stand-in `.runvil` folder, `<root>/home/.runvil`.
    pub(crate) fn dot_runvil(&self) -> PathBuf {
        self.home().join(DOT_RUNVIL)
    }

    /// A file in the stand-in install.
    pub(crate) fn file(&self, name: &str) -> PathBuf {
        self.install().join(name)
    }

    pub(crate) fn put(&self, name: &str, bytes: &[u8]) {
        fs::write(self.file(name), bytes).unwrap();
    }

    pub(crate) fn read(&self, name: &str) -> Vec<u8> {
        fs::read(self.file(name)).unwrap()
    }

    /// An installer carrying `gateway`, `<root>/Swap.exe`.
    pub(crate) fn installer(&self, gateway: &[u8]) -> PathBuf {
        let path = self.root.join("Swap.exe");
        fs::write(&path, append(b"stand-in installer program", gateway)).unwrap();
        path
    }

    /// Where the program looks: only inside this stage.
    pub(crate) fn environment(&self) -> Environment {
        Environment {
            given: None,
            registry: None,
            local_app_data: Some(self.root.join("local")),
            program_files: vec![self.root.join("Program Files")],
            dot_runvil: Some(self.dot_runvil()),
            program_folder: None,
        }
    }

    /// Runs the installer carrying `gateway`, answering as `--yes` does
    /// (`true`) or changing nothing (`false`); returns the outcome and the
    /// questions asked.
    pub(crate) fn run(&self, gateway: &[u8], answer: bool) -> (Outcome, Vec<String>) {
        let installer = self.installer(gateway);
        let mut asked = Vec::new();
        let outcome = swap_installer::run(&installer, &self.environment(), &mut |question| {
            asked.push(question.text.clone());
            if answer {
                yes(question)
            } else {
                declined(question)
            }
        });
        (outcome, asked)
    }

    /// Runs the installer carrying `gateway`, giving `answers` in order
    /// (then changing nothing); returns the outcome and the questions.
    pub(crate) fn run_with(&self, gateway: &[u8], answers: &[Answer]) -> (Outcome, Vec<Question>) {
        let installer = self.installer(gateway);
        let mut asked = Vec::new();
        let mut answers = answers.iter().copied();
        let outcome = swap_installer::run(&installer, &self.environment(), &mut |question| {
            asked.push(question.clone());
            answers.next().unwrap_or_else(|| declined(question))
        });
        (outcome, asked)
    }

    /// Every file under the stage with its bytes, by path from the root,
    /// leaving out the installer (rewritten by each run).
    pub(crate) fn snapshot(&self) -> BTreeMap<PathBuf, Vec<u8>> {
        let mut found = BTreeMap::new();
        let mut pending = vec![self.root.clone()];
        while let Some(folder) = pending.pop() {
            for entry in fs::read_dir(&folder).unwrap() {
                let path = entry.unwrap().path();
                if path.is_dir() {
                    pending.push(path);
                } else if path != self.root.join("Swap.exe") {
                    let relative = path.strip_prefix(&self.root).unwrap().to_owned();
                    found.insert(relative, fs::read(&path).unwrap());
                }
            }
        }
        found
    }

    /// The names in the stand-in install.
    pub(crate) fn names(&self) -> Vec<String> {
        let mut names: Vec<String> = fs::read_dir(self.install())
            .unwrap()
            .map(|entry| entry.unwrap().file_name().to_string_lossy().into_owned())
            .collect();
        names.sort();
        names
    }
}

impl Drop for Stage {
    fn drop(&mut self) {
        // A stand-in program that has just been stopped, or a virus
        // scanner, can hold a file for a moment.
        let deadline = Instant::now() + Duration::from_secs(10);
        while fs::remove_dir_all(&self.root).is_err() && Instant::now() < deadline {
            std::thread::sleep(Duration::from_millis(100));
        }
        if !std::thread::panicking() {
            assert!(
                !self.root.exists(),
                "{} was not removed",
                self.root.display()
            );
        }
    }
}

/// A Workshop install as Workshop's installer leaves it.
pub(crate) fn workshop_install(stage: &Stage) {
    stage.put(GATEWAY, WORKSHOPS);
    stage.put("runvil-workshop.exe", b"Workshop");
}

/// The name an older backup was kept under, from the names in the install.
pub(crate) fn dated_backup(stage: &Stage) -> Option<String> {
    let prefix = format!("{BACKUP}.");
    stage
        .names()
        .into_iter()
        .find(|name| name.starts_with(&prefix))
}
