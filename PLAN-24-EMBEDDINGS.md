# Plan: feature 21, "Embeddings and rerank" (sprint 24, milestones 24.9 to 24.13)

Written 2026-12-03 by a build helper, from the spec (S-15.31 to S-15.45, S-10.13,
S-16.4, S-16.5, C-15.1, C-15.2, C-11.3) and this repo's code. Needs 11 (done in
24.2 to 24.8) and 12 (done).

Facts found: `--embeddings` and `--reranking` are not yet added to the model
server's command line; the request-slot wait (S-8.12) is not built, so
embeddings count as in progress but do not queue; local chat routes do not check
kind (decisions 430 and 439 keep that with feature 15).

## Milestones

- **24.9, embeddings for configured models.** S-15.31, S-15.32 (without the
  default helper), S-15.33, S-15.35, S-15.38, S-16.4/16.5 (embeddings), C-15.1,
  C-11.3 (embeddings only). `POST /v1/embeddings`: input checks, model choice,
  `--embeddings`, `dimensions` check, `kind_mismatch` for local and online
  models. Files: `chat/embeddings.rs`, `chat/embeddings/routes.rs`, `llama/`
  command code, `chat/online/checks.rs`. Outside tests: embeddings file plus
  routes, access, docs.
- **24.10, default helper.** S-15.34 (truncate retry), S-15.36, S-15.37,
  S-10.13, S-10.11, S-9.21, `GET /admin/embedding-model`, `/resolve`,
  `POST /admin/embedding-model/unload` (S-15.40 to S-15.42), idle unload.
- **24.11, choosing the model.** S-15.39, S-2.7's `force`, S-2.9's helper
  removal, settings checks.
- **24.12, rerank.** S-15.43, S-15.44, S-16.5 (rerank), C-15.2, C-11.3.
- **24.13, real-model check (runs alone, only when the conductor says).**
  bge-small-en-v1.5 F16 (about 70 MB) plus a small reranker, temp folder, at most 3 GB.

## Page parts needing a sketch first (build nothing on the page)

- The embedding model and device controls (Settings > Local).
- An "Unload embedding helper" button.

## Questions for the owner

None now (local chat kind checks stay with feature 15).

## Done: embeddings for configured models (milestone 24.9)

The Gateway now answers `POST /v1/embeddings` (key or cookie; a read key may call it, E-1.18): the input is checked first (S-15.31), the model chosen as S-15.32 says without the default helper, an embedding model starts with `--embeddings` before `extra_args` (S-15.33), `truncate` and `dimensions` stay out of the request and `dimensions` must match the first vector's width (S-15.35), and a local or online model of another kind is a 400 `kind_mismatch` (C-11.3, S-16.5). Online `openai` connections pass it on.

Files: `chat/embeddings.rs`, `chat/embeddings/{input,routes}.rs`, `chat/online/checks.rs`, `llama/options.rs` (`Inputs::embedding`), `llama/load.rs`, `llama/models/found.rs` (`listed_kind`), the fakes (embeddings replies), `not-yet-built.txt`, `docs/` and the page's generated types.

Left: S-15.34 (truncate retry), S-15.36/37 (default helper), the request slot (S-8.12), admin routes, S-15.39, rerank.

### 24.9 review fixes

- Outside tests: the online embeddings test asserts the provider's own key in its own header, no Gateway key in any header or the body, and the upstream model name; a `read` key may call `/v1/embeddings` (in the scopes test, beside its admin refusals); a not-loaded model whose entry says `kind = "classifier"` is a `kind_mismatch` outside and inside, nothing loaded or sent.
- `e1_18_scope` lists the model-request routes by name (`MODEL_REQUESTS`), not every `POST /v1/*`.
- The width check stays on a 200 only: S-15.35 says "the answer is 200" (a test shows a 201 passes unchecked). A body that breaks or stalls while it is read is cut off with nothing added, as a plain reply is (S-8.6), not turned into a 502 (test `s8_6_...`).
- Tidy: `chat_kind` wrapper gone, the unused `/embeddings` alias gone from the fake llama-server, the fakes share `embedding_items`, the fake provider's header comment fixed.
