// The llama.cpp section's controller (controller.ts, S-20.31) on fake
// routes and a fake timer: what it shows for the Gateway's own install, for
// none, and for one named in the settings; the questions (a large download,
// a model answering, a folder holding other files) and the bodies sent after
// them; the job followed every second until it ends, then what the page
// says; a switch's refusal shown as its message; and, when closed, no
// timer left. Node's own test runner.

import assert from "node:assert/strict";
import { test } from "node:test";

import { type LlamaDeps, type LlamaView, type Posted, openLlama } from "./controller.ts";

const IDLE_JOB = {
  state: "idle",
  operation: null,
  requested_backend: null,
  message: null,
  from_tag: null,
  to_tag: null,
  reload_required: null,
  error: null,
  progress: null,
  phase: null,
  started_at: null,
  finished_at: null,
};

function job(more: Record<string, unknown>): Record<string, unknown> {
  return { ...IDLE_JOB, ...more };
}

const RUNNING = job({ state: "running", operation: "update", message: "downloading llama.cpp b12620 (vulkan)", progress: 0.5 });

function update(more: Record<string, unknown> = {}): Record<string, unknown> {
  return {
    supported: true,
    reason: null,
    source: "own",
    release_repo: "ggml-org/llama.cpp",
    installed_tag: "b12503",
    installed_at: "2026-11-10T08:00:00Z",
    backend: "vulkan",
    latest_tag: "b12620",
    update_available: true,
    stale: true,
    age_days: 12,
    update_size_bytes: 41_000_000,
    error: null,
    job: IDLE_JOB,
    ...more,
  };
}

const option = (backend: string, size: number | null, available = true) => ({
  backend,
  available,
  unavailable_reason: available ? null : "No build for this computer",
  release_tag: "b12620",
  asset: available ? `llama-b12620-bin-win-${backend === "cuda" ? "cuda-12.4" : backend}-x64.zip` : null,
  download_size_bytes: size,
});

function builds(more: Record<string, unknown> = {}): Record<string, unknown> {
  return {
    supported: true,
    reason: null,
    source: "own",
    backend: "vulkan",
    automatic: "vulkan",
    installed_tag: "b12503",
    backend_choice: "auto",
    backend_choice_applied: true,
    options: [option("cpu", 38_000_000), option("cuda", 1_310_000_000), option("rocm", null, false), option("vulkan", 41_000_000)],
    error: null,
    job: IDLE_JOB,
    ...more,
  };
}

function setup(answers: { update: unknown; backend: unknown; notes?: unknown }) {
  const got: string[] = [];
  const posts: [string, unknown][] = [];
  const replies: Posted[] = [];
  const refusals: string[] = [];
  const told: string[] = [];
  const timers: { ms: number; task: () => Promise<void>; stopped: boolean }[] = [];
  // While `holding`, each `GET /admin/llama/update` waits for the test to answer it.
  const control = { holding: false, held: [] as ((value: unknown) => void)[] };
  const deps: LlamaDeps = {
    get(route) {
      got.push(route);
      if (route === "update" && control.holding) {
        return new Promise((done) => control.held.push(done));
      }
      return Promise.resolve(answers[route === "update" ? "update" : route === "backend" ? "backend" : "notes"]);
    },
    post(route, body) {
      posts.push([route, JSON.parse(body)]);
      return Promise.resolve(replies.shift() ?? null);
    },
    every(ms, task) {
      const timer = { ms, task, stopped: false };
      timers.push(timer);
      void task();
      return () => {
        timer.stopped = true;
      };
    },
    notify: (kind, message) => (kind === "error" ? refusals : told).push(message),
  };
  const views: LlamaView[] = [];
  const llama = openLlama(deps, (view) => views.push(view));
  const running = () => timers.filter((timer) => !timer.stopped);
  return { answers, got, posts, replies, refusals, told, control, timers, running, llama, last: () => views.at(-1) };
}

