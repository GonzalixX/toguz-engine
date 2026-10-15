//! `tk-play serve`: a graphical, browser-based version of `play`.
//!
//! A bare `std::net::TcpListener` HTTP/1.1 server, no framework: one embedded
//! page (`web/index.html` and the stylesheet and ES modules beside it, all
//! `include_str!`) talks to a small JSON API over
//! `application/x-www-form-urlencoded` requests. One game at a time.
//!
//! **Concurrency.** Every accepted connection is handled on its own thread, so
//! an idle connection (browsers open speculative sockets they never use) can
//! never block anybody else, and each stream carries a read and a write
//! timeout so such sockets are dropped instead of lingering. The single
//! [`Session`] lives behind an `Arc<Mutex<_>>`. The lock is held only while a
//! request touches the session state: a request is read from the socket
//! *before* locking, the response is computed under the lock into a
//! [`Response`] value, and it is written to the socket *after* the lock is
//! released. A search against the engine never runs inside a request at all:
//! `crate::session::Session` hands it to a dedicated worker thread and the
//! page watches it with short `POST /api/thinking/poll` calls, so the lock is
//! never held across an engine search either. (Starting a game does spawn the
//! engine process and wait for its handshake under the lock; that is the one
//! long critical section, and it is the game being replaced anyway.)
//!
//! All game and engine logic is delegated to `crate::session`; this module
//! only routes HTTP requests to it and serialises the result.

use std::net::{TcpListener, TcpStream};
use std::path::PathBuf;
use std::sync::atomic::{AtomicUsize, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::Duration;

use crate::api;
use crate::error::ApiError;
use crate::http::{self, Request};
use crate::session::Session;

/// How long a connection may stay silent before the server drops it: an idle
/// speculative socket from a browser must not hold a thread forever.
const READ_TIMEOUT: Duration = Duration::from_secs(5);

/// How long writing a response may block on a client that stopped reading.
const WRITE_TIMEOUT: Duration = Duration::from_secs(10);

/// Most connections served at once; further ones are closed immediately. A
/// local single-user page needs a handful, so this only bounds a runaway
/// client.
const MAX_CONNECTIONS: usize = 64;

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

/// Runs the server until the listener itself fails (a broken individual
/// connection never stops the loop).
///
/// # Errors
///
/// A string error if `port` cannot be bound (already in use, or `port != 0`
/// but not available), or if the current directory cannot be read (used as
/// the root for `crate::discovery`).
pub fn run(engine: String, port: u16, timeout_ms: Option<u64>) -> Result<(), String> {
    let listener = TcpListener::bind(("127.0.0.1", port))
        .map_err(|e| format!("cannot listen on 127.0.0.1:{port}: {e}"))?;
    let actual_port = listener
        .local_addr()
        .map_err(|e| format!("cannot read the bound port: {e}"))?
        .port();
    println!("tk-play serve: open http://127.0.0.1:{actual_port} in your browser");

    let root: PathBuf =
        std::env::current_dir().map_err(|e| format!("cannot read the current directory: {e}"))?;
    serve(listener, Session::new(root, engine, timeout_ms));
    Ok(())
}

/// Accepts connections on `listener` forever, one thread per connection.
fn serve(listener: TcpListener, session: Session) {
    let session = Arc::new(Mutex::new(session));
    let active = Arc::new(AtomicUsize::new(0));
    for stream in listener.incoming() {
        let stream = match stream {
            Ok(stream) => stream,
            Err(e) => {
                eprintln!("tk-play serve: connection failed: {e}");
                continue;
            }
        };
        let guard = ConnectionGuard::enter(&active);
        if guard.count > MAX_CONNECTIONS {
            continue; // dropping the guard and the stream frees the slot
        }
        let session = Arc::clone(&session);
        let spawned = std::thread::Builder::new()
            .name("tk-play-conn".to_string())
            .spawn(move || {
                let _guard = guard; // released when the thread ends, panic included
                handle_connection(&session, &stream);
            });
        if let Err(e) = spawned {
            eprintln!("tk-play serve: cannot spawn a connection thread: {e}");
        }
    }
}

/// One slot of the connection counter, released on drop so that a handler
/// that panics (or a failed thread spawn) still frees it.
struct ConnectionGuard {
    counter: Arc<AtomicUsize>,
    /// The number of connections including this one, at entry.
    count: usize,
}

impl ConnectionGuard {
    fn enter(counter: &Arc<AtomicUsize>) -> Self {
        let count = counter.fetch_add(1, Ordering::SeqCst) + 1;
        ConnectionGuard {
            counter: Arc::clone(counter),
            count,
        }
    }
}

impl Drop for ConnectionGuard {
    fn drop(&mut self) {
        self.counter.fetch_sub(1, Ordering::SeqCst);
    }
}

/// Locks the session, recovering from poisoning: a handler that panicked
/// must not turn every later request into a panic too.
fn lock(session: &Mutex<Session>) -> MutexGuard<'_, Session> {
    session.lock().unwrap_or_else(PoisonError::into_inner)
}

