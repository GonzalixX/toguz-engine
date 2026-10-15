//! The only module that speaks HTTP.
//!
//! One `fetch` wrapper, one place where a request turns into an error, and
//! one place that decides what to do about it: show the message and ask the
//! server what the truth is now, because a failed request may or may not
//! have changed the game and guessing is exactly what this page must not do.

import * as model from './model.js';

async function call(method, path, form) {
  const opts = { method };
  if (form) {
    opts.headers = { 'Content-Type': 'application/x-www-form-urlencoded' };
    opts.body = new URLSearchParams(form).toString();
  }
  const res = await fetch(path, opts);
  let data;
  try {
    data = await res.json();
  } catch (e) {
    throw new Error('the server did not answer with valid JSON');
  }
  if (!data.ok) {
    const error = new Error(data.error || 'unknown error');
    // `409 Conflict` is the server saying the move was fine but the position
    // it was for is gone -- not something the human player did wrong, so the caller
    // resyncs in silence instead of showing him an error. Anything else is a
    // real rejection.
    error.stale = res.status === 409;
    // The machine-readable reason (`src/error.rs`): what the page decides
    // on. The message is only ever shown, never parsed.
    error.code = data.code || null;
    throw error;
  }
  return data;
}

/// How often `pollUntilDone` re-asks `POST /api/thinking/poll` while a
/// search is still `"busy"` (Fase 7 Bloque 1). Short enough that live
/// progress and a cancellation both feel immediate; the request itself is
/// cheap (no `go` runs inside it, `apps/tk-play/src/serve.rs`'s own doc
/// comment on the worker thread explains why).
const POLL_INTERVAL_MS = 80;

/// Polls `POST /api/thinking/poll` until it stops reporting `"busy"`,
/// calling `onProgress` (if given) with each `"busy"` answer's own
/// `progress` object along the way. Returns the final, non-`"busy"` answer
/// (`{status: 'idle'}` or `{status: 'done', kind, hint|state}`) --
/// `api.engineMove`/`api.hint` are what turn that into the shape their own
/// callers already expect.
async function pollUntilDone(onProgress) {
  for (;;) {
    const res = await call('POST', '/api/thinking/poll');
    if (res.status !== 'busy') return res;
    if (onProgress) onProgress(res.progress);
    await new Promise((resolve) => { window.setTimeout(resolve, POLL_INTERVAL_MS); });
  }
}

