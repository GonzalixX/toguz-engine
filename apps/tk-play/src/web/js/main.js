//! Boot: connect the view to the model, wire the controller, ask the server
//! what is going on, and let the page draw itself from there.
//!
//! The order matters exactly once: the view subscribes before the
//! controller, so that when the model says a game has just ended the screen
//! is already showing it before the save dialog appears on top.

import * as model from './model.js';
import { state } from './model.js';
import { api } from './api.js';
import { render, renderClockTick } from './view.js';
import * as controller from './controller.js';

model.subscribe(render);
controller.init();

// The move marker is drawn in pixels measured off the pits, so it has to be
// measured again when they change size.
window.addEventListener('resize', render);

/// How often the clock panel is asked to catch up with the real time that
/// has passed since the server's last answer. Nothing about this interacts
/// with the game itself -- it never calls the API -- it only forces the
/// figures `model.liveClockMs` computes to actually reach the screen between
/// answers, and checks whether the human player's own clock has just crossed the
/// "less than 30 seconds" warning threshold. Skips the work entirely once
/// there is no clock to tick (`model.liveClockMs()` is `null` whenever the
/// time control is not "reloj", or there is no game at all).
const CLOCK_TICK_MS = 250;
window.setInterval(() => {
  if (!model.hasGame() || state.server.terminal || !model.liveClockMs()) return;
  model.checkLowTime();
  renderClockTick();
}, CLOCK_TICK_MS);

(async function boot() {
  try {
    model.setDiscovery(await api.opponents());
    const s = await api.state();
    // A game already in progress when the page loads has not just ended
    // under the human player's nose: do not pop the save dialog at him on boot.
    if (s.terminal) model.markSaveOffered();
    model.applyServerState(s);
    // A reloaded page may find the engine mid-search (or on move): follow it.
    await controller.followEngineTurn();
  } catch (e) {
    model.showError('could not reach the server: ' + (e.message || String(e)));
  }
})();
