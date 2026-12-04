// The Stop box's controller (S-20.28; the owner's approved sketch
// sketches/stop-button.html), apart from drawing it: "Stop the Gateway" asks
// first in the page's own box; Cancel goes back; Stop sends the one call
// (`POST /shutdown`, C-3.7) and, once accepted, the page shows the stopped
// words and asks for nothing more. A refusal is a red notice and the button
// stays usable. In Workshop's panel nothing is offered or sent.

import type { Mode } from "../../core/registry.ts";

/** What the stop call gave. */
export type StopReply = { readonly kind: "accepted" } | { readonly kind: "refused"; readonly words: string };

/** The calls the box uses: the page's own, or a test's. */
export interface StopDeps {
  mode(): Mode;
  /** `POST /shutdown`. */
  stop(): Promise<StopReply>;
}

/** What the box shows. */
export interface StopView {
  readonly phase: "idle" | "asking" | "stopped";
  /** The red notice, as text, or `null`. */
  readonly error: string | null;
  /** Whether the box is offered at all (not in Workshop's panel). */
  readonly shown: boolean;
}

/** What the owner can do. */
export type StopPress = "ask" | "cancel" | "stop";

/** The open box. */
export interface StopBox {
  press(does: StopPress): Promise<void>;
}

/** Opens the box on `deps`; `show` gets every view, the first at once. */
export function openStop(deps: StopDeps, show: (view: StopView) => void): StopBox {
  const shown = deps.mode() === "browser";
  let view: StopView = { phase: "idle", error: null, shown };
  const set = (next: Partial<StopView>): void => {
    view = { ...view, ...next };
    show(view);
  };
  show(view);
  return {
    async press(does) {
      if (!shown || view.phase === "stopped") {
        return;
      }
      if (does === "ask") {
        set({ phase: "asking", error: null });
      } else if (does === "cancel") {
        set({ phase: "idle" });
      } else if (view.phase === "asking") {
        const reply = await deps.stop();
        set(reply.kind === "accepted" ? { phase: "stopped", error: null } : { phase: "idle", error: reply.words });
      }
    },
  };
}
