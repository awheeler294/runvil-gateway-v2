# Files read from the old Gateway

The one exception to the start-fresh rule (CLAUDE.md; the owner,
2026-11-26; spec D-153, R-95): for dictation (feature 32) only, exactly the
paths listed in R-95 may be read and ported, from `cppalliance/runvil-gateway`
at commit `52fd92dbf53d3f5f513ceb8cb05ddfd51de1688d`, and nothing else.
Every file read is listed here, by path, with the commit it was read at.

## How they were fetched (sprint 20, 2026-11-29)

Only R-95's paths were fetched, without signing in, at that commit (a git
"sparse" fetch that downloads the contents of the listed paths only): 226
files, the number R-95 gives (202 in `crates/gateway/stt/`, 15 in
`realtime_stt/`, 9 single files). No other file's contents were
downloaded, and the old Gateway's file list was never shown or read. The
copy is in `C:\Users\cleanroom\Documents\old-gateway-r95\`, outside this
repo and never committed; helpers read the old code only there.

## Named by those files, but NOT read (the owner's answer, 2026-11-29: read none)

The R-95 files use or mention these other parts of the old Gateway. R-95
says they are not read, and the owner, asked on 2026-11-29, answered: read
none of them. What they did is written fresh from the spec and this repo's
own code.

When dictation is finished, the copy in
`C:\Users\cleanroom\Documents\old-gateway-r95\` is deleted (the owner,
2026-11-29); this file keeps the record.

**Dictation finished on 2026-11-29 (milestone 20.13).** The conductor's
delete of the copy was blocked by the session's safety check, so the folder
is still there, unused; the owner deletes it by hand (HANDOFF.md, "Waiting
for you"). No session reads it again.

| # | What the R-95 files lean on | Named as | Read? |
|---|---|---|---|
| 1 | The old settings code around `stt.rs` (the whole settings file's reader, profile names) | `gateway-config`: `Config`, `Config::from_toml_str`, `ProfileName`; the file that includes `stt.rs` | No |
| 2 | The old download and cache code, and the module `whisper_rows.rs` and `whisper_auto.rs` sit in | `gateway-local`: `LocalError`, `artifacts::ArtifactStore`, `resolve_cache_root`; the `assets` module's `ArchiveKind`, `ArchiveRef`, `WhisperAsset`, `WHISPER_ASSETS`, `CudaMachine`, `NvidiaProbe`, `cuda_visible_devices_hides_every_gpu`, `libstdcxx_defines` | No |
| 3 | The old progress reporting | `gateway-progress`: `Activity`, `ProgressHub` | No |
| 4 | The old error shape for answers | `gateway-protocol`: `wire::ErrorEnvelope` | No |
| 5 | The old build tool that limits file sizes | `build-ceiling` (each of the four `build.rs` files calls it) | No |
| 6 | The old Gateway's main program, which the start-up and whole-Gateway tests drive | `gateway`: `Gateway`, `ProfilesContext`, `commands::Command`, `error::GatewayError`, `error::error_chain`, `test_support` (`AdminPaths`, `GatedConstructionFactory`, `arm_boot_speech`, `boot_state_with_paths`, `fake_chat_backend`, `serve_state`, `wait_until`), the `boot` and `runner` modules that include the tests, `tests/it/main.rs`, `tests/it/support` (`TestServer`, `PHASE_TIMEOUT`, `send_within`) | No |
| 7 | The old workspace file that sets library versions and lint rules for the four voice crates | the root `Cargo.toml` (the `workspace = true` lines) | No |
| 8 | A recording file mentioned in a comment | `crates/gateway/capture.json` | No |

The two workflow files name only public GitHub actions and whisper.cpp's own
public source (MIT), nothing else of the old Gateway.

## Files read

All 226 were fetched on 2026-11-29 at commit `52fd92d`. "Read by" is filled
when a session first opens the file (the milestone that read it).
"plan" is the plan helper for PLAN-32.md (some files only for their header,
constants or a search; HANDOFF.md of 2026-11-29 gives the detail);
"conductor (plan)" is the conductor checking that plan.

| # | Path | Commit | Fetched | Read by |
|---|---|---|---|---|
| 1 | `.github/workflows/stt-miri.yml` | `52fd92d` | 2026-11-29 | plan |
| 2 | `.github/workflows/whisper-lib.yml` | `52fd92d` | 2026-11-29 | plan |
| 3 | `crates/gateway/app/src/boot/boot_speech_tests-persistence.rs` | `52fd92d` | 2026-11-29 | |
| 4 | `crates/gateway/app/src/boot/boot_speech_tests.rs` | `52fd92d` | 2026-11-29 | conductor (plan) |
| 5 | `crates/gateway/app/src/runner/stt_tests.rs` | `52fd92d` | 2026-11-29 | conductor (plan) |
| 6 | `crates/gateway/app/tests/it/realtime_stt.rs` | `52fd92d` | 2026-11-29 | |
| 7 | `crates/gateway/app/tests/it/realtime_stt/authentication.rs` | `52fd92d` | 2026-11-29 | plan |
| 8 | `crates/gateway/app/tests/it/realtime_stt/canonical_sequence.rs` | `52fd92d` | 2026-11-29 | |
| 9 | `crates/gateway/app/tests/it/realtime_stt/capacity.rs` | `52fd92d` | 2026-11-29 | |
| 10 | `crates/gateway/app/tests/it/realtime_stt/capture.rs` | `52fd92d` | 2026-11-29 | |
| 11 | `crates/gateway/app/tests/it/realtime_stt/estimated_overlap.rs` | `52fd92d` | 2026-11-29 | |
| 12 | `crates/gateway/app/tests/it/realtime_stt/hour.rs` | `52fd92d` | 2026-11-29 | |
| 13 | `crates/gateway/app/tests/it/realtime_stt/lifecycle.rs` | `52fd92d` | 2026-11-29 | |
| 14 | `crates/gateway/app/tests/it/realtime_stt/live_prefix.rs` | `52fd92d` | 2026-11-29 | |
| 15 | `crates/gateway/app/tests/it/realtime_stt/native.rs` | `52fd92d` | 2026-11-29 | |
| 16 | `crates/gateway/app/tests/it/realtime_stt/noise.rs` | `52fd92d` | 2026-11-29 | |
| 17 | `crates/gateway/app/tests/it/realtime_stt/overload.rs` | `52fd92d` | 2026-11-29 | |
| 18 | `crates/gateway/app/tests/it/realtime_stt/protocol.rs` | `52fd92d` | 2026-11-29 | |
| 19 | `crates/gateway/app/tests/it/realtime_stt/recovery.rs` | `52fd92d` | 2026-11-29 | |
| 20 | `crates/gateway/app/tests/it/realtime_stt/scheduling.rs` | `52fd92d` | 2026-11-29 | |
| 21 | `crates/gateway/app/tests/it/realtime_stt/window_revision.rs` | `52fd92d` | 2026-11-29 | |
| 22 | `crates/gateway/config/src/config/stt.rs` | `52fd92d` | 2026-11-29 | plan |
| 23 | `crates/gateway/local/src/artifacts/assets/whisper_auto.rs` | `52fd92d` | 2026-11-29 | plan, conductor (plan) |
| 24 | `crates/gateway/local/src/artifacts/assets/whisper_rows.rs` | `52fd92d` | 2026-11-29 | plan, 20.3 |
| 25 | `crates/gateway/stt/README.md` | `52fd92d` | 2026-11-29 | plan |
| 26 | `crates/gateway/stt/api/Cargo.toml` | `52fd92d` | 2026-11-29 | plan, conductor (plan) |
| 27 | `crates/gateway/stt/api/build.rs` | `52fd92d` | 2026-11-29 | plan, conductor (plan) |
| 28 | `crates/gateway/stt/api/src/admission.rs` | `52fd92d` | 2026-11-29 | plan, 20.5, 20.5 review |
| 29 | `crates/gateway/stt/api/src/artifacts-silero.rs` | `52fd92d` | 2026-11-29 | plan |
| 30 | `crates/gateway/stt/api/src/artifacts-tests.rs` | `52fd92d` | 2026-11-29 | plan |
| 31 | `crates/gateway/stt/api/src/artifacts.rs` | `52fd92d` | 2026-11-29 | plan |
| 32 | `crates/gateway/stt/api/src/audio-tests.rs` | `52fd92d` | 2026-11-29 | plan, 20.7, 20.7 review |
| 33 | `crates/gateway/stt/api/src/audio.rs` | `52fd92d` | 2026-11-29 | plan, 20.7, 20.7 review |
| 34 | `crates/gateway/stt/api/src/batch-native-tests.rs` | `52fd92d` | 2026-11-29 | plan |
| 35 | `crates/gateway/stt/api/src/batch-tests.rs` | `52fd92d` | 2026-11-29 | plan |
| 36 | `crates/gateway/stt/api/src/batch.rs` | `52fd92d` | 2026-11-29 | plan, 20.7 (search lines) |
| 37 | `crates/gateway/stt/api/src/generation-lease.rs` | `52fd92d` | 2026-11-29 | plan, 20.5, 20.5 review |
| 38 | `crates/gateway/stt/api/src/generation-snapshot.rs` | `52fd92d` | 2026-11-29 | plan, 20.5, 20.5 review |
| 39 | `crates/gateway/stt/api/src/generation.rs` | `52fd92d` | 2026-11-29 | plan, 20.5, 20.5 review |
| 40 | `crates/gateway/stt/api/src/guidance-tests.rs` | `52fd92d` | 2026-11-29 | plan, 20.7, 20.7 review |
| 41 | `crates/gateway/stt/api/src/guidance.rs` | `52fd92d` | 2026-11-29 | plan, 20.7, 20.7 review |
| 42 | `crates/gateway/stt/api/src/lib.rs` | `52fd92d` | 2026-11-29 | plan |
| 43 | `crates/gateway/stt/api/src/model.rs` | `52fd92d` | 2026-11-29 | plan |
| 44 | `crates/gateway/stt/api/src/realtime.rs` | `52fd92d` | 2026-11-29 | plan, 20.10 |
| 45 | `crates/gateway/stt/api/src/realtime/input.rs` | `52fd92d` | 2026-11-29 | plan, 20.7 (search lines), 20.8 (search lines), 20.8 review, 20.10 (outline), 20.10 |
| 46 | `crates/gateway/stt/api/src/realtime/item.rs` | `52fd92d` | 2026-11-29 | plan, 20.7 (search lines), 20.8 (search lines), 20.8 review, 20.10 (outline), 20.10 |
| 47 | `crates/gateway/stt/api/src/realtime/query.rs` | `52fd92d` | 2026-11-29 | plan, 20.1, 20.10 |
| 48 | `crates/gateway/stt/api/src/realtime/registry.rs` | `52fd92d` | 2026-11-29 | plan, 20.10 |
| 49 | `crates/gateway/stt/api/src/realtime/result_mailbox.rs` | `52fd92d` | 2026-11-29 | plan, 20.10 (outline), 20.10 |
| 50 | `crates/gateway/stt/api/src/realtime/route-errors.rs` | `52fd92d` | 2026-11-29 | plan, 20.9 review, 20.10 |
| 51 | `crates/gateway/stt/api/src/realtime/route-tests.rs` | `52fd92d` | 2026-11-29 | plan, 20.10 |
| 52 | `crates/gateway/stt/api/src/realtime/route.rs` | `52fd92d` | 2026-11-29 | plan, 20.7 (search lines), 20.8 (search lines), 20.9 review (search lines), 20.10, 20.10 review |
| 53 | `crates/gateway/stt/api/src/realtime/session.rs` | `52fd92d` | 2026-11-29 | plan, 20.8 (search lines), 20.10 |
| 54 | `crates/gateway/stt/api/src/realtime/session/items-tests.rs` | `52fd92d` | 2026-11-29 | plan, 20.10 |
| 55 | `crates/gateway/stt/api/src/realtime/session/items.rs` | `52fd92d` | 2026-11-29 | plan, 20.8 (search lines), 20.10 (outline), 20.10 |
| 56 | `crates/gateway/stt/api/src/realtime/session/route-tests-interim.rs` | `52fd92d` | 2026-11-29 | plan, 20.10 |
| 57 | `crates/gateway/stt/api/src/realtime/session/route-tests.rs` | `52fd92d` | 2026-11-29 | plan, 20.10 |
| 58 | `crates/gateway/stt/api/src/realtime/session/route.rs` | `52fd92d` | 2026-11-29 | plan, 20.7 (search lines), 20.8 (search lines), 20.8 review, 20.10 (outline), 20.10 |
| 59 | `crates/gateway/stt/api/src/realtime/session/state.rs` | `52fd92d` | 2026-11-29 | plan, 20.10 |
| 60 | `crates/gateway/stt/api/src/realtime/session/tests.rs` | `52fd92d` | 2026-11-29 | plan, 20.10 |
| 61 | `crates/gateway/stt/api/src/realtime/wire.rs` | `52fd92d` | 2026-11-29 | plan, 20.9, 20.9 review, 20.10 |
| 62 | `crates/gateway/stt/api/src/realtime/wire/client.rs` | `52fd92d` | 2026-11-29 | plan, 20.9, 20.9 review, 20.10 |
| 63 | `crates/gateway/stt/api/src/realtime/wire/server-events.rs` | `52fd92d` | 2026-11-29 | plan, 20.9, 20.9 review, 20.10 |
| 64 | `crates/gateway/stt/api/src/realtime/wire/server.rs` | `52fd92d` | 2026-11-29 | plan, 20.9, 20.9 review, 20.10 |
| 65 | `crates/gateway/stt/api/src/realtime/wire/tests.rs` | `52fd92d` | 2026-11-29 | plan, 20.9, 20.10 |
| 66 | `crates/gateway/stt/api/src/realtime/wire/vocabulary.rs` | `52fd92d` | 2026-11-29 | plan, 20.9, 20.9 review, 20.10 |
| 67 | `crates/gateway/stt/api/src/segment.rs` | `52fd92d` | 2026-11-29 | plan, 20.7, 20.7 review, 20.8 (search lines) |
| 68 | `crates/gateway/stt/api/src/segment/boundary.rs` | `52fd92d` | 2026-11-29 | plan, 20.7, 20.7 review |
| 69 | `crates/gateway/stt/api/src/segment/endpoint-tests.rs` | `52fd92d` | 2026-11-29 | plan, 20.7, 20.7 review |
| 70 | `crates/gateway/stt/api/src/segment/endpoint.rs` | `52fd92d` | 2026-11-29 | plan, 20.7, 20.7 review |
| 71 | `crates/gateway/stt/api/src/segment/tests-pause.rs` | `52fd92d` | 2026-11-29 | plan, 20.7, 20.7 review |
| 72 | `crates/gateway/stt/api/src/segment/tests.rs` | `52fd92d` | 2026-11-29 | plan, 20.7, 20.7 review |
| 73 | `crates/gateway/stt/api/src/service.rs` | `52fd92d` | 2026-11-29 | plan |
| 74 | `crates/gateway/stt/api/src/status.rs` | `52fd92d` | 2026-11-29 | plan |
| 75 | `crates/gateway/stt/api/src/take.rs` | `52fd92d` | 2026-11-29 | plan, 20.7, 20.7 review, 20.8, 20.8 review, 20.10 (search lines) |
| 76 | `crates/gateway/stt/api/src/take/agreement-final-overlap-tests.rs` | `52fd92d` | 2026-11-29 | plan, 20.7, 20.7 review |
| 77 | `crates/gateway/stt/api/src/take/agreement-final-overlap.rs` | `52fd92d` | 2026-11-29 | plan, 20.7, 20.7 review |
| 78 | `crates/gateway/stt/api/src/take/agreement-projection.rs` | `52fd92d` | 2026-11-29 | plan, 20.7, 20.7 review |
| 79 | `crates/gateway/stt/api/src/take/agreement.rs` | `52fd92d` | 2026-11-29 | plan, 20.7, 20.7 review |
| 80 | `crates/gateway/stt/api/src/take/detector_tests.rs` | `52fd92d` | 2026-11-29 | plan, 20.8, 20.8 review |
| 81 | `crates/gateway/stt/api/src/take/final_decode.rs` | `52fd92d` | 2026-11-29 | plan, 20.7 (search lines), 20.8, 20.8 review |
| 82 | `crates/gateway/stt/api/src/take/final_outcome.rs` | `52fd92d` | 2026-11-29 | plan, 20.8, 20.8 review |
| 83 | `crates/gateway/stt/api/src/take/finalization.rs` | `52fd92d` | 2026-11-29 | plan, 20.7 (search lines), 20.8, 20.8 review |
| 84 | `crates/gateway/stt/api/src/take/finalization/release_tests.rs` | `52fd92d` | 2026-11-29 | plan, 20.8, 20.8 review |
| 85 | `crates/gateway/stt/api/src/take/finalization/retry.rs` | `52fd92d` | 2026-11-29 | plan, 20.7 (search lines), 20.8, 20.8 review |
| 86 | `crates/gateway/stt/api/src/take/finalization/short_tests.rs` | `52fd92d` | 2026-11-29 | plan, 20.8, 20.8 review |
| 87 | `crates/gateway/stt/api/src/take/finalization/speech_tests.rs` | `52fd92d` | 2026-11-29 | plan, 20.8, 20.8 review |
| 88 | `crates/gateway/stt/api/src/take/finalization/tests.rs` | `52fd92d` | 2026-11-29 | plan, 20.8, 20.8 review |
| 89 | `crates/gateway/stt/api/src/take/interim-tests.rs` | `52fd92d` | 2026-11-29 | plan, 20.7, 20.8, 20.8 review |
| 90 | `crates/gateway/stt/api/src/take/interim.rs` | `52fd92d` | 2026-11-29 | plan, 20.7, 20.7 review, 20.8, 20.8 review |
| 91 | `crates/gateway/stt/api/src/take/live_prefix.rs` | `52fd92d` | 2026-11-29 | plan, 20.7, 20.7 review |
| 92 | `crates/gateway/stt/api/src/take/pcm-tests.rs` | `52fd92d` | 2026-11-29 | plan, 20.7, 20.7 review |
| 93 | `crates/gateway/stt/api/src/take/pcm.rs` | `52fd92d` | 2026-11-29 | plan, 20.7, 20.7 review |
| 94 | `crates/gateway/stt/api/src/take/state.rs` | `52fd92d` | 2026-11-29 | plan, 20.7 (search lines), 20.7 review, 20.8, 20.8 review |
| 95 | `crates/gateway/stt/api/src/take/state/alignment_tests-adversaries.rs` | `52fd92d` | 2026-11-29 | plan, 20.8, 20.8 review |
| 96 | `crates/gateway/stt/api/src/take/state/alignment_tests.rs` | `52fd92d` | 2026-11-29 | plan, 20.8, 20.8 review |
| 97 | `crates/gateway/stt/api/src/take/state/reconcile.rs` | `52fd92d` | 2026-11-29 | plan, 20.7 (search lines), 20.8, 20.8 review |
| 98 | `crates/gateway/stt/api/src/take/state/tests-live-prefix.rs` | `52fd92d` | 2026-11-29 | plan, 20.8, 20.8 review |
| 99 | `crates/gateway/stt/api/src/take/state/tests-rewrite.rs` | `52fd92d` | 2026-11-29 | plan, 20.8, 20.8 review |
| 100 | `crates/gateway/stt/api/src/take/state/tests.rs` | `52fd92d` | 2026-11-29 | plan, 20.8, 20.8 review |
| 101 | `crates/gateway/stt/api/src/take/tests.rs` | `52fd92d` | 2026-11-29 | plan, 20.8, 20.8 review |
| 102 | `crates/gateway/stt/api/src/take/text.rs` | `52fd92d` | 2026-11-29 | plan, 20.7, 20.7 review |
| 103 | `crates/gateway/stt/api/src/take/window.rs` | `52fd92d` | 2026-11-29 | plan, 20.7, 20.7 review |
| 104 | `crates/gateway/stt/api/src/take/window/commit_tests.rs` | `52fd92d` | 2026-11-29 | plan, 20.7, 20.7 review |
| 105 | `crates/gateway/stt/api/src/take/window/echo.rs` | `52fd92d` | 2026-11-29 | plan, 20.7, 20.7 review |
| 106 | `crates/gateway/stt/api/src/take/window/evidence.rs` | `52fd92d` | 2026-11-29 | plan, 20.7, 20.7 review |
| 107 | `crates/gateway/stt/api/src/take/window/live_prefix_tests.rs` | `52fd92d` | 2026-11-29 | plan, 20.7, 20.7 review |
| 108 | `crates/gateway/stt/api/src/take/window/tests.rs` | `52fd92d` | 2026-11-29 | plan, 20.7, 20.7 review, 20.8 |
| 109 | `crates/gateway/stt/api/src/test_fixtures.rs` | `52fd92d` | 2026-11-29 | plan, 20.8, 20.10 (outline), 20.10 |
| 110 | `crates/gateway/stt/api/src/test_fixtures/generation.rs` | `52fd92d` | 2026-11-29 | plan, 20.10 |
| 111 | `crates/gateway/stt/api/src/test_fixtures/hour.rs` | `52fd92d` | 2026-11-29 | plan, 20.7 (search lines), 20.10 (search lines) |
| 112 | `crates/gateway/stt/api/src/test_fixtures/native.rs` | `52fd92d` | 2026-11-29 | plan |
| 113 | `crates/gateway/stt/api/src/test_fixtures/replay-script.rs` | `52fd92d` | 2026-11-29 | plan, 20.7 (search lines), 20.8, 20.10 (outline), 20.10 |
| 114 | `crates/gateway/stt/api/src/test_fixtures/replay.rs` | `52fd92d` | 2026-11-29 | plan, 20.7 (search lines), 20.8, 20.10 (outline), 20.10 |
| 115 | `crates/gateway/stt/api/src/test_fixtures/segment.rs` | `52fd92d` | 2026-11-29 | plan, 20.8, 20.10 (outline), 20.10 |
| 116 | `crates/gateway/stt/api/src/test_fixtures/session.rs` | `52fd92d` | 2026-11-29 | plan, 20.7 (search lines), 20.8, 20.10 (outline), 20.10 |
| 117 | `crates/gateway/stt/api/src/test_fixtures/silero.rs` | `52fd92d` | 2026-11-29 | plan, 20.10 |
| 118 | `crates/gateway/stt/api/src/test_fixtures/warnings.rs` | `52fd92d` | 2026-11-29 | plan |
| 119 | `crates/gateway/stt/api/tests/common/mod.rs` | `52fd92d` | 2026-11-29 | |
| 120 | `crates/gateway/stt/api/tests/common/native_runtime.rs` | `52fd92d` | 2026-11-29 | |
| 121 | `crates/gateway/stt/api/tests/fixtures/audio/pcm16le-24khz.json` | `52fd92d` | 2026-11-29 | plan, 20.7, 20.7 review |
| 122 | `crates/gateway/stt/api/tests/fixtures/realtime/client-events.json` | `52fd92d` | 2026-11-29 | plan, 20.9, 20.9 review |
| 123 | `crates/gateway/stt/api/tests/fixtures/realtime/effective-sessions.json` | `52fd92d` | 2026-11-29 | plan, 20.9, 20.9 review |
| 124 | `crates/gateway/stt/api/tests/fixtures/realtime/invalid-sequences.json` | `52fd92d` | 2026-11-29 | plan, 20.9, 20.9 review |
| 125 | `crates/gateway/stt/api/tests/fixtures/realtime/server-events.json` | `52fd92d` | 2026-11-29 | plan, 20.9, 20.9 review |
| 126 | `crates/gateway/stt/api/tests/fixtures/realtime/valid-sequences.json` | `52fd92d` | 2026-11-29 | plan, 20.9 (search lines), 20.9, 20.9 review |
| 127 | `crates/gateway/stt/api/tests/fixtures/replay/baseline.json` | `52fd92d` | 2026-11-29 | |
| 128 | `crates/gateway/stt/api/tests/fixtures/replay/jfk-native-recaptured.json` | `52fd92d` | 2026-11-29 | |
| 129 | `crates/gateway/stt/api/tests/fixtures/replay/jfk-native-recaptured.snapshots.json` | `52fd92d` | 2026-11-29 | |
| 130 | `crates/gateway/stt/api/tests/fixtures/replay/jfk-native.json` | `52fd92d` | 2026-11-29 | 20.8 |
| 131 | `crates/gateway/stt/api/tests/fixtures/replay/jfk-native.snapshots.json` | `52fd92d` | 2026-11-29 | |
| 132 | `crates/gateway/stt/api/tests/fixtures/replay/metrics.json` | `52fd92d` | 2026-11-29 | |
| 133 | `crates/gateway/stt/api/tests/fixtures/replay/scripted-agreed-shrink.json` | `52fd92d` | 2026-11-29 | 20.10 |
| 134 | `crates/gateway/stt/api/tests/fixtures/replay/scripted-agreed-shrink.snapshots.json` | `52fd92d` | 2026-11-29 | 20.10 |
| 135 | `crates/gateway/stt/api/tests/fixtures/replay/scripted-final-word.json` | `52fd92d` | 2026-11-29 | 20.8, 20.10 |
| 136 | `crates/gateway/stt/api/tests/fixtures/replay/scripted-final-word.snapshots.json` | `52fd92d` | 2026-11-29 | 20.8, 20.10 |
| 137 | `crates/gateway/stt/api/tests/fixtures/replay/scripted-punctuation-case.json` | `52fd92d` | 2026-11-29 | 20.10 |
| 138 | `crates/gateway/stt/api/tests/fixtures/replay/scripted-punctuation-case.snapshots.json` | `52fd92d` | 2026-11-29 | 20.10 |
| 139 | `crates/gateway/stt/api/tests/fixtures/replay/scripted-short-word-final.json` | `52fd92d` | 2026-11-29 | 20.10 |
| 140 | `crates/gateway/stt/api/tests/fixtures/replay/scripted-short-word-final.snapshots.json` | `52fd92d` | 2026-11-29 | 20.10 |
| 141 | `crates/gateway/stt/api/tests/fixtures/replay/scripted-silence-short-word.json` | `52fd92d` | 2026-11-29 | 20.10 |
| 142 | `crates/gateway/stt/api/tests/fixtures/replay/scripted-silence-short-word.snapshots.json` | `52fd92d` | 2026-11-29 | 20.10 |
| 143 | `crates/gateway/stt/api/tests/fixtures/replay/scripted-skipped-word-then-speech.json` | `52fd92d` | 2026-11-29 | 20.10 |
| 144 | `crates/gateway/stt/api/tests/fixtures/replay/scripted-skipped-word-then-speech.snapshots.json` | `52fd92d` | 2026-11-29 | 20.10 |
| 145 | `crates/gateway/stt/api/tests/fixtures/replay/scripted-sliding-window.json` | `52fd92d` | 2026-11-29 | 20.10 |
| 146 | `crates/gateway/stt/api/tests/fixtures/replay/scripted-sliding-window.snapshots.json` | `52fd92d` | 2026-11-29 | 20.10 |
| 147 | `crates/gateway/stt/api/tests/fixtures/replay/scripted-trailing-echo-same-pass.json` | `52fd92d` | 2026-11-29 | 20.10 |
| 148 | `crates/gateway/stt/api/tests/fixtures/replay/scripted-trailing-echo-same-pass.snapshots.json` | `52fd92d` | 2026-11-29 | 20.10 |
| 149 | `crates/gateway/stt/api/tests/fixtures/replay/scripted-trailing-echo.json` | `52fd92d` | 2026-11-29 | 20.10 |
| 150 | `crates/gateway/stt/api/tests/fixtures/replay/scripted-trailing-echo.snapshots.json` | `52fd92d` | 2026-11-29 | 20.10 |
| 151 | `crates/gateway/stt/api/tests/it/batch.rs` | `52fd92d` | 2026-11-29 | |
| 152 | `crates/gateway/stt/api/tests/it/generation.rs` | `52fd92d` | 2026-11-29 | |
| 153 | `crates/gateway/stt/api/tests/it/initial_load.rs` | `52fd92d` | 2026-11-29 | |
| 154 | `crates/gateway/stt/api/tests/it/long_speech.rs` | `52fd92d` | 2026-11-29 | |
| 155 | `crates/gateway/stt/api/tests/it/main.rs` | `52fd92d` | 2026-11-29 | plan, 20.8, 20.10 (outline), 20.10 |
| 156 | `crates/gateway/stt/api/tests/it/native_session.rs` | `52fd92d` | 2026-11-29 | |
| 157 | `crates/gateway/stt/api/tests/it/native_session/audio.rs` | `52fd92d` | 2026-11-29 | |
| 158 | `crates/gateway/stt/api/tests/it/realtime_fixtures.rs` | `52fd92d` | 2026-11-29 | 20.9 |
| 159 | `crates/gateway/stt/api/tests/it/realtime_fixtures/events.rs` | `52fd92d` | 2026-11-29 | 20.9 |
| 160 | `crates/gateway/stt/api/tests/it/realtime_fixtures/sequences.rs` | `52fd92d` | 2026-11-29 | 20.9 |
| 161 | `crates/gateway/stt/api/tests/it/realtime_forced_windows.rs` | `52fd92d` | 2026-11-29 | 20.8, 20.10 (outline), 20.10 |
| 162 | `crates/gateway/stt/api/tests/it/realtime_forced_windows/hour.rs` | `52fd92d` | 2026-11-29 | |
| 163 | `crates/gateway/stt/api/tests/it/realtime_session.rs` | `52fd92d` | 2026-11-29 | 20.10 (outline), 20.10 |
| 164 | `crates/gateway/stt/api/tests/it/realtime_session/commit.rs` | `52fd92d` | 2026-11-29 | 20.10 |
| 165 | `crates/gateway/stt/api/tests/it/realtime_session/end_session.rs` | `52fd92d` | 2026-11-29 | 20.10 |
| 166 | `crates/gateway/stt/api/tests/it/realtime_session/finalization.rs` | `52fd92d` | 2026-11-29 | 20.10 |
| 167 | `crates/gateway/stt/api/tests/it/realtime_session/interim.rs` | `52fd92d` | 2026-11-29 | 20.10 |
| 168 | `crates/gateway/stt/api/tests/it/realtime_session/lifecycle.rs` | `52fd92d` | 2026-11-29 | 20.10 |
| 169 | `crates/gateway/stt/api/tests/it/replay.rs` | `52fd92d` | 2026-11-29 | 20.8, 20.10 (outline), 20.10 |
| 170 | `crates/gateway/stt/api/tests/it/replay/metrics.rs` | `52fd92d` | 2026-11-29 | |
| 171 | `crates/gateway/stt/api/tests/it/replay/native_capture.rs` | `52fd92d` | 2026-11-29 | |
| 172 | `crates/gateway/stt/api/tests/it/replay/native_capture/recording.rs` | `52fd92d` | 2026-11-29 | |
| 173 | `crates/gateway/stt/api/tests/it/replay/repeats.rs` | `52fd92d` | 2026-11-29 | 20.8, 20.10 (outline), 20.10 |
| 174 | `crates/gateway/stt/api/tests/it/service.rs` | `52fd92d` | 2026-11-29 | |
| 175 | `crates/gateway/stt/backend-whisper/Cargo.toml` | `52fd92d` | 2026-11-29 | plan, conductor (plan) |
| 176 | `crates/gateway/stt/backend-whisper/build.rs` | `52fd92d` | 2026-11-29 | plan, conductor (plan) |
| 177 | `crates/gateway/stt/backend-whisper/src/config.rs` | `52fd92d` | 2026-11-29 | plan, 20.5 |
| 178 | `crates/gateway/stt/backend-whisper/src/guard.rs` | `52fd92d` | 2026-11-29 | plan, 20.5, 20.5 review |
| 179 | `crates/gateway/stt/backend-whisper/src/lib.rs` | `52fd92d` | 2026-11-29 | plan, 20.5 |
| 180 | `crates/gateway/stt/backend-whisper/src/model-warm-up.rs` | `52fd92d` | 2026-11-29 | plan, 20.5 |
| 181 | `crates/gateway/stt/backend-whisper/src/model.rs` | `52fd92d` | 2026-11-29 | plan, 20.4, 20.4 review, 20.5, 20.5 review |
| 182 | `crates/gateway/stt/backend-whisper/src/profile.rs` | `52fd92d` | 2026-11-29 | plan, 20.5, 20.5 review |
| 183 | `crates/gateway/stt/backend-whisper/src/prompt.rs` | `52fd92d` | 2026-11-29 | plan, 20.5, 20.5 review |
| 184 | `crates/gateway/stt/backend-whisper/src/silero.rs` | `52fd92d` | 2026-11-29 | plan, 20.4 review, 20.5 |
| 185 | `crates/gateway/stt/backend-whisper/src/words.rs` | `52fd92d` | 2026-11-29 | plan, 20.5 |
| 186 | `crates/gateway/stt/backend-whisper/tests/common/mod.rs` | `52fd92d` | 2026-11-29 | |
| 187 | `crates/gateway/stt/backend-whisper/tests/native_interim_timing.rs` | `52fd92d` | 2026-11-29 | |
| 188 | `crates/gateway/stt/backend-whisper/tests/native_silero.rs` | `52fd92d` | 2026-11-29 | |
| 189 | `crates/gateway/stt/backend-whisper/tests/native_warm_up.rs` | `52fd92d` | 2026-11-29 | |
| 190 | `crates/gateway/stt/backend-whisper/tests/native_whisper.rs` | `52fd92d` | 2026-11-29 | |
| 191 | `crates/gateway/stt/engine/AGENTS.md` | `52fd92d` | 2026-11-29 | plan, 20.4 |
| 192 | `crates/gateway/stt/engine/Cargo.toml` | `52fd92d` | 2026-11-29 | plan, conductor (plan), 20.4 |
| 193 | `crates/gateway/stt/engine/build.rs` | `52fd92d` | 2026-11-29 | plan, conductor (plan) |
| 194 | `crates/gateway/stt/engine/src/decoder.rs` | `52fd92d` | 2026-11-29 | plan, 20.4, 20.4 review |
| 195 | `crates/gateway/stt/engine/src/detector.rs` | `52fd92d` | 2026-11-29 | plan, 20.4 |
| 196 | `crates/gateway/stt/engine/src/engine.rs` | `52fd92d` | 2026-11-29 | plan, 20.4, 20.4 review |
| 197 | `crates/gateway/stt/engine/src/error.rs` | `52fd92d` | 2026-11-29 | plan, 20.4 |
| 198 | `crates/gateway/stt/engine/src/lib.rs` | `52fd92d` | 2026-11-29 | plan, 20.4 |
| 199 | `crates/gateway/stt/engine/src/policy.rs` | `52fd92d` | 2026-11-29 | plan, 20.4, 20.4 review |
| 200 | `crates/gateway/stt/engine/src/startup.rs` | `52fd92d` | 2026-11-29 | plan, 20.4, 20.4 review |
| 201 | `crates/gateway/stt/engine/src/test_fixtures.rs` | `52fd92d` | 2026-11-29 | plan, 20.4 |
| 202 | `crates/gateway/stt/engine/src/test_fixtures/detector.rs` | `52fd92d` | 2026-11-29 | plan, 20.4 |
| 203 | `crates/gateway/stt/engine/src/test_fixtures/native.rs` | `52fd92d` | 2026-11-29 | plan, 20.4 |
| 204 | `crates/gateway/stt/engine/src/test_fixtures/scenarios.rs` | `52fd92d` | 2026-11-29 | plan, 20.4 |
| 205 | `crates/gateway/stt/engine/src/test_fixtures/tests-scenario-cleanup-construction.rs` | `52fd92d` | 2026-11-29 | plan |
| 206 | `crates/gateway/stt/engine/src/test_fixtures/tests-scenario-cleanup-decode.rs` | `52fd92d` | 2026-11-29 | plan |
| 207 | `crates/gateway/stt/engine/src/test_fixtures/tests-scenario-cleanup.rs` | `52fd92d` | 2026-11-29 | plan |
| 208 | `crates/gateway/stt/engine/src/test_fixtures/tests.rs` | `52fd92d` | 2026-11-29 | plan |
| 209 | `crates/gateway/stt/engine/src/translation.rs` | `52fd92d` | 2026-11-29 | plan, 20.4, 20.4 review |
| 210 | `crates/gateway/stt/engine/src/worker-tests.rs` | `52fd92d` | 2026-11-29 | plan, 20.4 |
| 211 | `crates/gateway/stt/engine/src/worker.rs` | `52fd92d` | 2026-11-29 | plan, 20.4, 20.4 review |
| 212 | `crates/gateway/stt/engine/tests/engine_contract.rs` | `52fd92d` | 2026-11-29 | 20.4 |
| 213 | `crates/gateway/stt/engine/tests/feature_boundary.rs` | `52fd92d` | 2026-11-29 | |
| 214 | `crates/gateway/stt/engine/tests/startup_cleanup.rs` | `52fd92d` | 2026-11-29 | |
| 215 | `crates/gateway/stt/whisper-ffi/AGENTS.md` | `52fd92d` | 2026-11-29 | plan, 20.4 |
| 216 | `crates/gateway/stt/whisper-ffi/Cargo.toml` | `52fd92d` | 2026-11-29 | plan, conductor (plan), 20.4 |
| 217 | `crates/gateway/stt/whisper-ffi/build.rs` | `52fd92d` | 2026-11-29 | plan, conductor (plan) |
| 218 | `crates/gateway/stt/whisper-ffi/src/context.rs` | `52fd92d` | 2026-11-29 | plan, 20.4, 20.4 review |
| 219 | `crates/gateway/stt/whisper-ffi/src/error.rs` | `52fd92d` | 2026-11-29 | plan, 20.4, 20.4 review |
| 220 | `crates/gateway/stt/whisper-ffi/src/lib.rs` | `52fd92d` | 2026-11-29 | plan, 20.4, 20.4 review, 20.13 |
| 221 | `crates/gateway/stt/whisper-ffi/src/library.rs` | `52fd92d` | 2026-11-29 | plan, 20.4, 20.4 review |
| 222 | `crates/gateway/stt/whisper-ffi/src/log.rs` | `52fd92d` | 2026-11-29 | plan, 20.4, 20.4 review |
| 223 | `crates/gateway/stt/whisper-ffi/src/params.rs` | `52fd92d` | 2026-11-29 | plan, 20.4, 20.4 review |
| 224 | `crates/gateway/stt/whisper-ffi/src/raw.rs` | `52fd92d` | 2026-11-29 | plan, 20.4, 20.4 review |
| 225 | `crates/gateway/stt/whisper-ffi/src/vad-tests.rs` | `52fd92d` | 2026-11-29 | plan, 20.4 |
| 226 | `crates/gateway/stt/whisper-ffi/src/vad.rs` | `52fd92d` | 2026-11-29 | plan, 20.4, 20.4 review |
