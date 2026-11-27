// Staging the whole settings (stage-settings.ts; S-20.21, E-1.1, E-1.2):
// the change made on the staged edit when there is one, else on the
// settings in effect; the whole document sent back with the revision of
// the first read (`GET /admin/config-pending`), so an edit staged by
// someone else meanwhile is refused (412), never overwritten; only the
// value changed is rewritten, every other byte goes back as read (saved
// keys "***", `${NAME}` references, hidden header values, `1.0`, integers
// past 2^53); a 412 read again and said in S-20.21's words; a refusal
// given back; nothing sent when nothing changed. Node's own test runner.

import assert from "node:assert/strict";
import { test } from "node:test";

import { CONFIG, PENDING, STALE, type StageSettingsDeps, setAt, settingsStager } from "./stage-settings.ts";

type Answer = NonNullable<Awaited<ReturnType<StageSettingsDeps["send"]>>>;

function json(status: number, body: unknown): Answer {
  return { status, body: JSON.stringify(body), contentType: "application/json" };
}

function raw(status: number, body: string): Answer {
  return { status, body, contentType: "application/json" };
}

/** A document with a saved key, a reference, a hidden header and folders. */
const SAVED = {
  "config-version": 0,
  server: { api_key: "***", trust_loopback: true },
  local: { max_loaded_models: 2, scan_dirs: ["D:\\Models", { path: "E:\\More models", subfolders: true }] },
  hf: { token: "${HF_TOKEN_FOR_RUNVIL}" },
  endpoint: [
    {
      id: "openai",
      protocol: "openai",
      base_url: "https://api.openai.com/v1",
      api_key: "***",
      headers: { "X-Api-Key": "***", "X-Ref": "${HEADER_KEY}", "X-Blank": "" },
    },
  ],
};

const SCAN_DIRS = ["local", "scan_dirs"] as const;

interface Sent {
  method: string;
  path: string;
  body: string | null;
}

function fake(answers: Record<string, Answer | undefined>) {
  const sent: Sent[] = [];
  const events: string[] = [];
  const deps: StageSettingsDeps = {
    send(method, path, body) {
      sent.push({ method, path, body });
      const key = `${method} ${path.split("?")[0] ?? ""}`;
      return Promise.resolve(answers[key]);
    },
    report(answer) {
      if (answer === undefined || answer.status < 200 || answer.status >= 300) {
        events.push("reported");
        return undefined;
      }
      return JSON.parse(answer.body) as unknown;
    },
    staged() {
      events.push("staged");
    },
    stale() {
      events.push("stale");
    },
    unreadable() {
      events.push("unreadable");
    },
  };
  return { sent, events, stager: settingsStager(deps) };
}

/** Adds a folder to the list given. */
function addFolder(current: unknown): unknown {
  return [...(Array.isArray(current) ? current : []), "F:\\New"];
}

test("s20_21_staging_builds_on_what_is_staged", async () => {
  const staged = { ...SAVED, local: { ...SAVED.local, max_loaded_models: 3 } };
  const { sent, events, stager } = fake({
    [`GET ${PENDING}`]: json(200, { pending: true, config: staged, changes: [], revision: "r7" }),
    [`PUT ${CONFIG}`]: json(200, { staged: [], revision: "r8" }),
  });
  assert.deepEqual(await stager.stage(SCAN_DIRS, addFolder), { kind: "staged" });
  assert.deepEqual(
    sent.map((one) => `${one.method} ${one.path}`),
    [`GET ${PENDING}`, `PUT ${CONFIG}?revision=r7`],
    "the staged edit is built on; the settings in effect are not read",
  );
  const body = JSON.parse(sent[1]?.body ?? "null") as { config: typeof staged };
  assert.equal(body.config.local.max_loaded_models, 3, "the earlier staged change is kept");
  assert.deepEqual(body.config.local.scan_dirs, [...SAVED.local.scan_dirs, "F:\\New"]);
  assert.deepEqual(events, ["staged"]);
});

test("s20_21_with_nothing_staged_the_settings_in_effect_are_built_on", async () => {
  const { sent, stager } = fake({
    [`GET ${PENDING}`]: json(200, { pending: false, config: null, changes: [], revision: "r3" }),
    [`GET ${CONFIG}`]: json(200, { config: SAVED, settings: {}, revision: "r3" }),
    [`PUT ${CONFIG}`]: json(200, { staged: [], revision: "r4" }),
  });
  assert.deepEqual(await stager.stage(SCAN_DIRS, addFolder), { kind: "staged" });
  assert.deepEqual(
    sent.map((one) => `${one.method} ${one.path}`),
    [`GET ${PENDING}`, `GET ${CONFIG}`, `PUT ${CONFIG}?revision=r3`],
  );
});

