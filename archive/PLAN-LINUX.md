# Plan: Linux Feature Parity (Feature 40 + Linux CI)

## Scope & Architectural Guardrails

- **Goal:** Bring Linux to full behavioral, telemetry, desktop-integration, and CI parity with Windows across all features built through Sprint 24.
- **Already complete on Linux:** `.tar.gz` unpacking with symlink-to-copy and `0o777` mode masking (`crates/gateway-platform/src/archive.rs:314`), `0600` owner-only atomic writes (`crates/gateway-platform/src/owner_only.rs:48`), Unix `R-41` real-home (`/etc/passwd`, `getent`) and symlink-walk test safeguard (`crates/gateway-platform/src/safeguard.rs:58`), `/sys/class/drm` + `rocminfo` GPU probing (`crates/gateway-platform/src/system/hardware.rs:140`), `xdg-open` folder reveal (`crates/gateway-library/src/reveal.rs:371`), and Linux `cloudflared` / `whisper.cpp` asset selection.
- **Workspace invariants (`AGENTS.md` / `cargo xtask tidy`):**
  - **Encapsulate platform details inside a single module boundary:** Never expose sibling `*_windows.rs` / `*_unix.rs` / `*_linux.rs` files at the parent level or leak OS differences out of a module's API. A module such as `process` (`crates/gateway-platform/src/process.rs`) or `machine` (`crates/gateway-platform/src/system/machine.rs`) owns one uniform, platform-neutral interface; if platform-specific split files are needed, keep them as private submodules inside that module's own directory (e.g., `process/windows.rs`, `process/linux.rs`), updating `UNSAFE_ALLOWED` in `crates/xtask/src/checks.rs:11` accordingly, with every `unsafe` block documented with `// SAFETY:` and `#[expect(unsafe_code, reason = "...")]`.
  - Keep `/proc` and `/sys` text parsers pure and platform-independent inside the module so unit tests run on both Windows and Linux.
  - All dependencies must pass `cargo deny check` (`deny.toml` forbids GPL/LGPL — notably ruling out `libappindicator`/GTK C bindings for the tray).
  - Never touch real host paths (`~/.runvil`, `~/.config/autostart`, `/usr/share/ollama`, `/var/lib/ollama`) in debug/test builds (`R-41`).

---

## Milestones

### L1. Green Linux `clippy` Gate & Baseline CI *(Done: `c8dfb74`)*
Eliminate the existing Linux warning debt first so every subsequent milestone runs behind a strict compiler/lint gate.

- **Work:**
  - Fix or `#[cfg(windows)]`-scope the ~20 dead-code items in `crates/gateway/src/startup/tray.rs` and `crates/gateway/src/startup/registry.rs`, plus unused imports in Windows-gated test modules across the workspace.
  - Add `ubuntu-latest` jobs for `clippy`, `docs`, and `xtask` to `.github/workflows/ci.yml:35` alongside `windows-latest`.
- **Files:** `crates/gateway/src/startup/{tray.rs,registry.rs}`, affected `*-tests.rs` files, `.github/workflows/ci.yml`.
- **Verify:** `CARGO_BUILD_WARNINGS=deny cargo clippy --locked --workspace --all-targets --all-features`, `RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps --all-features`, and `cargo xtask tidy` pass with zero warnings on Linux.

---

### L2. Process Supervision, Orphans, Resident Memory & `SIGTERM`
Implement the Linux backend inside the `gateway_platform::process` module and wire Unix shutdown signals, keeping one uniform `process` module interface with no platform details leaking to callers.

