//! The fake GitHub's routes.

use std::path::PathBuf;
use std::sync::Arc;

use axum::Router;
use axum::body::Bytes;
use axum::extract::{Request, State};
use axum::http::header;
use axum::response::Response;
use serde_json::{Value, json};

use super::{Asset, CONFIG_FILE, GithubConfig, REPO, Release};
use crate::http::{Received, Transfer, WebArgs, answer, percent_decode, rule_answer, transfer};
use crate::rule::RuleCounts;
use crate::sha256_hex;

/// What the routes share.
#[derive(Debug)]
struct Shared {
    root: PathBuf,
    port: u16,
    /// The assets host's port (downloads redirected there).
    assets_port: u16,
    rules: RuleCounts,
}

/// The routers for the fake started with `args`: GitHub itself, and the
/// assets host that serves `/release-assets/<tag>/<name>` when downloads
/// are redirected.
pub(super) fn app(args: WebArgs) -> (Router, Router) {
    let shared = Arc::new(Shared {
        root: args.root,
        port: args.port,
        assets_port: args.file_port,
        rules: RuleCounts::default(),
    });
    (
        Router::new()
            .fallback(route)
            .with_state(Arc::clone(&shared)),
        Router::new().fallback(assets_route).with_state(shared),
    )
}

/// Records the request on `port`, reads the settings and applies the rules;
/// the answer when one of those decides it.
fn prepare(shared: &Shared, received: &Received, port: u16) -> Result<GithubConfig, Box<Response>> {
    received.record(&shared.root, port, None);
    let config: GithubConfig = crate::read_json_or_default(&shared.root.join(CONFIG_FILE))
        .map_err(|error| Box::new(answer(500, &[], format!("fake-github: {error}"))))?;
    match shared
        .rules
        .pick(&config.rules, &received.method, &received.path)
    {
        Some(rule) => Err(Box::new(rule_answer(&rule))),
        None => Ok(config),
    }
}

/// The request's path parts, with `%XX` escapes decoded.
fn path_parts(received: &Received) -> Vec<String> {
    received
        .path
        .trim_start_matches('/')
        .trim_end_matches('/')
        .split('/')
        .map(percent_decode)
        .collect()
}

/// Every request to the assets host: recorded first, then answered.
async fn assets_route(State(shared): State<Arc<Shared>>, request: Request) -> Response {
    let received = Received::read(request).await;
    let config = match prepare(&shared, &received, shared.assets_port) {
        Ok(config) => config,
        Err(answer) => return *answer,
    };
    let parts = path_parts(&received);
    let parts: Vec<&str> = parts.iter().map(String::as_str).collect();
    let read = matches!(received.method.as_str(), "GET" | "HEAD");
    match parts.as_slice() {
        ["release-assets", tag, name] if read => {
            download(&shared, &config, &received, tag, name, true)
        }
        _ => not_found(),
    }
}

/// GitHub's JSON answer.
fn github_json(status: u16, value: &Value, link: Option<&str>) -> Response {
    let mut headers = vec![("content-type", "application/json; charset=utf-8")];
    if let Some(link) = link {
        headers.push(("link", link));
    }
    answer(status, &headers, value.to_string())
}

fn not_found() -> Response {
    github_json(
        404,
        &json!({"message": "Not Found", "documentation_url": "https://docs.github.com/rest", "status": "404"}),
        None,
    )
}

/// Every request: recorded first, then answered.
async fn route(State(shared): State<Arc<Shared>>, request: Request) -> Response {
    let received = Received::read(request).await;
    let config = match prepare(&shared, &received, shared.port) {
        Ok(config) => config,
        Err(answer) => return *answer,
    };
    let parts = path_parts(&received);
    let parts: Vec<&str> = parts.iter().map(String::as_str).collect();
    let get = received.method == "GET";
    let read = get || received.method == "HEAD";
    let full = config.repo.as_deref().unwrap_or(REPO);
    let (owner, repo) = full.split_once('/').unwrap_or_default();
    match parts.as_slice() {
        ["repos", o, r, "releases"] if get && *o == owner && *r == repo => {
            list(&shared, &config, &received)
        }
        ["repos", o, r, "releases", "latest"] if get && *o == owner && *r == repo => config
            .releases
            .iter()
            .find(|release| !release.draft && !release.prerelease)
            .map_or_else(not_found, |release| {
                github_json(200, &release_json(&shared, full, release), None)
            }),
        ["repos", o, r, "releases", "tags", tag] if get && *o == owner && *r == repo => config
            .releases
            .iter()
            .find(|release| release.tag_name == *tag)
            .map_or_else(not_found, |release| {
                github_json(200, &release_json(&shared, full, release), None)
            }),
        [o, r, "releases", "download", tag, name] if read && *o == owner && *r == repo => {
            download(&shared, &config, &received, tag, name, false)
        }
        _ => not_found(),
    }
}

