// The Caches card's words (S-20.33), as the owner's approved sketch has them
// (sketches/models-on-computer.html, decision 280): each cache's name, the
// sizes, entry counts, the models folder's warning, the question before
// Clear and what the page says after it.

/** The Hugging Face rows: the only ones with contents (S-19.37). */
export const HF_KEYS: readonly string[] = ["hf_xet", "hf_assets", "hf_datasets", "hf_hub"];

/** The models folder: ticked only by hand (S-19.34, S-20.33). */
export const MODELS_KEY = "gateway_models";

/** Each cache's name on the card; an unknown key reads as itself. */
const NAMES: Readonly<Record<string, string>> = {
  gateway_models: "Models folder (Gateway downloads)",
  gateway_runtime: "Runtime files (Gateway)",
  gateway_llama_cpp: "llama.cpp install (Gateway)",
  gateway_logs: "Logs (Gateway)",
  hf_hub: "Hugging Face cache",
  hf_xet: "Hugging Face Xet files",
  hf_assets: "Hugging Face assets",
  hf_datasets: "Hugging Face datasets",
  uv: "uv (Python packages)",
  pip: "pip (Python packages)",
  npm: "npm (JavaScript packages)",
  bun: "Bun (JavaScript packages)",
  torch_inductor: "PyTorch Inductor (compiled kernels)",
  torch_extensions: "PyTorch extensions (compiled)",
  triton: "Triton (compiled kernels)",
  cuda: "CUDA compute cache",
  numba: "Numba (compiled code)",
  matplotlib: "Matplotlib (font lists)",
  vllm: "vLLM",
};

/** A cache's name. */
export function cacheName(key: string): string {
  return NAMES[key] ?? key;
}

/** A size: GB (10⁹ bytes) with one decimal, whole MB below 1 GB, whole KB below 1 MB. */
export function sizeText(bytes: number): string {
  if (bytes >= 999_500_000) {
    return `${(bytes / 1e9).toFixed(1)} GB`;
  }
  if (bytes >= 999_500) {
    return `${Math.round(bytes / 1e6)} MB`;
  }
  return `${Math.round(bytes / 1e3)} KB`;
}

/** The free space beside the card's title. */
export function freeText(bytes: number): string {
  return `Free space: ${sizeText(bytes)}`;
}

/** A row's entry count. */
export function entriesText(count: number): string {
  return count === 1 ? "1 entry" : `${count} entries`;
}

/** Under the models folder, when it can be ticked (the sketch's words). */
export const MODELS_WARNING = "Never ticked for you. Clearing it deletes every model in it, files you put there by hand included.";

/** The question before Clear (the sketch's words). */
export const QUESTION = "Delete these? This cannot be undone.";

/** Under the question, with the models folder ticked (the sketch's words). */
export const MODELS_NOTE = "Models named by their own path in the settings are kept.";

/** One line of the question: the cache and what a clear would remove now. */
export function questionLine(key: string, bytes: number): string {
  const line = `${cacheName(key)} (${sizeText(bytes)})`;
  return key === MODELS_KEY ? `${line}, files you put there by hand included` : line;
}

/** What the page says after Clear (the sketch's "Freed 800 MB from 1 cache. No errors."). */
export function freedText(bytes: number, caches: number, errors: number): string {
  const freed = `Freed ${sizeText(bytes)} from ${caches} cache${caches === 1 ? "" : "s"}.`;
  return errors === 0 ? `${freed} No errors.` : freed;
}

/** After a Clear that got no answer (a time limit, the network, the bridge). */
export const CLEAR_UNKNOWN = "Clear's result is not known: it may still be running. The sizes were asked again.";

/** While the first sizes are on their way. */
export const LOADING = "Measuring the caches…";

/** When the sizes could not be read (the reason is a notice). */
export const FAILED = "The cache sizes could not be read.";

/** When no cache has a folder. */
export const NO_ROWS = "No caches were found on this computer.";

/** When a row is still measured in the background (S-19.49's `refreshing`). */
export const REFRESHING = "Some caches are still being measured; Refresh shows their newest sizes.";

/** A breakdown on its way. */
export const CONTENTS_LOADING = "Reading its contents…";

/** A breakdown that could not be read. */
export const CONTENTS_FAILED = "Its contents could not be read.";

/** An empty breakdown. */
export const CONTENTS_EMPTY = "Nothing in it.";

/** A breakdown that ran out of time (`truncated`, decision 315). */
export const CONTENTS_TRUNCATED = "Measuring ran out of time, so this list or some sizes are short.";
