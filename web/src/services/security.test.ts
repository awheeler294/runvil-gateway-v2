// The Security screen's parts behind the scenes (security.ts; S-3.19,
// S-3.21, S-3.16, E-1.17, S-20.29): the allowed websites in effect and
// staged, an origin checked with the Gateway's own words, the public
// address's state, address and error and turning it on or off staged, and
// the named keys listed, made and revoked, a new key handed to the caller
// once and kept nowhere. Node's own test runner.

import assert from "node:assert/strict";
import { readFileSync } from "node:fs";
import { test } from "node:test";

import { LOCKED_REASON, PUBLIC_ADDRESS_LOCKED, type SecurityDeps, isOrigin, originProblem, readNamedKeys, readSecurity, securityService } from "./security.ts";

type Answer = NonNullable<Awaited<ReturnType<SecurityDeps["send"]>>>;

function json(status: number, body: unknown): Answer {
  return { status, body: JSON.stringify(body), contentType: "application/json" };
}

test("s3_19_an_origin_is_checked_as_the_gateway_checks_it_with_its_words", () => {
  for (const good of [
    "http://localhost:5173",
    "https://app.example.com",
    "http://127.0.0.1",
    "http://[::1]:8080",
    "https://[::1]",
    "http://a-b.c:1",
    "http://a:65535",
    "http://a:+80",
  ]) {
    assert.equal(isOrigin(good), true, good);
    assert.equal(originProblem(good), null, good);
  }
  for (const bad of [
    "*",
    "",
    "example.com",
    "ftp://a.com",
    "http://",
    "https://a.com/",
    "https://a.com/app",
    "http://a.com:0",
    "http://a.com:65536",
    "http://a.com:",
    "http://a.com:x",
    "http://a b",
    "http://user@a.com",
    "http://::1",
    "http://a.com?x",
    " http://a.com",
  ]) {
    assert.equal(isOrigin(bad), false, bad);
  }
  assert.equal(
    originProblem("example.com/app"),
    'server.cors_origins: "example.com/app" is not a website origin (scheme://host[:port], no path; "*" is not allowed)',
  );
});

const CONFIG = {
  revision: "r1",
  config: {},
  settings: {
    "server.cors_origins": { default: [], source: "file", applies: "apply", changeable: true, value: ["http://localhost:5173", 3] },
    "server.public_tunnel": {
      default: false,
      source: "file",
      applies: "apply",
      changeable: true,
      value: true,
      state: "running",
      address: "https://quiet-lamp.trycloudflare.com",
      error: null,
    },
  },
};

test("s3_19_s3_21_the_websites_and_the_public_address_are_read_in_effect_and_staged", () => {
  assert.deepEqual(readSecurity(CONFIG, { pending: false, config: null, revision: "r1" }, "browser"), {
    origins: ["http://localhost:5173"],
    stagedOrigins: null,
    publicAddress: { on: true, staged: null, state: "running", address: "https://quiet-lamp.trycloudflare.com", error: null, canTurnOn: true },
  });
  const pending = { pending: true, config: { server: { cors_origins: ["https://a.com"], public_tunnel: false } }, revision: "r2" };
  const staged = readSecurity(CONFIG, pending, "panel");
  assert.deepEqual(staged.stagedOrigins, ["https://a.com"]);
  assert.equal(staged.publicAddress.staged, false);
  assert.equal(staged.publicAddress.canTurnOn, false, "in Workshop's panel it is never turned on (S-3.21)");
  assert.deepEqual(readSecurity(CONFIG, { pending: true, config: {} }, "browser").stagedOrigins, [], "a staged edit without the list: none");
  const failed = {
    settings: { "server.public_tunnel": { value: true, state: "failed", address: "https://x.trycloudflare.com", error: "cloudflared ended" } },
  };
  assert.deepEqual(readSecurity(failed, undefined, "browser").publicAddress, {
    on: true,
    staged: null,
    state: "failed",
    address: null,
    error: "cloudflared ended",
    canTurnOn: true,
  });
  // Locked (decision 621, 18.8): gateway.toml says on, it was not started; the Gateway says why while `off`.
  const locked = "The public address is not available yet: it waits for the wrong-key slow-down.";
  const filed = { settings: { "server.public_tunnel": { value: true, state: "off", error: locked } } };
  assert.equal(readSecurity(filed, undefined, "browser").publicAddress.error, locked, "the reason while off");
  for (const bad of [undefined, null, 3, {}, { settings: { "server.public_tunnel": { state: "odd", value: "yes" } } }]) {
    assert.deepEqual(readSecurity(bad, bad, "browser"), {
      origins: [],
      stagedOrigins: null,
      publicAddress: { on: false, staged: null, state: "off", address: null, error: null, canTurnOn: true },
    });
  }
});

