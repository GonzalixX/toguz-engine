# `apps/tk-play` audit for publication (2026-10-15)

Static read only: no cargo, no server, no engine was run (a clock-sensitive
measurement was going on). Anything marked **(confirm)** is inferred from the
code and needs one click in the browser to confirm (section 5).

Scope read: `apps/tk-play/src/*.rs`, `src/web/index.html`, `app.css`, all
`src/web/js/**`, `tests/*.rs`, `Cargo.toml`, `docs/cli.md` §tk-play,
`README.md` quick start, `docs/architecture.md` §apps/tk-play, `docs/roadmap.md`
(Spanish migration entry), ADR 0021 D1, `bins/tk-engine` default loading, and
what `git ls-files data/ experiments/results/` actually ships.

---

## 1. What the app does today

### 1.1 Binary and subcommands (`src/main.rs`)

`tk-play` is a library crate plus a thin `clap` main. It needs only
`tk-core`, `tk-clock`, `tk-protocol`, `tk-book`, `clap`. It never searches by
itself: the engine is always an external TKP process (`ProcessAgent`, ADR 0013).

| Subcommand | Purpose | Options |
|---|---|---|
| `play` | Text game against an engine on stdin/stdout, saves a `.tkn` at the end | `--engine` (required), `--engine-arg`*, `--opt Name=Value`*, `--timeout-ms`, `--ruleset` (kazakh), `--tc` (`movetime=2000`; `movetime=`/`clock=` only, no `,manager=` other than trivial), `--color white/black`, `--name` (default `Jugador`), `--out` (required) |
| `analyse` | Replays a `.tkn` and asks the engine for its preferred move at each ply; flags moves whose "swing" ≥ threshold | `--tkn` (required), engine options as above, `--tc` (`movetime=500`; `nodes=`/`depth=`/`clock=` flattened to movetime), `--game N`, `--all-games`, `--from`, `--to`, `--threshold` (1.0 stones), `--out` |
| `serve` | Browser board | `--engine` (required), `--port` (8080, `0` = free port), `--timeout-ms` |

`play`/`analyse` use `engine::spawn` (engine defaults kept: a bare `tk-engine`
run from the repo root plays the v1, network + book + tablebases).
`serve` uses `engine::spawn_explicit`, which **clears** `NetFile`/`BookFile`/
`TbPath` unless the page chose them, so the page decides the rival.

### 1.2 How `serve` works

- Hand-written HTTP/1.1 server on `std::net::TcpListener`, bound to
  `("127.0.0.1", port)` only (verified in `serve::run`). One connection at a
  time on the accept thread, `Connection: close` on every response.
- The front end is embedded in the binary with `include_str!` (`ASSETS` table
  in `serve.rs`): `web/index.html`, `web/app.css`, 23 ES modules under
  `web/js/` (MVC: `model.js`, `view.js` + `view/*.js`, `controller.js`,
  `api.js`, `animation.js`, `board.js`, `bus.js`, `dom.js`, `dialogs.js`).
  No CDN, no bundler, works offline, `Cache-Control: no-store`.
- Searches run on a worker thread (`Session::start_thinking`); the page polls
  `POST /api/thinking/poll` every 80 ms.
- JSON API: `GET /api/opponents`, `GET /api/state`, `GET /api/tkn`; `POST`
  `/api/new`, `/api/resume`, `/api/move`, `/api/engine-move`, `/api/hint`,
  `/api/think-more`, `/api/thinking/poll`, `/api/thinking/cancel`,
  `/api/undo`, `/api/board`, `/api/resign`, `/api/save`, `/api/external/save`,
  `/api/book`. A `POST` with an `Origin` other than `http://127.0.0.1[:p]` /
  `http://localhost[:p]` gets 403. A stale move (wrong `from_ply`) gets 409.

### 1.3 Screens and features of the browser page

