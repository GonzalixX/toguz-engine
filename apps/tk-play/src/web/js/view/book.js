//! The opening-book explorer: what the book knows about one position.
//!
//! The point of this screen is one column: **valor**. A book weight is the
//! deep search's completed-Q value of the move for the side to move, on the
//! result scale (+1 a won game, -1 a lost one); the book always plays the
//! move with the highest one, so there is no lottery to explain. The value
//! is not recomputed here -- it comes from the server, from the book file.
//!
//! Every legal move is listed, not only the recorded ones. A move the book
//! has no opinion about is shown greyed with a dash, never with a zero: zero
//! would read as "the search rated this a draw", and what is true is "nobody
//! ever asked". That distinction is the whole reason the rest of the table
//! can be trusted.

import { $, el, setText, setDisplay, replaceChildren } from '../dom.js';
import { emit } from '../bus.js';
import { state } from '../model.js';
import { colorLabel } from './labels.js';

/// A bar for a value in [-1, 1] (a weight can reach just above 1 when the
/// search's tie-break puts its choice one unit over a proven win).
function bar(q) {
  const wrap = el('div', 'p-bar');
  const fill = el('div', 'p-fill');
  fill.style.width = `${Math.max(0, Math.min(100, Math.round(((q + 1) / 2) * 100)))}%`;
  wrap.appendChild(fill);
  return wrap;
}

/// A small, read-only board: no clicks, no evaluation, no orientation to
/// decide -- White is simply at the bottom, because a book is read from
/// White's point of view whoever is to move.
function renderBoard(view) {
  const board = $('book-board');
  const p = view.pitsPerSide;
  const grid = el('div', 'book-grid');
  grid.style.gridTemplateColumns = `repeat(${p}, 1fr) 1.2fr`;
  const tuzdikAt = (idx) => view.board.tuzdiks.find((t) => t.pit === idx);

  const cell = (value, idx) => {
    const c = el('div', 'book-pit', value);
    const t = tuzdikAt(idx);
    if (t) c.appendChild(el('span', 'tuzdik-mark', t.owner === 'white' ? 'T·b' : 'T·n'));
    return c;
  };
  const nodes = [];
  for (let i = p; i >= 1; i -= 1) nodes.push(el('div', 'book-label', i));
  nodes.push(el('div', 'book-label', ''));
  for (let i = p; i >= 1; i -= 1) nodes.push(cell(view.board.blackPits[i - 1], p + i - 1));
  nodes.push(el('div', 'book-kazan', view.board.blackKazan));
  for (let i = 1; i <= p; i += 1) nodes.push(cell(view.board.whitePits[i - 1], i - 1));
  nodes.push(el('div', 'book-kazan', view.board.whiteKazan));
  for (let i = 1; i <= p; i += 1) nodes.push(el('div', 'book-label', i));
  nodes.push(el('div', 'book-label', ''));
  replaceChildren(grid, nodes);
  replaceChildren(board, [grid]);
}

function renderLine(view) {
  const list = $('book-line');
  const nodes = [el('button', 'crumb', 'inicio')];
  nodes[0].addEventListener('click', () => emit('bookGoto', 0));
  view.line.forEach((notation, i) => {
    const b = el('button', 'crumb', notation);
    b.addEventListener('click', () => emit('bookGoto', i + 1));
    nodes.push(b);
  });
  replaceChildren(list, nodes);
}

function renderMoves(view) {
  const rows = [
    el('div', 'bm-head', 'jugada'),
    el('div', 'bm-head', 'valor'),
    el('div', 'bm-head', ''),
  ];
  for (const m of view.moves) {
    const notation = el('button', m.weight === null ? 'bm-move absent' : 'bm-move', m.notation);
    notation.title = m.weight === null
      ? 'Legal, pero el libro no la guarda: jugarla sale del libro'
      : 'Clic para seguir esta línea';
    notation.addEventListener('click', () => emit('bookPlay', m.notation));
    rows.push(notation);
    rows.push(el('div', 'bm-weight', m.weight === null ? '—' : m.value.toFixed(3)));
    const p = el('div', 'bm-p');
    if (m.value !== null) p.appendChild(bar(m.value));
    rows.push(p);
  }
  replaceChildren($('book-moves'), rows);
}

export function renderBook() {
  const b = state.book;
  setText($('book-title'), b.name || '');
  const view = b.view;

  if (b.error) {
    setText($('book-facts'), b.error);
    replaceChildren($('book-line'), []);
    replaceChildren($('book-board'), []);
    replaceChildren($('book-moves'), []);
    setText($('book-note'), '');
    return;
  }
  if (!view) {
    setText($('book-facts'), 'cargando…');
    return;
  }

  setText($('book-facts'),
    `${view.ruleset} · ${view.positions} posiciones · ${view.entries} jugadas guardadas`
    + ` · llega hasta la semijugada ${view.maxPly}`);

  renderLine(view);
  renderBoard(view);
  renderMoves(view);

  const total = view.moves.length;
  const missing = total - view.recorded;
  setText($('book-note'), view.inBook
    ? `Juegan ${colorLabel(view.side)}. El libro guarda ${view.recorded} de las ${total} jugadas`
      + ` legales de esta posición`
      + (missing > 0 ? '; las demás son legales pero salen del libro.' : '.')
    : 'El libro no llega hasta aquí: a partir de esta posición el motor busca por su cuenta.');
}
