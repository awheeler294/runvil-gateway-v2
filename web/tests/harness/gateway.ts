// One Gateway per browser test, started by the conformance crate's
// `browser-gateway` program: a temporary home of its own, the test
// environment, the place check and the executable's test safeguard, exactly
// as the Rust conformance tests start one (AGENTS.md, "Test safety"). If the
// test run is interrupted, that program still stops the Gateway and removes
// the folder (see its own description).

import { type ChildProcessWithoutNullStreams, spawn } from "node:child_process";
import { existsSync, readFileSync, readdirSync } from "node:fs";
import { join } from "node:path";
import { createInterface } from "node:readline";

import { buildProgram } from "./cargo.ts";

/**
 * How long the Gateway may take to start: its own wait for a live Gateway
 * (30 s) and a quick up-to-date check by Cargo (the global setup built it).
 * With the stop below, well inside a test's time limit (playwright.config.ts).
 */
const START_TIMEOUT_MS = 40_000;

/** How long stopping it and removing its folder may take. */
const STOP_TIMEOUT_MS = 25_000;

/** A running Gateway in its own temporary home. */
export interface TestGateway {
  /** `http://127.0.0.1:<port>`. */
  readonly origin: string;
  /** Its port. */
  readonly port: number;
  /** The Gateway's process id. */
  readonly pid: number;
  /** Its key, from its discovery file. */
  readonly apiKey: string;
  /** The test's temporary folder, which holds the Gateway's home. */
  readonly root: string;
  /** The fake provider, when the test asked for one (`startGateway`'s `fakeProvider`). */
  readonly provider: FakeProvider | undefined;
  /** Stops it by its handle, removes the folder and checks it is gone. */
  stop(): Promise<void>;
}

/**
 * The fake provider `browser-gateway --fake-provider` starts in the test
 * folder (milestones 16.8, 16.13 and 21.3): it serves the Gateway's cloud
 * model sheet, with `fakeai` ("Fake AI"), whose address is the fake itself,
 * answering every OpenAI-style chat with `FAKE_REPLY`; `anthropic`
 * ("Anthropic", no OpenAI-style address), answering `/messages` as
 * Anthropic does with `FAKE_ANTHROPIC_REPLY`; and `gemini` ("Google
 * Gemini"), answering `:streamGenerateContent` as Google does with
 * `FAKE_GEMINI_REPLY`. Every connection's address
 * (the fake's) is written into the Gateway's gateway.toml once the Gateway
 * is live, as an owner writes a local server's by hand (S-16.24); see that
 * program's own description (`browser-gateway/fake_provider.rs`).
 */
export interface FakeProvider {
  /** `http://127.0.0.1:<port>`. */
  readonly url: string;
  /** Its folder, whose `requests.jsonl` records every request it got. */
  readonly root: string;
}

/** The fake provider's answer to every chat. */
export const FAKE_REPLY = "Hello from the fake provider.";

/** The fake Anthropic's answer to every chat, sent in two pieces when streamed. */
export const FAKE_ANTHROPIC_REPLY = "Hello from the fake Anthropic.";

/** The fake Gemini's answer to every chat, sent in two pieces when streamed. */
export const FAKE_GEMINI_REPLY = "Hello from the fake Gemini.";

/** One request the fake provider got (gateway-fakes' `RequestRecord`). */
export interface ProviderRequest {
  readonly method: string;
  readonly target: string;
  /** By lower-case name. */
  readonly headers: Record<string, string>;
  readonly body: string;
}

/** Every request `provider` got, in order. */
export function providerRequests(provider: FakeProvider): ProviderRequest[] {
  const file = join(provider.root, "requests.jsonl");
  if (!existsSync(file)) {
    return [];
  }
  return readFileSync(file, "utf8")
    .split("\n")
    .filter((line) => line.trim() !== "")
    .map((line) => JSON.parse(line) as ProviderRequest);
}

/** What `filesHolding` found. */
export interface Holding {
  /** Every file whose bytes hold the text in plain form, by full path. */
  readonly holding: string[];
  /** Every file another program holds locked, so it could not be read (EBUSY), by full path. */
  readonly locked: string[];
}

/** Every file under `root` whose bytes hold `text` in plain form, but `skip` (full paths). */
export function filesHolding(root: string, text: string, skip: readonly string[] = []): Holding {
  const wanted = Buffer.from(text, "utf8");
  const found: Holding = { holding: [], locked: [] };
  for (const entry of readdirSync(root, { withFileTypes: true, recursive: true })) {
    const path = join(entry.parentPath, entry.name);
    if (!entry.isFile() || skip.includes(path)) {
      continue;
    }
    let bytes: Buffer;
    try {
      bytes = readFileSync(path);
    } catch (error) {
      if ((error as NodeJS.ErrnoException).code === "EBUSY") {
        found.locked.push(path);
        continue;
      }
      throw error;
    }
    if (bytes.includes(wanted)) {
      found.holding.push(path);
    }
  }
  return found;
}

