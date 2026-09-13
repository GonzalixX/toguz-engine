"""TKP server (``docs/tkp-protocol.md``) around the AlphaZero engine of
``third_party/alpha_zero_toguz_Qumalaq`` (MIT, by Eraly-ml).

No file of the third-party clone is modified: its modules are imported from
``third_party/alpha_zero_toguz_Qumalaq`` and the environment state is rebuilt
from the position received over TKP at every ``go``. ``kazakh_rules`` is the
source of truth for legality, notation and the position after our own move.

stdout carries protocol lines only (flushed per line); anything third-party
code prints is diverted away from it. Diagnostics go to stderr with ``--log``.
"""

from __future__ import annotations

import argparse
import io
import math
import os
import sys
import time
import traceback
import warnings
from collections import deque
from pathlib import Path

import kazakh_rules as kr

HERE = Path(__file__).resolve().parent
REPO_ROOT = HERE.parents[1]
THIRD_PARTY = REPO_ROOT / "third_party" / "alpha_zero_toguz_Qumalaq"
DEFAULT_CHECKPOINT = THIRD_PARTY / "checkpoints" / "training_steps_4800.ckpt"

ENGINE_NAME = "alphazero-toguz-qumalaq"
ENGINE_AUTHOR = "Eraly-ml (bridge: toguz)"

# Network architecture of training_steps_4800.ckpt (SETUP-toguz.md).
NUM_STACK = 4
NUM_RES_BLOCKS = 6
NUM_FILTERS = 128
NUM_FC_UNITS = 256

# MCTS constants of the author's eval script (eval_agent_toguz_cmd.py).
C_PUCT_BASE = 19652.0
C_PUCT_INIT = 1.25

DEFAULT_SIMULATIONS = 200
MAX_SIMULATIONS = 100000
DEFAULT_PARALLEL_LEAVES = 4  # --num_parallel default of the author's script
MAX_PARALLEL_LEAVES = 256
MAX_THREADS = 64
MAX_SEED = 2**31 - 1

MOVETIME_FRACTION = 0.85
MOVETIME_SIM_CAP_FACTOR = 50
MOVETIME_CHUNK = 16  # simulations between deadline checks under movetime
MOVETIME_CHUNK_SAFETY = 1.5
EMA_ALPHA = 0.2
SLOW_STARTUP_S = 8.0

# Populated by load_third_party().
np = None
torch = None
ToguzKumalakEnv = None
AlphaZeroNet = None
create_mcts_player = None
set_seed = None
disable_auto_grad = None
KazakhToguzEnv = None
mcts = None


def load_third_party(third_party: Path = THIRD_PARTY) -> None:
    """Imports numpy, torch and the third-party AlphaZero modules, and builds
    the ``KazakhToguzEnv`` subclass. Idempotent."""
    global np, torch, ToguzKumalakEnv, AlphaZeroNet, create_mcts_player
    global set_seed, disable_auto_grad, KazakhToguzEnv, mcts
    if KazakhToguzEnv is not None:
        return
    path = str(third_party)
    if path not in sys.path:
        sys.path.insert(0, path)
    warnings.filterwarnings("ignore")
    import numpy as _np
    import torch as _torch
    from alpha_zero.envs.toguz import ToguzKumalakEnv as _Env
    from alpha_zero.core.network import AlphaZeroNet as _Net
    import alpha_zero.core.mcts_v2 as _mcts
    from alpha_zero.core.pipeline import (
        create_mcts_player as _cmp,
        set_seed as _set_seed,
        disable_auto_grad as _dag,
    )

    np, torch, mcts = _np, _torch, _mcts
    ToguzKumalakEnv, AlphaZeroNet = _Env, _Net
    create_mcts_player, set_seed, disable_auto_grad = _cmp, _set_seed, _dag
    KazakhToguzEnv = _make_kazakh_env_class(_Env, _np)


# --------------------------------------------------------------------------
# Environment state