/// A fully computed HTTP response, written to the socket only after the
/// session lock has been released.
struct Response {
    status: u16,
    reason: &'static str,
    content_type: &'static str,
    headers: Vec<(&'static str, &'static str)>,
    body: Vec<u8>,
}

impl Response {
    fn new(status: u16, reason: &'static str, content_type: &'static str, body: Vec<u8>) -> Self {
        Response {
            status,
            reason,
            content_type,
            headers: Vec::new(),
            body,
        }
    }

    /// An embedded file. `no-store` because the only reason this server
    /// exists is to look at the page being worked on: a cached module from
    /// the previous build would be a lie, and there is nothing to save by
    /// caching a file that comes from memory over the loopback interface.
    fn asset(content_type: &'static str, body: &str) -> Self {
        let mut r = Response::new(200, "OK", content_type, body.as_bytes().to_vec());
        r.headers.push(("Cache-Control", "no-store"));
        r
    }

    fn json(status: u16, reason: &'static str, body: &str) -> Self {
        Response::new(
            status,
            reason,
            "application/json; charset=utf-8",
            body.as_bytes().to_vec(),
        )
    }

    fn ok_json(body: &str) -> Self {
        Response::json(200, "OK", body)
    }

    fn text(status: u16, reason: &'static str) -> Self {
        Response::new(
            status,
            reason,
            "text/plain; charset=utf-8",
            reason.as_bytes().to_vec(),
        )
    }

    /// `Ok(body)` as a `200`; an error as its status (`409` for a stale
    /// position, `400` otherwise) with its code.
    fn from_result(result: Result<String, ApiError>) -> Self {
        match result {
            Ok(body) => Response::ok_json(&body),
            Err(e) if e.code == "stale-position" => {
                Response::json(409, "Conflict", &api::error_json(&e))
            }
            Err(e) => Response::json(400, "Bad Request", &api::error_json(&e)),
        }
    }

    fn write(&self, stream: &TcpStream) {
        if let Err(e) = http::write_response(
            stream,
            self.status,
            self.reason,
            self.content_type,
            &self.headers,
            &self.body,
        ) {
            eprintln!("tk-play serve: error writing the response: {e}");
        }
    }
}

/// Reads one request off `stream`, computes its response and writes it. The
/// socket gets read and write timeouts first, and the session lock is only
/// taken inside [`route`], never while this function waits on the socket.
fn handle_connection(session: &Mutex<Session>, stream: &TcpStream) {
    if stream.set_read_timeout(Some(READ_TIMEOUT)).is_err()
        || stream.set_write_timeout(Some(WRITE_TIMEOUT)).is_err()
    {
        return;
    }
    let request = match http::read_request(stream) {
        Ok(r) => r,
        Err(e) => {
            eprintln!("tk-play serve: unreadable request: {e}");
            if let Some((status, reason)) = e.response {
                Response::text(status, reason).write(stream);
            }
            return;
        }
    };
    route(session, &request).write(stream);
}

/// Dispatches one already-read request to [`Session`]. Never panics on a bad
/// request: every error path from `session`/`api` becomes a `400` with
/// `{"ok":false,"code":"...","error":"..."}` instead (a crashed or
/// unresponsive engine process is exactly such an error, per
/// [`crate::session::Session`]'s own contract). A stale request (see
/// [`ApiError`]'s `stale-position`) is a `409`.
fn route(session: &Mutex<Session>, request: &Request) -> Response {
    if request.method == "POST" && !origin_is_allowed(request.origin.as_deref()) {
        return Response::text(403, "Forbidden");
    }

    match (request.method.as_str(), request.path.as_str()) {
        ("GET", "/") => Response::asset("text/html; charset=utf-8", PAGE),
        ("GET", "/api/opponents") => {
            Response::ok_json(&api::discovery_json(lock(session).discovery()))
        }
        ("GET", "/api/state") => Response::ok_json(&api::state_json(&lock(session).snapshot())),
        ("GET", "/api/tkn") => reply_tkn(&lock(session)),
        ("POST", path) => Response::from_result(route_post(session, path, request)),
        ("GET", path) => match ASSETS.iter().find(|(p, _, _)| *p == path) {
            Some((_, content_type, body)) => Response::asset(content_type, body),
            None => Response::text(404, "Not Found"),
        },
        _ => Response::text(404, "Not Found"),
    }
}

