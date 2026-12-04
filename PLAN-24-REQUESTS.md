# Plan: feature 15, "Request clean-up" (sprint 24, milestones 24.14 to 24.18)

Written 2026-12-03 by a build helper, from the spec (S-5.1 to S-5.32, C-11.2,
C-11.3), decisions 430 and 439, and this repo's code. Needs 14 (done).

Facts found: online chats already read `n` (S-5.2) and run S-5.8, S-5.10 and
the kind check (`chat/online/checks.rs`); `/v1/messages` and `/v1/responses`
already have S-5.4, S-5.5, S-5.7; local chats get none of S-5.3 to S-5.12 yet
and the body (`chat/body.rs`) passes `messages`, `tools`, `response_format`
as sent.

## Milestones

- **24.14, checks before the model sees a chat.** S-5.1 (order), S-5.3, S-5.6
  (use), S-5.8 and S-5.10 (local), S-5.9, S-5.11, S-5.12, kind_mismatch on
  local chat routes (C-11.3, S-16.5; decisions 430, 439), C-11.2 rows.
- **24.15, the body.** S-5.13 to S-5.15, S-5.17 to S-5.20, S-5.21, S-5.22.
- **24.16, control words.** S-5.23 to S-5.26.
- **24.17, several answers.** S-5.27 to S-5.30 (cancel part waits for 18).
- **24.18, other routes.** S-5.31, S-5.32 (`/v1/messages`, `/v1/responses`,
  the chat count); S-5.16 check.

## Page parts needing a sketch first (build nothing on the page)

None.

## Questions for the owner

None.

## Done: the checks before the model sees a chat (milestone 24.14)

The Gateway now checks a chat to a local model in S-5.1's order, for every caller (keyless too), before anything is loaded, switched or sent: `n` and the model first (as before), then the model's kind (a local model that is not a chat model is a 400 `kind_mismatch`, the same words as online chats, on `/v1/chat/completions`, `/v1/completions`, `/v1/responses`, `/v1/messages` and `/v1/messages/count_tokens`; C-11.3, S-16.5), S-5.3 (messages, roles, `stream`, a non-system message, a forced function's name, each with its `param`), S-5.8 (unknown content parts), S-5.9 (reply length and seed), S-5.10 (`logprobs`, `top_logprobs`), S-5.11 (several answers refused with tools, a JSON reply or a stream) and S-5.12 (tools on a template that cannot use them: a running model's reported template; else the load settings' template, else the model file's header; unknown refuses nothing). Nothing else about the body changes yet.

Files: `chat/checks.rs`, `chat/checks/template.rs` (+ `-tests`), `chat/checks-tests.rs`, `chat.rs`, `chat/{completions,responses,messages}.rs` (kind check), `chat/online.rs` and `online/checks.rs` (`unsupported` shared), `llama/template.rs` (`takes_tools`, `Template.takes_tools`), `not-yet-built.txt`, outside `tests/serving/chat_checks.rs`.

Left: S-5.1's step 6 (thinking and media checks); S-5.12 for a template file path starting with `~` (counts as unknown); milestones 24.15 to 24.18.

Proposed decisions: (1) the kind check runs right after the model is chosen, before S-5.3. (2) "mentions `tools`" in S-5.12 is a text match inside template code (so `tool_calls` and `tools` both match). (3) For a model that is not running, `extra_args`' last `--chat-template` or `--chat-template-file` wins over the entry's `chat_template`, which wins over its `chat_template_file`, as at a load.
