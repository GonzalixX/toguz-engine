//! Integration tests for `tk-play serve`: a real HTTP client (raw
//! `std::net::TcpStream`, no HTTP crate — the task's own dependency ban
//! applies to test code too) talking to a real spawned `tk-play serve`
//! process, which in turn talks TKP to `tk-play`'s own minimal test engine
//! (`tests/support/fake_engine.rs`, not the real `tk-engine`: see that
//! file's own doc comment for why).

use std::io::{BufRead, BufReader, Read, Write};
use std::net::TcpStream;
use std::process::{Child, Command, Stdio};

mod support;

/// A `tk-play serve` process bound to an OS-assigned port, killed on drop.
struct TestServer {
    child: Child,
    port: u16,
}

impl TestServer {
    /// Spawns `tk-play serve --engine <fake_engine> --port 0` with `cwd` as
    /// its current directory (so [`crate::discovery`]'s scan is hermetic),
    /// and waits for its startup line to learn the assigned port.
    fn start(cwd: &std::path::Path) -> Self {
        let mut child = Command::new(env!("CARGO_BIN_EXE_tk-play"))
            .args([
                "serve",
                "--engine",
                support::fake_engine_path().to_str().expect("utf-8 path"),
                "--port",
                "0",
            ])
            .current_dir(cwd)
            .stdout(Stdio::piped())
            .stderr(Stdio::inherit())
            .spawn()
            .expect("spawn tk-play serve");

        let stdout = child.stdout.take().expect("piped stdout");
        let mut reader = BufReader::new(stdout);
        let mut line = String::new();
        reader.read_line(&mut line).expect("read startup line");
        let after = line
            .split("127.0.0.1:")
            .nth(1)
            .unwrap_or_else(|| panic!("unexpected startup line: {line:?}"));
        let port_text: String = after.chars().take_while(|c| c.is_ascii_digit()).collect();
        let port: u16 = port_text
            .parse()
            .unwrap_or_else(|_| panic!("could not parse port from {line:?}"));

        TestServer { child, port }
    }

    /// Sends one request and returns `(status, body)`. Every request gets
    /// its own connection (the server always closes after replying).
    fn request(&self, method: &str, path: &str, form: Option<&str>) -> (u16, String) {
        let mut stream =
            TcpStream::connect(("127.0.0.1", self.port)).expect("connect to tk-play serve");
        let body = form.unwrap_or("");
        let mut req = format!("{method} {path} HTTP/1.1\r\nHost: localhost\r\n");
        req.push_str("Content-Type: application/x-www-form-urlencoded\r\n");
        req.push_str(&format!("Content-Length: {}\r\n", body.len()));
        req.push_str("Connection: close\r\n\r\n");
        req.push_str(body);
        stream.write_all(req.as_bytes()).expect("write request");
        stream.shutdown(std::net::Shutdown::Write).ok();

        let mut response = String::new();
        stream.read_to_string(&mut response).expect("read response");
        let status: u16 = response
            .lines()
            .next()
            .and_then(|line| line.split_whitespace().nth(1))
            .and_then(|code| code.parse().ok())
            .unwrap_or_else(|| panic!("no status line in response: {response:?}"));
        let body = response
            .split_once("\r\n\r\n")
            .map(|(_, b)| b.to_string())
            .unwrap_or_default();
        (status, body)
    }

    fn get(&self, path: &str) -> (u16, String) {
        self.request("GET", path, None)
    }

    fn post(&self, path: &str, form: &str) -> (u16, String) {
        self.request("POST", path, Some(form))
    }
}

impl Drop for TestServer {
    fn drop(&mut self) {
        let _ = self.child.kill();
        let _ = self.child.wait();
    }
}

/// A field lookup crude enough for this test file's own hand-written JSON:
/// finds `"key":` and returns the raw value that follows — a quoted string,
/// a flat `[...]` array (none of the arrays this file inspects nest another
/// array or object inside), or a bare number/`true`/`false`. Not a JSON
/// parser (matching the server's own choice not to add one), just enough to
/// assert on specific fields.
fn field(json: &str, key: &str) -> String {
    let needle = format!("\"{key}\":");
    let start = json
        .find(&needle)
        .unwrap_or_else(|| panic!("key {key:?} not found in {json}"))
        + needle.len();
    let rest = &json[start..];
    if let Some(stripped) = rest.strip_prefix('"') {
        let end = stripped.find('"').expect("closing quote");
        stripped[..end].to_string()
    } else if let Some(stripped) = rest.strip_prefix('[') {
        let end = stripped.find(']').expect("closing bracket");
        format!("[{}]", &stripped[..end])
    } else {
        let end = rest
            .find([',', '}'])
            .unwrap_or_else(|| panic!("no terminator after {key:?} in {json}"));
        rest[..end].to_string()
    }
}

fn new_classic_game(server: &TestServer, color: &str) -> String {
    let (status, body) = server.post(
        "/api/new",
        &format!("ruleset=kazakh&color={color}&level=classic&tc=movetime&movetime_ms=200"),
    );
    assert_eq!(status, 200, "body: {body}");
    assert_eq!(field(&body, "ok"), "true", "body: {body}");
    body
}

/// Starts an external anchor session (Fase 6 Paso 5): `human_color` is the
/// colour the human player declares he plays in the real, external game -- our own
/// engine automatically takes that colour, exactly like
/// [`crate::session::ExternalMeta`]'s own doc comment describes.
fn new_external_game(
    server: &TestServer,
    human_color: &str,
    rival: &str,
    platform: &str,
) -> String {
    let (status, body) = server.post(
        "/api/new",
        &format!(
            "ruleset=kazakh&color={human_color}&level=classic&tc=movetime&movetime_ms=200\
             &mode=external&rival={rival}&platform={platform}"
        ),
    );
    assert_eq!(status, 200, "body: {body}");
    assert_eq!(field(&body, "ok"), "true", "body: {body}");
    body
}

/// Polls `POST /api/thinking/poll` until it reports anything other than
/// `"busy"` (Fase 7 Bloque 1: `/api/engine-move`/`/api/hint` only *start* a
/// search now, `session.rs::start_thinking`'s own doc comment). Returns the
/// poll response itself, still wrapped in its own `"status"`/`"kind"`
/// envelope (`{"...,"state":{...}}"` for a finished engine move) -- every
/// field this test file's own crude `field()` helper looks up is unique
/// enough across that envelope that reading straight through it works the
/// same as reading the unwrapped state used to.
///
/// The fake engine this test file talks to (`tests/support/fake_engine.rs`)
/// answers within a handful of milliseconds, so this loop is only ever a few
/// iterations in practice; the deadline below is a generous ceiling against
/// a genuine hang, not a budget this is expected to spend.
fn poll_thinking_until_done(server: &TestServer) -> (u16, String) {
    let deadline = std::time::Instant::now() + std::time::Duration::from_secs(5);
    loop {
        let (status, body) = server.post("/api/thinking/poll", "");
        if status != 200 || field(&body, "status") != "busy" {
            return (status, body);
        }
        assert!(
            std::time::Instant::now() < deadline,
            "the fake engine never finished thinking: last poll body {body}"
        );
        std::thread::sleep(std::time::Duration::from_millis(5));
    }
}

/// Plays `form` through `/api/move`, then immediately asks the engine to
/// reply through `/api/engine-move` and polls until it is done
/// ([`poll_thinking_until_done`]), returning the final `(status, body)` --
/// mirroring the single round trip `/api/move` itself used to be before the
/// two were split (`docs/history/fase-7.md`'s task for this file). Most of
/// this test file's own game-flow tests only care about the state once both
/// have happened, not about the intermediate one `/api/move` alone now
/// answers with (covered on its own by
/// `move_response_carries_the_board_right_after_the_human_move`).
fn play_move_and_engine_reply(server: &TestServer, form: &str) -> (u16, String) {
    let (status, body) = server.post("/api/move", form);
    if status != 200 {
        return (status, body);
    }
    let ply = field(&body, "ply");
    let (status, body) = server.post("/api/engine-move", &format!("from_ply={ply}"));
    if status != 200 {
        return (status, body);
    }
    poll_thinking_until_done(server)
}

#[test]
fn serves_the_page_at_root() {
    let dir = std::env::temp_dir().join("tk-play-serve-root");
    let _ = std::fs::create_dir_all(&dir);
    let server = TestServer::start(&dir);
    let (status, body) = server.get("/");
    assert_eq!(status, 200);
    assert!(body.contains("<html"), "body: {body}");
    assert!(body.contains("tk-play"), "body: {body}");
}

#[test]
fn unknown_route_is_a_404() {
    let dir = std::env::temp_dir().join("tk-play-serve-404");
    let _ = std::fs::create_dir_all(&dir);
    let server = TestServer::start(&dir);
    let (status, _) = server.get("/nope");
    assert_eq!(status, 404);
}