def snapshot(pos: kr.Position):
    """A ``board_history`` frame in the third-party format: (board 2x9,
    kazans, tuzduks), P1 (their "black", moves first) = our White."""
    return (
        np.array([pos.pits[: kr.PITS_PER_SIDE], pos.pits[kr.PITS_PER_SIDE :]], dtype=np.int32),
        np.array(pos.kazan, dtype=np.int32),
        np.array([pos.tuzdik[0] - 1, pos.tuzdik[1] - 1], dtype=np.int32),
    )


def empty_snapshot():
    """The zero frame their env uses for plies before the start of the game."""
    return (
        np.zeros((2, kr.PITS_PER_SIDE), dtype=np.int32),
        np.zeros(2, dtype=np.int32),
        np.array([-1, -1], dtype=np.int32),
    )


def load_position_into_env(env, pos: kr.Position, frames) -> None:
    """Sets ``env`` (native or Kazakh) to ``pos`` with ``frames`` as its
    ``board_history`` (most recent first)."""
    env.reset()
    board, kazans, tuzduks = snapshot(pos)
    env.board = board
    env.kazans = kazans
    env.tuzduks = tuzduks
    env.to_play = env.black_player if pos.side == kr.WHITE else env.white_player
    env.steps = pos.ply
    env.winner = None
    env.last_player = None
    env.last_move = None
    legal = pos.legal_moves()
    env.legal_actions = np.array([1 if a in legal else 0 for a in range(kr.PITS_PER_SIDE)], dtype=np.int8)
    env.board_history = deque([(b.copy(), k.copy(), t.copy()) for b, k, t in frames], maxlen=env.num_stack)
    if hasattr(env, "kpos"):
        env.kpos = pos.copy()


def _make_kazakh_env_class(base, np_mod):
    class _KazakhToguzEnv(base):
        """``ToguzKumalakEnv`` whose dynamics follow ``kazakh_rules`` (the
        tk-core rules): stones sown into a tuzdik go to its owner's kazan,
        atsyrau sweeps the board to the player who just moved, and the game
        ends in the ADR 0005 order. Observation, players and history keep the
        third-party format so the network sees the same kind of input."""

        def __init__(self, num_stack: int = NUM_STACK) -> None:
            super().__init__(num_stack=num_stack)
            self.kpos = kr.Position.initial()

        def reset(self, **kwargs):
            self.kpos = kr.Position.initial()
            return super().reset(**kwargs)

        def _sync_from_kpos(self) -> None:
            p = self.kpos
            self.board = np_mod.array(
                [p.pits[: kr.PITS_PER_SIDE], p.pits[kr.PITS_PER_SIDE :]], dtype=np_mod.int32
            )
            self.kazans = np_mod.array(p.kazan, dtype=np_mod.int32)
            self.tuzduks = np_mod.array([p.tuzdik[0] - 1, p.tuzdik[1] - 1], dtype=np_mod.int32)
            self.to_play = self.black_player if p.side == kr.WHITE else self.white_player
            self.steps = p.ply
            legal = np_mod.zeros(kr.PITS_PER_SIDE, dtype=np_mod.int8)
            for a in p.legal_moves():
                legal[a] = 1
            self.legal_actions = legal

        def step(self, action):
            if self.is_game_over():
                raise RuntimeError("Game is over, call reset before using step method.")
            action = int(action)
            if not 0 <= action <= kr.PITS_PER_SIDE - 1:
                raise ValueError(f"Invalid action {action}, must be 0-{kr.PITS_PER_SIDE - 1}.")
            if self.legal_actions[action] != 1:
                raise ValueError(f"Illegal action {action}.")

            mover = self.to_play
            self.last_move = action
            self.last_player = mover
            self.add_to_history(mover, action)

            self.kpos.apply(action)
            self._sync_from_kpos()
            self.board_history.appendleft(self._snapshot())

            reward = 0.0
            outcome = self.kpos.is_terminal()
            if outcome is not None:
                if outcome.winner == "draw":
                    self.winner = -1
                else:
                    self.winner = self.black_player if outcome.winner == "white" else self.white_player
                    reward = 1.0 if self.winner == mover else -1.0
            done = self.is_game_over()
            return self.observation(), reward, done, {}

        def fast_clone(self):
            clone = super().fast_clone()
            clone.kpos = self.kpos.copy()
            return clone

    _KazakhToguzEnv.__name__ = "KazakhToguzEnv"
    _KazakhToguzEnv.__qualname__ = "KazakhToguzEnv"
    return _KazakhToguzEnv


