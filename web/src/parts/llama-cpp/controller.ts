// The llama.cpp section's controller (S-20.31), apart from drawing it: it
// asks `GET /admin/llama/update` and `GET /admin/llama/backend` when opened,
// the release notes when "What's new" is first opened, and sends update,
// install and switch. Before sending it asks about a download over 1 GB
// (`confirm_large`, S-13.10); a refusal because a model is answering asks
// before cutting it off (`force`, S-13.25), and one because the folder holds
// other files asks before replacing them (`replace`, S-13.42); any other
// refusal is shown as its message. While a job runs (one started here, or
// the automatic first install, S-13.41) it asks every second (S-13.26) and,
// when the job ends, says how it ended. Closing it stops its timer.

import type { Stop } from "../../core/store.ts";
import type { LlamaInstallRequest, LlamaUpdateRequest } from "../../types/api.ts";
import { type Builds, type Job, type Notes, type Update, readBuilds, readJob, readNotes, readUpdate } from "./read.ts";
import {
  FORCE_QUESTION,
  type Outcome,
  REPLACE_QUESTION,
  ageText,
  buildLabel,
  isLarge,
  jobTitle,
  largeQuestion,
  moreText,
  outcome,
  sizeText,
  sourceText,
} from "./words.ts";

/** How often the job is asked for while it runs (S-13.26, S-20.31). */
export const JOB_EVERY_MS = 1_000;

/**
 * How many ticks in a row are skipped while the last ask is still out; at
 * the next one it is taken as lost and a new ask goes out (core/poll.ts
 * starts the next tick whether or not the last answer came).
 */
export const SKIPPED_TICKS = 5;

/** What a `POST` gave: its JSON, a refusal's code and message, or `null` (the reason was shown). */
export type Posted = { readonly ok: true; readonly value: unknown } | { readonly ok: false; readonly code: string; readonly message: string } | null;

/** The routes the section uses: the page's own, or a test's. */
export interface LlamaDeps {
  /** `GET /admin/llama/<route>` (`notes`: `release-notes`); `undefined` when it failed (the reason was shown). */
  get(route: "update" | "backend" | "notes"): Promise<unknown>;
  /** `POST /admin/llama/<route>` with `body`. */
  post(route: "update" | "install" | "backend", body: string): Promise<Posted>;
  /** A timer running `task` now and every `intervalMs`; gives its stop. */
  every(intervalMs: number, task: () => Promise<void>): Stop;
  /** Shows a red notice (a refusal's message, S-20.6) or a green one. */
  notify(kind: "error" | "success", message: string): void;
}

/** One release-note row, as the sketch has it: the tag in bold, the summary, "release page". */
export interface NoteRow {
  /** The release's tag (its own link's label), or `null`. */
  readonly tag: string | null;
  readonly summary: string;
  /** Its release page on GitHub, or `null`. */
  readonly url: string | null;
}

/** What the owner can do. */
export type Press =
  | { readonly does: "update" | "install" | "notes" | "yes" | "no" }
  | { readonly does: "switch" | "pick"; readonly backend: string };

/** The Installed card: the Gateway's own install (S-13.24). */
export interface InstalledView {
  readonly tag: string;
  readonly build: string;
  readonly age: string | null;
  /** "Update available: <tag> (<size>)", or `null`. */
  readonly update: string | null;
  readonly upToDate: boolean;
  readonly updateButton: string | null;
  readonly notesButton: string | null;
  /** Why the latest release could not be looked up, or `null`. */
  readonly problem: string | null;
}

/** The Install card, when the Gateway has no install of its own (S-13.42). */
export interface InstallView {
  readonly text: string;
  readonly choices: readonly { readonly value: string; readonly label: string }[];
  readonly pick: string;
}

/** One row of the Builds card. */
export interface BuildRow {
  readonly backend: string;
  readonly label: string;
  readonly installed: boolean;
  /** Its size, or why there is no build. */
  readonly size: string;
  readonly canSwitch: boolean;
}

