// The Security section's words (words.ts; decisions 615, 616 and 620),
// as the owner's approved sketch
// (sketches/settings-secrets-security.html) has them. Node's own test
// runner.

import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";

import {
  DEFAULT_EXPIRY,
  EXPIRY_CHOICES,
  type NamedKeyRow,
  type PublicAddress,
  TUNNEL_WARNING,
  TURN_ON_IN_BROWSER,
  expiresAt,
  keyCells,
  originChip,
  originRows,
  revokeQuestion,
  scopeWord,
  stateWord,
  tunnelView,
  when,
} from "./words.ts";

function address(more: Partial<PublicAddress>): PublicAddress {
  return { on: false, staged: null, state: "off", address: null, error: null, canTurnOn: true, ...more };
}

test("s3_19_settings_security_lists_websites_in_effect_and_marks_the_staged_ones", () => {
  assert.deepEqual(originRows({ origins: ["https://a.example", "http://localhost:5173"], stagedOrigins: null }), [
    { origin: "https://a.example", mark: null },
    { origin: "http://localhost:5173", mark: null },
  ]);
  assert.deepEqual(originRows({ origins: ["https://a.example", "http://localhost:5173"], stagedOrigins: ["http://localhost:5173", "https://b.example"] }), [
    { origin: "https://a.example", mark: "removed" },
    { origin: "http://localhost:5173", mark: null },
    { origin: "https://b.example", mark: "added" },
  ]);
  assert.deepEqual(originRows({ origins: [], stagedOrigins: [] }), []);
  assert.equal(originChip("added"), "Added, waiting for Apply");
  assert.equal(originChip("removed"), "Removed, waiting for Apply");
  assert.equal(originChip(null), null);
});

test("s3_21_s20_25_settings_security_the_public_address_can_be_turned_on", async () => {
  // The lock of decision 621 is lifted with the wrong-key slow-down (19.1).
  const words = await import("./words.ts");
  assert.equal("PUBLIC_ADDRESS_LOCKED" in words, false);
  assert.equal("LOCKED_REASON" in words, false);
  // Off, in a browser: the switch turns it on; no warning, no panel line.
  assert.deepEqual(tunnelView(address({})), {
    on: false,
    disabled: false,
    title: "",
    waiting: null,
    error: null,
    address: null,
    warning: null,
    panel: null,
  });
  // In Workshop's panel: S-20.25's words, and the switch can't turn it on.
  assert.deepEqual(tunnelView(address({ canTurnOn: false })), {
    on: false,
    disabled: true,
    title: TURN_ON_IN_BROWSER,
    waiting: null,
    error: null,
    address: null,
    warning: null,
    panel: "Turn this on from Settings opened from the tray.",
  });
  // Staged on: waiting for Apply, with the sketch's warning.
  const staged = tunnelView(address({ staged: true }));
  assert.equal(staged.on, true);
  assert.equal(staged.waiting, "Waiting for Apply: turn on.");
  assert.equal(staged.warning, TUNNEL_WARNING);
  // Running: its address and the warning; turning off staged.
  const running = tunnelView(address({ on: true, state: "running", address: "https://x.trycloudflare.com" }));
  assert.equal(running.warning, TUNNEL_WARNING);
  assert.equal(running.address, "https://x.trycloudflare.com");
  assert.equal(running.disabled, false);
  const off = tunnelView(address({ on: true, staged: false }));
  assert.equal(off.waiting, "Waiting for Apply: turn off.");
  assert.equal(off.disabled, false, "turning it on again works in a browser");
  // Failed: the error.
  assert.equal(tunnelView(address({ on: true, state: "failed", error: "cloudflared exited" })).error, "cloudflared exited");
  assert.deepEqual(["off", "starting", "running", "failed"].map((state) => stateWord(state as PublicAddress["state"])), ["Off", "Starting…", "Running", "Failed"]);
});

test("s3_16_e1_17_settings_security_named_keys_words", () => {
  assert.deepEqual([scopeWord("read"), scopeWord("stage"), scopeWord("admin")], ["Read only", "Stage changes", "Full control"]);
  assert.deepEqual(EXPIRY_CHOICES.map(([label]) => label), ["Never", "In 30 days", "In 90 days", "In 1 year"]);
  assert.equal(DEFAULT_EXPIRY, "In 90 days");
  const now = new Date("2026-11-28T05:40:12.345Z");
  assert.equal(expiresAt(null, now), null);
  assert.equal(expiresAt(90, now), "2027-02-26T05:40:12Z");
  assert.equal(expiresAt(365, now), "2027-11-28T05:40:12Z");
  assert.equal(revokeQuestion("Harness"), `Revoke "Harness"? Any program using it stops working at once. This can't be undone; you can make a new key.`);
  assert.match(when("2026-11-20T09:14:00Z"), /^\d{4}-\d{2}-\d{2} \d{2}:\d{2}$/);
  assert.match(when("2027-02-18T00:00:00Z", false), /^\d{4}-\d{2}-\d{2}$/);
  assert.equal(when("someday"), "someday");
  const row: NamedKeyRow = { id: "a", name: "Home", hint: "rvgw-…b7d0", scope: "read", createdAt: "x", expiresAt: null, expired: false, lastUsedAt: null };
  assert.deepEqual(keyCells(row), { name: "Home", hint: "rvgw-…b7d0", scope: "Read only", scopeCode: "read", created: "x", expires: "Never", expired: false, lastUsed: "Never" });
  assert.equal(keyCells({ ...row, expiresAt: "2026-11-01T00:00:00Z", expired: true }).expired, true);
});

test("s20_29_settings_security_the_drawing_never_keeps_a_key_anywhere", () => {
  // The new key lives only in draw.ts's closure and the one element showing it.
  const source = readFileSync(new URL("./draw.ts", import.meta.url), "utf8");
  for (const word of ["localStorage", "sessionStorage", "indexedDB", "cookie", "console.", "location", "history."]) {
    assert.equal(source.includes(word), false, word);
  }
});
