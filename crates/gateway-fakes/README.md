# gateway-fakes

Fake outside services for the Gateway's tests (REQUIREMENTS R-46): small
programs the Gateway reaches only through settings a user could set,
and the library tests use to set them up and read what they received. It
never depends on the `gateway` crate (`cargo test -p xtask` checks this).

- **`fake-llama-server`** stands in for llama.cpp's `llama-server`. The
  Gateway starts it as it starts the real one: from `[local]
  llama_server_path` or `RUNVIL_LLAMA_SERVER` (`llama::install` copies it in
  as `llama-server.exe`), or unpacked from a build zip the fake GitHub serves
  (`llama::llama_zip`, deflated like the real ones). A test steers it
  through files, since it cannot reach the command line: a pointer file
  beside the program names the test's state folder (without one it refuses
  to start, so it never writes beside itself); `control.json` there
  (`llama::Control`, read at each start) chooses how each start behaves
  (crash at start, load slowly, stay loading until the file `release-load`
  appears, never become ready, exit a while after becoming ready, fail
  `/props`, leave the context out of `/props`) and how chats are answered
  (canned text, reasoning and tool calls, held until the file `release`
  appears, crash
  or error part-way,
  end without `[DONE]`, slow chunks) and what `--help` prints. It records each start (`runs.jsonl`:
  arguments, unknown options, port, `LLAMA_API_KEY`) and each request
  (`requests.jsonl`). Routes: `/health`, `/props`, `/v1/models`,
  `/v1/chat/completions` (plain and streamed); `--help` (llama-server's
  option list, or the control file's text; each `--help` run is recorded
  too), `--version` and `--list-devices` (one fake Vulkan card, or the
  control file's text and exit code). `--flash-attn` may come with or
  without a value.
- **Fake ggml libraries** (`ggml::install`) stand in for llama.cpp's
  `ggml-base` and `ggml-vulkan` shared libraries, which the Gateway's real
  hidden Vulkan probe loads from the model server's folder through its
  normal FFI. The cdylib's source is `src/ggml/fixture.rs`; `ggml::install`
  compiles it once per test process (with `rustc`, no C compiler) in a
  temporary folder it removes again, and copies it into the folder under both
  library names; a control file named by `ggml::CONTROL_VARIABLE` (read only
  by the fake libraries) sets the devices (integrated type, memory, name,
  description), an error message and exit 1, a crash, or a delay, and each
  probe run is recorded in `<control file>.runs.jsonl`.
- **`fake-hf`** stands in for Hugging Face at `[hf] base_url`: the file list
  (`/api/models/<org>/<repo>/tree/main`, with sizes and SHA-256, paged on
  request) and file downloads (`/<org>/<repo>/resolve/main/<path>`, with
  ranges), the search (`/api/models?search=…`), model pages
  (`/api/models/<org>/<repo>?blobs=true`) and publishers' pictures that
  answer 404 (`/api/avatars/<owner>`). Settings in `fake-hf.json` give each
  repo's search details and choose wrong checksums, dropped
  connections, ignored ranges, slow transfer, gated repos, a 401 or 404 for
  missing repos, redirects to a file host on a second port, and any status.
- **`fake-github`** stands in for llama.cpp's official releases at
  `RUNVIL_GITHUB_API_URL`: the release list, a release by tag and the release
  files, each with its `digest`. Settings in `fake-github.json` list the
  releases and choose missing files, missing or wrong digests, redirects to an
  assets host on a second port, and any status (rate limits included).
  `repo` makes it another repo's releases (`cloudflare/cloudflared`), and
  `releases/latest` answers the first that is neither a draft nor a
  prerelease.
- **`fake-cloudflared`** stands in for Cloudflare's `cloudflared`, so no
  test runs a real tunnel (S-3.21): copied where the Gateway keeps its own
  copy (`cloudflared::install`) or served as the fake GitHub's release
  file. Each run records its arguments, process id and a loopback "alive
  port" that answers while it lives (`cloudflared.runs.jsonl`), prints a
  `https://<name>.trycloudflare.com` line (or not), and runs until ended,
  until `exit_after_ms`, or at most `lifetime_ms` (`cloudflared.json`).

The two web fakes are started by tests with `--root <folder> --port 0`
(`FakeServer`); each prints `listening on http://127.0.0.1:<port>` first and
stops when its standard input closes, so it never outlives the test. Tests use
`TestDir` for a temporary folder each (R-40) and stop only the processes they
started, by handle (R-43).