/// The board test: a freshly started game must report exactly the known
/// values of the initial position, not just "some" state.
#[test]
fn state_of_a_freshly_started_game_matches_the_initial_position() {
    let dir = std::env::temp_dir().join("tk-play-serve-board");
    let _ = std::fs::create_dir_all(&dir);
    let server = TestServer::start(&dir);

    let body = new_classic_game(&server, "white");
    assert_eq!(field(&body, "hasGame"), "true", "body: {body}");
    assert_eq!(field(&body, "pitsPerSide"), "9", "body: {body}");
    assert_eq!(
        field(&body, "whitePits"),
        "[9,9,9,9,9,9,9,9,9]",
        "body: {body}"
    );
    assert_eq!(
        field(&body, "blackPits"),
        "[9,9,9,9,9,9,9,9,9]",
        "body: {body}"
    );
    assert_eq!(field(&body, "whiteKazan"), "0", "body: {body}");
    assert_eq!(field(&body, "blackKazan"), "0", "body: {body}");
    assert_eq!(field(&body, "side"), "white", "body: {body}");
    assert_eq!(field(&body, "ply"), "0", "body: {body}");
    assert_eq!(field(&body, "humanColor"), "white", "body: {body}");
    assert_eq!(field(&body, "terminal"), "false", "body: {body}");
    assert_eq!(field(&body, "tuzdiks"), "[]", "body: {body}");
    assert_eq!(field(&body, "history"), "[]", "body: {body}");
    // Every one of the 9 starting pits has a legal move.
    assert_eq!(body.matches("\"source\":").count(), 9, "body: {body}");
}

#[test]
fn an_illegal_move_is_rejected_without_breaking_the_game() {
    let dir = std::env::temp_dir().join("tk-play-serve-illegal");
    let _ = std::fs::create_dir_all(&dir);
    let server = TestServer::start(&dir);
    new_classic_game(&server, "white");

    // No move creates a tuzdik from the initial position, so declining one
    // is illegal for every source pit.
    let (status, body) = server.post("/api/move", "source=1&decline=true");
    assert_eq!(status, 400, "body: {body}");
    assert_eq!(field(&body, "ok"), "false", "body: {body}");

    // The game itself must be untouched: still move 0, still White to move.
    let (status, body) = server.get("/api/state");
    assert_eq!(status, 200);
    assert_eq!(field(&body, "ply"), "0", "body: {body}");
    assert_eq!(field(&body, "side"), "white", "body: {body}");
    assert_eq!(field(&body, "terminal"), "false", "body: {body}");
}

/// Optimistic concurrency control on `/api/move`: a move sent with the ply
/// it was chosen for is played only if the game is still at that ply.
///
/// This is what stops one move being played twice when the request itself is
/// duplicated -- by a browser retrying a `POST` under the page, which is the
/// one way a duplicate can get through now that the page animates and
/// requests at the same time. The retry has to be *rejected*, not replayed,
/// and rejected in a way the page can tell apart from an illegal move: a
/// `409`, not a `400`, so it can resync in silence instead of showing the human player
/// an error he did not make.
#[test]
fn a_move_for_a_position_that_has_moved_on_is_rejected_as_a_conflict() {
    let dir = std::env::temp_dir().join("tk-play-serve-stale-ply");
    let _ = std::fs::create_dir_all(&dir);
    let server = TestServer::start(&dir);
    new_classic_game(&server, "white");

    // Sent for the position it is actually at: played, then the engine
    // answers it (`/api/move` alone only ever advances the game by the human player's
    // own move now, `docs/history/fase-7.md`'s task for this file).
    let (status, body) = server.post("/api/move", "source=1&decline=false&from_ply=0");
    assert_eq!(status, 200, "body: {body}");
    assert_eq!(field(&body, "ply"), "1", "body: {body}");
    let (status, body) = server.post("/api/engine-move", "from_ply=1");
    assert_eq!(status, 200, "body: {body}");
    let (status, body) = poll_thinking_until_done(&server);
    assert_eq!(status, 200, "body: {body}");
    assert_eq!(field(&body, "ply"), "2", "body: {body}");

    // The very same request again -- exactly what a retry looks like from
    // here. The game has moved on, so it must not be played a second time.
    let (status, body) = server.post("/api/move", "source=1&decline=false&from_ply=0");
    assert_eq!(status, 409, "body: {body}");
    assert_eq!(field(&body, "ok"), "false", "body: {body}");

    // And the game is exactly where the first move left it.
    let (status, body) = server.get("/api/state");
    assert_eq!(status, 200);
    assert_eq!(field(&body, "ply"), "2", "body: {body}");
    assert_eq!(field(&body, "side"), "white", "body: {body}");

    // A move sent without `from_ply` at all still works, unchanged.
    let (status, body) = server.post("/api/move", "source=2&decline=false");
    assert_eq!(status, 200, "body: {body}");
    assert_eq!(field(&body, "ply"), "3", "body: {body}");
    let (status, body) = server.post("/api/engine-move", "from_ply=3");
    assert_eq!(status, 200, "body: {body}");
    let (status, body) = poll_thinking_until_done(&server);
    assert_eq!(status, 200, "body: {body}");
    assert_eq!(field(&body, "ply"), "4", "body: {body}");
}

/// The same optimistic-concurrency guard as `/api/move`'s own, but for its
/// second half: a duplicated `/api/engine-move` request (the same retry a
/// browser's own `POST` could produce under the page) must not make the
/// engine answer twice.
#[test]
fn an_engine_move_request_for_a_position_that_has_moved_on_is_rejected_as_a_conflict() {
    let dir = std::env::temp_dir().join("tk-play-serve-engine-move-stale-ply");
    let _ = std::fs::create_dir_all(&dir);
    let server = TestServer::start(&dir);
    new_classic_game(&server, "white");

    let (status, body) = server.post("/api/move", "source=1&decline=false&from_ply=0");
    assert_eq!(status, 200, "body: {body}");
    assert_eq!(field(&body, "ply"), "1", "body: {body}");

    let (status, body) = server.post("/api/engine-move", "from_ply=1");
    assert_eq!(status, 200, "body: {body}");
    let (status, body) = poll_thinking_until_done(&server);
    assert_eq!(status, 200, "body: {body}");
    assert_eq!(field(&body, "ply"), "2", "body: {body}");

    // The very same request again: the position has moved on since, so it
    // must be rejected as a conflict rather than making the engine answer a
    // second time.
    let (status, body) = server.post("/api/engine-move", "from_ply=1");
    assert_eq!(status, 409, "body: {body}");
    assert_eq!(field(&body, "ok"), "false", "body: {body}");

    let (status, body) = server.get("/api/state");
    assert_eq!(status, 200);
    assert_eq!(field(&body, "ply"), "2", "body: {body}");
}

/// Asking the engine to reply when it is not actually its turn -- nothing
/// has been played through `/api/move` yet for it to answer -- is rejected
/// outright, not silently accepted (which would otherwise let the engine
/// play twice in a row for the same side).
#[test]
fn engine_move_out_of_turn_is_rejected() {
    let dir = std::env::temp_dir().join("tk-play-serve-engine-move-out-of-turn");
    let _ = std::fs::create_dir_all(&dir);
    let server = TestServer::start(&dir);
    new_classic_game(&server, "white");

    let (status, body) = server.post("/api/engine-move", "");
    assert_eq!(status, 400, "body: {body}");
    assert_eq!(field(&body, "ok"), "false", "body: {body}");

    let (_, state) = server.get("/api/state");
    assert_eq!(field(&state, "ply"), "0", "state: {state}");
}

/// Writes a two-move opening book for the initial Kazakh position into
/// `dir`, where `tk-play`'s own discovery will find it, and returns the two
/// moves it recorded in notation.
fn write_test_book(dir: &std::path::Path, name: &str) -> (String, String) {
    let rs = tk_core::Ruleset::kazakh();
    let pos = tk_core::Position::initial(&rs);
    let legal = pos.legal_move_list(&rs);
    let (best, second) = (legal[0], legal[1]);
    let books = dir.join("data").join("books");
    std::fs::create_dir_all(&books).expect("create data/books");
    tk_book::write_book(
        books.join(format!("{name}.tkb")),
        tk_book::RulesetTag::Kazakh,
        1,
        &[
            tk_book::Entry {
                key: pos.zobrist(),
                mv: best,
                weight: 2500,
            },
            tk_book::Entry {
                key: pos.zobrist(),
                mv: second,
                weight: 1000,
            },
        ],
    )
    .expect("write the test book");
    (
        pos.move_to_notation(&rs, best),
        pos.move_to_notation(&rs, second),
    )
}

/// The opening-book explorer: it reports what the book records, and -- just
/// as importantly -- what it does not.
///
/// A book file holds a handful of moves per position, not all of them, so
/// the explorer lists every legal move and marks the ones the book has no
/// opinion about as exactly that: `null` weight and `null` value, not
/// a zero that would read as a measured judgement. The recorded ones carry
/// their weight and value, and the engine plays the highest.
#[test]
fn the_book_explorer_reports_recorded_moves_and_marks_the_rest_as_absent() {
    let dir = std::env::temp_dir().join("tk-play-serve-book-explorer");
    let _ = std::fs::remove_dir_all(&dir);
    let _ = std::fs::create_dir_all(&dir);
    let (best, second) = write_test_book(&dir, "test-book");
    let server = TestServer::start(&dir);

    let (status, body) = server.post("/api/book", "book=test-book");
    assert_eq!(status, 200, "body: {body}");
    assert_eq!(field(&body, "inBook"), "true", "body: {body}");
    assert_eq!(field(&body, "recorded"), "2", "body: {body}");
    assert_eq!(field(&body, "ruleset"), "kazakh", "body: {body}");
    assert_eq!(field(&body, "ply"), "0", "body: {body}");
    // All nine first moves are listed, not just the two recorded ones.
    assert_eq!(body.matches("\"notation\":").count(), 9, "body: {body}");
    // Seven of them have nothing recorded, and say so with `null`.
    assert_eq!(body.matches("\"weight\":null").count(), 7, "body: {body}");
    // The best-weighted move comes first and carries its value.
    let first = body
        .split("\"moves\":[")
        .nth(1)
        .expect("a moves array")
        .to_string();
    assert_eq!(field(&first, "notation"), best, "body: {body}");
    assert_eq!(field(&first, "weight"), "2500", "body: {body}");
    // The weight is completed Q times 10 000; `value` is the same on [-1, 1].
    assert_eq!(field(&first, "value"), "0.2500", "body: {body}");

    // Walking down the line the book covers and then past it: one ply in,
    // this one-position book has nothing more to say, and says so rather
    // than pretending.
    let (status, body) = server.post("/api/book", &format!("book=test-book&line={second}"));
    assert_eq!(status, 200, "body: {body}");
    assert_eq!(field(&body, "inBook"), "false", "body: {body}");
    assert_eq!(field(&body, "recorded"), "0", "body: {body}");
    assert_eq!(field(&body, "ply"), "1", "body: {body}");

    // A book nobody has heard of is refused, rather than turned into a path.
    let (status, _) = server.post("/api/book", "book=../../etc/passwd");
    assert_eq!(status, 400);
}

