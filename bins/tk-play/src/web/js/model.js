//! The model: one state object and the explicit transitions that may change
//! it.
//!
//! Nothing in this file touches the DOM -- it does not import an element, it
//! never calls `document`, and it would run unchanged outside a browser. The
//! authoritative truth of the game is *not* here either: rules, legality and
//! the end of a game all live in `tk-core` behind the server, and
//! `applyServerState` is the only door that truth comes through. What this
//! module owns is the page's own state: the last snapshot the server
//! confirmed, the board currently on screen, the evaluation and hint on
//! offer, the setup form, and the interface flags (busy, thinking,
//! animating, skip requested, which dialog is open).
//!
//! Every transition ends by notifying the subscribers, which is what makes
//! the page repaint. Views read `state`; only this module writes it.

import { boardFromState } from './board.js';

// =====================================================================
// REDES POR DEFECTO DEL PROYECTO -- cambia SOLO estas dos líneas cuando
// haya una campeona nueva. Es lo único que decide qué fichero aparece
// preseleccionado en el formulario de nueva partida.
const DEFAULT_NET = 'az-gen7';   // campeona de la Fase 5 (SPRT, +97,1 Elo sobre ab-nnue)
const DEFAULT_NNUE = 'nnue-v3';  // campeona de la Fase 4 (SPRT, +194,3 Elo sobre ab-classic)
// =====================================================================

const ERROR_MS = 6000;
const NOTICE_MS = 8000;

/// The whole state of the page, in one place.
///
/// `server` is the last authoritative snapshot; `board` is the board that is
/// actually on screen right now (it equals `server` except while an
/// animation is running, which is the animation's own business); everything
/// under `ui` is interface state that the server neither knows nor cares
/// about.
export const state = {
  discovery: null,
  server: null,
  board: null,
  /// `{ scoreStones, mover, level, fresh }`, or `null` when the engine has
  /// neither moved nor been asked for a hint yet.
  evaluation: null,
  /// The last hint, with the ply it belongs to, or `null`.
  hint: null,
  /// What the last move drawn on the board was, for the marker over it:
  /// `{ mover, source, points, dest, laps, notation, capturedInto }`, or
  /// `null` when nothing is known (a game in progress found on page load has
  /// no previous board to work it out from, and the page does not invent
  /// one).
  lastMove: null,
  /// The opening-book explorer's own state: which book, the line walked into
  /// it, and the server's answer for that position. A reference tool with no
  /// game behind it, so it lives beside the game rather than inside it.
  book: { name: '', line: [], view: null, error: null },
  ui: {
    /// Which of the three screens is showing. `'game'` is not a value here:
    /// whether a game is on is the server's business, not a preference (see
    /// `screen()`).
    screen: 'setup',
    busy: false,
    thinking: false,
    animating: false,
    skipRequested: false,
    saveOffered: false,
    error: null,
    notice: null,
    dialog: null,
    /// The new-game form is waiting for `/api/new` to answer.
    submitting: false,
    externalResult: 'unfinished',
    setup: {
      mode: 'normal',
      rival: '',
      platform: '',
      ruleset: '',
      color: 'white',
      level: 'classic',
      file: '',
      bookEnabled: false,
      book: '',
      varyOpenings: false,
      tcMode: 'movetime',
      movetimeMs: '1000',
      clockBaseMin: '5',
      clockIncSec: '3',
    },
  },
};

const subscribers = [];
let errorToken = 0;
let noticeToken = 0;

/// Every request that can change the game takes a ticket from here, and only
/// the newest ticket is allowed to paint.
///
/// The page now fires a request and starts animating at the same instant, so
/// for the first time two things are in flight at once and an answer can
/// arrive late, or twice. A late answer must not be able to overwrite a
/// newer truth, and asking each caller to remember that would be a bug
/// waiting to happen; so `applyServerState` simply refuses anything whose
/// ticket is no longer the current one.
let requestSeq = 0;

export function subscribe(fn) {
  subscribers.push(fn);
}

function notify() {
  for (const fn of subscribers) fn();
}

// ---- Derived values (pure functions of `state`) ----------------------

/// The board is always drawn with the side Gonza himself plays at the
/// bottom, so the two player cards read like any chess interface.
export function orientation() {
  const s = state.server;
  if (!s || !s.hasGame) return { bottom: 'white', top: 'black' };
  const bottom = s.external ? s.external.gonzaColor : s.humanColor;
  return { bottom, top: bottom === 'white' ? 'black' : 'white' };
}

export function hasGame() {
  return !!(state.server && state.server.hasGame);
}

