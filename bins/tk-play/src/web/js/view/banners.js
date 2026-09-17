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
  const winnerText = s.winner === 'draw' ? 'empate' : `ganan las ${colorLabel(s.winner)}`;
  const savable = !s.external;
  setText(banner,
    `Partida terminada: ${winnerText} — ${terminationLabel(s.termination)} — marcador ${s.score[0]}:${s.score[1]}`
    + (savable ? ' · clic aquí para guardarla' : ''));
  setClass(banner, 'savable', savable);
  setDisplay(banner, true, 'block');
}
