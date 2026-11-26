// The connections' store (endpoints.ts, S-20.20, S-20.26, S-16.26 to
// S-16.28): `GET /admin/endpoints` read field by field and asked every 5
// seconds only while watched (decision 454); a connect or a removal staged
// with the revision of the latest read (decision 453), the key only in the
// body; a 412 read again and reported as "changed since you opened this";
// refusals kept with where they point. Node's own test runner.

import assert from "node:assert/strict";
import { test } from "node:test";

import { ENDPOINTS, LIST_EVERY_MS, type EndpointsDeps, endpointsStore, readEndpoints } from "./endpoints.ts";

type Answer = NonNullable<Awaited<ReturnType<EndpointsDeps["send"]>>>;

const JSON_TYPE = "application/json";

function json(status: number, body: unknown): Answer {
  return { status, body: JSON.stringify(body), contentType: JSON_TYPE };
}

const LIST = {
  revision: "r1",
  supported: { anthropic: "anthropic", groq: "openai" },
  endpoints: [
    {
      id: "groq",
      protocol: "openai",
      base_url: "https://api.groq.com/openai/v1",
      status: "set",
      hint: "gsk_…1234",
      models: [{ name: "groq/llama-4", upstream: "llama-4" }],
    },
  ],
};

const GROQ_ROW = {
  id: "groq",
  protocol: "openai",
  baseUrl: "https://api.groq.com/openai/v1",
  status: "set",
  hint: "gsk_…1234",
  models: [{ name: "groq/llama-4", upstream: "llama-4" }],
};

test("s20_26_s16_26_the_connections_are_read_field_by_field", () => {
  assert.deepEqual(readEndpoints(LIST), {
    known: true,
    revision: "r1",
    supported: { anthropic: "anthropic", groq: "openai" },
    rows: [GROQ_ROW],
  });
  for (const bad of [undefined, null, 3, [], {}, { endpoints: {} }, { endpoints: "x" }]) {
    assert.equal(readEndpoints(bad), undefined, JSON.stringify(bad));
  }
  assert.deepEqual(
    readEndpoints({
      supported: { a: "openai", b: 3 },
      endpoints: [
        null,
        { id: "" },
        { id: 7 },
        { id: "odd", protocol: 1, base_url: null, status: "weird", hint: 5, models: [null, { name: "x" }, { name: 3, upstream: "y" }] },
      ],
    }),
    {
      known: true,
      revision: null,
      supported: { a: "openai" },
      rows: [{ id: "odd", protocol: "", baseUrl: "", status: "missing", hint: null, models: [{ name: "x", upstream: "" }] }],
    },
  );
});

/** A store on fake timers and a fake Gateway. */
function fake() {
  const timers = new Map<number, () => Promise<void>>();
  let next = 0;
  const lists: unknown[] = [];
  const asked: boolean[] = [];
  const answers: (Answer | undefined)[] = [];
  const sent: { method: string; path: string; body: string | null }[] = [];
  const reported: (Answer | undefined)[] = [];
  const told: string[] = [];
  const deps: EndpointsDeps = {
    ask(fresh) {
      asked.push(fresh);
      return Promise.resolve(lists.shift());
    },
    send(method, path, body) {
      sent.push({ method, path, body });
      return Promise.resolve(answers.shift());
    },
    report(answer) {
      reported.push(answer);
      return undefined;
    },
    every(intervalMs, task) {
      assert.equal(intervalMs, LIST_EVERY_MS);
      next += 1;
      const id = next;
      timers.set(id, task);
      void task();
      return () => timers.delete(id);
    },
    staged: () => {
      told.push("staged");
    },
    stale: () => told.push("stale"),
    unreadable: () => told.push("unreadable"),
  };
  return {
    deps,
    store: endpointsStore(deps),
    lists,
    asked,
    answers,
    sent,
    reported,
    told,
    timers: () => timers.size,
    async tick() {
      for (const task of timers.values()) {
        await task();
      }
    },
  };
}

async function settle(): Promise<void> {
  for (let i = 0; i < 8; i += 1) {
    await Promise.resolve();
  }
}

test("s20_26_s20_5_the_connections_are_asked_every_5_seconds_only_while_watched", async () => {
  const f = fake();
  assert.equal(f.timers(), 0);
  f.lists.push(LIST);
  const stop = f.store.watch(() => undefined);
  await settle();
  assert.deepEqual(f.store.now().rows, [GROQ_ROW]);
  f.lists.push({ nothing: true });
  await f.tick();
  assert.deepEqual(f.told, ["unreadable"], "an answer of another shape gets S-20.6's notice");
  assert.deepEqual(f.store.now().rows, [GROQ_ROW], "and the list stays");
  stop();
  assert.equal(f.timers(), 0);
});

