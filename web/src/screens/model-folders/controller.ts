// The Model folders screen's controller (S-20.41, S-20.21), apart from
// drawing: it watches the saved folders with their report (asked every 5
// seconds while showing, at once after a change, an Apply or a Revert,
// decision 530) and the staged edit's folders, asks the suggested folders
// once when it opens, and stages each change (add by typing or by a chip,
// "include subfolders", Remove) as an edit of `local.scan_dirs`, one at a
// time. A refusal shows its message and each of its problems' messages as
// red notices (S-20.6, decision 526) and a 412 S-20.21's words; the typed
// path stays in the box then, and is cleared once staged. Closing the
// screen stops every watch, so no timer is left running
// (OVERNIGHT-DECISIONS.md, entry 3).

import { makeCleanup } from "../../core/cleanup.ts";
import type { Watchable } from "../../core/store.ts";
import type { SettingsOutcome } from "../../services/stage-settings.ts";
import { STALE } from "../../services/stage-settings.ts";
import type { Edit } from "./edits.ts";
import { type FoldersView, type ScanFolders, foldersView } from "./view.ts";

export type { Edit, FoldersView, ScanFolders, SettingsOutcome };

/** S-20.21's words after a 412. */
export const STALE_WORDS = STALE;

/** What the screen reads and does: the page's services, or a test's. */
export interface Sources {
  readonly folders: Watchable<ScanFolders>;
  /** The staged edit's `local.scan_dirs` entries (`null`: nothing staged). */
  readonly staged: Watchable<readonly unknown[] | null>;
  /** The suggested folders (S-19.20), or `undefined` when there is no answer to use. */
  suggested(): Promise<readonly string[] | undefined>;
  /** Stages `edit` on the whole settings (S-20.21). */
  stage(edit: Edit): Promise<SettingsOutcome>;
  /** Shows a red notice (S-20.6). */
  notify(text: string): void;
}

/** The open screen. */
export interface ModelFolders {
  /** Add with the typed text: whether to clear the box (staged, or already listed). */
  addTyped(typed: string): Promise<boolean>;
  /** A suggested folder's chip: whether it was staged. */
  addChip(path: string): Promise<boolean>;
  /** "include subfolders" on the folder at `index` in `local.scan_dirs`. */
  subfolders(index: number, path: string, on: boolean): Promise<void>;
  /** Remove on the folder at `index` in `local.scan_dirs`. */
  remove(index: number, path: string): Promise<void>;
  /** Closes the screen: every watch stops. */
  stop(): void;
}

/** Opens the screen on `sources`; `show` is told what to show at each change. */
export function openModelFolders(sources: Sources, show: (view: FoldersView) => void): ModelFolders {
  let open = true;
  let busy = false;
  let suggested: readonly string[] | null = null;
  const cleanup = makeCleanup();

  const update = (): void => {
    if (open) {
      show(foldersView(sources.folders.now(), sources.staged.now(), suggested, busy));
    }
  };

  cleanup.watch(sources.folders, update);
  cleanup.watch(sources.staged, update);
  void sources.suggested().then((found) => {
    // No answer to use: its reason is shown, and no folder is suggested.
    suggested = found ?? [];
    update();
  });

  /** Stages `edit` unless another change waits; whether it was staged (or changed nothing). */
  async function stage(edit: Edit): Promise<boolean> {
    if (busy) {
      return false;
    }
    busy = true;
    update();
    let outcome: SettingsOutcome;
    try {
      outcome = await sources.stage(edit);
    } finally {
      busy = false;
    }
    if (outcome.kind === "refused") {
      sources.notify(outcome.refusal.message);
      for (const problem of outcome.refusal.problems) {
        if (problem.message !== "" && problem.message !== outcome.refusal.message) {
          sources.notify(problem.message);
        }
      }
    } else if (outcome.kind === "stale") {
      sources.notify(outcome.message);
    }
    update();
    return outcome.kind === "staged" || outcome.kind === "unchanged";
  }

  return {
    addTyped: (typed) => (typed.trim() === "" ? Promise.resolve(false) : stage({ kind: "add", path: typed })),
    addChip: (path) => stage({ kind: "add", path }),
    async subfolders(index, path, on) {
      await stage({ kind: "subfolders", index, path, on });
    },
    async remove(index, path) {
      await stage({ kind: "remove", index, path });
    },
    stop() {
      open = false;
      cleanup.run();
    },
  };
}
