//! The controller: every gesture the human player can make, and nothing else.
//!
//! A handler here does three things at most -- read what was asked, call the
//! API, and move the model from one state to the next. None of them writes
//! to the DOM: the view is subscribed to the model and repaints itself, so a
//! handler that forgets to paint is not a bug that can happen.
//!
//! The order inside a move is the part worth reading: the page goes busy,
//! the request goes out, the answer is animated from the board that was on
//! screen, and only when the animation is over is the server's own state
//! applied. The truth is never guessed at in between.
//!
//! The human player's own move and the engine's reply are two separate requests
//! (`api.move` then `api.engineMove`), not one: the server confirms his own
//! move -- and, critically, the pit it landed in -- the instant it is
//! resolved, without waiting on however long the engine takes to think
//! afterwards (`docs/plans/fase-7.md`'s task for this file, the bug this
//! split exists to close). `finishHumanMove` is the seam between the two.

import { api, handleApiError, resync } from './api.js';
import * as model from './model.js';
import { state } from './model.js';
import { on } from './bus.js';
import { $ } from './dom.js';
import { boardFromMid, parseSourcePit, sowingPath } from './board.js';
import { playLeg, endSession, skipAnimation } from './animation.js';
import { paintCounts } from './view/board.js';
import { renderLastMove } from './view/lastmove.js';
import { openDialog, cancelDialog, dialogIsOpen, takePrimaryAction } from './dialogs.js';
import { externalNameValue } from './view/external.js';

// ---- Playing a move --------------------------------------------------

/// How long the board pauses on the human player's own sowing when it took stones, so
/// that the marks saying which pits they came from are actually seen before
/// the engine's reply replaces them. Short enough not to feel like waiting,
/// and only ever spent on a move that took something.
const GAIN_BEAT_MS = 320;

function totalStones(board) {
  const sum = (a, b) => a + b;
  return board.whitePits.reduce(sum, 0) + board.blackPits.reduce(sum, 0)
    + board.whiteKazan + board.blackKazan;
}

/// Whether the server's midpoint can be squared with the board the animation
/// started from at all. It is a cheap check on purpose -- the rules are not
/// reimplemented here to second-guess the server -- but if even this does not
/// hold, the answer does not belong to the position that was on screen, and
/// the right move is to throw the screen away and re-read, never to patch.
function squaresWith(before, mid) {
  return mid.pitsPerSide === before.pitsPerSide && totalStones(mid) === totalStones(before);
}

/// Asks the engine to reply, once the human player's own move is confirmed and already
/// correct on screen, and animates whatever it did. Runs the request and the
/// gain-beat pause concurrently (not one after the other): the round trip to
/// the engine is normally already longer than the beat, so this almost never
/// adds anything, and never holds the beat open a moment past it either.
///
/// Returns normally having already applied the final state and ended the
/// session -- or, on a superseded/failed request, having ended the session
/// without applying anything further, same contract as the rest of this
/// module's own request handlers.
async function fetchAndAnimateEngineReply(
  mid, mover, afterHumanPly, humanNotation, humanGains, token,
) {
  const beat = humanGains.length > 0 && !state.ui.skipRequested
    ? new Promise((resolve) => { window.setTimeout(resolve, GAIN_BEAT_MS); })
    : null;
  let res2;
  try {
    const enginePromise = api.engineMove(afterHumanPly, model.setThinkingProgress);
    [res2] = beat ? await Promise.all([enginePromise, beat]) : [await enginePromise];
  } catch (e) {
    if (!model.isCurrent(token)) {
      endSession();
      return;
    }
    model.setThinking(false);
    if (e.stale) {
      // The position this reply was for is gone. Not something the human player did:
      // put the truth on screen and say nothing.
      await resync();
      endSession();
      return;
    }
    model.setBusy(false);
    await handleApiError(e);
    endSession();
    return;
  }
  model.setThinking(false);
  if (!model.isCurrent(token)) {
    endSession();
    return;
  }
  await animateEngineReply(res2, mid, mover, humanNotation, humanGains, token);
}

