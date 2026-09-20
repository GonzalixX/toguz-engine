//! A minimal HTTP/1.1 request/response layer over `std::net::TcpStream`.
//!
//! No web framework: `tk-play serve`'s task deliberately bans one. This is
//! enough for a single local page to load itself and talk to its own
//! `application/x-www-form-urlencoded` API — nothing beyond one request line,
//! headers up to the blank line, an optional `Content-Length` body, and a
//! `Connection: close` response so every request gets its own short-lived
//! connection (no keep-alive bookkeeping to get wrong).

use std::collections::HashMap;
use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpStream;

/// Largest `Content-Length` this server ever accepts, in bytes. A local,
/// single-user tool never legitimately sends more than a form or a modest
/// JSON body; anything past this is refused with `413` before a single byte
/// of it is allocated, so a hostile or buggy `Content-Length` cannot make
/// this process reserve an arbitrary amount of memory up front.
const MAX_BODY_BYTES: usize = 1 << 20;

/// Largest number of header lines (the blank terminator excluded) this
/// server ever reads for one request, before giving up on it.
const MAX_HEADERS: usize = 64;

/// Largest single header line this server ever reads, in bytes, CRLF
/// included. Bounds how much a single `read_line` call can buffer before
/// this parser notices something is wrong, the same reasoning as
/// [`MAX_BODY_BYTES`] applied to something read one line at a time instead
/// of in one allocation.
const MAX_HEADER_LINE_BYTES: usize = 8 * 1024;

/// Why [`read_request`] gave up before producing a [`Request`].
#[derive(Debug)]
pub(crate) struct ReadError {
    /// The `(status, reason)` this should be answered with before the
    /// connection closes, if this failure is specific enough to deserve one.
    /// `None` for every failure this parser already treated as fatal to the
    /// connection before this limit existed (a client that never sent
    /// anything coherent enough to answer at all): those still just close in
    /// silence, unchanged.
    pub response: Option<(u16, &'static str)>,
    /// A message for the server's own stderr log.
    pub message: String,
}

impl ReadError {
    /// A failure with nothing specific enough to answer: the connection
    /// simply closes, exactly as it always has for a malformed or
    /// prematurely closed request.
    fn fatal(message: impl Into<String>) -> Self {
        ReadError {
            response: None,
            message: message.into(),
        }
    }

    /// A failure this server can and does answer before closing.
    fn rejected(status: u16, reason: &'static str, message: impl Into<String>) -> Self {
        ReadError {
            response: Some((status, reason)),
            message: message.into(),
        }
    }
}

impl std::fmt::Display for ReadError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}", self.message)
    }
}

/// A parsed HTTP request: enough of it for this server's own routes.
///
/// No route this server has needs a query string (every input beyond the
/// path is a form-encoded body), so the request line's target is only ever
/// split to strip one off `path`, not to keep it: a client that appends
/// `?anything` to a URL still reaches the right route.
#[derive(Debug, Clone)]
pub(crate) struct Request {
    /// The method, upper-cased (`"GET"`, `"POST"`, ...).
    pub method: String,
    /// The path, without the query string (e.g. `"/api/move"`).
    pub path: String,
    /// The raw body.
    pub body: Vec<u8>,
    /// The `Origin` header, unchanged, if the request sent one. `None` for a
    /// request with no such header (a `curl`/test client, or any request
    /// that is not a browser's own cross-origin fetch) -- never invented, so
    /// [`crate::serve`]'s own check can tell "no header" from "a header that
    /// failed the check" apart.
    pub origin: Option<String>,
}

impl Request {
    /// The body, parsed as `application/x-www-form-urlencoded`.
    #[must_use]
    pub fn form(&self) -> HashMap<String, String> {
        parse_form(&String::from_utf8_lossy(&self.body))
    }
}

/// Decodes one `application/x-www-form-urlencoded` percent-escape or `+`.
fn percent_decode(s: &str) -> String {
    let bytes = s.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        match bytes[i] {
            b'+' => {
                out.push(b' ');
                i += 1;
            }
            b'%' if i + 2 < bytes.len() => {
                let hex = std::str::from_utf8(&bytes[i + 1..i + 3]).unwrap_or("");
                match u8::from_str_radix(hex, 16) {
                    Ok(byte) => {
                        out.push(byte);
                        i += 3;
                    }
                    Err(_) => {
                        out.push(bytes[i]);
                        i += 1;
                    }
                }
            }
            b => {
                out.push(b);
                i += 1;
            }
        }
    }
    String::from_utf8_lossy(&out).into_owned()
}

