// Add a model, Remote's controller (S-20.19, S-20.20), apart from drawing:
// it watches the sheet and the connections in effect (services/), keeps
// the screen's own choices (the kind chip, the chosen provider, the type
// and family boxes, the ticks of each provider, the snapshots opened), and
// gives the drawing what to show. Refresh runs only when it can (one at a
// time, not while the sheet is still being read). Nothing is staged here
// yet: Connect, "＋ Add selected" and Remove come with 16.7. Closing the
// screen stops every watch, so no timer is left running
// (OVERNIGHT-DECISIONS.md, entry 3).

import type { Stop, Watchable } from "../../core/store.ts";
import { type Choices, type Effect, type ProvidersView, type SheetView, providersView } from "./view.ts";

export type { Effect, ProvidersView, SheetView };

/** What the screen reads and does: the page's services, or a test's. */
export interface Sources {
  readonly sheet: Watchable<SheetView>;
  readonly endpoints: Watchable<Effect>;
  /** Downloads the sheet again (S-16.31). */
  refresh(): void;
}

/** The open screen. */
export interface Providers {
  /** Filters the list by a kind chip (`null`: All). */
  bucket(kind: string | null): void;
  /** Chooses the provider named `name`. */
  choose(name: string): void;
  /** Picks the type box's kind. */
  kind(kind: string): void;
  /** Picks the family box's family (`null`: All families). */
  family(family: string | null): void;
  /** Ticks or unticks the chosen provider's model `id`. */
  tick(id: string, on: boolean): void;
  /** Opens or closes the snapshots under model `id`. */
  snapshots(id: string): void;
  /** Refresh. */
  refresh(): void;
  /** Closes the screen: every watch stops. */
  stop(): void;
}

/** Opens the screen on `sources`; `show` is told what to show at each change. */
export function openProviders(sources: Sources, show: (view: ProvidersView) => void): Providers {
  let open = true;
  let bucket: string | null = null;
  let selected: string | null = null;
  let kind: string | null = null;
  let family: string | null = null;
  const ticks = new Map<string, Set<string>>();
  let opened = new Set<string>();
  let view: ProvidersView | undefined;
  const stops: Stop[] = [];

  const update = (): void => {
    if (!open) {
      return;
    }
    const choices: Choices = {
      bucket,
      selected,
      kind,
      family,
      ticked: [...(selected === null ? [] : (ticks.get(selected) ?? []))],
      open: [...opened],
    };
    view = providersView(sources.sheet.now(), sources.endpoints.now(), choices);
    show(view);
  };

  stops.push(sources.sheet.watch(update), sources.endpoints.watch(update));
  return {
    bucket(next) {
      bucket = next;
      update();
    },
    choose(name) {
      if (name !== selected) {
        selected = name;
        kind = null;
        family = null;
        opened = new Set();
      }
      update();
    },
    kind(next) {
      kind = next;
      family = null;
      update();
    },
    family(next) {
      family = next;
      update();
    },
    tick(id, on) {
      if (selected === null) {
        return;
      }
      const own = ticks.get(selected) ?? new Set<string>();
      if (on) {
        own.add(id);
      } else {
        own.delete(id);
      }
      ticks.set(selected, own);
      update();
    },
    snapshots(id) {
      if (!opened.delete(id)) {
        opened.add(id);
      }
      update();
    },
    refresh() {
      if (open && view?.refresh.enabled === true) {
        sources.refresh();
      }
    },
    stop() {
      open = false;
      for (const stop of stops.splice(0)) {
        stop();
      }
    },
  };
}
