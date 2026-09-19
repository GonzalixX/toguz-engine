//! The sowing animation: a view with a clock of its own.
//!
//! This is the one place where the screen shows something the model has not
//! confirmed yet, and it is allowed to because it never claims to be the
//! truth: it replays the deterministic part of a sowing (see
//! `board.js::sowingSteps`) over a board the caller hands it, stops one stone
//! short of the last, and then gets out of the way. The caller replaces what
//! it painted with the server's own board the instant that answer arrives --
//! and if the two cannot be squared, repaints from the server rather than
//! patching, which is the rule that keeps this page honest.
//!
//! The human player's own leg now starts on the click, in parallel with the request, so
//! the board moves when he moves rather than a second later. That is only
//! sound because a sowing's path is arithmetic, not a rule: where the stones
//! go is fixed, and everything that is *not* fixed -- the last stone,
//! captures, tuzdiks -- is exactly what this never draws.
//!
//! While a session is running the board region belongs to it (`view.js`
//! leaves the grid and the move marker alone) and the model only knows that
//! an animation is in flight and whether a skip has been asked for. The
//! token and the pending continuation are this module's own bookkeeping.

import * as model from './model.js';
import { state } from './model.js';
import { boardPitAt, setBoardPitAt, tuzdikOwnerAt, cloneBoard, sowingSteps, absIndex } from './board.js';
import { paintCounts, flashPit, clearFlash } from './view/board.js';
import { renderLastMove, setHandIndex } from './view/lastmove.js';

/// Bumped to invalidate any in-flight leg's scheduled steps.
let token = 0;
/// Ends the leg that is running, whether it got there on its own or a click
/// cut it short.
let finishCurrentLeg = null;

/// Everything from the human player's click to the board finally agreeing with the
/// server is one session: `ui.animating` stays true across both legs, so the
/// grid is never repainted from a state that is on its way out.
export function endSession() {
  finishCurrentLeg = null;
  model.endAnimation();
}

/// Animates one sowing and resolves when it ends -- on its own, or because a
/// click skipped it, or immediately when there is nothing to animate.
///
/// `leg` is `{ board, mover, source, trace }`: the board it starts from, who
/// is sowing, from where, and the trace the move marker is drawn from. The
/// engine's reply starts from the exact midpoint the server reported, not
/// from wherever this left the board.
export function playLeg(leg) {
  return new Promise((resolve) => {
    const p = leg.board.pitsPerSide;
    const lastPoint = leg.trace.points.length - 1;

    // The marker for *this* leg, drawn from nothing and filled in as the
    // stones go down.
    renderLastMove();

    const complete = () => {
      if (finishCurrentLeg !== complete) return;
      finishCurrentLeg = null;
      clearFlash();
      // However it ended, the stroke ends whole: a skipped animation must
      // not cost the human player the answer to what just happened.
      setHandIndex(lastPoint);
      resolve();
    };
    finishCurrentLeg = complete;

    // A skip asked for earlier in this same move cancels what is left of it:
    // being asked twice to skip one move would be silly.
    if (state.ui.skipRequested) {
      complete();
      return;
    }

    const steps = sowingSteps(leg.board, leg.mover, leg.source);
    const anim = cloneBoard(leg.board);
    setBoardPitAt(anim, absIndex(leg.mover, leg.source, p), 0);
    paintCounts(anim);
    setHandIndex(0);
    if (steps.length === 0) {
      complete();
      return;
    }

    token += 1;
    const myToken = token;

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
      // The hand is on the pit that got the stone just placed, which is
      // point `placed - 1` of the path.
      setHandIndex(placed - 1);
      if (placed < steps.length) {
        window.setTimeout(tick, stepMs);
      } else {
        window.setTimeout(complete, Math.min(stepMs, 90));
      }
    };
    window.setTimeout(tick, stepMs);
  });
}

/// A click anywhere on the board while a sowing is running jumps straight to
/// the authoritative position instead of waiting for it.
export function skipAnimation() {
  if (!state.ui.animating) return;
  model.requestSkip();
  token += 1; // invalidates the running leg's own ticks
  const done = finishCurrentLeg;
  if (done) done();
}
