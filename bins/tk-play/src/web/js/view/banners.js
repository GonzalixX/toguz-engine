//! The three banners: the transient error and notice at the top of the page,
//! and the end-of-game line above the board.

import { $, setText, setDisplay, setClass } from '../dom.js';
import { state } from '../model.js';
import { colorLabel, terminationLabel } from './labels.js';

export function renderBanners() {
  const error = $('error-banner');
  setText(error, state.ui.error || '');
  setDisplay(error, !!state.ui.error, 'block');

  const notice = $('notice-banner');
  setText(notice, state.ui.notice || '');
  setDisplay(notice, !!state.ui.notice, 'block');
}

export function renderEndBanner() {
  const s = state.server;
  const banner = $('end-banner');
  if (!s.terminal) {
    setDisplay(banner, false);
    setClass(banner, 'savable', false);
    return;
  }
  const winnerText = s.winner === 'draw' ? 'Empate' : `Ganan las ${colorLabel(s.winner)}`;
  const savable = !s.external;
  setText(banner, `${winnerText} · ${terminationLabel(s.termination)} · ${s.score[0]}:${s.score[1]}`);
  setClass(banner, 'savable', savable);
  // The banner is the way back to the archive dialog after answering "Ahora
  // no", which is worth saying once it is hovered and not before.
  banner.title = savable ? 'Clic para archivar esta partida' : '';
  setDisplay(banner, true, 'block');
}
