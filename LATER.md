# Later

Things left for later stages (CLAUDE.md: anything extra goes here, not into
the code).

- **The test safeguard on Linux and macOS** (fix before stage 6, other
  platforms). There, the safeguard's real-home lookup reads `$HOME`, which
  tests replace, so it cannot tell the real `~/.runvil` apart. And it works
  out `..` from the text alone, which is right on Windows but wrong where
  `link/..` climbs out of a linked folder.
- **More of the fake outside services** (`gateway-fakes`, add with the stage
  that needs each; R-46 lists the full set). The MVP's fakes leave out:
  - fake llama-server: `/v1/completions`, `/v1/embeddings`, `/rerank`,
    `/tokenize`, `/detokenize`, `/metrics` and `/slots` (speed readings,
    S-21.25, and saving conversations, S-10.18); refusing an unknown option
    at start (S-11.17); vision (`--mmproj`, `modalities`); several models at
    once in one state folder (start numbers are counted from one shared
    record);
  - fake Hugging Face: the token-refused path (`Invalid credentials in
    Authorization header`, S-17.6); Xet (`X-Xet-Hash`, S-18.9 to S-18.11);
    search and model pages (S-17.13, S-17.14); fake ModelScope (S-17.3,
    S-18.8);
  - fake GitHub: `releases/latest` and release notes (S-13.28); `.tar.gz`
    builds (S-13.12); a ready-made rate-limit rule (tests write one with
    `Rule` today, S-13.9);
  - fake online providers and a fake search provider (R-46, stage 3).
