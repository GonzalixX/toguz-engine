//! `tk-play serve`: a graphical, browser-based version of `play` (Fase 6 web
//! UI task).
//!
//! A bare `std::net::TcpListener` HTTP/1.1 server, no framework (the task's
//! own dependency ban): one embedded page (`web/index.html` and the
//! stylesheet and ES modules beside it, all `include_str!`) talks to a small
//! JSON API over `application/x-www-form-urlencoded` requests. One game at a
//! time, no sessions.
//!
//! **Request handling itself is still single-threaded and un-concurrent**,
//! exactly as the Fase 6 task that wrote this file originally asked:
//! requests are handled one connection after another on the same thread that
//! accepts them, below, and that has not changed. What changed in Fase 7
//! Bloque 1, as a **new** decision on top of that one (not a reopening of
//! it -- approved explicitly under this framing): a `go` against the engine
//! no longer runs *inside* a request at all. `crate::session::Session`
//! hands it to a dedicated worker thread (`spawn_thinking_worker`) and
//! returns immediately, so every request this loop handles -- including the
//! one that starts a search -- is short again, the same "no concurrency in
//! request handling" property the original design meant to protect. Before
//! this change, one long `go` held the *entire* server hostage for its whole
//! budget (up to 10s observed in practice): no other request, not even
//! `GET /api/state`, could be answered until it returned. A short-lived
//! `POST /api/thinking/poll`, called in a loop, is how the page now watches
//! a search in flight and learns when it is done -- see
//! `crate::session::Session::start_thinking`/`poll_thinking`/
//! `cancel_thinking` for where the actual state lives. So the invariant this
//! comment used to describe is not just preserved, it holds *better* than
//! before: a busy engine can no longer starve every other request the way it
//! used to.
//!
//! All game and engine logic is delegated to `crate::session`; this
//! module only routes HTTP requests to it and serialises the result.

use std::net::{TcpListener, TcpStream};
use std::path::PathBuf;

use crate::api;
use crate::http::{self, Request};
use crate::session::Session;

/// One embedded file: the path the page asks for it by, its media type, and
/// its contents.
type Asset = (&'static str, &'static str, &'static str);

const CSS: &str = "text/css; charset=utf-8";
const JS: &str = "text/javascript; charset=utf-8";

/// Builds the asset table, so that each file's path is written exactly once:
/// the path the browser asks for is also where the file is on disk, under
/// `web/`, and the two cannot drift apart.
macro_rules! assets {
    ($($path:literal => $content_type:ident),* $(,)?) => {
        &[$(($path, $content_type, include_str!(concat!("web", $path))),)*]
    };
}

/// Everything the page loads, embedded at compile time. No CDN, no bundler,
/// no external resource of any kind: it has to work offline.
///
/// The HTML is only a skeleton; the stylesheet and the ES modules beside it
/// are what the browser fetches next, each one served from here at the very
/// path the page names. Adding a module means adding a line to this table --
/// there is no directory walk at run time on purpose, so a release binary
/// carries its whole front end inside it.
const ASSETS: &[Asset] = assets! {
    "/app.css" => CSS,
    "/js/main.js" => JS,
    "/js/model.js" => JS,
    "/js/view.js" => JS,
    "/js/controller.js" => JS,
    "/js/api.js" => JS,
    "/js/board.js" => JS,
    "/js/animation.js" => JS,
    "/js/dialogs.js" => JS,
    "/js/dom.js" => JS,
    "/js/bus.js" => JS,
    "/js/view/analysis.js" => JS,
    "/js/view/banners.js" => JS,
    "/js/view/book.js" => JS,
    "/js/view/board.js" => JS,
    "/js/view/cards.js" => JS,
    "/js/view/controls.js" => JS,
    "/js/view/dialog.js" => JS,
    "/js/view/evalbar.js" => JS,
    "/js/view/external.js" => JS,
    "/js/view/history.js" => JS,
    "/js/view/labels.js" => JS,
    "/js/view/lastmove.js" => JS,
    "/js/view/setup.js" => JS,
};

/// The page itself.
const PAGE: &str = include_str!("web/index.html");

/// Runs the server until the listener itself fails (accepting a broken
/// individual connection never stops the loop).
///
/// # Errors
///
/// A string error if `port` cannot be bound (already in use, or `port != 0`
/// but not available), or if the current directory cannot be read (used as
/// the root for `crate::discovery`).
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

/// Serves one embedded file. `no-store` because the only reason this server
/// exists is to look at the page being worked on: a cached module from the
/// previous build would be a lie, and there is nothing to save by caching a
/// file that comes from memory over the loopback interface.
fn reply_asset(stream: &TcpStream, content_type: &str, body: &str) {
    if let Err(e) = http::write_response(
        stream,
        200,
        "OK",
        content_type,
        &[("Cache-Control", "no-store")],
        body.as_bytes(),
    ) {
        eprintln!("tk-play serve: error escribiendo la página: {e}");
    }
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
            if let Some((status, reason)) = e.response {
                let _ = http::write_response(
                    stream,
                    status,
                    reason,
                    "text/plain; charset=utf-8",
                    &[],
                    reason.as_bytes(),
                );
            }
            return;
        }
    };

    if request.method == "POST" && !origin_is_allowed(request.origin.as_deref()) {
        reply_forbidden(stream);
        return;
    }

    match (request.method.as_str(), request.path.as_str()) {
        ("GET", "/") => reply_asset(stream, "text/html; charset=utf-8", PAGE),
        ("GET", "/api/opponents") => {
            reply_ok_json(stream, &api::discovery_json(session.discovery()))
        }
        ("GET", "/api/state") => reply_ok_json(stream, &api::state_json(&session.snapshot())),
        ("POST", "/api/new") => dispatch(stream, request_new_game(session, &request)),
        ("POST", "/api/resume") => dispatch(stream, request_resume_game(session, &request)),
        ("POST", "/api/move") => dispatch_move(stream, request_move(session, &request)),
        ("POST", "/api/engine-move") => {
            dispatch_move(stream, request_engine_move(session, &request))
        }
        ("POST", "/api/hint") => dispatch_hint(stream, session),
        ("POST", "/api/think-more") => dispatch_think_more(stream, session),
        ("POST", "/api/thinking/poll") => dispatch(
            stream,
            session
                .poll_thinking()
                .map(|s| api::thinking_status_json(&s)),
        ),
        ("POST", "/api/thinking/cancel") => dispatch(
            stream,
            session
                .cancel_thinking()
                .map(|()| api::state_json(&session.snapshot())),
        ),
        ("POST", "/api/undo") => dispatch(stream, session.undo().map(|s| api::state_json(&s))),
        ("POST", "/api/board") => dispatch(stream, request_board(session, &request)),
        ("POST", "/api/resign") => dispatch(stream, session.resign().map(|s| api::state_json(&s))),
        ("POST", "/api/save") => dispatch(stream, request_save_game(session, &request)),
        ("POST", "/api/external/save") => {
            dispatch(stream, request_save_external(session, &request))
        }
        ("POST", "/api/book") => dispatch(stream, request_book(session, &request)),
        ("GET", "/api/tkn") => reply_tkn(stream, session),
        ("GET", path) => match ASSETS.iter().find(|(p, _, _)| *p == path) {
            Some((_, content_type, body)) => reply_asset(stream, content_type, body),
            None => reply_not_found(stream),
        },
        _ => reply_not_found(stream),
    }
}