async function settle(): Promise<void> {
  for (let i = 0; i < 10; i += 1) {
    await Promise.resolve();
  }
}

test("s20_31_the_gateways_own_install_shows_its_release_build_age_update_and_builds", async () => {
  const s = setup({ update: update(), backend: builds() });
  assert.equal(s.last()?.known, false);
  await settle();
  const view = s.last();
  assert.deepEqual(view?.installed, {
    tag: "b12503",
    build: "Vulkan (any graphics card)",
    age: "installed 12 days ago",
    update: "Update available: b12620 (41 MB)",
    upToDate: false,
    updateButton: "Update to b12620",
    notesButton: "What’s new",
    problem: null,
  });
  assert.equal(view?.install, null);
  assert.deepEqual(view?.builds?.automatic, "Vulkan (any graphics card)");
  assert.equal(view?.builds?.newest, "b12620");
  assert.deepEqual(
    view?.builds?.rows.map((row) => [row.backend, row.label, row.installed, row.size, row.canSwitch]),
    [
      ["cpu", "Processor only", false, "38 MB", true],
      ["cuda", "NVIDIA (CUDA 12.4)", false, "1.31 GB", true],
      ["rocm", "AMD (ROCm)", false, "No build for this computer", false],
      ["vulkan", "Vulkan (any graphics card)", true, "41 MB", false],
    ],
  );
  assert.equal(s.running().length, 0, "no timer while no job runs");

  // "What's new" asks the notes once, and hides them again.
  s.answers.notes = {
    matched: true,
    changes: [
      { summary: "a fix", links: [{ label: "b12620", url: "https://github.com/ggml-org/llama.cpp/releases/tag/b12620" }, { label: "#1", url: "https://github.com/x/pull/1" }] },
      { summary: "no links", links: [] },
    ],
    total_changes: 4,
    truncated: false,
    release_url: null,
    error: null,
  };
  s.llama.press({ does: "notes" });
  await settle();
  // As the sketch: the tag in bold, the summary, then "release page".
  assert.deepEqual(s.last()?.notes?.items, [
    { tag: "b12620", summary: "a fix", url: "https://github.com/ggml-org/llama.cpp/releases/tag/b12620" },
    { tag: null, summary: "no links", url: null },
  ]);
  assert.equal(s.last()?.notes?.more, "and 2 more changes, not shown");
  assert.equal(s.last()?.installed?.notesButton, "Hide");
  s.llama.press({ does: "notes" });
  s.llama.press({ does: "notes" });
  await settle();
  assert.deepEqual(s.got.filter((route) => route === "notes"), ["notes"]);

  const up = setup({ update: update({ update_available: false, latest_tag: "b12503", update_size_bytes: null }), backend: builds() });
  await settle();
  assert.equal(up.last()?.installed?.upToDate, true);
  assert.equal(up.last()?.installed?.updateButton, null);
});

