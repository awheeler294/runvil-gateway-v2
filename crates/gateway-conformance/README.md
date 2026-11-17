# gateway-conformance

Outside-only tests of the Gateway. It starts the built `runvil-gateway`
executable as a separate process in a temporary home and checks it only
through its routes, files and command line, never through the `gateway`
crate's code (it must not depend on that crate; `cargo test -p xtask` checks
this). The library part is the harness: a temporary folder per test (named
from the test, the process id and a counter, removed and checked gone
afterwards), an environment with every folder variable pointed into it and
the variables of REQUIREMENTS R-42 cleared, a refusal to start a Gateway
unless every folder it would use is inside that folder, and stopping only the
processes it started, by handle. It also has a raw HTTP client that frames
answers by `Content-Length` as Workshop's discovery code does (`http`), and
helpers that read `gateway.json`, wait for it to go live and take a file lock
as Workshop does (`discovery`). The fake outside services are in
`gateway-fakes`; the Gateway's own unit tests are in `gateway`.
