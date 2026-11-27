// Reading the Gateway's API description (api-docs.ts, E-2.4, E-2.2): the
// routes grouped by tag in the document's order, each with its sign-in
// words, its marks in plain words with the code name on hover, its
// parameters, example request and answers by status; a bad field read as
// "—" without breaking the list (S-20.6's rule); and the filter, where every
// typed word must appear (the approved sketch sketches/settings-api.html).
// Node's own test runner.

import assert from "node:assert/strict";
import { test } from "node:test";

import { DASH, ERROR_SAMPLE, type RouteRow, filtered, matches, readApiDoc, signInWords } from "./api-docs.ts";

const KEY = [{ bearer: [] }, { api_key: [] }, { cookie: [] }];

const ENVELOPE = {
  description: "A refusal or failure: the error envelope (C-11.1).",
  content: { "application/json": { schema: { $ref: "#/components/schemas/ErrorEnvelope" } } },
};

/** A small document in the shape of docs/openapi.json. */
function document(): Record<string, unknown> {
  return {
    openapi: "3.1.0",
    info: { title: "Runvil Gateway", version: "0.4.0-dev" },
    tags: [{ name: "Starting, running and stopping" }, { name: "Settings" }, { name: "Downloads" }, { name: "Unused" }],
    paths: {
      "/admin/downloads": {
        get: {
          operationId: "list_downloads",
          description: "Lists the downloads.",
          tags: ["Downloads"],
          "x-applies": "none",
          "x-restart": false,
          "x-destructive": false,
          "x-this-computer-only": false,
          security: KEY,
          responses: { "200": { description: "The list.", content: { "application/json": { example: { downloads: [] } } } }, default: ENVELOPE },
        },
        post: {
          operationId: "start_download",
          description: "Starts a download.",
          tags: ["Downloads"],
          "x-applies": "at_once",
          "x-restart": false,
          "x-destructive": false,
          "x-this-computer-only": false,
          security: KEY,
          requestBody: { content: { "application/json": { example: { repo: "Qwen/Qwen3-8B-GGUF" } } } },
          responses: {
            "202": { description: "Started.", content: { "application/json": { example: { id: "d1" } } } },
            "200": { description: "Already there." },
            default: ENVELOPE,
          },
        },
      },
      "/health": {
        get: {
          operationId: "check_health",
          description: "Says the Gateway is running.",
          tags: ["Starting, running and stopping"],
          "x-applies": "none",
          "x-restart": false,
          "x-destructive": false,
          "x-this-computer-only": false,
          security: [],
          responses: { "200": { description: "Running.", content: { "application/json": { example: { status: "ok" } } } } },
        },
      },
      "/admin/config": {
        parameters: [],
        put: {
          operationId: "stage_config",
          description: "Stages an edit.",
          tags: ["Settings"],
          "x-applies": "staged",
          "x-restart": true,
          "x-destructive": false,
          "x-this-computer-only": true,
          security: KEY,
          parameters: [
            { name: "revision", in: "query", description: "The revision.", required: false, example: "3f2a" },
            { name: "If-Match", in: "header", description: "The revision, as a header.", required: true, example: '"3f2a"' },
          ],
          responses: { "200": { description: "Staged.", content: { "application/json": { example: { revision: "3f2a" } } } }, default: ENVELOPE },
        },
      },
      "/v1/models": {
        get: {
          operationId: "list_models",
          description: "Lists the models.",
          tags: ["Starting, running and stopping"],
          "x-applies": "none",
          "x-restart": false,
          "x-destructive": false,
          "x-this-computer-only": false,
          security: [{}, ...KEY],
          responses: { "200": { description: "The models.", content: { "text/markdown": { example: "# Models\n" } } } },
        },
      },
      "/admin/config-revert": {
        post: {
          operationId: "revert_staged_config",
          description: "Drops the staged edit.",
          tags: ["Settings"],
          "x-applies": "at_once",
          "x-restart": false,
          "x-destructive": true,
          "x-this-computer-only": true,
          security: KEY,
          responses: { "200": { description: "Dropped." } },
        },
      },
    },
  };
}

function routes(value: unknown): RouteRow[] {
  const doc = readApiDoc(value);
  assert.ok(doc !== undefined);
  return doc.groups.flatMap((group) => group.routes);
}

