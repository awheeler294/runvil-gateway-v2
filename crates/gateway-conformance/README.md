# gateway-conformance

Outside-only tests of the Gateway. It starts the built `runvil-gateway`
executable as a separate process in a temporary home and checks it only
through its routes, files and command line, never through the `gateway`
crate's code (it must not depend on that crate; `cargo test -p xtask` checks
this). The library part is the harness: a temporary folder per test (named
from the test, the process id and a counter, removed and checked gone
afterwards), an environment with every folder variable pointed into it and
the variables of REQUIREMENTS R-42 cleared (GitHub set to an address nothing
answers at, `NO_GITHUB`, unless a test starts the fake GitHub), a refusal to start a Gateway
unless every folder it would use is inside that folder, a settings file
written when a test has none (Hugging Face at `NO_HF`, an address nothing
answers at, and no models) and a refusal to start a Gateway whose settings
file names a Hugging Face address off this computer, or none
(`GatewayCommand::first_run` lets the Gateway write its own first-run file
only when it can find no model server program, so nothing is downloaded), and stopping only the
processes it started, by handle. `fake_exe` builds the fake programs of
`gateway-fakes` (a dev-dependency) for the tests that need them. A Gateway can be started with its output
collected, or as Workshop starts it (`GatewayCommand::like_workshop`: no
arguments, standard streams sent to null, detached in a new process group,
but kept in the test runner's job; `with_workshops_exact_flags` also breaks
away from the job as Workshop does, for the one test that checks it). It also has a raw
HTTP client that frames answers by `Content-Length` as Workshop's discovery
code does, reads chunked bodies, and sends `POST /shutdown` byte for byte as
Workshop does, and sends JSON `POST`s such as chats (`http`); an event-stream
reader (for `GET` or a JSON `POST`, `EventStream`) that splits blocks as
Workshop's decoder does (`events`); and helpers that read `gateway.json`,
wait for it to go live and take a file lock as Workshop does (`discovery`).
The Harness client suite (C-17.1, layer 2; `tests/models/harness_client.rs`
and `harness_errors.rs`) drives Runvil's real chat client,
`harness-gateway-client` pinned to Workshop's commit `1664eaf`, against the
built Gateway with the fake llama-server behind it: streamed rounds with
thinking and tool calls, errors before and during a stream and how the
client classifies them, a long wait covered by keep-alives, a model still
loading, and the model list through `fetch_model_catalog` and
`GatewayBroker`. The client's own tests (layer 1) run with `cargo xtask
harness-tests`.
The fake outside services are in `gateway-fakes`; the Gateway's own unit
tests are in `gateway`.