/// A game started with a book is accepted.
#[test]
fn a_game_with_a_book_is_accepted() {
    let dir = std::env::temp_dir().join("tk-play-serve-book-seed");
    let _ = std::fs::remove_dir_all(&dir);
    let _ = std::fs::create_dir_all(&dir);
    write_test_book(&dir, "test-book");
    let server = TestServer::start(&dir);

    let (status, body) = server.post(
        "/api/new",
        "ruleset=kazakh&color=white&level=classic&tc=movetime&movetime_ms=200&book=test-book",
    );
    assert_eq!(status, 200, "body: {body}");
    assert_eq!(field(&body, "rivalBook"), "test-book", "body: {body}");
}

#[test]
fn starting_as_black_lets_the_engine_open_automatically() {
    let dir = std::env::temp_dir().join("tk-play-serve-black-opens");
    let _ = std::fs::create_dir_all(&dir);
    let server = TestServer::start(&dir);
    // The human player plays Black: White (the engine) must open on its own inside
    // `new_game`, before any `/api/move` is ever sent -- `new_game` itself
    // only *starts* that search now (Fase 7 Bloque 1), so this polls it to
    // completion before reading the board.
    let body = new_classic_game(&server, "black");
    assert_eq!(field(&body, "thinking"), "true", "body: {body}");
    // What a page needs to follow the engine's turn after a load (a reload
    // mid-search, a resumed game): the state itself says the running search
    // is the engine's own move.
    assert_eq!(field(&body, "thinkingKind"), "engineMove", "body: {body}");
    let (_, state) = server.get("/api/state");
    assert_eq!(
        field(&state, "thinkingKind"),
        "engineMove",
        "state: {state}"
    );
    let (status, body) = poll_thinking_until_done(&server);
    assert_eq!(status, 200, "body: {body}");
    assert_eq!(field(&body, "status"), "done", "body: {body}");
    assert_eq!(field(&body, "side"), "black", "body: {body}");
    assert_eq!(field(&body, "ply"), "1", "body: {body}");
    assert!(body.contains("\"lastEngineMove\":{"), "body: {body}");
}

#[test]
fn hint_returns_a_legal_move_without_playing_it() {
    let dir = std::env::temp_dir().join("tk-play-serve-hint");
    let _ = std::fs::create_dir_all(&dir);
    let server = TestServer::start(&dir);
    new_classic_game(&server, "white");

    let (status, body) = server.post("/api/hint", "");
    assert_eq!(status, 200, "body: {body}");
    assert_eq!(field(&body, "thinking"), "true", "body: {body}");
    let (status, body) = poll_thinking_until_done(&server);
    assert_eq!(status, 200, "body: {body}");
    assert_eq!(field(&body, "status"), "done", "body: {body}");
    assert_eq!(field(&body, "kind"), "hint", "body: {body}");
    let hint_notation = field(&body, "notation");
    assert!(!hint_notation.is_empty());

    // A hint must not have played anything.
    let (_, state) = server.get("/api/state");
    assert_eq!(field(&state, "ply"), "0", "state: {state}");
}

/// "Pensar más" (Fase 7 Bloque 3): the endpoint starts, polls, and finishes
/// like a hint (nothing played, `kind=hint`), and carries a `resumed` field.
/// `fake_engine` (`tests/support/fake_engine.rs`) ignores `continue_thinking`
/// and never sets `Info::resumed`, so this only exercises the wiring end to
/// end (the route exists, the bigger budget reaches the engine without
/// crashing) -- whether resuming actually happens against a real `az`
/// search is `bins/tk-engine/tests/engine.rs`'s own job
/// (`netfile_agent_resumes_a_previous_search_when_asked_to_continue`), not
/// this test double's.
#[test]
fn think_more_returns_a_legal_move_without_playing_it() {
    let dir = std::env::temp_dir().join("tk-play-serve-think-more");
    let _ = std::fs::create_dir_all(&dir);
    let server = TestServer::start(&dir);
    new_classic_game(&server, "white");

    let (status, body) = server.post("/api/think-more", "");
    assert_eq!(status, 200, "body: {body}");
    assert_eq!(field(&body, "thinking"), "true", "body: {body}");
    let (status, body) = poll_thinking_until_done(&server);
    assert_eq!(status, 200, "body: {body}");
    assert_eq!(field(&body, "status"), "done", "body: {body}");
    assert_eq!(field(&body, "kind"), "hint", "body: {body}");
    assert_eq!(field(&body, "resumed"), "false", "body: {body}");
    let notation = field(&body, "notation");
    assert!(!notation.is_empty());

    let (_, state) = server.get("/api/state");
    assert_eq!(field(&state, "ply"), "0", "state: {state}");
}

/// Plays a short game end to end through the HTTP API only, against
/// `fake_engine` (always the first legal move): the manual acceptance
/// check's automated counterpart.
#[test]
fn plays_a_short_game_entirely_through_the_api() {
    let dir = std::env::temp_dir().join("tk-play-serve-shortgame");
    let _ = std::fs::create_dir_all(&dir);
    let server = TestServer::start(&dir);
    let mut body = new_classic_game(&server, "white");

    for expected_ply in [2u32, 4, 6, 8] {
        assert_eq!(field(&body, "terminal"), "false", "body: {body}");
        // Always play the first legal move offered, exactly like
        // `fake_engine` itself does.
        let source_marker = "\"source\":";
        let idx = body.find(source_marker).expect("at least one legal move") + source_marker.len();
        let source: String = body[idx..]
            .chars()
            .take_while(|c| c.is_ascii_digit())
            .collect();

        let (status, next) =
            play_move_and_engine_reply(&server, &format!("source={source}&decline=false"));
        assert_eq!(status, 200, "next: {next}");
        assert_eq!(
            field(&next, "ply"),
            expected_ply.to_string(),
            "next: {next}"
        );
        body = next;
    }

    let (status, tkn) = server.get("/api/tkn");
    assert_eq!(status, 200);
    assert!(tkn.contains("Event"), "tkn: {tkn}");
}

/// Writes a `.safetensors` file at `path` whose header names a
/// `policy_head.weight` tensor, so `discovery::discover` (roadmap item 2.1:
/// AlphaZero networks and NNUE weights share the `.safetensors` extension,
/// told apart by their own header) classifies it as a Gumbel AlphaZero
/// network rather than silently omitting an empty file.
fn write_az_net_fixture(path: &std::path::Path) {
    let header =
        "{\"policy_head.weight\":{\"dtype\":\"F32\",\"shape\":[1],\"data_offsets\":[0,4]}}";
    let mut bytes = (header.len() as u64).to_le_bytes().to_vec();
    bytes.extend_from_slice(header.as_bytes());
    std::fs::write(path, bytes).unwrap();
}

#[test]
fn discovery_only_offers_files_that_were_actually_created() {
    let dir = std::env::temp_dir().join("tk-play-serve-discovery");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(dir.join("data/nets/kazakh")).unwrap();
    write_az_net_fixture(&dir.join("data/nets/kazakh/az-int-test.safetensors"));

    let server = TestServer::start(&dir);
    let (status, body) = server.get("/api/opponents");
    assert_eq!(status, 200);
    assert!(body.contains("az-int-test"), "body: {body}");
    // Nothing else was created: no NNUE files, no tablebase, no books.
    assert!(!body.contains(".safetensors"), "body: {body}");
    assert!(body.contains("\"hasTablebase\":false"), "body: {body}");
    assert_eq!(field(&body, "books"), "[]", "body: {body}");

    let _ = std::fs::remove_dir_all(&dir);
}

/// The external anchor mode's whole point: when the human player declares he plays
/// White in the real game, our own engine must play White automatically,
/// exactly like it would if the human player had asked for White directly -- no manual
/// inversion needed any more.
#[test]
fn external_session_with_human_white_makes_the_engine_open() {
    let dir = std::env::temp_dir().join("tk-play-serve-external-white");
    let _ = std::fs::create_dir_all(&dir);
    let server = TestServer::start(&dir);

    let body = new_external_game(&server, "white", "Rival", "Android");
    assert_eq!(field(&body, "hasGame"), "true", "body: {body}");
    assert_eq!(field(&body, "thinking"), "true", "body: {body}");
    // The engine (the human player's own declared colour) already moved -- `new_game`
    // only *starts* that search (Fase 7 Bloque 1), so poll it to completion
    // first.
    let (status, body) = poll_thinking_until_done(&server);
    assert_eq!(status, 200, "body: {body}");
    assert_eq!(field(&body, "ply"), "1", "body: {body}");
    assert!(body.contains("\"lastEngineMove\":{"), "body: {body}");
    // The manual-entry colour (`humanColor`, internally the rival's) is the
    // opposite of what the human player declared.
    assert_eq!(field(&body, "humanColor"), "black", "body: {body}");
    assert!(
        body.contains(
            "\"external\":{\"rival\":\"Rival\",\"platform\":\"Android\",\"humanColor\":\"white\"}"
        ),
        "body: {body}"
    );
}