test("s20_31_s13_10_s13_25_updating_asks_about_a_large_download_and_a_busy_model_then_follows_the_job", async () => {
  const s = setup({ update: update({ update_size_bytes: 1_310_000_000 }), backend: builds() });
  await settle();
  s.llama.press({ does: "update" });
  assert.deepEqual(s.last()?.question, {
    where: "update",
    text: "This build is a large download (1.31 GB). Download it?",
    yes: "Download",
    danger: false,
  });
  assert.equal(s.posts.length, 0, "nothing is sent before the answer");
  s.llama.press({ does: "no" });
  assert.equal(s.last()?.question, null);
  assert.equal(s.posts.length, 0);

  s.llama.press({ does: "update" });
  s.replies.push({ ok: false, code: "model_busy", message: "1 request(s) are being answered; wait, or update with force" });
  s.llama.press({ does: "yes" });
  await settle();
  assert.deepEqual(s.posts, [["update", { confirm_large: true }]]);
  assert.deepEqual(s.last()?.question, {
    where: "update",
    text: "A model is answering now. Updating stops it and cuts off its reply. Update anyway?",
    yes: "Update anyway",
    danger: true,
  });
  assert.deepEqual(s.refusals, [], "the refusal becomes the question");

  s.replies.push({ ok: true, value: { started: true, job: RUNNING } });
  s.answers.update = update({ job: RUNNING });
  s.llama.press({ does: "yes" });
  await settle();
  assert.deepEqual(s.posts.at(-1), ["update", { confirm_large: true, force: true }]);
  assert.equal(s.running().length, 1);
  assert.equal(s.running()[0]?.ms, 1_000, "asked every second while the job runs");
  await s.running()[0]?.task();
  await settle();
  assert.deepEqual(s.last()?.job, { title: "Updating llama.cpp", percent: 50, message: "downloading llama.cpp b12620 (vulkan)" });
  assert.equal(s.last()?.busy, true);

  s.answers.update = update({
    installed_tag: "b12620",
    update_available: false,
    job: job({ state: "success", operation: "update", to_tag: "b12620", reload_required: true, progress: 1, message: "Updated." }),
  });
  const before = s.got.filter((route) => route === "backend").length;
  await s.running()[0]?.task();
  await settle();
  assert.equal(s.running().length, 0, "the timer stops when the job ends");
  assert.equal(s.last()?.job, null);
  assert.deepEqual(s.last()?.outcome, { kind: "ok", lines: ["llama.cpp b12620 is in place. Load your models again to use it."] });
  assert.equal(s.got.filter((route) => route === "backend").length, before + 1, "the builds are asked again");
  assert.equal(s.last()?.busy, false);
});

test("s20_31_s13_42_installing_when_none_offers_automatic_first_and_asks_before_replacing_the_folder", async () => {
  const none = { supported: false, reason: "no install of its own", source: "none", installed_tag: null, backend: null, latest_tag: null, update_available: false, age_days: null, update_size_bytes: null, error: null, job: IDLE_JOB };
  const s = setup({ update: update(none), backend: builds({ supported: false, source: "none", backend: null, installed_tag: null }) });
  await settle();
  assert.equal(s.last()?.installed, null);
  assert.equal(s.last()?.builds, null);
  assert.deepEqual(s.last()?.install, {
    text: "No llama.cpp was found. Local models cannot load until one is installed.",
    choices: [
      { value: "auto", label: "Automatic (recommended)" },
      { value: "cpu", label: "Processor only" },
      { value: "cuda", label: "NVIDIA (CUDA 12.4)" },
      { value: "vulkan", label: "Vulkan (any graphics card)" },
    ],
    pick: "auto",
  });
  s.llama.press({ does: "pick", backend: "cpu" });
  s.replies.push({ ok: false, code: "llama_folder_not_empty", message: "C:\\x holds files" });
  s.llama.press({ does: "install" });
  await settle();
  assert.deepEqual(s.posts, [["install", { backend: "cpu" }]]);
  assert.deepEqual(s.last()?.question, {
    where: "install",
    text: "The llama.cpp folder already holds other files. Installing replaces what is there now. Go on?",
    yes: "Replace and install",
    danger: true,
  });
  const installing = job({ state: "running", operation: "install", progress: 0 });
  s.replies.push({ ok: true, value: { started: true, job: installing } });
  s.answers.update = update({ ...none, job: installing });
  s.llama.press({ does: "yes" });
  await settle();
  assert.deepEqual(s.posts.at(-1), ["install", { backend: "cpu", replace: true }]);
  s.answers.update = update({ ...none, job: job({ state: "error", operation: "install", message: "The install failed; the llama.cpp folder was left as it was.", error: "checksum mismatch" }) });
  await s.running()[0]?.task();
  await settle();
  assert.deepEqual(s.last()?.outcome, { kind: "error", lines: ["The install failed; the llama.cpp folder was left as it was.", "checksum mismatch"] });

  // Automatic picks the automatic build's size: a large one asks first.
  const big = setup({ update: update({ ...none, source: "path" }), backend: builds({ source: "path", automatic: "cuda" }) });
  await settle();
  assert.equal(big.last()?.install?.text, "A llama-server found on PATH is used. The Gateway has no llama.cpp install of its own.");
  big.llama.press({ does: "install" });
  assert.equal(big.last()?.question?.text, "This build is a large download (1.31 GB). Download it?");
  big.replies.push({ ok: false, code: "llama_update_running", message: "llama.cpp is already being installed or updated" });
  big.llama.press({ does: "yes" });
  await settle();
  assert.deepEqual(big.posts, [["install", { backend: "auto", confirm_large: true }]]);
  assert.deepEqual(big.refusals, ["llama.cpp is already being installed or updated"], "another refusal is shown as its message");
});

