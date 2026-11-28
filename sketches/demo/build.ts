// Builds the demo (milestone 17.9): sketches/gateway-demo.html, ONE file
// with the real page (web/src) inside it, its script and styles inline,
// answered by the demo's stand-in (fake.ts) instead of a Gateway. Nothing
// is written into web/: the page's own build (web/build.ts) and web/dist
// are untouched. It uses only what web/ already has (esbuild, Node).
//
// Usage, from the repository's top folder: node sketches/demo/build.ts

import { readFileSync, readdirSync, writeFileSync } from "node:fs";
import { createRequire } from "node:module";
import { dirname, join, relative, sep } from "node:path";
import { fileURLToPath } from "node:url";
import { exit } from "node:process";

const demo = dirname(fileURLToPath(import.meta.url));
const root = join(demo, "..", "..");
const web = join(root, "web");
const src = join(web, "src");
const out = join(root, "sketches", "gateway-demo.html");

const require = createRequire(join(web, "package.json"));
const esbuild = require("esbuild") as typeof import("../../web/node_modules/esbuild/lib/main.d.ts");

/** Every register.ts under `folder`, as paths relative to the top folder, sorted. */
function registerFiles(folder: string): string[] {
  const found: string[] = [];
  for (const entry of readdirSync(folder, { withFileTypes: true })) {
    const path = join(folder, entry.name);
    if (entry.isDirectory()) {
      found.push(...registerFiles(path));
    } else if (entry.isFile() && entry.name === "register.ts") {
      found.push(relative(root, path).split(sep).join("/"));
    }
  }
  return found.sort();
}

/**
 * The API description's made-up examples made plainly demo ones: folders
 * moved under C:\Users\demo, and example keys that look real replaced by
 * "demo-key-1234" (the privacy check, web/tests/demo-privacy.test.ts,
 * refuses anything key-shaped).
 */
function demoText(text: string): string {
  return text
    .replace(/Users\\\\(me|you)\b/g, "Users\\\\demo")
    .replace(/\/home\/me\b/g, "/home/demo")
    .replace(/\bsk-[A-Za-z0-9_-]{16,}/g, "demo-key-1234");
}

/** The page's icons, by the relative address the page uses, as data URLs. */
function images(): Record<string, string> {
  const found: Record<string, string> = {};
  const icons = join(src, "icons");
  for (const name of readdirSync(icons).filter((one) => one.endsWith(".png"))) {
    found[`icons/${name}`] = `data:image/png;base64,${readFileSync(join(icons, name)).toString("base64")}`;
  }
  const providers = join(icons, "providers");
  for (const name of readdirSync(providers).filter((one) => one.endsWith(".svg"))) {
    found[`icons/providers/${name}`] = `data:image/svg+xml;base64,${readFileSync(join(providers, name)).toString("base64")}`;
  }
  return found;
}

/** The modules only the demo has: its entry, the description, the schema and the icons. */
const demoModules: import("../../web/node_modules/esbuild/lib/main.d.ts").Plugin = {
  name: "rv-demo",
  setup(builder) {
    builder.onResolve({ filter: /^(rv:demo|demo:(openapi|schema|images))$/ }, (args) => ({ path: args.path, namespace: "rv-demo" }));
    builder.onLoad({ filter: /.*/, namespace: "rv-demo" }, (args) => {
      switch (args.path) {
        case "rv:demo": {
          // The stand-in first, so the page's first call is already answered here.
          const lines = ['import "./sketches/demo/fake.ts";'];
          lines.push(...registerFiles(src).map((file) => `import "./${file}";`));
          lines.push('import "./sketches/demo/placeholders.ts";', 'import "./web/src/main.ts";');
          return { contents: `${lines.join("\n")}\n`, loader: "ts", resolveDir: root };
        }
        case "demo:openapi":
          return { contents: demoText(readFileSync(join(root, "docs", "openapi.json"), "utf8")), loader: "json" };
        case "demo:schema":
          return { contents: demoText(readFileSync(join(root, "docs", "config.schema.json"), "utf8")), loader: "json" };
        case "demo:images":
          return { contents: JSON.stringify(images()), loader: "json" };
        default:
          throw new Error(`no demo module ${args.path}`);
      }
    });
  },
};

/** The licenses of the libraries bundled in (web/package.json's `dependencies`), as one block comment. */
function licenseComment(): string {
  const manifest = JSON.parse(readFileSync(join(web, "package.json"), "utf8")) as { dependencies?: Record<string, string> };
  const parts = ["Libraries bundled into this demo, with their licenses.\n"];
  for (const name of Object.keys(manifest.dependencies ?? {}).sort()) {
    const folder = join(web, "node_modules", name);
    const own = JSON.parse(readFileSync(join(folder, "package.json"), "utf8")) as { version?: string; license?: string };
    const text = readFileSync(join(folder, "LICENSE"), "utf8").replace(/\r\n?/g, "\n").trimEnd();
    parts.push(`${name} ${own.version ?? ""} (${own.license ?? ""})\n\n${text}\n`);
  }
  return `/*\n${parts.join("\n").replaceAll("*/", "* /")}*/`;
}

/** `text` safe inside an inline `<script>` or `<style>`. */
function inlineSafe(text: string, tag: "script" | "style"): string {
  return text.replace(new RegExp(`</${tag}`, "gi"), `<\\/${tag}`);
}

async function main(): Promise<void> {
  const built = await esbuild.build({
    absWorkingDir: root,
    entryPoints: { app: "rv:demo" },
    plugins: [demoModules],
    bundle: true,
    format: "iife",
    target: "es2022",
    platform: "browser",
    charset: "utf8",
    legalComments: "none",
    footer: { js: licenseComment() },
    logLevel: "warning",
    outdir: join(demo, "out-not-written"),
    write: false,
  });
  const js = built.outputFiles.find((file) => file.path.endsWith(".js"))?.text ?? "";
  const css = built.outputFiles.find((file) => file.path.endsWith(".css"))?.text ?? "";
  if (js === "") {
    throw new Error("the build made no script");
  }
  const demoCss = readFileSync(join(demo, "demo.css"), "utf8");
  const icon = images()["icons/runvil-icon.png"] ?? "";
  const html = [
    "<!doctype html>",
    '<html lang="en">',
    "<head>",
    '<meta charset="utf-8">',
    '<meta name="viewport" content="width=device-width, initial-scale=1">',
    "<title>Runvil Gateway Config (demo)</title>",
    `<link rel="icon" href="${icon}">`,
    `<style>\n${inlineSafe(css, "style")}\n${inlineSafe(demoCss, "style")}</style>`,
    "</head>",
    '<body class="rv-demo">',
    '<div id="demo-banner" role="note">Demo with made-up data — no Gateway is running</div>',
    '<div id="app"></div>',
    `<script>\n${inlineSafe(js, "script")}</script>`,
    "</body>",
    "</html>",
    "",
  ].join("\n");
  writeFileSync(out, html);
  console.log(`wrote ${relative(root, out)} (${Math.round(html.length / 1024)} KB)`);
}

main().catch((error: unknown) => {
  console.error(error instanceof Error ? error.message : error);
  exit(1);
});