/// Animates the engine's move from `mid` (the board it answered), applies the
/// server's final state and ends the animation session. `mover` is the human
/// player's colour: the engine plays the other one. Shared by the reply to a
/// move the human just made and by [`followEngineTurn`].
async function animateEngineReply(res2, mid, mover, humanNotation, humanGains, token) {
  if (res2.lastEngineMove) {
    const engineColor = mover === 'white' ? 'black' : 'white';
    const engineSource = parseSourcePit(res2.lastEngineMove.notation);
    const path = sowingPath(mid, engineColor, engineSource);
    const trace = {
      mover: engineColor,
      source: engineSource,
      ...path,
      notation: res2.lastEngineMove.notation,
      // Which pits gave stones is the server's answer, not a deduction: what
      // a tuzdik collected mid-sowing is invisible in the boards.
      gains: res2.lastEngineMove.gains || [],
    };
    model.setLastMove(trace);
    await playLeg({ board: mid, mover: engineColor, source: engineSource, trace });
  } else if (state.lastMove) {
    // The engine did not, after all, have anything to answer (should not
    // normally happen once `finishHumanMove` has already checked the game
    // was not over): the human player's own move keeps the marker.
    model.setLastMove({ ...state.lastMove, notation: humanNotation, gains: humanGains });
  }
  // Same reasoning throughout this module: `endSession` flips
  // `ui.animating` to `false`, which is exactly the flag that lets the next
  // repaint rebuild the board grid (`view.js`'s own
  // `if (!state.ui.animating) renderBoard()`), so ending the session first
  // would let that rebuild run once against stale data before this call
  // corrected it. Applying first means the repaint `endSession` triggers is
  // already reading the right numbers the one time it actually runs.
  model.applyServerState(res2, token);
  endSession();
}

/// Everything after `/api/move` has confirmed the human player's own move: replace the
/// animation's guess with the server's own midpoint -- on screen now,
/// regardless of whether or how long the engine is about to think -- then,
/// if the game is not already over, ask for and animate its reply
/// separately ([`fetchAndAnimateEngineReply`]).
async function finishHumanMove(before, mover, res1, token) {
  if (!res1.afterHumanMove) {
    // No move was actually applied (a clock timeout): just show the truth.
    // The server's own state is applied *before* the animation session ends,
    // not after -- see `fetchAndAnimateEngineReply`'s own closing comment
    // for why that ordering matters.
    model.applyServerState(res1, token);
    endSession();
    return;
  }
  const mid = boardFromMid(before.pitsPerSide, res1.afterHumanMove);
  if (!squaresWith(before, mid)) {
    // `resync` itself calls `applyServerState` (after a real network round
    // trip, unlike the rest of this function), so the same "state before
    // ending the session" ordering applies here too, and matters even more:
    // the `await` inside `resync` is a genuine yield to the browser, so a
    // stale board painted by ending the session first could actually be
    // seen, not just theoretically raceable.
    await resync();
    endSession();
    return;
  }
  // The server's board right after the human player's own move, not the one the
  // animation painted: the animation stops one stone short and knows
  // nothing about captures, so this is where its guess stops being what is
  // on screen -- and it happens here, the moment this answers, not whenever
  // the engine is done thinking about its own reply.
  paintCounts(mid);

  const humanNotation = res1.history[res1.history.length - 1] || null;
  const humanGains = res1.humanGains || [];

  if (humanGains.length > 0) {
    // The human player's own move took stones off the board. Show where they left
    // from, on the board as it stands right now -- this is the one thing
    // that happens on his turn that he cannot read off the board
    // afterwards, because by then the pits are empty. If the engine is
    // about to answer, the marker moves on to its own reply once that
    // arrives, held open for at least a beat by `fetchAndAnimateEngineReply`.
    model.setLastMove({ ...state.lastMove, notation: humanNotation, gains: humanGains });
    renderLastMove();
  }

  if (res1.terminal) {
    // The game ended on the human player's own move: nothing left for the engine to
    // answer, so this is already the final state.
    model.applyServerState(res1, token);
    endSession();
    return;
  }

  await fetchAndAnimateEngineReply(mid, mover, res1.ply, humanNotation, humanGains, token);
}

