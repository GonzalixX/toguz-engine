"""Value curve from one side's point of view out of a `tk-play analyse` report.

az prints the expected result times 162; this divides it back to [-1, +1] and
lists the drops between consecutive positions (see the 2026-10-18 log for why
single drops below ~0.15 are noise).
"""
import re, sys
# usage: curve.py report.txt our_colour(white|black) book_last_ply(1-based, our last book move) [think file]
rep, us, book_last = sys.argv[1], sys.argv[2], int(sys.argv[3])
pat = re.compile(r'^\s*(\d+)\.\s+(white|black)\s+\S+\s+(\S+)\s+\(\S+ \S+\s+(\S+)\s+\S+\s+([+-][\d.]+)\)')
rows = []
for l in open(rep, encoding='utf-8', errors='replace'):
    m = pat.match(l)
    if m:
        ply, col, played, pref, val = int(m[1]), m[2], m[3], m[4], float(m[5])
        rows.append((ply, col, played, pref, val / 162))
# our-perspective value before each ply
ours = [(p, c, pl, pr, v if c == us else -v) for p, c, pl, pr, v in rows]
print('ply mover played pref  V(us,before)')
drops = []
for i, (p, c, pl, pr, v) in enumerate(ours):
    nxt = ours[i + 1][4] if i + 1 < len(ours) else None
    d = (v - nxt) if nxt is not None else None
    tag = ('US' if c == us else 'op') + (' book' if c == us and p <= book_last else '')
    if d is not None: drops.append((d, p, tag, pl, pr, v, nxt))
    print(f'{p:4d} {tag:7s} {pl:4s} {pr:4s} {v:+.3f}' + (f'  drop {d:+.3f}' if d is not None and abs(d) >= 0.08 else '') + ('  *' if pl != pr else ''))
print('\nlargest drops on OUR moves (value before -> after, our view):')
for d, p, tag, pl, pr, v, n in sorted([x for x in drops if x[2].startswith('US')], reverse=True)[:8]:
    print(f'  ply {p} {tag} played {pl} pref {pr}: {v:+.3f} -> {n:+.3f} (drop {d:+.3f})')
print('largest gains for us on OPPONENT moves (their mistakes by our analysis):')
for d, p, tag, pl, pr, v, n in sorted([x for x in drops if x[2] == 'op'])[:5]:
    print(f'  ply {p} played {pl} pref {pr}: {v:+.3f} -> {n:+.3f}')
us_moves = [x for x in ours if x[1] == us and x[0] > book_last]
print('our searched moves', len(us_moves), 'match engine pref', sum(1 for x in us_moves if x[2] == x[3]))
