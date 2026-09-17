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
//! * **Landing on a tuzdik.** The mark for "the stones went to that kazan"
//!   is drawn whenever the pit the last stone landed on ends up empty and a
//!   kazan has grown, which covers a capture and a stone dropped straight
//!   into a tuzdik alike. Both are the same thing to look at: the last stone
//!   did not stay on the board.
//! * **Captures.** When the last stone takes a pit, the stones leave the
//!   board, and a path that just stops there would be telling half the
//!   story: a dotted leader runs from the landing pit to the kazan that got
//!   them, both ends ringed, and both blink once as it happens.

import { $ } from '../dom.js';
import { state } from '../model.js';
import { colorAndPit1FromAbs } from '../board.js';

const NS = 'http://www.w3.org/2000/svg';
const FLASH_MS = 700;
/// How faint the mark is. Low enough that the stone counts read straight
/// through the line that crosses them; the notation is allowed a little more
/// because it sits in a corner where it covers nothing.
const INK = 0.42;
const LABEL_INK = 0.8;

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

/// Rebuilds the layer when, and only when, there is something different to
/// draw: a different move, or the same move on a board that has changed
/// size.
export function renderLastMove() {
  const wrap = $('board-wrap');
  const grid = $('board-grid');
  const trace = state.lastMove;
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
  const xy = trace.points.slice(first).map(centre);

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

  // Where the stones went, when they left the board.
  if (trace.capturedInto) {
    const kazan = document.querySelector(`#board-grid .kazan[data-side="${trace.capturedInto}"]`);
    if (kazan) {
      const [kx, ky] = centreOf(kazan, gridRect);
      svg.appendChild(el('line', {
        x1: dx, y1: dy, x2: kx, y2: ky, stroke: line, 'stroke-width': width,
        'stroke-opacity': INK, 'stroke-dasharray': '1 5', 'stroke-linecap': 'round',
      }));
      svg.appendChild(el('circle', {
        cx: kx, cy: ky, r: pit * 0.31, fill: 'none',
        stroke: line, 'stroke-width': width, 'stroke-opacity': INK,
      }));
    }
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

/// A capture takes stones off the board, which is worth a blink at both
/// ends. Once per move: the layer is rebuilt on every repaint, and a mark
/// that blinked again each time would be noise.
function flashCapture(trace) {
  if (!trace.capturedInto || flashed === trace) return;
  flashed = trace;
  const pit = pitCell(trace.dest, state.server.pitsPerSide);
  const kazan = document.querySelector(`#board-grid .kazan[data-side="${trace.capturedInto}"]`);
  for (const node of [pit, kazan]) {
    if (!node) continue;
    node.classList.add('captured');
    window.setTimeout(() => node.classList.remove('captured'), FLASH_MS);
  }
}