function fake(mode: "browser" | "panel" = "browser", locked = false) {
  const reads: unknown[] = [];
  const asks: { path: string; fresh: boolean }[] = [];
  const sent: { method: string; path: string; body: string | null }[] = [];
  const answers: (Answer | undefined)[] = [];
  const reported: (Answer | undefined)[] = [];
  const current: unknown[] = [];
  const stagings: { path: readonly string[]; next: unknown }[] = [];
  const deps: SecurityDeps = {
    ask(path, fresh) {
      asks.push({ path, fresh });
      return Promise.resolve(reads.shift());
    },
    send(method, path, body) {
      sent.push({ method, path, body });
      return Promise.resolve(answers.shift());
    },
    report(answer) {
      reported.push(answer);
      return undefined;
    },
    stageSetting(path, change) {
      const next = change(current.shift());
      stagings.push({ path, next });
      return Promise.resolve(next === undefined ? { kind: "unchanged" } : { kind: "staged" });
    },
    mode: () => mode,
    locked: () => locked,
  };
  return { deps, service: securityService(deps), reads, asks, sent, answers, reported, current, stagings };
}

test("s3_19_s20_21_adding_and_removing_a_website_is_staged_on_the_list_being_edited", async () => {
  const f = fake();
  f.current.push(["http://localhost:5173"]);
  assert.deepEqual(await f.service.addOrigin("  https://app.example.com "), { kind: "staged" });
  assert.deepEqual(f.stagings[0], { path: ["server", "cors_origins"], next: ["http://localhost:5173", "https://app.example.com"] });
  f.current.push(undefined);
  await f.service.addOrigin("https://a.com");
  assert.deepEqual(f.stagings[1]?.next, ["https://a.com"], "no list written yet");
  f.current.push(["https://A.com"]);
  assert.deepEqual(await f.service.addOrigin("https://a.com"), { kind: "unchanged" }, "already listed (letter case ignored)");
  assert.deepEqual(await f.service.addOrigin("example.com/app"), {
    kind: "invalid",
    message: 'server.cors_origins: "example.com/app" is not a website origin (scheme://host[:port], no path; "*" is not allowed)',
  });
  assert.equal(f.stagings.length, 3, "a bad origin is never sent");
  f.current.push(["https://a.com", "https://b.com"]);
  assert.deepEqual(await f.service.removeOrigin("https://a.com"), { kind: "staged" });
  assert.deepEqual(f.stagings[3]?.next, ["https://b.com"]);
  f.current.push(["https://b.com"]);
  assert.deepEqual(await f.service.removeOrigin("https://a.com"), { kind: "unchanged" });
});

test("s3_21_turning_the_public_address_on_or_off_is_staged", async () => {
  const f = fake();
  f.current.push(undefined, false, true, true);
  assert.deepEqual(await f.service.setPublicAddress(true), { kind: "staged" });
  assert.deepEqual(await f.service.setPublicAddress(false), { kind: "unchanged" });
  assert.deepEqual(await f.service.setPublicAddress(true), { kind: "unchanged" });
  assert.deepEqual(await f.service.setPublicAddress(false), { kind: "staged" });
  assert.deepEqual(
    f.stagings.map((one) => [one.path, one.next]),
    [[["server", "public_tunnel"], true], [["server", "public_tunnel"], undefined], [["server", "public_tunnel"], undefined], [["server", "public_tunnel"], false]],
  );
});

