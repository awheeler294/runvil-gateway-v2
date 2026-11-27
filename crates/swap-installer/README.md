# swap-installer

The Windows swap installer (PLAN-SWAP-INSTALLER.md; the owner's OK,
OVERNIGHT-DECISIONS.md 512): one file, `Swap-In-New-Gateway.exe`, that puts
the new Gateway in place of Workshop's own `runvil-gateway.exe` in an
existing Runvil install and keeps Workshop's as
`runvil-gateway.exe.original`. It ships separately from the Gateway and never
depends on the `gateway` crate.

- The new Gateway travels at the end of the program's own file with its
  length and SHA-256 (`payload`); the file checks itself before changing
  anything. A new Gateway is told from Workshop's own by a fixed mark in its
  file (`payload::MARK`, also in `crates/gateway/src/main.rs`).
- It finds Runvil, a folder holding `runvil-workshop.exe`, in a folder given
  on the command line (dragged onto the file; one that is not Runvil stops
  it), the folder Workshop's installer recorded in the registry (read
  only), or `%LOCALAPPDATA%\Runvil` (`find`).
- It never stops a program: a Gateway or Workshop running from that folder
  is found by opening its file for exclusive use (`running`).
- It writes the new Gateway beside the old one (reusing a matching one left
  by an earlier run), checks the copy, reads the folder again and checks for
  running programs once more, then renames with moves that never replace a
  file; a failed rename undoes the earlier ones (`swap`). It never deletes
  or overwrites a backup: an older one is kept under a dated name. Run again
  after a crash, it finishes the swap.

16.30 built the swap behind a command line (`swap-installer [--yes]
[FOLDER]`); 16.31 adds switching back, the message boxes and the `.runvil`
backup copy; 16.32 has `cargo xtask swap-installer` make the one file.
