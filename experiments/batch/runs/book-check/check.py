"""Book vs live search at long-control budgets (roadmap §10 item 7).

For each book position on plausible lines (each move one of its parent's two best
entries, up to MAX_PLY), the engine WITHOUT book searches LIVE_NODES with the long net
`fb36-res3` (what a live move at 5m+5s plays from 1 s on; 2 M simulations, twice the
book's 1 M with the champion, the low end of a 5m+5s move); when its move differs from
the book's best, both resulting positions are searched REF_NODES each with the same net
and compared from the mover's side, by that net and by the champion `fb311c-gen20` (the net
the book was built with), so a book move only counts as worse when both referees agree. Fixed nodes: deterministic and immune to machine
load (the tablebases load blocking at fixed nodes). Journal: one JSON line per position;
re-running resumes."""
import json, subprocess, sys, time
from pathlib import Path

REPO = Path(__file__).resolve().parents[4]
BOOK = REPO / "experiments/paper/book/fb311c-gen20-v1.1.jsonl"
OUT = Path(__file__).with_name("results.jsonl")
MAX_PLY = int(sys.argv[1]) if len(sys.argv) > 1 else 10  # -1: every position our engine can use; -2: only the opponent's two best replies
LIMIT = int(sys.argv[2]) if len(sys.argv) > 2 else 10**9
LIVE_NODES, REF_NODES = 2_000_000, 6_000_000


class Engine:
    def __init__(self, net="fb36-res3"):
        self.p = subprocess.Popen([str(REPO / "target/release/tk-engine.exe")], stdin=subprocess.PIPE,
                                  stdout=subprocess.PIPE, text=True, bufsize=1, cwd=str(REPO))
        self.send("tkp"); self.until("tkpok")
        d = REPO / "data"
        for k, v in (("NetFile", d / f"nets/kazakh/{net}.safetensors"), ("LongNetFile", ""),
                     ("TbPath", d / "tablebases/kazakh"), ("BookFile", ""), ("Threads", 8),
                     ("TreeMB", 4096)):
            self.send(f"setoption name {k} value {v}")
        self.send("isready"); self.until("readyok")

    def send(self, s):
        self.p.stdin.write(s + "\n"); self.p.stdin.flush()

    def until(self, prefix):
        out = []
        while True:
            line = self.p.stdout.readline()
            if not line:
                raise RuntimeError("engine died")
            line = line.strip(); out.append(line)
            if line.startswith(prefix):
                return out

    def search(self, moves, nodes):
        self.send("newgame")
        self.send("position startpos" + (" moves " + " ".join(moves) if moves else ""))
        self.send(f"go nodes {nodes}")
        out = self.until("bestmove")
        sc = [l for l in out if " score " in l]
        score = int(sc[-1].split(" score ")[1].split()[0]) if sc else None
        return out[-1].split()[1], score


def our_positions(replies=None):
    """Book positions our engine can consult: on our turn it plays the book's best, on the
    opponent's turn any book entry (2,041 of 17,626), or only its `replies` best ones
    (2: 816 positions, where games really go); as White and as Black."""
    rows = [json.loads(l) for l in open(BOOK, encoding="utf-8")]
    by = {tuple(r["moves"]): r for r in rows}
    sel, seen = [], set()
    def walk(moves, our_white):
        r = by.get(tuple(moves))
        if r is None:
            return
        if r["white_to_move"] == our_white:
            if tuple(moves) not in seen:
                seen.add(tuple(moves))
                sel.append(r)
            walk(moves + [max(r["entries"], key=lambda e: e[1])[0]], our_white)
        else:
            for mv, _ in sorted(r["entries"], key=lambda e: -e[1])[:replies]:
                walk(moves + [mv], our_white)
    walk([], True)
    walk([], False)
    return sorted(sel, key=lambda r: r["ply"])


def positions():
    if MAX_PLY < 0:
        return our_positions(None if MAX_PLY == -1 else -MAX_PLY)
    rows = [json.loads(l) for l in open(BOOK, encoding="utf-8")]
    by = {tuple(r["moves"]): r for r in rows}
    sel = []
    def walk(moves):
        r = by.get(tuple(moves))
        if r is None or r["ply"] > MAX_PLY:
            return
        sel.append(r)
        for mv, _ in sorted(r["entries"], key=lambda e: -e[1])[:2]:
            walk(moves + [mv])
    walk([])
    return sel


def same(a, b):
    return a.rstrip("x") == b.rstrip("x")


def main():
    done = set()
    if OUT.exists():
        done = {tuple(json.loads(l)["moves"]) for l in open(OUT, encoding="utf-8")}
    eng = Engine()
    champ = Engine("fb311c-gen20")  # second referee: the net the book was built with (no same-net bias)
    n = 0
    for r in positions():
        if tuple(r["moves"]) in done:
            continue
        if n >= LIMIT:
            break
        n += 1
        book_best, book_w = max(r["entries"], key=lambda e: e[1])
        t0 = time.time()
        live_best, live_score = eng.search(r["moves"], LIVE_NODES)
        rec = {"moves": r["moves"], "ply": r["ply"], "book_best": book_best, "book_value": book_w / 10000,
               "live_best": live_best, "live_score": live_score, "agree": same(book_best, live_best)}
        if not rec["agree"]:
            # value of each resulting position for the side that moved = minus the opponent's score
            _, s_book = eng.search(r["moves"] + [book_best], REF_NODES)
            _, s_live = eng.search(r["moves"] + [live_best], REF_NODES)
            rec["ref_book"] = None if s_book is None else -s_book / 16200
            rec["ref_live"] = None if s_live is None else -s_live / 16200
            _, c_book = champ.search(r["moves"] + [book_best], REF_NODES)
            _, c_live = champ.search(r["moves"] + [live_best], REF_NODES)
            rec["champ_book"] = None if c_book is None else -c_book / 16200
            rec["champ_live"] = None if c_live is None else -c_live / 16200
        rec["seconds"] = round(time.time() - t0, 1)
        with open(OUT, "a", encoding="utf-8") as f:
            f.write(json.dumps(rec) + "\n")
        print(json.dumps(rec), flush=True)
    eng.send("quit")
    champ.send("quit")


if __name__ == "__main__":
    main()