test("s20_31_s13_41_a_running_automatic_install_shows_as_the_job_and_closing_leaves_no_timer", async () => {
  const s = setup({
    update: update({ source: "none", installed_tag: null, job: job({ state: "running", operation: "install", message: "unpacking", progress: 0.9 }) }),
    backend: builds({ source: "none" }),
  });
  await settle();
  assert.deepEqual(s.last()?.job, { title: "Installing llama.cpp", percent: 90, message: "unpacking" });
  assert.equal(s.running().length, 1);
  s.llama.stop();
  assert.equal(s.running().length, 0);
});

test("s20_31_s13_32_a_switch_sends_the_build_and_its_refusal_is_shown_as_its_message", async () => {
  const s = setup({ update: update(), backend: builds() });
  await settle();
  s.replies.push({ ok: true, value: { started: false, reason: "llama_backend_unavailable", message: "No cpu llama.cpp build is available for this machine.", job: IDLE_JOB } });
  s.llama.press({ does: "switch", backend: "cpu" });
  await settle();
  assert.deepEqual(s.posts, [["backend", { backend: "cpu" }]]);
  assert.deepEqual(s.refusals, ["No cpu llama.cpp build is available for this machine."]);
  assert.equal(s.running().length, 0);

  s.llama.press({ does: "switch", backend: "cuda" });
  assert.equal(s.last()?.question?.where, "switch");
  const switching = job({ state: "running", operation: "switch" });
  s.replies.push({ ok: true, value: { started: true, reason: null, message: null, job: switching } });
  s.answers.update = update({ job: switching });
  s.llama.press({ does: "yes" });
  await settle();
  assert.deepEqual(s.posts.at(-1), ["backend", { backend: "cuda", confirm_large: true }]);
  assert.equal(s.running().length, 1);
});

test("s20_31_settings_named_elsewhere_show_the_reason", async () => {
  const reason = "llama_server_path in gateway.toml names the llama-server to use; the Gateway only updates its own install";
  const s = setup({ update: update({ supported: false, source: "config_file", reason }), backend: builds({ source: "config_file", options: [] }) });
  await settle();
  assert.equal(s.last()?.unmanaged, reason);
  assert.equal(s.last()?.installed, null);
  assert.equal(s.last()?.install, null);
  assert.equal(s.last()?.builds, null);
});

test("s20_31_s13_32_a_switch_to_the_build_already_set_is_said_plainly_not_as_an_error", async () => {
  const s = setup({ update: update(), backend: builds() });
  await settle();
  s.replies.push({ ok: true, value: { started: false, reason: "llama_backend_selected", message: "llama.cpp is already set to cpu.", job: IDLE_JOB } });
  s.llama.press({ does: "switch", backend: "cpu" });
  await settle();
  assert.deepEqual(s.told, ["llama.cpp is already set to cpu."]);
  assert.deepEqual(s.refusals, []);
});

