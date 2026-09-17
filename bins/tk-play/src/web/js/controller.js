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

import { api, handleApiError } from './api.js';
import * as model from './model.js';
import { state } from './model.js';
import { on } from './bus.js';
import { $ } from './dom.js';
import { boardFromMid, parseSourcePit } from './board.js';
import { animateSowings, skipAnimation } from './animation.js';
import { openDialog, cancelDialog, dialogIsOpen, takePrimaryAction } from './dialogs.js';
import { externalNameValue } from './view/external.js';

// ---- Playing a move --------------------------------------------------

/// Animates Gonza's own move, then the engine's reply if the server made one
/// for this exact request (compared by ply count, not just by whether
/// `lastEngineMove` is present -- that field keeps its last value once set,
/// so it can be stale, e.g. when Gonza's own move ended the game).
function applyMoveResult(prevBoard, moverColor, sourcePit1, priorPly, res) {
  model.clearSkip();
  if (!prevBoard || !res.afterHumanMove) {
    // No known previous board (should not happen once a game is showing), or
    // no move was actually applied (a clock timeout): just show the truth.
    model.applyServerState(res);
    return;
  }
  const legs = [{ board: prevBoard, mover: moverColor, source: sourcePit1 }];
  if (res.ply === priorPly + 2 && res.lastEngineMove) {
    legs.push({
      board: boardFromMid(prevBoard.pitsPerSide, res.afterHumanMove),
      mover: moverColor === 'white' ? 'black' : 'white',
      source: parseSourcePit(res.lastEngineMove.notation),
    });
  }
  animateSowings(legs, () => model.applyServerState(res));
}

async function doMove(source, decline) {
  if (state.ui.busy) return;
  const prevBoard = state.board;
  const moverColor = state.server.humanColor;
  const priorPly = state.server.ply;
  model.beginMove();
  try {
    const res = await api.move(source, decline);
    model.setThinking(false);
    applyMoveResult(prevBoard, moverColor, source, priorPly, res);
  } catch (e) {
    model.setThinking(false);
    model.setBusy(false);
    await handleApiError(e);
  }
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
  model.setBusy(true);
  try {
    const res = await api.saveGame(name.trim());
    model.showNotice(`Partida guardada en ${res.savedTkn}`);
    model.applyServerState(res.state);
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
  field('f-movetime', 'movetimeMs');
  $('f-rival').addEventListener('input', (ev) => model.setSetupField('rival', ev.target.value));
  $('f-platform').addEventListener('input', (ev) => model.setSetupField('platform', ev.target.value));
  $('f-clock-base').addEventListener('input', (ev) => model.setSetupField('clockBaseMin', ev.target.value));
  $('f-clock-inc').addEventListener('input', (ev) => model.setSetupField('clockIncSec', ev.target.value));

  document.querySelectorAll('input[name=f-mode]').forEach((r) => {
    r.addEventListener('change', () => model.setSetupMode(r.value));
  });
  document.querySelectorAll('input[name=f-tc-mode]').forEach((r) => {
    r.addEventListener('change', () => model.setSetupField('tcMode', r.value));
  });

  $('f-submit').addEventListener('click', async () => {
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
    model.setBusy(true);
    try {
      model.applyServerState(await api.resign());
    } catch (e) {
      model.setBusy(false);
      await handleApiError(e);
    }
  });

  $('btn-newgame').addEventListener('click', () => {
    model.applyServerState({ hasGame: false, ok: true });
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
    model.setBusy(true);
    try {
      const res = await api.saveExternal(state.ui.externalResult, externalNameValue());
      model.showNotice(`Sesión guardada en ${res.savedMd} (y ${res.savedTkn})`);
      model.applyServerState(res.state);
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
  wireDialog();
  wireGameControls();
  wireSaveOffer();
}
