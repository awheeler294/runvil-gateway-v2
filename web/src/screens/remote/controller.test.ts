// The Remote page's controller (controller.ts; S-20.14) on fake stores:
// what the screen shows as the online models and the connections change,
// the kind filter, choosing a model or a connection, and every watch
// stopped when the screen closes. Node's own test runner.

import assert from "node:assert/strict";
import { test } from "node:test";

import { type Endpoints, type Online, type RemoteView, type StageOutcome, openRemote } from "./controller.ts";

/** A fake store: its value and its watchers. */
function fakeStore<T>(initial: T) {
  let value = initial;
  const watchers = new Set<(now: T) => void>();
  return {
    store: {
      now: () => value,
      watch(watcher: (now: T) => void) {
        const own = (now: T): void => watcher(now);
        watchers.add(own);
        own(value);
        return () => {
          watchers.delete(own);
        };
      },
    },
    set(next: T) {
      value = next;
      for (const watcher of [...watchers]) {
        watcher(value);
      }
    },
    watchers: () => watchers.size,
  };
}

const ONLINE: Online = {
  known: true,
  rows: [
    { name: "groq/llama", kind: "chat", context: 131_072, images: false, upstream: "llama", endpoint: "groq", endpoints: ["groq"], keyStatus: "set", hint: "g…1" },
    { name: "groq/whisper", kind: "transcription", context: null, images: false, upstream: "whisper", endpoint: "groq", endpoints: ["groq"], keyStatus: "set", hint: "g…1" },
  ],
};

const EFFECT: Endpoints = {
  known: true,
  revision: "r1",
  supported: {},
  rows: [{ id: "groq", protocol: "openai", baseUrl: "https://api.groq.com/openai/v1", status: "set", hint: "g…1", models: [] }],
};

function opened() {
  const online = fakeStore<Online>({ known: false, rows: [] });
  const endpoints = fakeStore<Endpoints>({ known: false, revision: null, supported: {}, rows: [] });
  const shown: RemoteView[] = [];
  const removed: string[] = [];
  const notices: string[] = [];
  let answer: StageOutcome = { kind: "staged" };
  const staged = fakeStore<readonly string[] | null | undefined>(null);
  const sources = {
    online: online.store,
    endpoints: endpoints.store,
    staged: staged.store,
    remove(id: string) {
      removed.push(id);
      return Promise.resolve(answer);
    },
    notify: (text: string) => void notices.push(text),
  };
  const screen = openRemote(sources, (view) => shown.push(view));
  const last = (): RemoteView => {
    const view = shown.at(-1);
    assert.ok(view !== undefined);
    return view;
  };
  return { online, endpoints, staged, screen, shown, last, removed, notices, answer: (next: StageOutcome) => void (answer = next) };
}

test("s20_14_the_screen_shows_the_online_models_once_both_lists_are_read", () => {
  const { online, endpoints, last } = opened();
  assert.equal(last().known, false);
  online.set(ONLINE);
  assert.equal(last().known, false, "the connections are not read yet");
  endpoints.set(EFFECT);
  assert.equal(last().known, true);
  assert.deepEqual(
    last().connections.map((one) => [one.id, one.models.map((model) => model.name)]),
    [["groq", ["groq/llama", "groq/whisper"]]],
  );
  assert.equal(last().panel?.kind === "model" ? last().panel?.kind : null, "model");
});

test("s20_14_the_filter_and_the_choices_change_what_is_shown", () => {
  const { online, endpoints, screen, last } = opened();
  online.set(ONLINE);
  endpoints.set(EFFECT);
  screen.filter("transcription");
  assert.equal(last().chips.find((chip) => chip.on)?.label, "Speech to text");
  assert.deepEqual(last().connections[0]?.models.map((model) => model.name), ["groq/whisper"]);
  screen.filter(null);
  screen.chooseModel("groq", "groq/whisper");
  const panel = last().panel;
  assert.equal(panel?.kind === "model" ? panel.name : null, "groq/whisper");
  screen.chooseConnection("groq");
  assert.equal(last().panel?.kind, "connection");
  assert.equal(last().connections[0]?.selected, true);
  screen.chooseModel("groq", "groq/llama");
  assert.equal(last().connections[0]?.selected, false);
});

