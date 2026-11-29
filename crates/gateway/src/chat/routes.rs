//! The routes the chat area signs up: `POST /v1/chat/completions`, its
//! token count, and the model server's own routes (S-4.5, S-4.10 to S-4.12).
//! Old-style completions and Responses sign up in `completions/routes.rs`
//! and `responses/routes.rs`.

use std::sync::Arc;

use axum::extract::Request;
use axum::response::Response;
use futures_util::future::BoxFuture;
use linkme::distributed_slice;

use crate::http::Gate;
use serde_json::{Map, Value};

use crate::http::registry::operation::{
    Answer, Content, Marks, Operation, Parameter, RequestBody, Tag, schema,
};
use crate::http::registry::{Access, ROUTES, Route, Scope};

#[distributed_slice(ROUTES)]
#[expect(
    unsafe_code,
    reason = "linkme puts the route in the linker section the registry reads"
)]
static COMPLETIONS: Route = Route {
    method: "POST",
    pattern: "/v1/chat/completions",
    access: Access::KeyOrLoopbackTrust,
    scope: Scope::None,
    handler: completions,
    lists_problems: false,
    doc: Operation {
        id: "create_chat_completion",
        description: "Sends a chat to a local model in OpenAI's chat completions shape and gives its reply, whole or, with `stream` true, as server-sent events. \
            The model named in `model` must be loaded and ready; this call never loads one, and a model still loading gets a refusal. \
            The request and reply are OpenAI's shapes, cleaned up for the model server, so only their main fields are described here. \
            To load a model first, use load_model.",
        tag: Tag::Serving,
        marks: Marks::READ,
        path: &[],
        query: &[],
        headers: &[],
        body: Some(RequestBody {
            schema: schema::<Map<String, Value>>,
            example: include_str!("examples/create_chat_completion-request.json"),
        }),
        answers: &[
            Answer {
                status: 200,
                description: "The model's reply, whole.",
                content: Content::Json {
                    schema: schema::<Map<String, Value>>,
                    example: include_str!("examples/create_chat_completion.json"),
                },
            },
            Answer {
                status: 200,
                description: "The model's reply as server-sent events, when `stream` is true.",
                content: Content::Text {
                    media: "text/event-stream",
                    example: "data: {\"object\":\"chat.completion.chunk\",\"choices\":[{\"index\":0,\"delta\":{\"content\":\"Hello.\"}}]}\n\ndata: [DONE]\n\n",
                },
            },
        ],
    },
};

/// `POST /v1/chat/completions`: reads the body and relays it to a model
/// server ([`super::completions()`]).
fn completions(gate: Arc<Gate>, request: Request) -> BoxFuture<'static, Response> {
    Box::pin(async move { super::completions(&gate, request).await })
}

/// The `model` query parameter of `/props`, `/metrics` and `/slots`.
const MODEL_QUERY: Parameter = Parameter {
    name: "model",
    description: "The model, by its exact or public name; without it, the only model a request could name, else the only one loaded.",
    required: false,
    schema: schema::<String>,
    example: "qwen3-8b",
};

/// What `/props` answers.
const PROPS_ANSWERS: &[Answer] = &[Answer {
    status: 200,
    description: "The model server's details, changed for the Gateway: the model's name in place of its file, the Gateway's version as `build_info`.",
    content: Content::Json {
        schema: schema::<Map<String, Value>>,
        example: r#"{"default_generation_settings": {"n_ctx": 32768}, "total_slots": 1, "model_path": "qwen3-8b", "chat_template": "", "endpoint_props": false, "endpoint_slots": true, "endpoint_metrics": true, "build_info": "runvil-gateway/0.1.0"}"#,
    },
}];

/// What `/metrics` answers.
const METRICS_ANSWERS: &[Answer] = &[Answer {
    status: 200,
    description: "The model server's statistics, as it gives them.",
    content: Content::Text {
        media: "text/plain",
        example: "llamacpp:prompt_tokens_total 120\nllamacpp:tokens_predicted_total 48\n",
    },
}];

/// What `/slots` answers.
const SLOTS_ANSWERS: &[Answer] = &[Answer {
    status: 200,
    description: "The model server's request slots, as it gives them.",
    content: Content::Json {
        schema: schema::<Value>,
        example: r#"[{"id": 0, "is_processing": false}]"#,
    },
}];

