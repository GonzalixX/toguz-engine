//! The controller: every gesture Gonza can make, and nothing else.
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

/// How long the board pauses on Gonza's own sowing when it took stones, so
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

/// Everything after the server has answered: replace the animation's guess
/// with the server's own midpoint, animate the engine's reply from *that*,
/// and apply the final state.
async function finishMove(before, mover, source, priorPly, res, token) {
  if (!res.afterHumanMove) {
    // No move was actually applied (a clock timeout): just show the truth.
    // The server's own state is applied *before* the animation session ends,
    // not after: `endSession` flips `ui.animating` to `false`, which is
    // exactly the flag that lets the next repaint rebuild the board grid
    // (`view.js`'s own `if (!state.ui.animating) renderBoard()`), so ending
    // the session first would let that rebuild run once against whatever
    // `state.server` still held from *before* this move -- stale data --
    // before a second repaint corrected it. Applying first removes the
    // stale rebuild instead of merely hoping the browser never paints
    // between the two.
    model.applyServerState(res, token);
    endSession();
    return;
  }
  const mid = boardFromMid(before.pitsPerSide, res.afterHumanMove);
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
  // The server's board at the midpoint, not the one the animation painted:
  // the animation stops one stone short and knows nothing about captures, so
  // this is where its guess stops being what is on screen.
  paintCounts(mid);

  const engineAlsoMoved = res.ply === priorPly + 2 && !!res.lastEngineMove;
  const humanNotation = res.history[res.history.length - (engineAlsoMoved ? 2 : 1)] || null;
  const humanGains = res.humanGains || [];

  if (engineAlsoMoved && humanGains.length > 0) {
    // Gonza's own move took stones off the board, and the engine's reply is
    // about to take the marker over. Show where they left from, on the board
    // as it stood right after his own sowing, and hold it for a beat -- this
    // is the one thing that happens on his turn that he cannot read off the
    // board afterwards, because by then the pits are empty and the reply has
    // been played on top. The beat costs nothing on the moves that took
    // nothing, and a click to skip skips it like everything else.
    model.setLastMove({ ...state.lastMove, notation: humanNotation, gains: humanGains });
    renderLastMove();
    if (!state.ui.skipRequested) {
      await new Promise((resolve) => { window.setTimeout(resolve, GAIN_BEAT_MS); });
    }
  }

  if (engineAlsoMoved) {
    const engineColor = mover === 'white' ? 'black' : 'white';
    const engineSource = parseSourcePit(res.lastEngineMove.notation);
    const path = sowingPath(mid, engineColor, engineSource);
    const trace = {
      mover: engineColor,
      source: engineSource,
      ...path,
      notation: res.lastEngineMove.notation,
      // Which pits gave stones is the server's answer, not a deduction: what
      // a tuzdik collected mid-sowing is invisible in the boards.
      gains: res.lastEngineMove.gains || [],
    };
    model.setLastMove(trace);
    await playLeg({ board: mid, mover: engineColor, source: engineSource, trace });
  } else if (state.lastMove) {
    // Gonza's own move is the last one on the board after all, so it keeps
    // the marker -- now with the notation and the gains the server
    // confirmed, which the optimistic trace could not know.
    model.setLastMove({ ...state.lastMove, notation: humanNotation, gains: humanGains });
  }
  // Same ordering as the two early returns above, and the one place it
  // actually mattered: `playLeg`'s own `complete()` never paints the
  // engine's true destination pit (by design -- it stops one stone short),
  // so between it resolving and this point the grid still shows the
  // mid-animation guess. Ending the session *before* applying `res` used to
  // let the very next repaint rebuild the whole board from whatever
  // `state.server` held before this move even started -- a full grid worth
  // of stale numbers -- for however long it took the following statement to
  // correct it. Applying first means the repaint `endSession` triggers is
  // already reading the right numbers the one time it actually runs.
  model.applyServerState(res, token);
  endSession();
}

