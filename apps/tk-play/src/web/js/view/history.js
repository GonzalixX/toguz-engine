//! The move list, one group per full move, reading left to right under the
//! board and wrapping onto as many lines as the game needs.
//!
//! Rebuilt only when the list of moves actually changed: the page repaints
//! on every transition, and scrolling to the latest move each time would
//! yank the strip out from under the human player while he is reading it. An empty game
//! draws an empty strip -- a line saying there are no moves yet says nothing
//! the empty strip does not.
//!
//! Every move is clickable and shows the board right after it (the review
//! mode, `state.review`); the bar above the board says a past position is on
//! screen and steps through or leaves it.

import { $, el, replaceChildren, setDisplay, setText } from '../dom.js';
import * as model from '../model.js';
import { state } from '../model.js';
import { emit } from '../bus.js';

let lastKey = null;

function moveSpan(notation, ply) {
  const span = el('span', 'hply', notation);
  span.dataset.ply = String(ply);
  span.title = 'Show the position after this move';
  span.addEventListener('click', () => emit('reviewPly', ply));
  return span;
}

export function renderHistory() {
  const history = state.server.history;
  const key = history.join('');
  if (key !== lastKey) {
    lastKey = key;
    const list = $('history-list');
    const moves = [];
    for (let i = 0; i < history.length; i += 2) {
      const group = el('div', 'hmove');
      group.appendChild(el('span', 'hn', `${i / 2 + 1}.`));
      group.appendChild(moveSpan(history[i], i + 1));
      if (history[i + 1]) group.appendChild(moveSpan(history[i + 1], i + 2));
      moves.push(group);
    }
    replaceChildren(list, moves);
    list.scrollTop = list.scrollHeight;
  }

  const reviewed = state.review ? state.review.ply : null;
  document.querySelectorAll('#history-list .hply').forEach((span) => {
    span.classList.toggle('current', Number(span.dataset.ply) === reviewed);
  });
  setDisplay($('review-bar'), reviewed !== null, 'flex');
  if (reviewed !== null) {
    setText($('review-text'), reviewed === 0
      ? 'Viewing the starting position'
      : `Viewing the position after move ${reviewed} of ${history.length}`);
    $('btn-review-prev').disabled = reviewed <= 0;
    $('btn-review-next').disabled = reviewed >= history.length;
  }
  $('board-wrap').classList.toggle('reviewing', model.reviewing());
}

/// A new game starts with the same (empty) history as the one before, so the
/// memo has to be told when the list it is caching is no longer the same
/// list.
export function resetHistoryMemo() {
  lastKey = null;
}