/// Which screen the page is on. The book explorer wins when it is open --
/// it is a reference tool, and closing it puts back whatever was there.
export function screen() {
  if (state.ui.screen === 'book') return 'book';
  return hasGame() ? 'game' : 'setup';
}

export function pitsOf(color) {
  return color === 'white' ? state.server.whitePits : state.server.blackPits;
}

export function tuzdikAt(row, pit1) {
  const s = state.server;
  const idx = row === 'white' ? pit1 - 1 : s.pitsPerSide + pit1 - 1;
  return s.tuzdiks.find((t) => t.pit === idx);
}

export function legalMovesFor(pit1) {
  return state.server.legalMoves.filter((m) => m.source === pit1);
}

export function hintDisabled() {
  const s = state.server;
  if (state.ui.busy) return true;
  if (!s || !s.hasGame) return true;
  return s.terminal || s.side !== s.humanColor;
}

export function resignDisabled() {
  const s = state.server;
  if (state.ui.busy) return true;
  if (!s || !s.hasGame) return true;
  return !!s.external || s.terminal;
}

export function externalSaveDisabled() {
  const s = state.server;
  if (!s || !s.hasGame || !s.external) return true;
  return state.ui.busy || (!s.terminal && state.ui.externalResult === 'unfinished');
}

/// Whether the end-of-game archive dialog is owed to Gonza right now: an
/// ordinary game that has just ended and has not been offered yet.
export function shouldOfferSave() {
  const s = state.server;
  return !!(s && s.hasGame && s.terminal && !s.external && !state.ui.saveOffered);
}

/// Picks the result that matches how the game stands right now, so the
/// archive menu of an external session defaults to reality; Gonza can always
/// override it.
export function defaultExternalResult(s) {
  if (!s.terminal) return 'unfinished';
  if (s.winner === 'draw') return 'draw';
  return s.winner === s.external.gonzaColor ? 'win' : 'loss';
}

// Converts a mover-relative score into a White-relative proportion in
// [-1, 1]. For `net`/`net_tb` (the `az` agent) `scoreStones` is already
// an outcome estimate rescaled by the total stones in play to look like a
// margin (it is not one: its value head learns the game's result, not the
// margin -- ADR 0016's own addendum), so dividing back by `totalStones`
// recovers that estimate directly. For `classic`/`nnue`, `scoreStones` is
// a genuine expected stone margin; there is no measured stones-to-win-rate
// mapping for this project (unlike, say, a chess engine's own centipawn
// curve), so it is squashed with a fixed, approximate scale instead --
// picked so that a small material lead reads as a small tilt and a
// double-digit one reads as clearly won, not a precise calibration. Either
// way the bar is a proportion, never a stone count: the figure beside it
// says which of the two it is.
function normalizedAdvantageForWhite(scoreStones, mover, level, totalStones) {
  let value;
  if (level === 'net' || level === 'net_tb') {
    value = totalStones > 0 ? scoreStones / totalStones : 0;
  } else {
    value = Math.tanh(scoreStones / 12);
  }
  value = Math.max(-1, Math.min(1, value));
  return mover === 'white' ? value : -value;
}

/// Everything the evaluation reads as, in one place: the bar's fill, the
/// side it leans to and the figure beside it are three views of this one
/// derivation.
///
/// The figure is **always the same quantity**: how far towards winning, from
/// 0 to 100 %, for whichever side is ahead. It has to be, because what is
/// behind it is not the same thing for every rival -- the neural agent's
/// value head learns the game's *result*, the classic search estimates a
/// *stone margin* -- and a number that silently changes meaning with the
/// opponent would be worse than no number. The bar has always drawn that
/// single proportion; now the figure says the same thing, and exactly how it
/// was arrived at (including the classic search's stone margin to one
/// decimal) goes in `title`, where it is there when wanted and in the way
/// never.
///
/// The evaluation only ever reflects the position right after the engine
/// last moved, or a hint for the position right now: it does not exist in
/// between, and is marked obsolete (not silently presented as current) the
/// moment Gonza starts a move of his own, until the next engine move or hint
/// refreshes it.
export function evalPresentation() {
  const s = state.server;
  const ev = state.evaluation;
  if (!ev) {
    return {
      has: false,
      pct: 50,
      stale: false,
      head: '',
      num: '—',
      title: 'Sin evaluación todavía: pide una pista o deja que el motor mueva.',
    };
  }
  const totalStones = s && s.totalStones ? s.totalStones : 162;
  const whiteAdv = normalizedAdvantageForWhite(ev.scoreStones, ev.mover, ev.level, totalStones);
  const { bottom } = orientation();
  const bottomAdv = bottom === 'white' ? whiteAdv : -whiteAdv;
  const pct = Math.max(0, Math.min(100, Math.round((bottomAdv + 1) * 50)));
  const stale = !ev.fresh && !(s && s.terminal);
  const leader = whiteAdv >= 0 ? 'blancas' : 'negras';
  const magnitude = Math.round(Math.abs(whiteAdv) * 100);
  const byNet = ev.level === 'net' || ev.level === 'net_tb';

  let basis;
  if (byNet) {
    basis = `Resultado esperado por la red: ${magnitude} % a favor de las ${leader}.`;
  } else {
    // The stone margin is shown White-relative, like a chess engine's own
    // score: `scoreStones` is relative to whoever moved, so a black-to-move
    // score has to be negated or its sign would contradict the heading.
    const whiteStones = ev.mover === 'white' ? ev.scoreStones : -ev.scoreStones;
    const sign = whiteStones >= 0 ? '+' : '';
    basis = `Búsqueda clásica: ${magnitude} % a favor de las ${leader}`
      + ` (${sign}${whiteStones.toFixed(1)} piedras en la escala de las blancas).`;
  }
  return {
    has: true,
    pct,
    stale,
    head: `${leader} mejor`,
    num: `${magnitude} %`,
    title: stale ? `${basis} Obsoleta: es de antes de tu última jugada.` : basis,
  };
}

