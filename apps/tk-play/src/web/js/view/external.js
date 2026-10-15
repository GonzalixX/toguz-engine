//! The permanent mode strip (every game), the external-session "play this
//! online" banner above the board, and the archiving row under the
//! controls. The latter two are hidden outright in an ordinary game, which
//! is also when "Resign" exists at all.

import { $, setText, setValue, setDisplay, setClass } from '../dom.js';
import { state } from '../model.js';
import { colorLabel, engineMoveDetail } from './labels.js';

/// A permanent, one-line strip saying which mode this game is in, shown for
/// *every* game -- not just external sessions, unlike everything else in
/// this file -- so it is never a question of remembering
/// (`docs/plans/fase-7.md`'s task for this file, prompted by the human player asking
/// "how do I know if I'm in normal mode or the external one" while
/// resuming). The server already sends `external` inside every `/api/state`
/// answer; this is the one unambiguous place on screen that reads it for
/// this purpose, rather than leaving it half-said across the player cards
/// and the external banner below.
function renderModeBanner() {
  const s = state.server;
  const banner = $('mode-banner');
  if (!s.external) {
    setText(
      banner,
      `Normal game: you play ${colorLabel(s.humanColor)} against ${s.rivalLabel}.`,
    );
    return;
  }
  setText(
    banner,
    `External session: you transcribe ${s.external.rival} (${s.external.platform}); you play ` +
      `${colorLabel(s.external.humanColor)} there and the engine advises you.`,
  );
}

export function renderExternal() {
  const s = state.server;
  renderModeBanner();
  const banner = $('external-banner');
  // The banner and the archiving row are two more rows of page, which the
  // board's height budget has to know about or the window stops being
  // enough (`app.css`, `#game.external`).
  setClass($('game'), 'external', !!s.external);
  if (!s.external) {
    setDisplay(banner, false);
    setDisplay($('external-save-row'), false);
    setDisplay($('btn-resign'), true);
    return;
  }
  setDisplay(banner, true, 'block');
  setDisplay($('external-save-row'), true, 'flex');
  setDisplay($('btn-resign'), false);

  // No subtitle: the rival, the platform and the colour the human player plays are
  // already the two player lines right under this banner.
  if (s.lastEngineMove) {
    const m = s.lastEngineMove;
    setText($('external-move'), `Play this in the real game: ${m.notation}`);
    setText($('external-move-detail'), `value ${m.scoreStones.toFixed(2)} · ${engineMoveDetail(m)}`);
  } else {
    setText($('external-move'), "Waiting for the rival's move");
    setText($('external-move-detail'), '');
  }

  setText($('external-input-hint'), s.terminal
    ? 'Game over: archive the session below whenever you like.'
    : (s.side === s.humanColor
      ? `Now enter the move ${s.external.rival} just played in the real game.`
      : 'Working out your next move for the real game…'));

  setValue($('external-result'), state.ui.externalResult);
}

/// The name the human player typed for this session. A genuine free-text input: read
/// when he archives, never written back by the view.
export function externalNameValue() {
  return $('external-name').value;
}
