//! The permanent mode strip (every game), the external-session "play this
//! online" banner above the board, and the archiving row under the
//! controls. The latter two are hidden outright in an ordinary game, which
//! is also when "Rendirse" exists at all.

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
      `Partida normal — juegas con ${colorLabel(s.humanColor)} contra ${s.rivalLabel}.`,
    );
    return;
  }
  setText(
    banner,
    `Sesión externa — transcribes a ${s.external.rival} (${s.external.platform}); tú juegas ` +
      `con ${colorLabel(s.external.humanColor)} allí y el motor te aconseja.`,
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
    setText($('external-move'), `Juega esto online: ${m.notation}`);
    setText($('external-move-detail'), `valor ${m.scoreStones.toFixed(2)} · ${engineMoveDetail(m)}`);
  } else {
    setText($('external-move'), 'Esperando la jugada del rival');
    setText($('external-move-detail'), '');
  }

  setText($('external-input-hint'), s.terminal
    ? 'Partida terminada: archiva la sesión abajo cuando quieras.'
    : (s.side === s.humanColor
      ? `Ahora introduce abajo la jugada que ${s.external.rival} acaba de jugar online.`
      : 'Calculando tu próxima jugada online…'));

  setValue($('external-result'), state.ui.externalResult);
}

/// The name the human player typed for this session. A genuine free-text input: read
/// when he archives, never written back by the view.
export function externalNameValue() {
  return $('external-name').value;
}