- **Spec IDs:** `S-1.11`, `S-1.14`, `S-1.15`, `S-1.16`, `S-1.21`, `S-1.23`, `S-1.24`, `S-10.22`.
- **Work:**
  - **Module encapsulation:** Keep `crates/gateway-platform/src/process.rs` as the single `process` module facade with a platform-neutral public/crate surface. Move `crates/gateway-platform/src/process_windows.rs` to private submodule `crates/gateway-platform/src/process/windows.rs` (dropping `#[path = "..."]`) and place Linux/Unix OS internals in private submodule `crates/gateway-platform/src/process/linux.rs` (updating `UNSAFE_ALLOWED` in `crates/xtask/src/checks.rs`).
  - **Stopping a child gracefully (`S-1.20` Windows / `S-1.21` Linux & macOS):** Expose a platform-neutral child-stop helper from `gateway_platform::process` (used by `crates/gateway-llama/src/server.rs` without `#[cfg]` in `gateway-llama`): on Windows, kill immediately and wait up to `grace` (`5s`); on Unix (`S-1.21`), send `SIGTERM` and wait up to `grace` (`5s`), then if still running send `SIGKILL` and wait up to `grace` (`5s`) more.
  - **Child process trees & parent-death cleanup (`S-1.23`):** Using `libc` (already in `Cargo.lock` at `0.2.191`, MIT/Apache-2.0) inside `process`:
    - `spawn_tied` (`S-1.23`): on Linux, spawn from a dedicated immortal spawner OS thread inside `process` (because Linux `PR_SET_PDEATHSIG` fires when the *creating thread* exits, not the process) with `CommandExt::pre_exec` calling `prctl(PR_SET_PDEATHSIG, SIGKILL)` and verifying `getppid() == expected_gateway_pid`. Per `S-1.23`, if `prctl` fails on Linux, starting the child fails.
    - `spawn_tree` / `Tree` (`crates/gateway-platform/src/process.rs:135`): put the child in its own process group (`setpgid(0, 0)`) alongside parent-death cleanup, and implement `Tree::end()` via `killpg(pgid, SIGKILL)`.
  - **Process identity & orphan cleanup (`S-1.14`–`S-1.16`):**
    - Parse `/proc/<pid>/stat` (`starttime` ticks + `/proc/stat` `btime` + `_SC_CLK_TCK`) for `own_process_identity()` and `child_started_secs()` (`crates/gateway-platform/src/process.rs:697`).
    - Fix `is_pid_running(pid)` (`crates/gateway-platform/src/process.rs:737`, currently hardcoded `true`) via `kill(pid, 0)` / `/proc/<pid>/stat` check (treating zombies `state == 'Z'` as not running), enabling leftover `llama-cpu-*` cleanup in `crates/gateway-llama/src/fallback.rs:384`.
    - Implement `RunningProcess` (`open`, `started`, `program` via `/proc/<pid>/exe`, `has_exited`, `end`) using `pidfd_open` (`SYS_pidfd_open` + `SYS_pidfd_send_signal`) with start-time verification so PID reuse never kills an unrelated process.
  - **Resident memory (`S-1.11`, `S-10.22`):** Implement `child_resident_bytes()` (`crates/gateway-platform/src/process.rs:722`) by reading `VmRSS` from `/proc/<pid>/status` (or `/proc/<pid>/statm` × `_SC_PAGESIZE`).
  - **`SIGTERM` graceful stop (`S-1.24`):** Listen for `tokio::signal::unix::signal(SignalKind::terminate())` in `crates/gateway/src/startup/stop.rs:52` so systemd/logout/Workshop `SIGTERM` triggers the full stop sequence (cancelling downloads, stopping model servers, removing `gateway.json`).
  - **Update `not-yet-built.txt`:** Update `S-1.11`, `S-1.14`, `S-1.15`, `S-1.16`, `S-1.21`, `S-1.23`, `S-1.24`, and `S-10.22` accurately.
- **Files:** `Cargo.toml`, `crates/gateway-platform/Cargo.toml`, `crates/gateway-platform/src/lib.rs`, `crates/gateway-platform/src/process.rs`, `crates/gateway-platform/src/process/{windows.rs,linux.rs,procfs.rs}` (moving `process_windows.rs`), `crates/gateway-llama/src/server.rs`, `crates/xtask/src/checks.rs`, `crates/gateway/src/startup/stop.rs`, `crates/gateway-conformance/src/bin/ctrl-c.rs`, `not-yet-built.txt`.
- **Verify:** Pure unit tests on `/proc` parsers (including comm names containing spaces/parentheses like `(my (weird) bin)`); tests for `S-1.21` (`SIGTERM` then `SIGKILL` fallback) and `S-1.23` (parent `SIGKILL` kills child even when `spawn_tied` ran from a temporary caller thread); un-gate `process-job-tests.rs`, `children-tests.rs`, `children-identity-tests.rs`, `fallback-leftovers-tests.rs`, and `server-tests.rs` on Linux; add conformance test for clean `SIGTERM` shutdown.

