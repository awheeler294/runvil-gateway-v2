# Rules for contributors

The binding rules for every session. The clean-room and source-access rules are
in [clean-room.md](clean-room.md); the process, spec, test, build, page, git,
and machine-safety rules are in [process.md](process.md). The plan is
[PLAN.md](PLAN.md).

## Definitions

Seven terms have exactly one meaning each, everywhere in this repository: code comments, docs, rulebooks, and plans. Write them capitalized.

- **Engine**: the `runvil-*` crates. The Engine parses a prompt and steps a run. Whenever a run needs a model reply, a Pack's render of the tools a section offers it, a Pack tool's result, a timer, or a file operation, the Engine emits an effect and waits for its caller to answer it. In production the caller is the Harness.
- **Harness**: the `runvil` crate, which is the one crate a Host depends on, and the `harness-*` crates. The Harness steps the Engine, performs every effect, returns each answer, and records every run through the recorder the Host supplies. Production code runs prompts only through the Harness.
- **Host**: an application that runs prompts through the Harness, such as Workshop or Papergate. The Host makes every policy decision. It may also use the Engine's parser and types to read prompts and show events.
- **Pack**: code which installs an optional native prelude, an optional Lua prelude, and zero or more tools.
- **Plugin**: an entry point which installs zero or more Packs.
- **Static Set**: the tools a section entry renders into the model's tool list at its first loop round, the first round a `models.loop` call sends. It is frozen after that.
- **Dynamic Set**: the tools the model finds and calls through the Engine's two discovery tools.

### Using the terms

- "Host", in any capitalization, means only the Host. Other senses use another word: "machine", "real files", "Engine globals", "Engine call", or a verb such as run, serve, embed, or hold.
- "Engine", "Harness", and "Plugin" mean only the defined terms. Anything else gets a qualified lowercase name, such as the Gateway's speech engine. This repository's own checks are "structural checks", "test support", or "fixtures".
- Engine crates call the code that steps a run "the caller" and never mention the Host. They name the Harness only to say that a responsibility belongs to it, never how the Harness performs it.
- Names defined elsewhere keep their own meaning (the HTTP `Host` header, Cargo's `harness = false`), crate names are written as they are, and quotations of people stay verbatim.
- These rules apply in every `AGENTS.md`, every `## Invariants` crate doc, and every `.cursor/rules` file.

## Principles

- Design for human review. A reviewer reads one crate at a time: its code, its surface (every item another crate can name, methods, fields, and variants included), and the items it names from other crates. Keep all three small, and prefer more, smaller crates to fewer, larger ones.
- Do more with less. Before building, check whether existing facilities subsume the work: reuse one; else make the smallest improvement that enables the feature, preferring one that serves a problem class beyond this case when it costs no more; else add a new facility, which needs a material benefit beyond tidiness. Prefer simple primitives that generalize over mechanisms specified as a list of requirements.
- Error and status messages assume a model reads them: concise, factual, and self-contained, naming what is missing or unmet with required versus actual.
- There are no users and no recorded runs, logs, or stored data to preserve, so backward compatibility does not matter: change formats, schemas, and APIs freely, and never bump a format, schema, or crate version number.

## Design decisions

The design pages describe the design as it stands today, with the reason for each part where one is known. Runvil is an exploration, so a page is the current answer, and it changes when the code does.

- Read the page for a part as background before changing how that part behaves.
- The code is the fact. When a page differs from the code, correct the page in the same change.
- An entry states the rule as its reader sees it, then the reason, in plain words. A quote stays word for word, or it goes with the sentence that holds it.
- An entry is free of file paths, internal names, counts of things in the code, test names, dates, and history.
- Settle a small open point yourself and state the choice in the entry. Questions stay out of the pages.

## Engineering

- Prefer types and compiler checks, then behavior tests and deterministic fault injection. Gate on yes/no properties, never on a score threshold that ordinary work edits.
- Behavior changes ship with tests in the same change. Preserve product and behavior tests during refactors.
- A Cargo feature gates a real constraint such as a toolchain requirement or heavy native build, not product shape. Feature-disabled builds must not leak optional types into core paths.
- Runtime and serve paths never compile native dependencies or invoke build tools.
- Unsafe code stays in its explicitly owned boundary.
- Comments explain a non-obvious constraint, ordering requirement, or workaround. A platform or external-bug workaround cites its upstream issue URL.
- JSON that reaches a recorder or a replay comparison round-trips exactly: object keys sorted, numbers finite, parsed with `float_roundtrip`. A value derived and then logged is rounded to its meaningful precision at the source.
- No `unwrap`, `expect`, `panic!`, `todo!` or `exit` outside tests and `main`. Silence a lint only with `#[expect(..., reason = "...")]`, never `allow`.

## Verification

- Tests: `cargo nextest run --locked --workspace --all-features`.
- Lint: `CARGO_BUILD_WARNINGS=deny cargo clippy --workspace --all-targets --all-features`.
- Format: `cargo fmt --all --check`.
- Docs: `RUSTDOCFLAGS="-D warnings" cargo doc --workspace --no-deps --all-features`.
- Licenses: `cargo deny check`.
- Structural checks: `cargo test -p xtask`.
- The page's checks and the browser-test rules are in [process.md](process.md).

## Structural Rules

- If Cargo rejects a dependency cycle, the design is wrong, not the graph.
- Pseudo-random test input comes only from a fixed seed that the failure prints. Temporary directory names come from the test's name, the process id, and a counter.
- A file holds one concept and has no length limit. Split a file only when it holds a second unrelated concept.
- Production code uses the standard module layout: `foo.rs`, with `foo/bar.rs` for its children. No `#[path]`, and no inline `mod` blocks. A module never has exactly one child file (tests aside): merge it, or make it a peer module `foo_bar.rs` declared beside `foo.rs`.
- Test code goes at the bottom of the file under test in a `#[cfg(test)] mod tests { }` block when practical (if in doubt, beside), and otherwise in `foo-tests.rs` beside it, wired with `#[path = "foo-tests.rs"] mod tests;`. A big test file may split by topic into siblings named after it, `<stem>-<topic>.rs` (so `foo-tests-topic.rs`). These and cfg-selected platform files are the only files wired with `#[path]`, so a hyphen in a file name means test code. Top-level `tests/` and `benches/` trees follow Cargo's conventions.
- Crates outside the Engine and Harness keep their older layout until their own pass.
