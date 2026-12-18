//! Bounded blocking HTTP client used by all network code.
//!
//! Every limit is explicit: timeout, response body size, redirect count, and header size.
//! Non-2xx statuses are data, not errors: callers need the status and body of 403 and 429.

use std::fmt;
use std::time::Duration;

use ureq::http::{HeaderMap, HeaderValue, Method, Request, Uri};
use ureq::{Agent, Error as UreqError, ResponseExt};

/// Hard cap on response header bytes accepted by the client.
pub const MAX_RESPONSE_HEADER_BYTES: usize = 64 * 1024;

/// One bounded HTTP request. All fields are required so no option stays implicit.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FetchRequest {
    pub method: String,
    pub url: String,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
    pub timeout: Duration,
    pub max_body_bytes: usize,
    pub follow_redirects: bool,
    pub max_redirects: u32,
}

/// A completed HTTP exchange, for any status code.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FetchedResponse {
    pub status: u16,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
    pub url: String,
}

/// A transport, limit, timeout, or request configuration failure.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FetchError {
    InvalidUrl(String),
    UnsupportedScheme(String),
    InvalidRequest(String),
    Timeout,
    Network(String),
    TooLarge { limit: u64 },
    RedirectLimit(u32),
}

impl fmt::Display for FetchError {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            FetchError::InvalidUrl(url) => write!(formatter, "invalid URL: {url}"),
            FetchError::UnsupportedScheme(scheme) => {
                write!(formatter, "unsupported URL scheme: {scheme}")
            }
            FetchError::InvalidRequest(reason) => write!(formatter, "invalid request: {reason}"),
            FetchError::Timeout => write!(formatter, "request timed out"),
            FetchError::Network(reason) => write!(formatter, "network error: {reason}"),
            FetchError::TooLarge { limit } => {
                write!(formatter, "response body is larger than {limit} bytes")
            }
            FetchError::RedirectLimit(limit) => {
                write!(formatter, "redirect limit of {limit} reached")
            }
        }
    }
}

impl std::error::Error for FetchError {}

/// Transport seam. Production uses [`UreqFetcher`]; tests use a fake or a local server.
pub trait Fetcher: Send + Sync {
    fn fetch(&self, request: &FetchRequest) -> Result<FetchedResponse, FetchError>;
}

/// Blocking `ureq` transport with the project's explicit defaults.
pub struct UreqFetcher {
    agent: Agent,
}

impl UreqFetcher {
    pub fn new() -> UreqFetcher {
        let config = Agent::config_builder()
            .http_status_as_error(false)
            .https_only(false)
            .max_redirects(0)
            .max_redirects_will_error(true)
            .max_response_header_size(MAX_RESPONSE_HEADER_BYTES)
            .build();
        UreqFetcher {
            agent: Agent::new_with_config(config),
        }
    }
}

impl Default for UreqFetcher {
    fn default() -> Self {
        UreqFetcher::new()
    }
}

impl Fetcher for UreqFetcher {
    fn fetch(&self, request: &FetchRequest) -> Result<FetchedResponse, FetchError> {
        let uri = validate_url(&request.url)?;
        let redirects = redirect_budget(request)?;
        let method = Method::from_bytes(request.method.as_bytes()).map_err(|_| {
            FetchError::InvalidRequest(format!("invalid method: {}", request.method))
        })?;
        let mut builder = Request::builder().method(method).uri(uri);
        for (name, value) in &request.headers {
            builder = builder.header(name.as_str(), value.as_str());
        }
        let http_request = builder
            .body(request.body.as_slice())
            .map_err(|error| FetchError::InvalidRequest(error.to_string()))?;
        let http_request_config = self
            .agent
            .configure_request(http_request)
            .http_status_as_error(false)
            .max_redirects(redirects)
            .max_redirects_will_error(true)
            .timeout_global(Some(request.timeout))
            .build();
        let mut response = self
            .agent
            .run(http_request_config)
            .map_err(|error| map_transport_error(error, redirects))?;
        let status = response.status().as_u16();
        let url = response.get_uri().to_string();
        let headers = collect_headers(response.headers());
        let body = response
            .body_mut()
            .with_config()
            .limit(request.max_body_bytes as u64)
            .read_to_vec()
            .map_err(map_body_error)?;
        let fetched = FetchedResponse {
            status,
            headers,
            body,
            url,
        };
        debug_assert!(fetched.body.len() <= request.max_body_bytes);
        Ok(fetched)
    }
}

fn validate_url(url: &str) -> Result<Uri, FetchError> {
    let uri: Uri = url
        .parse()
        .map_err(|_| FetchError::InvalidUrl(url.to_string()))?;
    let Some(scheme) = uri.scheme_str() else {
        return Err(FetchError::InvalidUrl(url.to_string()));
    };
    if scheme != "http" && scheme != "https" {
        return Err(FetchError::UnsupportedScheme(scheme.to_string()));
    }
    if uri.host().is_none() {
        return Err(FetchError::InvalidUrl(url.to_string()));
    }
    debug_assert!(scheme == "http" || scheme == "https");
    debug_assert!(uri.host().is_some());
    Ok(uri)
}

/// Zero redirects means ureq returns the redirect response as is.
fn redirect_budget(request: &FetchRequest) -> Result<u32, FetchError> {
    if !request.follow_redirects {
        return Ok(0);
    }
    if request.max_redirects == 0 {
        return Err(FetchError::InvalidRequest(
            "max_redirects must be positive when following redirects".to_string(),
        ));
    }
    Ok(request.max_redirects)
}

fn collect_headers(headers: &HeaderMap) -> Vec<(String, String)> {
    let mut collected = Vec::with_capacity(headers.len());
    for (name, value) in headers {
        collected.push((name.as_str().to_string(), header_value(value)));
    }
    debug_assert_eq!(collected.len(), headers.len());
    collected
}

fn header_value(value: &HeaderValue) -> String {
    match value.to_str() {
        Ok(text) => text.to_string(),
        Err(_) => String::from_utf8_lossy(value.as_bytes()).into_owned(),
    }
}

fn map_transport_error(error: UreqError, max_redirects: u32) -> FetchError {
    match error {
        UreqError::Timeout(_) => FetchError::Timeout,
        UreqError::TooManyRedirects => FetchError::RedirectLimit(max_redirects),
        UreqError::BodyExceedsLimit(limit) => FetchError::TooLarge { limit },
        UreqError::Io(error) if error.kind() == std::io::ErrorKind::TimedOut => FetchError::Timeout,
        other => FetchError::Network(other.to_string()),
    }
}

fn map_body_error(error: UreqError) -> FetchError {
    match error {
        UreqError::Timeout(_) => FetchError::Timeout,
        UreqError::BodyExceedsLimit(limit) => FetchError::TooLarge { limit },
        UreqError::Io(error) if error.kind() == std::io::ErrorKind::TimedOut => FetchError::Timeout,
        other => FetchError::Network(other.to_string()),
    }
}