fn reply_not_found(stream: &TcpStream) {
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

/// Answers `403 Forbidden`, for a `POST` whose `Origin` header
/// [`origin_is_allowed`] rejected, before any route runs.
fn reply_forbidden(stream: &TcpStream) {
    if let Err(e) = http::write_response(
        stream,
        403,
        "Forbidden",
        "text/plain; charset=utf-8",
        &[],
        b"forbidden",
    ) {
        eprintln!("tk-play serve: error escribiendo 403: {e}");
    }
}

/// Whether a `POST` carrying this `Origin` header is one this server
/// accepts: this process's own embedded page, served from `127.0.0.1` or
/// `localhost` at any port. `None` (no `Origin` header at all -- `curl`,
/// this binary's own test suite, and every request a browser does not treat
/// as cross-origin) is accepted too: the header only exists at all because a
/// browser's own fetch machinery added it, so its absence is not itself
/// suspicious. This server listens on `127.0.0.1` only, but that alone does
/// not stop a page open in the same browser, on a different origin
/// entirely, from still reaching it with a `POST` -- exactly what this
/// check exists to refuse.
fn origin_is_allowed(origin: Option<&str>) -> bool {
    let Some(origin) = origin else {
        return true;
    };
    let Some(host_and_port) = origin
        .strip_prefix("http://")
        .map(|rest| rest.split('/').next().unwrap_or(""))
    else {
        return false;
    };
    host_and_port == "127.0.0.1"
        || host_and_port.starts_with("127.0.0.1:")
        || host_and_port == "localhost"
        || host_and_port.starts_with("localhost:")
}

fn request_new_game(session: &mut Session, request: &Request) -> Result<String, String> {
    let form = request.form();
    let req = api::parse_new_game_request(&form)?;
    session.new_game(req).map(|s| api::state_json(&s))
}

fn request_resume_game(session: &mut Session, request: &Request) -> Result<String, String> {
    let form = request.form();
    let req = api::parse_resume_game_request(&form)?;
    session.resume_game(req).map(|s| api::state_json(&s))
}

/// Why an action against the current game was not applied, which is not the
/// same question as what went wrong. "That move is not legal" and "that
/// request was legal, but for a position that is no longer the current one"
/// are different enough that the page has to be able to tell them apart
/// without reading Spanish: the first is something to show the human player, the second
/// is something to quietly resync from. They go out as `400` and `409`
/// respectively.
///
/// Shared by `/api/move` and `/api/engine-move`: splitting the human player's own move
/// from the engine's reply (`Session::play_human_move`'s own doc comment)
/// still leaves both as one kind of request from the page's point of view --
/// something that can be rejected outright or found to be stale -- so one
/// error type and one `dispatch_move` serve both.
enum MoveError {
    Rejected(String),
    Stale(String),
}

fn request_move(session: &mut Session, request: &Request) -> Result<String, MoveError> {
    let form = request.form();
    let (source, decline) = api::parse_move_request(&form).map_err(MoveError::Rejected)?;
    if let Some(from_ply) = api::parse_from_ply(&form).map_err(MoveError::Rejected)? {
        let current = session.snapshot().ply;
        if current != from_ply {
            // Deliberately says nothing about whose fault it is: the same
            // answer serves a duplicated request in an ordinary game and a
            // page that has fallen behind an external session.
            return Err(MoveError::Stale(format!(
                "esta jugada iba para una posición que ya no es la actual \
                 (iba tras {from_ply} jugadas y la partida va por {current})"
            )));
        }
    }
    let (mid, gains, state) = session
        .play_human_move(source, decline)
        .map_err(MoveError::Rejected)?;
    Ok(api::move_result_json(mid.as_ref(), &gains, &state))
}

/// Asks the engine to answer the move `/api/move` just confirmed
/// (`Session::play_engine_reply`) -- a request of its own, so the page never
/// has to wait for the engine to finish thinking before it can trust the
/// board `/api/move` just handed it (`docs/history/fase-7.md`'s task for this
/// file).
///
/// `from_ply` guards this exactly like `/api/move`'s own does: the ply the
/// page believed the position was at (the ply `/api/move` just reported,
/// i.e. right after the human player's own move), so a duplicated request cannot make
/// the engine answer twice.
fn request_engine_move(session: &mut Session, request: &Request) -> Result<String, MoveError> {
    let form = request.form();
    if let Some(from_ply) = api::parse_from_ply(&form).map_err(MoveError::Rejected)? {
        let current = session.snapshot().ply;
        if current != from_ply {
            return Err(MoveError::Stale(format!(
                "esta petición de respuesta del motor iba para una posición que ya no es la \
                 actual (iba tras {from_ply} jugadas y la partida va por {current})"
            )));
        }
    }
    let state = session.play_engine_reply().map_err(MoveError::Rejected)?;
    Ok(api::state_json(&state))
}

fn dispatch_move(stream: &TcpStream, result: Result<String, MoveError>) {
    match result {
        Ok(body) => reply_ok_json(stream, &body),
        Err(MoveError::Rejected(e)) => reply_error(stream, &e),
        Err(MoveError::Stale(e)) => reply_json(stream, 409, "Conflict", &api::error_json(&e)),
    }
}

/// The opening-book explorer (`POST /api/book`): read-only, and pointedly
/// **not** about the game in progress. It takes a book and a line of moves,
/// not a position from the session, so it can be opened and navigated with
/// no game started at all -- which is how a reference tool has to work.
fn request_book(session: &Session, request: &Request) -> Result<String, String> {
    let form = request.form();
    let (stem, line) = api::parse_book_request(&form)?;
    let path = session.book_path(&stem)?;
    let view = crate::book_view::view(&stem, &path, &line)?;
    Ok(api::book_view_json(&view))
}

fn request_board(session: &Session, request: &Request) -> Result<String, String> {
    let ply = api::parse_ply(&request.form())?;
    Ok(format!(
        "{{\"ok\":true,\"board\":{}}}",
        api::board_snapshot_json(&session.board_at(ply)?)
    ))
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

/// Starts a hint search and returns the current snapshot (`thinking: true`)
/// -- the actual report comes later, from `POST /api/thinking/poll`
/// (Fase 7 Bloque 1: `Session::hint` no longer waits for the engine).
fn dispatch_hint(stream: &TcpStream, session: &mut Session) {
    match session.hint() {
        Ok(()) => reply_ok_json(stream, &api::state_json(&session.snapshot())),
        Err(e) => reply_error(stream, &e),
    }
}

/// Starts "pensar más" and returns the current snapshot (`thinking: true`)
/// -- same pattern as [`dispatch_hint`], the actual (larger, possibly
/// resumed) report comes later from `POST /api/thinking/poll` (Fase 7
/// Bloque 3).
fn dispatch_think_more(stream: &TcpStream, session: &mut Session) {
    match session.think_more() {
        Ok(()) => reply_ok_json(stream, &api::state_json(&session.snapshot())),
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