/// A read of the model server's own with `id`, `description`, the
/// `model` query parameter and `answers`.
const fn read(
    id: &'static str,
    description: &'static str,
    answers: &'static [Answer],
) -> Operation {
    Operation {
        id,
        description,
        tag: Tag::Serving,
        marks: Marks::READ,
        path: &[],
        query: &[MODEL_QUERY],
        headers: &[],
        body: None,
        answers,
    }
}

/// A body route of the model server's own with `id`, `description`, its
/// body's example and `answers`.
const fn posted(
    id: &'static str,
    description: &'static str,
    example: &'static str,
    answers: &'static [Answer],
) -> Operation {
    Operation {
        id,
        description,
        tag: Tag::Serving,
        marks: Marks::READ,
        path: &[],
        query: &[],
        headers: &[],
        body: Some(RequestBody {
            schema: schema::<Map<String, Value>>,
            example,
        }),
        answers,
    }
}

#[distributed_slice(ROUTES)]
#[expect(
    unsafe_code,
    reason = "linkme puts the route in the linker section the registry reads"
)]
static COUNT_TOKENS: Route = Route {
    method: "POST",
    pattern: "/v1/chat/completions/count_tokens",
    access: Access::KeyOrLoopbackTrust,
    scope: Scope::None,
    handler: count_tokens,
    lists_problems: false,
    doc: posted(
        "count_chat_tokens",
        "Counts the prompt tokens an OpenAI-style chat would use on a loaded local model, with that model's own chat template and tokenizer. \
            It loads, switches and queues nothing: the model named in `model` when it is loaded, else the only one loaded. \
            Chats holding pictures, sound or video cannot be counted. It changes nothing.",
        r#"{"model": "qwen3-8b", "messages": [{"role": "user", "content": "Hello"}]}"#,
        &[Answer {
            status: 200,
            description: "The number of prompt tokens, and the model that counted them.",
            content: Content::Json {
                schema: schema::<Map<String, Value>>,
                example: r#"{"input_tokens": 9, "model": "qwen3-8b"}"#,
            },
        }],
    ),
};

#[distributed_slice(ROUTES)]
#[expect(
    unsafe_code,
    reason = "linkme puts the route in the linker section the registry reads"
)]
static TOKENIZE: Route = Route {
    method: "POST",
    pattern: "/tokenize",
    access: Access::KeyOrLoopbackTrust,
    scope: Scope::None,
    handler: tokenize,
    lists_problems: false,
    doc: posted(
        "tokenize",
        "Turns text into a local model's tokens with its model server's own tokenizer, in llama-server's shapes. \
            The model is the one named in `model`, else the only one a request could name; it must be loaded. It changes nothing.",
        r#"{"model": "qwen3-8b", "content": "hello"}"#,
        &[Answer {
            status: 200,
            description: "The tokens, as the model server gives them.",
            content: Content::Json {
                schema: schema::<Map<String, Value>>,
                example: r#"{"tokens": [14990]}"#,
            },
        }],
    ),
};

#[distributed_slice(ROUTES)]
#[expect(
    unsafe_code,
    reason = "linkme puts the route in the linker section the registry reads"
)]
static DETOKENIZE: Route = Route {
    method: "POST",
    pattern: "/detokenize",
    access: Access::KeyOrLoopbackTrust,
    scope: Scope::None,
    handler: detokenize,
    lists_problems: false,
    doc: posted(
        "detokenize",
        "Turns a local model's tokens back into text with its model server's own tokenizer, in llama-server's shapes. \
            The model is chosen as for tokenize. It changes nothing.",
        r#"{"model": "qwen3-8b", "tokens": [14990]}"#,
        &[Answer {
            status: 200,
            description: "The text, as the model server gives it.",
            content: Content::Json {
                schema: schema::<Map<String, Value>>,
                example: r#"{"content": "hello"}"#,
            },
        }],
    ),
};

/// `/props`' description.
const PROPS_TEXT: &str = "Gives a local model's details from its model server, in llama-server's shape, changed for the Gateway: no file path, nothing of the model server's own page. \
    The model must be loaded. It changes nothing.";

#[distributed_slice(ROUTES)]
#[expect(
    unsafe_code,
    reason = "linkme puts the route in the linker section the registry reads"
)]
static PROPS: Route = Route {
    method: "GET",
    pattern: "/props",
    access: Access::KeyOrLoopbackTrust,
    scope: Scope::None,
    handler: props,
    lists_problems: false,
    doc: read("get_props", PROPS_TEXT, PROPS_ANSWERS),
};