async function doMove(source, decline) {
  if (state.ui.busy) return;
  const before = state.board;
  const mover = state.server.humanColor;
  const priorPly = state.server.ply;
  if (!before) return;

  // The whole point of the optimistic start: everything the animation needs
  // is arithmetic on the board already on screen, so it can begin on the
  // click instead of a second later, when the server has even answered.
  const trace = {
    mover,
    source,
    ...sowingPath(before, mover, source),
    notation: null,
    // Not known yet, and not guessed: the server says which pits gave stones
    // when it answers, and until then the move simply has no such mark.
    gains: [],
  };
  const token = model.beginMove(trace);
  const leg = playLeg({ board: before, mover, source, trace });

  let res1;
  try {
    res1 = await api.move(source, decline, priorPly);
  } catch (e) {
    await leg;
    // `endSession` moves after whatever, if anything, repaints the board
    // below -- same reasoning as `fetchAndAnimateEngineReply`'s own
    // ordering: ending the session first would let the very next repaint
    // rebuild the grid from whatever `state.server` still held before this
    // move, not from the resync's own answer. It still runs on every exit
    // from this block, so a superseded request's own session never leaves
    // `ui.animating` stuck (which would otherwise skip every later
    // repaint's own board rebuild forever).
    if (!model.isCurrent(token)) {
      endSession();
      return;
    }
    model.setThinking(false);
    if (e.stale) {
      // The position this move was for is gone. Not something the human player did:
      // put the truth on screen and say nothing.
      await resync();
      endSession();
      return;
    }
    model.setBusy(false);
    await handleApiError(e);
    endSession();
    return;
  }
  // The human player's own move is confirmed (the engine has not necessarily answered
  // yet -- that is `finishHumanMove`'s own next step); if his own sowing
  // animation is still running it simply finishes.
  await leg;
  if (!model.isCurrent(token)) {
    endSession();
    return;
  }
  await finishHumanMove(before, mover, res1, token);
}

/// Brings the page in line with a game whose engine is to move, however the
/// page came to know about it: a new game where the engine opens (the human
/// plays Black, or an external session whose rival is Black), a resumed game
/// with the engine to move, or a page reloaded while the engine was thinking.
/// None of those went through `doMove`, so nothing else would ever ask for
/// the engine's move, and the board would stay dead.
///
/// If the server is already searching (`state.thinkingKind === 'engineMove'`)
/// this only polls; if it is the engine's turn with nothing running (the page
/// died between the human's move and the request for the reply) it starts the
/// reply first. A hint left running by a reloaded page is abandoned so the
/// hint button works again. Call it after every load of server state that is
/// not the result of a move.
export async function followEngineTurn() {
  const s = state.server;
  if (!s || !s.hasGame || s.terminal) return;
  if (s.side === s.humanColor) {
    if (s.thinking) {
      try {
        await api.cancelThinking();
      } catch (e) {
        // Already finished by the time the cancel arrived: nothing to abandon.
        if (e.code !== 'no-search') throw e;
      }
      await api.awaitEngineMove();
      await resync();
    }
    return;
  }
  const before = state.board;
  const human = s.humanColor;
  const token = model.beginEngineWait();
  let res;
  try {
    res = s.thinkingKind === 'engineMove'
      ? await api.awaitEngineMove(model.setThinkingProgress)
      : await api.engineMove(s.ply, model.setThinkingProgress);
  } catch (e) {
    model.setThinking(false);
    if (!model.isCurrent(token)) {
      endSession();
      return;
    }
    if (!e.stale) {
      model.setBusy(false);
      await handleApiError(e);
    } else {
      await resync();
    }
    endSession();
    return;
  }
  model.setThinking(false);
  if (!model.isCurrent(token)) {
    endSession();
    return;
  }
  if (!res) {
    // The search ended without a move (cancelled from elsewhere): re-read.
    await resync();
    endSession();
    return;
  }
  await animateEngineReply(res, before, human, null, [], token);
}

