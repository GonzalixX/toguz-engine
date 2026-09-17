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
    throw new Error(data.error || 'error desconocido');
  }
  return data;
}

export const api = {
  opponents: () => call('GET', '/api/opponents'),
  state: () => call('GET', '/api/state'),
  newGame: (form) => call('POST', '/api/new', form),
  move: (source, decline) =>
    call('POST', '/api/move', {
      source: String(source),
      decline: decline ? 'true' : 'false',
    }),
  hint: () => call('POST', '/api/hint'),
  resign: () => call('POST', '/api/resign'),
  saveGame: (name) => call('POST', '/api/save', { name }),
  saveExternal: (result, name) => call('POST', '/api/external/save', { result, name }),
};

/// What every caller does with a failed request: say what went wrong and
/// re-read the authoritative state, so the page can never be left showing
/// something the server does not agree with. If the server itself is
/// unreachable there is nothing more to be done here.
export async function handleApiError(err) {
  model.showError(err.message || String(err));
  try {
    model.applyServerState(await api.state());
  } catch (e) {
    // The server itself is unreachable; nothing more we can do here.
  }
}
