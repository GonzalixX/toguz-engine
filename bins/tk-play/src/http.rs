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

/// A parsed HTTP request: enough of it for this server's own routes.
///
/// No route this server has needs a query string (every input beyond the
/// path is a form-encoded body), so the request line's target is only ever
/// split to strip one off `path`, not to keep it: a client that appends
/// `?anything` to a URL still reaches the right route.
#[derive(Debug, Clone)]
pub struct Request {
    /// The method, upper-cased (`"GET"`, `"POST"`, ...).
    pub method: String,
    /// The path, without the query string (e.g. `"/api/move"`).
    pub path: String,
    /// The raw body.
    pub body: Vec<u8>,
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
pub fn parse_form(body: &str) -> HashMap<String, String> {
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
/// A string error if the request line is missing, malformed, or the socket
/// closes before the declared `Content-Length` body arrives.
pub fn read_request(stream: &TcpStream) -> Result<Request, String> {
    let mut reader = BufReader::new(stream);

    let mut line = String::new();
    reader
        .read_line(&mut line)
        .map_err(|e| format!("error de E/S leyendo la petición: {e}"))?;
    if line.is_empty() {
        return Err("conexión cerrada antes de enviar una petición".to_string());
    }
    let mut parts = line.trim_end().splitn(3, ' ');
    let method = parts
        .next()
        .filter(|s| !s.is_empty())
        .ok_or_else(|| "línea de petición vacía".to_string())?
        .to_ascii_uppercase();
    let target = parts
        .next()
        .ok_or_else(|| "línea de petición sin ruta".to_string())?;
    let path = strip_query(target);

    let mut content_length: usize = 0;
    loop {
        let mut header_line = String::new();
        reader
            .read_line(&mut header_line)
            .map_err(|e| format!("error de E/S leyendo cabeceras: {e}"))?;
        let trimmed = header_line.trim_end_matches(['\r', '\n']);
        if trimmed.is_empty() {
            break;
        }
        if let Some((name, value)) = trimmed.split_once(':') {
            if name.trim().eq_ignore_ascii_case("content-length") {
                content_length = value.trim().parse().unwrap_or(0);
            }
        }
    }

    let mut body = vec![0u8; content_length];
    if content_length > 0 {
        reader
            .read_exact(&mut body)
            .map_err(|e| format!("error de E/S leyendo el cuerpo: {e}"))?;
    }

    Ok(Request { method, path, body })
}

/// Writes a complete HTTP/1.1 response to `stream` and closes the
/// connection (`Connection: close`).
///
/// # Errors
///
/// A string error if writing to the socket fails (the client is very likely
/// already gone; the caller should not treat this as fatal to the server).
pub fn write_response(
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
pub fn write_json(stream: &TcpStream, status: u16, reason: &str, body: &str) -> Result<(), String> {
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
    }
}