/// Parses an `application/x-www-form-urlencoded` body or query string into
/// key/value pairs. Malformed pairs (missing `=`) map to an empty value
/// rather than being rejected: this server always controls both ends (its
/// own embedded page), so leniency here costs nothing and a hard error would
/// only ever surface a bug in that page, not a real caller.
#[must_use]
pub(crate) fn parse_form(body: &str) -> HashMap<String, String> {
    body.split('&')
        .filter(|s| !s.is_empty())
        .map(|pair| {
            let mut it = pair.splitn(2, '=');
            let k = it.next().unwrap_or("");
            let v = it.next().unwrap_or("");
            (percent_decode(k), percent_decode(v))
        })
        .collect()
}

fn strip_query(target: &str) -> String {
    target
        .split_once('?')
        .map_or(target, |(path, _)| path)
        .to_string()
}

/// Reads one HTTP request off `stream`.
///
/// # Errors
///
/// A [`ReadError`] if the request line is missing, malformed or longer than
/// [`MAX_HEADER_LINE_BYTES`], the socket closes before the declared
/// `Content-Length` body arrives, there are more than [`MAX_HEADERS`] header
/// lines, one header line is longer than [`MAX_HEADER_LINE_BYTES`], or the
/// declared `Content-Length` is larger than [`MAX_BODY_BYTES`] -- all but the
/// first two carry a `response` to answer with before the connection closes,
/// unlike every other failure here.
pub(crate) fn read_request(stream: &TcpStream) -> Result<Request, ReadError> {
    let mut reader = BufReader::new(stream);

    let mut line = String::new();
    (&mut reader)
        .take(MAX_HEADER_LINE_BYTES as u64)
        .read_line(&mut line)
        .map_err(|e| ReadError::fatal(format!("error de E/S leyendo la petición: {e}")))?;
    if line.is_empty() {
        return Err(ReadError::fatal(
            "conexión cerrada antes de enviar una petición",
        ));
    }
    if line.len() >= MAX_HEADER_LINE_BYTES && !line.ends_with('\n') {
        return Err(ReadError::rejected(
            431,
            "Request Header Fields Too Large",
            format!("línea de petición de más de {MAX_HEADER_LINE_BYTES} bytes"),
        ));
    }
    let mut parts = line.trim_end().splitn(3, ' ');
    let method = parts
        .next()
        .filter(|s| !s.is_empty())
        .ok_or_else(|| ReadError::fatal("línea de petición vacía"))?
        .to_ascii_uppercase();
    let target = parts
        .next()
        .ok_or_else(|| ReadError::fatal("línea de petición sin ruta"))?;
    let path = strip_query(target);

    let mut content_length: usize = 0;
    let mut origin: Option<String> = None;
    let mut header_count: usize = 0;
    loop {
        if header_count >= MAX_HEADERS {
            return Err(ReadError::rejected(
                431,
                "Request Header Fields Too Large",
                format!("más de {MAX_HEADERS} cabeceras"),
            ));
        }
        header_count += 1;

        let mut header_line = String::new();
        (&mut reader)
            .take(MAX_HEADER_LINE_BYTES as u64)
            .read_line(&mut header_line)
            .map_err(|e| ReadError::fatal(format!("error de E/S leyendo cabeceras: {e}")))?;
        if header_line.len() >= MAX_HEADER_LINE_BYTES && !header_line.ends_with('\n') {
            return Err(ReadError::rejected(
                431,
                "Request Header Fields Too Large",
                format!("cabecera de más de {MAX_HEADER_LINE_BYTES} bytes"),
            ));
        }
        let trimmed = header_line.trim_end_matches(['\r', '\n']);
        if trimmed.is_empty() {
            break;
        }
        if let Some((name, value)) = trimmed.split_once(':') {
            let name = name.trim();
            if name.eq_ignore_ascii_case("content-length") {
                content_length = value.trim().parse().unwrap_or(0);
            } else if name.eq_ignore_ascii_case("origin") {
                origin = Some(value.trim().to_string());
            }
        }
    }

    if content_length > MAX_BODY_BYTES {
        return Err(ReadError::rejected(
            413,
            "Payload Too Large",
            format!("Content-Length {content_length} supera el máximo de {MAX_BODY_BYTES}"),
        ));
    }

    let mut body = vec![0u8; content_length];
    if content_length > 0 {
        reader
            .read_exact(&mut body)
            .map_err(|e| ReadError::fatal(format!("error de E/S leyendo el cuerpo: {e}")))?;
    }

    Ok(Request {
        method,
        path,
        body,
        origin,
    })
}

