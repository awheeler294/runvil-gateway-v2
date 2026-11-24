// Made by `cargo xtask docs` from docs/openapi.json; do not edit by hand.
// More of the Gateway's named shapes (E-2.1), split from api.ts for the
// 500-line limit and exported from there.

/** `thinking` in the model list (S-6.21, C-5.1). */
export type Thinking = "never" | "always" | "switchable";

/** The model to unload (S-10.8). */
export interface UnloadRequest {
  model: string;
  force?: boolean;
}

/** `POST /admin/unload-model`'s answer (S-10.8). */
export interface UnloadedModel {
  status: string;
  model: string;
  was_loaded: boolean;
}

/** One variable (S-2.3). */
export interface Variable {
  name: string;
  set: boolean;
  hint: string | null;
  used_by: string[];
}