async function onPitClick(moves) {
  if (state.ui.busy) return;
  let chosen = moves[0];
  if (moves.length > 1) {
    const acceptsTuzdik = moves.find((m) => !m.declines);
    const declines = moves.find((m) => m.declines);
    const answer = await openDialog({
      title: 'This move can create a tuzdik',
      body: 'You can keep the pit as a tuzdik, or decline it and simply capture.',
      actions: [
        { label: 'Accept the tuzdik', value: 'accept' },
        { label: 'Decline it', value: 'decline', kind: 'secondary' },
        { label: 'Cancel', value: null, kind: 'secondary' },
      ],
    });
    if (answer === null) return;
    chosen = answer === 'accept' ? acceptsTuzdik : declines;
  }
  await doMove(chosen.source, chosen.declines);
}

// ---- Archiving -------------------------------------------------------

/// Re-reads which games can be resumed: the list is built by the server and a
/// game saved (or an archive written) since the page loaded must be in it.
/// Best effort: the setup screen still works with the old list if this fails.
async function refreshSavedGames() {
  try {
    model.refreshResumableGames(await api.opponents());
  } catch (e) {
    // Nothing to do: the list is only a convenience.
  }
}

function suggestedGameName() {
  const s = state.server;
  const now = new Date();
  const pad = (n) => String(n).padStart(2, '0');
  const stamp = `${now.getFullYear()}${pad(now.getMonth() + 1)}${pad(now.getDate())}-${pad(now.getHours())}${pad(now.getMinutes())}`;
  const rival = (s && s.rivalFile) || (s && s.rivalLevel) || 'engine';
  return `${s ? s.ruleset : 'game'}-${rival}-${stamp}`;
}

/// Asks for a name with the page's own dialog and saves, or does nothing at
/// all if the human player says no: saving is a decision he makes explicitly, and the
/// server enforces the same rule (`Session::save_game` refuses to archive a
/// game that is not over).
async function offerSave() {
  const s = state.server;
  if (!s || !s.hasGame || !s.terminal || s.external) return;
  const name = await openDialog({
    title: 'Game over',
    body: 'You can save it as <date>_<name>.tkn in data/games/tk-play/ (the date is added for you), or leave it for later.',
    input: { placeholder: 'name for this game', value: suggestedGameName() },
    actions: [
      { label: 'Save game', withInput: true },
      { label: 'Not now', value: null, kind: 'secondary' },
    ],
    cancelValue: null,
  });
  if (name === null) return;
  if (!name.trim()) {
    model.showError('a name is needed to save the game');
    return;
  }
  const token = model.nextRequest();
  model.setBusy(true);
  try {
    const res = await api.saveGame(name.trim());
    model.showNotice(`Game saved to ${res.savedTkn}`);
    model.applyServerState(res.state, token);
    refreshSavedGames();
  } catch (e) {
    model.setBusy(false);
    await handleApiError(e);
  }
}

// ---- Wiring ----------------------------------------------------------

