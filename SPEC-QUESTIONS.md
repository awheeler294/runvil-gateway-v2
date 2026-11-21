# Questions for the spec side

The owner takes these to the people who write the spec (`../gateway-spec`).
The code follows the owner's answer, noted on each, until the spec says
otherwise. Newest last. Started 2026-11-21.

| # | Question | Spec IDs | What the code does now | Where it came from |
|---|---|---|---|---|
| 1 | Write down the order in which a Hugging Face refusal is read (gated repo: 403, as Hugging Face's own client does, not 404). | S-17.17 | 403 `model_access_denied` for a gated repo (owner: keep, 2026-11-21) | OVERNIGHT-DECISIONS.md 34 |
| 2 | A removal `version` with spaces around it: trimmed and accepted, or refused? The spec says both. | S-19.28 | Refused, 400 (owner: keep, 2026-11-21) | OVERNIGHT-DECISIONS.md 58 |
| 3 | Hugging Face server errors (5xx): 502, or the server's own status? | S-17.13 | 502, as written (owner: keep, 2026-11-21) | PLAN.md question 8 |
| 4 | The stall limit's wording: "once any body bytes have arrived" would cut a long prompt's reading after 2 minutes. | S-8.5, S-8.6 | The stall limit starts only at the first word; reading a prompt counts under the 20-minute limit (owner, 2026-11-21) | OVERNIGHT-DECISIONS.md 64 b |
| 5 | Is a model server's comment line its "first word"? | S-8.5 | No (owner, 2026-11-21) | OVERNIGHT-DECISIONS.md 64 a |
| 6 | Links in a model card to the Gateway's own pages: kept (S-3.14's first rule) or not (its "no request carrying the page's sign-in")? | S-3.14 | Shown as plain text, with loopback addresses too (owner, 2026-11-21) | OVERNIGHT-DECISIONS.md 69 b |
| 7 | Several tool calls in one reply for local models: should the Gateway ask llama.cpp for them? | S-7.21 | Not asked (owner: leave the Gateway as it is, 2026-11-21) | ISSUES-SURVEY.md, runvil-harness#12 |
| 8 | How to recognise the old Gateway's `cuda-blackwell` llama.cpp build, which S-13.21 says is "never used". | S-13.20, S-13.21 | A record whose backend is not cpu, cuda, rocm, vulkan or metal counts as "not our install": nothing is installed over it automatically, local loads fail until the owner presses Install (owner, 2026-11-21) | Feature 4 |
