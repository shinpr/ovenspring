//! HTTPS requests behind a trait, so clients can be tested against recorded responses.

use std::time::Duration;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Method {
    Get,
    Post,
    Put,
    Patch,
    Delete,
}

impl Method {
    pub fn as_str(self) -> &'static str {
        match self {
            Method::Get => "GET",
            Method::Post => "POST",
            Method::Put => "PUT",
            Method::Patch => "PATCH",
            Method::Delete => "DELETE",
        }
    }
}

#[derive(Debug, Clone, PartialEq)]
pub struct Request {
    pub method: Method,
    pub url: String,
    pub headers: Vec<(String, String)>,
    pub body: Option<serde_json::Value>,
    /// Bytes sent as they are when there is no JSON body, such as a file's content.
    pub raw: Option<Vec<u8>>,
    /// The most body bytes the transport reads; a longer body is an `HttpError`. None reads at
    /// most `DEFAULT_LIMIT`.
    pub limit: Option<u64>,
}

/// The most body bytes read for a request without its own limit: ureq's default.
const DEFAULT_LIMIT: u64 = 10 * 1024 * 1024;

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Response {
    pub status: u16,
    /// Header names in lowercase.
    pub headers: Vec<(String, String)>,
    /// The body as served: JSON, an error page, or an image's bytes.
    pub body: Vec<u8>,
}

impl Response {
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(k, _)| k.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.as_str())
    }
}

#[derive(Debug, thiserror::Error, PartialEq, Eq)]
pub enum HttpError {
    /// The request may succeed later. `status` is the answer's HTTP status, when an answer with
    /// an error status is why (429, 5xx); none when nothing answered or a 403 told a rate limit.
    #[error("{message}")]
    Transient {
        why: Unanswered,
        status: Option<u16>,
        message: String,
    },
    /// The service refused the request.
    #[error("{method} {url}: HTTP {status}: {message}")]
    Status {
        method: &'static str,
        url: String,
        status: u16,
        message: String,
    },
    #[error("{0}")]
    Decode(String),
}

/// Why a service did not answer a request that may succeed later; each asks something different
/// of the owner, from checking their own network to only waiting.
#[derive(Debug, Clone, Copy, PartialEq, Eq, serde::Serialize, serde::Deserialize)]
#[serde(rename_all = "kebab-case")]
pub enum Unanswered {
    /// No connection, or no answer in time.
    NoConnection,
    /// The service answered with an error of its own (5xx).
    ServerError,
    /// The service limits how often it is called.
    RateLimited,
}

impl HttpError {
    pub fn status(&self) -> Option<u16> {
        match self {
            HttpError::Status { status, .. } => Some(*status),
            HttpError::Transient { .. } | HttpError::Decode(_) => None,
        }
    }

    pub fn transient(why: Unanswered, message: String) -> HttpError {
        HttpError::Transient {
            why,
            status: None,
            message,
        }
    }
}

pub trait Transport: Send + Sync {
    /// Sends the request and returns the response whatever its status; only failures to get a
    /// response are errors.
    fn send(&self, request: &Request) -> Result<Response, HttpError>;
}

/// The real transport: rustls with the platform's certificate verifier, so a corporate root
/// installed on the machine is trusted.
pub struct Ureq {
    agent: ureq::Agent,
}

impl Ureq {
    pub fn new() -> Ureq {
        let tls = ureq::tls::TlsConfig::builder()
            .root_certs(ureq::tls::RootCerts::PlatformVerifier)
            .build();
        let config = ureq::Agent::config_builder()
            .tls_config(tls)
            .http_status_as_error(false)
            // A call blocks the daemon's loop, so one that hangs must end. GitHub ends any API
            // request that runs over 10 seconds; a minute leaves room for the network.
            .timeout_global(Some(Duration::from_secs(60)))
            .user_agent(concat!("ovenspring/", env!("CARGO_PKG_VERSION")))
            // A redirect can lead to another host, such as an image's storage; the credential
            // stays with the service it was given for.
            .redirect_auth_headers(ureq::config::RedirectAuthHeaders::Never)
            .build();
        Ureq {
            agent: config.into(),
        }
    }
}

impl Default for Ureq {
    fn default() -> Self {
        Ureq::new()
    }
}