test("s20_14_closing_the_screen_stops_every_watch_and_shows_nothing_more", () => {
  const { online, endpoints, screen, shown } = opened();
  assert.equal(online.watchers(), 1);
  assert.equal(endpoints.watchers(), 1);
  screen.stop();
  assert.equal(online.watchers(), 0);
  assert.equal(endpoints.watchers(), 0);
  const count = shown.length;
  screen.filter("chat");
  assert.equal(shown.length, count);
});

test("s20_26_s20_20_s16_28_remove_on_a_connection_asks_first_in_the_panel_then_stages", async () => {
  const f = opened();
  f.online.set(ONLINE);
  const groq = EFFECT.rows[0];
  assert.ok(groq !== undefined);
  const models = [
    { name: "groq/llama", upstream: "llama" },
    { name: "groq/whisper", upstream: "whisper" },
  ];
  f.endpoints.set({ ...EFFECT, rows: [{ ...groq, models }] });
  f.screen.chooseConnection("groq");
  const panel = () => {
    const now = f.last().panel;
    assert.ok(now?.kind === "connection");
    return now;
  };
  assert.deepEqual([panel().question, panel().busy], [null, false]);
  f.screen.askRemove();
  assert.equal(panel().question, "Remove groq? Its key and its 2 models are removed when you apply the changes.");
  assert.deepEqual(f.removed, [], "nothing sent before the answer");
  f.screen.cancelRemove();
  assert.equal(panel().question, null);
  f.screen.askRemove();
  const removing = f.screen.remove();
  assert.equal(panel().busy, true);
  await removing;
  assert.deepEqual(f.removed, ["groq"]);
  assert.deepEqual([panel().question, panel().busy], [null, false]);
  assert.deepEqual(f.notices, []);

  f.answer({ kind: "stale", message: "The settings changed since you opened this. Check your change and save again." });
  f.screen.askRemove();
  await f.screen.remove();
  f.answer({ kind: "refused", refusal: { status: 404, code: "endpoint_not_found", message: "no endpoint `groq`", problems: [] } });
  f.screen.askRemove();
  await f.screen.remove();
  assert.deepEqual(f.notices, ["The settings changed since you opened this. Check your change and save again.", "no endpoint `groq`"], "red notices (decision 455)");
  await f.screen.remove();
  assert.equal(f.removed.length, 3, "Remove sends only after the question");

  f.screen.askRemove();
  f.screen.chooseModel("groq", "groq/llama");
  f.screen.chooseConnection("groq");
  assert.equal(panel().question, null, "choosing again closes the question");
});

test("s20_26_s16_28_remove_is_hidden_once_the_connections_removal_is_staged", async () => {
  const f = opened();
  f.online.set(ONLINE);
  f.endpoints.set(EFFECT);
  f.screen.chooseConnection("groq");
  const remove = () => {
    const now = f.last().panel;
    assert.ok(now?.kind === "connection");
    return now.remove;
  };
  assert.equal(remove(), true);
  f.staged.set(undefined);
  assert.equal(remove(), true, "not known yet: offered");
  f.staged.set(["groq"]);
  assert.equal(remove(), true, "staged with the connection kept");
  f.staged.set([]);
  assert.equal(remove(), false, "its removal waits in the bar");
  f.screen.askRemove();
  await f.screen.remove();
  assert.deepEqual(f.removed, [], "no second removal is sent");
  assert.equal(f.staged.watchers(), 1);
  f.screen.stop();
  assert.equal(f.staged.watchers(), 0);
});
