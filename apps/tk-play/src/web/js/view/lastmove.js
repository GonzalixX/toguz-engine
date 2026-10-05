//! The mark over the board saying what just happened: the path the stones
//! took, where they came from and where the last one landed.
//!
//! An SVG layer the size of the grid, sitting over the pits and taking no
//! clicks, rebuilt from `state.lastMove` and the live geometry of the cells
//! (so it follows the board when the window changes size).
//!
//! **Deliberately faint.** The line runs straight through the middle of the
//! pits, which is exactly where the stone counts are, and the counts are
//! what the page is for: so it is a thin stroke at low opacity that you read
//! *through*, never a heavy line competing with the numbers. A hint of what
//! just happened, not an arrow drawn over the board.
//!
//! The stroke is drawn progressively while the sowing is animated and
//! completed the moment the animation ends -- including when it is cut short
//! by a click, which is the whole point: skipping the animation must not
//! cost you the answer to "what just happened".
//!
//! Two cases worth naming:
//!
//! * **More than one lap.** A sowing of 18 stones or more goes right round
//!   the board and the path would cross itself, which reads as a scribble.
//!   Only the **last lap** is drawn -- it is the one that ends where the
//!   stones ended -- and the source ring still marks where it started, which
//!   on a sowing that long is on the path anyway. How many laps there were
//!   goes in the layer's tooltip.
//! * **Stones leaving the board.** A path that just stops would be telling
//!   half the story, so every pit that gave its stones to a kazan is
//!   labelled with how many left it: `−12`, small, in the corner of the pit
//!   where nothing else is. There can be **several in one move** -- the
//!   landing pit if it was captured, and either tuzdik, which collects
//!   whatever falls into it as the sowing goes past -- which is why this is
//!   a mark per pit and not one line to one kazan. Which of the two
//!   mechanisms it was, and whose kazan got them, is in each label's own
//!   tooltip: on the board they look the same because they are the same
//!   thing to look at.
//!
//!   The numbers come from the server (`gains.rs`), never from the browser:
//!   what a tuzdik took mid-sowing is not visible in the before and after
//!   boards at all, and guessing it would be exactly the kind of rule this
//!   page does not implement.

import { $ } from '../dom.js';
import * as model from '../model.js';
import { state } from '../model.js';
import { colorAndPit1FromAbs } from '../board.js';

const NS = 'http://www.w3.org/2000/svg';
const FLASH_MS = 700;
/// How faint the mark is. Low enough that the stone counts read straight
/// through the line that crosses them; the notation is allowed a little more
/// because it sits in a corner where it covers nothing.
const INK = 0.42;
const LABEL_INK = 0.8;
/// The "so many stones left this pit" labels are the one part of this layer
/// that is news rather than context, so they are the one part drawn to be
/// read at a glance.
const GAIN_INK = 0.95;

/// What is currently drawn, so an unrelated repaint does not rebuild it (and
/// in particular does not reset a stroke that is halfway through).
let drawn = null;
let drawnKey = '';
/// The path `setHandIndex` moves, and the geometry it needs.
let stroke = null;
/// The trace whose capture blink has already been played: once per move.
let flashed = null;

function el(name, attrs) {
  const node = document.createElementNS(NS, name);
  for (const [k, v] of Object.entries(attrs)) node.setAttribute(k, String(v));
  return node;
}

/// The mover's own colour, and nothing else: no casing, no outline, no
/// weight. Both are far enough from the pit background to survive the layer's
/// own low opacity, and different enough from each other to say at a glance
/// whether the last move was yours or the engine's.
function colourOf(mover) {
  return mover === 'white' ? '#f4f6fa' : '#04060a';
}

function pitCell(idx, pitsPerSide) {
  const [color, pit1] = colorAndPit1FromAbs(idx, pitsPerSide);
  return document.querySelector(`#board-grid .pit[data-row="${color}"][data-pit="${pit1}"]`);
}

function centreOf(node, origin) {
  const r = node.getBoundingClientRect();
  return [r.left - origin.left + r.width / 2, r.top - origin.top + r.height / 2];
}

/// Where the path line crosses a pit: just clear of the count written in
/// it, on the side facing the other row -- above the number in the bottom
/// row, below it in the top one -- so it runs close along the numbers
/// without ever crossing one. Measured off the number's own glyphs (a
/// digit's ink is about 0.72em tall, centred on the span), not off the pit,
/// so it follows the font size on every screen width.
function laneOf(node, origin, gridRect) {
  const r = node.getBoundingClientRect();
  const x = r.left - origin.left + r.width / 2;
  const count = node.querySelector('.count');
  const c = (count || node).getBoundingClientRect();
  const fs = count ? parseFloat(getComputedStyle(count).fontSize) : r.height * 0.3;
  const cy = c.top - origin.top + c.height / 2;
  const clearance = fs * 0.36 + Math.max(3, fs * 0.16);
  const upperRow = r.top + r.height / 2 < gridRect.top + gridRect.height / 2;
  return [x, upperRow ? cy + clearance : cy - clearance];
}

