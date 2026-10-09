"""Analysis of the v1 opening book (fb311c-gen20) vs the old az-gen7 book.
Input: JSON lines from bins/tk-tools/examples/book_dump.rs. Run from this folder."""
import json, math, collections
def load(p):
    return {tuple(r["moves"]): r for r in map(json.loads, open(p))}
new = load("fb311c-gen20.jsonl"); old = load("az-gen7-all9.jsonl")
root = ()
def ranked(r): return sorted(r["entries"], key=lambda e: -e[1])
print("== Root, new book (value = completed Q, White's view)")
for m, w in ranked(new[root]): print(f"  {m:>4} {w/10000:+.3f}")
print("== Root, old book (az-gen7, hundredths of a stone)")
for m, w in ranked(old[root]): print(f"  {m:>4} {w/100:+.2f} stones")
# principal variation
pv=[]; k=root
while k in new:
    m,w=ranked(new[k])[0]; pv.append((m,w)); k=k+(m,)
print("== Main line (both sides best):", " ".join(m for m,_ in pv), f"({len(pv)} plies)")
print("   values:", " ".join(f"{w/10000:+.2f}" for _,w in pv[:30]))
# reach
TAU=0.05
reach={root:1.0}
order=sorted(new, key=len)
for k in order:
    r=reach.get(k)
    if r is None: continue
    es=new[k]["entries"]; mx=max(w for _,w in es)/1e4
    z=[math.exp((w/1e4-mx)/TAU) for _,w in es]; s=sum(z)
    for (m,_),zi in zip(es,z):
        c=k+(m,)
        if c in new: reach[c]=max(reach.get(c,0), r*zi/s)
print("== Positions per ply (new):", dict(sorted(collections.Counter(len(k) for k in new).items())))
print("== Best reply of Black to each first move (new book):")
for m,w in ranked(new[root]):
    k=(m,)
    if k in new:
        bm,bw=ranked(new[k])[0]; print(f"  1.{m} ({w/1e4:+.3f})  best reply {bm} ({bw/1e4:+.3f} for Black), {len(new[k]['entries'])} replies, positions under: {sum(1 for kk in new if kk[:1]==k)}")
print("== Top 15 lines by reach:")
for k,r in sorted(reach.items(), key=lambda x:-x[1])[:15]:
    print(f"  {r:.3f}  {' '.join(k) or '(start)'}")
# decidedness
best=[ranked(r)[0][1]/1e4 for r in new.values()]
for t in (0.2,0.5,0.9,0.999): print(f"  |best value| > {t}: {sum(abs(b)>t for b in best)} of {len(best)}")
# tuzdik on main line and in book
tz=[(i,m) for i,(m,_) in enumerate(pv) if m.endswith('x')]
print("== Tuzdik moves on the main line (ply, move):", tz)
cnt=collections.Counter()
for k,r in new.items():
    m=ranked(r)[0][0]
    if m.endswith('x'): cnt[m]+=1
print("== Tuzdik-making best moves in the book, by landing pit (second digit):", dict(sorted(collections.Counter(m[1] for m in cnt.elements()).items())))
# 76 line and 36x
k=("76",)
if k in new:
    print("== After 1.76, Black's moves:", [(m,f"{w/1e4:+.3f}") for m,w in ranked(new[k])])
# agreement with old book on shared positions
shared=[k for k in old if k in new]
agree=sum(ranked(old[k])[0][0]==ranked(new[k])[0][0] for k in shared)
print(f"== Old vs new: {len(shared)} shared positions, best move agrees in {agree}")
# first-move ordering correlation (Spearman)
nr=[m for m,_ in ranked(new[root])]; orr=[m for m,_ in ranked(old[root])]
d=sum((nr.index(m)-orr.index(m))**2 for m in nr); n=len(nr)
print(f"== Spearman(new, old) on first moves: {1-6*d/(n*(n*n-1)):+.2f}")
sh=["76","43","87","21","32","54","65","98","19"]  # Shambayev's order (ties within groups kept in his listing order)
d=sum((nr.index(m)-sh.index(m))**2 for m in nr)
print(f"== Spearman(new, Shambayev listing) on first moves: {1-6*d/(n*(n*n-1)):+.2f}")
d=sum((orr.index(m)-sh.index(m))**2 for m in orr)
print(f"== Spearman(old, Shambayev listing) on first moves: {1-6*d/(n*(n*n-1)):+.2f}")
