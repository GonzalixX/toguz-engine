//! The opening-book explorer: what the book knows about one position, and
//! with what confidence.
//!
//! The point of this screen is one column: **probabilidad**. A weight on its
//! own says which move the search preferred; the probability says how often
//! you would actually see it, and that is the number that answers "why did
//! it play the same opening twice". It is not recomputed here -- it comes
//! from the server, which gets it from the same function the engine's
//! lottery draws over.
//!
//! Every legal move is listed, not only the recorded ones. A move the book
//! has no opinion about is shown greyed with a dash, never with a zero: zero
//! would read as "the search rated this nil", and what is true is "nobody
//! ever asked". That distinction is the whole reason the rest of the table
//! can be trusted.

import { $, el, setText, setDisplay, replaceChildren } from '../dom.js';
import { emit } from '../bus.js';
import { state } from '../model.js';
import { colorLabel } from './labels.js';

/// A percentage written with enough digits to still be true.
///
/// This is not fussiness: the whole question this screen answers is "why do
/// I always get the same opening", and the answer is 99.9995 %. Rounded to
/// one decimal that reads `100.0 %`, which says something subtly different
/// -- that the other moves are impossible rather than astronomically
/// unlikely -- and rounded the other way a 0.0004 % turns into `0.00 %`,
/// which says they are impossible too. Neither is what the book says.
function pct(p) {
  if (p === null || p === undefined) return '—';
  const v = p * 100;
  if (v === 0) return '0 %';
  if (v >= 99.9 && v < 100) return `${v.toFixed(4)} %`;
  if (v >= 1) return `${v.toFixed(1)} %`;
  if (v >= 0.01) return `${v.toFixed(2)} %`;
  return `${Number(v.toPrecision(2))} %`;
}

function bar(p) {
  const wrap = el('div', 'p-bar');
  const fill = el('div', 'p-fill');
  fill.style.width = `${Math.max(p > 0 ? 1 : 0, Math.round((p || 0) * 100))}%`;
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
    el('div', 'bm-head', 'peso (piedras)'),
    el('div', 'bm-head', 'probabilidad'),
    el('div', 'bm-head', 'variando aperturas'),
  ];
  for (const m of view.moves) {
    const notation = el('button', m.weight === null ? 'bm-move absent' : 'bm-move', m.notation);
    notation.title = m.weight === null
      ? 'Legal, pero el libro no la guarda: jugarla sale del libro'
      : 'Clic para seguir esta línea';
    notation.addEventListener('click', () => emit('bookPlay', m.notation));
    rows.push(notation);
    rows.push(el('div', 'bm-weight', m.weight === null ? '—' : `${m.weightStones.toFixed(2)}`));
    const p = el('div', 'bm-p');
    p.appendChild(el('span', 'bm-num', pct(m.probability)));
    if (m.probability !== null) p.appendChild(bar(m.probability));
    rows.push(p);
    const v = el('div', 'bm-p');
    v.appendChild(el('span', 'bm-num', pct(m.variedProbability)));
    if (m.variedProbability !== null) v.appendChild(bar(m.variedProbability));
    rows.push(v);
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
