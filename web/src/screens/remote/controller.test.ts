// The Remote page's controller (controller.ts; S-20.14) on fake stores:
// what the screen shows as the online models and the connections change,
// the kind filter, choosing a model or a connection, and every watch
// stopped when the screen closes. Node's own test runner.

import assert from "node:assert/strict";
import { test } from "node:test";

import { type Endpoints, type Online, type RemoteView, openRemote } from "./controller.ts";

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
  const screen = openRemote({ online: online.store, endpoints: endpoints.store }, (view) => shown.push(view));
  const last = (): RemoteView => {
    const view = shown.at(-1);
    assert.ok(view !== undefined);
    return view;
  };
  return { online, endpoints, screen, shown, last };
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
