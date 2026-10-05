//! The view: one function from the model's state to the whole screen.
//!
//! `render` is subscribed to the model and runs after every transition, so
//! no handler ever has to remember to repaint anything. Each region below is
//! a function of the state and nothing else -- none of them reads the DOM as
//! if it were state, starts a request or decides a rule.
//!
//! The one region that is not painted from the state unconditionally is the
//! board -- the grid and the marker over it -- and only while a sowing is
//! being animated: it then belongs to `animation.js`, which squares it with
//! the server the moment it stops.

import { $, setDisplay } from './dom.js';
import * as model from './model.js';
import { state } from './model.js';
import { renderBanners, renderEndBanner } from './view/banners.js';
import { renderSetup } from './view/setup.js';
import { renderBoard, renderSkipUi } from './view/board.js';
import { renderLastMove } from './view/lastmove.js';
import { renderHistory, resetHistoryMemo } from './view/history.js';
import { renderExternal } from './view/external.js';
import { renderPlayerCards } from './view/cards.js';
import { renderEvalBar } from './view/evalbar.js';
import { renderAnalysis } from './view/analysis.js';
import { renderControls } from './view/controls.js';
import { renderDialog } from './view/dialog.js';
import { renderBook } from './view/book.js';

export function render() {
  renderBanners();
  renderSetup();
  renderDialog();

  const screen = model.screen();
  setDisplay($('setup'), screen === 'setup');
  setDisplay($('game'), screen === 'game');
  setDisplay($('book'), screen === 'book');
  if (screen === 'book') renderBook();

  const playing = screen === 'game';
  if (playing) {
    if (!state.ui.animating) {
      renderBoard();
      renderLastMove();
    }
    renderSkipUi();
    renderHistory();
    renderExternal();
    renderPlayerCards();
    renderEndBanner();
  } else {
    resetHistoryMemo();
  }

  renderEvalBar();
  renderAnalysis();
  renderControls();
}

/// What the clock ticker (`main.js`) repaints between server answers: the
/// two player cards, where the clocks are, and nothing else. A full
/// `render` four times a second rebuilt the whole board under the pointer,
/// so a click whose press and release straddled a tick was lost.
export function renderClockTick() {
  renderPlayerCards();
}