test("s3_21_s20_25_in_workshops_panel_turning_it_on_is_refused_here_and_nothing_is_sent", async () => {
  const f = fake("panel");
  assert.deepEqual(await f.service.setPublicAddress(true), { kind: "panel", message: "Turn this on from Settings opened from the tray." });
  assert.deepEqual(f.stagings, [], "nothing staged or sent");
  f.current.push(true);
  assert.deepEqual(await f.service.setPublicAddress(false), { kind: "staged" }, "turning it off still works there");
  assert.deepEqual(f.stagings, [{ path: ["server", "public_tunnel"], next: false }]);
});

test("d621_while_locked_turning_the_public_address_on_is_refused_here_and_nothing_is_sent", async () => {
  const words = "The public address is not available yet: it waits for the wrong-key slow-down.";
  assert.equal(PUBLIC_ADDRESS_LOCKED, true, "locked until the wrong-key slow-down (19.1)");
  assert.equal(LOCKED_REASON, words);
  for (const mode of ["browser", "panel"] as const) {
    const f = fake(mode, true);
    assert.deepEqual(await f.service.setPublicAddress(true), { kind: "locked", message: words });
    assert.deepEqual(f.stagings, [], "nothing staged or sent");
    assert.deepEqual(f.sent, []);
    f.current.push(true);
    assert.deepEqual(await f.service.setPublicAddress(false), { kind: "staged" }, "turning it off still works");
    assert.deepEqual(f.stagings, [{ path: ["server", "public_tunnel"], next: false }]);
  }
});

test("s3_19_s3_21_load_reads_the_settings_and_the_staged_edit", async () => {
  const f = fake("panel");
  f.reads.push(CONFIG, { pending: false });
  const read = await f.service.load();
  assert.deepEqual(f.asks.map((one) => one.path), ["/admin/config", "/admin/config-pending"]);
  assert.equal(read.publicAddress.canTurnOn, false);
});

const ROW = {
  id: "3fa9c1d27b6e8a04",
  name: "Harness",
  hint: "rvgw-…4e1a",
  created_at: "2026-11-20T09:14:00Z",
  expires_at: "2027-02-18T00:00:00Z",
  expired: false,
  scope: "stage",
  last_used_at: null,
};

const READ_ROW = {
  id: "3fa9c1d27b6e8a04",
  name: "Harness",
  hint: "rvgw-…4e1a",
  scope: "stage",
  createdAt: "2026-11-20T09:14:00Z",
  expiresAt: "2027-02-18T00:00:00Z",
  expired: false,
  lastUsedAt: null,
};

test("s3_16_e1_17_the_named_keys_are_read_field_by_field", async () => {
  assert.deepEqual(readNamedKeys({ keys: [ROW, null, { id: "" }, { id: "b", scope: "odd", expired: "yes", last_used_at: "2026-11-28T10:00:00Z" }] }), [
    READ_ROW,
    { id: "b", name: "", hint: "", scope: "admin", createdAt: "", expiresAt: null, expired: false, lastUsedAt: "2026-11-28T10:00:00Z" },
  ]);
  for (const bad of [undefined, null, {}, { keys: {} }]) {
    assert.equal(readNamedKeys(bad), undefined);
  }
  const f = fake();
  f.reads.push({ keys: [ROW] });
  assert.deepEqual(await f.service.listKeys(), [READ_ROW]);
  assert.deepEqual(f.asks, [{ path: "/admin/api-keys", fresh: true }], "always afresh: a key made or revoked shows at once");
  f.reads.push(undefined);
  assert.equal(await f.service.listKeys(), undefined);
});

const NEW_KEY = "rvgw-0123456789abcdef0123456789abcdef0123456789abcdef";

