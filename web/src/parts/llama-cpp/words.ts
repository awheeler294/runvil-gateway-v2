// The llama.cpp section's words (S-20.31), as the owner's approved sketch
// has them (sketches/llama-cpp.html, decision 280): the builds' names, the
// sizes, the age, the three questions and what the page says when a job it
// followed ends.

import type { Job } from "./read.ts";

/** The note below llama.cpp on Engines (S-22.25, the owner's decision 623). */
export const LATER_ENGINES = "More engines are planned: SGLang, vLLM and AMD's NPU engine. They are coming in a later version.";

/** Each build's name; "auto" is the automatic choice. */
const LABELS: Readonly<Record<string, string>> = {
  auto: "Automatic (recommended)",
  cpu: "Processor only",
  cuda: "NVIDIA (CUDA)",
  rocm: "AMD (ROCm)",
  vulkan: "Vulkan (any graphics card)",
  metal: "Apple (Metal)",
};

/** The CUDA version in a build's file name, such as `12.4` in `…-cuda-12.4-x64.zip`. */
const CUDA_VERSION = /-cuda-(\d+(?:\.\d+)*)-/;

/**
 * A build's name; a CUDA build's names its CUDA version when its file name
 * (`asset`) gives one, as the sketch's "NVIDIA (CUDA 12.4)".
 */
export function buildLabel(backend: string, asset: string | null = null): string {
  const version = backend === "cuda" ? asset?.match(CUDA_VERSION)?.[1] : undefined;
  return version === undefined ? (LABELS[backend] ?? backend) : `NVIDIA (CUDA ${version})`;
}

/** A download size: whole MB (10⁶ bytes) below 1 GB, else GB (10⁹) with two decimals. */
export function sizeText(bytes: number): string {
  if (bytes >= 1e9) {
    return `${(bytes / 1e9).toFixed(2)} GB`;
  }
  const mb = bytes / 1e6;
  return `${mb < 1 ? mb.toFixed(1) : Math.round(mb).toString()} MB`;
}

/** How old the install is, from `age_days`. */
export function ageText(days: number | null): string | null {
  if (days === null) {
    return null;
  }
  if (days === 0) {
    return "installed today";
  }
  return days === 1 ? "installed 1 day ago" : `installed ${days} days ago`;
}

/** Over this many bytes, a download is confirmed first (S-13.10). */
export const LARGE_BYTES = 1_000_000_000;

/** Whether a download of `bytes` must be confirmed (S-13.10). */
export function isLarge(bytes: number | null): boolean {
  return bytes !== null && bytes > LARGE_BYTES;
}

/** The large-download question. */
export function largeQuestion(bytes: number): string {
  return `This build is a large download (${sizeText(bytes)}). Download it?`;
}

/** The question before cutting off a reply (S-13.25's `force`). */
export const FORCE_QUESTION = "A model is answering now. Updating stops it and cuts off its reply. Update anyway?";

/** The question before replacing the folder (S-13.42's `replace`). */
export const REPLACE_QUESTION = "The llama.cpp folder already holds other files. Installing replaces what is there now. Go on?";

/** The job card's title. */
export function jobTitle(operation: Job["operation"]): string {
  switch (operation) {
    case "install":
      return "Installing llama.cpp";
    case "update":
      return "Updating llama.cpp";
    case "switch":
      return "Switching llama.cpp";
    default:
      return "llama.cpp";
  }
}

/** What the page says when a job it followed ended. */
export interface Outcome {
  readonly kind: "ok" | "error";
  readonly lines: readonly string[];
}

/**
 * The end of `job`, in the sketch's words: "… is in place. Load your models
 * again to use it." when `reload_required` (S-20.31), else "… is installed."
 * after an install and "… is in place." after an update or switch; a
 * failure's message and its reason.
 */
export function outcome(job: Job): Outcome {
  if (job.state === "error") {
    const lines = [job.message, job.error].filter((line) => line !== null && line !== "") as string[];
    return { kind: "error", lines: lines.length > 0 ? lines : ["The llama.cpp job failed."] };
  }
  const tag = job.toTag === null ? "llama.cpp" : `llama.cpp ${job.toTag}`;
  if (job.reloadRequired) {
    return { kind: "ok", lines: [`${tag} is in place. Load your models again to use it.`] };
  }
  return { kind: "ok", lines: [job.operation === "install" ? `${tag} is installed.` : `${tag} is in place.`] };
}

/** What the install card says, by where the program in use came from. */
export function sourceText(source: string): string {
  return source === "path"
    ? "A llama-server found on PATH is used. The Gateway has no llama.cpp install of its own."
    : "No llama.cpp was found. Local models cannot load until one is installed.";
}

/** The line after the changes shown, when there are more. */
export function moreText(more: number): string {
  return `and ${more} more change${more === 1 ? "" : "s"}, not shown`;
}
