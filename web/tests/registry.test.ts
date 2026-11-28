// The page's registries at run time (PLAN-MVP2.md, "Page side"): a second
// screen at an address already signed up is refused (the static check in
// `cargo xtask web-check` finds the same in the source), and each screen's
// and part's `modes` decide where it shows. These run the page's own
// registry code in Node.js's own test runner (`npm run test:unit`); nothing
// here needs a browser or a Gateway.

import assert from "node:assert/strict";
import { test } from "node:test";

import { type Part, type Screen, menuFor, partsFor, registerPart, registerScreen, screensFor, sectionsFor } from "../src/core/registry.ts";
import { findScreen } from "../src/core/router.ts";

const draw = (): void => {};

function screen(hash: string, modes: Screen["modes"]): Screen {
  return { hash, title: hash, modes, render: draw };
}

function part(order: number, modes: Part["modes"]): Part {
  return { slot: "titlebar.right", modes, order, mount: draw };
}

test("page_registry_refuses_a_second_screen_at_one_address_and_honours_modes", () => {
  registerScreen(screen("#/first", ["browser", "panel"]));
  registerScreen(screen("#/browser-only", ["browser"]));
  assert.throws(() => registerScreen(screen("#/first", ["panel"])), {
    message: /the screen address #\/first is signed up twice/,
  });
  for (const bad of ["", "#local", "#/", "#/Upper", "#/a//b", "#/a b"]) {
    assert.throws(() => registerScreen(screen(bad, ["browser"])), { message: /is not of the form #\/name/ }, bad);
  }
  assert.deepEqual(
    screensFor("browser").map((one) => one.hash),
    ["#/first", "#/browser-only"],
  );
  assert.deepEqual(
    screensFor("panel").map((one) => one.hash),
    ["#/first"],
  );

  const late = part(30, ["browser", "panel"]);
  const early = part(10, ["panel"]);
  const unordered = { slot: "titlebar.right", modes: ["browser"], mount: draw } satisfies Part;
  registerPart(late);
  registerPart(early);
  registerPart(unordered);
  registerPart({ slot: "screen.top", modes: ["browser", "panel"], mount: draw });
  assert.deepEqual(partsFor("titlebar.right", "panel"), [early, late]);
  assert.deepEqual(partsFor("titlebar.right", "browser"), [unordered, late]);
  assert.equal(partsFor("screen.top", "panel").length, 1);
});

test("page_registry_lists_the_settings_sections_by_their_order_and_refuses_a_second_at_one_address", () => {
  const llama = { slot: "settings", key: "engines", label: "Engines", order: 30, modes: ["browser", "panel"], mount: draw } satisfies Part;
  const system = { slot: "settings", key: "system", label: "System", order: 10, modes: ["browser"], mount: draw } satisfies Part;
  registerPart(llama);
  registerPart(system);
  assert.deepEqual(sectionsFor("browser"), [system, llama]);
  assert.deepEqual(sectionsFor("panel"), [llama]);
  assert.equal(partsFor("titlebar.right", "browser").includes(llama as never), false, "a section is no frame part");
  assert.throws(() => registerPart({ ...llama, label: "again" }), { message: /the settings section engines is signed up twice/ });
  for (const bad of ["", "Upper", "a/b", "a b"]) {
    assert.throws(() => registerPart({ ...llama, key: bad }), { message: /is not a plain lower-case name/ }, bad);
  }
});

test("page_router_finds_a_screen_by_its_address_or_a_sub_address_it_answers", () => {
  registerScreen({
    hash: "#/settings",
    title: "Settings",
    modes: ["browser", "panel"],
    subpages: (mode) => (mode === "browser" ? ["one", "two"] : ["one"]),
    render: draw,
  });
  registerScreen(screen("#/local", ["browser", "panel"]));
  const found = (hash: string, mode: "browser" | "panel") => {
    const at = findScreen(hash, mode);
    return [at.screen?.hash, at.hash];
  };
  assert.deepEqual(found("#/settings", "browser"), ["#/settings", "#/settings"]);
  assert.deepEqual(found("#/settings/two", "browser"), ["#/settings", "#/settings/two"]);
  assert.deepEqual(found("#/settings/two", "panel"), ["#/local", "#/local"], "a sub-address not shown in the panel");
  assert.deepEqual(found("#/settings/elsewhere", "browser"), ["#/local", "#/local"]);
  assert.deepEqual(found("#/settings/one/more", "browser"), ["#/local", "#/local"]);
  assert.deepEqual(found("#/nowhere", "panel"), ["#/local", "#/local"]);
});

test("page_registry_lists_the_rail_items_by_their_menu_order", () => {
  // Decision 533: Local, Remote, Profiles, Logs, API, Settings, whatever order they sign up in.
  const item = (hash: string, label: string, order: number, modes: Screen["modes"] = ["browser", "panel"]): Screen => ({
    hash,
    title: label,
    menu: { label, icon: "·", order },
    modes,
    render: draw,
  });
  registerScreen(item("#/rail-api", "API", 50));
  registerScreen(item("#/rail-settings", "Settings", 60));
  registerScreen(item("#/rail-local", "Local", 10));
  registerScreen(item("#/rail-logs", "Logs", 40, ["browser"]));
  registerScreen(item("#/rail-remote", "Remote", 20));
  registerScreen(item("#/rail-profiles", "Profiles", 30));
  assert.deepEqual(
    menuFor("browser").map((one) => one.menu?.label),
    ["Local", "Remote", "Profiles", "Logs", "API", "Settings"],
  );
  assert.deepEqual(
    menuFor("panel").map((one) => one.menu?.label),
    ["Local", "Remote", "Profiles", "API", "Settings"],
    "only the screens with a rail item that show in the mode",
  );
});
