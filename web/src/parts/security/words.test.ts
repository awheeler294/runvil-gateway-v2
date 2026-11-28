// The Security section's words (words.ts; decisions 615, 616, 620 and
// 621), as the owner's approved sketch
// (sketches/settings-secrets-security.html) has them. Node's own test
// runner.

import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";

import {
  DEFAULT_EXPIRY,
  EXPIRY_CHOICES,
  LOCKED_REASON,
  type NamedKeyRow,
  PUBLIC_ADDRESS_LOCKED,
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

test("d621_settings_security_the_public_address_is_locked_with_the_gateways_reason", () => {
  assert.equal(PUBLIC_ADDRESS_LOCKED, true);
  assert.equal(LOCKED_REASON, "The public address is not available yet: it waits for the wrong-key slow-down.");
  // Off: the switch can't be turned on; the reason shows; no warning, no panel line.
  const off = tunnelView(address({}), true);
  assert.deepEqual(off, {
    on: false,
    disabled: true,
    title: LOCKED_REASON,
    waiting: null,
    locked: LOCKED_REASON,
    error: null,
    address: null,
    warning: null,
    panel: null,
  });
  assert.equal(tunnelView(address({ canTurnOn: false }), true).panel, null);
  // The file says on, so the Gateway says why it was not started: shown once, as the error.
  const filed = tunnelView(address({ on: true, error: LOCKED_REASON }), true);
  assert.equal(filed.on, true);
  assert.equal(filed.disabled, false, "turning off still works");
  assert.equal(filed.locked, null);
  assert.equal(filed.error, LOCKED_REASON);
  assert.equal(filed.warning, null);
  // Turning off staged.
  assert.equal(tunnelView(address({ on: true, staged: false }), true).waiting, "Waiting for Apply: turn off.");
  assert.equal(tunnelView(address({ on: true, staged: false }), true).disabled, true);
});

test("s3_21_s20_25_settings_security_the_public_address_once_unlocked", () => {
  const off = tunnelView(address({}), false);
  assert.equal(off.disabled, false);
  assert.equal(off.locked, null);
  assert.equal(off.warning, null);
  const panel = tunnelView(address({ canTurnOn: false }), false);
  assert.equal(panel.disabled, true);
  assert.equal(panel.title, TURN_ON_IN_BROWSER);
  assert.equal(panel.panel, "Turn this on from Settings opened from the tray.");
  const running = tunnelView(address({ on: true, state: "running", address: "https://x.trycloudflare.com" }), false);
  assert.equal(running.warning, TUNNEL_WARNING);
  assert.equal(running.address, "https://x.trycloudflare.com");
  assert.equal(tunnelView(address({ staged: true }), false).waiting, "Waiting for Apply: turn on.");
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