---

### L3. System Telemetry, Mounts, Network-FS Safety & Cache Sizing
Fill in the Linux hardware/filesystem readings used by `/admin/system`, `/admin/caches`, the folder browser, and upcoming Sprint 25 memory fitting.

- **Spec IDs:** `S-2.18`, `S-12.10`, `S-19.35`, `S-19.45`, `S-19.47`.
- **Work:**
  - **CPU, RAM & disk space (`crates/gateway-platform/src/system/machine.rs:77`):** Keep `machine.rs` as the single `machine` module boundary (with private submodules `machine/windows.rs` — moving `machine_windows.rs` — and `machine/linux.rs` if split):
    - `cpu()`: parse unique `(physical id, core id)` pairs from `/proc/cpuinfo` (with `/sys/devices/system/cpu/cpu*/topology` fallback) for `physical_cores`.
    - `ram()`: parse `MemTotal` and `MemAvailable` from `/proc/meminfo` (needed before Sprint 25's `reserve_ram` and integrated-GPU shared-memory budgeting).
    - `SystemDrives` (`mount_point`, `space`): resolve mount points from `/proc/self/mountinfo` (decoding `\040` octal escapes, matching device/longest prefix) and query total/available user bytes via `libc::statvfs` (`f_blocks * f_frsize`, `f_bavail * f_frsize`).
  - **Network-FS refusal & external-drive roots (`S-2.18`, `S-19.45`, `S-19.47`):**
    - In `crates/gateway-platform/src/path_safety.rs:786`, classify Linux remote filesystem types in `/proc/self/mountinfo` (`nfs`, `nfs4`, `cifs`, `smb3`, `fuse.sshfs`, `9p`, `afs`, `ceph`, `glusterfs`) as `DrivePlace::Remote` without statting hung remote subpaths.
    - Expose Linux removable/external mount roots (`/media/*` and `/mnt/*` backed by local non-system mounts within the probe timeout; `/run/media/$USER/*` is refused as a `/run` system folder under `S-2.19`) to `crates/gateway-library/src/browse.rs:444`.
  - **Cache hard-link deduplication & root-device `system_disk_bytes` (`S-19.35`):**
    - In `crates/gateway-library/src/caches/measure.rs:319`, track seen `(st_dev, st_ino)` pairs when `st_nlink > 1` so hard-linked blobs are counted once per walk.
    - In `crates/gateway-library/src/caches.rs:277`, compute `system_disk_bytes` on Unix by comparing each measured root's `st_dev` against `/` instead of Windows drive letters.
- **Files:** `crates/gateway-platform/src/system/machine.rs`, `crates/gateway-platform/src/system/machine/{windows.rs,linux.rs}` (moving `machine_windows.rs`), `crates/gateway-platform/src/path_safety.rs`, `crates/gateway-library/src/{browse.rs,caches.rs,caches/measure.rs}`, `crates/xtask/src/checks.rs`.
- **Verify:** Unit tests on canned `/proc/meminfo`, `/proc/cpuinfo`, and `/proc/self/mountinfo` tables (including escaped spaces, bind mounts, NFS/SMB mounts); Unix hard-link cache-walk test (`s19_35_...`); conformance check that `GET /admin/system` and `GET /admin/caches` return non-null RAM and disk figures on Linux.

---

### L4. Linux Model Discovery, Archive Polish & Native Shared Libraries
Complete model-path discovery, `.tgz` handling, and shared-library loading for `whisper.cpp` and `cloudflared`.

- **Spec IDs:** `S-3.21`, `S-13.12`, `S-19.11`, `S-23.4`.
- **Work:**
  - **System Ollama directories (`S-19.11`, `crates/gateway/src/startup/places.rs:549`):** Add `/usr/share/ollama/.ollama/models` and `/var/lib/ollama/.ollama/models` to `OtherPlaces.ollama` on Linux. **Safeguard constraint:** parameterize the system root in `Places::from_env` (defaulting to `/` in release builds and an isolated subdir under `home` in debug/test builds, or excluding non-writable system scan paths in debug builds) so `OtherPlaces::places()` never trips the `R-41` temp-dir startup refusal.
  - **`.tgz` archive extension (`S-13.12`, `S-3.21`, `crates/gateway-platform/src/archive.rs`):** Accept `.tgz` alongside `.tar.gz` in the unpacker and run the Unix exec-bit and setuid/setgid masking tests on Linux.
  - **`whisper.cpp` Linux runtime & `dlopen` (`S-23.4`, `crates/gateway-speech/src/whisper.rs:370`, `crates/gateway/src/speech/files.rs:421`):**
    - Verify `CXX_RUNTIMES` covers common distro `libstdc++.so.6` locations (Debian/Ubuntu multiarch, Arch/Fedora `/usr/lib64`, `/usr/lib`).
    - Ensure `whisper::open` loads sibling `libggml*.so` libraries from the unpacked runtime directory reliably even if `DT_RUNPATH` is missing `$ORIGIN` (preload companion `.so` files from the same directory by absolute path before opening `libwhisper.so`), and establish the same helper pattern for Sprint 25's `libggml-vulkan.so` probe.
  - **`cloudflared` on Linux (`S-3.21`):** Un-gate `crates/gateway/src/tunnel/run-tests.rs` on Linux and verify executable permissions and lifecycle on the downloaded Linux binary.
- **Files:** `crates/gateway/src/startup/places.rs`, `crates/gateway-platform/src/archive.rs`, `crates/gateway-speech/src/whisper.rs`, `crates/gateway/src/speech/files.rs`, `crates/gateway/src/tunnel/{download.rs,run-tests.rs}`.
- **Verify:** Unit + conformance tests for system Ollama discovery (`s19_11_...`), `.tgz` unpacking, Linux tunnel tests, and speech runtime load tests (`tests/speech/load.rs`).

---

### L5. Browser Launch, XDG Autostart, System Tray & Desktop Packaging
Bring user-facing desktop behavior on Linux up to Windows parity.

- **Spec IDs:** `C-3.1`, `C-3.5`, `C-3.9`, `C-3.10`, `C-3.11`, `S-1.26`.
- **Work:**
  - **Default browser hand-off (`C-3.5`, `crates/gateway-platform/src/process.rs:546`):** Implement `browser_command(url)` on Linux by resolving `xdg-open` from safe local system `PATH` entries (reusing the path-safety rule from `reveal.rs`), keeping strict `http://` single-argument validation and detached process-group spawning. Un-gate `crates/gateway-conformance/tests/hand_off.rs`.
  - **XDG Launch at Login (`C-3.10`, `S-1.26`, `crates/gateway/src/startup/registry.rs:109`):** Add a Linux login-entry adapter reading/writing `$XDG_CONFIG_HOME/autostart/runvil-gateway.desktop` (default `~/.config/autostart/runvil-gateway.desktop`) via `gateway_platform::atomic_save`, with `Exec="<escaped-program>" --login` and `Hidden=false`. Keep `StandIn` active in debug builds (`R-41`), and test the `.desktop` reader/writer directly against temporary directories. Confirm whether Workshop's Linux installer writes an `InstallSTT` equivalent file; default to `Speech::Included` when absent.
  - **Linux System Tray (`C-3.9`, `S-1.26`, `crates/gateway/src/startup/tray.rs:494`):**
    - Use a pure-Rust D-Bus `StatusNotifierItem` + `com.canonical.dbusmenu` implementation (e.g., `ksni` / `zbus`, Apache-2.0 / MIT — avoiding `libappindicator` and GTK C libraries, which carry LGPL dependencies prohibited by `deny.toml`).
    - Reuse `tray.rs`'s existing platform-neutral `layout()`, `Entry`, `Choice`, and `react()` state machine.
    - Degrade cleanly (log once and keep serving headless) when `$DISPLAY` / `$WAYLAND_DISPLAY` / session D-Bus or a `StatusNotifierWatcher` is absent (SSH, containers, headless servers).
  - **Binary layout, desktop entry & swap helpers (`C-3.1`, `C-3.11`):**
    - Ensure `runvil-gateway` carries mode `0755` (`C-3.1`) and package `runvil-gateway.desktop` + `runvil-gateway.png` alongside the binary (`C-3.11`).
    - Optionally add POSIX `swap-in-new-gateway.sh` / `switch-back-gateway.sh` helpers mirroring the `.cmd` scripts for local Workshop testing on Linux.
- **Files:** `crates/gateway-platform/src/process.rs`, `crates/gateway/src/startup/{registry.rs,tray.rs}`, `Cargo.toml`, `deny.toml` (verify licenses), `crates/gateway-conformance/tests/hand_off.rs`.
- **Verify:** `cargo deny check`; unit tests for `.desktop` autostart escaping/round-trip and headless tray fallback; `hand_off` conformance tests passing on Linux; manual check on a Linux desktop session (tray menu status, Settings browser launch, Launch at Login toggle, Quit).

---

### L6. Test Audit, `not-yet-built.txt` Updates & Required Linux CI
Lock in parity so Linux and Windows stay permanently in sync.

- **Work:**
  - **Audit all remaining `#[cfg(windows)]` tests:** Enable every behavioral and conformance test on Linux (`C-1.3` `0600` permissions on `gateway.json`, `S-3.16` `0600` permissions on `api-keys.toml`, `secret.key`, `downloads/remove.rs`, `models/validate.rs`), leaving `#[cfg(windows)]` strictly on Win32-only mechanics (UNC/drive-letter syntax, 8.3 short names, DACL SDDLs, `HKCU` registry).
  - **Update `not-yet-built.txt`:** Narrow dual `"Linux and macOS"` partly-built notes (`S-1.11`, `S-1.14`–`S-1.16`, `S-1.24`, `S-3.16`, `S-3.21`, `S-13.12`, `S-19.11`, `S-19.35`, `S-19.45`, `S-23.4`, `C-1.3`, `C-3.1`, `C-3.10`, `C-3.11`) to `"macOS"` where macOS remains untested, and remove any IDs now 100% covered.
  - **Full Linux CI matrix (`.github/workflows/ci.yml`):** Add `test` (`cargo nextest run --locked --workspace --all-features`) on `ubuntu-latest` and include all Linux Rust jobs in `ci-green`'s `needs` list.
  - **Opt-in real-hardware smoke run (`--profile real`):** Run the real-model and real-speech checks once on Linux (`llama-server` Linux `.tar.gz` unpack + `Qwen3-1.7B-GGUF` chat + `whisper.cpp` Linux runtime load) in an isolated temp folder.
- **Files:** `crates/**/tests/**`, `not-yet-built.txt`, `.github/workflows/ci.yml`.
- **Verify:** Full canonical verification suite green on both Linux and Windows CI (`nextest`, `clippy`, `fmt`, `doc`, `deny`, `xtask tidy`, `web` unit/typecheck/`web-check`).

---

## Dependency Order

```text
L1 (Green clippy + CI lint gate)
 ├──► L2 (Process trees, /proc identity & RSS, SIGTERM)
 ├──► L3 (CPU/RAM/statvfs, mountinfo, network-FS, hard-link cache sizing)
 ├──► L4 (System Ollama paths, .tgz, whisper.cpp dlopen, cloudflared)
 └──► L5 (xdg-open browser, XDG autostart, SNI tray, desktop assets)
        └──► L6 (Un-gate tests, update not-yet-built.txt, full ubuntu-latest nextest CI + real smoke run)
```

(`L2`, `L3`, `L4`, and `L5` are largely independent after `L1`, though `L2` has the highest runtime-safety impact and is best built immediately after `L1`.)