/** How `startGateway` starts it. */
export interface GatewayOptions {
  /** Its settings name the real Hugging Face. */
  readonly realHf?: boolean;
  /** With the fake provider. */
  readonly fakeProvider?: boolean;
}

/** A test title as a short folder-name part. */
function folderName(title: string): string {
  const name = title.toLowerCase().replace(/[^a-z0-9_]+/g, "_");
  return `web_${name.slice(0, 48)}`;
}

/** Collects lines from a stream, letting a caller wait for the next one. */
class Lines {
  private readonly seen: string[] = [];
  private waiting: ((line: string | null) => void) | undefined;
  private ended = false;

  constructor(stream: NodeJS.ReadableStream) {
    const reader = createInterface({ input: stream });
    reader.on("line", (line) => this.push(line));
    reader.on("close", () => {
      this.ended = true;
      this.waiting?.(null);
      this.waiting = undefined;
    });
  }

  private push(line: string): void {
    if (this.waiting !== undefined) {
      const waiting = this.waiting;
      this.waiting = undefined;
      waiting(line);
    } else {
      this.seen.push(line);
    }
  }

  /** The next line, or null when the stream ended or `ms` passed. */
  next(ms: number): Promise<string | null> {
    const line = this.seen.shift();
    if (line !== undefined) {
      return Promise.resolve(line);
    }
    if (this.ended) {
      return Promise.resolve(null);
    }
    return new Promise((done) => {
      const timer = setTimeout(() => {
        this.waiting = undefined;
        done(null);
      }, ms);
      this.waiting = (value) => {
        clearTimeout(timer);
        done(value);
      };
    });
  }
}

/** Waits for `child` to exit, at most `ms`; its exit code, or null. */
function exited(child: ChildProcessWithoutNullStreams, ms: number): Promise<number | null> {
  if (child.exitCode !== null) {
    return Promise.resolve(child.exitCode);
  }
  return new Promise((done) => {
    const timer = setTimeout(() => done(null), ms);
    child.once("exit", (code) => {
      clearTimeout(timer);
      done(code ?? -1);
    });
  });
}

/** Stops `child` and the Gateway it started (`pid`), by handle and pid. */
function forceStop(child: ChildProcessWithoutNullStreams, pid: number | undefined): void {
  child.kill();
  if (pid !== undefined) {
    try {
      process.kill(pid);
    } catch {
      // Already gone.
    }
  }
}

/**
 * Starts a Gateway for the test titled `title`. With `realHf` its settings
 * name the real Hugging Face (`browser-gateway --real-hf`, which starts
 * nothing without RUNVIL_GATEWAY_TEST_NETWORK=1, which test.ts sets only
 * for a `--real-hf` run; switch.ts). With `fakeProvider`, the fake
 * provider is started with it (`FakeProvider`).
 */
export async function startGateway(title: string, options: GatewayOptions = {}): Promise<TestGateway> {
  const exe = buildProgram("gateway-conformance", "browser-gateway");
  const args = [folderName(title)];
  if (options.realHf === true) {
    args.push("--real-hf");
  }
  if (options.fakeProvider === true) {
    args.push("--fake-provider");
  }
  const child = spawn(exe, args, { windowsHide: true, stdio: "pipe" });
  let stderr = "";
  child.stderr.setEncoding("utf8");
  child.stderr.on("data", (chunk: string) => {
    stderr += chunk;
  });
  const lines = new Lines(child.stdout);
  const first = await lines.next(START_TIMEOUT_MS);
  if (first === null) {
    // Ending its input makes it stop the Gateway, if one started, and remove
    // the folder; only if that does not happen in time is it ended outright.
    child.stdin.end();
    if ((await exited(child, STOP_TIMEOUT_MS)) === null) {
      forceStop(child, undefined);
      await exited(child, STOP_TIMEOUT_MS);
    }
    throw new Error(`the Gateway did not start:\n${stderr}`);
  }
  const ready = JSON.parse(first) as { port: number; api_key: string; pid: number; root: string; provider?: FakeProvider };
  let stopped = false;
  return {
    origin: `http://127.0.0.1:${ready.port}`,
    port: ready.port,
    pid: ready.pid,
    apiKey: ready.api_key,
    root: ready.root,
    provider: ready.provider,
    async stop(): Promise<void> {
      if (stopped) {
        return;
      }
      stopped = true;
      child.stdin.end();
      const code = await exited(child, STOP_TIMEOUT_MS);
      const last = await lines.next(1_000);
      if (code === null) {
        forceStop(child, ready.pid);
        await exited(child, STOP_TIMEOUT_MS);
        throw new Error(`browser-gateway did not stop in time; stopped by handle:\n${stderr}`);
      }
      if (code !== 0 || last === null || !last.includes('"stopped":true')) {
        throw new Error(`browser-gateway failed to stop cleanly (exit ${code}):\n${stderr}`);
      }
      if (existsSync(ready.root)) {
        throw new Error(`the test folder ${ready.root} is still there`);
      }
    },
  };
}
