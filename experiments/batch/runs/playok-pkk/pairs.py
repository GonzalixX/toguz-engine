"""Same-side value series (before our moves) for the 2026-10-18 PlayOK games; run from the repo root."""
import re, sys
pat = re.compile(r'^\s*(\d+)\.\s+(white|black)\s+\S+\s+(\S+)\s+\(\S+ \S+\s+(\S+)\s+\S+\s+([+-][\d.]+)\)')
D='experiments/batch/runs/playok-pkk'
G={'G1':('playok-101-20261018-131126-g1-110','white',21),'G2':('playok-101-20261018-132147-g1-62','black',18),'G3':('playok-101-20261018-132700-g2-123','black',18)}
for net in ('fb311c-gen20','fb36-res3'):
  for g,(f,us,bl) in G.items():
    rows=[]
    for l in open(f'{D}/{f}.{net}.txt',encoding='utf-8',errors='replace'):
        m=pat.match(l)
        if m: rows.append((int(m[1]),m[2],float(m[5])/162*(1 if m[2]==us else -1)))
    ours=[(p,v) for p,c,v in rows if c==us]   # value before OUR moves (we to move)
    opp=[(p,v) for p,c,v in rows if c!=us]
    first_srch=bl+2
    vb=dict(ours); vo=dict(opp)
    def cross(series,t):
        for p,v in series:
            if v<=t: return p
    print(net,g,'us-to-move: before last book move (ply %d) %+.3f, before first searched (ply %d) %+.3f'%(bl,vb[bl],first_srch,vb[first_srch]),
          '| opp-to-move after book (ply %d) %+.3f'%(bl+1,vo[bl+1]),
          '| us-to-move crosses -0.5 at',cross(ours,-0.5),'-0.9 at',cross(ours,-0.9),
          '| opp-to-move crosses -0.5 at',cross(opp,-0.5),'-0.9 at',cross(opp,-0.9))
    # pair steps on us-to-move series (step k = effect of our move + their reply)
    steps=sorted([(ours[i][1]-ours[i+1][1],ours[i][0]) for i in range(len(ours)-1) if ours[i][1]>-0.9],reverse=True)[:5]
    print('   largest us-to-move pair losses (ply of our move):',[(p,round(d,3)) for d,p in steps])
    if g=='G1':
        print('   book-line us-to-move:',[(p,round(v,3)) for p,v in ours if p<=25])
    else:
        print('   book-line us-to-move:',[(p,round(v,3)) for p,v in ours if p<=22])
    seg=[v for p,v in ours if first_srch<=p<=45]
    print('   mean pair step plies %d-45: %+.3f'%(first_srch,(seg[-1]-seg[0])/(len(seg)-1)))
