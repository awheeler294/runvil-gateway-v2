# Later

Things left for later stages (CLAUDE.md: anything extra goes here, not into
the code).

- **The test safeguard on Linux and macOS** (fix before stage 6, other
  platforms). There, the safeguard's real-home lookup reads `$HOME`, which
  tests replace, so it cannot tell the real `~/.runvil` apart. And it works
  out `..` from the text alone, which is right on Windows but wrong where
  `link/..` climbs out of a linked folder.
