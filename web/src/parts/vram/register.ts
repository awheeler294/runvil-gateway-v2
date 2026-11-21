// The graphics-memory pill (S-20.8): the first graphics card's total memory
// from `GET /admin/system` (S-12.10), or "—" when there is no card. On a card
// that shares the computer's memory (such as Intel Arc) it is the total the
// model server's device list reports.

import { amount, field, gib, hardwarePill } from "../../core/pill.ts";
import { registerPart } from "../../core/registry.ts";
import type { Card, SystemReport } from "../../types/api.ts";

/** The pill's text for an answer, or `undefined` when it leaves it out. */
function vram(system: unknown): string | undefined {
  const cards = field<SystemReport>(system, "gpus");
  if (!Array.isArray(cards)) {
    return undefined;
  }
  if (cards.length === 0) {
    return "—";
  }
  const total = amount(field<Card>(cards[0], "total_bytes"));
  return total === undefined ? undefined : gib(total);
}

registerPart({
  slot: "titlebar.right",
  modes: ["browser", "panel"],
  order: 10,
  mount(host) {
    hardwarePill(host, { icon: "▣", unit: "VRAM", label: "Graphics memory: the first graphics card's total" }, vram);
  },
});
