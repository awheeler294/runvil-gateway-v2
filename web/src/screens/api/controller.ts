// The API screen's controller (E-2.4, decisions 512, 519, 532 and 533),
// apart from drawing it. Inside Workshop's panel it shows only the one line and asks
// for nothing (Workshop's proxy forwards only `/admin/` routes, C-8.4, and
// not even `/admin/schema` is asked). In a browser it reads the description
// and the settings schema once when opened, at the same time, and keeps what
// the owner chose, as the approved sketch does: the tab, the filter (on
// Routes every group open while filtering, with "n of N"; on the Settings
// reference the sections kept, with no count), the groups opened (the first
// at the start), the route opened and its answer shown. The Settings
// reference's section cards open and close like the route groups: the first
// open at the start, every one open while filtering (decision 532).
// "Expand all" and "Collapse all" open or close every group or card of the
// tab shown; Collapse all also closes the opened route, as the sketch
// sketches/api-try-it.html does. While filtering every one is open anyway,
// so both rest, as they do when all are already open or closed. On the API
// screen in a browser it offers "Open in a new tab ↗", which opens `/docs`,
// the same view alone (decisions 512 and 520); on `/docs` itself it does
// not. Under the opened route, Try it (try-controller.ts, decision 537),
// closed again, and its request stopped, when the route closes, the tab or
// the filter changes, Collapse all closes the route, or the screen closes.

import type { Mode } from "../../core/registry.ts";
import { type ApiDoc, type Group, type RouteRow, filtered, readApiDoc } from "../../services/api-docs.ts";
import { type SettingSection, type SettingsRef, filteredSettings, readSettings } from "../../services/settings-ref.ts";
import type { Routes } from "../../types/routes.ts";
import { type TryDeps, type TryView, trySession } from "./try-controller.ts";

/** The one line shown inside Workshop's panel (decision 512). */
export const PANEL_LINE = "The API reference opens in a browser: open Settings from the tray.";

/** The `/docs` page's address, a documented route (E-2.4, E-2.5), which `tsc` checks. */
export const DOCS_PATH: Extract<Routes["GET"], "/docs"> = "/docs";

/** Where the view is drawn: the API screen, or the `/docs` page. */
export type Place = "screen" | "docs";

/** The tabs: Routes, and the Settings reference. */
export type Tab = "routes" | "settings";

/** What the section uses: the page's own call, or a test's. */
export interface ApiDeps {
  /** `GET /openapi.json`; `undefined` when it failed (the reason was shown). */
  describe(): Promise<unknown>;
  /** `GET /admin/schema`; `undefined` when it failed (the reason was shown). */
  schema(): Promise<unknown>;
  /** What Try it uses. */
  readonly tryIt: TryDeps;
}

/** Where the settings schema stands. */
export type Reference = "waiting" | "failed" | "read";

/** A group as shown. */
export interface ShownGroup {
  readonly name: string;
  readonly open: boolean;
  /** "1 route", "12 routes". */
  readonly size: string;
  readonly routes: readonly RouteRow[];
}

/** A section card of the Settings reference as shown. */
export interface ShownSection extends SettingSection {
  readonly open: boolean;
}

/** What the screen shows. */
export type ApiView =
  | { readonly kind: "panel"; readonly line: string }
  | { readonly kind: "waiting" }
  | { readonly kind: "failed" }
  | {
      readonly kind: "shown";
      readonly doc: ApiDoc;
      /** What "Open in a new tab ↗" opens, on the API screen; `null` on `/docs`. */
      readonly newTab: typeof DOCS_PATH | null;
      readonly tab: Tab;
      readonly filter: string;
      readonly groups: readonly ShownGroup[];
      /** "n of N" while filtering the routes, else `null`. */
      readonly count: string | null;
      /** "No route matches "…"." or "No setting matches "…"." when nothing does, else `null`. */
      readonly empty: string | null;
      /** Where the settings schema stands. */
      readonly reference: Reference;
      /** On the Settings reference tab, the sections the filter keeps; else none. */
      readonly sections: readonly ShownSection[];
      /** The opened route's key, or `null`. */
      readonly opened: string | null;
      /** The opened route's answer shown, or `null`. */
      readonly status: string | null;
      /** Try it under the opened route, or `null` when closed. */
      readonly trying: TryView | null;
      /** Whether "Expand all" has a closed group or card to open on this tab. */
      readonly canExpand: boolean;
      /** Whether "Collapse all" has an open group or card to close on this tab. */
      readonly canCollapse: boolean;
    };

/** What the owner can do. */
export type Press =
  | { readonly does: "tab"; readonly tab: Tab }
  | { readonly does: "filter"; readonly text: string }
  | { readonly does: "group"; readonly name: string }
  | { readonly does: "section"; readonly name: string }
  | { readonly does: "all"; readonly open: boolean }
  | { readonly does: "route"; readonly key: string }
  | { readonly does: "answer"; readonly key: string; readonly status: string }
  | { readonly does: "try"; readonly key: string }
  | { readonly does: "try-close" }
  | { readonly does: "try-type"; readonly id: string; readonly value: string }
  | { readonly does: "try-send" }
  | { readonly does: "try-yes" }
  | { readonly does: "try-cancel" }
  | { readonly does: "try-reread" }
  | { readonly does: "try-reset-body" }
  | { readonly does: "try-copy" };

/** The section, open. */
export interface ApiSection {
  press(press: Press): void;
  /** Closes it: nothing more is shown. */
  stop(): void;
}

