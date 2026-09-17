//! The move list, one row per full move.
//!
//! Rebuilt only when the list of moves actually changed: the page repaints
//! on every transition, and scrolling to the bottom each time would yank the
//! list out from under Gonza while he is reading it.

import { $, el, replaceChildren } from '../dom.js';
import { state } from '../model.js';

let lastKey = null;

export function renderHistory() {
  const history = state.server.history;
  const key = history.join('');
  if (key === lastKey) return;
  lastKey = key;

  const list = $('history-list');
  if (history.length === 0) {
    replaceChildren(list, [el('div', 'empty', 'todavía sin jugadas')]);
    return;
  }
  const rows = [];
  for (let i = 0; i < history.length; i += 2) {
    rows.push(el('div', 'hn', `${i / 2 + 1}.`));
    rows.push(el('div', '', history[i]));
    rows.push(el('div', '', history[i + 1] || ''));
  }
  replaceChildren(list, rows);
  list.scrollTop = list.scrollHeight;
}

/// A new game starts with the same (empty) history as the one before, so the
/// memo has to be told when the list it is caching is no longer the same
/// list.
export function resetHistoryMemo() {
  lastKey = null;
}
