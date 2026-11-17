# gateway

The Runvil Gateway executable, `runvil-gateway`. It will hold everything the
MVP Gateway does (startup, settings, discovery files, HTTP routes, llama.cpp,
downloads, chat relay, progress and logging); sprint 1 starts building it, and
for now it does nothing. Outside-only compatibility tests live in
`gateway-conformance` and the fake outside services in `gateway-fakes`, not
here.