/** Opens `name` in `open` if closed, else closes it. */
function toggle(open: Set<string>, name: string): void {
  if (open.has(name)) {
    open.delete(name);
  } else {
    open.add(name);
  }
}

/** "1 route", "n routes". */
function size(count: number): string {
  return `${count} route${count === 1 ? "" : "s"}`;
}

/** Opens the section in `mode` at `place`, showing each view through `show`. */
export function openApi(mode: Mode, deps: ApiDeps, show: (view: ApiView) => void, place: Place = "screen"): ApiSection {
  let stopped = false;
  if (mode === "panel") {
    show({ kind: "panel", line: PANEL_LINE });
    return { press: () => undefined, stop: () => undefined };
  }
  let doc: ApiDoc | undefined;
  let ref: SettingsRef | undefined;
  let reference: Reference = "waiting";
  let tab: Tab = "routes";
  let filter = "";
  let opened: string | null = null;
  let status: string | null = null;
  const open = new Set<string>();
  const openSections = new Set<string>();

  const draw = (): void => {
    if (stopped || doc === undefined) {
      return;
    }
    const words = filter.trim();
    const kept: Group[] = tab === "routes" ? filtered(doc, words) : [];
    const shownCount = kept.reduce((sum, group) => sum + group.routes.length, 0);
    const sections = tab === "settings" && ref !== undefined ? filteredSettings(ref, words) : [];
    let empty: string | null = null;
    if (tab === "routes" && kept.length === 0) {
      empty = `No route matches "${words}".`;
    } else if (tab === "settings" && ref !== undefined && sections.length === 0) {
      empty = `No setting matches "${words}".`;
    }
    const groups = kept.map((group) => ({ name: group.name, open: words !== "" || open.has(group.name), size: size(group.routes.length), routes: group.routes }));
    const cards = sections.map((section) => ({ ...section, open: words !== "" || openSections.has(section.name) }));
    const opens: readonly boolean[] = tab === "routes" ? groups.map((group) => group.open) : cards.map((card) => card.open);
    show({
      kind: "shown",
      doc,
      newTab: place === "screen" ? DOCS_PATH : null,
      tab,
      filter,
      groups,
      count: tab === "routes" && words !== "" ? `${shownCount} of ${doc.total}` : null,
      empty,
      reference,
      sections: cards,
      opened,
      status,
      trying: trying.view(),
      canExpand: words === "" && opens.includes(false),
      canCollapse: words === "" && opens.includes(true),
    });
  };

  /** Opens or closes every group or card of the tab shown; closing closes the opened route too. */
  const fold = (on: boolean): void => {
    const names = tab === "routes" ? (doc?.groups ?? []).map((group) => group.name) : (ref?.sections ?? []).map((section) => section.name);
    const set = tab === "routes" ? open : openSections;
    set.clear();
    if (on) {
      for (const name of names) {
        set.add(name);
      }
    } else if (tab === "routes") {
      opened = null;
      status = null;
    }
  };

  const trying = trySession(deps.tryIt, () => draw(), place);

  const route = (key: string): RouteRow | undefined => doc?.groups.flatMap((group) => group.routes).find((one) => one.key === key);

  show({ kind: "waiting" });
  void deps.schema().then((value) => {
    if (stopped) {
      return;
    }
    ref = readSettings(value);
    reference = ref === undefined ? "failed" : "read";
    const first = ref?.sections[0];
    if (first !== undefined) {
      openSections.add(first.name);
    }
    draw();
  });
  void deps.describe().then((value) => {
    if (stopped) {
      return;
    }
    doc = readApiDoc(value);
    if (doc === undefined) {
      show({ kind: "failed" });
      return;
    }
    const first = doc.groups[0];
    if (first !== undefined) {
      open.add(first.name);
    }
    draw();
  });

  return {
    press(press) {
      if (doc === undefined) {
        return;
      }
      const before = opened;
      switch (press.does) {
        case "tab":
          tab = press.tab;
          filter = "";
          opened = null;
          status = null;
          break;
        case "filter":
          filter = press.text;
          opened = null;
          status = null;
          break;
        case "group":
          toggle(open, press.name);
          break;
        case "section":
          toggle(openSections, press.name);
          break;
        case "all":
          if (filter.trim() !== "") {
            return;
          }
          fold(press.open);
          break;
        case "route":
          if (opened === press.key) {
            opened = null;
            status = null;
          } else {
            opened = press.key;
            status = route(press.key)?.answers[0]?.status ?? null;
          }
          break;
        case "answer":
          if (opened === press.key) {
            status = press.status;
          }
          break;
        case "try": {
          const row = opened === press.key ? route(press.key) : undefined;
          if (row !== undefined) {
            trying.open(row);
          }
          break;
        }
        case "try-close":
          trying.close();
          break;
        // These draw again themselves when what is shown changes; typing never does.
        case "try-type":
          trying.type(press.id, press.value);
          return;
        case "try-send":
          trying.send();
          return;
        case "try-yes":
          trying.yes();
          return;
        case "try-cancel":
          trying.cancel();
          return;
        case "try-reread":
          trying.reread();
          return;
        case "try-reset-body":
          trying.resetBody();
          return;
        case "try-copy":
          trying.copy();
          return;
      }
      if (opened !== before) {
        trying.close();
      }
      draw();
    },
    stop() {
      stopped = true;
      trying.close();
    },
  };
}
