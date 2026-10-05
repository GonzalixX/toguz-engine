//! The board region: the grid of pits and kazans, and the two affordances
//! that only exist while a sowing is being animated.
//!
//! `renderBoard` goes from the model's authoritative snapshot to the DOM and
//! does nothing else: it decides no rules (which pits are clickable is read
//! off `state.legalMoves`, which the server computed) and it starts no
//! request -- a click on a pit is announced on the bus and the controller
//! takes it from there. `paintCounts` is the one entry point the animation
//! uses to write numbers into an already-built grid.

import { $, el, setDisplay, setClass } from '../dom.js';
import { emit } from '../bus.js';
import * as model from '../model.js';
import { state } from '../model.js';
import { colorAndPit1FromAbs, parseSourcePit } from '../board.js';

function makePitCell(row, pit1, count, clickableMoves) {
  const cell = el('div', 'pit');
  cell.appendChild(el('span', 'count', count));

  const tuz = model.tuzdikAt(row, pit1);
  if (tuz) {
    // Spelled out, with the owner's colour as a disc: "T·n" had to be
    // decoded before it said anything.
    const mark = el('span', 'tuzdik-mark');
    mark.appendChild(el('span', `tuzdik-disc ${tuz.owner}`));
    mark.appendChild(document.createTextNode('tuzdik'));
    mark.title = `tuzdik de las ${tuz.owner === 'white' ? 'blancas' : 'negras'}:`
      + ' cada piedra que caiga aquí va a su kazán';
    cell.appendChild(mark);
    cell.classList.add('has-tuzdik');
  }

  if (clickableMoves.length > 0) {
    cell.classList.add('clickable');
    cell.addEventListener('click', () => emit('pit', clickableMoves));
  }
  cell.dataset.row = row;
  cell.dataset.pit = String(pit1);
  return cell;
}

function makeKazanCell(color) {
  const cell = el('div', 'kazan');
  cell.dataset.side = color;
  cell.appendChild(el('span', 'label', 'kazán'));
  const stones = model.kazanOf(color);
  // The kazan fills from the bottom towards the stones that win the game,
  // so how far each side still has to go is read at a glance.
  const fill = el('div', 'kazan-fill');
  fill.style.height = `${Math.min(100, (stones / model.winThreshold()) * 100)}%`;
  cell.appendChild(fill);
  cell.appendChild(el('span', 'count', stones));
  const left = model.winThreshold() - stones;
  cell.appendChild(el('span', 'label kazan-goal', left > 0 ? `faltan ${left}` : 'ganada'));
  cell.title = `${stones} de las ${model.winThreshold()} piedras que ganan la partida`;
  if (left <= 0) cell.classList.add('won');
  return cell;
}

export function renderBoard() {
  const s = state.server;
  const { top, bottom } = model.orientation();
  const p = s.pitsPerSide;
  const grid = $('board-grid');
  grid.textContent = '';
  grid.style.gridTemplateColumns = `repeat(${p}, var(--pit-size)) calc(var(--pit-size) * 1.2)`;

  // Sowing runs 1 -> p along the mover's own row, so the bottom row reads
  // left to right and the top row (the opponent's, sown in the opposite
  // visual direction) reads right to left. One extra column holds each
  // side's kazan, and the two label rows carry a spacer so every column
  // stays aligned with the pits above it.
  const topOrder = [];
  const bottomOrder = [];
  for (let i = p; i >= 1; i -= 1) topOrder.push(i);
  for (let i = 1; i <= p; i += 1) bottomOrder.push(i);

  const movable = !s.terminal && s.side === s.humanColor && !model.reviewing();
  const movesFor = (row, pit1) =>
    (movable && row === s.humanColor ? model.legalMovesFor(pit1) : []);
  // The pit a hint for this very position would sow from, outlined on the
  // board itself: reading "54" in the side column and then counting pits
  // was the slow way to use a hint.
  const hint = state.hint && state.hint.ply === s.ply && movable ? state.hint : null;
  const hintedPit = hint ? parseSourcePit(hint.notation) : 0;

  for (const i of topOrder) grid.appendChild(el('div', 'pit-label', String(i)));
  grid.appendChild(el('div', 'pit-label', ''));
  for (const i of topOrder) {
    grid.appendChild(makePitCell(top, i, model.pitsOf(top)[i - 1], movesFor(top, i)));
  }
  grid.appendChild(makeKazanCell(top));
  for (const i of bottomOrder) {
    const cell = makePitCell(bottom, i, model.pitsOf(bottom)[i - 1], movesFor(bottom, i));
    if (bottom === s.humanColor && i === hintedPit) {
      cell.classList.add('hinted');
      cell.title = `Pista: el motor jugaría ${hint.notation}`;
    }
    grid.appendChild(cell);
  }
  grid.appendChild(makeKazanCell(bottom));
  for (const i of bottomOrder) grid.appendChild(el('div', 'pit-label', String(i)));
  grid.appendChild(el('div', 'pit-label', ''));
}

/// Turns the "an animation is running" affordances on or off together: the
/// transparent click-catcher over the board and the hint line under it
/// (which is also clickable, and keeps its space in the layout when hidden
/// so nothing jumps).
export function renderSkipUi() {
  const on = state.ui.animating;
  setDisplay($('anim-skip-overlay'), on, 'block');
  setClass($('anim-hint'), 'on', on);
}

// ---- The grid as the animation writes to it --------------------------

/// Writes one board's numbers into the grid that is already on screen.
export function paintCounts(board) {
  document.querySelectorAll('#board-grid .pit').forEach((cell) => {
    const row = cell.dataset.row;
    const pit1 = Number(cell.dataset.pit);
    const value = row === 'white' ? board.whitePits[pit1 - 1] : board.blackPits[pit1 - 1];
    const countEl = cell.querySelector('.count');
    if (countEl) countEl.textContent = String(value);
  });
  document.querySelectorAll('#board-grid .kazan').forEach((cell) => {
    const value = cell.dataset.side === 'white' ? board.whiteKazan : board.blackKazan;
    cell.querySelector('.count').textContent = String(value);
    const fill = cell.querySelector('.kazan-fill');
    if (fill) fill.style.height = `${Math.min(100, (value / model.winThreshold()) * 100)}%`;
    const goal = cell.querySelector('.kazan-goal');
    const left = model.winThreshold() - value;
    if (goal) goal.textContent = left > 0 ? `faltan ${left}` : 'ganada';
  });
}

/// Flashes the pit that has just received a stone (and only that one).
export function flashPit(idx, pitsPerSide) {
  clearFlash();
  if (idx < 0) return;
  const [color, pit1] = colorAndPit1FromAbs(idx, pitsPerSide);
  const cell = document.querySelector(`#board-grid .pit[data-row="${color}"][data-pit="${pit1}"]`);
  if (cell) cell.classList.add('sowing');
}

export function clearFlash() {
  document.querySelectorAll('#board-grid .pit.sowing').forEach((c) => c.classList.remove('sowing'));
}