#[distributed_slice(ROUTES)]
#[expect(
    unsafe_code,
    reason = "linkme puts the route in the linker section the registry reads"
)]
static PROPS_SLASH: Route = Route {
    method: "GET",
    pattern: "/props/",
    access: Access::KeyOrLoopbackTrust,
    scope: Scope::None,
    handler: props,
    lists_problems: false,
    doc: read(
        "get_props_with_slash",
        "The same as get_props, for callers that add a trailing slash. It changes nothing. Prefer get_props.",
        PROPS_ANSWERS,
    ),
};

/// `/metrics`' description.
const METRICS_TEXT: &str = "Gives a loaded local model's statistics from its model server, in Prometheus text, as it gives them. \
    The model is the loaded one named in `model` (also by alias), else the only one loaded; none is ever loaded for it. It changes nothing.";

#[distributed_slice(ROUTES)]
#[expect(
    unsafe_code,
    reason = "linkme puts the route in the linker section the registry reads"
)]
static METRICS: Route = Route {
    method: "GET",
    pattern: "/metrics",
    access: Access::KeyOrCookie,
    scope: Scope::Read,
    handler: metrics,
    lists_problems: false,
    doc: read("get_metrics", METRICS_TEXT, METRICS_ANSWERS),
};

#[distributed_slice(ROUTES)]
#[expect(
    unsafe_code,
    reason = "linkme puts the route in the linker section the registry reads"
)]
static METRICS_SLASH: Route = Route {
    method: "GET",
    pattern: "/metrics/",
    access: Access::KeyOrCookie,
    scope: Scope::Read,
    handler: metrics,
    lists_problems: false,
    doc: read(
        "get_metrics_with_slash",
        "The same as get_metrics, for callers that add a trailing slash. It changes nothing. Prefer get_metrics.",
        METRICS_ANSWERS,
    ),
};

/// `/slots`' description.
const SLOTS_TEXT: &str = "Gives a loaded local model's request slots from its model server, in llama-server's shape, as it gives them. \
    The model is chosen as for get_metrics; none is ever loaded for it. It changes nothing.";

#[distributed_slice(ROUTES)]
#[expect(
    unsafe_code,
    reason = "linkme puts the route in the linker section the registry reads"
)]
static SLOTS: Route = Route {
    method: "GET",
    pattern: "/slots",
    access: Access::KeyOrCookie,
    scope: Scope::Read,
    handler: slots,
    lists_problems: false,
    doc: read("get_slots", SLOTS_TEXT, SLOTS_ANSWERS),
};

#[distributed_slice(ROUTES)]
#[expect(
    unsafe_code,
    reason = "linkme puts the route in the linker section the registry reads"
)]
static SLOTS_SLASH: Route = Route {
    method: "GET",
    pattern: "/slots/",
    access: Access::KeyOrCookie,
    scope: Scope::Read,
    handler: slots,
    lists_problems: false,
    doc: read(
        "get_slots_with_slash",
        "The same as get_slots, for callers that add a trailing slash. It changes nothing. Prefer get_slots.",
        SLOTS_ANSWERS,
    ),
};

/// `POST /v1/chat/completions/count_tokens` ([`super::count`]).
fn count_tokens(gate: Arc<Gate>, request: Request) -> BoxFuture<'static, Response> {
    Box::pin(async move { super::count::count_tokens(&gate, request).await })
}

/// `POST /tokenize` ([`super::llama_routes`]).
fn tokenize(gate: Arc<Gate>, request: Request) -> BoxFuture<'static, Response> {
    Box::pin(async move {
        super::llama_routes::tokenizer(&gate, request, super::llama_routes::TOKENIZE).await
    })
}

/// `POST /detokenize` ([`super::llama_routes`]).
fn detokenize(gate: Arc<Gate>, request: Request) -> BoxFuture<'static, Response> {
    Box::pin(async move { super::llama_routes::tokenizer(&gate, request, "/detokenize").await })
}

/// `GET /props` ([`super::llama_routes::props`]).
fn props(gate: Arc<Gate>, request: Request) -> BoxFuture<'static, Response> {
    Box::pin(async move { super::llama_routes::props(&gate, request).await })
}

/// `GET /metrics` ([`super::llama_routes`]).
fn metrics(gate: Arc<Gate>, request: Request) -> BoxFuture<'static, Response> {
    Box::pin(async move { super::llama_routes::statistics(&gate, request, "/metrics").await })
}

/// `GET /slots` ([`super::llama_routes`]).
fn slots(gate: Arc<Gate>, request: Request) -> BoxFuture<'static, Response> {
    Box::pin(async move { super::llama_routes::statistics(&gate, request, "/slots").await })
}
