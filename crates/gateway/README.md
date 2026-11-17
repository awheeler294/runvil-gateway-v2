# gateway

The Runvil Gateway executable, `runvil-gateway`. It will hold everything the
MVP Gateway does; so far (sprint 1, milestone 1.1) it starts up in the
contract's order, takes `gateway.instance.lock`, keeps `gateway.log` (rotated
by the lock holder only, keys hidden from every line), writes the first-run
`settings.toml` in `<home>/.runvil/gateway-v2` with a random key, listens on
`127.0.0.1:0`, publishes `gateway.json`, and answers `/health` and an empty
`/v1/models` with the `Host` check, the key check, the error envelope and
404/405 for anything else. Its modules are `startup` (places, safeguard,
command line, start order), `settings`, `discovery` (`gateway.json`, the
instance lock), `http` (routes, checks, errors) and `log`. In test builds (any
build with debug assertions, never `cargo build --release`) it first runs the
test safeguard (`startup::safeguard`, R-41): unless every place it would use
is inside the computer's temporary folder, and it can work out the real home
folder, it stops with a `test safeguard` message. Outside-only compatibility
tests live in `gateway-conformance` and the fake outside services in
`gateway-fakes`, not here.