/// Every `POST` route, as a body or an [`ApiError`].
fn route_post(session: &Mutex<Session>, path: &str, request: &Request) -> Result<String, ApiError> {
    let form = request.form();
    match path {
        "/api/new" => {
            let req = api::parse_new_game_request(&form)?;
            Ok(api::state_json(&lock(session).new_game(req)?))
        }
        "/api/resume" => {
            let req = api::parse_resume_game_request(&form)?;
            Ok(api::state_json(&lock(session).resume_game(req)?))
        }
        "/api/move" => request_move(session, &form),
        "/api/engine-move" => request_engine_move(session, &form),
        // Starting a search returns the current snapshot (`thinking: true`);
        // the actual report comes later, from `POST /api/thinking/poll`.
        "/api/hint" => {
            let mut s = lock(session);
            s.hint()?;
            Ok(api::state_json(&s.snapshot()))
        }
        "/api/think-more" => {
            let mut s = lock(session);
            s.think_more()?;
            Ok(api::state_json(&s.snapshot()))
        }
        "/api/thinking/poll" => Ok(api::thinking_status_json(&lock(session).poll_thinking()?)),
        "/api/thinking/cancel" => {
            let mut s = lock(session);
            s.cancel_thinking()?;
            Ok(api::state_json(&s.snapshot()))
        }
        "/api/undo" => Ok(api::state_json(&lock(session).undo()?)),
        "/api/board" => {
            let ply = api::parse_ply(&form)?;
            Ok(format!(
                "{{\"ok\":true,\"board\":{}}}",
                api::board_snapshot_json(&lock(session).board_at(ply)?)
            ))
        }
        "/api/resign" => Ok(api::state_json(&lock(session).resign()?)),
        "/api/save" => {
            let name = api::parse_save_game_request(&form)?;
            let mut s = lock(session);
            let path = s.save_game(&name)?;
            Ok(api::save_game_json(&path, &s.snapshot()))
        }
        "/api/external/save" => {
            let (result, name) = api::parse_save_external_request(&form)?;
            let mut s = lock(session);
            let saved = s.save_external(result, &name)?;
            Ok(api::save_external_json(&saved, &s.snapshot()))
        }
        "/api/book" => request_book(session, &form),
        _ => Err(ApiError::new("not-found", "unknown API route")),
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

type Form = std::collections::HashMap<String, String>;

/// The error a request guarded by `from_ply` gets when the game has moved on.
/// Deliberately says nothing about whose fault it is: the same answer serves
/// a duplicated request in an ordinary game and a page that has fallen behind
/// an external session. The page tells it from a rejection by its code
/// (`stale-position`, HTTP 409) and resyncs in silence.
fn stale(what: &str, from_ply: u16, current: u16) -> ApiError {
    ApiError::new(
        "stale-position",
        format!(
            "this {what} was for a position that is no longer the current one \
             (it was after {from_ply} plies and the game is at {current})"
        ),
    )
}

/// `POST /api/move`: plays the human player's own move, guarded by `from_ply`
/// (checked and applied under one lock, so a duplicate cannot slip between
/// the two).
fn request_move(session: &Mutex<Session>, form: &Form) -> Result<String, ApiError> {
    let (source, decline) = api::parse_move_request(form)?;
    let from_ply = api::parse_from_ply(form)?;
    let mut s = lock(session);
    if let Some(from_ply) = from_ply {
        let current = s.snapshot().ply;
        if current != from_ply {
            return Err(stale("move", from_ply, current));
        }
    }
    let (mid, gains, state) = s.play_human_move(source, decline)?;
    Ok(api::move_result_json(mid.as_ref(), &gains, &state))
}

/// `POST /api/engine-move`: starts the engine's answer to the move
/// `/api/move` just confirmed (`Session::play_engine_reply`) -- a request of
/// its own, so the page never has to wait for the engine to finish thinking
/// before it can trust the board `/api/move` just handed it.
///
/// `from_ply` guards this exactly like `/api/move`'s own does, so a
/// duplicated request cannot make the engine answer twice.
fn request_engine_move(session: &Mutex<Session>, form: &Form) -> Result<String, ApiError> {
    let from_ply = api::parse_from_ply(form)?;
    let mut s = lock(session);
    if let Some(from_ply) = from_ply {
        let current = s.snapshot().ply;
        if current != from_ply {
            return Err(stale("engine-move request", from_ply, current));
        }
    }
    Ok(api::state_json(&s.play_engine_reply()?))
}

/// The opening-book explorer (`POST /api/book`): read-only, and pointedly
/// **not** about the game in progress. It takes a book and a line of moves,
/// not a position from the session, so it can be opened and navigated with
/// no game started at all -- which is how a reference tool has to work.
fn request_book(session: &Mutex<Session>, form: &Form) -> Result<String, ApiError> {
    let (stem, line) = api::parse_book_request(form)?;
    // Only the allow-listed path is taken under the lock; reading the book
    // file happens after it is released.
    let path = lock(session).book_path(&stem)?;
    let view = crate::book_view::view(&stem, &path, &line)?;
    Ok(api::book_view_json(&view))
}

fn reply_tkn(session: &Session) -> Response {
    match session.save_tkn() {
        Ok(text) => {
            let mut r = Response::new(200, "OK", "text/plain; charset=utf-8", text.into_bytes());
            r.headers
                .push(("Content-Disposition", "attachment; filename=\"game.tkn\""));
            r
        }
        Err(e) => Response::json(400, "Bad Request", &api::error_json(&e)),
    }
}