test("s20_20_s20_29_a_connect_is_staged_with_the_revision_and_the_key_only_in_the_body", async () => {
  const f = fake();
  f.lists.push(LIST);
  const stop = f.store.watch(() => undefined);
  await settle();
  f.answers.push(json(200, { staged: ["x"], revision: "r2", endpoint: LIST.endpoints[0] }));
  f.lists.push({ ...LIST, revision: "r2" });
  const body = { base_url: "https://api.groq.com/openai/v1", api_key: "gsk_secret", models: ["llama-4"] };
  assert.deepEqual(await f.store.connect("groq", body), { kind: "staged" });
  assert.deepEqual(f.sent, [{ method: "POST", path: "/admin/endpoints/groq?revision=r1", body: JSON.stringify(body) }]);
  assert.equal(f.sent[0]?.path.includes("gsk_secret"), false, "the key is never in an address");
  assert.deepEqual(f.told, ["staged"], "the changes bar asks again");
  assert.deepEqual(f.asked, [false, true], "the connections are read again, afresh");
  assert.equal(f.store.now().revision, "r2");
  stop();
});

test("s20_21_e1_2_a_stale_revision_reads_again_and_says_the_settings_changed", async () => {
  const f = fake();
  f.lists.push(LIST);
  const stop = f.store.watch(() => undefined);
  await settle();
  f.answers.push(
    json(412, {
      error: { message: "The settings changed…", type: "invalid_request_error", code: "config_revision_stale", revision: "r9" },
    }),
  );
  f.lists.push({ ...LIST, revision: "r9" });
  assert.deepEqual(await f.store.connect("groq", { models: ["x"] }), {
    kind: "stale",
    message: "The settings changed since you opened this. Check your change and save again.",
  });
  assert.deepEqual(f.told, ["stale"], "the staged edit and the settings are read again");
  assert.equal(f.store.now().revision, "r9");
  assert.deepEqual(f.reported, [], "nothing else is shown");
  stop();
});

test("s20_20_s16_27_a_refusal_is_kept_with_where_it_points_and_nothing_is_shown_by_the_store", async () => {
  const f = fake();
  f.lists.push(LIST);
  const stop = f.store.watch(() => undefined);
  await settle();
  const refused = {
    error: {
      message: "`groq/x`: context is required (the cloud model sheet gives none for this model)",
      type: "invalid_request_error",
      code: "config_write_rejected",
      errors: [{ pointer: "/models/0", message: "context is required", hint: null }],
    },
  };
  f.answers.push(json(422, refused));
  assert.deepEqual(await f.store.connect("groq", { models: ["x"] }), {
    kind: "refused",
    refusal: {
      status: 422,
      code: "config_write_rejected",
      message: refused.error.message,
      problems: [{ pointer: "/models/0", message: "context is required" }],
    },
  });
  assert.deepEqual(f.told, [], "nothing is staged by a refusal");
  assert.deepEqual(f.reported, []);
  f.answers.push({ status: 0, body: "", contentType: null });
  assert.deepEqual(await f.store.connect("groq", { models: ["x"] }), { kind: "failed" });
  assert.equal(f.reported.length, 1, "no answer is shown as S-20.6 says");
  f.answers.push(undefined);
  assert.deepEqual(await f.store.connect("groq", { models: ["x"] }), { kind: "failed" });
  stop();
});

test("s20_26_s16_28_a_removal_is_staged_with_the_revision_read_first_when_none_is_known", async () => {
  const f = fake();
  f.lists.push(LIST);
  f.answers.push(json(200, { staged: ["x"], revision: "r3", removed: { endpoint: "my id", models: [], aliases: [] } }));
  f.lists.push({ ...LIST, revision: "r3" });
  assert.deepEqual(await f.store.remove("my id"), { kind: "staged" });
  assert.deepEqual(f.asked, [true, true], "read before, and again after");
  assert.deepEqual(f.sent, [{ method: "DELETE", path: "/admin/endpoints/my%20id?revision=r1", body: null }]);
  const blind = fake();
  blind.lists.push(undefined);
  assert.deepEqual(await blind.store.remove("groq"), { kind: "failed" }, "no revision to send: nothing is sent");
  assert.deepEqual(blind.sent, []);
});

test("s20_26_the_route", () => {
  assert.equal(ENDPOINTS, "/admin/endpoints");
});

test("s20_20_d452_staged_is_given_only_once_the_changes_bar_has_read_the_review", async () => {
  const f = fake();
  f.lists.push(LIST);
  let release: () => void = () => undefined;
  const reading = new Promise<void>((resolve) => {
    release = resolve;
  });
  const store = endpointsStore({ ...f.deps, staged: () => reading });
  const stop = store.watch(() => undefined);
  await settle();
  f.answers.push(json(200, { staged: ["x"], revision: "r2" }));
  f.lists.push({ ...LIST, revision: "r2" });
  let done = false;
  const staging = store.connect("groq", { models: ["llama-4"] }).then((outcome) => {
    done = true;
    return outcome;
  });
  await settle();
  assert.equal(done, false, "waits while the review is read (a quick second Add sees the staged edit)");
  release();
  assert.deepEqual(await staging, { kind: "staged" });
  stop();
});