// ---- Derived values for the setup form -------------------------------

export function rulesetInfo(name) {
  return state.discovery ? state.discovery.rulesets.find((r) => r.name === name) : undefined;
}

// `az-gen7` must sort before `az-gen10`, which a plain string sort does
// not do: the menu is read by a human, so it is ordered like a human
// reads generation numbers.
function naturalSort(names) {
  return names.slice().sort((a, b) =>
    a.localeCompare(b, 'es', { numeric: true, sensitivity: 'base' }));
}

export function rulesetOptions() {
  if (!state.discovery) return [];
  return state.discovery.rulesets.map((r) => ({ value: r.name, label: r.name }));
}

export function levelOptions(rulesetName) {
  const rs = rulesetInfo(rulesetName);
  if (!rs) return [];
  const levels = [{ value: 'classic', label: 'Clásico (búsqueda alfa-beta)' }];
  if (rs.nnue.length > 0) levels.push({ value: 'nnue', label: 'NNUE' });
  if (rs.nets.length > 0) levels.push({ value: 'net', label: 'Red neuronal (Gumbel AlphaZero)' });
  if (rs.nets.length > 0 && rs.hasTablebase) {
    levels.push({ value: 'net_tb', label: 'Red neuronal + tablas de finales' });
  }
  return levels;
}

/// The file menu for a level: which files there are, which of them is the
/// project's champion, and the label on the menu. An empty `options` means
/// the whole row is hidden and no file is sent.
///
/// There is no explanatory line under the menu any more: the champion is
/// marked as such in the list and is what a fresh form already offers, so a
/// sentence saying so again told nobody anything.
export function fileSpec(rulesetName, level) {
  const rs = rulesetInfo(rulesetName);
  const empty = { options: [], files: [], champion: '', label: 'Fichero' };
  if (!rs) return empty;
  let files = [];
  let champion = '';
  let label = 'Fichero';
  if (level === 'nnue') {
    files = rs.nnue;
    champion = DEFAULT_NNUE;
    label = 'Red NNUE';
  } else if (level === 'net' || level === 'net_tb') {
    files = rs.nets;
    champion = DEFAULT_NET;
    label = 'Red neuronal';
  }
  if (files.length === 0) return empty;
  return {
    files,
    champion,
    label,
    options: naturalSort(files).map((f) => ({
      value: f,
      label: `${f}${f === champion ? ' — campeona' : ''}`,
    })),
  };
}

export function bookOptions() {
  if (!state.discovery) return [];
  return state.discovery.books.map((b) => ({ value: b, label: b }));
}

// The champion is what a fresh form offers; every other file stays one
// click away in the same list.
function defaultFileFor(rulesetName, level) {
  const spec = fileSpec(rulesetName, level);
  if (spec.files.length === 0) return '';
  return spec.files.indexOf(spec.champion) >= 0 ? spec.champion : spec.files[0];
}

// The strongest rival buildable for a rule set, in the same order the level
// menu itself offers them (weakest to strongest): the default the moment
// Gonza switches to an external anchor session (an ordinary game still
// defaults to 'classic', unchanged).
function strongestLevel(rulesetName) {
  const rs = rulesetInfo(rulesetName);
  if (!rs) return 'classic';
  let level = 'classic';
  if (rs.nets.length > 0) level = 'net';
  if (rs.nets.length > 0 && rs.hasTablebase) level = 'net_tb';
  return level;
}

