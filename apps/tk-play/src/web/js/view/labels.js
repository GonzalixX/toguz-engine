//! The words the page puts on things. Pure functions from a value to the
//! text that stands for it; shared by more than one region so they are not
//! reinvented (or reworded) twice.

export function colorLabel(c) {
  return c === 'white' ? 'White' : 'Black';
}

export function terminationLabel(t) {
  const known = {
    threshold: 'stone threshold reached',
    'board-empty': 'empty board',
    atsyrau: 'atsyrau',
    'max-plies': 'move limit',
    repetition: 'threefold repetition',
    resign: 'resignation',
    timeout: 'out of time',
  };
  return known[t] || t;
}

// The Gumbel AlphaZero agent does not report a uniform depth (its search
// is a tree of simulations, not an iterative deepening), so it always
// says 0: a meaningless number that is simply left out rather than shown.
export function engineMoveDetail(m) {
  const parts = [`${m.nodes} nodes`];
  if (m.depth > 0) parts.push(`depth ${m.depth}`);
  parts.push(`${m.timeMs} ms`);
  return parts.join(' · ');
}

export function fmtClock(ms) {
  const total = Math.max(0, Math.round(ms / 1000));
  const m = Math.floor(total / 60);
  const s = total % 60;
  return `${m}:${String(s).padStart(2, '0')}`;
}