export const api = {
  opponents: () => call('GET', '/api/opponents'),
  state: () => call('GET', '/api/state'),
  newGame: (form) => call('POST', '/api/new', form),
  resumeGame: (form) => call('POST', '/api/resume', form),
  /// `fromPly` is the ply the move was chosen for: the server plays it only
  /// if the game is still there (`api.rs::parse_from_ply`). Answers with
  /// The human player's own move alone, confirmed -- the engine's reply, if any, is a
  /// separate request (`api.engineMove`), not bundled into this one.
  move: (source, decline, fromPly) =>
    call('POST', '/api/move', {
      source: String(source),
      decline: decline ? 'true' : 'false',
      from_ply: String(fromPly),
    }),
  /// Asks the engine to answer the move `api.move` just confirmed, as a
  /// request of its own: the board after the human player's own move is already true
  /// and on screen by the time this is called, so however long the engine
  /// takes to think here never holds that up. `fromPly` is the ply the reply
  /// is being asked for (the `ply` `api.move` just reported), the same
  /// optimistic-concurrency guard `api.move`'s own `fromPly` gives.
  ///
  /// Since Fase 7 Bloque 1, `POST /api/engine-move` itself only *starts* the
  /// search (`apps/tk-play/src/session.rs::start_thinking`'s own doc
  /// comment: the actual `go` runs on a worker thread, never inside a
  /// request); this polls it to completion and returns the same
  /// state-shaped object the single synchronous call used to, so every
  /// existing caller keeps working unchanged. `onProgress`, if given, is
  /// called with each live progress report along the way (see
  /// `pollUntilDone`).
  engineMove: async (fromPly, onProgress) => {
    await call('POST', '/api/engine-move', { from_ply: String(fromPly) });
    const res = await pollUntilDone(onProgress);
    // `res.status` is always `'done'` with `kind: 'engineMove'` here in the
    // ordinary case: nothing in this module ever cancels an engine-move
    // search (`model.js`'s own note on why only a hint offers that), so
    // `'idle'` would mean a *different* client cancelled it from under this
    // one -- not expected, but `res.state` would then be `undefined`, which
    // `model.applyServerState` already treats as "no game" rather than
    // crashing.
    return res.state;
  },
  /// Polls the engine-move search the server is already running (it started
  /// one by itself: a new game with the engine to move, a resumed game, a
  /// reloaded page) to completion. Resolves to the final state, or to
  /// `undefined` if the search ended without a move.
  awaitEngineMove: async (onProgress) => (await pollUntilDone(onProgress)).state,
  /// Since Fase 7 Bloque 1, starts the search and polls it to completion
  /// (`onProgress`, if given, sees live progress along the way), returning
  /// the same [`EngineMoveInfo`]-shaped object the single synchronous call
  /// used to return as its own `.hint` field -- unwrapped here so callers
  /// read it directly. Returns `null` when the hint was cancelled
  /// (`api.cancelThinking`) before it finished: there is nothing to show.
  hint: async (onProgress) => {
    await call('POST', '/api/hint');
    const res = await pollUntilDone(onProgress);
    return res.status === 'done' ? res.hint : null;
  },
  /// "Pensar más" (Fase 7 Bloque 3): same shape and same `null`-on-cancel
  /// contract as `api.hint`, over a bigger budget that asks the engine to
  /// resume its previous search instead of starting fresh
  /// (`Session::think_more_budget`/`ThinkingKind::ThinkMore`'s own doc
  /// comments). The returned object's own `resumed` field says whether that
  /// actually happened -- read it, do not assume it from having clicked the
  /// button.
  thinkMore: async (onProgress) => {
    await call('POST', '/api/think-more');
    const res = await pollUntilDone(onProgress);
    return res.status === 'done' ? res.hint : null;
  },
  /// Abandons whatever search is currently running
  /// (`session.rs::cancel_thinking`'s own doc comment on exactly what this
  /// can and cannot guarantee): the `pollUntilDone` loop already in flight
  /// for it resolves to `{status: 'idle'}` shortly after, which `api.hint`
  /// turns into `null`.
  cancelThinking: () => call('POST', '/api/thinking/cancel'),
  /// Read-only, and not about the game in progress: a book and a line of
  /// moves are all it takes, so the explorer works with nothing started.
  book: (name, line) => call('POST', '/api/book', { book: name, line: line.join(',') }),
  resign: () => call('POST', '/api/resign'),
  undo: () => call('POST', '/api/undo'),
  /// The board after the first `ply` moves, for looking back through the
  /// move list; read-only.
  board: async (ply) => (await call('POST', '/api/board', { ply: String(ply) })).board,
  saveGame: (name) => call('POST', '/api/save', { name }),
  saveExternal: (result, name) => call('POST', '/api/external/save', { result, name }),
};

/// Re-reads the authoritative state and shows it, whatever was on screen.
/// Takes a ticket of its own because it is the answer to "I no longer trust
/// what I am showing": it is meant to win.
export async function resync() {
  const token = model.nextRequest();
  try {
    model.applyServerState(await api.state(), token);
    return true;
  } catch (e) {
    // The server itself is unreachable; nothing more we can do here.
    model.setBusy(false);
    return false;
  }
}

/// What every caller does with a failed request: say what went wrong and
/// re-read the authoritative state, so the page can never be left showing
/// something the server does not agree with.
export async function handleApiError(err) {
  model.showError(err.message || String(err));
  await resync();
}
