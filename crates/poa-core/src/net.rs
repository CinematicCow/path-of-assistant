//! Bounded blocking HTTP client used by all network code.
//!
//! Every limit is explicit: timeout, response body size, redirect count, and header size.
//! Non-2xx statuses are data, not errors: callers need the status and body of 403 and 429.
//! URLs are checked before any connection: HTTPS everywhere, or plaintext HTTP to loopback.

use std::fmt;
use std::net::IpAddr;
use std::time::Duration;

use ureq::http::{HeaderMap, HeaderValue, Method, Request, Uri};
use ureq::{Agent, Error as UreqError, ResponseExt};

/// Hard cap on response header bytes accepted by the client.
pub const MAX_RESPONSE_HEADER_BYTES: usize = 64 * 1024;

/// Hard cap on a request URL. A larger URL is a mistake and is rejected before parsing.
pub const MAX_URL_BYTES: usize = 8 * 1024;

/// Hard cap on a response body a caller may request.
pub const MAX_BODY_BYTES: usize = 64 * 1024 * 1024;

/// Hard cap on redirects a caller may request.
pub const MAX_REDIRECTS: u32 = 20;

/// Shortest accepted request timeout.
pub const MIN_TIMEOUT_MILLIS: u64 = 1;

/// Longest accepted request timeout.
pub const MAX_TIMEOUT_SECONDS: u64 = 600;

/// One bounded HTTP request. All fields are required so no option stays implicit.
#[derive(Clone, PartialEq, Eq)]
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

impl fmt::Debug for FetchRequest {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("FetchRequest")
            .field("method", &self.method)
            .field("url", &RedactedUrl(&self.url))
            .field("headers", &HeaderNames(&self.headers))
            .field("body_bytes", &self.body.len())
            .field("timeout", &self.timeout)
            .field("max_body_bytes", &self.max_body_bytes)
            .field("follow_redirects", &self.follow_redirects)
            .field("max_redirects", &self.max_redirects)
            .finish()
    }
}

/// A completed HTTP exchange, for any status code.
#[derive(Clone, PartialEq, Eq)]
pub struct FetchedResponse {
    pub status: u16,
    pub headers: Vec<(String, String)>,
    pub body: Vec<u8>,
    pub url: String,
}

impl fmt::Debug for FetchedResponse {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        formatter
            .debug_struct("FetchedResponse")
            .field("status", &self.status)
            .field("headers", &HeaderNames(&self.headers))
            .field("body_bytes", &self.body.len())
            .field("url", &RedactedUrl(&self.url))
            .finish()
    }
}

/// A transport, limit, timeout, or request configuration failure.
///
/// URL-bearing variants hold redacted URLs: credentials and query strings are removed
/// before an error is built.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum FetchError {
    InvalidUrl(String),
    CredentialsInUrl,
    InsecureUrl(String),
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
            FetchError::CredentialsInUrl => {
                write!(formatter, "URL must not contain credentials")
            }
            FetchError::InsecureUrl(url) => {
                write!(
                    formatter,
                    "plaintext HTTP is only allowed for loopback hosts: {url}"
                )
            }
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
            // Scheme policy is per request in `validate_url`; loopback tests need HTTP.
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
        validate_request(request)?;
        let uri = validate_url(&request.url)?;
        // A redirect from HTTPS must not downgrade to plaintext.
        let https_only = uri.scheme_str() == Some("https");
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
            .map_err(|error| FetchError::InvalidRequest(redact_text(&error.to_string())))?;
        let http_request_config = self
            .agent
            .configure_request(http_request)
            .http_status_as_error(false)
            .https_only(https_only)
            .max_redirects(redirects)
            .max_redirects_will_error(true)
            .timeout_global(Some(request.timeout))
            .build();
        let mut response = self
            .agent
            .run(http_request_config)
            .map_err(|error| map_transport_error(error, redirects))?;
        let status = response.status().as_u16();
        let url = redact_url(&response.get_uri().to_string());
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

/// Reject unusable limits before any network work.
fn validate_request(request: &FetchRequest) -> Result<(), FetchError> {
    if request.timeout < Duration::from_millis(MIN_TIMEOUT_MILLIS) {
        return Err(FetchError::InvalidRequest(format!(
            "timeout must be at least {MIN_TIMEOUT_MILLIS} ms"
        )));
    }
    if request.timeout > Duration::from_secs(MAX_TIMEOUT_SECONDS) {
        return Err(FetchError::InvalidRequest(format!(
            "timeout must be at most {MAX_TIMEOUT_SECONDS} seconds"
        )));
    }
    if request.max_body_bytes == 0 || request.max_body_bytes > MAX_BODY_BYTES {
        return Err(FetchError::InvalidRequest(format!(
            "max_body_bytes must be within 1..={MAX_BODY_BYTES}"
        )));
    }
    if request.max_redirects > MAX_REDIRECTS {
        return Err(FetchError::InvalidRequest(format!(
            "max_redirects must be at most {MAX_REDIRECTS}"
        )));
    }
    Ok(())
}