/// The form as the API wants it, built from the model alone. `null` when a
/// required field of an external session is missing, so the controller can
/// say so without inspecting the form itself.
export function newGameForm() {
  const f = state.ui.setup;
  const external = f.mode === 'external';
  const form = {
    ruleset: f.ruleset,
    color: f.color,
    level: f.level,
    mode: external ? 'external' : 'normal',
  };
  if (external) {
    const rival = f.rival.trim();
    const platform = f.platform.trim();
    if (!rival || !platform) return null;
    form.rival = rival;
    form.platform = platform;
  }
  if (fileSpec(f.ruleset, f.level).options.length > 0) form.file = f.file;
  if (f.bookEnabled) {
    form.book = f.book;
    // Only ever sent when it was asked for: the default is what the book's
    // strength was measured with.
    if (f.varyOpenings) form.vary = 'true';
  }
  if (f.tcMode === 'clock') {
    form.tc = 'clock';
    form.base_ms = String(Number(f.clockBaseMin) * 60 * 1000);
    form.inc_ms = String(Number(f.clockIncSec) * 1000);
  } else {
    form.tc = 'movetime';
    form.movetime_ms = f.movetimeMs;
  }
  return form;
}

// ---- Transitions -----------------------------------------------------

export function setDiscovery(discovery) {
  state.discovery = discovery;
  const f = state.ui.setup;
  f.ruleset = discovery.rulesets.length > 0 ? discovery.rulesets[0].name : '';
  const levels = levelOptions(f.ruleset);
  f.level = levels.length > 0 ? levels[0].value : 'classic';
  f.file = defaultFileFor(f.ruleset, f.level);
  f.book = discovery.books.length > 0 ? discovery.books[0] : '';
  notify();
}

/// Takes the ticket for a request about to go out. Everything that can
/// change the game takes one, and hands it back to `applyServerState`.
export function nextRequest() {
  requestSeq += 1;
  return requestSeq;
}

export function isCurrent(token) {
  return token === requestSeq;
}

/// The one door the server's truth comes through. Everything the page shows
/// about the game itself is recomputed from `s` here, and the page stops
/// being busy: every action that changes the board ends in this call (and in
/// nothing else) to re-enable its buttons.
///
/// Two answers are refused rather than applied, and `false` comes back so
/// the caller knows to stop:
///
/// 1. one whose `token` is no longer the newest ticket -- a reply that lost
///    a race, or a duplicate of one already dealt with;
/// 2. one that would take the *same* game backwards in ply. Nothing that
///    happens on this page can un-play a move, so a snapshot older than what
///    is already on screen is stale by definition, whatever ticket it came
///    with. Starting a game goes through `applyNewGame`, which clears the
///    baseline first, so a fresh ply 0 is not mistaken for a rewind.
export function applyServerState(s, token) {
  if (token !== undefined && token !== requestSeq) return false;
  const prev = state.server;
  if (prev && prev.hasGame && s.hasGame && s.ply < prev.ply) return false;
  state.server = s;
  if (!s.hasGame) {
    state.board = null;
    state.evaluation = null;
    state.hint = null;
    state.lastMove = null;
    state.ui.saveOffered = false;
  } else {
    state.board = boardFromState(s);
    if (s.lastEngineMove) {
      state.evaluation = {
        scoreStones: s.lastEngineMove.scoreStones,
        mover: s.side === 'white' ? 'black' : 'white',
        level: s.rivalLevel,
        fresh: true,
      };
    }
    state.ui.externalResult = s.external ? defaultExternalResult(s) : 'unfinished';
  }
  // Recomputes every button's enabled state from this fresh snapshot: every
  // handler that ends here relies on it instead of touching buttons itself.
  state.ui.busy = false;
  notify();
  return true;
}

/// A game that has just been started from the setup form: the evaluation,
/// the hint, the last-move marker and the save offer all belong to the game
/// that is over, not to this one. Clearing `server` first is what tells
/// `applyServerState` that a ply going back to 0 is a new game and not a
/// stale answer.
export function applyNewGame(s) {
  state.server = null;
  state.evaluation = null;
  state.hint = null;
  state.lastMove = null;
  state.ui.saveOffered = false;
  applyServerState(s);
}

/// The end-of-game archive dialog has been offered (or, at boot, is
/// deliberately not going to be: a game already over when the page loads has
/// not just ended under Gonza's nose). Bookkeeping with nothing on screen
/// behind it, so it does not repaint.
export function markSaveOffered() {
  state.ui.saveOffered = true;
}

