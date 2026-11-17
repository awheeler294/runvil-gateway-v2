# Rules for gateway-conformance

- Never depend on the `gateway` crate, not even as a dev or build dependency.
- Start a Gateway only through `GatewayCommand`, with a `TestHome` per test,
  and call `TestHome::remove` at the end of the test.
- Use `GatewayCommand::skip_place_check_for_safeguard_test` only in the
  safeguard's own tests.
- Never set environment variables on the test process itself; give them to
  the Gateway with `GatewayCommand::env`.
- Name a test with an S-, C- or E- ID only when that ID really covers it.