impl Transport for Ureq {
    fn send(&self, request: &Request) -> Result<Response, HttpError> {
        let mut builder = ureq::http::Request::builder()
            .method(request.method.as_str())
            .uri(&request.url);
        for (k, v) in &request.headers {
            builder = builder.header(k, v);
        }
        let body = match (&request.body, &request.raw) {
            (Some(json), _) => {
                builder = builder.header("content-type", "application/json");
                serde_json::to_vec(json).map_err(|e| HttpError::Decode(e.to_string()))?
            }
            (None, Some(bytes)) => {
                builder = builder.header("content-type", "application/octet-stream");
                bytes.clone()
            }
            (None, None) => Vec::new(),
        };
        let req = builder
            .body(body)
            .map_err(|e| HttpError::Decode(e.to_string()))?;
        let mut res = self.agent.run(req).map_err(|e| {
            HttpError::transient(
                Unanswered::NoConnection,
                format!("{} {}: {e}", request.method.as_str(), request.url),
            )
        })?;
        let status = res.status().as_u16();
        let headers = res
            .headers()
            .iter()
            .map(|(k, v)| {
                (
                    k.as_str().to_owned(),
                    v.to_str().unwrap_or_default().to_owned(),
                )
            })
            .collect();
        let body = res
            .body_mut()
            .with_config()
            .limit(request.limit.unwrap_or(DEFAULT_LIMIT))
            .read_to_vec()
            .map_err(|e| {
                HttpError::transient(
                    Unanswered::NoConnection,
                    format!("{} {}: {e}", request.method.as_str(), request.url),
                )
            })?;
        Ok(Response {
            status,
            headers,
            body,
        })
    }
}

/// Turns a response into its body, classifying failures: 429 and 5xx are transient.
pub fn check(request: &Request, response: Response) -> Result<Response, HttpError> {
    match response.status {
        200..=299 => Ok(response),
        403 if rate_limited(&response) => Err(HttpError::transient(
            Unanswered::RateLimited,
            format!("{} {}: rate limited", request.method.as_str(), request.url),
        )),
        429 => Err(HttpError::Transient {
            why: Unanswered::RateLimited,
            status: Some(429),
            message: format!("{} {}: HTTP 429", request.method.as_str(), request.url),
        }),
        500..=599 => Err(HttpError::Transient {
            why: Unanswered::ServerError,
            status: Some(response.status),
            message: format!(
                "{} {}: HTTP {}",
                request.method.as_str(),
                request.url,
                response.status
            ),
        }),
        status => Err(HttpError::Status {
            method: request.method.as_str(),
            url: request.url.clone(),
            status,
            message: error_message(&response.body),
        }),
    }
}

/// GitHub answers both its primary and secondary rate limits with 403.
fn rate_limited(response: &Response) -> bool {
    response.header("x-ratelimit-remaining") == Some("0")
        || response.header("retry-after").is_some()
        || error_message(&response.body)
            .to_ascii_lowercase()
            .contains("rate limit")
}