// ---- The book explorer -----------------------------------------------

export function openBookExplorer(name) {
  state.ui.screen = 'book';
  state.book = { name, line: [], view: null, error: null };
  notify();
}

export function closeBookExplorer() {
  state.ui.screen = 'setup';
  notify();
}

/// The line about to be asked for. Set before the request so the screen
/// shows where it is going, not where it was.
export function setBookLine(line) {
  state.book.line = line;
  state.book.view = null;
  state.book.error = null;
  notify();
}

export function setBookView(view) {
  state.book.view = view;
  state.book.line = view.line;
  state.book.error = null;
  notify();
}

export function setBookError(message) {
  state.book.view = null;
  state.book.error = message;
  notify();
}

export function setSubmitting(on) {
  state.ui.submitting = on;
  notify();
}

export function setBusy(on) {
  state.ui.busy = on;
  notify();
}

export function setThinking(on) {
  state.ui.thinking = on;
  notify();
}

/// Gonza has just committed a move. One transition, because it is one event:
/// the page goes busy, the engine is about to think, the animation of his
/// own sowing starts *now* (in parallel with the request, not after it), the
/// move it is going to draw is the one given, and whatever evaluation was on
/// screen is about a position that no longer exists.
///
/// Doing it in one go is not tidiness: each transition repaints the page, and
/// this one is on the path between the click and the first frame.
///
/// Returns the ticket this move's answer will have to show to be allowed to
/// paint anything.
export function beginMove(trace) {
  const token = nextRequest();
  state.ui.busy = true;
  state.ui.thinking = true;
  state.ui.animating = true;
  state.ui.skipRequested = false;
  state.lastMove = trace;
  if (state.evaluation) state.evaluation.fresh = false;
  notify();
  return token;
}

/// The move now drawn on the board, as a trace the marker can be built from
/// (see `board.js::sowingPath`). Set optimistically the instant Gonza clicks
/// -- the path of a sowing is arithmetic, not a rule -- and replaced by the
/// confirmed one, notation and capture included, as soon as the server
/// answers.
export function setLastMove(trace) {
  state.lastMove = trace;
  notify();
}

export function setHint(hint, mover, level) {
  state.hint = hint;
  state.evaluation = {
    scoreStones: hint.scoreStones,
    mover,
    level,
    fresh: true,
  };
  notify();
}

export function endAnimation() {
  state.ui.animating = false;
  notify();
}

/// A click during an animation skips the whole reply, not just the leg that
/// happened to be running: a move animates Gonza's own sowing and then the
/// engine's, and being asked twice to skip the same move would be silly.
export function requestSkip() {
  state.ui.skipRequested = true;
  notify();
}

export function showError(message) {
  state.ui.error = message;
  errorToken += 1;
  const token = errorToken;
  window.setTimeout(() => {
    if (token !== errorToken) return;
    state.ui.error = null;
    notify();
  }, ERROR_MS);
  notify();
}

export function showNotice(message) {
  state.ui.notice = message;
  noticeToken += 1;
  const token = noticeToken;
  window.setTimeout(() => {
    if (token !== noticeToken) return;
    state.ui.notice = null;
    notify();
  }, NOTICE_MS);
  notify();
}

/// The description of the modal on screen, or `null`. Only data: who is
/// waiting for the answer is the dialog controller's business, not the
/// model's.
export function setDialog(spec) {
  state.ui.dialog = spec;
  notify();
}

export function setExternalResult(value) {
  state.ui.externalResult = value;
  notify();
}

/// A plain setup field (mode, colour, time control, text inputs). The three
/// fields with consequences of their own have their own transitions below.
export function setSetupField(key, value) {
  state.ui.setup[key] = value;
  notify();
}

export function setSetupRuleset(name) {
  const f = state.ui.setup;
  f.ruleset = name;
  // The level menu is rebuilt for the new rule set and, as before, starts
  // again from its first (weakest) entry.
  const levels = levelOptions(name);
  f.level = levels.length > 0 ? levels[0].value : 'classic';
  f.file = defaultFileFor(name, f.level);
  notify();
}

export function setSetupLevel(level) {
  const f = state.ui.setup;
  f.level = level;
  f.file = defaultFileFor(f.ruleset, level);
  notify();
}

export function setSetupMode(mode) {
  const f = state.ui.setup;
  f.mode = mode;
  if (mode === 'external') {
    f.level = strongestLevel(f.ruleset);
    f.file = defaultFileFor(f.ruleset, f.level);
  }
  notify();
}
