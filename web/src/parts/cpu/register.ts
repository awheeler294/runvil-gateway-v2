// The processor pill (S-20.8): "<physical>/<logical> CPU" from
// `GET /admin/system` (S-12.10); a count the system does not give is "—".

import { amount, field, hardwarePill } from "../../core/pill.ts";
import { registerPart } from "../../core/registry.ts";
import type { Cpu, SystemReport } from "../../types/api.ts";

/** The pill's text for an answer, or `undefined` when it leaves it out. */
function cpu(system: unknown): string | undefined {
  const cores = field<SystemReport>(system, "cpu");
  const physical = amount(field<Cpu>(cores, "physical_cores"));
  const logical = amount(field<Cpu>(cores, "logical_cores"));
  if (physical === undefined && logical === undefined) {
    return undefined;
  }
  return `${physical ?? "—"}/${logical ?? "—"}`;
}

registerPart({
  slot: "titlebar.right",
  modes: ["browser", "panel"],
  order: 40,
  mount(host) {
    hardwarePill(host, { icon: "▦", unit: "CPU", label: "Processor: physical and logical cores" }, cpu);
  },
});
