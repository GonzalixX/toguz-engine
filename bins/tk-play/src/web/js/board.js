//! Board arithmetic, with no notion of a screen.
//!
//! The authoritative board always comes from the server (`tk-core` owns the
//! rules); what lives here is only the bookkeeping the page needs to talk
//! about pits by index and to replay the one part of a move that is
//! deterministic in every rule set -- the sowing itself, stopping one stone
//! short of the last. Nothing here decides legality, captures or tuzdiks.

export function absIndex(color, pit1, pitsPerSide) {
  return color === 'white' ? pit1 - 1 : pitsPerSide + pit1 - 1;
}

export function colorAndPit1FromAbs(idx, pitsPerSide) {
  return idx < pitsPerSide ? ['white', idx + 1] : ['black', idx - pitsPerSide + 1];
}

export function boardPitAt(board, idx) {
  const [color, pit1] = colorAndPit1FromAbs(idx, board.pitsPerSide);
  return color === 'white' ? board.whitePits[pit1 - 1] : board.blackPits[pit1 - 1];
}

export function setBoardPitAt(board, idx, value) {
  const [color, pit1] = colorAndPit1FromAbs(idx, board.pitsPerSide);
  if (color === 'white') board.whitePits[pit1 - 1] = value;
  else board.blackPits[pit1 - 1] = value;
}

export function tuzdikOwnerAt(board, idx) {
  const t = board.tuzdiks.find((x) => x.pit === idx);
  return t ? t.owner : null;
}

export function cloneBoard(board) {
  return {
    pitsPerSide: board.pitsPerSide,
    whitePits: board.whitePits.slice(),
    blackPits: board.blackPits.slice(),
    whiteKazan: board.whiteKazan,
    blackKazan: board.blackKazan,
    tuzdiks: board.tuzdiks.slice(),
  };
}

export function boardFromState(s) {
  return {
    pitsPerSide: s.pitsPerSide,
    whitePits: s.whitePits.slice(),
    blackPits: s.blackPits.slice(),
    whiteKazan: s.whiteKazan,
    blackKazan: s.blackKazan,
    tuzdiks: s.tuzdiks.slice(),
  };
}

export function boardFromMid(pitsPerSide, mid) {
  return {
    pitsPerSide,
    whitePits: mid.whitePits.slice(),
    blackPits: mid.blackPits.slice(),
    whiteKazan: mid.whiteKazan,
    blackKazan: mid.blackKazan,
    tuzdiks: mid.tuzdiks.slice(),
  };
}

/// The first digit of the project's own two-digit move notation is always
/// the 1-based source pit in the mover's own row (`Position::move_to_notation`
/// in `tk-core`); every rule set this page offers has 9 pits per side or
/// fewer, so it is always exactly one digit.
export function parseSourcePit(notation) {
  return Number(notation[0]);
}

/// Every pit a sowing passes through, source first and landing pit last.
///
/// Where the last stone *lands* is as deterministic as the rest -- it is
/// simply the next pit along -- so the move can be drawn end to end. What
/// happens once it lands (a capture, a tuzdik) is not, and nothing here
/// pretends to know: that is the server's answer, and it arrives with it.
///
/// `laps` counts how many times the path goes all the way round, which only
/// a sowing of 18 stones or more can do.
export function sowingPath(board, moverColor, sourcePit1) {
  const p = board.pitsPerSide;
  const ring = p * 2;
  const src = absIndex(moverColor, sourcePit1, p);
  const n = boardPitAt(board, src);
  const points = [src];
  if (n <= 1) {
    // A lone stone does not come back to its own pit: it moves on.
    points.push((src + 1) % ring);
  } else {
    for (let j = 1; j <= n - 1; j += 1) points.push((src + j) % ring);
  }
  return {
    source: src,
    points,
    dest: points[points.length - 1],
    laps: Math.floor((points.length - 1) / ring),
  };
}

/// The deterministic sowing this rule set always performs, stopping one
/// stone short of the last one: that last stone is where a capture or a
/// tuzdik can happen, which depends on ruleset flags this page does not
/// (and should not) reimplement, so it is never animated -- the caller
/// paints the real, server-confirmed board the moment the animation ends
/// instead.
export function sowingSteps(board, moverColor, sourcePit1) {
  const p = board.pitsPerSide;
  const ring = p * 2;
  const srcAbs = absIndex(moverColor, sourcePit1, p);
  const n = boardPitAt(board, srcAbs);
  if (!n || n <= 1) return [];
  const steps = [];
  for (let j = 0; j < n - 1; j += 1) steps.push((srcAbs + j) % ring);
  return steps;
}
