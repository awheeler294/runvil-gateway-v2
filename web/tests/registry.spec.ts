// The page's registries at run time (PLAN-MVP2.md, "Page side"): a second
// screen at an address already signed up is refused (the static check in
// `cargo xtask web-check` finds the same in the source), and each screen's
// and part's `modes` decide where it shows. These run the page's own
// registry code in Node.js; nothing here needs a browser or a Gateway.

import { expect, test } from "@playwright/test";

import { type Part, type Screen, partsFor, registerPart, registerScreen, screensFor } from "../src/core/registry.ts";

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
  expect(() => registerScreen(screen("#/first", ["panel"]))).toThrow("the screen address #/first is signed up twice");
  for (const bad of ["", "#local", "#/", "#/Upper", "#/a//b", "#/a b"]) {
    expect(() => registerScreen(screen(bad, ["browser"])), bad).toThrow("is not of the form #/name");
  }
  expect(screensFor("browser").map((one) => one.hash)).toEqual(["#/first", "#/browser-only"]);
  expect(screensFor("panel").map((one) => one.hash)).toEqual(["#/first"]);

  const late = part(30, ["browser", "panel"]);
  const early = part(10, ["panel"]);
  const unordered = { slot: "titlebar.right", modes: ["browser"], mount: draw } satisfies Part;
  registerPart(late);
  registerPart(early);
  registerPart(unordered);
  registerPart({ slot: "screen.top", modes: ["browser", "panel"], mount: draw });
  expect(partsFor("titlebar.right", "panel")).toEqual([early, late]);
  expect(partsFor("titlebar.right", "browser")).toEqual([unordered, late]);
  expect(partsFor("screen.top", "panel")).toHaveLength(1);
});
