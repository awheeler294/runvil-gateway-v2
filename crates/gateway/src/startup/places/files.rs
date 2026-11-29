//! The files the Gateway makes in its places' folders: rotated logs, a
//! discovery file before it is renamed into place, first-run files, the
//! settings file's companions, the change log and the files test builds
//! write in place of opening a program. Split from `places.rs` (500-line
//! limit).

use std::ffi::OsString;
use std::path::{Path, PathBuf};

use super::Places;

impl Places {
    /// `gateway.log.<n>`, the log of the `n`-th previous run (S-21.1), in
    /// the logs folder.
    pub(crate) fn rotated_log(&self, n: usize) -> PathBuf {
        self.logs_dir.join(format!("gateway.log.{n}"))
    }

    /// `gateway.json.<pid>-<counter>.rv-tmp`, a new discovery file before it
    /// is renamed into place (C-1.3), in the run folder.
    pub(crate) fn discovery_temp(&self, pid: u32, counter: u64) -> PathBuf {
        self.run_dir
            .join(format!("gateway.json.{pid}-{counter}.rv-tmp"))
    }

    /// `<settings file>.<pid>.rv-tmp`, a first-run file (the settings or the
    /// saved profile selection) before it is linked into place, beside it.
    pub(crate) fn first_run_temp(path: &Path, pid: u32) -> PathBuf {
        let mut name = path.file_name().map_or_else(OsString::new, OsString::from);
        name.push(format!(".{pid}.rv-tmp"));
        path.with_file_name(name)
    }

    /// `<stem>.state.toml` beside the settings file, the saved profile
    /// selection (C-12.2).
    pub(crate) fn state_file(&self) -> PathBuf {
        let mut name = self
            .settings_file
            .file_stem()
            .map_or_else(OsString::new, OsString::from);
        name.push(".state.toml");
        self.settings_file.with_file_name(name)
    }

    /// `<stem>.secrets.toml` beside the settings file, the keys saved from
    /// the Settings page (S-2.1, S-2.13).
    pub(crate) fn secrets_file(&self) -> PathBuf {
        let mut name = self
            .settings_file
            .file_stem()
            .map_or_else(OsString::new, OsString::from);
        name.push(".secrets.toml");
        self.settings_file.with_file_name(name)
    }

    /// `<home>/.runvil/secret.key`, the key that encrypts the saved keys
    /// (S-2.13, S-2.16).
    pub(crate) fn key_file(&self) -> PathBuf {
        self.state_dir.join(crate::settings::store::key_file::NAME)
    }

    /// `llama.cpp.<purpose>`, one of the llama.cpp install's three working
    /// folders beside it (S-13.2): `download`, `staging` or `rollback`.
    pub(crate) fn llama_work_dir(&self, purpose: &str) -> PathBuf {
        let mut name = self
            .llama_dir
            .file_name()
            .map_or_else(OsString::new, OsString::from);
        name.push(format!(".{purpose}"));
        self.llama_dir.with_file_name(name)
    }

    /// `test-opened-urls.txt`, where test builds record each URL they would
    /// have opened in a browser instead of opening it (C-3.5, C-3.6), in
    /// the state folder.
    #[cfg(debug_assertions)]
    pub(crate) fn opened_urls(&self) -> PathBuf {
        self.state_dir.join("test-opened-urls.txt")
    }

    /// `test-opened-commands.txt`, where test builds record, for each URL
    /// they would have opened, the program and arguments a release build
    /// would start to open it: a line each, the parts separated by tabs.
    #[cfg(debug_assertions)]
    pub(crate) fn opened_commands(&self) -> PathBuf {
        self.state_dir.join("test-opened-commands.txt")
    }

    /// `test-revealed.txt`, where test builds record, in place of starting
    /// the file manager (S-19.32, R-49), its command line: a line each,
    /// the parts separated by tabs.
    #[cfg(debug_assertions)]
    pub(crate) fn revealed(&self) -> PathBuf {
        self.state_dir.join("test-revealed.txt")
    }

    /// `<home>/.runvil/api-keys.toml`, the named API keys' hashes
    /// (S-3.16), in the state folder whatever settings file is used.
    pub(crate) fn api_keys_file(&self) -> PathBuf {
        self.state_dir.join(crate::auth::named_keys::FILE_NAME)
    }

    /// `<home>/.runvil/cloudflared`, the program of the public address
    /// (S-3.21), in the state folder whatever settings file is used.
    pub(crate) fn cloudflared_dir(&self) -> PathBuf {
        self.state_dir.join("cloudflared")
    }

    /// `<cache_dir>/whisper.cpp`, the speech runtime's folder (S-2.16,
    /// S-23.4), beside the llama.cpp folder.
    pub(crate) fn whisper_dir(&self) -> PathBuf {
        self.llama_dir.with_file_name("whisper.cpp")
    }

    /// `<home>/.runvil/config-log.jsonl`, the change log (E-1.19), in the
    /// state folder whatever settings file is used.
    pub(crate) fn config_log(&self) -> PathBuf {
        self.state_dir.join("config-log.jsonl")
    }
}