/** Everything the section shows. */
export interface LlamaView {
  /** Whether the first answers were read. */
  readonly known: boolean;
  /** A job runs or a call is on its way: the buttons wait. */
  readonly busy: boolean;
  readonly job: { readonly title: string; readonly percent: number; readonly message: string } | null;
  readonly outcome: Outcome | null;
  readonly installed: InstalledView | null;
  readonly install: InstallView | null;
  /** The reason, when the settings name the program to use. */
  readonly unmanaged: string | null;
  readonly builds: { readonly automatic: string; readonly newest: string | null; readonly rows: readonly BuildRow[]; readonly problem: string | null } | null;
  readonly question: { readonly where: "update" | "install" | "switch"; readonly text: string; readonly yes: string; readonly danger: boolean } | null;
  /** The release notes while open and read. */
  readonly notes: { readonly items: readonly NoteRow[]; readonly more: string | null; readonly problem: string | null } | null;
}

/** The open section. */
export interface Llama {
  press(press: Press): void;
  /** Closes it: its timer stops. */
  stop(): void;
}

/** A call being prepared: its route, build and the answers given so far. */
interface Pending {
  readonly route: "update" | "install" | "backend";
  readonly backend: string | null;
  readonly flags: Pick<LlamaUpdateRequest, "confirm_large" | "force"> & Pick<LlamaInstallRequest, "replace">;
}

const WHERE = { update: "update", install: "install", backend: "switch" } as const;

/** The release notes when they cannot be read: said under the button. */
const NOTES_FAILED = { items: [], more: null, problem: "What’s new could not be read." } as const;

