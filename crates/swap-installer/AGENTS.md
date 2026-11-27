# Rules for swap-installer

- Never depend on the `gateway` crate, not even as a dev or build dependency.
- Never stop, end or start a program, and never look for programs by name.
- Never write the registry; read only the unnamed value of
  `HKCU\Software\Runvil\Runvil`, and only in release builds. Test builds
  use the stand-in variable `RUNVIL_SWAP_TEST_REGISTRY`.
- Never delete or overwrite a backup; only a file carrying the new
  Gateway's mark may ever be replaced or removed. Never change the
  `.runvil` folder (its copy only reads it).
- No test ever opens a window: message boxes are shown only by release
  builds (`window/show.rs`, the crate's only `unsafe` code); keep any new
  `unsafe` out.
- The test safeguard (`safeguard`) runs first in `run` in every test build;
  never add a way to skip it. Every folder the program could use is one of
  `Environment::places`, so the safeguard checks it.
- Tests use only their own temporary folder (`support::Stage`), installers
  carrying stand-in files, and stand-in programs they stop by handle. Never
  run the program on a real install, never run the release build, never run
  the `.cmd` files. Name tests plainly: the spec does not describe the
  installer, so never with an S-, C- or E- ID.
