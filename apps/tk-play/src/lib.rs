//! `tk-play`: a minimal command-line interface to play a game against a TKP
//! engine and to analyse a `.tkn` game of the human player's own (Fase 6 Paso 6), plus a
//! graphical, browser-based version of `play` (`serve`, a later task).
//!
//! `play`/`analyse` are deliberately not a graphical or terminal-UI
//! application (no `ratatui`, no `crossterm`): a text board and a line-based
//! prompt are enough, and no new dependency is warranted for this. `serve`
//! is graphical, but still without a new dependency: a bare
//! `std::net::TcpListener` HTTP server (`http.rs`/`serve.rs`) and a
//! hand-written JSON layer (`json.rs`/`api.rs`) serve one embedded page
//! (`web/index.html`) to a browser. In every mode, all game and search logic
//! is delegated: `tk-core` for the rules and notation,
//! `tk_protocol::ProcessAgent` for talking to the engine over TKP (ADR
//! 0013). This binary never re-implements either.
//!
//! This crate is split into a library (this file and the modules it
//! declares) and a thin `src/main.rs` that only parses the command line
//! (`clap`) and dispatches into the library. Only the items `main.rs` calls
//! directly are `pub`; everything else stays `pub(crate)`, reachable from
//! any other module in this same crate but not from outside it.

pub mod analyse;
mod api;
mod board;
mod book_view;
mod discovery;
pub use discovery::HUMAN_NAME;
pub mod engine;
mod error;
mod gains;
mod http;
mod json;
pub mod play;
pub mod serve;
mod session;
mod session_meta;
mod tc;