/** Opens the section on `deps`; `show` is told what to show at each change. */
export function openLlama(deps: LlamaDeps, show: (view: LlamaView) => void): Llama {
  let open = true;
  let update: Update | undefined;
  let builds: Builds | undefined;
  // "failed": the last ask gave nothing to show.
  let notes: Notes | "failed" | undefined;
  let notesAsked = false;
  let notesOpen = false;
  let pick = "auto";
  let pending: Pending | null = null;
  let ask: "large" | "force" | "replace" | null = null;
  let sending = false;
  let job: Job | null = null;
  let ended: Outcome | null = null;
  let polling: Stop | undefined;
  // Each follow of a job has its own number; an answer to an earlier one is not used.
  let follows = 0;
  // Asks of the job, counted; the newest answer used; whether the newest is still out.
  let asked = 0;
  let used = 0;
  let asking = false;
  let skipped = 0;

  const source = (): string | undefined => update?.source ?? builds?.source;
  /** A build's name, with its CUDA version when the build list gives one. */
  const label = (backend: string): string =>
    buildLabel(backend, builds?.options.find((option) => option.backend === backend)?.asset ?? null);
  /** The download a call would make: the update's, else the build's (the automatic one for `auto`). */
  const sizeOf = (call: Pending): number | null => {
    if (call.route === "update") {
      return update?.updateSize ?? null;
    }
    const wanted = call.backend === null || call.backend === "auto" ? builds?.automatic : call.backend;
    return builds?.options.find((option) => option.backend === wanted)?.size ?? null;
  };

  function render(): void {
    if (!open) {
      return;
    }
    show(view());
  }

  function view(): LlamaView {
    const from = source();
    const busy = job !== null || sending;
    return {
      known: update !== undefined || builds !== undefined,
      busy,
      job: job === null ? null : { title: jobTitle(job.operation), percent: Math.round((job.progress ?? 0) * 100), message: job.message ?? "" },
      outcome: ended,
      installed: from === "own" && update !== undefined ? installedView(update) : null,
      install: from === "path" || from === "none" ? installView(from) : null,
      unmanaged: from === "config_file" || from === "env" ? (update?.reason ?? null) : null,
      builds: from === "own" && builds !== undefined ? buildsView(builds) : null,
      question: questionView(),
      notes: !notesOpen || notes === undefined ? null : notes === "failed" ? NOTES_FAILED : notesView(notes),
    };
  }

  function installedView(now: Update): InstalledView {
    const size = now.updateSize === null ? "" : ` (${sizeText(now.updateSize)})`;
    const available = now.updateAvailable && now.latestTag !== null;
    return {
      tag: now.installedTag ?? "",
      build: now.backend === null ? "" : label(now.backend),
      age: ageText(now.ageDays),
      update: available ? `Update available: ${now.latestTag}${size}` : null,
      upToDate: !available && now.latestTag !== null && now.error === null,
      updateButton: available ? `Update to ${now.latestTag}` : null,
      notesButton: available ? (notesOpen ? "Hide" : "What’s new") : null,
      problem: now.error === null ? null : `Could not check for an update: ${now.error}`,
    };
  }

  function installView(from: string): InstallView {
    const offered = (builds?.options ?? []).filter((option) => option.available).map((option) => option.backend);
    return {
      text: sourceText(from),
      choices: ["auto", ...offered].map((value) => ({ value, label: label(value) })),
      pick,
    };
  }

  function buildsView(now: Builds): NonNullable<LlamaView["builds"]> {
    return {
      automatic: label(now.automatic),
      newest: now.options[0]?.tag ?? update?.latestTag ?? null,
      rows: now.options.map((option) => ({
        backend: option.backend,
        label: buildLabel(option.backend, option.asset),
        installed: option.backend === now.backend,
        size: option.available ? (option.size === null ? "" : sizeText(option.size)) : (option.reason ?? ""),
        canSwitch: option.available && option.backend !== now.backend,
      })),
      problem: now.error,
    };
  }

  function questionView(): LlamaView["question"] {
    if (pending === null || ask === null) {
      return null;
    }
    const where = WHERE[pending.route];
    switch (ask) {
      case "large":
        return { where, text: largeQuestion(sizeOf(pending) ?? 0), yes: "Download", danger: false };
      case "force":
        return { where, text: FORCE_QUESTION, yes: "Update anyway", danger: true };
      default:
        return { where, text: REPLACE_QUESTION, yes: "Replace and install", danger: true };
    }
  }

  function notesView(now: Notes): NonNullable<LlamaView["notes"]> {
    const more = now.total - now.changes.length;
    return {
      items: now.changes.map((change) => ({ tag: change.links[0]?.label ?? null, summary: change.summary, url: change.links[0]?.url ?? null })),
      more: more > 0 ? moreText(more) : null,
      problem: now.changes.length === 0 && now.error !== null ? NOTES_FAILED.problem : null,
    };
  }

  /** Asks the job every second until it ends. */
  function follow(): void {
    if (polling === undefined) {
      follows += 1;
      asking = false;
      skipped = 0;
      polling = deps.every(JOB_EVERY_MS, poll);
    }
  }

  /** Stops asking; answers still out belong to this follow and are not used. */
  function unfollow(): void {
    polling?.();
    polling = undefined;
    follows += 1;
  }

  /**
   * One tick: skipped while the last ask is still out (up to
   * [`SKIPPED_TICKS`] in a row), so slow answers never overlap; an answer
   * to an earlier follow, or older than one already used, is not used.
   */
  async function poll(): Promise<void> {
    if (asking && skipped < SKIPPED_TICKS) {
      skipped += 1;
      return;
    }
    const mine = follows;
    asked += 1;
    const number = asked;
    asking = true;
    skipped = 0;
    const now = readUpdate(await deps.get("update"));
    if (!open || mine !== follows || number < used) {
      return;
    }
    if (number === asked) {
      asking = false;
    }
    if (now === undefined) {
      return;
    }
    used = number;
    update = now;
    if (now.job.state === "running") {
      job = now.job;
    } else if (job !== null) {
      // An idle job never ran (the Gateway restarted): nothing to say.
      ended = now.job.state === "idle" ? null : outcome(now.job);
      job = null;
      unfollow();
      notes = undefined;
      notesAsked = false;
      notesOpen = false;
      void askBuilds();
    }
    render();
  }

  async function askBuilds(): Promise<void> {
    const now = readBuilds(await deps.get("backend"));
    if (open && now !== undefined) {
      builds = now;
      render();
    }
  }

  /** Asks the release notes; when they cannot be read, says so, and asks again the next time they are opened. */
  async function askNotes(): Promise<void> {
    notesAsked = true;
    notes = undefined;
    const now = readNotes(await deps.get("notes"));
    if (!open) {
      return;
    }
    notes = now ?? "failed";
    notesAsked = now !== undefined;
    render();
  }

  /** Asks the next question, or sends. */
  function step(): void {
    if (pending === null) {
      return;
    }
    if (pending.flags.confirm_large !== true && isLarge(sizeOf(pending))) {
      ask = "large";
      render();
      return;
    }
    ask = null;
    void send(pending);
  }

  async function send(call: Pending): Promise<void> {
    sending = true;
    ended = null;
    render();
    const body = call.backend === null ? { ...call.flags } : { backend: call.backend, ...call.flags };
    const answer = await deps.post(call.route, JSON.stringify(body));
    sending = false;
    if (!open) {
      return;
    }
    if (answer === null) {
      pending = null;
    } else if (!answer.ok) {
      refusedWith(call, answer.code, answer.message);
    } else {
      pending = null;
      started(answer.value);
    }
    render();
  }

  /** A refusal: a question when the owner can answer it, else its message. */
  function refusedWith(call: Pending, code: string, message: string): void {
    if (call.route === "update" && code === "model_busy" && call.flags.force !== true) {
      ask = "force";
    } else if (call.route === "install" && code === "llama_folder_not_empty" && call.flags.replace !== true) {
      ask = "replace";
    } else {
      pending = null;
      deps.notify("error", message);
    }
  }

  /** The answer of a call that may have started the job. */
  function started(value: unknown): void {
    const fields = value !== null && typeof value === "object" ? (value as Record<string, unknown>) : {};
    if (fields["started"] !== true) {
      const message = fields["message"] ?? fields["reason"];
      // "Already set to <b>" is no failure (S-13.32's `llama_backend_selected`).
      const kind = fields["reason"] === "llama_backend_selected" ? "success" : "error";
      deps.notify(kind, typeof message === "string" ? message : "llama.cpp was not changed.");
      return;
    }
    const now = readJob(fields["job"]);
    job = now.state === "running" ? now : { ...now, state: "running" };
    follow();
  }

  function begin(route: Pending["route"], backend: string | null): void {
    if (job !== null || sending) {
      return;
    }
    pending = { route, backend, flags: {} };
    step();
  }

  void Promise.all([deps.get("update"), deps.get("backend")]).then(([first, second]) => {
    if (!open) {
      return;
    }
    // A job's own asks, once any began, know better than this first look.
    if (asked === 0) {
      update = readUpdate(first);
    }
    builds = readBuilds(second);
    if (asked === 0 && job === null && update?.job.state === "running") {
      job = update.job;
      follow();
    }
    render();
  });
  render();

  return {
    press(press) {
      if (!open) {
        return;
      }
      switch (press.does) {
        case "update":
          begin("update", null);
          break;
        case "install":
          begin("install", pick);
          break;
        case "switch":
          begin("backend", press.backend);
          break;
        case "pick":
          pick = press.backend;
          render();
          break;
        case "notes":
          notesOpen = !notesOpen;
          if (notesOpen && !notesAsked) {
            void askNotes();
          }
          render();
          break;
        case "yes":
          if (pending !== null && ask !== null) {
            const flag = ask === "large" ? "confirm_large" : ask;
            pending = { ...pending, flags: { ...pending.flags, [flag]: true } };
            step();
          }
          break;
        default:
          pending = null;
          ask = null;
          render();
      }
    },
    stop() {
      open = false;
      unfollow();
    },
  };
}
