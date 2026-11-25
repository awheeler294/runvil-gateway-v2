// "← Back" (router.ts, S-20.7, decision 458): on a screen opened from
// others it returns to the screen that opened it, when that is one it may
// be opened from, else to its own default; on a screen with a fixed one,
// always there. Node's own test runner.

import assert from "node:assert/strict";
import { test } from "node:test";

import { backFor, litEntry } from "./router.ts";

const PROVIDERS = {
  hash: "#/providers",
  title: "Add a model",
  back: "#/remote",
  backFrom: ["#/remote", "#/settings/endpoints"],
  modes: ["browser", "panel"] as const,
  render: () => undefined,
};

test("s20_7_back_returns_to_the_screen_that_opened_it", () => {
  assert.equal(backFor(PROVIDERS, "#/settings/endpoints"), "#/settings/endpoints");
  assert.equal(backFor(PROVIDERS, "#/remote"), "#/remote");
  assert.equal(backFor(PROVIDERS, undefined), "#/remote", "opened directly: its default");
  assert.equal(backFor(PROVIDERS, "#/local"), "#/remote", "opened from elsewhere: its default");
  assert.equal(backFor({ back: "#/local" }, "#/settings/endpoints"), "#/local", "a fixed one stays fixed");
  assert.equal(backFor({ backFrom: ["#/remote"] }, "#/remote"), undefined, "a screen with no Back");
  assert.equal(backFor(undefined, "#/remote"), undefined);
});

test("s20_7_the_rail_lights_the_entry_of_the_screen_back_returns_to", () => {
  const entries = ["#/local", "#/remote", "#/settings"];
  assert.equal(litEntry(entries, "#/remote"), "#/remote");
  assert.equal(litEntry(entries, "#/settings/endpoints"), "#/settings");
  assert.equal(litEntry(entries, "#/settingsx"), undefined);
  assert.equal(litEntry(entries, undefined), undefined);
});
