// Draws the Discover screen (S-20.15 to S-20.18): the search box, the
// format box, the sort menu, "Fits my machine" and the type chips above;
// the results on the left (about 38 % of the width) and the selected repo
// on the right, as the owner's design lays them out. Everything comes from
// the Gateway (Hugging Face only through its routes, S-20.5) and is set as
// text; the screen gives back the stop the router calls when it is left.

import { type PathOf, envelopeMessage, jsonOf, parsed, report, send, unreadable } from "../../core/api.ts";
import { element } from "../../core/frame.ts";
import type { Stop } from "../../core/store.ts";
import { downloads } from "../../services/downloads.ts";
import { library } from "../../services/library.ts";
import { diskFree, memory } from "../../services/system.ts";
import { type Discover, type SearchAnswer, openDiscover } from "./controller.ts";
import { drawDetails } from "./draw-details.ts";
import { drawList } from "./draw-list.ts";
import { ALL, CHIPS, SORTS } from "./search.ts";
import { makeCleanup } from "../../core/cleanup.ts";

import "./discover.css";
import "./card.css";

/** The format box's note (S-20.15). */
const ONLY_GGUF = "Only GGUF runs on the Gateway today";

/** A call whose failure only changes what the screen shows; no answer and 401 are still read (S-20.3, S-20.6). */
async function quiet(path: PathOf<"GET">, signal?: AbortSignal): Promise<unknown> {
  const answer = await send("GET", path, null, signal);
  if (answer !== undefined && (answer.status === 0 || answer.status === 401)) {
    report(answer);
    return undefined;
  }
  return jsonOf(answer);
}

/** A search: its JSON, or the message the list shows in place of results (S-20.15). */
async function search(path: PathOf<"GET">, signal: AbortSignal): Promise<SearchAnswer> {
  const answer = await send("GET", path, null, signal);
  if (answer === undefined || answer.status === 0 || answer.status === 401) {
    report(answer);
    return { ok: false, message: null };
  }
  const value = jsonOf(answer);
  if (value !== undefined) {
    return { ok: true, value };
  }
  return { ok: false, message: envelopeMessage(parsed(answer.body)) ?? unreadable(answer.status) };
}

/** A model card: its Markdown, or `null` when there is none to show; no answer and 401 are still read (S-20.3, S-20.6, S-20.16). */
async function readme(path: PathOf<"GET">): Promise<string | null> {
  const answer = await send("GET", path, null);
  if (answer !== undefined && (answer.status === 0 || answer.status === 401)) {
    report(answer);
    return null;
  }
  return answer?.status === 200 ? answer.body : null;
}

/** A repo's route under `/admin/hf/model/`. */
const repoPath = (owner: string, name: string): `/admin/hf/model/${string}/${string}` =>
  `/admin/hf/model/${encodeURIComponent(owner)}/${encodeURIComponent(name)}`;

/** A `<select>` of `options`. */
function select(className: string, label: string, options: readonly { label: string; value: string; disabled?: boolean }[]): HTMLSelectElement {
  const made = element("select", className);
  made.setAttribute("aria-label", label);
  for (const option of options) {
    const item = element("option", "", option.label);
    item.value = option.value;
    item.disabled = option.disabled === true;
    made.append(item);
  }
  return made;
}

/** Draws the controls into `host`; gives what shows a view's choices. */
function controls(host: HTMLElement, act: () => Discover | undefined): (view: { sort: string; chips: readonly string[]; fitsOnly: boolean }) => void {
  const top = element("div", "rv-disc-top");
  const box = element("label", "rv-disc-search");
  const input = element("input", "");
  input.type = "search";
  input.placeholder = "Search models, or paste a Hugging Face URL or user/repo";
  input.setAttribute("aria-label", "Search Hugging Face");
  input.autocomplete = "off";
  input.addEventListener("input", () => act()?.type(input.value));
  box.append(input);
  top.append(box);
  const sub = element("div", "rv-disc-sub");
  const format = select("rv-disc-select rv-disc-format", "Format", [
    { label: "GGUF", value: "gguf" },
    { label: "MLX", value: "mlx", disabled: true },
    { label: "ONNX", value: "onnx", disabled: true },
    { label: "Safetensors", value: "safetensors", disabled: true },
  ]);
  format.title = ONLY_GGUF;
  const sort = select("rv-disc-select rv-disc-sort", "Sort", SORTS);
  sort.addEventListener("change", () => act()?.sort(sort.value));
  const fits = element("button", "rv-disc-fits", "Fits my machine");
  fits.type = "button";
  fits.title = "Hide models too large for this machine";
  fits.addEventListener("click", () => act()?.fits());
  const chips = element("div", "rv-disc-chips");
  chips.setAttribute("role", "group");
  chips.setAttribute("aria-label", "Types");
  const buttons = new Map<string, HTMLButtonElement>();
  for (const label of [ALL, ...CHIPS.map((chip) => chip.label)]) {
    const chip = element("button", "rv-disc-chip", label);
    chip.type = "button";
    chip.addEventListener("click", () => act()?.chip(label));
    buttons.set(label, chip);
    chips.append(chip);
  }
  sub.append(format, sort, fits, chips);
  host.append(top, sub);
  return (view) => {
    sort.value = view.sort;
    fits.classList.toggle("rv-on", view.fitsOnly);
    fits.setAttribute("aria-pressed", String(view.fitsOnly));
    for (const [label, chip] of buttons) {
      const on = label === ALL ? view.chips.length === 0 : view.chips.includes(label);
      chip.classList.toggle("rv-on", on);
      chip.setAttribute("aria-pressed", String(on));
    }
  };
}

/** Draws the screen into `host`; gives what closes it. */
export function draw(host: HTMLElement): Stop {
  const top = element("div", "rv-disc-controls");
  const list = element("div", "rv-disc-list");
  list.setAttribute("aria-label", "Hugging Face models");
  const details = element("div", "rv-disc-details");
  const split = element("div", "rv-disc-split");
  split.append(list, details);
  host.append(top, split);

  let screen: Discover | undefined;
  const showControls = controls(top, () => screen);
  const showList = drawList(list, (id) => screen?.choose(id));
  const showDetails = drawDetails(details, {
    download: (source) => screen?.download(source),
    cancel: (id) => screen?.cancel(id),
  });
  screen = openDiscover(
    {
      library,
      memory,
      diskFree,
      downloads,
      start: (source) => void downloads.start(source),
      cancel: (id) => void downloads.cancel(id),
      search,
      model: (owner, name, signal) => quiet(repoPath(owner, name), signal),
      versions: (owner, name) => quiet(`${repoPath(owner, name)}/versions`),
      readme: (owner, name) => readme(`${repoPath(owner, name)}/readme`),
      later(run, ms) {
        const timer = setTimeout(run, ms);
        return () => clearTimeout(timer);
      },
    },
    (view) => {
      showControls(view);
      showList(view);
      showDetails.show(view.details);
    },
  );
  const cleanup = makeCleanup();
  cleanup.add(showDetails.stop);
  cleanup.add(() => screen?.stop());
  return cleanup.run;
}
