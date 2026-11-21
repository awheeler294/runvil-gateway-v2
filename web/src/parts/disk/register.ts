// The free-disk pill (S-20.8): the free space of `disk` from
// `GET /admin/system` (S-12.10), given in GB (10⁹ bytes) and shown in GiB.

import { amount, field, gib, hardwarePill } from "../../core/pill.ts";
import { registerPart } from "../../core/registry.ts";
import type { Disk, SystemReport } from "../../types/api.ts";

/** The pill's text for an answer, or `undefined` when it leaves it out. */
function disk(system: unknown): string | undefined {
  const free = amount(field<Disk>(field<SystemReport>(system, "disk"), "free_gb"));
  return free === undefined ? undefined : gib(free * 1e9);
}

registerPart({
  slot: "titlebar.right",
  modes: ["browser", "panel"],
  order: 30,
  mount(host) {
    hardwarePill(host, { icon: "◔", unit: "free", label: "Free disk space for the Gateway's folders" }, disk);
  },
});