async function doMove(source, decline) {
  if (state.ui.busy) return;
  const before = state.board;
  const mover = state.server.humanColor;
  const priorPly = state.server.ply;
  if (!before) return;

  // The whole point of the optimistic start: everything the animation needs
  // is arithmetic on the board already on screen, so it can begin on the
  // click instead of a second later, when the engine has finished thinking.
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

  let res;
  try {
    res = await api.move(source, decline, priorPly);
  } catch (e) {
    await leg;
    // `endSession` moves after whatever, if anything, repaints the board
    // below -- same reasoning as `finishMove`'s own ordering: ending the
    // session first would let the very next repaint rebuild the grid from
    // whatever `state.server` still held before this move, not from the
    // resync's own answer. It still runs on every exit from this block, so
    // a superseded request's own session never leaves `ui.animating` stuck
    // (which would otherwise skip every later repaint's own board rebuild
    // forever).
    if (!model.isCurrent(token)) {
      endSession();
      return;
    }
    model.setThinking(false);
    if (e.stale) {
      // The position this move was for is gone. Not something Gonza did:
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
  // The engine has answered; if his own sowing is still running it simply
  // finishes, and the page says the engine is done thinking meanwhile.
  model.setThinking(false);
  await leg;
  if (!model.isCurrent(token)) {
    endSession();
    return;
  }
  await finishMove(before, mover, source, priorPly, res, token);
}

async function onPitClick(moves) {
  if (state.ui.busy) return;
  let chosen = moves[0];
  if (moves.length > 1) {
    const acceptsTuzdik = moves.find((m) => !m.declines);
    const declines = moves.find((m) => m.declines);
    const answer = await openDialog({
      title: 'Esta jugada puede crear un tuzdik',
      body: 'Puedes quedarte el hoyo como tuzdik o declinarlo y capturar sin más.',
      actions: [
        { label: 'Aceptar el tuzdik', value: 'accept' },
        { label: 'Declinarlo', value: 'decline', kind: 'secondary' },
        { label: 'Cancelar', value: null, kind: 'secondary' },
      ],
    });
    if (answer === null) return;
    chosen = answer === 'accept' ? acceptsTuzdik : declines;
  }
  await doMove(chosen.source, chosen.declines);
}

// ---- Archiving -------------------------------------------------------

function suggestedGameName() {
  const s = state.server;
  const now = new Date();
  const pad = (n) => String(n).padStart(2, '0');
  const stamp = `${now.getFullYear()}${pad(now.getMonth() + 1)}${pad(now.getDate())}-${pad(now.getHours())}${pad(now.getMinutes())}`;
  const rival = (s && s.rivalFile) || (s && s.rivalLevel) || 'motor';
  return `${s ? s.ruleset : 'partida'}-${rival}-${stamp}`;
}

/// Asks for a name with the page's own dialog and saves, or does nothing at
/// all if Gonza says no: saving is a decision he makes explicitly, and the
/// server enforces the same rule (`Session::save_game` refuses to archive a
/// game that is not over).
async function offerSave() {
  const s = state.server;
  if (!s || !s.hasGame || !s.terminal || s.external) return;
  const name = await openDialog({
    title: 'Partida terminada',
    body: 'Puedes archivarla como .tkn con el nombre que quieras, o dejarlo para luego.',
    input: { placeholder: 'nombre para esta partida', value: suggestedGameName() },
    actions: [
      { label: 'Guardar partida', withInput: true },
      { label: 'Ahora no', value: null, kind: 'secondary' },
    ],
    cancelValue: null,
  });
  if (name === null) return;
  if (!name.trim()) {
    model.showError('hace falta un nombre para guardar la partida');
    return;
  }
  const token = model.nextRequest();
  model.setBusy(true);
  try {
    const res = await api.saveGame(name.trim());
    model.showNotice(`Partida guardada en ${res.savedTkn}`);
    model.applyServerState(res.state, token);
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
  field('f-file', 'file');
  field('f-color', 'color');
  field('f-book', 'book');
  field('f-book-enable', 'bookEnabled', 'checked');
  field('f-vary', 'varyOpenings', 'checked');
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
            ? 'faltan el rival externo o la plataforma'
            : 'elige qué partida reanudar',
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
      } catch (e) {
        model.showError(e.message || String(e));
      } finally {
        model.setSubmitting(false);
      }
      return;
    }
    const form = model.newGameForm();
    if (!form) {
      model.showError('faltan el rival externo o la plataforma');
      return;
    }
    model.setSubmitting(true);
    try {
      // The very first move of a fresh game (the engine opening when Gonza
      // plays Black) is not animated: there is no board on screen yet to
      // animate from, and building one just for this is not worth it for a
      // move Gonza did not just make himself. Every later move is animated.
      model.applyNewGame(await api.newGame(form));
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

  $('btn-hint').addEventListener('click', async () => {
    if (state.ui.busy) return;
    model.setBusy(true);
    model.setThinking(true);
    try {
      const h = (await api.hint()).hint;
      model.setHint(
        {
          notation: h.notation,
          scoreStones: h.scoreStones,
          nodes: h.nodes,
          depth: h.depth,
          timeMs: h.timeMs,
          ply: state.server.ply,
        },
        state.server.side,
        state.server.rivalLevel,
      );
    } catch (e) {
      await handleApiError(e);
    } finally {
      model.setBusy(false);
      model.setThinking(false);
    }
  });

  $('btn-resign').addEventListener('click', async () => {
    if (state.ui.busy) return;
    const yes = await openDialog({
      title: '¿Rendirte?',
      body: 'La partida terminará ahora mismo y se anotará como rendición tuya.',
      actions: [
        { label: 'Sí, me rindo', value: true, kind: 'danger' },
        { label: 'Seguir jugando', value: false, kind: 'secondary' },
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

  $('btn-newgame').addEventListener('click', () => {
    model.applyServerState({ hasGame: false, ok: true }, model.nextRequest());
  });

  // There is no "save" button any more: archiving is offered by the
  // end-of-game dialog and nothing else. Clicking the end banner asks again,
  // so answering "Ahora no" is not a one-way door.
  $('end-banner').addEventListener('click', () => {
    if (state.ui.busy) return;
    offerSave();
  });

  $('external-result').addEventListener('change', (ev) => model.setExternalResult(ev.target.value));

  $('btn-save-external').addEventListener('click', async () => {
    if (state.ui.busy || model.externalSaveDisabled()) return;
    const yes = await openDialog({
      title: '¿Archivar esta sesión externa?',
      body: 'Se guardará el cuaderno .md y el .tkn, y la sesión se dará por terminada.',
      actions: [
        { label: 'Archivar y terminar', value: true },
        { label: 'Cancelar', value: false, kind: 'secondary' },
      ],
      cancelValue: false,
    });
    if (!yes) return;
    const token = model.nextRequest();
    model.setBusy(true);
    try {
      const res = await api.saveExternal(state.ui.externalResult, externalNameValue());
      model.showNotice(`Sesión guardada en ${res.savedMd} (y ${res.savedTkn})`);
      model.applyServerState(res.state, token);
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