test("s20_21_e1_2_the_revision_is_the_first_reads_so_an_edit_staged_meanwhile_is_never_overwritten", async () => {
  // Someone stages an edit between the two reads: the settings read
  // answers with a newer revision. The staging carries the first read's,
  // so the Gateway refuses it (412) instead of overwriting their edit.
  const { sent, stager } = fake({
    [`GET ${PENDING}`]: json(200, { pending: false, config: null, changes: [], revision: "r3" }),
    [`GET ${CONFIG}`]: json(200, { config: SAVED, settings: {}, revision: "r4" }),
    [`PUT ${CONFIG}`]: json(200, { staged: [], revision: "r5" }),
  });
  await stager.stage(SCAN_DIRS, addFolder);
  assert.equal(sent.at(-1)?.path, `${CONFIG}?revision=r3`);
});

test("s20_21_s2_6_a_round_trip_changes_only_the_scan_folders", async () => {
  const { sent, stager } = fake({
    [`GET ${PENDING}`]: json(200, { pending: false, config: null, changes: [], revision: "r1" }),
    [`GET ${CONFIG}`]: json(200, { config: SAVED, settings: {}, revision: "r1" }),
    [`PUT ${CONFIG}`]: json(200, { staged: [], revision: "r2" }),
  });
  await stager.stage(SCAN_DIRS, addFolder);
  const body = JSON.parse(sent.at(-1)?.body ?? "null") as { config: Record<string, unknown> };
  assert.deepEqual(Object.keys(body), ["config"], "only the document is sent");
  const sentConfig = body.config;
  const local = sentConfig["local"] as Record<string, unknown>;
  assert.deepEqual(local["scan_dirs"], [...SAVED.local.scan_dirs, "F:\\New"]);
  // Everything but the folders is exactly as read: the saved keys "***",
  // the reference, the hidden header and the plain one, in their order.
  const without = { ...sentConfig, local: { ...local, scan_dirs: SAVED.local.scan_dirs } };
  assert.equal(JSON.stringify(without), JSON.stringify(SAVED));
  assert.equal((sentConfig["server"] as Record<string, unknown>)["api_key"], "***");
  assert.equal((sentConfig["hf"] as Record<string, unknown>)["token"], "${HF_TOKEN_FOR_RUNVIL}");
  const endpoint = (sentConfig["endpoint"] as Record<string, unknown>[])[0];
  assert.deepEqual(endpoint?.["headers"], { "X-Api-Key": "***", "X-Ref": "${HEADER_KEY}", "X-Blank": "" });
  assert.equal(endpoint?.["api_key"], "***");
});

test("s20_21_every_other_value_goes_back_byte_for_byte", async () => {
  // `1.0` would come back as `1` and a big integer would lose digits if
  // the document went through JSON.parse and JSON.stringify.
  const config =
    '{ "config-version": 0,\n  "server": { "api_key": "***" },\n  "local": { "default_temperature": 1.0, "scan_dirs": [ "D:\\\\Models" ], "seed": 12345678901234567890 },\n' +
    '  "hf": { "token": "${HF_TOKEN_FOR_RUNVIL}" }, "endpoint": [ { "id": "e", "headers": { "X-Key": "***", "X-Ref": "${HEADER_KEY}" } } ], "ratio": 2.50 }';
  const { sent, stager } = fake({
    [`GET ${PENDING}`]: json(200, { pending: false, config: null, changes: [], revision: "r1" }),
    [`GET ${CONFIG}`]: raw(200, `{"config": ${config}, "settings": {}, "revision": "r1"}`),
    [`PUT ${CONFIG}`]: json(200, { staged: [], revision: "r2" }),
  });
  assert.deepEqual(await stager.stage(SCAN_DIRS, addFolder), { kind: "staged" });
  const expected = config.replace('[ "D:\\\\Models" ]', '["D:\\\\Models","F:\\\\New"]');
  assert.equal(sent.at(-1)?.body, `{"config":${expected}}`);
  assert.match(sent.at(-1)?.body ?? "", /"default_temperature": 1\.0,/);
  assert.match(sent.at(-1)?.body ?? "", /"seed": 12345678901234567890 /);
});

test("s20_21_a_value_not_written_yet_is_added_and_nothing_else_moves", () => {
  assert.equal(setAt('{"a": 1.0}', ["local", "scan_dirs"], '["X"]'), '{"a": 1.0,"local":{"scan_dirs":["X"]}}');
  assert.equal(setAt('{ }', ["local", "scan_dirs"], "[]"), '{ "local":{"scan_dirs":[]}}');
  assert.equal(setAt('{"local": {"n": 2}}', ["local", "scan_dirs"], '["X"]'), '{"local": {"n": 2,"scan_dirs":["X"]}}');
  assert.equal(setAt('{"local": {}}', ["local", "scan_dirs"], '["X"]'), '{"local": {"scan_dirs":["X"]}}');
  assert.equal(setAt('{"lo\\u0063al": {"scan_dirs": "x"}}', ["local", "scan_dirs"], "[]"), '{"lo\\u0063al": {"scan_dirs": []}}', "a key written with escapes");
  assert.equal(setAt('{"s": "a } \\" {", "local": [1]}', ["local", "scan_dirs"], "[]"), undefined, "not an object on the way: refused");
  for (const broken of ["", "[1]", '{"a": }', '{"a": 1', "{'a': 1}"]) {
    assert.equal(setAt(broken, ["local", "scan_dirs"], "[]"), undefined, broken);
  }
});