test("s3_16_e1_17_a_key_is_made_and_handed_over_once_and_revoked", async () => {
  const f = fake();
  f.answers.push(json(201, { ...ROW, key: NEW_KEY, last_used_at: undefined, expired: undefined }));
  const made = await f.service.createKey({ name: "Harness", scope: "stage", expiresAt: "2027-02-18T00:00:00Z" });
  assert.deepEqual(made, { kind: "created", key: NEW_KEY, row: READ_ROW });
  assert.deepEqual(f.sent, [{ method: "POST", path: "/admin/api-keys", body: JSON.stringify({ name: "Harness", scope: "stage", expires_at: "2027-02-18T00:00:00Z" }) }]);
  f.answers.push(json(200, { revoked: "a b" }));
  assert.deepEqual(await f.service.revokeKey("a b"), { kind: "revoked" });
  assert.deepEqual(f.sent[1], { method: "DELETE", path: "/admin/api-keys/a%20b", body: null });
  const missing = { error: { message: "No API key a b.", type: "invalid_request_error", code: "api_key_not_found" } };
  f.answers.push(json(404, missing));
  assert.deepEqual(await f.service.revokeKey("a b"), { kind: "refused", refusal: { status: 404, code: "api_key_not_found", message: "No API key a b.", problems: [] } });
  const blank = { error: { message: "name must not be blank", type: "invalid_request_error", code: "malformed_request", errors: [{ pointer: "/name", message: "blank" }] } };
  f.answers.push(json(400, blank));
  const refused = await f.service.createKey({ name: " ", scope: "read", expiresAt: null });
  assert.equal(refused.kind, "refused");
  f.answers.push({ status: 0, body: "", contentType: null });
  assert.deepEqual(await f.service.createKey({ name: "x", scope: "admin", expiresAt: null }), { kind: "failed" });
  assert.equal(f.reported.length, 1, "no answer: shown as S-20.6 says");
});

test("s20_29_s3_16_a_new_key_is_kept_nowhere_never_shown_stored_logged_or_in_an_address", async () => {
  const touched: string[] = [];
  const names = ["localStorage", "sessionStorage", "indexedDB", "document"];
  const saved = names.map((name) => Object.getOwnPropertyDescriptor(globalThis, name));
  const spy = new Proxy({}, { get: (_, key) => (...args: unknown[]) => touched.push(`${String(key)} ${JSON.stringify(args)}`), set: (_, key, value) => touched.push(`${String(key)}=${String(value)}`) > 0 });
  for (const name of names) {
    Object.defineProperty(globalThis, name, { value: spy, configurable: true, writable: true });
  }
  const levels = ["log", "info", "warn", "error", "debug"] as const;
  const kept = levels.map((level) => console[level]);
  for (const level of levels) {
    console[level] = (...args: unknown[]) => touched.push(`console.${level} ${JSON.stringify(args)}`);
  }
  try {
    const f = fake();
    f.answers.push(json(201, { ...ROW, key: NEW_KEY }));
    const made = await f.service.createKey({ name: "Harness", scope: "stage", expiresAt: null });
    assert.equal(made.kind === "created" && made.key === NEW_KEY, true);
    // An answer this page can't read (no id) is never shown: it may hold the key.
    f.answers.push(json(201, { key: NEW_KEY }));
    assert.deepEqual(await f.service.createKey({ name: "x", scope: "read", expiresAt: null }), { kind: "failed" });
    assert.equal(JSON.stringify(f.reported).includes(NEW_KEY), false, "the reason shown never holds the key");
    assert.equal(f.reported.length, 1);
    f.reads.push({ keys: [ROW] }, CONFIG, { pending: false });
    const after = [await f.service.listKeys(), await f.service.load()];
    assert.equal(JSON.stringify(after).includes(NEW_KEY), false, "nothing read afterwards holds it");
    assert.equal(f.sent.some((one) => one.path.includes(NEW_KEY)), false);
    assert.deepEqual(touched, [], "no storage, cookie or log is touched");
    for (const [key, value] of Object.entries(f.service)) {
      assert.equal(typeof value, "function", `${key}: the service holds only its calls, no state`);
    }
  } finally {
    levels.forEach((level, i) => {
      console[level] = kept[i] as (typeof console)[typeof level];
    });
    names.forEach((name, i) => {
      const descriptor = saved[i];
      if (descriptor === undefined) {
        Reflect.deleteProperty(globalThis, name);
      } else {
        Object.defineProperty(globalThis, name, descriptor);
      }
    });
  }
});

test("s20_29_the_service_never_names_the_browsers_storage_the_address_or_the_log", () => {
  const source = readFileSync(new URL("./security.ts", import.meta.url), "utf8");
  for (const word of ["localStorage", "sessionStorage", "indexedDB", "cookie", "console.", "location", "history."]) {
    assert.equal(source.includes(word), false, word);
  }
});
