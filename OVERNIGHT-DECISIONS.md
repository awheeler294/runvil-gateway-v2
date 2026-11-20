# Decisions made overnight (2026-11-19 to 11-20)

The owner asked: when a decision is within the spec and easy to change
later, take the recommendation, write it here, and keep going. Each entry
says what was decided, why, and how to undo it.

## Chrome (step 0)

1. **The alarm may go off even when Chrome made no failed sign-in.** The
   Security log can't be read without an administrator, so the alarm
   watches Chrome's profile file and trips on any doubt. A false alarm
   only stops the browser tests; your look at the Security log decides.
   *Undo:* none needed.

## Page work in sprints 5 to 7 (from WHAT-TO-STEAL-CHECK.md, item 6)

You asked for new page work to follow the front-end lessons from the
start. Existing code is not moved. For the new work only:

2. **Shared state lives in `web/src/services/`** (for example the model
   list and the downloads), one store per subject. Imports go one way:
   `core` (base) ← `services` ← `screens` and `parts` (ui). `cargo xtask
   web-check` enforces the direction. *Undo:* move the folder into `core`.
3. **Listeners clean up after themselves.** Timers and watchers return a
   "stop" that the screen calls when it closes. *Undo:* none needed.
4. **Each part's styling sits next to its code.** *Undo:* merge the files.
5. **Tests sit next to the code** (`name.test.ts` beside `name.ts`) for the
   page's logic (filters, fit badge, progress), run by Node's own test
   runner with no browser. The check allows a test to import the file
   beside it. This matters now because the browser tests are off: without
   it, the new screens' logic would have no test at all tonight.
   *Undo:* move the tests into `web/tests`.

## Server (sprints 5 to 7)

6. **The approved code layout is followed as written** (PLAN-MVP2.md,
   "Code layout"): load and unload join the existing `llama` and `http`
   parts; the download manager is the new `downloads` part, reusing the
   existing first-run `download` code rather than copying it.
7. **From WHAT-TO-STEAL-CHECK.md, built along the way because the spec
   already asks for them:** settings and download records saved through a
   temporary file then a rename (6.2); a 30-second limit on calls to
   Hugging Face (6.1); bad model files never crash the Gateway (5.1).
   "JSON-only bodies" and time limits on the chat relay are left for you
   (they touch the spec); generated TypeScript types go on the later list.

## The list (milestone 5.1)

8. **A model's details leave out `recommended_sampling`.** The spec
   (S-9.17) asks for it, but it needs the tables of recommended settings
   per model family (S-6.3 to S-6.5), which are not in MVP 2, and the page
   does not use it. *Undo:* add it when those tables are built.
9. **A Hugging Face repo that is not on the computer gets "not found".**
   Asking `GET /admin/model-info` about a repo you have not downloaded
   (S-9.18) is planned in the spec but not in MVP 2; until it is built,
   such a name is answered like any unknown name (404 `model_not_found`).
   The page only asks about models on its list. *Undo:* build S-9.18.
10. **A downloaded model's details say it loads with 32,768 tokens**, or
    its own maximum when smaller (your answer to question 1). The other
    load settings (graphics layers, parallel, extra options, cards) are
    shown as not set, because the MVP passes none. *Undo:* none needed.
11. **A settings model named by a file path** shows `GGUF` as its quant
    (reading quant labels from file names, S-9.14, is not built), "path"
    as its location (or "gateway" when the file is in the models folder),
    and cannot be removed from disk (S-19.43 is later). A model given by
    a web link is listed as not downloaded. *Undo:* none needed; these
    follow the spec once S-9.14 and S-19.43 are built.
12. **Hiding paths from programs holding the key** (S-3.10) and the
    location codes (S-3.11) are in the new `library` part
    (`library/hide.rs`), the only part that needs them now. When 5.2's
    status and load-progress routes need them too, they will use them
    from there. *Undo:* move the file to a shared place.
13. **Bad model files and slow disks are read with limits**: at most 64
    MiB of a file's header; both routes wait at most 10 seconds in all for
    the disk (a stuck read is never started twice), then answer with what
    is known (the last list read, or the settings' models; details without
    the header's values). Disk work that fails answers 500
    `blocking_task_failed`, never an empty list (the error the spec gives
    `/v1/models`, S-9.1). A cut-off, random or hostile file
    reads as "unknown", never a crash (WHAT-TO-STEAL-CHECK.md, item 7).
    *Undo:* change the two numbers in `library/gguf.rs` and `library.rs`.