test("s20_21_stale_revision_reads_again_and_says_so", async () => {
  const { events, stager } = fake({
    [`GET ${PENDING}`]: json(200, { pending: false, config: null, changes: [], revision: "r1" }),
    [`GET ${CONFIG}`]: json(200, { config: SAVED, revision: "r1" }),
    [`PUT ${CONFIG}`]: json(412, {
      error: { message: "The settings changed since you read them (now at revision r2): read them again and redo the change.", type: "invalid_request_error", code: "config_revision_stale", revision: "r2" },
    }),
  });
  assert.deepEqual(await stager.stage(SCAN_DIRS, addFolder), { kind: "stale", message: STALE });
  assert.equal(STALE, "The settings changed since you opened this. Check your change and save again.");
  assert.deepEqual(events, ["stale"]);
});

test("s20_21_s19_16_a_refusal_is_given_back_with_its_problems", async () => {
  const error = {
    message: "The configuration has 1 problem.",
    type: "invalid_request_error",
    code: "config_write_rejected",
    errors: [{ pointer: "/config/local/scan_dirs/2", message: "local.scan_dirs (F:\\New): Path does not exist" }],
  };
  const { events, stager } = fake({
    [`GET ${PENDING}`]: json(200, { pending: false, config: null, changes: [], revision: "r1" }),
    [`GET ${CONFIG}`]: json(200, { config: SAVED, revision: "r1" }),
    [`PUT ${CONFIG}`]: json(422, { error }),
  });
  assert.deepEqual(await stager.stage(SCAN_DIRS, addFolder), {
    kind: "refused",
    refusal: {
      status: 422,
      code: "config_write_rejected",
      message: "The configuration has 1 problem.",
      problems: [{ pointer: "/config/local/scan_dirs/2", message: "local.scan_dirs (F:\\New): Path does not exist" }],
    },
  });
  assert.deepEqual(events, [], "nothing staged, nothing asked again");
});

test("s20_21_nothing_is_sent_when_nothing_changed_or_nothing_could_be_read", async () => {
  const unchanged = fake({
    [`GET ${PENDING}`]: json(200, { pending: false, config: null, changes: [], revision: "r1" }),
    [`GET ${CONFIG}`]: json(200, { config: SAVED, revision: "r1" }),
  });
  assert.deepEqual(await unchanged.stager.stage(SCAN_DIRS, () => undefined), { kind: "unchanged" });
  assert.equal(unchanged.sent.filter((one) => one.method === "PUT").length, 0);

  // The change is given the value as read.
  let given: unknown;
  await unchanged.stager.stage(SCAN_DIRS, (current) => {
    given = current;
    return undefined;
  });
  assert.deepEqual(given, SAVED.local.scan_dirs);

  const gone = fake({ [`GET ${PENDING}`]: undefined });
  assert.deepEqual(await gone.stager.stage(SCAN_DIRS, addFolder), { kind: "failed" });
  assert.equal(gone.sent.length, 1);

  const noRevision = fake({ [`GET ${PENDING}`]: json(200, { pending: false, changes: [] }) });
  assert.deepEqual(await noRevision.stager.stage(SCAN_DIRS, addFolder), { kind: "failed" });
  assert.deepEqual(noRevision.events, ["unreadable"]);

  for (const config of [{ revision: "r1" }, { config: [], revision: "r1" }, { config: { local: [] }, revision: "r1" }]) {
    const odd = fake({
      [`GET ${PENDING}`]: json(200, { pending: false, changes: [], revision: "r1" }),
      [`GET ${CONFIG}`]: json(200, config),
    });
    assert.deepEqual(await odd.stager.stage(SCAN_DIRS, addFolder), { kind: "failed" }, JSON.stringify(config));
    assert.deepEqual(odd.events, ["unreadable"]);
    assert.equal(odd.sent.filter((one) => one.method === "PUT").length, 0);
  }

  const noAnswer = fake({
    [`GET ${PENDING}`]: json(200, { pending: false, changes: [], revision: "r1" }),
    [`GET ${CONFIG}`]: json(200, { config: SAVED, revision: "r1" }),
    [`PUT ${CONFIG}`]: { status: 0, body: "", contentType: null },
  });
  assert.deepEqual(await noAnswer.stager.stage(SCAN_DIRS, addFolder), { kind: "failed" });
  assert.deepEqual(noAnswer.events, ["reported"]);
});
