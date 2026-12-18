//! T-001 tests for the bounded HTTP fetcher. Only a local TcpListener server is used.

use std::io::{BufRead, BufReader, Read, Write};
use std::net::{TcpListener, TcpStream};
use std::thread::{self, JoinHandle};
use std::time::Duration;

use poa_core::net::{FetchError, FetchRequest, Fetcher, UreqFetcher};

const HEADER_LINE_LIMIT: usize = 100;
const REQUEST_BODY_LIMIT: usize = 1024 * 1024;

#[derive(Debug, Default)]
struct RecordedRequest {
    method: String,
    path: String,
    headers: Vec<(String, String)>,
    body: Vec<u8>,
}

struct TestServer {
    base_url: String,
    handle: JoinHandle<()>,
}

impl TestServer {
    fn start<F>(connections: usize, handler: F) -> TestServer
    where
        F: Fn(&RecordedRequest) -> Vec<u8> + Send + 'static,
    {
        let listener = TcpListener::bind("127.0.0.1:0").expect("bind local test server");
        let address = listener.local_addr().expect("local test address");
        let handle = thread::spawn(move || {
            for _ in 0..connections {
                let (stream, _) = listener.accept().expect("accept test connection");
                serve(stream, &handler);
            }
        });
        TestServer {
            base_url: format!("http://{address}"),
            handle,
        }
    }

    fn join(self) {
        self.handle.join().expect("test server thread joins");
    }
}

fn serve<F>(stream: TcpStream, handler: &F)
where
    F: Fn(&RecordedRequest) -> Vec<u8>,
{
    let _ = stream.set_read_timeout(Some(Duration::from_secs(2)));
    let _ = stream.set_write_timeout(Some(Duration::from_secs(2)));
    let mut writer = stream.try_clone().expect("clone test stream");
    let mut reader = BufReader::new(stream);
    let request = read_request(&mut reader);
    let response = handler(&request);
    let _ = writer.write_all(&response);
    let _ = writer.flush();
}

fn read_request(reader: &mut BufReader<TcpStream>) -> RecordedRequest {
    let mut request = RecordedRequest::default();
    let mut line = String::new();
    let read = reader.read_line(&mut line).expect("read request line");
    assert!(read > 0, "request line is present");
    let mut parts = line.split_whitespace();
    request.method = parts.next().unwrap_or_default().to_string();
    request.path = parts.next().unwrap_or_default().to_string();
    for _ in 0..HEADER_LINE_LIMIT {
        line.clear();
        let read = reader.read_line(&mut line).expect("read header line");
        if read == 0 || line == "\r\n" || line == "\n" {
            break;
        }
        if let Some((name, value)) = line.split_once(':') {
            request
                .headers
                .push((name.trim().to_ascii_lowercase(), value.trim().to_string()));
        }
    }
    let content_length = request
        .headers
        .iter()
        .find(|(name, _)| name == "content-length")
        .and_then(|(_, value)| value.parse::<usize>().ok())
        .unwrap_or(0);
    assert!(
        content_length <= REQUEST_BODY_LIMIT,
        "test request body stays bounded"
    );
    let mut body = vec![0_u8; content_length];
    reader.read_exact(&mut body).expect("read request body");
    request.body = body;
    request
}

fn response(status: &str, headers: &[(&str, &str)], body: &[u8]) -> Vec<u8> {
    let mut out = format!("HTTP/1.1 {status}\r\nConnection: close\r\n").into_bytes();
    for (name, value) in headers {
        out.extend_from_slice(format!("{name}: {value}\r\n").as_bytes());
    }
    out.extend_from_slice(format!("Content-Length: {}\r\n\r\n", body.len()).as_bytes());
    out.extend_from_slice(body);
    out
}

fn request(url: &str) -> FetchRequest {
    FetchRequest {
        method: "GET".to_string(),
        url: url.to_string(),
        headers: Vec::new(),
        body: Vec::new(),
        timeout: Duration::from_secs(2),
        max_body_bytes: 1024,
        follow_redirects: false,
        max_redirects: 0,
    }
}

#[test]
fn fetch_returns_body_status_headers_and_url() {
    let server = TestServer::start(1, |_| {
        response("200 OK", &[("Content-Type", "text/plain")], b"hello")
    });
    let url = format!("{}/one", server.base_url);
    let fetched = UreqFetcher::new().fetch(&request(&url)).expect("fetch");
    server.join();
    assert_eq!(fetched.status, 200);
    assert_eq!(fetched.body, b"hello");
    assert_eq!(fetched.url, url);
    assert!(
        fetched
            .headers
            .iter()
            .any(|(name, value)| name == "content-type" && value == "text/plain")
    );
}

#[test]
fn fetch_passes_through_error_statuses() {
    let server = TestServer::start(2, |recorded| match recorded.path.as_str() {
        "/missing" => response("404 Not Found", &[], b"missing"),
        "/slow" => response("429 Too Many Requests", &[], b"slow down"),
        _ => response("500 Internal Server Error", &[], b"unexpected"),
    });
    let fetcher = UreqFetcher::default();
    let missing = fetcher
        .fetch(&request(&format!("{}/missing", server.base_url)))
        .expect("404 is a response");
    let slow = fetcher
        .fetch(&request(&format!("{}/slow", server.base_url)))
        .expect("429 is a response");
    server.join();
    assert_eq!(missing.status, 404);
    assert_eq!(missing.body, b"missing");
    assert_eq!(slow.status, 429);
    assert_eq!(slow.body, b"slow down");
}