/// The other half of the same requirement: when the human player declares he plays
/// Black, the session must wait for the rival's own (White) opening move to
/// be entered first, not call the engine.
#[test]
fn external_session_with_human_black_waits_for_the_rivals_move() {
    let dir = std::env::temp_dir().join("tk-play-serve-external-black");
    let _ = std::fs::create_dir_all(&dir);
    let server = TestServer::start(&dir);

    let body = new_external_game(&server, "black", "Rival", "Android");
    assert_eq!(field(&body, "ply"), "0", "body: {body}");
    assert_eq!(field(&body, "lastEngineMove"), "null", "body: {body}");
    assert_eq!(field(&body, "humanColor"), "white", "body: {body}");
    assert_eq!(field(&body, "side"), "white", "body: {body}");
    // Nine clickable pits waiting for the rival's move, same as any other
    // fresh game where White is to move.
    assert_eq!(body.matches("\"source\":").count(), 9, "body: {body}");
}

/// An illegal move entered for the external rival must be rejected without
/// harming the session, exactly like an illegal move from a human opponent
/// would be in the ordinary (non-external) mode.
#[test]
fn an_illegal_rival_move_is_rejected_without_breaking_the_external_session() {
    let dir = std::env::temp_dir().join("tk-play-serve-external-illegal");
    let _ = std::fs::create_dir_all(&dir);
    let server = TestServer::start(&dir);
    // The human player plays Black online, so White's opening move is the rival's,
    // entered manually.
    new_external_game(&server, "black", "Rival", "Android");

    // No move creates a tuzdik from the initial position, so declining one
    // is illegal for every source pit.
    let (status, body) = server.post("/api/move", "source=1&decline=true");
    assert_eq!(status, 400, "body: {body}");
    assert_eq!(field(&body, "ok"), "false", "body: {body}");

    let (status, body) = server.get("/api/state");
    assert_eq!(status, 200);
    assert_eq!(field(&body, "ply"), "0", "body: {body}");
    assert_eq!(field(&body, "side"), "white", "body: {body}");
    assert_eq!(field(&body, "terminal"), "false", "body: {body}");
}

/// Saving an external session must write both the Markdown report and the
/// `.tkn` under `data/games/tk-play/`, with the content the task
/// requires: date, rival, platform, the human player's colour, ruleset, time control,
/// our own engine's configuration, the full game and the declared result.
/// Also checks that saving ends the session (the whole point of "closing
/// out" a real, external game).
#[test]
fn saving_an_external_session_writes_the_expected_report() {
    let dir = std::env::temp_dir().join("tk-play-serve-external-save");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let server = TestServer::start(&dir);

    // The human player plays White online: the engine opens automatically (ply 1), then
    // the human player (as messenger) enters two of the rival's replies. `new_game`
    // only *starts* the engine's opening search (Fase 7 Bloque 1), so poll
    // it to completion before reading the position it left.
    let started = new_external_game(&server, "white", "Rival+Engine", "Android");
    assert_eq!(field(&started, "thinking"), "true", "started: {started}");
    let (status, mut body) = poll_thinking_until_done(&server);
    assert_eq!(status, 200, "body: {body}");
    for _ in 0..2 {
        let source_marker = "\"source\":";
        let idx = body.find(source_marker).expect("at least one legal move") + source_marker.len();
        let source: String = body[idx..]
            .chars()
            .take_while(|c| c.is_ascii_digit())
            .collect();
        let (status, next) =
            play_move_and_engine_reply(&server, &format!("source={source}&decline=false"));
        assert_eq!(status, 200, "next: {next}");
        body = next;
    }

    let (status, saved) = server.post("/api/external/save", "result=win");
    assert_eq!(status, 200, "saved: {saved}");
    assert_eq!(field(&saved, "ok"), "true", "saved: {saved}");
    let md_path = field(&saved, "savedMd");
    let tkn_path = field(&saved, "savedTkn");
    assert!(md_path.ends_with(".md"), "{md_path}");
    assert!(tkn_path.ends_with(".tkn"), "{tkn_path}");
    // The nested state confirms the session has ended.
    assert!(
        saved.contains("\"state\":{\"ok\":true,\"hasGame\":false}"),
        "saved: {saved}"
    );

    let md = std::fs::read_to_string(&md_path)
        .unwrap_or_else(|e| panic!("could not read {md_path} ({e}); saved response was: {saved}"));
    assert!(md.contains("Rival Engine"), "{md}");
    assert!(md.contains("Android"), "{md}");
    assert!(md.contains("Ruleset: kazakh"), "{md}");
    assert!(md.contains("200 ms per move"), "{md}");
    assert!(md.contains("You played White"), "{md}");
    assert!(md.contains("you won"), "{md}");
    assert!(md.contains("## Game"), "{md}");
    assert!(md.contains("1. W:"), "{md}");
    assert!(md.contains("## Notes"), "{md}");

    let tkn = std::fs::read_to_string(&tkn_path).unwrap();
    assert!(tkn.contains("Event"), "{tkn}");

    // The session really did end: a fresh /api/state has no game.
    let (_, state) = server.get("/api/state");
    assert_eq!(field(&state, "hasGame"), "false", "state: {state}");

    let _ = std::fs::remove_dir_all(&dir);
}

/// Trying to save an ordinary (non-external) game is rejected: the archive
/// under `data/games/tk-play/` only ever holds real external
/// sessions.
#[test]
fn saving_an_ordinary_game_as_an_external_session_is_rejected() {
    let dir = std::env::temp_dir().join("tk-play-serve-save-ordinary");
    let _ = std::fs::create_dir_all(&dir);
    let server = TestServer::start(&dir);
    new_classic_game(&server, "white");

    let (status, body) = server.post("/api/external/save", "result=unfinished");
    assert_eq!(status, 400, "body: {body}");
    assert!(body.contains("\"code\":\"not-external\""), "body: {body}");
}

/// The state a fresh game exposes must include the rival's own concrete
/// settings and the time control label, exactly what the embedded page's
/// opponent card needs to show without the human player having to open anything (the
/// redesigned UI's own requirement).
#[test]
fn state_exposes_the_rivals_settings_for_the_opponent_card() {
    let dir = std::env::temp_dir().join("tk-play-serve-rival-settings");
    let _ = std::fs::create_dir_all(&dir);
    let server = TestServer::start(&dir);
    new_classic_game(&server, "white");

    let (_, state) = server.get("/api/state");
    assert_eq!(field(&state, "rivalLevel"), "classic", "state: {state}");
    assert_eq!(field(&state, "rivalFile"), "null", "state: {state}");
    assert_eq!(field(&state, "rivalBook"), "null", "state: {state}");
    assert_eq!(
        field(&state, "rivalHasTablebase"),
        "false",
        "state: {state}"
    );
    assert_eq!(
        field(&state, "tcLabel"),
        "200 ms per move",
        "state: {state}"
    );
    assert_eq!(field(&state, "totalStones"), "162", "state: {state}");
}

/// `/api/move`'s response carries the board right after the human player's own move,
/// before the engine's reply (`afterHumanMove`), for the embedded page's own
/// move animation -- and, since the two are now separate requests
/// (`docs/history/fase-7.md`'s task for this file, closing the bug where the
/// landing pit stayed wrong on screen for however long the engine took to
/// think), the top-level state alongside it is *also* only that far: the
/// engine has not been asked to reply yet, and only `/api/engine-move`
/// advances the game the rest of the way.
#[test]
fn move_response_carries_the_board_right_after_the_human_move() {
    let dir = std::env::temp_dir().join("tk-play-serve-after-human-move");
    let _ = std::fs::create_dir_all(&dir);
    let server = TestServer::start(&dir);
    new_classic_game(&server, "white");

    let (status, body) = server.post("/api/move", "source=1&decline=false");
    assert_eq!(status, 200, "body: {body}");
    assert!(
        body.contains("\"afterHumanMove\":{\"whitePits\":"),
        "body: {body}"
    );
    assert_eq!(field(&body, "ply"), "1", "body: {body}");
    assert_eq!(field(&body, "side"), "black", "body: {body}");
    assert_eq!(field(&body, "lastEngineMove"), "null", "body: {body}");

    // Only `/api/engine-move` advances it the rest of the way -- and, since
    // Fase 7 Bloque 1, only *starts* that search: poll it to completion.
    let (status, started) = server.post("/api/engine-move", "from_ply=1");
    assert_eq!(status, 200, "started: {started}");
    assert_eq!(field(&started, "thinking"), "true", "started: {started}");
    let (status, next) = poll_thinking_until_done(&server);
    assert_eq!(status, 200, "next: {next}");
    assert_eq!(field(&next, "ply"), "2", "next: {next}");
    assert!(next.contains("\"lastEngineMove\":{"), "next: {next}");
}

