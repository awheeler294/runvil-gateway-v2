// Made by `cargo xtask docs` from docs/openapi.json; do not edit by hand.

/** The paths the Gateway documents for each method (E-2.5); the page calls only these. */
export interface Routes {
  GET:
    | "/admin/caches"
    | `/admin/caches/${string}`
    | "/admin/config"
    | "/admin/config-dirty"
    | "/admin/config-log"
    | "/admin/config-pending"
    | "/admin/downloads"
    | "/admin/env"
    | "/admin/folders"
    | "/admin/folders/suggested"
    | `/admin/hf/model/${string}/${string}`
    | `/admin/hf/model/${string}/${string}/readme`
    | `/admin/hf/model/${string}/${string}/versions`
    | "/admin/hf/search"
    | "/admin/library"
    | "/admin/llama/backend"
    | "/admin/llama/release-notes"
    | "/admin/llama/update"
    | "/admin/load-progress"
    | "/admin/local-models"
    | "/admin/model-info"
    | "/admin/model-path"
    | "/admin/orphans"
    | "/admin/profiles"
    | "/admin/progress"
    | `/admin/settings/${string}`
    | "/admin/status"
    | "/admin/system"
    | "/auth"
    | "/config"
    | "/config/"
    | `/config/${string}`
    | "/health"
    | "/openapi.json"
    | "/v1/models";
  POST:
    | "/admin/caches/clear"
    | "/admin/config-apply"
    | "/admin/config-revert"
    | "/admin/downloads"
    | "/admin/library/remove"
    | "/admin/library/remove-preview"
    | "/admin/llama/backend"
    | "/admin/llama/install"
    | "/admin/llama/update"
    | "/admin/load-model"
    | "/admin/local-models"
    | "/admin/reveal"
    | "/admin/switch-profile"
    | "/admin/unload-model"
    | "/shutdown"
    | "/v1/chat/completions";
  PUT:
    | "/admin/config"
    | "/admin/local-models"
    | `/admin/settings/${string}`;
  PATCH:
    | "/admin/local-models"
    | `/admin/settings/${string}`;
  DELETE:
    | `/admin/downloads/${string}`
    | "/admin/local-models";
}

/** A method the Gateway documents. */
export type Method = keyof Routes;