#[test]
fn fetch_sends_method_and_body() {
    let server = TestServer::start(1, |recorded| {
        assert_eq!(recorded.method, "POST");
        assert_eq!(recorded.body, b"payload");
        response("201 Created", &[], b"created")
    });
    let mut fetch_request = request(&format!("{}/items", server.base_url));
    fetch_request.method = "POST".to_string();
    fetch_request.body = b"payload".to_vec();
    let fetched = UreqFetcher::new()
        .fetch(&fetch_request)
        .expect("post succeeds");
    server.join();
    assert_eq!(fetched.status, 201);
    assert_eq!(fetched.body, b"created");
}

#[test]
fn fetch_sets_request_headers() {
    let server = TestServer::start(1, |recorded| {
        let value = recorded
            .headers
            .iter()
            .find(|(name, _)| name == "x-test")
            .map(|(_, value)| value.clone())
            .unwrap_or_default();
        response("200 OK", &[], value.as_bytes())
    });
    let mut fetch_request = request(&format!("{}/headers", server.base_url));
    fetch_request
        .headers
        .push(("X-Test".to_string(), "value-123".to_string()));
    let fetched = UreqFetcher::new()
        .fetch(&fetch_request)
        .expect("header sent");
    server.join();
    assert_eq!(fetched.body, b"value-123");
}

#[test]
fn fetch_rejects_oversized_body() {
    let server = TestServer::start(1, |_| response("200 OK", &[], &[b'x'; 100]));
    let mut fetch_request = request(&format!("{}/big", server.base_url));
    fetch_request.max_body_bytes = 10;
    let error = UreqFetcher::new()
        .fetch(&fetch_request)
        .expect_err("body over the limit fails");
    server.join();
    assert_eq!(error, FetchError::TooLarge { limit: 10 });
}

#[test]
fn fetch_reports_truncated_body() {
    let server = TestServer::start(1, |_| {
        let mut out =
            b"HTTP/1.1 200 OK\r\nContent-Length: 10\r\nConnection: close\r\n\r\n".to_vec();
        out.extend_from_slice(b"abc");
        out
    });
    let error = UreqFetcher::new()
        .fetch(&request(&format!("{}/truncated", server.base_url)))
        .expect_err("truncated body fails");
    server.join();
    assert!(
        matches!(error, FetchError::Network(_)),
        "truncated body is a network error, got {error:?}"
    );
}

#[test]
fn fetch_times_out() {
    let server = TestServer::start(1, |_| {
        thread::sleep(Duration::from_millis(600));
        response("200 OK", &[], b"late")
    });
    let mut fetch_request = request(&format!("{}/slow", server.base_url));
    fetch_request.timeout = Duration::from_millis(100);
    let error = UreqFetcher::new()
        .fetch(&fetch_request)
        .expect_err("slow response times out");
    server.join();
    assert_eq!(error, FetchError::Timeout);
}

#[test]
fn fetch_keeps_redirect_when_not_requested() {
    let server = TestServer::start(1, |_| response("302 Found", &[("Location", "/final")], b""));
    let url = format!("{}/redirect", server.base_url);
    let fetched = UreqFetcher::new()
        .fetch(&request(&url))
        .expect("302 response");
    server.join();
    assert_eq!(fetched.status, 302);
    assert_eq!(fetched.url, url);
    assert!(fetched.body.is_empty());
}

#[test]
fn fetch_follows_redirects_up_to_the_limit() {
    let server = TestServer::start(2, |recorded| match recorded.path.as_str() {
        "/redirect" => response("302 Found", &[("Location", "/final")], b""),
        "/final" => response("200 OK", &[], b"done"),
        _ => response("404 Not Found", &[], b"unexpected"),
    });
    let mut fetch_request = request(&format!("{}/redirect", server.base_url));
    fetch_request.follow_redirects = true;
    fetch_request.max_redirects = 2;
    let final_url = format!("{}/final", server.base_url);
    let fetched = UreqFetcher::new()
        .fetch(&fetch_request)
        .expect("redirect followed");
    server.join();
    assert_eq!(fetched.status, 200);
    assert_eq!(fetched.body, b"done");
    assert_eq!(fetched.url, final_url);
}

#[test]
fn fetch_errors_when_redirect_limit_is_reached() {
    let server = TestServer::start(3, |_| response("302 Found", &[("Location", "/loop")], b""));
    let mut fetch_request = request(&format!("{}/loop", server.base_url));
    fetch_request.follow_redirects = true;
    fetch_request.max_redirects = 2;
    let error = UreqFetcher::new()
        .fetch(&fetch_request)
        .expect_err("redirect loop hits the limit");
    server.join();
    assert_eq!(error, FetchError::RedirectLimit(2));
}

#[test]
fn invalid_requests_are_rejected_before_network() {
    let fetcher = UreqFetcher::new();
    let error = fetcher.fetch(&request("not a url")).expect_err("bad url");
    assert!(matches!(error, FetchError::InvalidUrl(_)));

    let error = fetcher
        .fetch(&request("ftp://example.com/file"))
        .expect_err("bad scheme");
    assert_eq!(error, FetchError::UnsupportedScheme("ftp".to_string()));

    let error = fetcher.fetch(&request("http://")).expect_err("no host");
    assert!(matches!(error, FetchError::InvalidUrl(_)));

    let mut fetch_request = request("http://127.0.0.1:1/");
    fetch_request.follow_redirects = true;
    fetch_request.max_redirects = 0;
    let error = fetcher
        .fetch(&fetch_request)
        .expect_err("zero redirect budget");
    assert!(matches!(error, FetchError::InvalidRequest(_)));

    let mut fetch_request = request("http://127.0.0.1:1/");
    fetch_request.method = "NOT A METHOD".to_string();
    let error = fetcher.fetch(&fetch_request).expect_err("bad method");
    assert!(matches!(error, FetchError::InvalidRequest(_)));
}