function route(value: unknown, key: string): RouteRow {
  const found = routes(value).find((one) => one.key === key);
  assert.ok(found !== undefined, key);
  return found;
}

test("e2_4_routes_grouped_by_tag_in_document_order", () => {
  const doc = readApiDoc(document());
  assert.ok(doc !== undefined);
  assert.equal(doc.version, "0.4.0-dev");
  assert.equal(doc.openapi, "3.1");
  assert.equal(doc.total, 6);
  // The document's tag order; a tag no route uses is left out.
  assert.deepEqual(
    doc.groups.map((group) => [group.name, group.routes.map((one) => one.key)]),
    [
      ["Starting, running and stopping", ["GET /health", "GET /v1/models"]],
      ["Settings", ["PUT /admin/config", "POST /admin/config-revert"]],
      ["Downloads", ["GET /admin/downloads", "POST /admin/downloads"]],
    ],
  );
  const stage = route(document(), "PUT /admin/config");
  assert.deepEqual(
    [stage.method, stage.path, stage.name, stage.group, stage.description, stage.signIn],
    ["PUT", "/admin/config", "stage_config", "Settings", "Stages an edit.", "key"],
  );
  assert.deepEqual(stage.parameters, [
    { name: "revision", where: "after ?", required: false, description: "The revision.", example: "3f2a" },
    { name: "If-Match", where: "header", required: true, description: "The revision, as a header.", example: '"3f2a"' },
  ]);
  assert.equal(stage.request, null);
  assert.deepEqual(stage.answers, [
    { status: "200", label: "200", description: "Staged.", body: '{\n  "revision": "3f2a"\n}', noBody: false },
    { status: "default", label: "refusal or failure", description: "A refusal or failure: the error envelope (C-11.1).", body: ERROR_SAMPLE, noBody: false },
  ]);
  const start = route(document(), "POST /admin/downloads");
  assert.equal(start.request, '{\n  "repo": "Qwen/Qwen3-8B-GGUF"\n}');
  // Answers by status, numbers first, then the refusal; one with no body says so.
  assert.deepEqual(
    start.answers.map((one) => [one.label, one.body, one.noBody]),
    [
      ["200", null, true],
      ["202", '{\n  "id": "d1"\n}', false],
      ["refusal or failure", ERROR_SAMPLE, false],
    ],
  );
  // A text example is shown as it is.
  assert.equal(route(document(), "GET /v1/models").answers[0]?.body, "# Models\n");
  // The three ways of signing in (decision 518).
  assert.equal(route(document(), "GET /health").signIn, "open");
  assert.equal(route(document(), "GET /v1/models").signIn, "keyless-here");
  assert.equal(signInWords("key"), "The Gateway's key (Authorization: Bearer or x-api-key), or the Settings page's sign-in");
  assert.equal(signInWords("open"), "No key needed");
  assert.equal(signInWords("keyless-here"), "No key needed from a program on this computer; otherwise the key or sign-in");
  assert.equal(signInWords("unknown"), DASH);
});

test("e2_4_filter_needs_every_word", () => {
  const doc = readApiDoc(document());
  assert.ok(doc !== undefined);
  const start = route(document(), "POST /admin/downloads");
  for (const yes of ["", "  ", "download", "POST download", "start_download", "starts a", "DOWNLOADS post", "/admin/downloads"]) {
    assert.equal(matches(start, yes), true, yes);
  }
  // Every word must appear, in the method, path, name, group or description.
  for (const no of ["download teleport", "get", "teleport"]) {
    assert.equal(matches(start, no), false, no);
  }
  assert.deepEqual(
    filtered(doc, "download").map((group) => [group.name, group.routes.map((one) => one.key)]),
    [["Downloads", ["GET /admin/downloads", "POST /admin/downloads"]]],
  );
  // The group's name counts too.
  assert.deepEqual(
    filtered(doc, "settings").flatMap((group) => group.routes.map((one) => one.key)),
    ["PUT /admin/config", "POST /admin/config-revert"],
  );
  assert.deepEqual(filtered(doc, "teleport"), []);
  assert.equal(filtered(doc, "").length, 3);
});

