# Questions for the spec side

The owner takes these to the people who write the spec (`../gateway-spec`).
The code follows the owner's answer, noted on each, until the spec says
otherwise. Newest last. Started 2026-11-21. The last column says what the
spec update of 2026-11-21 (D-100 to D-125) settled.

| # | Question | Spec IDs | What the code does now | Where it came from | Status (spec 4a7197d) |
|---|---|---|---|---|---|
| 1 | Write down the order in which a Hugging Face refusal is read (gated repo: 403, as Hugging Face's own client does, not 404). | S-17.17 | 403 `model_access_denied` for a gated repo (owner: keep, 2026-11-21) | OVERNIGHT-DECISIONS.md 34 | Open |
| 2 | A removal `version` with spaces around it: trimmed and accepted, or refused? The spec says both. | S-19.28 | Refused, 400 (owner: keep, 2026-11-21) | OVERNIGHT-DECISIONS.md 58 | Open |
| 3 | Hugging Face server errors (5xx): 502, or the server's own status? | S-17.13 | 502, as written (owner: keep, 2026-11-21) | PLAN.md question 8 | Answered (D-111): 502. The code agrees. |
| 4 | The stall limit's wording: "once any body bytes have arrived" would cut a long prompt's reading after 2 minutes. | S-8.5, S-8.6 | The stall limit starts only at the first word; reading a prompt counts under the 20-minute limit (owner, 2026-11-21) | OVERNIGHT-DECISIONS.md 64 b | Partly: D-108 and R-7 match the code; S-8.6's own wording is unchanged. |
| 5 | Is a model server's comment line its "first word"? | S-8.5 | No (owner, 2026-11-21) | OVERNIGHT-DECISIONS.md 64 a | Open |
| 6 | Links in a model card to the Gateway's own pages: kept (S-3.14's first rule) or not (its "no request carrying the page's sign-in")? | S-3.14 | Shown as plain text, with loopback addresses too (owner, 2026-11-21) | OVERNIGHT-DECISIONS.md 69 b | Answered (D-113): own-page links stay plain text, but plain `#section` links inside a card are links again. To change in sprint 9. |
| 7 | Several tool calls in one reply for local models: should the Gateway ask llama.cpp for them? | S-7.21 | Not asked (owner: leave the Gateway as it is, 2026-11-21) | ISSUES-SURVEY.md, runvil-harness#12 | Answered (D-116): ask the model server for several tool calls unless the app says otherwise (S-5.13, S-7.21, S-7.22). To change in sprint 9. |
| 8 | How to recognise the old Gateway's `cuda-blackwell` llama.cpp build, which S-13.21 says is "never used". | S-13.20, S-13.21 | A record whose backend is not cpu, cuda, rocm, vulkan or metal counts as "not our install": nothing is installed over it automatically, local loads fail until the owner presses Install (owner, 2026-11-21) | Feature 4 | Answered (D-115): only the five standard build types count. The code agrees. |
| 9 | R-92 puts every COMPATIBILITY item in stage 3 and lets the roadmap order work only within a stage; the owner wants the roadmap (ROADMAP-ORDER.md) to decide the order, and Windows only for now (Linux and macOS late). | R-92 | The work follows ROADMAP-ORDER.md (owner, 2026-11-21) | SPEC-UPDATE-2026-11-21.md, section 3 | Open: the owner asks the spec side to relax R-92 |
| 10 | C-16.3 is removed from the spec's plan (D-101) but still an ID; not-yet-built.txt must be empty before release, yet it can never be built. Drop the ID, or mark it removed so the check skips it? | C-16.3, R-36 | Listed in not-yet-built.txt | SPEC-UPDATE-2026-11-21.md, section 4 | Open |
| 11 | Proposal: let the tray's error line say why serving stopped (for example "Error - serving stopped: port 52011 in use", or a second greyed line with the reason). Once serving stops the Settings page cannot open, so today only the log says why. | C-3.9 | Exactly "Error - serving stopped", as the contract says (owner, 2026-11-21) | Feature 6, the tray sketch | Open: a proposal from the owner |