fn error_message(body: &[u8]) -> String {
    serde_json::from_slice::<serde_json::Value>(body)
        .ok()
        .and_then(|v| v.get("message").and_then(|m| m.as_str()).map(str::to_owned))
        .unwrap_or_else(|| String::from_utf8_lossy(body).chars().take(200).collect())
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::io::{BufRead, BufReader, Write};
    use std::net::TcpListener;
    use std::thread;

    const TIMEOUT: Duration = Duration::from_secs(60);

    /// Accepts one connection, answers it with `head` and `body`, and returns the request's
    /// header lines in lowercase.
    fn serve_once(
        listener: TcpListener,
        head: String,
        body: Vec<u8>,
    ) -> thread::JoinHandle<Vec<String>> {
        thread::spawn(move || {
            listener.set_nonblocking(true).unwrap();
            let deadline = std::time::Instant::now() + TIMEOUT;
            let stream = loop {
                match listener.accept() {
                    Ok((stream, _)) => break stream,
                    Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                        assert!(
                            std::time::Instant::now() < deadline,
                            "no request within {TIMEOUT:?}"
                        );
                        thread::sleep(Duration::from_millis(5));
                    }
                    Err(e) => panic!("accept request: {e}"),
                }
            };
            stream.set_nonblocking(false).unwrap();
            stream.set_read_timeout(Some(TIMEOUT)).unwrap();
            stream.set_write_timeout(Some(TIMEOUT)).unwrap();
            let mut reader = BufReader::new(stream.try_clone().unwrap());
            let mut lines = Vec::new();
            loop {
                let mut line = String::new();
                assert_ne!(
                    reader.read_line(&mut line).expect("read request headers"),
                    0,
                    "incomplete headers"
                );
                if line.trim_end().is_empty() {
                    break;
                }
                lines.push(line.trim_end().to_ascii_lowercase());
            }
            let mut stream = stream;
            stream.write_all(head.as_bytes()).unwrap();
            stream.write_all(&body).unwrap();
            stream.flush().unwrap();
            lines
        })
    }

    fn get(url: String, limit: Option<u64>) -> Request {
        Request {
            method: Method::Get,
            url,
            headers: Vec::new(),
            body: None,
            raw: None,
            limit,
        }
    }

    /// Sends `request` to a listener that answers 200 with `body`, announcing its length in
    /// `content-length` or ending it by closing the connection.
    fn fetch(
        limit: Option<u64>,
        body: &[u8],
        with_content_length: bool,
    ) -> Result<Response, HttpError> {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let url = format!("http://{}/file", listener.local_addr().unwrap());
        let length = if with_content_length {
            format!("content-length: {}\r\n", body.len())
        } else {
            String::new()
        };
        let server = serve_once(
            listener,
            format!("HTTP/1.1 200 OK\r\n{length}connection: close\r\n\r\n"),
            body.to_vec(),
        );
        let response = Ureq::new().send(&get(url, limit));
        server.join().unwrap();
        response
    }

    const LIMIT: u64 = 1000;

    fn bytes(len: u64) -> Vec<u8> {
        (0..=u8::MAX)
            .cycle()
            .take(usize::try_from(len).unwrap())
            .collect()
    }

    #[test]
    fn a_body_of_exactly_the_limit_is_returned_whole() {
        let body = bytes(LIMIT);

        let response = fetch(Some(LIMIT), &body, true).unwrap();

        assert_eq!(response.status, 200);
        assert!(response.body == body, "the body is returned whole");
    }

    #[test]
    fn a_body_one_byte_over_the_limit_is_an_error_with_content_length() {
        let result = fetch(Some(LIMIT), &bytes(LIMIT + 1), true);

        assert!(
            matches!(result, Err(HttpError::Transient { .. })),
            "{result:?}"
        );
    }

    #[test]
    fn a_body_one_byte_over_the_limit_is_an_error_without_content_length() {
        let result = fetch(Some(LIMIT), &bytes(LIMIT + 1), false);

        assert!(
            matches!(result, Err(HttpError::Transient { .. })),
            "{result:?}"
        );
    }

    #[test]
    fn without_a_limit_a_body_over_the_default_limit_is_an_error() {
        let result = fetch(None, &bytes(DEFAULT_LIMIT + 1), false);

        assert!(
            matches!(result, Err(HttpError::Transient { .. })),
            "{result:?}"
        );
    }

    #[test]
    fn a_redirected_request_carries_no_authorization_and_a_binary_body_within_a_limit_above_the_default_is_read_whole()
     {
        let first = TcpListener::bind("127.0.0.1:0").unwrap();
        let second = TcpListener::bind("127.0.0.1:0").unwrap();
        let target = format!("http://{}/image", second.local_addr().unwrap());
        let url = format!("http://{}/start", first.local_addr().unwrap());
        // Over the default limit, within the request's own, and not UTF-8.
        let image: Vec<u8> = bytes(11 * 1024 * 1024);
        let redirecting = serve_once(
            first,
            format!(
                "HTTP/1.1 302 Found\r\nlocation: {target}\r\ncontent-length: 0\r\nconnection: close\r\n\r\n"
            ),
            Vec::new(),
        );
        let serving = serve_once(
            second,
            format!(
                "HTTP/1.1 200 OK\r\ncontent-type: image/png\r\ncontent-length: {}\r\nconnection: close\r\n\r\n",
                image.len()
            ),
            image.clone(),
        );

        let response = Ureq::new()
            .send(&Request {
                headers: vec![("authorization".into(), "Bearer secret".into())],
                ..get(url, Some(u64::try_from(image.len()).unwrap()))
            })
            .unwrap();

        let first_headers = redirecting.join().unwrap();
        let second_headers = serving.join().unwrap();
        assert!(
            first_headers
                .iter()
                .any(|h| h.starts_with("authorization:")),
            "the first request carries the credential: {first_headers:?}"
        );
        assert!(
            !second_headers
                .iter()
                .any(|h| h.starts_with("authorization:")),
            "the redirected request carries no credential: {second_headers:?}"
        );
        assert_eq!(response.status, 200);
        assert_eq!(response.header("content-type"), Some("image/png"));
        assert!(
            response.body == image,
            "the body is returned whole, byte for byte"
        );
    }
}
