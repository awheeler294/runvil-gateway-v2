// Made by `cargo xtask docs` from docs/openapi.json; do not edit by hand.

/** The paths the Gateway documents for each method (E-2.5); the page calls only these. */
export interface Routes {
  GET:
    | "/admin/aliases"
    | `/admin/aliases/${string}`
    | "/admin/api-keys"
    | "/admin/caches"
    | `/admin/caches/${string}`
    | "/admin/cloud-models"
    | "/admin/config"
    | "/admin/config-dirty"
    | "/admin/config-log"
    | "/admin/config-pending"
    | "/admin/downloads"
    | "/admin/endpoints"
    | `/admin/endpoints/${string}`
    | "/admin/env"
    | "/admin/folders"
    | "/admin/folders/suggested"
    | `/admin/hf/model/${string}/${string}`
    | `/admin/hf/model/${string}/${string}/readme`
    | `/admin/hf/model/${string}/${string}/versions`
    | `/admin/hf/relay/${string}/${string}`
    | "/admin/hf/search"
    | "/admin/hf/token"
    | "/admin/library"
    | "/admin/llama/backend"
    | "/admin/llama/options"
    | "/admin/llama/release-notes"
    | "/admin/llama/update"
    | "/admin/load-progress"
    | "/admin/local-models"
    | "/admin/logs"
    | "/admin/logs/export"
    | "/admin/logs/sources"
    | "/admin/model-chat-template"
    | "/admin/model-info"
    | "/admin/model-path"
    | "/admin/models"
    | "/admin/orphans"
    | "/admin/profiles"
    | `/admin/profiles/${string}`
    | "/admin/progress"
    | "/admin/requests"
    | `/admin/requests/${string}`
    | "/admin/schema"
    | "/admin/secrets"
    | `/admin/settings/${string}`
    | "/admin/status"
    | "/admin/system"
    | "/auth"
    | "/config"
    | "/config/"
    | `/config/${string}`
    | "/docs"
    | "/health"
    | "/metrics"
    | "/metrics/"
    | "/models"
    | "/models/"
    | "/openapi.json"
    | "/props"
    | "/props/"
    | "/slots"
    | "/slots/"
    | "/v1/models"
    | "/v1/models/"
    | `/v1/models/${string}`
    | "/v1/realtime";
  POST:
    | "/admin/aliases"
    | "/admin/api-keys"
    | "/admin/caches/clear"
    | "/admin/cloud-models/refresh"
    | "/admin/config-apply"
    | "/admin/config-revert"
    | "/admin/downloads"
    | `/admin/endpoints/${string}`
    | "/admin/hf/token/validate"
    | "/admin/identity"
    | "/admin/library/remove"
    | "/admin/library/remove-preview"
    | "/admin/llama/backend"
    | "/admin/llama/install"
    | "/admin/llama/update"
    | "/admin/load-model"
    | "/admin/local-models"
    | "/admin/models"
    | "/admin/profiles"
    | "/admin/reveal"
    | "/admin/switch-profile"
    | "/admin/unload-model"
    | "/admin/validate-chat-template"
    | "/detokenize"
    | "/models/load"
    | "/models/unload"
    | "/shutdown"
    | "/tokenize"
    | "/v1/chat/completions"
    | "/v1/chat/completions/count_tokens"
    | "/v1/completions"
    | "/v1/messages"
    | "/v1/messages/count_tokens"
    | "/v1/responses"
    | "/v1/tools/web_search";
  PUT:
    | `/admin/aliases/${string}`
    | "/admin/config"
    | "/admin/hf/token"
    | "/admin/local-models"
    | "/admin/models"
    | `/admin/profiles/${string}`
    | `/admin/secrets/${string}`
    | `/admin/settings/${string}`;
  PATCH:
    | `/admin/aliases/${string}`
    | `/admin/endpoints/${string}`
    | "/admin/local-models"
    | "/admin/models"
    | `/admin/profiles/${string}`
    | `/admin/settings/${string}`;
  DELETE:
    | `/admin/aliases/${string}`
    | `/admin/api-keys/${string}`
    | `/admin/downloads/${string}`
    | `/admin/endpoints/${string}`
    | "/admin/hf/token"
    | "/admin/local-models"
    | "/admin/models"
    | `/admin/profiles/${string}`
    | "/admin/requests"
    | `/admin/secrets/${string}`;
}

/** A method the Gateway documents. */
export type Method = keyof Routes;
