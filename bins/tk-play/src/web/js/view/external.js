//! The external-session strip: the big "play this online" banner above the
//! board and the archiving row under the controls. Both are hidden outright
//! in an ordinary game, which is also when "Rendirse" exists at all.

import { $, setText, setValue, setDisplay, setClass } from '../dom.js';
import { state } from '../model.js';
import { engineMoveDetail } from './labels.js';

export function renderExternal() {
  const s = state.server;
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

  // No subtitle: the rival, the platform and the colour Gonza plays are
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

/// The name Gonza typed for this session. A genuine free-text input: read
/// when he archives, never written back by the view.
export function externalNameValue() {
  return $('external-name').value;
}
