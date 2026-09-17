//! `tk-play serve`: a graphical, browser-based version of `play` (Fase 6 web
//! UI task).
//!
//! A bare `std::net::TcpListener` HTTP/1.1 server, no framework (the task's
//! own dependency ban): one embedded page (`web/index.html`, HTML/CSS/JS in
//! one file, `include_str!`) talks to a small JSON API over
//! `application/x-www-form-urlencoded` requests. One game at a time, no
//! sessions, no concurrency: requests are handled one connection after
//! another on the same thread that accepts them, exactly like the task
//! asks. All game and engine logic is delegated to [`crate::session`]; this
//! module only routes HTTP requests to it and serialises the result.

use std::net::{TcpListener, TcpStream};
use std::path::PathBuf;

use crate::api;
use crate::http::{self, Request};
use crate::session::Session;

/// The whole page: HTML, CSS and JavaScript in one file, embedded at
/// compile time. No CDN, no external resource: it has to work offline.
const PAGE: &str = include_str!("web/index.html");

/// Runs the server until the listener itself fails (accepting a broken
/// individual connection never stops the loop).
///
/// # Errors
///
/// A string error if `port` cannot be bound (already in use, or `port != 0`
/// but not available), or if the current directory cannot be read (used as
/// the root for [`crate::discovery`]).
pub fn run(engine: String, port: u16, timeout_ms: Option<u64>) -> Result<(), String> {
    let listener = TcpListener::bind(("127.0.0.1", port))
        .map_err(|e| format!("no se pudo escuchar en 127.0.0.1:{port}: {e}"))?;
    let actual_port = listener
        .local_addr()
        .map_err(|e| format!("no se pudo leer el puerto: {e}"))?
        .port();
    println!("tk-play serve: abre http://127.0.0.1:{actual_port} en tu navegador");

    let root: PathBuf = std::env::current_dir()
        .map_err(|e| format!("no se pudo leer el directorio actual: {e}"))?;
    let mut session = Session::new(root, engine, timeout_ms);
    for stream in listener.incoming() {
        match stream {
            Ok(stream) => handle_connection(&mut session, &stream),
            Err(e) => eprintln!("tk-play serve: conexión fallida: {e}"),
        }
    }
    Ok(())
}

fn reply_json(stream: &TcpStream, status: u16, reason: &str, body: &str) {
    if let Err(e) = http::write_json(stream, status, reason, body) {
        eprintln!("tk-play serve: error escribiendo la respuesta: {e}");
    }
}

fn reply_ok_json(stream: &TcpStream, body: &str) {
    reply_json(stream, 200, "OK", body);
}

fn reply_error(stream: &TcpStream, message: &str) {
    reply_json(stream, 400, "Bad Request", &api::error_json(message));
}

/// Dispatches one already-read request to [`Session`] and writes the
/// response. Never panics on a bad request: every error path from
/// `session`/`api` becomes a `400` with `{"ok":false,"error":"..."}`
/// instead (a crashed/unresponsive engine process is exactly such an error,
/// per [`crate::session::Session`]'s own contract).
fn handle_connection(session: &mut Session, stream: &TcpStream) {
    let request = match http::read_request(stream) {
        Ok(r) => r,
        Err(e) => {
            eprintln!("tk-play serve: petición ilegible: {e}");
            return;
        }
    };

    match (request.method.as_str(), request.path.as_str()) {
        ("GET", "/") => {
            if let Err(e) = http::write_response(
                stream,
                200,
                "OK",
                "text/html; charset=utf-8",
                &[],
                PAGE.as_bytes(),
            ) {
                eprintln!("tk-play serve: error escribiendo la página: {e}");
            }
        }
        ("GET", "/api/opponents") => {
            reply_ok_json(stream, &api::discovery_json(session.discovery()))
        }
        ("GET", "/api/state") => reply_ok_json(stream, &api::state_json(&session.snapshot())),
        ("POST", "/api/new") => dispatch(stream, request_new_game(session, &request)),
        ("POST", "/api/move") => dispatch(stream, request_move(session, &request)),
        ("POST", "/api/hint") => dispatch_hint(stream, session),
        ("POST", "/api/resign") => dispatch(stream, session.resign().map(|s| api::state_json(&s))),
        ("POST", "/api/save") => dispatch(stream, request_save_game(session, &request)),
        ("POST", "/api/external/save") => {
            dispatch(stream, request_save_external(session, &request))
        }
        ("GET", "/api/tkn") => reply_tkn(stream, session),
        _ => {
            if let Err(e) = http::write_response(
                stream,
                404,
                "Not Found",
                "text/plain; charset=utf-8",
                &[],
                b"not found",
            ) {
                eprintln!("tk-play serve: error escribiendo 404: {e}");
            }
        }
    }
}

fn request_new_game(session: &mut Session, request: &Request) -> Result<String, String> {
    let form = request.form();
    let req = api::parse_new_game_request(&form)?;
    session.new_game(req).map(|s| api::state_json(&s))
}

fn request_move(session: &mut Session, request: &Request) -> Result<String, String> {
    let form = request.form();
    let (source, decline) = api::parse_move_request(&form)?;
    let (mid, state) = session.play_human_move(source, decline)?;
    Ok(api::move_result_json(mid.as_ref(), &state))
}

fn request_save_game(session: &mut Session, request: &Request) -> Result<String, String> {
    let form = request.form();
    let name = api::parse_save_game_request(&form)?;
    let path = session.save_game(&name)?;
    let state = session.snapshot();
    Ok(api::save_game_json(&path, &state))
}

fn request_save_external(session: &mut Session, request: &Request) -> Result<String, String> {
    let form = request.form();
    let (result, name) = api::parse_save_external_request(&form)?;
    let saved = session.save_external(result, &name)?;
    let state = session.snapshot();
    Ok(api::save_external_json(&saved, &state))
}

fn dispatch(stream: &TcpStream, result: Result<String, String>) {
    match result {
        Ok(body) => reply_ok_json(stream, &body),
        Err(e) => reply_error(stream, &e),
    }
}

fn dispatch_hint(stream: &TcpStream, session: &mut Session) {
    match session.hint() {
        Ok(info) => reply_ok_json(
            stream,
            &format!("{{\"ok\":true,\"hint\":{}}}", api::engine_move_json(&info)),
        ),
        Err(e) => reply_error(stream, &e),
    }
}

fn reply_tkn(stream: &TcpStream, session: &Session) {
    match session.save_tkn() {
        Ok(text) => {
            if let Err(e) = http::write_response(
                stream,
                200,
                "OK",
                "text/plain; charset=utf-8",
                &[(
                    "Content-Disposition",
                    "attachment; filename=\"partida.tkn\"",
                )],
                text.as_bytes(),
            ) {
                eprintln!("tk-play serve: error escribiendo el TKN: {e}");
            }
        }
        Err(e) => reply_error(stream, &e),
    }
}