# --------------------------------------------------------------------------
# History of the game known to the bridge


class History:
    """Positions of the current game that the bridge has seen (received or
    reached by its own ``bestmove``), keyed by ply."""

    KEEP = 2 * NUM_STACK

    def __init__(self) -> None:
        self.by_ply: dict[int, kr.Position] = {}

    def clear(self) -> None:
        self.by_ply.clear()

    @staticmethod
    def _reachable(src: kr.Position, dst: kr.Position, plies: int) -> bool:
        frontier = [src]
        for _ in range(plies):
            frontier = [p.play(m) for p in frontier if p.is_terminal() is None for m in p.legal_moves()]
        return dst in frontier

    def record(self, pos: kr.Position) -> None:
        q = pos.ply
        if self.by_ply.get(q) == pos:
            return
        if self.by_ply and max(self.by_ply) >= q:
            # Non-increasing ply: keep the prefix only if the new position
            # branches from it (e.g. the same position analysed again).
            for k in [k for k in self.by_ply if k >= q]:
                del self.by_ply[k]
        consistent = True
        if q - 1 in self.by_ply:
            consistent = self._reachable(self.by_ply[q - 1], pos, 1)
        elif q - 2 in self.by_ply:
            consistent = self._reachable(self.by_ply[q - 2], pos, 2)
        elif self.by_ply:
            consistent = False  # a gap of more than two plies: start afresh
        if not consistent:
            self.by_ply.clear()
        self.by_ply[q] = pos.copy()
        for k in [k for k in self.by_ply if k <= q - self.KEEP]:
            del self.by_ply[k]

    def frames(self, pos: kr.Position):
        """``board_history`` for ``pos`` (most recent first): frames of plies
        <= 0 are zero; unknown frames repeat the oldest known one."""
        out = []
        last = snapshot(pos)
        for h in range(NUM_STACK):
            q = pos.ply - h
            if q <= 0:
                out.append(empty_snapshot())
            elif h == 0:
                out.append(last)
            elif q in self.by_ply:
                last = snapshot(self.by_ply[q])
                out.append(last)
            else:
                out.append(last)
        return out


# --------------------------------------------------------------------------
# The TKP server