/// Trying to save an ordinary game before it is over is rejected; the
/// button-level gate this backs must never be trusted client-side alone.
#[test]
fn saving_an_ordinary_game_is_rejected_before_it_is_over() {
    let dir = std::env::temp_dir().join("tk-play-serve-save-not-over");
    let _ = std::fs::create_dir_all(&dir);
    let server = TestServer::start(&dir);
    new_classic_game(&server, "white");

    let (status, body) = server.post("/api/save", "name=mi+partida");
    assert_eq!(status, 400, "body: {body}");
    assert!(body.contains("\"code\":\"not-over\""), "body: {body}");
}

/// Once a game is over (here, by resignation), it can be saved under
/// `data/games/tk-play/`, with the human player's own chosen name -- spaces and
/// case kept, per `sanitize_name` -- embedded in the file name, and the
/// session ends. Saving again under the very same name later must not
/// clobber the first file.
#[test]
fn saving_a_resigned_game_writes_a_named_file_and_never_clobbers_one() {
    let dir = std::env::temp_dir().join("tk-play-serve-save-ok");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();
    let server = TestServer::start(&dir);

    new_classic_game(&server, "white");
    let (status, resigned) = server.post("/api/resign", "");
    assert_eq!(status, 200, "resigned: {resigned}");
    assert_eq!(field(&resigned, "terminal"), "true", "resigned: {resigned}");

    let (status, saved) = server.post("/api/save", "name=Mi+Partida+Buena");
    assert_eq!(status, 200, "saved: {saved}");
    assert_eq!(field(&saved, "ok"), "true", "saved: {saved}");
    let path = field(&saved, "savedTkn");
    assert!(path.ends_with(".tkn"), "{path}");
    assert!(path.contains("Mi Partida Buena"), "{path}");
    let tkn = std::fs::read_to_string(&path)
        .unwrap_or_else(|e| panic!("could not read {path} ({e}); saved was: {saved}"));
    assert!(tkn.contains("Event"), "{tkn}");
    // Saving ends the session, exactly like an external session's own save.
    assert!(
        saved.contains("\"state\":{\"ok\":true,\"hasGame\":false}"),
        "saved: {saved}"
    );

    // The game saved during this run is offered by "Resume" right away, and
    // resuming it is accepted.
    let stem = std::path::Path::new(&path)
        .file_stem()
        .and_then(|s| s.to_str())
        .expect("file stem")
        .to_string();
    let (_, opponents) = server.get("/api/opponents");
    assert!(
        opponents.contains(&format!("\"stem\":\"{stem}\"")),
        "opponents: {opponents}"
    );
    let (status, resumed) = server.post(
        "/api/resume",
        &format!(
            "tkn={}&color=white&level=classic&tc=movetime&movetime_ms=100",
            stem.replace(' ', "+")
        ),
    );
    assert_eq!(status, 200, "resumed: {resumed}");
    server.post("/api/resign", "");

    // A second game, resigned and saved under the very same name, must not
    // overwrite the first file: both must exist, at two different paths.
    new_classic_game(&server, "white");
    server.post("/api/resign", "");
    let (status2, saved2) = server.post("/api/save", "name=Mi+Partida+Buena");
    assert_eq!(status2, 200, "saved2: {saved2}");
    let path2 = field(&saved2, "savedTkn");
    assert_ne!(
        path, path2,
        "the second save must not collide with the first"
    );
    assert!(std::fs::metadata(&path).is_ok(), "{path} must still exist");
    assert!(std::fs::metadata(&path2).is_ok(), "{path2} must exist too");

    let _ = std::fs::remove_dir_all(&dir);
}

/// An external session's own save also accepts a `name`, embedded in both
/// archived files.
#[test]
fn external_save_with_a_name_embeds_it_in_the_filename() {
    let dir = std::env::temp_dir().join("tk-play-serve-external-save-name");
    let _ = std::fs::create_dir_all(&dir);
    let server = TestServer::start(&dir);
    new_external_game(&server, "white", "Rival", "Android");

    let (status, saved) = server.post("/api/external/save", "result=win&name=Amistosa");
    assert_eq!(status, 200, "saved: {saved}");
    let md_path = field(&saved, "savedMd");
    let tkn_path = field(&saved, "savedTkn");
    assert!(md_path.contains("Amistosa"), "{md_path}");
    assert!(tkn_path.contains("Amistosa"), "{tkn_path}");
}

/// Declaring an external session `unfinished` before it is actually over is
/// rejected: only a definitive result (win/loss/draw), or the session
/// actually having ended already, may archive it (same "only once it is
/// over" rule as an ordinary game's own save).
#[test]
fn external_save_of_an_unfinished_session_before_it_is_over_is_rejected() {
    let dir = std::env::temp_dir().join("tk-play-serve-external-save-unfinished");
    let _ = std::fs::create_dir_all(&dir);
    let server = TestServer::start(&dir);
    new_external_game(&server, "white", "Rival", "Android");

    let (status, body) = server.post("/api/external/save", "result=unfinished");
    assert_eq!(status, 400, "body: {body}");
    assert!(body.contains("\"code\":\"not-over\""), "body: {body}");

    // The session must still be intact (not accidentally ended).
    let (_, state) = server.get("/api/state");
    assert_eq!(field(&state, "hasGame"), "true", "state: {state}");
}

// ---- "sin límite" and resuming a saved game (Fase 7 task) ----------------

/// `application/x-www-form-urlencoded`-encodes `s` well enough for this test
/// file's own hand-built request bodies: only spaces show up in the stems
/// these tests use, so only spaces need escaping.
fn form_encode(s: &str) -> String {
    s.replace(' ', "+")
}

/// The web form's third time-control choice: the engine still gets a
/// per-move budget, but the human player's own clock does not exist, so no amount of
/// real wall-clock time spent before he submits a move can adjudicate a loss
/// against him -- the bug (`docs/history/fase-7.md`'s task for this file) this
/// mode exists to make structurally impossible, not just less likely.
#[test]
fn unlimited_time_control_never_adjudicates_the_human_on_time() {
    let dir = std::env::temp_dir().join("tk-play-serve-unlimited");
    let _ = std::fs::create_dir_all(&dir);
    let server = TestServer::start(&dir);

    let (status, body) = server.post(
        "/api/new",
        "ruleset=kazakh&color=white&level=classic&tc=none&movetime_ms=50",
    );
    assert_eq!(status, 200, "body: {body}");
    assert!(field(&body, "tcLabel").contains("no limit"), "body: {body}");

    // The human player takes far longer than the engine's own 50 ms budget to answer;
    // under a real clock this would already be a timeout several times over.
    std::thread::sleep(std::time::Duration::from_millis(300));

    let (status, body) = play_move_and_engine_reply(&server, "source=1&decline=false");
    assert_eq!(status, 200, "body: {body}");
    assert_eq!(field(&body, "terminal"), "false", "body: {body}");
    assert_eq!(field(&body, "ply"), "2", "body: {body}");
}