/// Rebuilds the layer when, and only when, there is something different to
/// draw: a different move, or the same move on a board that has changed
/// size.
export function renderLastMove() {
  const wrap = $('board-wrap');
  const grid = $('board-grid');
  // A past position has no "last move" of the live game to mark.
  const trace = model.reviewing() ? null : state.lastMove;
  const gridRect = grid.getBoundingClientRect();
  const key = trace ? `${Math.round(gridRect.width)}x${Math.round(gridRect.height)}` : '';
  if (trace === drawn && key === drawnKey) return;
  drawn = trace;
  drawnKey = key;

  const old = document.getElementById('move-marker');
  if (old) old.remove();
  stroke = null;
  if (!trace || gridRect.width === 0) return;

  const p = state.server.pitsPerSide;
  const ring = p * 2;
  const firstCell = pitCell(trace.points[0], p);
  if (!firstCell) return;

  const wrapRect = wrap.getBoundingClientRect();
  const svg = el('svg', {
    id: 'move-marker',
    width: gridRect.width,
    height: gridRect.height,
    viewBox: `0 0 ${gridRect.width} ${gridRect.height}`,
  });
  svg.style.left = `${gridRect.left - wrapRect.left}px`;
  svg.style.top = `${gridRect.top - wrapRect.top}px`;

  const pit = firstCell.getBoundingClientRect().width;
  const centre = (idx) => centreOf(pitCell(idx, p), gridRect);

  // Only the last lap, so the line never crosses itself.
  const first = Math.max(0, trace.points.length - 1 - ring);
  const xy = trace.points.slice(first).map((idx) => laneOf(pitCell(idx, p), gridRect, gridRect));

  const line = colourOf(trace.mover);
  const width = Math.max(1.4, pit * 0.035);
  const d = xy.map(([x, y], i) => `${i === 0 ? 'M' : 'L'} ${x.toFixed(1)} ${y.toFixed(1)}`).join(' ');
  const linePath = el('path', {
    d,
    fill: 'none',
    stroke: line,
    'stroke-width': width,
    'stroke-opacity': INK,
    'stroke-linecap': 'round',
    'stroke-linejoin': 'round',
  });
  svg.appendChild(linePath);

  // Where it started and where it ended have to be told apart at a glance,
  // and the difference is drawn rather than shouted: the source is a broken
  // ring around a pit that has just been emptied, the landing pit a closed
  // one, a touch heavier and faintly filled.
  const [sx, sy] = centre(trace.source);
  svg.appendChild(el('circle', {
    cx: sx, cy: sy, r: pit * 0.31, fill: 'none',
    stroke: line, 'stroke-width': width, 'stroke-opacity': INK,
    'stroke-dasharray': `${(pit * 0.07).toFixed(1)} ${(pit * 0.06).toFixed(1)}`,
  }));

  const [dx, dy] = centre(trace.dest);
  svg.appendChild(el('circle', {
    cx: dx, cy: dy, r: pit * 0.31, fill: line, 'fill-opacity': 0.22,
    stroke: line, 'stroke-width': width * 1.6, 'stroke-opacity': INK,
  }));

  // Every pit the stones left from, and how many left it.
  for (const gain of trace.gains || []) {
    const cell = pitCell(gain.pit, p);
    if (!cell) continue;
    const r = cell.getBoundingClientRect();
    const label = el('text', {
      x: r.left - gridRect.left + r.width * 0.16,
      y: r.top - gridRect.top + r.height * 0.3,
      'font-size': Math.max(9, pit * 0.17),
      'font-weight': 700,
      // Green when the stones went to the player at the board, red when they
      // went to the rival: a "−16" in green on one's own pit read as good news.
      fill: gain.into === model.orientation().bottom ? 'var(--accent-2)' : 'var(--danger)',
      'fill-opacity': GAIN_INK,
    });
    label.textContent = `−${gain.stones}`;
    const title = el('title', {});
    title.textContent = gain.kind === 'tuzdik'
      ? `${gain.stones} al kazán de las ${gain.into === 'white' ? 'blancas' : 'negras'} por su tuzdik`
      : `captura: ${gain.stones} al kazán de las ${gain.into === 'white' ? 'blancas' : 'negras'}`;
    label.appendChild(title);
    svg.appendChild(label);
  }

  // The notation goes under the landing pit's own number, not over it, and
  // in a neutral grey: which side moved is already said by the colour of the
  // rings, and a near-black label would be unreadable where it sits.
  if (trace.notation) {
    const text = el('text', {
      x: dx,
      y: dy + pit * 0.42,
      'text-anchor': 'middle',
      'font-size': Math.max(9, pit * 0.15),
      'font-weight': 600,
      fill: '#b3bbc9',
      'fill-opacity': LABEL_INK,
    });
    text.textContent = trace.notation;
    svg.appendChild(text);
  }

  const laps = trace.laps > 0 ? ` (${trace.laps + 1} vueltas al tablero)` : '';
  const title = el('title', {});
  title.textContent = `Última jugada${trace.notation ? `: ${trace.notation}` : ''}${laps}`;
  svg.appendChild(title);

  wrap.appendChild(svg);

  stroke = {
    path: linePath,
    length: linePath.getTotalLength(),
    first,
    total: trace.points.length - 1,
  };
  setHandIndex(trace.points.length - 1);

  flashCapture(trace);
}

/// Draws the stroke as far as the hand has got, counting in points of the
/// full path. Anything before the drawn lap leaves it empty; the last point
/// completes it.
export function setHandIndex(index) {
  if (!stroke) return;
  const segments = stroke.total - stroke.first;
  const done = Math.max(0, Math.min(segments, index - stroke.first));
  const offset = stroke.length * (1 - (segments === 0 ? 1 : done / segments));
  stroke.path.setAttribute('stroke-dasharray', String(stroke.length));
  stroke.path.setAttribute('stroke-dashoffset', offset.toFixed(2));
}

/// Stones leaving the board is worth a blink on every pit they left from.
/// Once per move: the layer is rebuilt on every repaint, and a mark that
/// blinked again each time would be noise.
function flashCapture(trace) {
  if (!trace.gains || trace.gains.length === 0 || flashed === trace) return;
  flashed = trace;
  for (const gain of trace.gains) {
    const node = pitCell(gain.pit, state.server.pitsPerSide);
    if (!node) continue;
    node.classList.add('captured');
    window.setTimeout(() => node.classList.remove('captured'), FLASH_MS);
  }
}
