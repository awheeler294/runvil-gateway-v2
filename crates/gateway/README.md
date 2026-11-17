# gateway

The Runvil Gateway executable, `runvil-gateway`. It will hold everything the
MVP Gateway does (startup, settings, discovery files, HTTP routes, llama.cpp,
downloads, chat relay, progress and logging); sprint 1 starts building it. For
now it works out every folder and file it would use from its environment
(`startup::places`, the MVP layout of PLAN.md) and prints them. In test builds
(any build with debug assertions, never `cargo build --release`) it first runs
the test safeguard (`startup::safeguard`, R-41): unless every one of those
places is inside the computer's temporary folder, and it can work out the
real home folder, it stops with a `test safeguard` message. Outside-only
compatibility tests live in `gateway-conformance` and the fake outside
services in `gateway-fakes`, not here.
