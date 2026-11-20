// Building the workspace's programs for the browser tests, with Cargo's own
// report of where each one is (as the conformance crate's `gateway_exe`
// does), so no folder layout is guessed and nothing is ever stale.

import { spawnSync } from "node:child_process";
import { dirname, join } from "node:path";
import { fileURLToPath } from "node:url";

/** The workspace root, two folders above web/tests/harness. */
export const workspaceRoot = join(dirname(fileURLToPath(import.meta.url)), "..", "..", "..");

const built = new Map<string, string>();

/**
 * Builds the program `bin` of the package `pkg` (the dev profile, the one
 * with the test safeguard) and returns its path. Cargo does nothing when it
 * is up to date. Built once per test worker.
 */
export function buildProgram(pkg: string, bin: string): string {
  const key = `${pkg}/${bin}`;
  const known = built.get(key);
  if (known !== undefined) {
    return known;
  }
  const result = spawnSync(
    "cargo",
    ["build", "--locked", "--quiet", "--package", pkg, "--bin", bin, "--message-format", "json"],
    { cwd: workspaceRoot, encoding: "utf8", windowsHide: true, maxBuffer: 64 * 1024 * 1024 },
  );
  if (result.error !== undefined) {
    throw new Error(`cannot run cargo build: ${result.error.message}`);
  }
  if (result.status !== 0) {
    throw new Error(`cargo build of ${bin} failed:\n${result.stderr}`);
  }
  let exe: string | undefined;
  for (const line of result.stdout.split("\n")) {
    if (!line.startsWith("{")) {
      continue;
    }
    const message = JSON.parse(line) as { reason?: string; executable?: string | null };
    if (message.reason === "compiler-artifact" && typeof message.executable === "string") {
      exe = message.executable;
    }
  }
  if (exe === undefined) {
    throw new Error(`cargo build did not report where ${bin} is`);
  }
  built.set(key, exe);
  return exe;
}
