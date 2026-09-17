//! The evaluation column glued to the board's right edge: a bar that reads
//! like a chess engine's, with a centre mark, an end label per side and the
//! figure beside it.
//!
//! What the numbers *mean* is the model's (`evalPresentation`); this only
//! draws them. The fill is always the bottom side's share, in that side's
//! own colour, so the bar turns with the board.

import { $, setText, setClass } from '../dom.js';
import * as model from '../model.js';

export function renderEvalBar() {
  const { top, bottom } = model.orientation();
  const p = model.evalPresentation();
  const fill = $('eval-fill');
  const bar = $('eval-bar');
  const col = $('eval-col');

  const colourOf = (c) => (c === 'white' ? 'var(--white-side)' : 'var(--black-side)');
  bar.style.background = colourOf(top);
  fill.style.background = colourOf(bottom);
  setText($('eval-end-top'), top === 'white' ? 'B' : 'N');
  setText($('eval-end-bottom'), bottom === 'white' ? 'B' : 'N');

  fill.style.height = `${p.pct}%`;
  setClass(col, 'eval-stale', p.stale);
  setText($('eval-head'), p.head);
  setText($('eval-num'), p.num);
  setText($('eval-caption'), p.caption);
  col.title = p.title;
}
