# Later

Things left for later stages (CLAUDE.md: anything extra goes here, not into
the code).

- **The test safeguard on Linux and macOS** (fix before stage 6, other
  platforms). There, the safeguard's real-home lookup reads `$HOME`, which
  tests replace, so it cannot tell the real `~/.runvil` apart. And it works
  out `..` from the text alone, which is right on Windows but wrong where
  `link/..` climbs out of a linked folder.
- **More of the fake outside services** (`gateway-fakes`, add with the stage
  that needs each; R-46 lists the full set). The MVP's fakes leave out:
  - fake llama-server: `/v1/completions`, `/v1/embeddings`, `/rerank`,
    `/tokenize`, `/detokenize`, `/metrics` and `/slots` (speed readings,
    S-21.25, and saving conversations, S-10.18); refusing an unknown option
    at start (S-11.17); vision (`--mmproj`, `modalities`); several models at
    once in one state folder (start numbers are counted from one shared
    record);
  - fake Hugging Face: the token-refused path (`Invalid credentials in
    Authorization header`, S-17.6); Xet (`X-Xet-Hash`, S-18.9 to S-18.11);
    search and model pages (S-17.13, S-17.14); fake ModelScope (S-17.3,
    S-18.8);
  - fake GitHub: `releases/latest` and release notes (S-13.28); `.tar.gz`
    builds (S-13.12); a ready-made rate-limit rule (tests write one with
    `Rule` today, S-13.9);
  - fake online providers and a fake search provider (R-46, stage 3).
- **Launches, the log and stopping** (left from milestone 1.2):
  - a launch that takes the instance lock after waiting does not rotate
    `gateway.log` (it opened the log to append before it held the lock),
    and a losing launch that opens `gateway.log` just before the winner
    rotates it writes into `gateway.log.1`;
  - closing the console window (`CTRL_CLOSE_EVENT`) is not handled, only
    Ctrl+C, so `gateway.json` is left behind (Workshop treats it as stale);
  - Ctrl+C has no outside test (the owner checks it by hand).

## Partly built in the MVP

- **S-2.15, the Gateway's own key when the settings file has none.**
  Generating a key and keeping it encrypted is stage 2 (with secrets). The
  MVP writes the first-run key in plain text in `settings.toml` and refuses
  to start with a file that has no `[server] api_key`
  (`server.api_key is missing`).
- **Keys written by hand** (the spec is silent; decide later):
  - a very short key is hidden from the log by its exact value wherever it
    appears, so ordinary words in log lines can come out garbled;
  - a key with spaces around it never matches, because the key a caller
    sends with `Bearer` is trimmed.
- **C-3.5, a second launch.** Only "exit 0 without starting a second
  Gateway" is built; the browser hand-off, `--print-url` and `--login` are
  stage 2.
- **C-3.7, `POST /shutdown`.** The 403 for a caller on another computer has
  only an inside test: it cannot be reached while the MVP binds loopback; an
  outside test comes with the explicit address (C-1.6) in stage 2.
  Cancelling downloads comes with downloads.
- **S-1.24, the stop sequence.** Cancelling downloads, stopping model
  servers and the `gateway_stopping` event come in sprints 2 and 3.
- **C-5.1, the model list.** The model entries' fields come in sprint 2.
- **C-7.4, the progress stream.** "One event per change" is tested only
  inside the code; the stream merges changes that come faster than a reader
  takes them into the newest one. An outside test comes when progress
  changes, in sprint 2.
