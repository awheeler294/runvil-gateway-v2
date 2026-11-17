# Rules for gateway

- Every folder or file the Gateway uses is worked out in `startup::places`
  and listed by `Places::all`, so the test safeguard checks it before
  anything is touched (R-41.3). A new place goes there first.
- The safeguard (`startup::safeguard`) runs before anything else in
  `main`. It is compiled in exactly when debug assertions are on; never turn
  debug assertions off for the dev or test profile, or on for the release
  profile.
- Never let a test build skip the safeguard, and never add a way to switch
  it off.