1. **Setup screen** (`#setup`): three modes (radio):
   - *Partida normal*: ruleset (with a note on which rulesets have a network),
     your colour, rival level (`classic`, `nnue`, `net`, `net_tb`; the
     strongest available is preselected), file menu (champion marked
     "campeona", `DEFAULT_NET = 'fb311c-gen20'` hard-coded in `model.js`),
     optional opening book (checkbox, **off by default**) with a "Ver el
     libro" button, time control: *Sin límite* (default; engine still gets a
     per-move budget, 0.5/1/2/5/10 s, default 1 s; the human has no clock),
     *Tiempo por jugada*, *Reloj* (minutes + increment, default 20 + 3).
   - *Sesión externa*: relay a real game played elsewhere (rival + platform
     free text, with datalist suggestions "Motor de Shambayev", "Toguz
     Arena", "Humano en PlayOK"); our engine plays your colour, you click
     the rival's moves. Archived as `.md` + `.tkn` + `.session.json`.
   - *Reanudar partida guardada*: lists `.tkn` files that parse under
     `experiments/results/manual/`, continues them with a new rival.
2. **Book explorer** (`#book`): browse the chosen `.tkb`, every legal move
   with the book's weight and value, breadcrumb line navigation. Works with
   no game started.
3. **Game screen** (`#game`): two player cards (name, badges, live clock
   with a <30 s warning), the board (pits clickable only for legal moves,
   tuzdik marks, kazans that fill toward the win threshold with "faltan N"),
   sowing animation (click to skip), last-move marker with which pits gave
   stones, evaluation bar (stone margin squashed with `tanh` for
   classic/NNUE, outcome estimate for `az`), move history (click a move or
   use ←/→/Esc to review earlier positions), tuzdik accept/decline dialog,
   buttons *Pista* (hint, outlines the pit; for `net` levels a *Pensar más*
   button resumes the tree with 4× budget; *Cancelar* while thinking),
   *Deshacer* (not under a clock, not in external sessions, not after
   resign/timeout), *Rendirse* (confirm dialog), *Nueva partida*; a sidebar
   with "El motor está pensando…" + live nodes/depth, the last engine move,
   and a collapsible search-detail table (visits and Q per move).
   End of game: an end banner (winner · termination · score) and a dialog
   offering to save the game as `.tkn` into `experiments/results/games/`
   (click the banner to be asked again).

### 1.4 How a newcomer starts it today

```sh
cargo build --release -p tk-play -p tk-engine
./target/release/tk-play serve --engine ./target/release/tk-engine   # from the repo root
# open http://127.0.0.1:8080
```

What must exist (all looked up relative to the **current directory**, no
`--root` flag, `discovery.rs`):

| File | In git? | If missing |
|---|---|---|
| engine binary (`--engine`, required, no default) | built | not checked at startup; the error only appears when "Empezar partida" is clicked ("el motor no respondió…" or a spawn error) |
| `data/nets/kazakh/*.safetensors` (champion `fb311c-gen20`, 44 nets in git) | yes | only the `classic` level offered |
| `data/books/kazakh-fb311c-gen20.tkb` | yes | the book row is hidden |
| `data/tablebases/kazakh/` (non-empty) | no: `tk-tbgen --ruleset kazakh --from-layer 0 --to-layer 7`, 5.75 GiB disk, ~7.65 GiB peak RAM, 343 s on the paper's laptop | `net_tb` not offered; default level is `net` |
| `experiments/results/manual/*.tkn` | yes (2 of Gonza's own games) | "Reanudar" lists nothing |

Launched from anywhere other than the repo root, the page silently offers
only the classical engine (no warning anywhere).

---

## 2. Problems, ranked

### P0: bugs a public user hits in the first minutes

1. **Playing Black hangs the page (confirm).** `Session::new_game` starts the
   engine's opening search on the worker and returns `thinking: true`. The
   server only applies a finished search inside `POST /api/thinking/poll`.
   But the page only polls from `api.engineMove`/`api.hint`/`api.thinkMore`.
   `applyNewGame` and `boot` never look at `state.server.thinking` (no JS
   file reads that field). After "Empezar partida" as Black: the board shows
   White to move, no pit is clickable, Hint/Undo are disabled, and the engine's
   move is never applied. The same path breaks:
   - `resume_game` when the engine is to move;
   - an external session where the rival plays Black (our engine opens);
   - reloading the page (F5) while the engine is thinking.
   `tests/serve.rs::starting_as_black_lets_the_engine_open_automatically`
   passes only because the test polls by hand. Fix: in `applyNewGame` and
   `boot`, when `s.thinking && s.side !== s.humanColor`, run the same
   poll-and-animate path as `fetchAndAnimateEngineReply`. That needs one
   small refactor: an `awaitEngineMove()` that polls without first POSTing
   `/api/engine-move`.
2. **The UI, CLI messages, server errors and `.tkn` defaults are all in
   Spanish.** README admits "The page is in Spanish". This breaks ADR 0021 D1
   and is the first thing a non-Spanish visitor sees. Rough count of lines
   carrying Spanish user-facing strings (non-comment): `session.rs` 93,
   `index.html` 34, `controller.js` 18, `model.js` 16, `api.rs` 15,
   `play.rs` 14, `analyse.rs` 13, `serve.rs` 11, `http.rs` 11,
   `view/setup.js` 9, `view/book.js` 9, `view/external.js` 7,
   `view/cards.js` 6, `view/board.js` 6, `view/analysis.js` 6, `board.rs` 5,
   `session_meta.rs` 4, `main.rs` 3, `discovery.rs` 3, `view/labels.js` 3,
   `view/lastmove.js` 3, `view/history.js` 3, `view/banners.js` 2, plus 1
   each in `main.js`, `api.js`, `book_view.rs`. About 300 lines in 27
   files. Lines with accents: `session.rs` 46 (the roadmap's "44"),
   `analysis.js` 12, `model.js` 11, `controller.js` 11, `index.html` 9,
   `api.rs` 9, `http.rs` 8, `analyse.rs` 8, …
   Traps to handle in the translation:
   - `controller.js:498` decides whether to show an error by matching
     Spanish text: `if (!/en curso/.test(e.message || ''))`. Replace it with
     a machine-readable error code or status, not a translated regex.
   - `discovery::external_hint` guesses the rival by looking for the literal
     header `"Jugador"`. `Session::new_game` writes `"Jugador"`, and
     `play --name` defaults to it. Renaming it to `"Player"` stops old saved
     files from being guessed unless both names are accepted.
   - `<html lang="es">`, the `tuzdik de las blancas` tooltips,
     `partida.tkn` download name, `ExternalResult::label` in archived
     reports, and test assertions that match Spanish
     (`main.rs` test `"gestor de reloj trivial"`, `tests/serve.rs` 6 lines).
3. **Personal and project-internal content in the public UI.**
   - `index.html` clock label: "20 por defecto: los 5 minutos que traía antes
     provocaron una derrota real por tiempo".
   - Datalists naming Shambayev / Toguz Arena / PlayOK.
   - "Reanudar" lists Gonza's own archived games (`experiments/results/manual/
     2026-09-18_vs-togyzqumalaq-pro.tkn`, `playstrategy-gwb76iHJ.tkn`).
   - `docs/architecture.md` says "a full game between Gonza".
   The external-session mode is a research tool (brief §7.5 anchor). It is
   fine to keep, but should be described as "relay a game from another
   platform".
4. **Docs promise things that are not there.**
   - README and `docs/architecture.md` both list "`.tkn` download". The page
     has no download link. Only the raw `GET /api/tkn` exists, plus the
     end-of-game "save to disk" dialog.
   - README says tablebase generation takes "a few hours"; `docs/cli.md`
     measured 343 s.
   - `session.rs::cancel_thinking` says the `az` path ignores `stop`, while
     `docs/architecture.md` says `search_gumbel_watched` really cuts. One of
     them is stale. The architecture text is probably right, so the comment
     needs updating.

### P1: should fix before announcing

5. **The default rival is not the v1.** On a fresh clone the form
   preselects `net` with `fb311c-gen20` (good) but **the book is off**
   (`bookEnabled: false`). With tablebases generated the default is
   `net_tb` without the book. The v1 the README advertises is network +
   book + tablebases. Enable the book by default when the champion's book
   (`kazakh-<DEFAULT_NET>.tkb`) is found, and pick that book rather than
   `books[0]` (alphabetical; locally that is the harmful
   `kazakh-az-gen7-book-all9.tkb`, roadmap 1.12). Also add a one-line "v1
   (strongest)" label so the level menu reads plainly.
6. **Saved games are written into `experiments/`.** `save_game` writes
   `experiments/results/games/`, `save_external` writes
   `experiments/results/manual/`, and resume reads from there. This breaks
   the CLAUDE.md rule ("whatever a binary reads or writes lives under
   `data/`"). For a public user it dirties `git status` inside the
   project's records folder. Move them to `data/games/` (already exists in
   git), e.g. `data/games/tk-play/` and `data/games/sessions/`, and add them
   to `.gitignore`.
7. **No browser download of the game.** Add a "Download .tkn" link
   (`<a href="/api/tkn" download>`) in the controls and in the end dialog,
   so a user who runs the binary outside the repo can still keep the game.
8. **cwd-only discovery, no startup feedback.**
   - `serve` should print what it found: "network fb311c-gen20, book …,
     tablebases: missing (run tk-tbgen …)", and warn loudly when
     `data/nets` is not found ("run from the repository root").
   - Better: use `tk-engine`'s own rule (ADR 0013 addendum 2026-10-10: cwd
     first, then the root above the executable) and add a `--root` flag.
   - `--engine` could default to a `tk-engine` next to the `tk-play`
     executable.
   - Validate the engine at startup (spawn + handshake once) so a wrong
     path fails at launch, not at the first click.
9. **No socket read timeout on a single-threaded accept loop (confirm).**
   `http::read_request` blocks on a connection that never sends a request.
   Chromium opens speculative preconnect sockets, so one idle socket can
   stall every other request until the browser closes it. Fix:
   `stream.set_read_timeout(Some(2 s))` in `handle_connection` (one line).
10. **`play` is hard for a newcomer.**
    - The prompt asks for the two-digit notation (source + landing pit,
      which must match: `parse_move`), so the player has to work out where
      the sowing lands. Accept a bare pit number `1..9` (plus `x`/decline
      when ambiguous), and print the legal moves on a bad input.
    - The CLI clock never charges the human (`human_turn` does not call
      `ClockState::apply`), so `clock=` is engine-only.
    - `--tc movetime` adjudicates an engine overrun as a loss
      (`elapsed > per_move + grace`). `serve` deliberately does not, after
      the 2026-09-18 incident. Make them consistent.
11. **`analyse` with a bare `tk-engine` mixes scales.**
    - `play`/`analyse` keep the engine's defaults, so analysis runs the v1
      with the **book**. Book moves come back without a real search value.
    - The `az` score is an outcome estimate rescaled to stones, while the
      terminal `final_value` is a real stone margin. So the "swing ≥ 1.0
      stones" threshold means different things depending on level and
      position.
    Clear `BookFile` in analyse (`spawn_explicit`-like) and document what
    the threshold means for `az`. There are no unit tests for the swing
    arithmetic (`analyse.rs` has 0 `#[test]`; `tests/analyse.rs` has 2).
12. **Small game-flow bugs.**
    - End banner: `terminationLabel` has no `repetition` entry, so a
      threefold-repetition draw shows the raw token. Also the banner never
      says "You won"/"You lost", only "Ganan las blancas".
    - `Session::resign` does not check the game is over, nor cancel a
      running engine search. A resign sent while the engine thinks lets
      `poll_thinking` play the engine's move after the adjudication, which
      leaves a move after "resign" in the `.tkn`. The UI blocks this via
      `busy`, but the server should refuse it.
    - `new_game`/`resume_game` drop a `Busy` job without setting its
      `cancel` flag. The old search keeps running to its full budget,
      alongside a freshly spawned engine (both on auto threads).
    - Clock form: an empty or decimal minutes field yields `base_ms=0` or
      `"93000.00000000001"` (`String(Number(x)*60000)`). The first starts a
      game with no time; the second fails with "base_ms inválido". Use
      `Math.round` and enforce a minimum of 1 s.
    - "Nueva partida" only switches the screen client-side. The old engine
      (up to half the RAM of tree, since `TreeMB 0` is auto) stays alive
      until the next game starts, and F5 brings the old game back. Either
      tear it down or label the button "Back to setup".
13. **Accessibility.**
    - Pits are `<div>`s with click listeners: not focusable, no
      `role="button"`, no `aria-label` ("pit 5, 12 stones"). The board
      cannot be played from the keyboard.
    - No `aria-live` region for "engine played 54" or the end of game.
    - Dark theme only (`:root` colours, no `prefers-color-scheme: light`).
    - Contrast of `--muted` on `--panel` is borderline.
    - Mobile breakpoints exist (980 px / 620 px), but nobody has tested them.

### P2: nice to have

14. Engine handshake blocks the accept loop. `new_game` spawns `tk-engine`
    synchronously, and the bare engine first loads the champion net, book and
    tablebase defaults before `spawn_explicit` clears them, even for the
    `classic` level. During that time even `/api/state` waits. It is
    acceptable for a single-user tool, but "Starting engine…" feedback would
    help (the submit button only disables).
15. Hard-coded values that drift: `DEFAULT_NET = 'fb311c-gen20'` and
    `DEFAULT_NNUE = 'nnue-v3'` in `model.js` must be edited at every
    coronation. The server could expose the champion instead, e.g. from
    `tk-engine`'s own default lookup or a small `data/nets/kazakh/CHAMPION`
    file. `"Jugador"`, `"partida.tkn"`, the 0.5–10 s movetime list and the
    4× think-more multiplier are also fixed.
16. Security hardening (low risk; local only):
    - No `Host` header check, so after DNS rebinding a foreign page could
      *read* `GET /api/state` / `/api/tkn`. POSTs are still blocked by the
      Origin check. A 3-line Host check (127.0.0.1/localhost) closes it.
    - Add `X-Content-Type-Options: nosniff` and a strict CSP
      (`default-src 'self'`).
    - File access from the browser is safe: every path is built by allow-list
      of discovered stems (`build_options`, `book_path`, `resume_game`), and
      save names are sanitised (`sanitize_name`, `unique_path`, never
      overwrite). There is no way to read an arbitrary file.
    - Request limits exist (1 MiB body, 64 headers, 8 KiB per line).
17. Performance:
    - Responses are written with many small `write!` calls on an unbuffered
      `TcpStream`. Wrap it in a `BufWriter`.
    - The 80 ms poll opens a new TCP connection each time (fine on
      loopback).
    - `history_notations` replays the game on every snapshot (fine at
      ≤500 plies).
18. Missing tests:
    - No front-end tests at all. The Black-start hang (P0-1) is exactly a
      client-side flow the Rust tests cannot see. A tiny headless smoke
      test (Playwright, or a `node --test` of `model.js`/`controller.js`
      with a fake `fetch`) for "start as Black → engine move appears"
      would have caught it.
    - `serve.rs` routing has no unit tests (covered by `tests/serve.rs`,
      40 tests).
    - Nothing covers `origin_is_allowed` or the 403 path, beyond
      `http.rs` parsing the Origin header.
    - `book_view.rs`, `engine.rs` and `analyse.rs` have no unit tests.
19. Favicon, page `<title>` ("tk-play" → "Toguz Korgool, play the engine"),
    a short rules/notation help panel, and an "about" line (engine version,
    network, book, tablebases loaded).

---

## 3. End-user documentation

**Today:** README → Quick start has a "Play against it in the browser"
paragraph with the one `serve` command. It says "local only", "the page is
in Spanish", and points to `docs/cli.md` for `play`/`analyse`.
`docs/cli.md` §tk-play is thorough but written for the developer, not
for a visitor. There is a path from the README, but it assumes the reader
already has Rust, knows to run from the repo root, and knows the game.

**What a public user needs (a "Play" section near the top of the README, or
`docs/play.md` linked from it):**

1. **Prerequisites per OS**:
   - Rust via rustup (the toolchain is pinned).
   - Windows: MSVC build tools.
   - macOS: Xcode CLT.
   - Linux: `build-essential`.
   - Note: x86-64 builds require **AVX2** (`.cargo/config.toml`
     `target-cpu=x86-64-v3`). A pre-2013 CPU gets an illegal-instruction
     crash. Say so, and say how to override it (and the `RUSTFLAGS` gotcha:
     setting it drops the config flags).
   - Apple Silicon/ARM builds without the flag.
2. **Clone + build** only what is needed:
   `cargo build --release -p tk-engine -p tk-play` (not all six binaries).
   Clone size: 44 networks are in git, so say roughly how big the clone is.
   Git LFS? Check before publishing.
3. **Data**:
   - The champion network and its book come with the clone
     (`data/nets/kazakh/fb311c-gen20.safetensors`,
     `data/books/kazakh-fb311c-gen20.tkb`).
   - Tablebases are optional:
     `./target/release/tk-tbgen --ruleset kazakh --from-layer 0 --to-layer 7`,
     5.75 GiB disk, ~7.65 GiB RAM, ~6 min on an 8-core laptop. Fix the
     README's "a few hours".
   - Without tablebases you get a slightly weaker endgame.
4. **Run**:
   - Windows: `.\target\release\tk-play.exe serve --engine .\target\release\tk-engine.exe`.
   - Unix: the same with `./`.
   - Say it must be run from the repository root (until P1-8 fixes it).
   - Open `http://127.0.0.1:8080`; use `--port 0` if 8080 is taken.
5. **How to play**: a 5-line rules summary (sowing, even capture, tuzdik,
   82 to win), how the board is oriented (your row at the bottom, sown left
   to right), the two-digit notation, what the hint, think more and
   evaluation bar mean, and what "Unlimited" vs clock means.
6. **Screenshots**: at least the setup form, a game in progress with the
   eval bar and the hint, and the end-of-game banner. The light/dark SVG
   precedent is in `docs/img/`. Take them after the English pass.
7. **Troubleshooting**:
   - "only Classic offered" → wrong directory.
   - "engine did not respond" → engine path, or AVX2.
   - "net + tablebases missing" → run tk-tbgen.
   - Where saved games go.
8. Terminal alternative (`tk-play play`) and post-game review
   (`tk-play analyse`), with a real example output.

---

## 4. Improvement plan (priority order)

Sizes: S < 1 h, M = half a day, L ≈ 1-2 days of implementer work.

### P0 (must fix before the repo goes public)

| # | Item | Files | Size |
|---|---|---|---|
| P0-1 | Resume polling when the server says the engine is thinking (new game as Black, resume with engine to move, external with rival Black, page reload mid-think). Factor `awaitEngineMove()` out of `api.engineMove`; call it from `applyNewGame` callers and `boot`. Add a `tests/serve.rs` note + a JS smoke test if P1-9 lands | `web/js/api.js`, `controller.js`, `main.js`, `model.js` | S-M |
| P0-2 | English pass over every user-facing string (page, JS, server errors, CLI output, archived report labels, `lang="en"`). Replace the `/en curso/` regex with an error code (`{"ok":false,"code":"no-search",...}`). Accept both `"Jugador"` and `"Player"` in `external_hint`. Update the Spanish-matching test assertions | `web/index.html`, all `web/js/**`, `session.rs`, `api.rs`, `serve.rs`, `http.rs`, `play.rs`, `analyse.rs`, `board.rs`, `session_meta.rs`, `discovery.rs`, `book_view.rs`, `main.rs`, `tests/serve.rs`, `tests/analyse.rs` | L |
| P0-3 | Remove personal content: the clock-label anecdote, the Shambayev/PlayOK datalists (or make them generic), relabel external mode "Relay a game from another platform"; decide whether Gonza's two archived `.tkn` stay in the resume list (moving the folder, P1-2, fixes it) | `web/index.html`, `web/js/view/setup.js`, `docs/architecture.md` ("Gonza") | S |
| P0-4 | Doc drift: remove or implement "`.tkn` download" (implementing is P1-3), fix the README's "a few hours" → ~6 min, fix the stale `cancel_thinking` comment vs architecture | `README.md`, `docs/architecture.md`, `session.rs` | S |

### P1 (should, before announcing it)

| # | Item | Files | Size |
|---|---|---|---|
| P1-1 | Default to the true v1: book on by default when `kazakh-<champion>.tkb` exists, preselect that book (not `books[0]`), label the strongest option clearly | `web/js/model.js`, `view/setup.js` | S |
| P1-2 | Move saved games to `data/games/tk-play/` (ordinary) and `data/games/sessions/` (external + resume), gitignore them; keep resume reading the new place; move the two tracked archived games or leave them in `experiments/` as records (then they are no longer offered) | `session.rs`, `discovery.rs`, `.gitignore`, `docs/cli.md`, `docs/architecture.md`, `tests/serve.rs` | M |
| P1-3 | "Download .tkn" link in controls + end dialog (`/api/tkn`, filename `game.tkn` or `<ruleset>-<date>.tkn`) | `web/index.html`, `view/controls.js`, `controller.js`, `serve.rs` | S |
| P1-4 | Startup report of discovered files + warning when `data/` not found; `--root` flag and tk-engine's cwd-then-exe-root rule; `--engine` defaulting to sibling `tk-engine`; validate the engine once at startup | `main.rs`, `serve.rs`, `discovery.rs`, `session.rs` | M |
| P1-5 | `set_read_timeout` on accepted streams (and write timeout) | `serve.rs` or `http.rs` | S |
| P1-6 | `play`: accept a bare pit digit, list legal moves on bad input, charge the human's clock, align movetime overrun with `serve` (no forfeit) | `play.rs`, `board.rs`, tests in `play.rs` | M |
| P1-7 | `analyse`: clear `BookFile` (and doc the `az` threshold semantics, or convert both values to one scale); unit-test the swing arithmetic | `analyse.rs`, `engine.rs`, `docs/cli.md` | M |
| P1-8 | Game-flow fixes: `repetition` label + "You won/lost" banner; server-side `resign` refuses when the game is over and cancels a running engine search; set `cancel` when dropping a busy job in `new_game`/`resume_game`; clock form `Math.round` + min; tear down the engine on "New game" or rename it | `view/labels.js`, `view/banners.js`, `session.rs`, `model.js`, `controller.js` | M |
| P1-9 | Accessibility: pits as `<button>` with `aria-label`, keyboard play (1-9 keys), `aria-live` status line, light theme via `prefers-color-scheme` | `view/board.js`, `app.css`, `index.html`, `controller.js` | M |
| P1-10 | User doc: "Play against the engine" section (OS prereqs, AVX2 note, build two binaries, data, tablebases optional, run, rules/notation primer, troubleshooting) + 3 screenshots | `README.md` (short) + new `docs/play.md`, `docs/img/` | M |

### P2 (nice)

| # | Item | Files | Size |
|---|---|---|---|
| P2-1 | Champion name served by the server (not hard-coded in `model.js`) | `discovery.rs`, `api.rs`, `model.js` | S |
| P2-2 | Host-header check, `nosniff`, CSP | `serve.rs`, `http.rs` | S |
| P2-3 | `BufWriter` on responses | `http.rs` | S |
| P2-4 | "Starting engine…" state on submit; spawn the engine off the accept thread | `controller.js`, `session.rs` | M |
| P2-5 | Front-end smoke test (headless, fake engine already exists as `fake_engine`) in CI | new `apps/tk-play/tests/web/`, CI workflow | M-L |
| P2-6 | Favicon, title, rules/notation help panel, about line (engine/net/book/TB in use) | `index.html`, `app.css`, `serve.rs` | S-M |

Suggested order: P0-1 → P0-4 → P0-3 → P1-1/P1-3/P1-5 (all S) → P0-2 (the
big English pass, done once the strings stopped moving) → P1-2 → P1-4 →
P1-8 → P1-6/P1-7 → P1-9 → P1-10 with screenshots last.

---

## 5. Manual browser test cases (once the machine is free)

Run from the repo root:
`./target/release/tk-play serve --engine ./target/release/tk-engine`, open
`http://127.0.0.1:8080`. Keep DevTools → Network and Console open.

| # | Steps | Expected |
|---|---|---|
| T1 | Load the page | Setup form, level preselected = strongest available (`net` without TB, `net_tb` with), file = `fb311c-gen20 — campeona`, no console errors, `GET /api/opponents` and `/api/state` 200 |
| T2 | Normal game, White, Sin límite 1 s, Empezar; play pit 1 | Sowing animates, engine reply animates within ~1 s, sidebar shows "El motor está pensando…" with nodes during the search, then "Última del motor" |
| T3 | **Normal game, Black**, Empezar | **Suspected P0-1**: the engine's first move should appear by itself. Check whether the board stays on White to move with no clickable pits and no `/api/thinking/poll` requests in Network |
| T4 | During T2, press F5 while the engine is thinking (use 10 s movetime) | After reload, the engine move should arrive (suspected to hang like T3) |
| T5 | Pista, then Cancelar; Pista again, wait; Pensar más | Hint pit outlined, value shown; cancel returns to idle without an error banner; Pensar más shows "Continuación de la búsqueda anterior" when resumed |
| T6 | Play a few moves, Deshacer twice | Each undo returns to your last turn; disabled under a clock / after resign |
| T7 | Click moves in the history list, ←/→, Esc | Review bar shows the old position; pits not clickable while reviewing; Esc returns live |
| T8 | Reach a tuzdik-eligible move (or resume a fixture where it is) | Dialog Accept / Decline / Cancel; result matches the choice in history notation (`x` suffix) |
| T9 | Rendirse → confirm | End banner "Ganan las …· rendición", save dialog appears; Undo disabled; save with a name → notice with the path; file exists and parses (`tk-play analyse --tkn …`) |
| T10 | Play to a threefold repetition if reproducible, or check the label via a crafted resume | Banner should not show the raw `repetition` token (P1-8) |
| T11 | Reloj: base empty or 1.55, Empezar | Expect `base_ms=0` game or "base_ms inválido" (P1-8 validation bug) |
| T12 | Reloj 1 + 0 as White, wait | Your clock ticks, red under 30 s, loses on time with "tiempo agotado" |
| T13 | Enable book, "Ver el libro", click moves, crumbs, Volver | Explorer navigates; unrecorded legal moves shown with no weight |
| T14 | Normal game with book on as White | First engine replies are instant (book) |
| T15 | Nueva partida mid-game, then F5 | Note whether the old game reappears (P1-8) |
| T16 | Sesión externa, your colour White, rival "X", platform "Y" | Our engine opens automatically (same suspected hang as T3, since the rival is Black); archive with a result writes `.md` + `.tkn` + `.session.json` |
| T17 | Reanudar `partida-interrumpida`-like file | Position restored; if engine to move, it should move (suspected hang) |
| T18 | Start `serve` from another directory (e.g. `target/`) | Only "clásico" offered, no warning (P1-4) |
| T19 | Start with a wrong `--engine` path | Server starts fine; the error only appears on Empezar (P1-4) |
| T20 | DevTools device toolbar 375×812 and 768×1024 | Board fits without horizontal scroll, eval shown in the card on mobile, buttons reachable |
| T21 | Tab through the page | Pits are not reachable by keyboard (P1-9) |
| T22 | From another origin (e.g. a `file://` page doing `fetch('http://127.0.0.1:8080/api/resign',{method:'POST'})`) | 403 Forbidden |
| T23 | Open a second tab on the same server, start a game in one, move in the other | The stale tab resyncs silently (409 handled), no corrupted board |
| T24 | Leave a tab open for a few minutes, then act (Chrome preconnect) | Requests are not stalled (P1-5 check) |
