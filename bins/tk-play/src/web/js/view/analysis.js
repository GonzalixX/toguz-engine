//! The side panel's analysis: the evaluation in words, the engine's last
//! move and -- once Gonza asks for a hint -- what the engine would play in
//! his place. Three rows, never empty.

import { $, el, replaceChildren } from '../dom.js';
import * as model from '../model.js';
import { state } from '../model.js';
import { engineMoveDetail } from './labels.js';

function analysisRow(label, value, detail, dim) {
  const row = el('div', 'an-row');
  row.appendChild(el('div', 'an-label', label));
  const v = el('div', dim ? 'an-value dim' : 'an-value');
  if (typeof value === 'string') {
    v.textContent = value;
  } else {
    v.appendChild(el('span', 'an-strong', value.strong));
    if (value.rest) v.appendChild(document.createTextNode(` ${value.rest}`));
  }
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
    replaceChildren(body, [analysisRow('Evaluación', 'sin partida en curso', '', true)]);
    return;
  }

  const s = state.server;
  const rows = [];
  const ev = model.evalPresentation();
  rows.push(ev.has
    ? analysisRow('Evaluación', { strong: ev.num, rest: `· ${ev.head}` }, ev.caption)
    : analysisRow('Evaluación', 'sin evaluación todavía', 'aparece en cuanto el motor mueve o pides una pista', true));

  rows.push(s.lastEngineMove
    ? analysisRow('Última del motor', { strong: s.lastEngineMove.notation }, engineMoveDetail(s.lastEngineMove))
    : analysisRow('Última del motor', 'todavía no ha movido', '', true));

  // A hint belongs to the position it was computed for, so it is dropped as
  // soon as the ply moves on rather than shown stale.
  const hint = state.hint;
  if (hint && hint.ply === s.ply) {
    rows.push(analysisRow(
      'El motor jugaría',
      { strong: hint.notation, rest: `· valor ${hint.scoreStones.toFixed(2)}` },
      engineMoveDetail(hint)));
  } else if (!s.terminal && s.side === s.humanColor) {
    rows.push(analysisRow('El motor jugaría', 'pulsa «Pista» para preguntárselo', '', true));
  }

  replaceChildren(body, rows);
}