/// Parse a URL and apply the scheme, credential, and host policy.
///
/// Plaintext HTTP is allowed only for loopback hosts, so local test servers work while a
/// remote host never receives headers or a body in clear text.
fn validate_url(url: &str) -> Result<Uri, FetchError> {
    if url.len() > MAX_URL_BYTES {
        return Err(FetchError::InvalidUrl(format!(
            "URL is longer than {MAX_URL_BYTES} bytes"
        )));
    }
    let uri: Uri = url
        .parse()
        .map_err(|_| FetchError::InvalidUrl(redact_url(url)))?;
    let Some(scheme) = uri.scheme_str() else {
        return Err(FetchError::InvalidUrl(redact_url(url)));
    };
    if scheme != "http" && scheme != "https" {
        return Err(FetchError::UnsupportedScheme(scheme.to_string()));
    }
    let Some(host) = uri.host() else {
        return Err(FetchError::InvalidUrl(redact_url(url)));
    };
    let has_credentials = uri
        .authority()
        .is_some_and(|authority| authority.as_str().contains('@'));
    if has_credentials {
        return Err(FetchError::CredentialsInUrl);
    }
    if scheme == "http" && !is_loopback_host(host) {
        return Err(FetchError::InsecureUrl(redact_url(url)));
    }
    debug_assert!(scheme == "http" || scheme == "https");
    debug_assert!(uri.host().is_some());
    Ok(uri)
}

/// True for `localhost` and any loopback IP address. Local test servers bind loopback.
fn is_loopback_host(host: &str) -> bool {
    assert!(!host.is_empty(), "host is not empty");
    if host.eq_ignore_ascii_case("localhost") {
        return true;
    }
    let bare = host.trim_matches(['[', ']']);
    match bare.parse::<IpAddr>() {
        Ok(address) => address.is_loopback(),
        Err(_) => false,
    }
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

/// A URL safe for logs and errors: scheme, host, port, and path, no credentials or query.
///
/// Input that does not parse returns `[redacted]`, because no part of it can be trusted.
pub fn redact_url(url: &str) -> String {
    let Ok(uri) = url.parse::<Uri>() else {
        return String::from("[redacted]");
    };
    let Some(scheme) = uri.scheme_str() else {
        return String::from("[redacted]");
    };
    let Some(authority) = uri.authority() else {
        return format!("{scheme}://[redacted]");
    };
    let authority = authority.as_str();
    let host_port = match authority.rsplit_once('@') {
        Some((_, host_port)) => host_port,
        None => authority,
    };
    let path = uri.path();
    let redacted = format!("{scheme}://{host_port}{path}");
    debug_assert!(!host_port.contains('@'));
    debug_assert!(!redacted.contains('?'));
    redacted
}

/// Remove credentials and query strings from every URL found in `text`.
fn redact_text(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    let mut steps = 0_usize;
    let max_steps = text.len().saturating_add(1);
    while steps < max_steps {
        steps += 1;
        let Some(index) = rest.find("http") else {
            break;
        };
        let candidate = &rest[index..];
        let is_url = candidate.starts_with("http://") || candidate.starts_with("https://");
        if !is_url {
            out.push_str(&rest[..index + 4]);
            rest = &candidate[4..];
            continue;
        }
        let end = candidate
            .find(|character: char| {
                character.is_whitespace()
                    || matches!(character, '"' | '\'' | '<' | '>' | ')' | ']' | ',' | ';')
            })
            .unwrap_or(candidate.len());
        out.push_str(&rest[..index]);
        out.push_str(&redact_url(&candidate[..end]));
        rest = &candidate[end..];
    }
    out.push_str(rest);
    out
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
        other => FetchError::Network(redact_text(&other.to_string())),
    }
}

fn map_body_error(error: UreqError) -> FetchError {
    match error {
        UreqError::Timeout(_) => FetchError::Timeout,
        UreqError::BodyExceedsLimit(limit) => FetchError::TooLarge { limit },
        UreqError::Io(error) if error.kind() == std::io::ErrorKind::TimedOut => FetchError::Timeout,
        other => FetchError::Network(redact_text(&other.to_string())),
    }
}

/// Debug view of a URL with credentials and query removed.
struct RedactedUrl<'a>(&'a str);

impl fmt::Debug for RedactedUrl<'_> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(formatter, "{:?}", redact_url(self.0))
    }
}

/// Debug view of headers that keeps names and drops values. Values may hold keys or cookies.
struct HeaderNames<'a>(&'a [(String, String)]);

