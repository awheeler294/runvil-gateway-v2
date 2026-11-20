// Builds the page (R-71, R-91) into dist/: app.js and app.css from the
// TypeScript in src/, index.html copied as it is, and the Runvil icon's
// `.png` files from src/icons/ into icons/ (C-8.1).
//
// The entry point is virtual (PLAN-MVP2.md, "Page side"): a small esbuild
// plugin makes it at build time, importing every src/**/register.ts (each
// screen or part signs itself up there) and then src/main.ts, which imports
// only core. It is never written to disk, so no file lists the screens or
// parts.
//
// Usage: node build.ts [--outdir <folder>]. The default is dist/, which is
// committed; `cargo xtask web-check` builds into a temporary folder and
// compares it with dist/.

import { cpSync, existsSync, mkdirSync, readdirSync, rmSync } from "node:fs";
import { dirname, join, relative, resolve, sep } from "node:path";
import { fileURLToPath } from "node:url";
import { argv, exit } from "node:process";

import { build, type Plugin } from "esbuild";

const web = dirname(fileURLToPath(import.meta.url));
const src = join(web, "src");

/** The output folder: `--outdir <folder>`, or dist/. */
function outdir(args: readonly string[]): string {
  const at = args.indexOf("--outdir");
  if (at === -1) {
    return join(web, "dist");
  }
  const value = args[at + 1];
  if (value === undefined || value === "") {
    throw new Error("--outdir needs a folder");
  }
  return resolve(value);
}

/** Every register.ts under `folder`, as paths relative to web/, sorted. */
function registerFiles(folder: string): string[] {
  const found: string[] = [];
  for (const entry of readdirSync(folder, { withFileTypes: true })) {
    const path = join(folder, entry.name);
    if (entry.isDirectory()) {
      found.push(...registerFiles(path));
    } else if (entry.isFile() && entry.name === "register.ts") {
      found.push(relative(web, path).split(sep).join("/"));
    }
  }
  return found.sort();
}

/** The virtual entry: every register.ts, then main.ts. */
const virtualEntry: Plugin = {
  name: "rv-virtual-entry",
  setup(builder) {
    builder.onResolve({ filter: /^rv:entry$/ }, () => ({
      path: "entry",
      namespace: "rv-entry",
    }));
    builder.onLoad({ filter: /.*/, namespace: "rv-entry" }, () => {
      const imports = registerFiles(src).map((file) => `import "./${file}";`);
      imports.push('import "./src/main.ts";');
      return { contents: `${imports.join("\n")}\n`, loader: "ts", resolveDir: web };
    });
  },
};

/**
 * Empties dist/ before a build. Any other output folder must be new or
 * empty: the build never deletes a folder it was only pointed at.
 */
function prepare(out: string): void {
  if (out === join(web, "dist")) {
    rmSync(out, { recursive: true, force: true });
  } else if (existsSync(out) && readdirSync(out).length > 0) {
    throw new Error(`${out} is not empty; build into a new or empty folder`);
  }
  mkdirSync(out, { recursive: true });
}

async function main(): Promise<void> {
  const out = outdir(argv.slice(2));
  prepare(out);
  await build({
    absWorkingDir: web,
    entryPoints: { app: "rv:entry" },
    plugins: [virtualEntry],
    bundle: true,
    format: "iife",
    target: "es2022",
    platform: "browser",
    charset: "utf8",
    legalComments: "none",
    logLevel: "warning",
    outdir: out,
  });
  cpSync(join(src, "index.html"), join(out, "index.html"));
  copyIcons(join(src, "icons"), join(out, "icons"));
}

/** Copies the `.png` files of `from` (the Runvil icon, C-8.1) into `to`. */
function copyIcons(from: string, to: string): void {
  mkdirSync(to, { recursive: true });
  for (const entry of readdirSync(from, { withFileTypes: true })) {
    if (entry.isFile() && entry.name.endsWith(".png")) {
      cpSync(join(from, entry.name), join(to, entry.name));
    }
  }
}

main().catch((error: unknown) => {
  console.error(error instanceof Error ? error.message : error);
  exit(1);
});
