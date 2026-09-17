//! Boot: connect the view to the model, wire the controller, ask the server
//! what is going on, and let the page draw itself from there.
//!
//! The order matters exactly once: the view subscribes before the
//! controller, so that when the model says a game has just ended the screen
//! is already showing it before the save dialog appears on top.

import * as model from './model.js';
import { api } from './api.js';
import { render } from './view.js';
import * as controller from './controller.js';

model.subscribe(render);
controller.init();

// The move marker is drawn in pixels measured off the pits, so it has to be
// measured again when they change size.
window.addEventListener('resize', render);

(async function boot() {
  try {
    model.setDiscovery(await api.opponents());
    const s = await api.state();
    // A game already in progress when the page loads has not just ended
    // under Gonza's nose: do not pop the save dialog at him on boot.
    if (s.terminal) model.markSaveOffered();
    model.applyServerState(s);
  } catch (e) {
    model.showError('no se pudo contactar con el servidor: ' + (e.message || String(e)));
  }
})();
