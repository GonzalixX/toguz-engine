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
// THE PROJECT'S DEFAULT NETWORKS -- change ONLY these lines when
// there is a new champion. They alone decide which file is
// preselected in the new-game form.
const DEFAULT_NET = 'fb311c-gen20'; // current champion (experiments/ELO.md)
const DEFAULT_LONG_NET = 'fb36-res3'; // its long-control partner (ADR 0016, 2026-10-16)
const DEFAULT_NNUE = 'nnue-v3';  // NNUE champion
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
  /// A past position being looked at from the move list: `{ ply, board }`,
  /// `board` shaped like the server's own (`whitePits`, `blackPits`,
  /// `whiteKazan`, `blackKazan`, `tuzdiks`), or `null` while showing the
  /// game as it stands. Only ever on screen, never played from.
  review: null,
  /// What the last move drawn on the board was, for the marker over it:
  /// `{ mover, source, points, dest, laps, notation, gains }`, or
  /// `null` when nothing is known (a game in progress found on page load has
  /// no previous board to work it out from, and the page does not invent
  /// one).
  lastMove: null,
  /// The anchor a live, ticking clock display is computed from (see
  /// `liveClockMs`): `{ ms: {white, black}, at, side }`, the last `clockMs`
  /// the server actually reported, when it reported it
  /// (`performance.now()`), and whose turn it was at that moment -- only
  /// that side's own figure keeps counting down between server answers, the
  /// other one stays exactly what the server last said. `null` whenever
  /// there is no game or no clock (`server.clockMs` is `null`).
  clockSync: null,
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
    /// Live progress reported while `thinking` is true (Fase 7 Bloque 1):
    /// `{depth, nodes, scoreStones, pv}`, every field nullable -- a search
    /// still in flight may not have reported anything at all yet (`az`'s
    /// `NetFile` path never does until Bloque 2 gives `search_gumbel` a
    /// progress hook of its own). `null` whenever nothing is running.
    thinkingProgress: null,
    /// Whether the search currently in flight is a `/api/hint` request
    /// specifically, as opposed to the engine thinking about its own real
    /// move (`beginMove`'s own `thinking`, spanning both halves of a human
    /// move -- see that transition's own doc comment). Only a hint offers a
    /// "cancelar" affordance (Fase 7 Bloque 1): abandoning the engine's own
    /// move would leave the game without one, which is not what the actual
    /// motivating case (idle time on a saturated evaluation) is about.
    hintPending: false,
    animating: false,
    skipRequested: false,
    saveOffered: false,
    error: null,
    notice: null,
    dialog: null,
    /// The new-game form is waiting for `/api/new` (or `/api/resume`) to
    /// answer.
    submitting: false,
    externalResult: 'unfinished',
    /// Whether the "less than 30 seconds left" notice has already been shown
    /// for the human player's own clock in the game currently on screen -- so it fires
    /// once per dip below the threshold, not on every tick while it stays
    /// there. Reset whenever a game starts (`applyNewGame`).
    lowTimeWarned: false,
    setup: {
      /// `'normal'` (play against our own engine), `'external'` (relay a
      /// real game played elsewhere) or `'resume'` (continue a saved
      /// `.tkn`).
      mode: 'normal',
      rival: '',
      platform: '',
      /// File stem of the saved game chosen in `mode: 'resume'` (one of
      /// `state.discovery.resumableGames`).
      resumeStem: '',
      /// Only meaningful when `mode === 'resume'`: whether the resumed
      /// session continues as an ordinary game or an external one (its own
      /// choice, independent of `mode === 'external'`, which only ever
      /// applies to a *fresh* game -- `docs/plans/fase-7.md`'s task for this
      /// file). Preselected from the chosen game's own `externalHint`
      /// ([`syncToResumedGame`]) when the hint is `recorded`; left `false`
      /// otherwise, since an unrecorded hint is only a guess, not a fact
      /// safe enough to silently switch the mode on.
      resumeExternal: false,
      /// Whether `rival`/`platform` above came from the resumed game's own
      /// recorded `externalHint` (`true`), only a guessed `rival` (`false`,
      /// `platform` always blank then), or nothing at all (`false`, both
      /// blank) -- what `view/setup.js` shows its "no se pudo recuperar del
      /// fichero" note from. Always `false` outside `mode: 'resume'`.
      resumeHintRecorded: false,
      ruleset: '',
      color: 'white',
      level: 'net',
      file: '',
      /// Network for moves with a budget of 1 s or more; `''` is none.
      longFile: '',
      bookEnabled: false,
      book: '',
      /// `'none'` (the default: no clock for the human player at all, see
      /// `newGameForm`'s own doc comment), `'movetime'` or `'clock'`.
      tcMode: 'none',
      movetimeMs: '1000',
      clockBaseMin: '20',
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

/// The board is always drawn with the side the human player himself plays at the
/// bottom, so the two player cards read like any chess interface.
export function orientation() {
  const s = state.server;
  if (!s || !s.hasGame) return { bottom: 'white', top: 'black' };
  const bottom = s.external ? s.external.humanColor : s.humanColor;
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

/// The board the grid draws: the reviewed past position, if there is one,
/// otherwise the game as the server last confirmed it.
export function shownBoard() {
  return state.review ? state.review.board : state.server;
}

export function reviewing() {
  return state.review !== null;
}

export function pitsOf(color) {
  const b = shownBoard();
  return color === 'white' ? b.whitePits : b.blackPits;
}

export function kazanOf(color) {
  const b = shownBoard();
  return color === 'white' ? b.whiteKazan : b.blackKazan;
}

/// Stones in a kazan that win the game outright: more than half of every
/// stone in play (`Ruleset::win_threshold`, 82 of 162 in the full game).
export function winThreshold() {
  const total = state.server && state.server.totalStones ? state.server.totalStones : 162;
  return Math.floor(total / 2) + 1;
}

export function tuzdikAt(row, pit1) {
  const idx = row === 'white' ? pit1 - 1 : state.server.pitsPerSide + pit1 - 1;
  return shownBoard().tuzdiks.find((t) => t.pit === idx);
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

/// Undo is a practice aid: no clock (time spent cannot be handed back), no
/// external session (that move happened elsewhere), no resignation or flag
/// fall to take back, and the human player must have moved at least once.
export function undoDisabled() {
  const s = state.server;
  if (state.ui.busy || state.ui.thinking && !state.ui.hintPending) return true;
  if (!s || !s.hasGame || s.external || s.clockMs) return true;
  if (s.terminal && (s.termination === 'resign' || s.termination === 'timeout')) return true;
  const enginesOpening = s.humanColor === 'black' ? 1 : 0;
  return s.history.length <= enginesOpening;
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

/// Whether the end-of-game archive dialog is owed to the human player right now: an
/// ordinary game that has just ended and has not been offered yet.
export function shouldOfferSave() {
  const s = state.server;
  return !!(s && s.hasGame && s.terminal && !s.external && !state.ui.saveOffered);
}

/// Picks the result that matches how the game stands right now, so the
/// archive menu of an external session defaults to reality; the human player can always
/// override it.
export function defaultExternalResult(s) {
  if (!s.terminal) return 'unfinished';
  if (s.winner === 'draw') return 'draw';
  return s.winner === s.external.humanColor ? 'win' : 'loss';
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
/// moment the human player starts a move of his own, until the next engine move or hint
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
      title: 'No evaluation yet: ask for a hint or let the engine move.',
    };
  }
  const totalStones = s && s.totalStones ? s.totalStones : 162;
  const whiteAdv = normalizedAdvantageForWhite(ev.scoreStones, ev.mover, ev.level, totalStones);
  const { bottom } = orientation();
  const bottomAdv = bottom === 'white' ? whiteAdv : -whiteAdv;
  const pct = Math.max(0, Math.min(100, Math.round((bottomAdv + 1) * 50)));
  const stale = !ev.fresh && !(s && s.terminal);
  const leader = whiteAdv >= 0 ? 'White' : 'Black';
  const magnitude = Math.round(Math.abs(whiteAdv) * 100);
  const byNet = ev.level === 'net' || ev.level === 'net_tb';

  let basis;
  if (byNet) {
    basis = `Result expected by the network: ${magnitude} % in favour of ${leader}.`;
  } else {
    // The stone margin is shown White-relative, like a chess engine's own
    // score: `scoreStones` is relative to whoever moved, so a black-to-move
    // score has to be negated or its sign would contradict the heading.
    const whiteStones = ev.mover === 'white' ? ev.scoreStones : -ev.scoreStones;
    const sign = whiteStones >= 0 ? '+' : '';
    basis = `Classical search: ${magnitude} % in favour of ${leader}`
      + ` (${sign}${whiteStones.toFixed(1)} stones on White's scale).`;
  }
  return {
    has: true,
    pct,
    stale,
    head: `${leader} better`,
    num: `${magnitude} %`,
    title: stale ? `${basis} Out of date: it predates your last move.` : basis,
  };
}

/// A hint's own score in words, on the very scale the bar uses
/// (`normalizedAdvantageForWhite`), from the point of view of the player who
/// asked for it -- the raw `scoreStones` of a neural rival is an outcome
/// estimate times the stones in play, and printing it as "valor -101.46"
/// read as a stone count that does not exist.
export function hintValueText(hint) {
  const s = state.server;
  const totalStones = s && s.totalStones ? s.totalStones : 162;
  const level = s ? s.rivalLevel : 'classic';
  const adv = normalizedAdvantageForWhite(hint.scoreStones, 'white', level, totalStones);
  const pct = Math.round(Math.abs(adv) * 100);
  if (pct === 0) return 'equal position';
  const who = adv > 0 ? 'for you' : 'for the rival';
  const byNet = level === 'net' || level === 'net_tb';
  const stones = byNet ? '' : ` (${adv > 0 ? '+' : '−'}${Math.abs(hint.scoreStones).toFixed(1)} stones)`;
  return `${pct} % ${who}${stones}`;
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
    a.localeCompare(b, 'en', { numeric: true, sensitivity: 'base' }));
}

export function rulesetOptions() {
  if (!state.discovery) return [];
  return state.discovery.rulesets.map((r) => ({ value: r.name, label: `${r.name} — ${rulesetStrength(r)}` }));
}

/// What kind of rival a rule set can offer, said in the menu itself: every
/// rule set has the classic search, but only the ones with a trained network
/// have the strong engine (ADR 0021 D6: training targets `kazakh` only).
function rulesetStrength(r) {
  if (r.nets.length > 0) return r.hasTablebase ? 'strong AI (network + endgame tablebases)' : 'strong AI (neural network)';
  if (r.nnue.length > 0) return 'medium AI (NNUE)';
  return 'classical AI only, no trained network';
}

/// The line under the rule-set menu: a warning only when the chosen rule set
/// has no trained network, since that is what decides how strong the rival
/// can be.
export function rulesetNote(name) {
  const r = rulesetInfo(name);
  if (!r || r.nets.length > 0) return '';
  return 'This ruleset has no trained network: you will play the classical (alpha-beta) engine, which is much weaker. The strong AI only exists for kazakh.';
}

export function levelOptions(rulesetName) {
  const rs = rulesetInfo(rulesetName);
  if (!rs) return [];
  const levels = [{ value: 'classic', label: 'Classical (alpha-beta search)' }];
  if (rs.nnue.length > 0) levels.push({ value: 'nnue', label: 'NNUE' });
  if (rs.nets.length > 0) levels.push({ value: 'net', label: 'Neural network (Gumbel AlphaZero)' });
  if (rs.nets.length > 0 && rs.hasTablebase) {
    levels.push({ value: 'net_tb', label: 'Neural network + endgame tablebases' });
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
  const empty = { options: [], files: [], champion: '', label: 'File' };
  if (!rs) return empty;
  let files = [];
  let champion = '';
  let label = 'File';
  if (level === 'nnue') {
    files = rs.nnue;
    champion = DEFAULT_NNUE;
    label = 'NNUE network';
  } else if (level === 'net' || level === 'net_tb') {
    files = rs.nets;
    champion = DEFAULT_NET;
    label = 'Neural network';
  }
  if (files.length === 0) return empty;
  return {
    files,
    champion,
    label,
    options: naturalSort(files).map((f) => ({
      value: f,
      label: `${f}${f === champion ? ' — champion' : ''}`,
    })),
  };
}

/// Whether `level` loads a network, hence may be paired with a long-control one.
export function usesLongNet(level) {
  return level === 'net' || level === 'net_tb';
}

/// The long-control network menu: the detected networks plus "none".
export function longNetOptions(rulesetName, level) {
  if (!usesLongNet(level)) return [];
  const spec = fileSpec(rulesetName, level);
  if (spec.files.length === 0) return [];
  return [
    { value: '', label: 'none' },
    ...naturalSort(spec.files).map((f) => ({ value: f, label: f })),
  ];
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

// The engine's own pairing: the long-control network is preselected only
// next to the champion, and only when it was detected.
function defaultLongFor(rulesetName, level, file) {
  if (!usesLongNet(level) || file !== DEFAULT_NET) return '';
  return fileSpec(rulesetName, level).files.indexOf(DEFAULT_LONG_NET) >= 0 ? DEFAULT_LONG_NET : '';
}

// Resets the network choices of `f` to the defaults for its ruleset/level.
function selectDefaultFiles(f) {
  f.file = defaultFileFor(f.ruleset, f.level);
  f.longFile = defaultLongFor(f.ruleset, f.level, f.file);
}

// The strongest rival buildable for a rule set, in the same order the level
// menu itself offers them (weakest to strongest): the default of every
// fresh form, ordinary game or external session alike.
function strongestLevel(rulesetName) {
  const rs = rulesetInfo(rulesetName);
  if (!rs) return 'classic';
  let level = 'classic';
  if (rs.nets.length > 0) level = 'net';
  if (rs.nets.length > 0 && rs.hasTablebase) level = 'net_tb';
  return level;
}

/// Fills in `form`'s own `tc`/`movetime_ms`/`base_ms`/`inc_ms` fields from
/// the setup form's three-way time-control choice, shared by
/// [`newGameForm`] and [`resumeGameForm`] since both send the very same
/// fields to the very same server-side parser (`api::parse_tc`).
///
/// `'none'` -- the default, "no limit" -- still sends `movetime_ms`: the
/// engine always needs a per-move budget to answer at all, only the human player's own
/// clock stops existing under this mode
/// (`session::NewGameRequest::no_human_clock`'s own doc comment).
function fillTcFields(form, f) {
  if (f.tcMode === 'clock') {
    form.tc = 'clock';
    form.base_ms = String(Math.round(Number(f.clockBaseMin) * 60 * 1000));
    form.inc_ms = String(Math.round(Number(f.clockIncSec) * 1000));
  } else {
    form.tc = f.tcMode === 'none' ? 'none' : 'movetime';
    form.movetime_ms = f.movetimeMs;
  }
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
  if (usesLongNet(f.level) && f.longFile) form.long_file = f.longFile;
  if (f.bookEnabled) {
    form.book = f.book;
  }
  fillTcFields(form, f);
  return form;
}

/// The form `/api/resume` wants, built from the model alone. `null` when no
/// saved game is actually selected (an empty menu, or none chosen yet), so
/// the controller can say so without inspecting the form itself -- the same
/// contract [`newGameForm`] follows for a missing external rival/platform.
///
/// Unlike [`newGameForm`], there is no `ruleset` field at all: the saved
/// file's own header decides it, and `f.ruleset` is already kept in sync
/// with whichever saved game is selected ([`setSetupResumeStem`],
/// [`setSetupMode`]) purely so the level/file/book menus below it show the
/// right options -- it is never sent.
///
/// `mode`/`rival`/`platform` mirror [`newGameForm`]'s own external fields,
/// driven by `f.resumeExternal` instead of `f.mode` (which is `'resume'`
/// here, not `'normal'`/`'external'` -- `docs/plans/fase-7.md`'s task for
/// this file): `null` when `f.resumeExternal` is set but `rival`/`platform`
/// are blank, the same missing-field contract [`newGameForm`] follows.
export function resumeGameForm() {
  const f = state.ui.setup;
  if (!f.resumeStem) return null;
  const form = {
    tkn: f.resumeStem,
    color: f.color,
    level: f.level,
    mode: f.resumeExternal ? 'external' : 'normal',
  };
  if (f.resumeExternal) {
    const rival = f.rival.trim();
    const platform = f.platform.trim();
    if (!rival || !platform) return null;
    form.rival = rival;
    form.platform = platform;
  }
  if (fileSpec(f.ruleset, f.level).options.length > 0) form.file = f.file;
  if (usesLongNet(f.level) && f.longFile) form.long_file = f.longFile;
  if (f.bookEnabled) {
    form.book = f.book;
  }
  fillTcFields(form, f);
  return form;
}

// ---- Transitions -----------------------------------------------------

export function setDiscovery(discovery) {
  state.discovery = discovery;
  const f = state.ui.setup;
  f.ruleset = discovery.rulesets.length > 0 ? discovery.rulesets[0].name : '';
  f.level = strongestLevel(f.ruleset);
  selectDefaultFiles(f);
  f.book = discovery.books.length > 0 ? discovery.books[0] : '';
  notify();
}

/// Replaces only the list of saved games in the catalogue (a fresh
/// `/api/opponents` answer), leaving the setup form's choices alone: games
/// saved during this run show up in "Resume" without resetting the form.
export function refreshResumableGames(discovery) {
  if (!state.discovery) return;
  state.discovery.resumableGames = discovery.resumableGames || [];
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
  // Any answer from the server is about the game as it stands now: looking
  // back at an old position ends with it.
  state.review = null;
  if (!s.hasGame) {
    state.board = null;
    state.evaluation = null;
    state.hint = null;
    state.lastMove = null;
    state.ui.saveOffered = false;
    state.clockSync = null;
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
    // The anchor a ticking display counts down from between now and the next
    // server answer -- re-anchored on every one, so drift never accumulates
    // beyond a single move.
    state.clockSync = s.clockMs
      ? { ms: s.clockMs, at: performance.now(), side: s.side }
      : null;
  }
  // Recomputes every button's enabled state from this fresh snapshot: every
  // handler that ends here relies on it instead of touching buttons itself.
  state.ui.busy = false;
  notify();
  return true;
}

/// The game after an undo: a ply going *back* is exactly what
/// `applyServerState` rejects as a stale answer, so the previous snapshot is
/// dropped first, and the evaluation, hint and last-move marker go with it --
/// they described a position that is no longer on the board.
export function applyUndone(s, token) {
  if (token !== undefined && token !== requestSeq) return;
  state.server = null;
  state.evaluation = null;
  state.hint = null;
  state.lastMove = null;
  state.ui.saveOffered = false;
  applyServerState(s);
}

export function setReview(ply, board) {
  state.review = { ply, board };
  notify();
}

export function clearReview() {
  if (!state.review) return;
  state.review = null;
  notify();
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
  state.ui.lowTimeWarned = false;
  applyServerState(s);
}

// ---- The live, ticking clock -------------------------------------------

/// The clock figures to show *right now*, one tick's worth of extrapolation
/// past the last server answer: the side to move when that answer arrived
/// keeps counting down by real elapsed time (`performance.now()`, immune to
/// the system clock being adjusted mid-game); the other side's figure is
/// exactly what the server said, unchanged, because nothing has charged
/// against it since. `null` when there is no clock at all (`tcMode` other
/// than `'clock'`) or no game -- the caller decides what that means for
/// display (`view/cards.js` hides the clock panels entirely).
///
/// Deliberately not tied to whether a request is in flight: the position
/// `state.server` describes does not change until the server actually
/// answers (`applyServerState`'s own contract), so the side it names as `to
/// move` is correct for the whole gap between a click and the answer, not
/// just once idle -- the one case this slightly overcounts is the brief
/// window *after* the server has already replied but before its answer is
/// applied (mid-animation), self-correcting the moment it is.
export function liveClockMs() {
  const sync = state.clockSync;
  const s = state.server;
  if (!sync || !s) return null;
  const elapsed = performance.now() - sync.at;
  const result = { white: sync.ms.white, black: sync.ms.black };
  if (!s.terminal) {
    result[sync.side] = Math.max(0, sync.ms[sync.side] - elapsed);
  }
  return result;
}

/// Milliseconds under which a clock is shown as running low (`view/cards.js`)
/// and the human player is warned once (`checkLowTime`).
export const LOW_TIME_MS = 30_000;

/// Warns the human player, once per dip, when his own clock (`server.humanColor`'s --
/// the side `/api/move` charges, see `ExternalMeta`'s own doc comment for
/// why that is not always the side shown at the bottom of the board) drops
/// under `LOW_TIME_MS`. Meant to be called on every tick alongside
/// the view's own clock repaint (`main.js`); does nothing without a running clock.
export function checkLowTime() {
  const s = state.server;
  if (!s || !s.hasGame || s.terminal) return;
  const live = liveClockMs();
  if (!live) return;
  const remaining = live[s.humanColor];
  if (remaining < LOW_TIME_MS && !state.ui.lowTimeWarned) {
    state.ui.lowTimeWarned = true;
    showNotice('Warning: less than 30 seconds left on your clock.');
  } else if (remaining >= LOW_TIME_MS && state.ui.lowTimeWarned) {
    // Credited back over the threshold (an increment): a later dip is worth
    // warning about again.
    state.ui.lowTimeWarned = false;
  }
}

/// The end-of-game archive dialog has been offered (or, at boot, is
/// deliberately not going to be: a game already over when the page loads has
/// not just ended under the human player's nose). Bookkeeping with nothing on screen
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
  if (!on) {
    // Stale progress from the search that just ended must not linger into
    // whatever comes on screen next.
    state.ui.thinkingProgress = null;
  }
  notify();
}

/// Live progress from the search currently in flight (Fase 7 Bloque 1),
/// `null` to clear it. Does not imply `thinking` either way -- callers set
/// both together when starting a search.
export function setThinkingProgress(progress) {
  state.ui.thinkingProgress = progress;
  notify();
}

/// See `ui.hintPending`'s own doc comment.
export function setHintPending(on) {
  state.ui.hintPending = on;
  notify();
}

/// The human player has just committed a move. One transition, because it is one event:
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
  state.ui.thinkingProgress = null;
  state.ui.hintPending = false;
  state.ui.animating = true;
  state.ui.skipRequested = false;
  state.lastMove = trace;
  if (state.evaluation) state.evaluation.fresh = false;
  notify();
  return token;
}

/// The page is about to wait for an engine move it did not provoke itself (a
/// new or resumed game with the engine to move, or a reloaded page): the same
/// state as [`beginMove`] minus the human's own move. Returns the ticket the
/// answer must show.
export function beginEngineWait() {
  const token = nextRequest();
  state.ui.busy = true;
  state.ui.thinking = true;
  state.ui.thinkingProgress = null;
  state.ui.hintPending = false;
  state.ui.animating = true;
  state.ui.skipRequested = false;
  notify();
  return token;
}

/// The move now drawn on the board, as a trace the marker can be built from
/// (see `board.js::sowingPath`). Set optimistically the instant the human player clicks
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
/// happened to be running: a move animates the human player's own sowing and then the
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

/// The human player picked a network: the long-control one follows the
/// engine's own pairing again.
export function setSetupFile(file) {
  const f = state.ui.setup;
  f.file = file;
  f.longFile = defaultLongFor(f.ruleset, f.level, file);
  notify();
}

export function setSetupRuleset(name) {
  const f = state.ui.setup;
  f.ruleset = name;
  // The level menu is rebuilt for the new rule set and starts again from
  // its strongest entry: the engine at full strength is what the page is for.
  f.level = strongestLevel(name);
  selectDefaultFiles(f);
  notify();
}

export function setSetupLevel(level) {
  const f = state.ui.setup;
  f.level = level;
  selectDefaultFiles(f);
  notify();
}

/// The resumable game `stem` names, or `undefined` if `stem` is not (or not
/// yet) one of `state.discovery.resumableGames`.
function resumableGame(stem) {
  return (state.discovery.resumableGames || []).find((g) => g.stem === stem);
}

/// Syncs the setup form's `ruleset`/`level`/`file` to whichever saved game
/// `stem` names, exactly the way [`setSetupRuleset`] syncs them to a
/// manually chosen ruleset: a resumed game's ruleset is not a choice, it is
/// a fact the file already settled, so the level/file menus have to catch up
/// to it instead of the other way around.
///
/// Also proposes `resumeExternal`/`rival`/`platform`/`color` from `stem`'s
/// own `externalHint` (`docs/plans/fase-7.md`'s task for this file): a
/// `recorded` hint preselects external mode with its exact rival, platform
/// and colour; an unrecorded one only ever fills in a guessed `rival` (never
/// `platform`, never switches the mode on its own -- a guess is not
/// certainty, `crate::discovery::ExternalHint`'s own doc comment); no hint
/// at all (or none for this stem) resets to a blank, ordinary resume, so
/// switching between saved games never leaves a stale proposal behind.
function syncToResumedGame(f, stem) {
  f.resumeStem = stem;
  const g = resumableGame(stem);
  if (!g) return;
  f.ruleset = g.ruleset;
  f.level = strongestLevel(f.ruleset);
  selectDefaultFiles(f);

  const hint = g.externalHint;
  if (hint && hint.recorded) {
    f.resumeExternal = true;
    f.resumeHintRecorded = true;
    f.rival = hint.rival || '';
    f.platform = hint.platform || '';
    f.color = hint.humanColor || f.color;
  } else {
    f.resumeExternal = false;
    f.resumeHintRecorded = false;
    f.rival = (hint && hint.rival) || '';
    f.platform = '';
  }
}

export function setSetupMode(mode) {
  const f = state.ui.setup;
  f.mode = mode;
  if (mode === 'external') {
    f.level = strongestLevel(f.ruleset);
    selectDefaultFiles(f);
  } else if (mode === 'resume') {
    const games = state.discovery ? state.discovery.resumableGames || [] : [];
    syncToResumedGame(f, games.length > 0 ? games[0].stem : '');
  }
  notify();
}

/// The human player picked a different saved game to resume from the menu.
export function setSetupResumeStem(stem) {
  syncToResumedGame(state.ui.setup, stem);
  notify();
}

/// The human player switched the resumed session's own mode by hand (the nested
/// selector inside `mode: 'resume'`, `docs/plans/fase-7.md`'s task for this
/// file): once he has touched it, it is his own choice, not the hint's
/// proposal any more -- `resumeHintRecorded` is left alone here on purpose,
/// so `view/setup.js` can still say whether the *fields* on screen came from
/// a recorded companion file even after he has overridden the mode itself.
export function setSetupResumeExternal(external) {
  state.ui.setup.resumeExternal = external;
  notify();
}
