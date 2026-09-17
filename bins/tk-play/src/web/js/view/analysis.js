//! The analysis column: what the engine just played, and -- once Gonza asks
//! for a hint -- what it would play in his place.
//!
//! It says nothing at all until there is something to say. The evaluation
//! used to have a row of its own here too; it was the same figure the bar
//! shows two centimetres to the left, so it is gone. The same goes for the
//! rows that only announced their own emptiness ("todavía no ha movido",
//! "pulsa «Pista» para preguntárselo"): the buttons are right there.

import { $, el, replaceChildren } from '../dom.js';
import * as model from '../model.js';
import { state } from '../model.js';
import { engineMoveDetail } from './labels.js';

function analysisRow(label, value, detail) {
  const row = el('div', 'an-row');
  row.appendChild(el('div', 'an-label', label));
  const v = el('div', 'an-value');
  v.appendChild(el('span', 'an-strong', value.strong));
  if (value.rest) v.appendChild(document.createTextNode(` ${value.rest}`));
  row.appendChild(v);
  if (detail) row.appendChild(el('div', 'an-detail', detail));
  return row;
}

export function renderAnalysis() {
  const body = $('analysis-body');
  if (state.ui.thinking) {
    replaceChildren(body, [el('span', 'thinking', 'El motor está pensando…')]);
    return;
  }
  if (!model.hasGame()) {
    replaceChildren(body, []);
    return;
  }

  const s = state.server;
  const rows = [];
  if (s.lastEngineMove) {
    rows.push(analysisRow(
      'Última del motor',
      { strong: s.lastEngineMove.notation },
      engineMoveDetail(s.lastEngineMove)));
  }

  // A hint belongs to the position it was computed for, so it is dropped as
  // soon as the ply moves on rather than shown stale.
  const hint = state.hint;
  if (hint && hint.ply === s.ply) {
    rows.push(analysisRow(
      'El motor jugaría',
      { strong: hint.notation, rest: `· valor ${hint.scoreStones.toFixed(2)}` },
      engineMoveDetail(hint)));
  }

  replaceChildren(body, rows);
}