/// The real, interrupted game these resume tests replay.
///
/// It lives in this crate's own `tests/fixtures/`, not under
/// `data/games/tk-play/` where it was recorded. The first version of
/// these tests reached across the repository for the recorded file directly,
/// and that file was never committed -- so the whole suite passed on the
/// machine that produced it and failed in CI, which is the one place where
/// "works here" is worth nothing. Test data belongs next to its tests.
fn interrupted_game_fixture() -> std::path::PathBuf {
    std::path::Path::new(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/partida-interrumpida.tkn")
}

/// Copies the fixture `.tkn` at `src` into `dir/data/games/tk-play/`
/// under the same file name, so [`crate::discovery`]'s scan finds it, and
/// returns its file stem (the identifier `/api/resume`'s own `tkn` field
/// takes).
fn install_resumable_game(dir: &std::path::Path, src: &std::path::Path) -> String {
    let manual = dir.join("data/games/tk-play");
    std::fs::create_dir_all(&manual).expect("create data/games/tk-play");
    let file_name = src.file_name().expect("fixture has a file name");
    std::fs::copy(src, manual.join(file_name)).expect("copy the fixture .tkn");
    src.file_stem()
        .and_then(|s| s.to_str())
        .expect("utf-8 stem")
        .to_string()
}

/// A saved game this same interface adjudicated by timeout is offered for
/// resuming, and resuming it discards that old adjudication rather than
/// carrying it over: the whole point of resuming a game the interface itself
/// wrongly ended is to keep playing it, not to reopen it already lost.
#[test]
fn a_timed_out_game_is_offered_and_resumes_playable() {
    let dir = std::env::temp_dir().join("tk-play-serve-resume-timeout");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();

    // Built through `tk_core` rather than hand-typed: the two-digit notation
    // encodes the sowing's own destination pit, not a free-form pair of
    // digits, so a real move list is the only reliable source of one.
    let rs = tk_core::Ruleset::kazakh();
    let mut seed_game = tk_core::Game::new(rs);
    seed_game.set_header("Event", "e");
    seed_game.set_header("White", "Player");
    seed_game.set_header("Black", "bot");
    let m1 = seed_game.position().legal_move_list(&rs)[0];
    seed_game.play(m1).unwrap();
    let m2 = seed_game.position().legal_move_list(&rs)[0];
    seed_game.play(m2).unwrap();
    // This same interface's own earlier bookkeeping for a session that
    // resuming exists to reopen: a timeout adjudication, not a real
    // termination by the rules.
    seed_game.set_adjudication(tk_core::Winner::Black, "timeout");
    let tkn = seed_game
        .to_tkn(&tk_core::TknWriteOptions::default())
        .unwrap();

    let manual = dir.join("data/games/tk-play");
    std::fs::create_dir_all(&manual).unwrap();
    std::fs::write(manual.join("adjudicated.tkn"), tkn).unwrap();

    // Discovery scans `data/games/tk-play/` once, at server startup:
    // the fixture must exist before the process is spawned.
    let server = TestServer::start(&dir);

    let (status, opponents) = server.get("/api/opponents");
    assert_eq!(status, 200, "opponents: {opponents}");
    assert!(
        opponents.contains("\"stem\":\"adjudicated\""),
        "opponents: {opponents}"
    );
    assert!(
        opponents.contains("\"ruleset\":\"kazakh\""),
        "opponents: {opponents}"
    );

    let (status, body) = server.post(
        "/api/resume",
        "tkn=adjudicated&color=white&level=classic&tc=movetime&movetime_ms=200",
    );
    assert_eq!(status, 200, "body: {body}");
    assert_eq!(field(&body, "hasGame"), "true", "body: {body}");
    // Two plies were already played in the file; the side to move (White)
    // is the human player's own declared colour here, so nothing needs to reply
    // automatically before it is his turn -- exactly like a fresh game only
    // calls the engine first when the human player plays Black.
    assert_eq!(field(&body, "ply"), "2", "body: {body}");
    assert_eq!(field(&body, "side"), "white", "body: {body}");
    assert_eq!(field(&body, "terminal"), "false", "body: {body}");
    // Not adjudicated any more: no `Termination "timeout"` from the old file
    // survives into the live session's own state.
    assert_eq!(field(&body, "termination"), "null", "body: {body}");
}

/// Resuming a game whose saved position is already terminal *by the rules
/// themselves* (as opposed to merely adjudicated by this interface) is
/// refused with a clear error, rather than creating a session nothing can
/// move in.
#[test]
fn resuming_a_game_already_terminal_by_the_rules_is_rejected() {
    let dir = std::env::temp_dir().join("tk-play-serve-resume-terminal");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();

    // `bestemshi` is the small rule set (5 pits/side, 30 stones): a fixed,
    // short sequence of legal moves that empties the board and ends the game
    // by the rules is far cheaper to hand-write here than for the full game.
    let rs = tk_core::Ruleset::bestemshi();
    let mut game = tk_core::Game::new(rs);
    game.set_header("Event", "e");
    game.set_header("White", "Player");
    game.set_header("Black", "bot");
    loop {
        if game.outcome().is_some() {
            break;
        }
        let mv = game.position().legal_move_list(&rs)[0];
        game.play(mv).unwrap();
    }
    let tkn = game
        .to_tkn(&tk_core::TknWriteOptions::default())
        .expect("a finished bestemshi game always has its mandatory headers");

    let manual = dir.join("data/games/tk-play");
    std::fs::create_dir_all(&manual).unwrap();
    std::fs::write(manual.join("finished.tkn"), tkn).unwrap();

    // Discovery scans `data/games/tk-play/` once, at server startup.
    let server = TestServer::start(&dir);

    let (status, body) = server.post(
        "/api/resume",
        "tkn=finished&color=white&level=classic&tc=movetime&movetime_ms=200",
    );
    assert_eq!(status, 400, "body: {body}");
    assert!(field(&body, "ok") == "false", "body: {body}");
    assert!(body.contains("\"code\":\"game-over\""), "body: {body}");

    // Nothing was left in progress by the rejected attempt.
    let (_, state) = server.get("/api/state");
    assert_eq!(field(&state, "hasGame"), "false", "state: {state}");
}

/// An unknown stem is rejected the same way an unknown book or file
/// stem is elsewhere in this API: by allow-list, not by trying to open
/// whatever path the string turns into.
#[test]
fn resuming_an_undiscovered_stem_is_rejected() {
    let dir = std::env::temp_dir().join("tk-play-serve-resume-unknown");
    let _ = std::fs::create_dir_all(&dir);
    let server = TestServer::start(&dir);

    let (status, body) = server.post(
        "/api/resume",
        "tkn=does-not-exist&color=white&level=classic&tc=movetime&movetime_ms=200",
    );
    assert_eq!(status, 400, "body: {body}");
    assert!(field(&body, "ok") == "false", "body: {body}");
}

/// The acceptance check this whole task was written for: the human player's own saved
/// game, adjudicated a loss on time at move 34 while he was actually ahead,
/// resumes at exactly the position it left off at -- 44 stones in White's
/// kazan (his own colour in that game) and 33 in Black's, the scoreline the
/// timeout wrongly took away from him.
#[test]
fn the_humans_own_saved_game_resumes_at_the_correct_score() {
    let dir = std::env::temp_dir().join("tk-play-serve-resume-real-game");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();

    let fixture = interrupted_game_fixture();
    assert!(
        fixture.exists(),
        "fixture not found at {}; is the repository layout as expected?",
        fixture.display()
    );
    let stem = install_resumable_game(&dir, &fixture);

    // Discovery scans `data/games/tk-play/` once, at server startup.
    let server = TestServer::start(&dir);

    let (status, opponents) = server.get("/api/opponents");
    assert_eq!(status, 200, "opponents: {opponents}");
    assert!(
        opponents.contains(&format!("\"stem\":{}", format_json_string(&stem))),
        "opponents: {opponents}"
    );

    let form = format!(
        "tkn={}&color=white&level=classic&tc=movetime&movetime_ms=200",
        form_encode(&stem)
    );
    let (status, body) = server.post("/api/resume", &form);
    assert_eq!(status, 200, "body: {body}");
    assert_eq!(field(&body, "hasGame"), "true", "body: {body}");
    assert_eq!(field(&body, "terminal"), "false", "body: {body}");
    assert_eq!(field(&body, "termination"), "null", "body: {body}");
    assert_eq!(field(&body, "whiteKazan"), "44", "body: {body}");
    assert_eq!(field(&body, "blackKazan"), "33", "body: {body}");

    let _ = std::fs::remove_dir_all(&dir);
}

/// The human player's own real archived session (see
/// [`the_humans_own_saved_game_resumes_at_the_correct_score`]) predates the
/// `.session.json` companion file ([`crate::session_meta`]), so
/// `/api/opponents` can only guess its external metadata from the `.tkn`'s
/// own ordinary `White`/`Black` headers: the rival's name ("hard bot",
/// `Black`, since `White` is the literal `"Player"`) is recoverable, the
/// platform is not and must read as `null` -- never invented, never silently
/// dropped -- exactly what this task was written to fix.
#[test]
fn the_humans_own_saved_game_without_a_companion_proposes_a_guessed_rival_only() {
    let dir = std::env::temp_dir().join("tk-play-serve-resume-real-game-hint");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();

    let fixture = interrupted_game_fixture();
    assert!(
        fixture.exists(),
        "fixture not found at {}",
        fixture.display()
    );
    let stem = install_resumable_game(&dir, &fixture);

    let server = TestServer::start(&dir);
    let (status, opponents) = server.get("/api/opponents");
    assert_eq!(status, 200, "opponents: {opponents}");
    assert!(
        opponents.contains(&format!("\"stem\":{}", format_json_string(&stem))),
        "opponents: {opponents}"
    );
    assert!(
        opponents.contains(
            "\"externalHint\":{\"recorded\":false,\"rival\":\"hard bot\",\"platform\":null,\"humanColor\":null}"
        ),
        "opponents: {opponents}"
    );

    let _ = std::fs::remove_dir_all(&dir);
}

/// The acceptance check this task was actually written for (`docs/plans/
/// fase-7.md`): resuming the human player's own real, header-less external session
/// *in external mode* must land on exactly the same position his old,
/// silently-normal-mode resume did not disturb --
/// [`the_humans_own_saved_game_resumes_at_the_correct_score`]'s own 44/33 at ply
/// 34 -- while also carrying the external metadata forward correctly.
///
/// `color=black` here, not the `white` the real game actually was played as
/// (`White "Player"` in the file): [`ResumeGameRequest::human_color`] is
/// asked for again independently of the file by design (its own doc
/// comment), and White is on move at ply 34 in this file, so declaring
/// White here would make it *our own engine's* turn to suggest the human player's next
/// online move -- correct behaviour (see
/// `external_session_with_human_white_makes_the_engine_open`), but it would
/// also play an extra ply, which is not what this test is checking.
/// Declaring `black` instead makes the position-preserving case
/// (`side_to_move == human_color`, no automatic move) the one under test,
/// isolating "does resuming propose/restore external mode correctly" from
/// "does external mode auto-suggest on the human's own turn", already
/// covered elsewhere.
#[test]
fn the_humans_own_saved_game_resumes_in_external_mode_at_the_same_position() {
    let dir = std::env::temp_dir().join("tk-play-serve-resume-real-game-external");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();

    let fixture = interrupted_game_fixture();
    assert!(
        fixture.exists(),
        "fixture not found at {}",
        fixture.display()
    );
    let stem = install_resumable_game(&dir, &fixture);

    let server = TestServer::start(&dir);
    let form = format!(
        "tkn={}&color=black&level=classic&tc=movetime&movetime_ms=200\
         &mode=external&rival=hard+bot&platform=app+Togyz+Qumalaq",
        form_encode(&stem)
    );
    let (status, body) = server.post("/api/resume", &form);
    assert_eq!(status, 200, "body: {body}");
    assert_eq!(field(&body, "hasGame"), "true", "body: {body}");
    assert_eq!(field(&body, "ply"), "34", "body: {body}");
    assert_eq!(field(&body, "whiteKazan"), "44", "body: {body}");
    assert_eq!(field(&body, "blackKazan"), "33", "body: {body}");
    // The human player declared Black as his own online colour, so the manual-entry
    // colour (the rival's) is White here, matching White's own turn at ply
    // 34 -- the reason nothing else moved (see this test's own doc comment).
    assert_eq!(field(&body, "humanColor"), "white", "body: {body}");
    assert!(
        body.contains(
            "\"external\":{\"rival\":\"hard bot\",\"platform\":\"app Togyz Qumalaq\",\"humanColor\":\"black\"}"
        ),
        "body: {body}"
    );

    let _ = std::fs::remove_dir_all(&dir);
}

/// The colour inversion resuming into `mode=external` performs must be the
/// same one starting a fresh external session performs
/// ([`new_external_game`]): the one piece of bookkeeping this whole task
/// exists to get right, tested on a small synthetic save rather than
/// the human player's own real one, with the side to move chosen so the assertion is
/// not also entangled with an automatic engine move.
#[test]
fn resuming_into_external_mode_inverts_the_colour_like_a_fresh_session() {
    let dir = std::env::temp_dir().join("tk-play-serve-resume-external-inversion");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();

    let rs = tk_core::Ruleset::kazakh();
    let mut seed_game = tk_core::Game::new(rs);
    seed_game.set_header("Event", "e");
    seed_game.set_header("White", "Player");
    seed_game.set_header("Black", "bot");
    let tkn = seed_game
        .to_tkn(&tk_core::TknWriteOptions::default())
        .unwrap();
    let manual = dir.join("data/games/tk-play");
    std::fs::create_dir_all(&manual).unwrap();
    std::fs::write(manual.join("fresh.tkn"), tkn).unwrap();

    let server = TestServer::start(&dir);
    // White is on move at the very start; declaring Black as the human player's own
    // online colour makes the rival's colour (`humanColor`) White, matching
    // the side actually to move, so it is the rival's own turn and nothing
    // moves automatically (mirrors `external_session_with_human_black_waits_
    // for_the_rivals_move`'s own fresh-game case).
    let (status, body) = server.post(
        "/api/resume",
        "tkn=fresh&color=black&level=classic&tc=movetime&movetime_ms=200\
         &mode=external&rival=Rival&platform=Android",
    );
    assert_eq!(status, 200, "body: {body}");
    assert_eq!(field(&body, "hasGame"), "true", "body: {body}");
    assert_eq!(field(&body, "ply"), "0", "body: {body}");
    assert_eq!(field(&body, "humanColor"), "white", "body: {body}");
    assert!(
        body.contains(
            "\"external\":{\"rival\":\"Rival\",\"platform\":\"Android\",\"humanColor\":\"black\"}"
        ),
        "body: {body}"
    );

    let _ = std::fs::remove_dir_all(&dir);
}

/// The full round trip this task adds: archiving an external session writes
/// a `.session.json` companion file next to its `.md`/`.tkn`
/// (`crate::session_meta`); once discovery has scanned it (a fresh server,
/// since discovery only scans at startup), resuming that same saved game
/// proposes its own recorded metadata through `/api/opponents`, and
/// resuming it in external mode with that metadata reproduces it exactly.
#[test]
fn archiving_an_external_session_writes_a_companion_file_and_resuming_recovers_it() {
    let dir = std::env::temp_dir().join("tk-play-serve-resume-companion-roundtrip");
    let _ = std::fs::remove_dir_all(&dir);
    std::fs::create_dir_all(&dir).unwrap();

    {
        let server = TestServer::start(&dir);
        // The human player plays Black online: it is the rival's move first, so the human player
        // (as messenger) enters one of the rival's replies before archiving.
        let mut body = new_external_game(&server, "black", "hard+bot", "app+Togyz+Qumalaq");
        let source_marker = "\"source\":";
        let idx = body.find(source_marker).expect("at least one legal move") + source_marker.len();
        let source: String = body[idx..]
            .chars()
            .take_while(|c| c.is_ascii_digit())
            .collect();
        let (status, next) = server.post("/api/move", &format!("source={source}&decline=false"));
        assert_eq!(status, 200, "next: {next}");
        body = next;
        let _ = body;

        // A declared, definitive result: the game itself is nowhere near
        // over after one exchange, and only [`ExternalResult::Unfinished`]
        // requires it to be (`Session::save_external`'s own doc comment).
        let (status, saved) = server.post("/api/external/save", "result=win");
        assert_eq!(status, 200, "saved: {saved}");
        let session_path = field(&saved, "savedSession");
        assert!(session_path.ends_with(".session.json"), "{session_path}");
        let session_json = std::fs::read_to_string(&session_path).unwrap_or_else(|e| {
            panic!("could not read {session_path} ({e}); saved response was: {saved}")
        });
        assert!(
            session_json.contains("\"rival\":\"hard bot\""),
            "{session_json}"
        );
        assert!(
            session_json.contains("\"platform\":\"app Togyz Qumalaq\""),
            "{session_json}"
        );
        assert!(
            session_json.contains("\"humanColor\":\"black\""),
            "{session_json}"
        );
    }

    // A fresh server: discovery only scans `data/games/tk-play/` at
    // startup, and the archived files above did not exist yet when the
    // first one started.
    let server = TestServer::start(&dir);
    let (status, opponents) = server.get("/api/opponents");
    assert_eq!(status, 200, "opponents: {opponents}");
    assert!(
        opponents.contains(
            "\"externalHint\":{\"recorded\":true,\"rival\":\"hard bot\",\"platform\":\"app Togyz Qumalaq\",\"humanColor\":\"black\"}"
        ),
        "opponents: {opponents}"
    );
    let stem_marker = "\"stem\":\"";
    let stem_start = opponents.find(stem_marker).expect("a resumable stem") + stem_marker.len();
    let stem: String = opponents[stem_start..]
        .chars()
        .take_while(|&c| c != '"')
        .collect();

    let form = format!(
        "tkn={}&color=black&level=classic&tc=movetime&movetime_ms=200\
         &mode=external&rival=hard+bot&platform=app+Togyz+Qumalaq",
        form_encode(&stem)
    );
    let (status, body) = server.post("/api/resume", &form);
    assert_eq!(status, 200, "body: {body}");
    assert_eq!(field(&body, "hasGame"), "true", "body: {body}");
    assert!(
        body.contains(
            "\"external\":{\"rival\":\"hard bot\",\"platform\":\"app Togyz Qumalaq\",\"humanColor\":\"black\"}"
        ),
        "body: {body}"
    );

    let _ = std::fs::remove_dir_all(&dir);
}

/// A crude JSON-string quoter matching [`field`]'s own crude reader, just
/// enough for this file's own hand-built assertions on a stem containing
/// spaces.
fn format_json_string(s: &str) -> String {
    format!("\"{s}\"")
}

/// Sends one `POST` carrying a caller-chosen `Origin` header and returns
/// `(status, body)` -- the same shape as [`TestServer::request`], but that
/// method's own fixed header set has no way to add one, and forging a
/// hostile page's own `Origin` is exactly what
/// [`a_post_from_a_foreign_origin_is_rejected`] needs.
fn post_with_origin(server: &TestServer, path: &str, form: &str, origin: &str) -> (u16, String) {
    let mut stream =
        TcpStream::connect(("127.0.0.1", server.port)).expect("connect to tk-play serve");
    let mut req = format!("POST {path} HTTP/1.1\r\nHost: localhost\r\n");
    req.push_str(&format!("Origin: {origin}\r\n"));
    req.push_str("Content-Type: application/x-www-form-urlencoded\r\n");
    req.push_str(&format!("Content-Length: {}\r\n", form.len()));
    req.push_str("Connection: close\r\n\r\n");
    req.push_str(form);
    stream.write_all(req.as_bytes()).expect("write request");
    stream.shutdown(std::net::Shutdown::Write).ok();

    let mut response = String::new();
    stream.read_to_string(&mut response).expect("read response");
    let status: u16 = response
        .lines()
        .next()
        .and_then(|line| line.split_whitespace().nth(1))
        .and_then(|code| code.parse().ok())
        .unwrap_or_else(|| panic!("no status line in response: {response:?}"));
    let body = response
        .split_once("\r\n\r\n")
        .map(|(_, b)| b.to_string())
        .unwrap_or_default();
    (status, body)
}

/// A browser page open on a different origin can still reach this server
/// (it only binds `127.0.0.1`, it does not authenticate anyone): a `POST`
/// that carries an `Origin` header outside `http://127.0.0.1`/
/// `http://localhost` must be refused with `403`, without ever reaching
/// [`crate::session::Session`] -- `/api/new` is as good a route as any to
/// check this on, since every `POST` route shares the same check
/// (`serve.rs::origin_is_allowed`).
#[test]
fn a_post_from_a_foreign_origin_is_rejected() {
    let dir = std::env::temp_dir().join("tk-play-serve-foreign-origin");
    let _ = std::fs::create_dir_all(&dir);
    let server = TestServer::start(&dir);

    let (status, _body) = post_with_origin(
        &server,
        "/api/new",
        "ruleset=kazakh&color=white&level=classic&tc=movetime&movetime_ms=200",
        "http://evil.example",
    );
    assert_eq!(status, 403);

    let _ = std::fs::remove_dir_all(&dir);
}

/// The other half of the same check: a `POST` whose `Origin` genuinely is
/// this server's own page (`http://127.0.0.1:<port>`, the exact form a
/// browser sends when the page itself was served from here) is accepted
/// like any other request, port and all.
#[test]
fn a_post_from_the_servers_own_origin_is_accepted() {
    let dir = std::env::temp_dir().join("tk-play-serve-own-origin");
    let _ = std::fs::create_dir_all(&dir);
    let server = TestServer::start(&dir);

    let origin = format!("http://127.0.0.1:{}", server.port);
    let (status, body) = post_with_origin(
        &server,
        "/api/new",
        "ruleset=kazakh&color=white&level=classic&tc=movetime&movetime_ms=200",
        &origin,
    );
    assert_eq!(status, 200, "body: {body}");
    assert_eq!(field(&body, "ok"), "true", "body: {body}");

    let _ = std::fs::remove_dir_all(&dir);
}

#[test]
fn undo_takes_back_the_human_move_and_the_engine_reply() {
    let dir = std::env::temp_dir().join("tk-play-serve-undo");
    let _ = std::fs::create_dir_all(&dir);
    let server = TestServer::start(&dir);
    new_classic_game(&server, "white");

    let (status, body) = server.post("/api/undo", "");
    assert_eq!(status, 400, "nothing to undo yet: {body}");

    let (status, body) = play_move_and_engine_reply(&server, "source=3");
    assert_eq!(status, 200, "body: {body}");
    assert_eq!(field(&body, "ply"), "2", "body: {body}");

    let (status, body) = server.post("/api/undo", "");
    assert_eq!(status, 200, "body: {body}");
    assert_eq!(field(&body, "ply"), "0", "body: {body}");
    assert_eq!(field(&body, "side"), "white", "body: {body}");
    assert_eq!(field(&body, "history"), "[]", "body: {body}");
    assert_eq!(
        field(&body, "whitePits"),
        "[9,9,9,9,9,9,9,9,9]",
        "body: {body}"
    );
    // The game goes on from there as if the move had never been played.
    let (status, body) = play_move_and_engine_reply(&server, "source=5");
    assert_eq!(status, 200, "body: {body}");
    assert_eq!(field(&body, "ply"), "2", "body: {body}");
}

#[test]
fn undo_as_black_keeps_the_engines_opening_move() {
    let dir = std::env::temp_dir().join("tk-play-serve-undo-black");
    let _ = std::fs::create_dir_all(&dir);
    let server = TestServer::start(&dir);
    // The engine opens on its own inside `new_game`.
    new_classic_game(&server, "black");
    let (_, body) = poll_thinking_until_done(&server);
    assert_eq!(field(&body, "ply"), "1", "body: {body}");

    let (status, body) = server.post("/api/undo", "");
    assert_eq!(status, 400, "only the engine has moved: {body}");

    let (status, body) = play_move_and_engine_reply(&server, "source=4");
    assert_eq!(status, 200, "body: {body}");
    assert_eq!(field(&body, "ply"), "3", "body: {body}");
    let (status, body) = server.post("/api/undo", "");
    assert_eq!(status, 200, "body: {body}");
    assert_eq!(field(&body, "ply"), "1", "body: {body}");
    assert_eq!(field(&body, "side"), "black", "body: {body}");
}

#[test]
fn undo_is_refused_in_an_external_session_and_after_resigning() {
    let dir = std::env::temp_dir().join("tk-play-serve-undo-refused");
    let _ = std::fs::create_dir_all(&dir);
    let server = TestServer::start(&dir);

    new_classic_game(&server, "white");
    let (status, _) = play_move_and_engine_reply(&server, "source=3");
    assert_eq!(status, 200);
    let (status, _) = server.post("/api/resign", "");
    assert_eq!(status, 200);
    let (status, body) = server.post("/api/undo", "");
    assert_eq!(status, 400, "a resignation stays: {body}");

    new_external_game(&server, "black", "Rival", "Plataforma");
    let (status, body) = server.post("/api/undo", "");
    assert_eq!(status, 400, "an external session never undoes: {body}");
}

#[test]
fn board_at_a_past_ply_replays_the_game_without_touching_it() {
    let dir = std::env::temp_dir().join("tk-play-serve-board-at");
    let _ = std::fs::create_dir_all(&dir);
    let server = TestServer::start(&dir);
    new_classic_game(&server, "white");
    let (status, now) = play_move_and_engine_reply(&server, "source=3");
    assert_eq!(status, 200, "body: {now}");

    let (status, body) = server.post("/api/board", "ply=0");
    assert_eq!(status, 200, "body: {body}");
    assert_eq!(
        field(&body, "whitePits"),
        "[9,9,9,9,9,9,9,9,9]",
        "body: {body}"
    );
    let (status, body) = server.post("/api/board", "ply=2");
    assert_eq!(status, 200, "body: {body}");
    assert_eq!(field(&body, "whitePits"), field(&now, "whitePits"));
    let (status, body) = server.post("/api/board", "ply=3");
    assert_eq!(status, 400, "past the last move: {body}");

    let (_, state) = server.get("/api/state");
    assert_eq!(field(&state, "ply"), "2", "state untouched: {state}");
}

// ---- Concurrency, timeouts and error codes -------------------------------

/// A browser opens speculative connections it never uses. One of them must
/// not block anybody else: while an idle socket is held open, a normal request
/// is answered promptly.
#[test]
fn an_idle_connection_does_not_block_other_requests() {
    let dir = std::env::temp_dir().join("tk-play-serve-idle-connection");
    let _ = std::fs::create_dir_all(&dir);
    let server = TestServer::start(&dir);

    let idle = TcpStream::connect(("127.0.0.1", server.port)).expect("idle connection");
    let started = std::time::Instant::now();
    let (status, body) = server.get("/api/state");
    assert_eq!(status, 200, "body: {body}");
    let (status, page) = server.get("/");
    assert_eq!(status, 200);
    assert!(page.contains("<html"), "page: {page}");
    let (status, js) = server.get("/js/main.js");
    assert_eq!(status, 200);
    assert!(js.contains("import"), "js: {js}");
    assert!(
        started.elapsed() < std::time::Duration::from_secs(2),
        "requests behind an idle connection took {:?}",
        started.elapsed()
    );
    drop(idle);
}

/// An idle connection is dropped by the server's read timeout instead of
/// lingering: the server closes it without sending anything.
#[test]
fn an_idle_connection_is_closed_by_the_read_timeout() {
    let dir = std::env::temp_dir().join("tk-play-serve-idle-timeout");
    let _ = std::fs::create_dir_all(&dir);
    let server = TestServer::start(&dir);

    let mut idle = TcpStream::connect(("127.0.0.1", server.port)).expect("idle connection");
    idle.set_read_timeout(Some(std::time::Duration::from_secs(15)))
        .unwrap();
    let started = std::time::Instant::now();
    let mut buf = [0u8; 16];
    let n = idle.read(&mut buf).expect("the server closes the socket");
    assert_eq!(n, 0, "no response is expected on an idle connection");
    assert!(
        started.elapsed() < std::time::Duration::from_secs(12),
        "closed after {:?}",
        started.elapsed()
    );
}

/// Two requests at once are both answered, also while a third connection
/// sends half a request and stalls.
#[test]
fn concurrent_requests_are_all_answered() {
    let dir = std::env::temp_dir().join("tk-play-serve-concurrent");
    let _ = std::fs::create_dir_all(&dir);
    let server = TestServer::start(&dir);

    let mut stalled = TcpStream::connect(("127.0.0.1", server.port)).expect("stalled connection");
    stalled.write_all(b"GET /api/sta").unwrap();

    let results: Vec<(u16, String)> = std::thread::scope(|scope| {
        let handles: Vec<_> = ["/api/state", "/api/opponents", "/js/model.js", "/app.css"]
            .into_iter()
            .map(|path| {
                let server = &server;
                scope.spawn(move || server.get(path))
            })
            .collect();
        handles.into_iter().map(|h| h.join().unwrap()).collect()
    });
    for (status, body) in &results {
        assert_eq!(*status, 200, "body: {body}");
    }
    drop(stalled);
}

/// Errors carry a machine-readable `code` next to the message: the page
/// decides on the code, never on the text.
#[test]
fn errors_carry_a_machine_readable_code() {
    let dir = std::env::temp_dir().join("tk-play-serve-error-codes");
    let _ = std::fs::create_dir_all(&dir);
    let server = TestServer::start(&dir);

    // No game yet.
    let (status, body) = server.post("/api/thinking/poll", "");
    assert_eq!(status, 400, "body: {body}");
    assert_eq!(field(&body, "code"), "no-game", "body: {body}");

    new_classic_game(&server, "white");

    // Nothing is searching: cancelling is the one error the page ignores.
    let (status, body) = server.post("/api/thinking/cancel", "");
    assert_eq!(status, 400, "body: {body}");
    assert_eq!(field(&body, "code"), "no-search", "body: {body}");

    // A stale request is a 409 with its own code.
    let (status, body) = server.post("/api/move", "source=1&from_ply=7");
    assert_eq!(status, 409, "body: {body}");
    assert_eq!(field(&body, "code"), "stale-position", "body: {body}");

    // A missing parameter is a plain bad request.
    let (status, body) = server.post("/api/move", "");
    assert_eq!(status, 400, "body: {body}");
    assert_eq!(field(&body, "code"), "bad-request", "body: {body}");
}