fn list(shared: &Shared, config: &GithubConfig, received: &Received) -> Response {
    let number = |name: &str, default: usize| {
        received
            .query_value(name)
            .and_then(|value| value.parse::<usize>().ok())
            .filter(|value| *value > 0)
            .unwrap_or(default)
    };
    let per_page = number("per_page", 30).min(100);
    let page = number("page", 1);
    let all = &config.releases;
    let start = per_page.saturating_mul(page - 1).min(all.len());
    let end = (start + per_page).min(all.len());
    let releases: Vec<Value> = all[start..end]
        .iter()
        .map(|release| release_json(shared, config.repo.as_deref().unwrap_or(REPO), release))
        .collect();
    // As GitHub does: while there are more pages, the next one and the last.
    let address = |page: usize| {
        format!(
            "<http://127.0.0.1:{}/repos/{}/releases?per_page={per_page}&page={page}>",
            shared.port,
            config.repo.as_deref().unwrap_or(REPO)
        )
    };
    let last = all.len().div_ceil(per_page).max(1);
    let link = (end < all.len()).then(|| {
        format!(
            "{}; rel=\"next\", {}; rel=\"last\"",
            address(page + 1),
            address(last)
        )
    });
    github_json(200, &Value::Array(releases), link.as_deref())
}

/// A release file's bytes, if it has a file on disk.
fn asset_bytes(shared: &Shared, asset: &Asset) -> Option<Bytes> {
    let file = asset.file.as_ref()?;
    std::fs::read(shared.root.join(file)).ok().map(Bytes::from)
}

fn release_json(shared: &Shared, repo: &str, release: &Release) -> Value {
    let assets: Vec<Value> = release
        .assets
        .iter()
        .enumerate()
        .map(|(index, asset)| {
            let bytes = asset_bytes(shared, asset);
            let size = asset
                .size
                .or_else(|| bytes.as_ref().map(|bytes| bytes.len() as u64))
                .unwrap_or(0);
            let digest = match asset.digest.as_deref() {
                Some("none") => Value::Null,
                Some("wrong") => json!(format!("sha256:{}", sha256_hex(b"not this file"))),
                Some(given) => json!(given),
                None => bytes.map_or(Value::Null, |bytes| {
                    json!(format!("sha256:{}", sha256_hex(&bytes)))
                }),
            };
            json!({
                "id": index + 1,
                "name": asset.name,
                "label": "",
                "content_type": "application/zip",
                "state": "uploaded",
                "size": size,
                "digest": digest,
                "created_at": release.published_at,
                "updated_at": release.published_at,
                "browser_download_url": format!(
                    "http://127.0.0.1:{}/{repo}/releases/download/{}/{}",
                    shared.port, release.tag_name, asset.name
                ),
            })
        })
        .collect();
    json!({
        "tag_name": release.tag_name,
        "name": release.name.clone().unwrap_or_else(|| release.tag_name.clone()),
        "draft": release.draft,
        "prerelease": release.prerelease,
        "created_at": release.published_at,
        "published_at": release.published_at,
        "html_url": format!("https://github.com/{repo}/releases/tag/{}", release.tag_name),
        "body": release.body,
        "assets": assets,
    })
}

/// A release file. On GitHub itself with `redirect_downloads` set, a 302 to
/// the assets host; otherwise the bytes.
fn download(
    shared: &Shared,
    config: &GithubConfig,
    received: &Received,
    tag: &str,
    name: &str,
    on_assets_host: bool,
) -> Response {
    let asset = config
        .releases
        .iter()
        .filter(|release| release.tag_name == tag)
        .flat_map(|release| &release.assets)
        .find(|asset| asset.name == name);
    let found = asset.and_then(|asset| asset_bytes(shared, asset).map(|bytes| (asset, bytes)));
    let Some((asset, bytes)) = found else {
        return answer(404, &[("content-type", "text/plain")], "Not Found");
    };
    if config.redirect_downloads && !on_assets_host {
        let location = format!(
            "http://127.0.0.1:{}/release-assets/{tag}/{name}",
            shared.assets_port
        );
        return answer(302, &[("location", &location)], "");
    }
    transfer(&Transfer {
        data: bytes,
        range: received.header(header::RANGE),
        head: received.method == "HEAD",
        bytes_per_second: asset.bytes_per_second,
        ..Transfer::default()
    })
}
