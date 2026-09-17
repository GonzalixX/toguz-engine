//! The two player cards, opponent above the board and Gonza below it, built
//! from the same shape: a colour disc, a name, the badges that describe that
//! side (its settings for the engine, whose turn it is and which colour for
//! Gonza) and, on the right, the clock and the live line.

import { $, el, setText, setDisplay, setClass, replaceChildren } from '../dom.js';
import * as model from '../model.js';
import { state } from '../model.js';
import { colorLabel, engineMoveDetail, fmtClock } from './labels.js';

function badgeList(container, badges) {
  replaceChildren(container, badges.map((b) => el('span', b.kind ? `badge ${b.kind}` : 'badge', b.text)));
}

export function renderPlayerCards() {
  const s = state.server;
  const { top, bottom } = model.orientation();
  const engineColor = s.humanColor === 'white' ? 'black' : 'white';
  const gonzaColor = s.external ? s.external.gonzaColor : s.humanColor;

  $('pc-top-disc').className = `pc-disc ${top}`;
  $('pc-bottom-disc').className = `pc-disc ${bottom}`;

  // Top card: the rival. In an external session the real rival is the
  // person/engine on the other side, so ours is described as the
  // assistant that suggests moves.
  setText($('pc-top-name'), s.external ? `${s.external.rival} (${s.external.platform})` : s.rivalLabel);
  const topBadges = [{ text: colorLabel(top) }];
  if (s.external) topBadges.push({ text: `motor asistente: ${s.rivalLabel}` });
  if (s.rivalFile) topBadges.push({ text: `fichero: ${s.rivalFile}` });
  topBadges.push({ text: s.rivalHasTablebase ? 'tablas de finales: sí' : 'tablas de finales: no' });
  topBadges.push({ text: s.rivalBook ? `libro: ${s.rivalBook}` : 'libro: no' });
  topBadges.push({ text: `tiempo: ${s.tcLabel}` });
  if (!s.terminal && s.side === top) topBadges.push({ text: 'mueve', kind: 'turn' });
  badgeList($('pc-top-badges'), topBadges);

  setText($('pc-bottom-name'), s.external ? 'Tú (jugando online)' : 'Tú');
  const bottomBadges = [{ text: `juegas con ${colorLabel(gonzaColor)}`, kind: 'you' }];
  if (!s.terminal) {
    const yourTurn = s.side === s.humanColor;
    if (s.external) {
      bottomBadges.push(yourTurn
        ? { text: 'introduce la jugada del rival', kind: 'turn' }
        : { text: 'calculando tu jugada online' });
    } else if (yourTurn) {
      bottomBadges.push({ text: 'te toca a ti', kind: 'turn' });
    } else {
      bottomBadges.push({ text: 'el motor está pensando' });
    }
  } else {
    bottomBadges.push({ text: 'partida terminada' });
  }
  badgeList($('pc-bottom-badges'), bottomBadges);

  setClass($('card-top'), 'to-move', !s.terminal && s.side === top);
  setClass($('card-bottom'), 'to-move', !s.terminal && s.side === bottom);

  if (s.clockMs) {
    setDisplay($('pc-top-clock'), true);
    setDisplay($('pc-bottom-clock'), true);
    setText($('pc-top-clock'), fmtClock(s.clockMs[top]));
    setText($('pc-bottom-clock'), fmtClock(s.clockMs[bottom]));
  } else {
    setDisplay($('pc-top-clock'), false);
    setDisplay($('pc-bottom-clock'), false);
  }

  const engineLive = s.lastEngineMove
    ? `última: ${s.lastEngineMove.notation} · ${engineMoveDetail(s.lastEngineMove)}`
    : 'todavía no ha movido';
  if (s.external) {
    setText($('pc-top-live'), '');
    setText($('pc-bottom-live'), engineLive);
  } else if (engineColor === top) {
    setText($('pc-top-live'), engineLive);
    setText($('pc-bottom-live'), `${model.pitsOf(bottom).reduce((a, b) => a + b, 0)} piedras en tu fila`);
  } else {
    setText($('pc-bottom-live'), engineLive);
    setText($('pc-top-live'), '');
  }
}