function wireSetupForm() {
  const field = (id, key, prop = 'value') =>
    $(id).addEventListener('change', (ev) => model.setSetupField(key, ev.target[prop]));

  $('f-ruleset').addEventListener('change', (ev) => model.setSetupRuleset(ev.target.value));
  $('f-level').addEventListener('change', (ev) => model.setSetupLevel(ev.target.value));
  $('f-file').addEventListener('change', (ev) => model.setSetupFile(ev.target.value));
  field('f-long-file', 'longFile');
  field('f-color', 'color');
  field('f-book', 'book');
  field('f-book-enable', 'bookEnabled', 'checked');
  field('f-movetime', 'movetimeMs');
  $('f-rival').addEventListener('input', (ev) => model.setSetupField('rival', ev.target.value));
  $('f-platform').addEventListener('input', (ev) => model.setSetupField('platform', ev.target.value));
  $('f-resume-tkn').addEventListener('change', (ev) => model.setSetupResumeStem(ev.target.value));
  document.querySelectorAll('input[name=f-resume-external]').forEach((r) => {
    r.addEventListener('change', () => model.setSetupResumeExternal(r.value === 'external'));
  });
  $('f-clock-base').addEventListener('input', (ev) => model.setSetupField('clockBaseMin', ev.target.value));
  $('f-clock-inc').addEventListener('input', (ev) => model.setSetupField('clockIncSec', ev.target.value));

  document.querySelectorAll('input[name=f-mode]').forEach((r) => {
    r.addEventListener('change', () => model.setSetupMode(r.value));
  });
  document.querySelectorAll('input[name=f-tc-mode]').forEach((r) => {
    r.addEventListener('change', () => model.setSetupField('tcMode', r.value));
  });

  $('f-submit').addEventListener('click', async () => {
    const f = state.ui.setup;
    if (f.mode === 'resume') {
      const form = model.resumeGameForm();
      if (!form) {
        model.showError(
          f.resumeStem
            ? 'the external rival and the platform are required'
            : 'choose which game to resume',
        );
        return;
      }
      model.setSubmitting(true);
      try {
        // A resumed game's own history is already on the board the moment
        // this answers, unlike a fresh game's empty start -- nothing here to
        // animate from either way, so it is treated exactly like the fresh
        // game's own opening reply below.
        model.applyNewGame(await api.resumeGame(form));
        followEngineTurn().catch((e) => model.showError(e.message || String(e)));
      } catch (e) {
        model.showError(e.message || String(e));
      } finally {
        model.setSubmitting(false);
      }
      return;
    }
    const form = model.newGameForm();
    if (!form) {
      model.showError('the external rival and the platform are required');
      return;
    }
    model.setSubmitting(true);
    try {
      // The very first move of a fresh game (the engine opening when the human player
      // plays Black) is not animated: there is no board on screen yet to
      // animate from, and building one just for this is not worth it for a
      // move the human player did not just make himself. Every later move is animated.
      model.applyNewGame(await api.newGame(form));
      followEngineTurn().catch((e) => model.showError(e.message || String(e)));
    } catch (e) {
      model.showError(e.message || String(e));
    } finally {
      model.setSubmitting(false);
    }
  });
}

// ---- The book explorer -----------------------------------------------

async function showBook(line) {
  model.setBookLine(line);
  try {
    model.setBookView(await api.book(state.book.name, line));
  } catch (e) {
    model.setBookError(e.message || String(e));
  }
}

function wireBookExplorer() {
  $('btn-book-open').addEventListener('click', () => {
    model.openBookExplorer(state.ui.setup.book);
    showBook([]);
  });
  $('btn-book-close').addEventListener('click', () => model.closeBookExplorer());
  // Playing a move walks one step further down the line; a crumb walks back
  // to that point. Either way the server is asked again -- the page keeps no
  // second copy of what the book says.
  on('bookPlay', (notation) => showBook([...state.book.line, notation]));
  on('bookGoto', (depth) => showBook(state.book.line.slice(0, depth)));
}

function wireDialog() {
  $('dialog-backdrop').addEventListener('mousedown', (ev) => {
    if (ev.target === $('dialog-backdrop')) cancelDialog();
  });
  $('dialog-input').addEventListener('keydown', (ev) => {
    if (ev.key === 'Enter') takePrimaryAction();
  });
  document.addEventListener('keydown', (ev) => {
    if (ev.key === 'Escape' && dialogIsOpen()) cancelDialog();
  });
}

