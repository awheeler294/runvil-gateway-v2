//! Talking to Hugging Face (S-17.4, S-18.1): its address, the token and the
//! redirects.
//!
//! Every request sends `User-Agent: runvil-gateway/<version>`, allows 15
//! seconds to connect and 60 seconds for each read, and follows redirects
//! itself (301, 302, 303, 307 and 308 with a `Location`, at most 20, the
//! method kept). The token goes only to an address with `[hf] base_url`'s
//! scheme, host (letter case aside) and port, with a path inside its path
//! as whole segments; once a redirect leaves that address, the token is not
//! sent again for that request, so a file host never sees it.

use std::fmt;
use std::time::Duration;

use reqwest::header::{AUTHORIZATION, LOCATION, RANGE, USER_AGENT};
use reqwest::redirect::Policy;
use reqwest::{Client, Response, StatusCode, Url};

use crate::llama::github::{chain, outside_client, user_agent};

/// How long making a connection may take (S-18.1).
pub(crate) const CONNECT_TIMEOUT: Duration = Duration::from_secs(15);

/// How long Hugging Face may stay silent in the middle of an answer
/// (S-18.1).
pub(crate) const READ_TIMEOUT: Duration = Duration::from_secs(60);

/// The most redirects one request follows (S-17.4).
const MAX_REDIRECTS: usize = 20;

/// Hugging Face at `[hf] base_url`, with the token a request may carry.
/// Its `Debug` never shows the token.
#[derive(Clone)]
pub(crate) struct Hub {
    base: String,
    base_url: Option<Url>,
    token: Option<String>,
    client: Client,
}

impl fmt::Debug for Hub {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.debug_struct("Hub")
            .field("base", &self.base)
            .field("token", &self.token.as_ref().map(|_| "<hidden>"))
            .finish_non_exhaustive()
    }
}

/// An HTTP client for Hugging Face: 15 seconds to connect, 60 seconds for
/// each read, redirects followed by [`Hub::get`] itself (S-17.3, S-17.4).
pub(crate) fn client() -> Result<Client, String> {
    client_with(CONNECT_TIMEOUT, READ_TIMEOUT)
}

/// An HTTP client with these limits.
pub(crate) fn client_with(connect: Duration, read: Duration) -> Result<Client, String> {
    outside_client()
        .connect_timeout(connect)
        .read_timeout(read)
        .redirect(Policy::none())
        .build()
        .map_err(|error| format!("cannot set up the HTTP client ({error})"))
}

impl Hub {
    /// Hugging Face at `base` (without a trailing `/`), sending `token`
    /// only where S-17.4 allows, with a client of its own.
    pub(crate) fn new(base: &str, token: Option<&str>) -> Result<Self, String> {
        Ok(Self::with_client(client()?, base, token))
    }

    /// The same, through `client` (shared between requests).
    pub(crate) fn with_client(client: Client, base: &str, token: Option<&str>) -> Self {
        Self {
            base: base.trim_end_matches('/').to_owned(),
            base_url: Url::parse(base).ok(),
            token: token
                .map(str::trim)
                .filter(|token| !token.is_empty())
                .map(str::to_owned),
            client,
        }
    }

    /// `[hf] base_url`, without a trailing `/`.
    pub(crate) fn base(&self) -> &str {
        &self.base
    }

    /// Whether the token may go to `url` (S-17.4).
    pub(crate) fn may_carry_token(&self, url: &Url) -> bool {
        let Some(base) = &self.base_url else {
            return false;
        };
        let inside = |base_path: &str, path: &str| {
            let base_path = base_path.trim_end_matches('/');
            base_path.is_empty()
                || path == base_path
                || path
                    .strip_prefix(base_path)
                    .is_some_and(|rest| rest.starts_with('/'))
        };
        url.scheme() == base.scheme()
            && url
                .host_str()
                .zip(base.host_str())
                .is_some_and(|(host, base_host)| host.eq_ignore_ascii_case(base_host))
            && url.port_or_known_default() == base.port_or_known_default()
            && inside(base.path(), url.path())
    }

    /// `GET url`, from byte `from` on when given, following redirects
    /// itself. The answer, or why there was none (for S-17.3's
    /// `contacting Hugging Face: <reason>`).
    pub(crate) async fn get(&self, url: &str, from: Option<u64>) -> Result<Response, String> {
        let mut url =
            Url::parse(url).map_err(|error| format!("{url} is not an address ({error})"))?;
        let mut token_allowed = true;
        for _ in 0..=MAX_REDIRECTS {
            token_allowed = token_allowed && self.may_carry_token(&url);
            let mut request = self
                .client
                .get(url.clone())
                .header(USER_AGENT, user_agent());
            if let Some(from) = from.filter(|from| *from > 0) {
                request = request.header(RANGE, format!("bytes={from}-"));
            }
            if let Some(token) = self.token.as_deref().filter(|_| token_allowed) {
                request = request.header(AUTHORIZATION, format!("Bearer {token}"));
            }
            let response = request.send().await.map_err(|error| chain(&error))?;
            let Some(next) = redirect(&url, &response) else {
                return Ok(response);
            };
            url = next;
        }
        Err(format!("more than {MAX_REDIRECTS} redirects"))
    }
}

/// An answer's body, read with a limit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(crate) enum Body {
    /// The whole body.
    Whole(Vec<u8>),
    /// Its first bytes: the body is longer than the limit, and the rest was
    /// not read.
    Cut(Vec<u8>),
}

/// `response`'s body, at most `max` bytes of it, so a huge answer never
/// fills the memory; or why it broke off.
pub(crate) async fn read_at_most(mut response: Response, max: usize) -> Result<Body, String> {
    let mut body = Vec::new();
    while let Some(chunk) = response.chunk().await.map_err(|error| chain(&error))? {
        let room = max - body.len();
        if chunk.len() > room {
            body.extend_from_slice(&chunk[..room]);
            return Ok(Body::Cut(body));
        }
        body.extend_from_slice(&chunk);
    }
    Ok(Body::Whole(body))
}

/// Where `response` to a request for `url` redirects to, if it does.
fn redirect(url: &Url, response: &Response) -> Option<Url> {
    let redirecting = matches!(
        response.status(),
        StatusCode::MOVED_PERMANENTLY
            | StatusCode::FOUND
            | StatusCode::SEE_OTHER
            | StatusCode::TEMPORARY_REDIRECT
            | StatusCode::PERMANENT_REDIRECT
    );
    if !redirecting {
        return None;
    }
    let location = response.headers().get(LOCATION)?.to_str().ok()?;
    url.join(location).ok()
}

/// `part` percent-encoded as one path part: every byte but ASCII letters,
/// digits, `-`, `.`, `_` and `~` written `%XX` (S-17.3).
pub(crate) fn encode_part(part: &str) -> String {
    use std::fmt::Write as _;
    part.bytes().fold(String::new(), |mut text, byte| {
        if byte.is_ascii_alphanumeric() || b"-._~".contains(&byte) {
            text.push(char::from(byte));
        } else {
            let _ = write!(text, "%{byte:02X}");
        }
        text
    })
}

/// `path` (parts separated by `/`) with each part percent-encoded.
pub(crate) fn encode_path(path: &str) -> String {
    path.split('/')
        .map(encode_part)
        .collect::<Vec<_>>()
        .join("/")
}