test("s20_31_overlapping_asks_are_skipped_and_a_late_answer_after_the_job_ended_is_ignored", async () => {
  const s = setup({ update: update(), backend: builds() });
  await settle();
  const running = job({ state: "running", operation: "update", message: "downloading", progress: 0.3 });
  s.control.holding = true;
  s.replies.push({ ok: true, value: { started: true, job: running } });
  s.llama.press({ does: "update" });
  await settle();
  const timer = s.running()[0];
  assert.ok(timer !== undefined);
  const asked = () => s.got.filter((route) => route === "update").length;
  const first = asked();
  // A tick while the last ask is still out sends nothing (up to 5 seconds of them).
  for (let i = 0; i < 5; i += 1) {
    void timer.task();
    await settle();
  }
  assert.equal(asked(), first, "no ask on top of one still out");
  // After 5 seconds the ask is taken as lost and a new one goes out.
  void timer.task();
  await settle();
  assert.equal(asked(), first + 1);
  const [late, fresh] = s.control.held;
  fresh?.(update({ installed_tag: "b12620", update_available: false, latest_tag: "b12620", job: job({ state: "success", operation: "update", to_tag: "b12620", reload_required: true, progress: 1 }) }));
  await settle();
  assert.equal(s.running().length, 0);
  assert.equal(s.last()?.job, null);
  assert.equal(s.last()?.busy, false);
  // The first ask's answer comes late, still "running": it changes nothing.
  late?.(update({ job: running }));
  await settle();
  assert.equal(s.last()?.job, null, "a late answer does not bring the job back");
  assert.equal(s.last()?.busy, false, "the buttons stay usable");
  assert.equal(s.last()?.installed?.tag, "b12620", "nor the older release");
  assert.deepEqual(s.last()?.outcome, { kind: "ok", lines: ["llama.cpp b12620 is in place. Load your models again to use it."] });
});

test("s20_31_an_answer_from_an_earlier_follow_is_ignored", async () => {
  const s = setup({ update: update(), backend: builds() });
  await settle();
  const running = job({ state: "running", operation: "switch", progress: 0.1 });
  s.control.holding = true;
  s.replies.push({ ok: true, value: { started: true, reason: null, message: null, job: running } });
  s.llama.press({ does: "switch", backend: "cpu" });
  await settle();
  const [old] = s.control.held;
  s.llama.stop();
  // A closed section draws nothing more for it either.
  const before = s.last();
  old?.(update({ job: job({ state: "error", operation: "switch", message: "Could not switch llama.cpp to cpu.", error: "x" }) }));
  await settle();
  assert.equal(s.last(), before);
});

test("s20_31_buttons_come_back_after_a_call_that_got_no_answer", async () => {
  const s = setup({ update: update(), backend: builds() });
  await settle();
  s.replies.push(null);
  s.llama.press({ does: "update" });
  assert.equal(s.last()?.busy, true, "waiting for the answer");
  await settle();
  assert.equal(s.last()?.busy, false);
  assert.equal(s.last()?.question, null);
  assert.equal(s.running().length, 0);
  s.replies.push({ ok: true, value: { started: true, job: job({ state: "running", operation: "update" }) } });
  s.llama.press({ does: "update" });
  await settle();
  assert.deepEqual(s.posts, [["update", {}], ["update", {}]], "it can be pressed again");
});

test("s20_31_release_notes_that_cannot_be_read_say_so_under_the_button", async () => {
  const s = setup({ update: update(), backend: builds(), notes: undefined });
  await settle();
  s.llama.press({ does: "notes" });
  await settle();
  assert.deepEqual(s.last()?.notes, { items: [], more: null, problem: "What’s new could not be read." });
  assert.equal(s.last()?.installed?.notesButton, "Hide");
  s.llama.press({ does: "notes" });
  s.answers.notes = { matched: true, changes: [{ summary: "a fix", links: [] }], total_changes: 1, truncated: false, release_url: null, error: null };
  s.llama.press({ does: "notes" });
  await settle();
  assert.deepEqual(s.last()?.notes?.items, [{ tag: null, summary: "a fix", url: null }], "asked again when opened again");
});
