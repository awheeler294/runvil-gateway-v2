// The memory pill (S-20.8): the computer's memory from `GET /admin/system`
// (S-12.10).

import { amount, field, gib, hardwarePill } from "../../core/pill.ts";
import { registerPart } from "../../core/registry.ts";
import type { Ram, SystemReport } from "../../types/api.ts";

/** The pill's text for an answer, or `undefined` when it leaves it out. */
function ram(system: unknown): string | undefined {
  const total = amount(field<Ram>(field<SystemReport>(system, "ram"), "total_bytes"));
  return total === undefined ? undefined : gib(total);
}

registerPart({
  slot: "titlebar.right",
  modes: ["browser", "panel"],
  order: 20,
  mount(host) {
    hardwarePill(host, { icon: "≡", unit: "RAM", label: "The computer's memory" }, ram);
  },
});
