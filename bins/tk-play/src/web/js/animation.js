//! The sowing animation: a view with a clock of its own.
//!
//! This is the one place where the screen shows something the model has not
//! confirmed yet, and it is allowed to because it never claims to be the
//! truth: it replays the deterministic part of a sowing (see
//! `board.js::sowingSteps`) over a board the caller hands it, stops one
//! stone short of the last, and then gets out of the way. The authoritative
//! board is applied by the caller the instant the animation is over, so
//! whatever the animation painted is immediately squared with the server.
//!
//! While it runs, the board region belongs to it -- `view.js` leaves the
//! grid alone -- and the model only knows that an animation is in flight and
//! whether a skip has been asked for. The token and the pending continuation
//! are the animation's own bookkeeping and stay module-private.

import * as model from './model.js';
import { state } from './model.js';
import { boardPitAt, setBoardPitAt, tuzdikOwnerAt, cloneBoard, sowingSteps, absIndex } from './board.js';
import { paintCounts, flashPit, clearFlash } from './view/board.js';

/// Bumped to invalidate any in-flight animation's scheduled steps.
let token = 0;
/// What to run once the whole sequence is over, kept so that a skip can run
/// it right away.
let pendingDone = null;

/// Runs a sequence of sowings back to back -- Gonza's own, then the engine's
/// reply -- and calls `onDone` exactly once when the last one ends, when a
/// click skips them, or immediately if there is nothing to animate.
///
/// Each leg carries the board it starts from, because the engine's reply
/// starts from the exact midpoint the server reported, not from where this
/// animation happened to leave the board (captures and tuzdiks are never
/// animated). Fast by design (well under a second even for a full lap
/// around the board): this must never get in the way of playing quickly.
export function animateSowings(legs, onDone) {
  // A skip asked for earlier in this same move cancels what is left of it:
  // being asked twice to skip one move would be silly.
  if (state.ui.skipRequested || legs.length === 0) {
    onDone();
    return;
  }

  token += 1;
  const myToken = token;
  pendingDone = onDone;
  model.beginAnimation();

  const finish = () => {
    clearFlash();
    pendingDone = null;
    model.endAnimation();
    onDone();
  };

  const runLeg = (index) => {
    if (index >= legs.length) {
      finish();
      return;
    }
    const { board, mover, source } = legs[index];
    const p = board.pitsPerSide;
    const steps = sowingSteps(board, mover, source);
    const anim = cloneBoard(board);
    setBoardPitAt(anim, absIndex(mover, source, p), 0);
    paintCounts(anim);
    if (steps.length === 0) {
      runLeg(index + 1);
      return;
    }

    // Driven by the wall clock, not by a stone per timer tick: a tab in the
    // background has its timers throttled to one per second by the browser,
    // and a 15-stone sowing would otherwise crawl for a quarter of a minute
    // (and leave the page `busy` all that while). Each tick hands out every
    // stone the elapsed time is owed, so the whole sowing always lasts
    // `totalMs` of real time whatever the browser does with the timer.
    const totalMs = Math.min(820, Math.max(240, steps.length * 62));
    const stepMs = Math.max(20, Math.round(totalMs / steps.length));
    const startedAt = performance.now();
    let placed = 0;
    const tick = () => {
      if (token !== myToken) return; // superseded or skipped
      const elapsed = performance.now() - startedAt;
      const target = Math.min(
        steps.length,
        Math.max(placed + 1, Math.ceil((elapsed / totalMs) * steps.length)),
      );
      let last = -1;
      while (placed < target) {
        const idx = steps[placed];
        const owner = tuzdikOwnerAt(anim, idx);
        if (owner === 'white') anim.whiteKazan += 1;
        else if (owner === 'black') anim.blackKazan += 1;
        else setBoardPitAt(anim, idx, boardPitAt(anim, idx) + 1);
        last = idx;
        placed += 1;
      }
      paintCounts(anim);
      flashPit(last, p);
      if (placed < steps.length) {
        window.setTimeout(tick, stepMs);
      } else {
        window.setTimeout(() => {
          if (token !== myToken) return;
          runLeg(index + 1);
        }, Math.min(stepMs, 90));
      }
    };
    window.setTimeout(tick, stepMs);
  };

  runLeg(0);
}

/// A click anywhere on the board while a sowing is running jumps straight to
/// the authoritative position instead of waiting for it.
export function skipAnimation() {
  if (!state.ui.animating) return;
  model.requestSkip();
  token += 1; // invalidates the running animation's own ticks
  clearFlash();
  const done = pendingDone;
  pendingDone = null;
  model.endAnimation();
  if (done) done();
}