/// Writes a complete HTTP/1.1 response to `stream` and closes the
/// connection (`Connection: close`).
///
/// # Errors
///
/// A string error if writing to the socket fails (the client is very likely
/// already gone; the caller should not treat this as fatal to the server).
pub(crate) fn write_response(
    stream: &TcpStream,
    status: u16,
    reason: &str,
    content_type: &str,
    extra_headers: &[(&str, &str)],
    body: &[u8],
) -> Result<(), String> {
    let mut w = stream;
    write!(w, "HTTP/1.1 {status} {reason}\r\n").map_err(|e| e.to_string())?;
    write!(w, "Content-Type: {content_type}\r\n").map_err(|e| e.to_string())?;
    write!(w, "Content-Length: {}\r\n", body.len()).map_err(|e| e.to_string())?;
    write!(w, "Connection: close\r\n").map_err(|e| e.to_string())?;
    for (name, value) in extra_headers {
        write!(w, "{name}: {value}\r\n").map_err(|e| e.to_string())?;
    }
    write!(w, "\r\n").map_err(|e| e.to_string())?;
    w.write_all(body).map_err(|e| e.to_string())?;
    w.flush().map_err(|e| e.to_string())
}

/// Writes a JSON body with `200 OK` (or another status, for errors).
///
/// # Errors
///
/// See [`write_response`].
pub(crate) fn write_json(
    stream: &TcpStream,
    status: u16,
    reason: &str,
    body: &str,
) -> Result<(), String> {
    write_response(
        stream,
        status,
        reason,
        "application/json; charset=utf-8",
        &[],
        body.as_bytes(),
    )
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::net::TcpListener;

    #[test]
    fn parse_form_decodes_percent_and_plus() {
        let form = parse_form("a=1&b=hello+world&c=%2Fpath%3D%26");
        assert_eq!(form.get("a").map(String::as_str), Some("1"));
        assert_eq!(form.get("b").map(String::as_str), Some("hello world"));
        assert_eq!(form.get("c").map(String::as_str), Some("/path=&"));
    }

    #[test]
    fn parse_form_ignores_an_empty_body() {
        assert!(parse_form("").is_empty());
    }

    #[test]
    fn strip_query_removes_everything_from_the_question_mark() {
        assert_eq!(strip_query("/api/move?source=3&decline=true"), "/api/move");
        assert_eq!(strip_query("/api/opponents"), "/api/opponents");
    }

    /// Round-trips a real request through a real socket, since the parser's
    /// own correctness depends on reading exactly the declared
    /// `Content-Length` and stopping at the blank line, not on anything
    /// mockable without a socket.
    #[test]
    fn read_request_parses_method_path_headers_and_body() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let client = std::thread::spawn(move || {
            let mut stream = TcpStream::connect(addr).unwrap();
            write!(
                stream,
                "POST /api/move?x=1 HTTP/1.1\r\nHost: localhost\r\nContent-Length: 12\r\n\r\nsource=3&d=1"
            )
            .unwrap();
        });
        let (stream, _) = listener.accept().unwrap();
        let req = read_request(&stream).unwrap();
        client.join().unwrap();

        assert_eq!(req.method, "POST");
        assert_eq!(req.path, "/api/move");
        assert_eq!(req.body, b"source=3&d=1");
        let form = req.form();
        assert_eq!(form.get("source").map(String::as_str), Some("3"));
        assert_eq!(req.origin, None, "no Origin header was sent");
    }

    /// The `Origin` header, when a client does send one, is captured
    /// unchanged -- what [`crate::serve`]'s own check reads.
    #[test]
    fn read_request_captures_the_origin_header() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let client = std::thread::spawn(move || {
            let mut stream = TcpStream::connect(addr).unwrap();
            write!(
                stream,
                "POST /api/move HTTP/1.1\r\nOrigin: http://evil.example\r\nContent-Length: 0\r\n\r\n"
            )
            .unwrap();
        });
        let (stream, _) = listener.accept().unwrap();
        let req = read_request(&stream).unwrap();
        client.join().unwrap();

        assert_eq!(req.origin.as_deref(), Some("http://evil.example"));
    }

    /// A `Content-Length` beyond [`MAX_BODY_BYTES`] is rejected with `413`
    /// before the body is ever read, let alone allocated -- the whole point
    /// of checking it ahead of `vec![0u8; content_length]` rather than after.
    #[test]
    fn read_request_rejects_a_content_length_over_the_body_limit() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let too_large = MAX_BODY_BYTES + 1;
        let client = std::thread::spawn(move || {
            let mut stream = TcpStream::connect(addr).unwrap();
            write!(
                stream,
                "POST /api/move HTTP/1.1\r\nContent-Length: {too_large}\r\n\r\n"
            )
            .unwrap();
            // Deliberately never sends the (huge) body the header claims:
            // a well-behaved server must never wait for it.
        });
        let (stream, _) = listener.accept().unwrap();
        let err = read_request(&stream).unwrap_err();
        client.join().unwrap();

        assert_eq!(err.response, Some((413, "Payload Too Large")));
    }

    /// More than [`MAX_HEADERS`] header lines is rejected with `431` rather
    /// than read forever, one header at a time, on a request that never
    /// reaches its own blank line.
    #[test]
    fn read_request_rejects_too_many_headers() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let client = std::thread::spawn(move || {
            let mut stream = TcpStream::connect(addr).unwrap();
            write!(stream, "GET / HTTP/1.1\r\n").unwrap();
            for i in 0..(MAX_HEADERS + 1) {
                write!(stream, "X-Extra-{i}: 1\r\n").unwrap();
            }
            write!(stream, "\r\n").unwrap();
        });
        let (stream, _) = listener.accept().unwrap();
        let err = read_request(&stream).unwrap_err();
        client.join().unwrap();

        assert_eq!(err.response, Some((431, "Request Header Fields Too Large")));
    }

    /// A single header line longer than [`MAX_HEADER_LINE_BYTES`] is
    /// rejected with `431` instead of buffering it in full first.
    #[test]
    fn read_request_rejects_an_oversized_header_line() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let client = std::thread::spawn(move || {
            let mut stream = TcpStream::connect(addr).unwrap();
            write!(stream, "GET / HTTP/1.1\r\n").unwrap();
            let long_value = "a".repeat(MAX_HEADER_LINE_BYTES + 1);
            write!(stream, "X-Long: {long_value}\r\n\r\n").unwrap();
        });
        let (stream, _) = listener.accept().unwrap();
        let err = read_request(&stream).unwrap_err();
        client.join().unwrap();

        assert_eq!(err.response, Some((431, "Request Header Fields Too Large")));
    }

    /// A request line longer than [`MAX_HEADER_LINE_BYTES`] with no newline
    /// in it is rejected with `431`, the same bound and treatment
    /// [`MAX_HEADER_LINE_BYTES`] already gives header lines, instead of
    /// buffering an unbounded line first.
    #[test]
    fn read_request_rejects_an_oversized_request_line() {
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let client = std::thread::spawn(move || {
            let mut stream = TcpStream::connect(addr).unwrap();
            let long_path = "a".repeat(MAX_HEADER_LINE_BYTES + 1);
            write!(stream, "GET /{long_path}").unwrap();
            // Never sends the trailing `\r\n`: the point of this test is a
            // request line that keeps growing without ever reaching one.
        });
        let (stream, _) = listener.accept().unwrap();
        let err = read_request(&stream).unwrap_err();
        client.join().unwrap();

        assert_eq!(err.response, Some((431, "Request Header Fields Too Large")));
    }
}
