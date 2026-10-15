//! The two player lines, opponent above the board and the human player below it, built
//! from the same shape: a colour disc, a name, the few facts that describe
//! that side, and the clock on the right.
//!
//! What goes in the badges is only what is not already written somewhere
//! else on the screen. The rival's name (`rivalLabel`) already spells out
//! its network, its tablebase and its book, so those are not repeated as
//! badges; the end banner already announces the end of the game, so no badge
//! does; and the side to move is marked once, on the line of whoever has to
//! move, since the accent down its edge says the same thing.

import { $, el, setText, setDisplay, setClass, replaceChildren } from '../dom.js';
import * as model from '../model.js';
import { state } from '../model.js';
import { colorLabel, fmtClock } from './labels.js';

function badgeList(container, badges) {
  replaceChildren(container, badges.map((b) => el('span', b.kind ? `badge ${b.kind}` : 'badge', b.text)));
}

export function renderPlayerCards() {
  const s = state.server;
  const { top, bottom } = model.orientation();
  const humanColor = s.external ? s.external.humanColor : s.humanColor;

  $('pc-top-disc').className = `pc-disc ${top}`;
  $('pc-bottom-disc').className = `pc-disc ${bottom}`;

  // Top line: the rival. In an external session the real rival is the
  // person/engine on the other side, so ours is described as the assistant
  // that suggests moves.
  setText($('pc-top-name'), s.external ? `${s.external.rival} (${s.external.platform})` : s.rivalLabel);
  const topBadges = [{ text: colorLabel(top) }];
  if (s.external) topBadges.push({ text: `assistant engine: ${s.rivalLabel}` });
  topBadges.push({ text: s.tcLabel });
  // In an external session the bottom line already says what to do about
  // the rival's turn ("enter the rival's move"), so saying "to move"
  // up here as well would be the same fact twice.
  if (!s.terminal && !s.external && s.side === top) topBadges.push({ text: 'to move', kind: 'turn' });
  badgeList($('pc-top-badges'), topBadges);

  setText($('pc-bottom-name'), s.external ? 'You (playing the real game)' : 'You');
  const bottomBadges = [{ text: colorLabel(humanColor), kind: 'you' }];
  if (!s.terminal) {
    const yourTurn = s.side === s.humanColor;
    if (s.external) {
      bottomBadges.push(yourTurn
        ? { text: "enter the rival's move", kind: 'turn' }
        : { text: 'working out your move for the real game' });
    } else if (yourTurn) {
      bottomBadges.push({ text: 'your turn', kind: 'turn' });
    }
  }
  badgeList($('pc-bottom-badges'), bottomBadges);

  setClass($('card-top'), 'to-move', !s.terminal && s.side === top);
  setClass($('card-bottom'), 'to-move', !s.terminal && s.side === bottom);

  // `model.liveClockMs()`, not `s.clockMs` directly: the side to move keeps
  // counting down by real elapsed time between server answers, so the panel
  // actually shows the human player a clock running, not one that only ever moves when
  // the server happens to reply (the whole point of this task).
  const live = model.liveClockMs();
  if (live) {
    setDisplay($('pc-top-clock'), true);
    setDisplay($('pc-bottom-clock'), true);
    setText($('pc-top-clock'), fmtClock(live[top]));
    setText($('pc-bottom-clock'), fmtClock(live[bottom]));
    setClass($('pc-top-clock'), 'low-time', live[top] < model.LOW_TIME_MS);
    setClass($('pc-bottom-clock'), 'low-time', live[bottom] < model.LOW_TIME_MS);
  } else {
    setDisplay($('pc-top-clock'), false);
    setDisplay($('pc-bottom-clock'), false);
  }

  // The engine's last move is the analysis column's first row, in full, so
  // the only live figure left here is the one nothing else says: how much
  // material is sitting in your own row.
  setText($('pc-bottom-live'), s.external ? '' : `${model.pitsOf(bottom).reduce((a, b) => a + b, 0)} stones in your row`);
}
