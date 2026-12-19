//! GitHub's Git endpoint for the tests: plain HTTP on localhost, serving a bare repository through
//! `git http-backend` as CGI. It demands the test token as GitHub demands a credential: every
//! request without `Authorization: Basic base64(x-access-token:test-token)` is answered 401 with
//! a Basic challenge, as is a request carrying any other `Authorization` field beside it. It
//! records every `Authorization` field it receives, several on one request included, and each
//! service it accepted a request for.

use std::io::{BufRead as _, BufReader, Read as _, Seek as _, Write as _};
use std::net::{Shutdown, TcpListener, TcpStream};
use std::os::unix::process::CommandExt as _;
use std::path::Path;
use std::process::{Command, Stdio};
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, Weak};
use std::thread;
use std::time::{Duration, Instant};

const POLL: Duration = Duration::from_millis(5);

/// `Authorization` with the username `x-access-token` and the password `test-token`.
pub const TEST_TOKEN_AUTHORIZATION: &str = "Basic eC1hY2Nlc3MtdG9rZW46dGVzdC10b2tlbg==";

#[derive(Default)]
struct Seen {
    // Drop can interrupt a partial request without keeping completed responses open.
    active: Weak<TcpStream>,
    requests: usize,
    authorizations: Vec<String>,
    accepted: Vec<String>,
}

pub struct GitHttp {
    /// `http://127.0.0.1:<port>/<repository directory name>`, the URL `origin` is set to.
    pub url: String,
    seen: Arc<Mutex<Seen>>,
    stop: Arc<AtomicBool>,
    server: Option<thread::JoinHandle<()>>,
}

impl GitHttp {
    /// Serves `bare` until the fixture is dropped.
    pub fn serve(bare: &Path) -> GitHttp {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let port = listener.local_addr().unwrap().port();
        let root = bare.parent().unwrap().to_path_buf();
        let name = bare.file_name().unwrap().to_str().unwrap().to_owned();
        let seen = Arc::new(Mutex::new(Seen::default()));
        let recording = seen.clone();
        listener.set_nonblocking(true).unwrap();
        let stop = Arc::new(AtomicBool::new(false));
        let stopping = stop.clone();
        let server = thread::spawn(move || {
            while !stopping.load(Ordering::Relaxed) {
                match listener.accept() {
                    Ok((stream, _)) => {
                        stream.set_nonblocking(false).unwrap();
                        let socket = Arc::new(stream);
                        recording.lock().unwrap().active = Arc::downgrade(&socket);
                        // Drop either sees this socket or has already asked us to stop.
                        if stopping.load(Ordering::Relaxed) {
                            break;
                        }
                        answer(&socket, &root, &recording, &stopping);
                    }
                    Err(e) if e.kind() == std::io::ErrorKind::WouldBlock => {
                        thread::park_timeout(POLL);
                    }
                    Err(e) if e.kind() == std::io::ErrorKind::Interrupted => {}
                    Err(e) => panic!("accept Git request: {e}"),
                }
            }
        });
        GitHttp {
            url: format!("http://127.0.0.1:{port}/{name}"),
            seen,
            stop,
            server: Some(server),
        }
    }

    /// How many requests arrived, counted as each connection opens, before it is read or checked
    /// for the token.
    pub fn requests(&self) -> usize {
        self.seen.lock().unwrap().requests
    }

    /// Every `Authorization` field received, in order, each of a request's fields separately;
    /// requests without one are not listed.
    pub fn authorizations(&self) -> Vec<String> {
        self.seen.lock().unwrap().authorizations.clone()
    }

    /// The service (`git-upload-pack` or `git-receive-pack`) of each request accepted with the
    /// test token, in order.
    pub fn accepted(&self) -> Vec<String> {
        self.seen.lock().unwrap().accepted.clone()
    }
}

impl Drop for GitHttp {
    fn drop(&mut self) {
        self.stop.store(true, Ordering::Relaxed);
        let active = self.seen.lock().unwrap().active.upgrade();
        if let Some(socket) = active {
            let _ = socket.shutdown(Shutdown::Both);
        }
        let server = self.server.take().unwrap();
        server.thread().unpark();
        if let Err(error) = server.join()
            && !thread::panicking()
        {
            std::panic::resume_unwind(error);
        }
    }
}

struct Request {
    method: String,
    path: String,
    query: String,
    headers: Vec<(String, String)>,
    body: Vec<u8>,
}

impl Request {
    fn header(&self, name: &str) -> Option<&str> {
        self.headers
            .iter()
            .find(|(n, _)| n.eq_ignore_ascii_case(name))
            .map(|(_, v)| v.as_str())
    }

    /// The Git service the request is for, from `info/refs?service=` or the POST path.
    fn service(&self) -> String {
        self.query
            .split('&')
            .find_map(|pair| pair.strip_prefix("service="))
            .or_else(|| self.path.rsplit('/').next())
            .unwrap_or_default()
            .to_owned()
    }
}

