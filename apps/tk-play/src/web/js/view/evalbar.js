//! The evaluation column glued to the board's right edge: a bar that reads
//! like a chess engine's, with a centre mark and the figure beside it.
//!
//! What the number *means* is the model's (`evalPresentation`); this only
//! draws it. The fill is always the bottom side's share, in that side's own
//! colour over the other's, so the bar turns with the board and says which
//! end is whose without a letter on it.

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

  fill.style.height = `${p.pct}%`;
  setClass(col, 'eval-stale', p.stale);
  setText($('eval-head'), p.head);
  setText($('eval-num'), p.num);
  // The same figure, for the phone layout where it cannot sit beside the bar.
  setText($('eval-mobile'), p.has ? `${p.head} ${p.num}` : '');
  col.title = p.title;
}
