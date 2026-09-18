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
    throw new Error('el servidor no respondió con JSON válido');
  }
  if (!data.ok) {
    const error = new Error(data.error || 'error desconocido');
    // `409 Conflict` is the server saying the move was fine but the position
    // it was for is gone -- not something Gonza did wrong, so the caller
    // resyncs in silence instead of showing him an error. Anything else is a
    // real rejection.
    error.stale = res.status === 409;
    throw error;
  }
  return data;
}

export const api = {
  opponents: () => call('GET', '/api/opponents'),
  state: () => call('GET', '/api/state'),
  newGame: (form) => call('POST', '/api/new', form),
  resumeGame: (form) => call('POST', '/api/resume', form),
  /// `fromPly` is the ply the move was chosen for: the server plays it only
  /// if the game is still there (`api.rs::parse_from_ply`).
  move: (source, decline, fromPly) =>
    call('POST', '/api/move', {
      source: String(source),
      decline: decline ? 'true' : 'false',
      from_ply: String(fromPly),
    }),
  hint: () => call('POST', '/api/hint'),
  /// Read-only, and not about the game in progress: a book and a line of
  /// moves are all it takes, so the explorer works with nothing started.
  book: (name, line) => call('POST', '/api/book', { book: name, line: line.join(',') }),
  resign: () => call('POST', '/api/resign'),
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