function wireGameControls() {
  on('pit', onPitClick);
  $('anim-skip-overlay').addEventListener('click', skipAnimation);
  $('anim-hint').addEventListener('click', skipAnimation);

  /// Shared by the "Pista" button and "Pensar más" (Fase 7 Bloque 3): both
  /// resolve to the same `EngineMoveInfo`-shaped object
  /// (`api.hint`/`api.thinkMore`) and land in the very same model slot
  /// (`state.hint`) -- "pensar más" is not a separate result, it is a
  /// deeper look at the same one, and `h.resumed` (not the button that was
  /// clicked) is what actually says whether it continued the previous
  /// search or started fresh.
  async function runThinking(apiCall) {
    if (state.ui.busy) return;
    model.setBusy(true);
    model.setThinking(true);
    model.setHintPending(true);
    try {
      const h = await apiCall(model.setThinkingProgress);
      // `null` means the search was cancelled (`btn-thinking-cancel`, wired
      // below) before the engine answered -- nothing to show, and not an
      // error to report.
      if (h) {
        model.setHint(
          {
            notation: h.notation,
            scoreStones: h.scoreStones,
            nodes: h.nodes,
            depth: h.depth,
            timeMs: h.timeMs,
            policy: h.policy,
            resumed: h.resumed,
            ply: state.server.ply,
          },
          state.server.side,
          state.server.rivalLevel,
        );
      }
    } catch (e) {
      await handleApiError(e);
    } finally {
      model.setBusy(false);
      model.setThinking(false);
      model.setHintPending(false);
    }
  }

  $('btn-hint').addEventListener('click', () => runThinking(api.hint));

  // "Pensar más" (Fase 7 Bloque 3): built dynamically next to the hint
  // result it applies to (`view/analysis.js`'s own `renderAnalysis`), same
  // reason the cancel button below is built there instead of in
  // `index.html` -- nothing else on this page needs to react to it
  // (`bus.js`'s own doc comment).
  on('thinkMore', () => runThinking(api.thinkMore));

  // A search in flight can be abandoned (Fase 7 Bloque 1): the button only
  // exists while `state.ui.hintPending` is true (`view/analysis.js`'s own
  // `renderAnalysis`), built there rather than in `index.html` because
  // nothing else on this page needs to react to it -- same pattern as a pit
  // cell or a dialog action (`bus.js`'s own doc comment).
  on('cancelThinking', async () => {
    try {
      await api.cancelThinking();
    } catch (e) {
      // Nothing to abandon (the search had already finished by the time the
      // click landed) is not worth bothering the human player about; anything else
      // still is.
      if (e.code !== 'no-search') await handleApiError(e);
    }
  });

  $('btn-undo').addEventListener('click', async () => {
    if (model.undoDisabled()) return;
    const token = model.nextRequest();
    model.setBusy(true);
    try {
      // A hint still being thought about belongs to the position being
      // undone; the server abandons it, and so does the page.
      model.setHintPending(false);
      model.setThinking(false);
      model.applyUndone(await api.undo(), token);
    } catch (e) {
      model.setBusy(false);
      await handleApiError(e);
    }
  });

  // Looking back through the game: a click on a move of the list, the
  // arrows of the review bar, or the keyboard's own arrows. Reaching the
  // last move again is the same as leaving: that board is the live one.
  async function review(ply) {
    const s = state.server;
    if (!s || !s.hasGame || state.ui.animating) return;
    if (ply < 0 || ply >= s.history.length) {
      model.clearReview();
      return;
    }
    try {
      const board = await api.board(ply);
      // The game may have moved on while the board was on its way.
      if (state.server && state.server.ply === s.ply) model.setReview(ply, board);
    } catch (e) {
      await handleApiError(e);
    }
  }
  on('reviewPly', review);
  $('btn-review-prev').addEventListener('click', () => state.review && review(state.review.ply - 1));
  $('btn-review-next').addEventListener('click', () => state.review && review(state.review.ply + 1));
  $('btn-review-exit').addEventListener('click', () => model.clearReview());
  document.addEventListener('keydown', (ev) => {
    if (dialogIsOpen() || model.screen() !== 'game') return;
    const tag = (ev.target && ev.target.tagName) || '';
    if (tag === 'INPUT' || tag === 'SELECT' || tag === 'TEXTAREA') return;
    const len = state.server.history.length;
    const at = state.review ? state.review.ply : len;
    if (ev.key === 'ArrowLeft' && at > 0) review(at - 1);
    else if (ev.key === 'ArrowRight' && state.review) review(at + 1);
    else if (ev.key === 'Escape') model.clearReview();
  });

  $('btn-resign').addEventListener('click', async () => {
    if (state.ui.busy) return;
    const yes = await openDialog({
      title: 'Resign?',
      body: 'The game ends right now and is recorded as your resignation.',
      actions: [
        { label: 'Yes, resign', value: true, kind: 'danger' },
        { label: 'Keep playing', value: false, kind: 'secondary' },
      ],
      cancelValue: false,
    });
    if (!yes) return;
    const token = model.nextRequest();
    model.setBusy(true);
    try {
      model.applyServerState(await api.resign(), token);
    } catch (e) {
      model.setBusy(false);
      await handleApiError(e);
    }
  });

  $('btn-newgame').addEventListener('click', async () => {
    const s = state.server;
    // A game still in progress is abandoned by going back to the setup
    // screen: ask first, like resigning does.
    if (s && s.hasGame && !s.terminal) {
      const yes = await openDialog({
        title: 'Start a new game?',
        body: 'The game in progress will be abandoned and cannot be resumed unless you saved it.',
        actions: [
          { label: 'Yes, new game', value: true, kind: 'danger' },
          { label: 'Keep playing', value: false, kind: 'secondary' },
        ],
        cancelValue: false,
      });
      if (!yes) return;
    }
    model.applyServerState({ hasGame: false, ok: true }, model.nextRequest());
    refreshSavedGames();
  });

  // There is no "save" button any more: archiving is offered by the
  // end-of-game dialog and nothing else. Clicking the end banner asks again,
  // so answering "Not now" is not a one-way door.
  $('end-banner').addEventListener('click', () => {
    if (state.ui.busy) return;
    offerSave();
  });

  $('external-result').addEventListener('change', (ev) => model.setExternalResult(ev.target.value));

  $('btn-save-external').addEventListener('click', async () => {
    if (state.ui.busy || model.externalSaveDisabled()) return;
    const yes = await openDialog({
      title: 'Archive this external session?',
      body: 'The .md notebook and the .tkn will be saved, and the session will be closed.',
      actions: [
        { label: 'Archive and finish', value: true },
        { label: 'Cancel', value: false, kind: 'secondary' },
      ],
      cancelValue: false,
    });
    if (!yes) return;
    const token = model.nextRequest();
    model.setBusy(true);
    try {
      const res = await api.saveExternal(state.ui.externalResult, externalNameValue());
      model.showNotice(`Session saved to ${res.savedMd} (and ${res.savedTkn})`);
      model.applyServerState(res.state, token);
      refreshSavedGames();
    } catch (e) {
      model.setBusy(false);
      await handleApiError(e);
    }
  });
}

/// The end of an ordinary game offers to archive it, once, with the page's
/// own dialog -- saying no is a normal answer and leaves the end banner
/// there to ask again later. It is a reaction to the model reaching that
/// state, not something every handler has to remember to do.
function wireSaveOffer() {
  model.subscribe(() => {
    if (!model.shouldOfferSave()) return;
    model.markSaveOffered();
    window.setTimeout(offerSave, 150);
  });
}

export function init() {
  wireSetupForm();
  wireBookExplorer();
  wireDialog();
  wireGameControls();
  wireSaveOffer();
}