fn answer(mut stream: &TcpStream, root: &Path, seen: &Mutex<Seen>, stop: &AtomicBool) {
    seen.lock().unwrap().requests += 1;
    let mut reader = BufReader::new(stream);
    let Some(request) = read_request(&mut reader) else {
        return;
    };
    let authorizations: Vec<String> = request
        .headers
        .iter()
        .filter(|(name, _)| name.eq_ignore_ascii_case("Authorization"))
        .map(|(_, value)| value.clone())
        .collect();
    seen.lock()
        .unwrap()
        .authorizations
        .extend(authorizations.iter().cloned());
    if authorizations != [TEST_TOKEN_AUTHORIZATION] {
        let _ = stream.write_all(
            b"HTTP/1.1 401 Unauthorized\r\nWWW-Authenticate: Basic realm=\"GitHub\"\r\n\
              Content-Length: 0\r\nConnection: close\r\n\r\n",
        );
        return;
    }
    seen.lock().unwrap().accepted.push(request.service());
    let _ = stream.write_all(&backend(root, &request, stop));
}

fn read_request(reader: &mut BufReader<&TcpStream>) -> Option<Request> {
    let mut line = String::new();
    reader.read_line(&mut line).ok()?;
    let mut parts = line.split_whitespace();
    let method = parts.next()?.to_owned();
    let target = parts.next()?.to_owned();
    let (path, query) = target.split_once('?').unwrap_or((&target, ""));
    let mut headers = Vec::new();
    loop {
        let mut header = String::new();
        if reader.read_line(&mut header).ok()? == 0 {
            return None;
        }
        let header = header.trim_end();
        if header.is_empty() {
            break;
        }
        let (name, value) = header.split_once(':')?;
        headers.push((name.trim().to_owned(), value.trim().to_owned()));
    }
    let mut request = Request {
        method,
        path: path.to_owned(),
        query: query.to_owned(),
        headers,
        body: Vec::new(),
    };
    if request
        .header("Transfer-Encoding")
        .is_some_and(|v| v.eq_ignore_ascii_case("chunked"))
    {
        loop {
            let mut size = String::new();
            reader.read_line(&mut size).ok()?;
            let size = usize::from_str_radix(size.trim(), 16).ok()?;
            let mut chunk = vec![0; size + 2];
            reader.read_exact(&mut chunk).ok()?;
            if size == 0 {
                break;
            }
            request.body.extend_from_slice(&chunk[..size]);
        }
    } else if let Some(length) = request.header("Content-Length") {
        let mut body = vec![0; length.parse().ok()?];
        reader.read_exact(&mut body).ok()?;
        request.body = body;
    }
    Some(request)
}

/// Runs `git http-backend` for `request` and turns its CGI answer into an HTTP response.
fn backend(root: &Path, request: &Request, stop: &AtomicBool) -> Vec<u8> {
    // With files for both directions, no pipe can block the worker that must stop Git.
    let mut input = tempfile::tempfile().unwrap();
    input.write_all(&request.body).unwrap();
    input.rewind().unwrap();
    let mut output = tempfile::tempfile().unwrap();
    let mut command = Command::new("git");
    command
        .arg("http-backend")
        .env("GIT_PROJECT_ROOT", root)
        .env("GIT_HTTP_EXPORT_ALL", "1")
        // An authenticated user, without which `http-backend` refuses receive-pack.
        .env("REMOTE_USER", "x-access-token")
        .env("REQUEST_METHOD", &request.method)
        .env("PATH_INFO", &request.path)
        .env("QUERY_STRING", &request.query)
        .env("CONTENT_LENGTH", request.body.len().to_string())
        .process_group(0)
        .stdin(input)
        .stdout(output.try_clone().unwrap())
        .stderr(Stdio::null());
    for (header, variable) in [
        ("Content-Type", "CONTENT_TYPE"),
        ("Content-Encoding", "HTTP_CONTENT_ENCODING"),
        ("Git-Protocol", "GIT_PROTOCOL"),
    ] {
        if let Some(value) = request.header(header) {
            command.env(variable, value);
        }
    }
    if stop.load(Ordering::Relaxed) {
        return Vec::new();
    }
    let mut child = command.spawn().unwrap();
    let deadline = Instant::now() + super::PATIENCE;
    while child.try_wait().unwrap().is_none() {
        if stop.load(Ordering::Relaxed) || Instant::now() >= deadline {
            // http-backend may itself be waiting on upload-pack or receive-pack.
            super::kill(&format!("-{}", child.id()));
            let _ = child.kill();
            child.wait().unwrap();
            return Vec::new();
        }
        thread::sleep(POLL);
    }
    let mut out = Vec::new();
    output.rewind().unwrap();
    output.read_to_end(&mut out).unwrap();
    let split = out
        .windows(4)
        .position(|w| w == b"\r\n\r\n")
        .map(|i| (i, 4))
        .or_else(|| out.windows(2).position(|w| w == b"\n\n").map(|i| (i, 2)));
    let (head, body) = match split {
        Some((i, gap)) => (&out[..i], &out[i + gap..]),
        None => (&out[..], &[][..]),
    };
    let head = String::from_utf8_lossy(head);
    let mut status = "200 OK".to_owned();
    let mut response = String::new();
    for line in head.lines().filter(|l| !l.is_empty()) {
        match line.split_once(':') {
            Some((name, value)) if name.eq_ignore_ascii_case("Status") => {
                value.trim().clone_into(&mut status);
            }
            _ => {
                response.push_str(line);
                response.push_str("\r\n");
            }
        }
    }
    let mut bytes = format!(
        "HTTP/1.1 {status}\r\n{response}Content-Length: {}\r\nConnection: close\r\n\r\n",
        body.len()
    )
    .into_bytes();
    bytes.extend_from_slice(body);
    bytes
}