impl fmt::Debug for HeaderNames<'_> {
    fn fmt(&self, formatter: &mut fmt::Formatter<'_>) -> fmt::Result {
        let mut list = formatter.debug_list();
        for (name, _) in self.0 {
            list.entry(name);
        }
        list.finish()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn valid_request() -> FetchRequest {
        FetchRequest {
            method: "GET".to_string(),
            url: "http://127.0.0.1:1/".to_string(),
            headers: Vec::new(),
            body: Vec::new(),
            timeout: Duration::from_secs(1),
            max_body_bytes: 1024,
            follow_redirects: false,
            max_redirects: 0,
        }
    }

    #[test]
    fn loopback_hosts_are_recognized() {
        assert!(is_loopback_host("localhost"));
        assert!(is_loopback_host("LOCALHOST"));
        assert!(is_loopback_host("127.0.0.1"));
        assert!(is_loopback_host("127.0.0.2"));
        assert!(is_loopback_host("[::1]"));
        assert!(!is_loopback_host("example.com"));
        assert!(!is_loopback_host("localhost.example.com"));
        assert!(!is_loopback_host("127.0.0.1.example.com"));
        assert!(!is_loopback_host("10.0.0.1"));
    }

    #[test]
    fn plaintext_http_is_loopback_only() {
        assert!(validate_url("http://localhost:8080/x").is_ok());
        assert!(validate_url("http://127.0.0.1:1/x").is_ok());
        assert!(validate_url("http://[::1]:1/x").is_ok());
        assert!(validate_url("https://example.com/x").is_ok());
        let error = validate_url("http://example.com/x?token=secret").expect_err("remote http");
        assert_eq!(
            error,
            FetchError::InsecureUrl("http://example.com/x".to_string())
        );
        assert!(!error.to_string().contains("token"));
    }

    #[test]
    fn credentials_in_urls_are_rejected() {
        let error = validate_url("https://user:pass@example.com/x").expect_err("userinfo");
        assert_eq!(error, FetchError::CredentialsInUrl);
        assert!(!error.to_string().contains("pass"));
        let error = validate_url("http://user@localhost:1/x").expect_err("userinfo");
        assert_eq!(error, FetchError::CredentialsInUrl);
    }

    #[test]
    fn urls_are_redacted_in_errors_and_debug() {
        let error = validate_url("not a url").expect_err("bad url");
        assert_eq!(error, FetchError::InvalidUrl("[redacted]".to_string()));
        assert_eq!(
            redact_url("https://user:pass@example.com/path?token=abc#frag"),
            "https://example.com/path"
        );
        assert_eq!(redact_url("not a url"), "[redacted]");
        assert_eq!(redact_url(""), "[redacted]");
        let request = FetchRequest {
            url: "https://example.com/x?token=abc".to_string(),
            headers: vec![("Authorization".to_string(), "Bearer secret".to_string())],
            body: b"secret body".to_vec(),
            ..valid_request()
        };
        let debug = format!("{request:?}");
        assert!(!debug.contains("token=abc"));
        assert!(!debug.contains("Bearer secret"));
        assert!(!debug.contains("secret body"));
        assert!(debug.contains("Authorization"));
        assert!(debug.contains("body_bytes"));
    }

    #[test]
    fn url_text_is_redacted() {
        let text = "error at https://user:pass@example.com/x?token=abc refused";
        let redacted = redact_text(text);
        assert!(!redacted.contains("pass"));
        assert!(!redacted.contains("token"));
        assert!(redacted.contains("https://example.com/x"));
        assert!(redacted.contains("refused"));
        assert_eq!(redact_text("httpful"), "httpful");
    }

    #[test]
    fn overlong_urls_are_rejected() {
        let url = format!("https://example.com/{}", "a".repeat(MAX_URL_BYTES));
        let error = validate_url(&url).expect_err("overlong url");
        assert!(matches!(error, FetchError::InvalidUrl(_)));
        assert!(!error.to_string().contains(&"a".repeat(16)));
    }

    #[test]
    fn request_limits_are_enforced() {
        let mut request = valid_request();
        assert!(validate_request(&request).is_ok());
        request.timeout = Duration::ZERO;
        assert!(matches!(
            validate_request(&request),
            Err(FetchError::InvalidRequest(_))
        ));
        request.timeout = Duration::from_secs(MAX_TIMEOUT_SECONDS + 1);
        assert!(matches!(
            validate_request(&request),
            Err(FetchError::InvalidRequest(_))
        ));
        request.timeout = Duration::from_secs(MAX_TIMEOUT_SECONDS);
        assert!(validate_request(&request).is_ok());
        request.max_body_bytes = 0;
        assert!(matches!(
            validate_request(&request),
            Err(FetchError::InvalidRequest(_))
        ));
        request.max_body_bytes = MAX_BODY_BYTES + 1;
        assert!(matches!(
            validate_request(&request),
            Err(FetchError::InvalidRequest(_))
        ));
        request.max_body_bytes = MAX_BODY_BYTES;
        request.max_redirects = MAX_REDIRECTS + 1;
        assert!(matches!(
            validate_request(&request),
            Err(FetchError::InvalidRequest(_))
        ));
        request.max_redirects = MAX_REDIRECTS;
        assert!(validate_request(&request).is_ok());
    }
}