test("e2_4_marks_in_plain_words", () => {
  const marks = (key: string) => route(document(), key).marks.map((mark) => [mark.words, mark.kind]);
  assert.deepEqual(marks("PUT /admin/config"), [
    ["Waits for Apply", "staged"],
    ["May need a restart", "restart"],
    ["This computer only", "plain"],
  ]);
  assert.deepEqual(marks("POST /admin/downloads"), [["Changes at once", "once"]]);
  assert.deepEqual(marks("POST /admin/config-revert"), [
    ["Changes at once", "once"],
    ["Deletes or stops something", "danger"],
    ["This computer only", "plain"],
  ]);
  assert.deepEqual(marks("GET /admin/downloads"), []);
  assert.deepEqual(marks("GET /health"), [["No key needed", "open"]]);
  assert.deepEqual(marks("GET /v1/models"), []);
  // The code name is on hover.
  const tips = route(document(), "POST /admin/config-revert").marks.map((mark) => mark.code);
  assert.match(tips[0] ?? "", /^x-applies: at_once\./);
  assert.match(tips[1] ?? "", /^x-destructive: true\./);
  assert.match(tips[2] ?? "", /^x-this-computer-only: true\./);
  assert.match(route(document(), "PUT /admin/config").marks[1]?.code ?? "", /^x-restart: true\./);
  assert.match(route(document(), "GET /health").marks[0]?.code ?? "", /No key or sign-in needed/);
});

test("e2_4_a_bad_field_shows_a_dash", () => {
  for (const bad of [undefined, null, 3, "x", [], {}, { paths: [] }]) {
    assert.equal(readApiDoc(bad), undefined, JSON.stringify(bad));
  }
  const odd = document();
  const paths = odd["paths"] as Record<string, Record<string, unknown>>;
  paths["/admin/odd"] = {
    get: {
      operationId: 3,
      description: { text: "no" },
      tags: "Settings",
      "x-applies": "sometimes",
      "x-restart": "yes",
      security: "none",
      parameters: [null, { name: 4, in: "body", required: "yes", example: { a: 1 } }],
      requestBody: { content: [] },
      responses: { "200": { description: 5, content: { "application/json": {} } }, "404": "bad" },
    },
    delete: "not an operation",
    summary: "not a method",
  };
  odd["info"] = { version: 7 };
  odd["openapi"] = null;
  const doc = readApiDoc(odd);
  assert.ok(doc !== undefined);
  assert.equal(doc.version, DASH);
  assert.equal(doc.openapi, DASH);
  // The rest of the list is still there, and the odd route goes last, under "—".
  assert.equal(doc.total, 7);
  const last = doc.groups.at(-1);
  assert.equal(last?.name, DASH);
  const shown = last?.routes[0];
  assert.ok(shown !== undefined);
  assert.deepEqual(
    [shown.key, shown.name, shown.description, shown.group, shown.signIn, shown.marks, shown.request],
    ["GET /admin/odd", DASH, DASH, DASH, "unknown", [], null],
  );
  assert.deepEqual(shown.parameters, [{ name: DASH, where: DASH, required: false, description: DASH, example: '{"a":1}' }]);
  assert.deepEqual(shown.answers, [{ status: "200", label: "200", description: DASH, body: null, noBody: false }]);
  // A group with no routes, or a document without tags, still reads.
  const bare = document();
  delete bare["tags"];
  const plain = readApiDoc(bare);
  assert.deepEqual(
    plain?.groups.map((group) => group.name),
    ["Downloads", "Starting, running and stopping", "Settings"],
  );
});

test("s21_2_a_route_for_the_page_s_sign_in_only_says_so", () => {
  const doc = {
    openapi: "3.1.0",
    info: { title: "Runvil Gateway", version: "0.4.0-dev" },
    tags: [{ name: "Logs, monitoring and statistics" }],
    paths: {
      "/admin/logs": {
        get: {
          operationId: "read_log",
          description: "Gives the end of one log.",
          tags: ["Logs, monitoring and statistics"],
          "x-applies": "none",
          "x-restart": false,
          "x-destructive": false,
          "x-this-computer-only": true,
          security: [{ cookie: [] }],
          responses: { "200": { description: "The lines." }, default: ENVELOPE },
        },
      },
    },
  };
  assert.equal(route(doc, "GET /admin/logs").signIn, "cookie-only");
  assert.equal(
    signInWords("cookie-only"),
    "Only the Settings page's sign-in, in a browser opened from the tray; the key alone is refused",
  );
});
