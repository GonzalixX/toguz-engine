//! The move list, one group per full move, reading left to right under the
//! board and wrapping onto as many lines as the game needs.
//!
//! Rebuilt only when the list of moves actually changed: the page repaints
//! on every transition, and scrolling to the latest move each time would
//! yank the strip out from under the human player while he is reading it. An empty game
//! draws an empty strip -- a line saying there are no moves yet says nothing
//! the empty strip does not.

import { $, el, replaceChildren } from '../dom.js';
import { state } from '../model.js';

let lastKey = null;

export function renderHistory() {
  const history = state.server.history;
  const key = history.join('');
  if (key === lastKey) return;
  lastKey = key;

  const list = $('history-list');
  const moves = [];
  for (let i = 0; i < history.length; i += 2) {
    const group = el('div', 'hmove');
    group.appendChild(el('span', 'hn', `${i / 2 + 1}.`));
    group.appendChild(el('span', '', history[i]));
    if (history[i + 1]) group.appendChild(el('span', '', history[i + 1]));
    moves.push(group);
  }
  replaceChildren(list, moves);
  list.scrollTop = list.scrollHeight;
}

/// A new game starts with the same (empty) history as the one before, so the
/// memo has to be told when the list it is caching is no longer the same
/// list.
export function resetHistoryMemo() {
  lastKey = null;
}
