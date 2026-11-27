// Builds the page (R-71, R-91) into dist/: app.js and app.css from the
// TypeScript in src/, index.html copied as it is, the `/docs` page's
// docs.js, docs.css and docs.html likewise (E-2.4, decision 520), the
// Runvil icon's `.png` files from src/icons/ into icons/ (C-8.1), and the
// providers' logos (`.svg`, decision 478) from src/icons/providers/ into
// icons/providers/, unchanged; their notes stay in the source. app.js and
// docs.js each end with one block comment holding the license of each
// library bundled into them (package.json's `dependencies`); no other file
// carries them, since C-8.1 names the page's files.
//
// The entry points are virtual (PLAN-MVP2.md, "Page side"): a small esbuild
// plugin makes them at build time, each importing every src/**/register.ts
// (each screen or part signs itself up there) and then its start, which
// imports only core: src/main.ts for the page, src/docs.ts for `/docs`
// (which draws only the parts marked for it). They are never written to
// disk, so no file lists the screens or parts.
//
// Usage: node build.ts [--outdir <folder>]. The default is dist/, which is
// committed; `cargo xtask web-check` builds into a temporary folder and
// compares it with dist/.

import { cpSync, existsSync, mkdirSync, readFileSync, readdirSync, rmSync } from "node:fs";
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

/** Each virtual entry's start, after every register.ts. */
const STARTS: Readonly<Record<string, string>> = { entry: "./src/main.ts", docs: "./src/docs.ts" };

/** The virtual entries `rv:entry` and `rv:docs`: every register.ts, then the start. */
const virtualEntry: Plugin = {
  name: "rv-virtual-entry",
  setup(builder) {
    builder.onResolve({ filter: /^rv:(entry|docs)$/ }, (args) => ({
      path: args.path.slice("rv:".length),
      namespace: "rv-entry",
    }));
    builder.onLoad({ filter: /.*/, namespace: "rv-entry" }, (args) => {
      const start = STARTS[args.path];
      if (start === undefined) {
        throw new Error(`no virtual entry ${args.path}`);
      }
      const imports = registerFiles(src).map((file) => `import "./${file}";`);
      imports.push(`import "${start}";`);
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
    entryPoints: { app: "rv:entry", docs: "rv:docs" },
    plugins: [virtualEntry],
    bundle: true,
    format: "iife",
    target: "es2022",
    platform: "browser",
    charset: "utf8",
    legalComments: "none",
    footer: { js: licenseComment() },
    logLevel: "warning",
    outdir: out,
  });
  cpSync(join(src, "index.html"), join(out, "index.html"));
  cpSync(join(src, "docs.html"), join(out, "docs.html"));
  copyIcons(join(src, "icons"), join(out, "icons"), ".png");
  copyIcons(join(src, "icons", "providers"), join(out, "icons", "providers"), ".svg");
}

/** licenses() as one block comment for the end of app.js and docs.js; any `*` + `/` inside is split so it cannot close the comment early. */
function licenseComment(): string {
  return `/*\n${licenses().replaceAll("*/", "* /")}*/`;
}

/** The licenses of the libraries bundled into app.js, each with its name, version and license text. */
function licenses(): string {
  const manifest = JSON.parse(readFileSync(join(web, "package.json"), "utf8")) as { dependencies?: Record<string, string> };
  const rule = "=".repeat(72);
  const parts = ["Libraries bundled into app.js, with their licenses.\n"];
  for (const name of Object.keys(manifest.dependencies ?? {}).sort()) {
    const folder = join(web, "node_modules", name);
    const own = JSON.parse(readFileSync(join(folder, "package.json"), "utf8")) as { version?: string; license?: string };
    const text = readFileSync(join(folder, "LICENSE"), "utf8").replace(/\r\n?/g, "\n").trimEnd();
    parts.push(`${rule}\n${name} ${own.version ?? ""} (${own.license ?? ""})\n${rule}\n\n${text}\n`);
  }
  return parts.join("\n");
}

/** Copies the files of `from` ending in `extension` (the Runvil icon, C-8.1; the providers' logos) into `to`. */
function copyIcons(from: string, to: string, extension: string): void {
  mkdirSync(to, { recursive: true });
  for (const entry of readdirSync(from, { withFileTypes: true })) {
    if (entry.isFile() && entry.name.endsWith(extension)) {
      cpSync(join(from, entry.name), join(to, entry.name));
    }
  }
}

main().catch((error: unknown) => {
  console.error(error instanceof Error ? error.message : error);
  exit(1);
});
