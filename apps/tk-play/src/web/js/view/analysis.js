//! The analysis column: what the engine just played, and -- once the human player asks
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
import { emit } from '../bus.js';
import { engineMoveDetail } from './labels.js';

/// The live counterpart of `engineMoveDetail` (`labels.js`), for a search
/// still in flight rather than one already finished (Fase 7 Bloque 1+2):
/// same "depth only when it means something" rule -- `az`'s `NetFile` path
/// never reports one (no uniform tree depth to report, ever), so this stays
/// blank rather than claiming a profundidad that was never computed.
/// `null`/absent fields render nothing at all, since a search that has not
/// reported anything yet is a real, honest state, not a formatting gap to
/// paper over.
function thinkingProgressDetail(progress) {
  if (!progress) return null;
  const parts = [];
  if (progress.nodes !== null && progress.nodes !== undefined) parts.push(`${progress.nodes} nodos`);
  if (progress.depth) parts.push(`profundidad ${progress.depth}`);
  if (progress.scoreStones !== null && progress.scoreStones !== undefined) {
    parts.push(`valor ${progress.scoreStones.toFixed(2)}`);
  }
  return parts.length > 0 ? parts.join(' · ') : null;
}

function analysisRow(label, value, detail, policy, extra) {
  const row = el('div', 'an-row');
  row.appendChild(el('div', 'an-label', label));
  const v = el('div', 'an-value');
  v.appendChild(el('span', 'an-strong', value.strong));
  if (value.rest) v.appendChild(document.createTextNode(` ${value.rest}`));
  row.appendChild(v);
  if (detail) row.appendChild(el('div', 'an-detail', detail));
  if (policy && policy.length > 0) row.appendChild(policyTable(policy));
  if (extra) for (const node of extra) row.appendChild(node);
  return row;
}

/// The root's own policy distribution against the network's prior, hoyo por
/// hoyo (Fase 7 Bloque 2) -- the diagnostic this whole task was written to
/// surface: what the network proposed (`logit`, read as a relative
/// preference among the moves shown here, not a probability on its own)
/// against what the search ended up preferring after simulating (`target`,
/// a real probability -- the rows already sum to 1). Sorted by `target`
/// descending, so the move the search actually picked always reads first.
// Whether the human player opened the search detail: the column is rebuilt
// on every repaint (four times a second under a clock), so the fold has to
// be remembered here or it would snap shut under the reader.
let policyOpen = false;

function policyTable(policy) {
  const sorted = [...policy].sort((a, b) => b.target - a.target);
  // A diagnostic, not something to read during a game: folded by default,
  // and with its columns named, since three bare columns of figures said
  // nothing to anyone who had not read this comment.
  const table = el('details', 'an-policy');
  table.appendChild(el('summary', '', 'Detalle de la búsqueda'));
  table.open = policyOpen;
  table.addEventListener('toggle', () => { policyOpen = table.open; });
  const head = el('div', 'an-policy-row an-policy-head');
  head.appendChild(el('span', 'an-policy-mv', 'jug.'));
  head.appendChild(el('span', 'an-policy-target', 'objetivo'));
  head.appendChild(el('span', 'an-policy-logit', 'logit mejorado'));
  table.appendChild(head);
  for (const entry of sorted) {
    const row = el('div', 'an-policy-row');
    row.appendChild(el('span', 'an-policy-mv', entry.mv));
    row.appendChild(el('span', 'an-policy-target', entry.target.toFixed(3)));
    row.appendChild(el('span', 'an-policy-logit', entry.logit.toFixed(2)));
    table.appendChild(row);
  }
  return table;
}

export function renderAnalysis() {
  const body = $('analysis-body');
  if (state.ui.thinking) {
    const nodes = [el('span', 'thinking', 'El motor está pensando…')];
    const detail = thinkingProgressDetail(state.ui.thinkingProgress);
    if (detail) nodes.push(el('span', 'thinking-progress', detail));
    // Only a hint can be abandoned (`model.js`'s own note on why the
    // engine's own real move does not offer this): the button only exists
    // while `state.ui.hintPending` is true.
    if (state.ui.hintPending) {
      const cancel = el('button', 'thinking-cancel', 'Cancelar');
      cancel.type = 'button';
      cancel.addEventListener('click', () => emit('cancelThinking'));
      nodes.push(cancel);
    }
    replaceChildren(body, nodes);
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
      engineMoveDetail(s.lastEngineMove),
      s.lastEngineMove.policy));
  }

  // A hint belongs to the position it was computed for, so it is dropped as
  // soon as the ply moves on rather than shown stale.
  const hint = state.hint;
  if (hint && hint.ply === s.ply) {
    const extra = [];
    // Honesty requirement (Fase 7 Bloque 3): never insinuate a continuation
    // that did not happen. `hint.resumed` is the engine's own answer, not a
    // guess from "a hint was already showing" -- the first "pensar más" of
    // a position, or one against an engine that ignores `continue`
    // entirely, is a fresh search like any other, and says so.
    if (hint.resumed) {
      extra.push(el('div', 'an-detail', 'Continuación de la búsqueda anterior'));
    }
    // Only offered against `az` (`net`/`net_tb`): the classical path never
    // builds anything to resume, so the button would only ever restate the
    // same short search under a different label.
    if ((s.rivalLevel === 'net' || s.rivalLevel === 'net_tb') && !state.ui.busy) {
      const thinkMore = el('button', 'think-more', 'Pensar más');
      thinkMore.type = 'button';
      thinkMore.addEventListener('click', () => emit('thinkMore'));
      extra.push(thinkMore);
    }
    rows.push(analysisRow(
      'El motor jugaría',
      { strong: hint.notation, rest: `· ${model.hintValueText(hint)}` },
      engineMoveDetail(hint),
      hint.policy,
      extra));
  }

  replaceChildren(body, rows);
}