class Bridge:
    def __init__(self, out, log_enabled: bool = False) -> None:
        self.out = out
        self.log_enabled = log_enabled
        self.simulations = DEFAULT_SIMULATIONS
        self.parallel_leaves = DEFAULT_PARALLEL_LEAVES
        self.threads = 1
        self.rules = "native"
        self.seed = 1
        self.checkpoint = str(DEFAULT_CHECKPOINT)
        self.pos = kr.Position.initial()
        self.history = History()
        self.net = None
        self.device = None
        self.envs = {}
        self._eval = None
        self.ms_per_sim = 1.0
        self.overhead_ms = 10.0
        self.startup_s = 0.0
        self.go_responded = False

    # ------------------------------------------------------------ output

    def send(self, line: str) -> None:
        self.out.write(line + "\n")
        self.out.flush()

    def log(self, text: str) -> None:
        if self.log_enabled:
            print(f"[tkp_bridge] {text}", file=sys.stderr, flush=True)

    def error(self, text: str) -> None:
        self.send(f"info string error: {text}")

    def send_bestmove(self, text: str) -> None:
        """Sends ``bestmove`` and remembers that this ``go`` already answered,
        so the top-level exception handler in ``main`` does not send a second,
        stale ``bestmove none`` if something raises afterwards (e.g. while
        recording history for the next ``go``)."""
        self.send(f"bestmove {text}")
        self.go_responded = True

    # ----------------------------------------------------------- startup

    def start(self) -> None:
        t0 = time.perf_counter()
        load_third_party()
        torch.set_num_threads(self.threads)
        try:
            torch.set_num_interop_threads(1)
        except RuntimeError:
            pass
        self.device = torch.device("cpu")  # the author's script passes a str here
        t_import = time.perf_counter()
        self.load_network(self.checkpoint)
        t_load = time.perf_counter()
        self.envs = {"native": ToguzKumalakEnv(num_stack=NUM_STACK), "kazakh": KazakhToguzEnv(num_stack=NUM_STACK)}
        set_seed(self.seed)
        self.calibrate()
        set_seed(self.seed)
        self.startup_s = time.perf_counter() - t0
        self.log(
            f"startup {self.startup_s:.2f}s (imports {t_import - t0:.2f}s, checkpoint "
            f"{t_load - t_import:.3f}s, calibration {time.perf_counter() - t_load:.2f}s); "
            f"ms/sim {self.ms_per_sim:.3f}, overhead {self.overhead_ms:.1f} ms"
        )

    def load_network(self, path: str) -> None:
        if not os.path.isfile(path):
            raise FileNotFoundError(f"checkpoint not found: {path}")
        env = ToguzKumalakEnv(num_stack=NUM_STACK)
        net = AlphaZeroNet(
            env.observation_space.shape,
            env.action_space.n,
            NUM_RES_BLOCKS,
            NUM_FILTERS,
            NUM_FC_UNITS,
            False,
            use_se=False,
        )
        state = torch.load(path, map_location="cpu")
        net.load_state_dict(state["network"])
        disable_auto_grad(net)
        net.eval()
        self.net = net
        self.checkpoint = path

    def calibrate(self) -> None:
        """Warm-up plus two timed searches from the initial position to seed
        the per-simulation cost and the fixed per-search overhead."""
        start = kr.Position.initial()
        frames = [empty_snapshot() for _ in range(NUM_STACK)]
        self._search(start, frames, 8)
        small, large = 32, 192
        t_small = min(self._search(start, frames, small)[3] for _ in range(2))
        t_large = self._search(start, frames, large)[3]
        per_sim = max(0.05, (t_large - t_small) / (large - small))
        self.ms_per_sim = per_sim
        self.overhead_ms = max(0.0, t_small - per_sim * small)

    # ------------------------------------------------------------ search

    def _eval_func(self):
        """The author's ``eval_position`` closure from ``create_mcts_player``
        (same network call, softmax and unpacking), for the current network."""
        if self._eval is None or self._eval[0] is not self.net:
            act = create_mcts_player(self.net, self.device, 1, self.parallel_leaves, False, True)
            evals = [
                c.cell_contents
                for c in (act.__closure__ or ())
                if getattr(c.cell_contents, "__name__", "") == "eval_position"
            ]
            if len(evals) != 1:
                raise RuntimeError("cannot find eval_position in create_mcts_player")
            self._eval = (self.net, evals[0])
        return self._eval[1]

    def _search(self, pos: kr.Position, frames, sims: int, t_start: float | None = None, deadline_ms: float | None = None):
        """Runs the author's MCTS (``parallel_uct_search``, or ``uct_search``
        with one leaf) with greedy move choice and no root noise.

        Without a deadline this is one call, exactly what the author's player
        does. With a deadline the same search is driven in chunks on a root we
        keep (their loop only depends on the tree, so the tree is identical to
        a single call), stopping early if the next chunk would not fit.

        Returns (move, search policy, root Q, elapsed ms, root visits)."""
        env = self.envs[self.rules]
        load_position_into_env(env, pos, frames)
        eval_func = self._eval_func()
        if t_start is None:
            t_start = time.perf_counter()
        root = mcts.Node(to_play=env.to_play, num_actions=env.action_dim, parent=mcts.DummyNode())
        prior_prob, value = eval_func(env.observation(), False)
        mcts.expand(root, prior_prob)
        mcts.backup(root, value)

        # The backup above already counts as root.N == 1 before either search
        # function has run a single real simulation. With `parallel_leaves >
        # 1`, `mcts.parallel_uct_search` loops while
        # `root.N < sims + parallel_leaves`; since `parallel_leaves >= 2`
        # there, `1 < sims + parallel_leaves` holds for any `sims >= 1`, so a
        # batch always runs. But with `parallel_leaves <= 1` (single-threaded
        # `mcts.uct_search`), the loop condition is plain `root.N < sims`, so
        # `sims == 1` reads as `1 < 1` (false): the loop body never runs, no
        # child ever gets visited, and `np.argmax(root.child_N)` then picks
        # action 0 out of an all-zero vector regardless of whether it is
        # legal (third-party `mcts_v2.py` asserts it is, and crashes when
        # it isn't). Forcing `sims >= 2` here guarantees at least one real
        # simulation, hence at least one legal child with N > 0.
        if self.parallel_leaves <= 1:
            sims = max(sims, 2)

        chunk = sims if deadline_ms is None else max(MOVETIME_CHUNK, self.parallel_leaves)
        target = 0
        while True:
            target = min(target + chunk, sims)
            if self.parallel_leaves > 1:
                result = mcts.parallel_uct_search(
                    env, eval_func, root, C_PUCT_BASE, C_PUCT_INIT, target, self.parallel_leaves,
                    root_noise=False, warm_up=False, deterministic=True,
                )
            else:
                result = mcts.uct_search(
                    env, eval_func, root, C_PUCT_BASE, C_PUCT_INIT, target,
                    root_noise=False, warm_up=False, deterministic=True,
                )
            move, pi, root_q, _child_q, child = result
            if child is not None:
                # The search detaches the chosen child for tree reuse; put it back.
                child.parent = root
                child.move = move
            if target >= sims or deadline_ms is None:
                break
            elapsed = (time.perf_counter() - t_start) * 1000.0
            per_sim = elapsed / max(1.0, float(root.N))
            if elapsed + MOVETIME_CHUNK_SAFETY * per_sim * chunk > deadline_ms:
                break
        elapsed_ms = (time.perf_counter() - t_start) * 1000.0
        return int(move), pi, float(root_q), elapsed_ms, int(root.N)

    def sims_for_movetime(self, movetime_ms: float) -> int:
        budget = MOVETIME_FRACTION * movetime_ms - self.overhead_ms
        sims = math.floor(budget / self.ms_per_sim) if budget > 0 else 1
        return max(1, min(sims, self.simulations * MOVETIME_SIM_CAP_FACTOR))

    # ---------------------------------------------------------- commands

    def handle(self, line: str) -> bool:
        """Processes one command line; returns ``False`` on ``quit``."""
        tokens = line.split()
        if not tokens:
            return True
        head = tokens[0]
        if head == "tkp":
            self.cmd_tkp()
        elif head == "isready":
            self.send("readyok")
        elif head == "newgame":
            self.pos = kr.Position.initial()
            self.history.clear()
            set_seed(self.seed)
        elif head == "setoption":
            self.cmd_setoption(line)
        elif head == "position":
            self.cmd_position(tokens[1:])
        elif head == "go":
            self.cmd_go(tokens[1:])
        elif head == "stop":
            pass  # searches are synchronous: nothing is running by now
        elif head == "quit":
            return False
        else:
            self.error(f"unknown command {head!r}")
        return True

    def cmd_tkp(self) -> None:
        self.send(f"id name {ENGINE_NAME}")
        self.send(f"id author {ENGINE_AUTHOR}")
        self.send("option name Ruleset type combo default kazakh var kazakh")
        self.send(f"option name Checkpoint type string default {self.checkpoint}")
        self.send(
            f"option name Simulations type spin default {DEFAULT_SIMULATIONS} min 1 max {MAX_SIMULATIONS}"
        )
        self.send(
            f"option name ParallelLeaves type spin default {DEFAULT_PARALLEL_LEAVES} min 1 max {MAX_PARALLEL_LEAVES}"
        )
        self.send(f"option name Threads type spin default 1 min 1 max {MAX_THREADS}")
        self.send("option name Rules type combo default native var native var kazakh")
        self.send(f"option name Seed type spin default 1 min 0 max {MAX_SEED}")
        if self.startup_s > SLOW_STARTUP_S:
            self.send(f"info string warning: slow startup {self.startup_s:.1f} s")
        self.send("tkpok")

    def cmd_setoption(self, line: str) -> None:
        tokens = line.split()
        if len(tokens) < 3 or tokens[1] != "name":
            self.error("expected 'setoption name <N> value <V>'")
            return
        if "value" in tokens[3:]:
            v_at = tokens.index("value", 3)
            name = " ".join(tokens[2:v_at])
            value = " ".join(tokens[v_at + 1 :])
        else:
            name, value = " ".join(tokens[2:]), ""
        key = name.lower()

        def spin(lo: int, hi: int) -> int | None:
            try:
                v = int(value)
            except ValueError:
                self.error(f"option {name}: {value!r} is not an integer")
                return None
            if not lo <= v <= hi:
                self.error(f"option {name}: {v} outside {lo}..{hi}")
                return None
            return v

        if key == "ruleset":
            if value.lower() != "kazakh":
                self.error(f'unsupported ruleset "{value}" (only kazakh)')
        elif key == "checkpoint":
            try:
                self.load_network(value)
            except Exception as exc:  # keep the previous network
                self.error(f"cannot load checkpoint {value!r}: {exc}")
        elif key == "simulations":
            v = spin(1, MAX_SIMULATIONS)
            if v is not None:
                self.simulations = v
        elif key == "parallelleaves":
            v = spin(1, MAX_PARALLEL_LEAVES)
            if v is not None:
                self.parallel_leaves = v
        elif key == "threads":
            v = spin(1, MAX_THREADS)
            if v is not None:
                self.threads = v
                torch.set_num_threads(v)
        elif key == "rules":
            if value.lower() in ("native", "kazakh"):
                self.rules = value.lower()
            else:
                self.error(f"option Rules: {value!r} is not native or kazakh")
        elif key == "seed":
            v = spin(0, MAX_SEED)
            if v is not None:
                self.seed = v
                set_seed(v)
        else:
            self.error(f"unknown option {name!r}")

    def cmd_position(self, args: list[str]) -> None:
        if not args:
            self.error("position needs startpos or tkfen")
            return
        if args[0] == "startpos":
            pos = kr.Position.initial()
            rest = args[1:]
        elif args[0] == "tkfen":
            if len(args) < 8:
                self.error("tkfen needs 7 fields")
                return
            try:
                pos = kr.Position.from_tkfen(" ".join(args[1:8]))
            except kr.NotationError as exc:
                self.error(f"bad tkfen: {exc}")
                return
            rest = args[8:]
        else:
            self.error(f"position: unknown keyword {args[0]!r}")
            return
        if rest and rest[0] != "moves":
            self.error(f"position: unexpected {rest[0]!r}")
            return
        seen = [pos.copy()]
        for text in rest[1:]:
            if pos.is_terminal() is not None:
                self.error(f"move {text} after the end of the game")
                return
            try:
                move = pos.parse_move(text)
            except kr.NotationError as exc:
                self.error(f"illegal move {text}: {exc}")
                return
            pos = pos.play(move)
            seen.append(pos.copy())
        for p in seen:
            self.history.record(p)
        self.pos = pos

    def cmd_go(self, args: list[str]) -> None:
        self.go_responded = False
        params: dict[str, int] = {}
        i = 0
        while i < len(args):
            tok = args[i]
            if tok in ("movetime", "nodes", "depth", "wtime", "btime", "winc", "binc") and i + 1 < len(args):
                try:
                    params[tok] = int(args[i + 1])
                except ValueError:
                    self.error(f"go: bad value for {tok}")
                    self.send_bestmove("none")
                    return
                i += 2
            else:
                i += 1  # infinite, or anything unknown: fall back to Simulations

        t_go = time.perf_counter()
        pos = self.pos
        legal = pos.legal_moves()
        if pos.is_terminal() is not None or not legal:
            self.send_bestmove("none")
            return

        movetime = params.get("movetime")
        if movetime is None and "nodes" not in params:
            remaining = params.get("wtime" if pos.side == kr.WHITE else "btime")
            if remaining is not None:
                inc = params.get("winc" if pos.side == kr.WHITE else "binc", 0)
                movetime = max(1, min(remaining // 20 + inc // 2, remaining - 30))
        if "nodes" in params:
            sims = max(1, min(params["nodes"], MAX_SIMULATIONS))
        elif movetime is not None:
            sims = self.sims_for_movetime(movetime)
        else:
            sims = self.simulations

        self.history.record(pos)
        frames = self.history.frames(pos)
        deadline = None if movetime is None or "nodes" in params else MOVETIME_FRACTION * movetime
        move, pi, root_q, elapsed_ms, visits = self._search(pos, frames, sims, t_go, deadline)
        total_ms = elapsed_ms

        sample = max(0.01, (total_ms - self.overhead_ms) / max(1, visits))
        self.ms_per_sim = (1 - EMA_ALPHA) * self.ms_per_sim + EMA_ALPHA * sample

        if move not in legal:
            best = max(legal, key=lambda a: float(pi[a]))
            self.error(
                f"search chose move {move + 1} which is illegal under kazakh_rules; playing {best + 1}"
            )
            move = best

        notation = pos.move_to_notation(move)
        score = max(-32768, min(32767, int(round(root_q * 1000))))
        nps = int(visits * 1000 / elapsed_ms) if elapsed_ms > 0 else 0
        self.send(
            f"info depth 1 nodes {visits} time {int(round(elapsed_ms))} nps {nps} score {score} pv {notation}"
        )
        self.send_bestmove(notation)
        self.log(
            f"ply {pos.ply} sims {sims} visits {visits} search {elapsed_ms:.0f} ms go {total_ms:.0f} ms "
            f"(budget {movetime}, {elapsed_ms / sims:.2f} ms/sim, "
            f"ema {self.ms_per_sim:.2f}) rootQ {root_q:+.3f} -> {notation}"
        )
        # TKP (like UCI) keeps the position set by `position`; the position
        # after our move only feeds the history frames of the next `go`.
        self.history.record(pos.play(move))


def main(argv: list[str] | None = None) -> int:
    parser = argparse.ArgumentParser(description=__doc__.splitlines()[0])
    parser.add_argument("--log", action="store_true", help="write diagnostics to stderr")
    args = parser.parse_args(argv)

    proto_out = io.TextIOWrapper(sys.stdout.buffer, encoding="ascii", errors="replace", newline="\n")
    # Keep stray prints of third-party code off the protocol channel.
    sys.stdout = sys.stderr if args.log else open(os.devnull, "w")

    bridge = Bridge(proto_out, log_enabled=args.log)
    real_stderr = sys.stderr
    if not args.log:
        # gym prints an unmaintained/NumPy 2 notice to stderr on import.
        sys.stderr = open(os.devnull, "w")
    try:
        bridge.start()
    except Exception as exc:
        print(f"tkp_bridge: startup failed: {exc!r}", file=real_stderr, flush=True)
        return 1
    finally:
        sys.stderr = real_stderr

    stdin = io.TextIOWrapper(sys.stdin.buffer, encoding="utf-8", errors="replace")
    while True:
        line = stdin.readline()
        if not line:
            break
        bridge.log(f"<< {line.strip()}")
        try:
            if not bridge.handle(line.strip()):
                break
        except Exception as exc:  # never die mid-session on a single command
            traceback.print_exc(file=sys.stderr)
            bridge.error(f"internal: {exc!r}")
            if line.split() and line.split()[0] == "go" and not bridge.go_responded:
                bridge.send_bestmove("none")
    return 0


if __name__ == "__main__":
    sys.exit(main())
