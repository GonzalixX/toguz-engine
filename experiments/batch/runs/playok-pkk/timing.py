"""2026-10-18 PlayOK games against pkk1316g: per-move clocks and think times.

Reads the bot's frame logs (data/games/playok/session-*.jsonl, gitignored): the
server's 90 frames (whole-second clocks, kazans) and our outgoing 92 frames
(think time in tenths). Compares each searched move with the trivial manager
(remaining/20 + inc/2 on the clock minus the bot's 800 ms, then az's reserve).
Run from the repository root: python experiments/batch/runs/playok-pkk/timing.py
"""
import json, sys, statistics as st
def rows(path):
    out=[]; last=None; pend=None; think={}
    for l in open(path):
        r=json.loads(l); f=json.loads(r['frame']); i=f.get('i',[])
        if not i or len(i)<2 or i[1]!=101: continue
        if i[0]==92 and r['dir']=='in' and f.get('s'): pend=(r['t'],f['s'][0])
        elif i[0]==92 and r['dir']=='out': think[len(out)]=i[4]
        elif i[0]==90 and pend:
            k0,c0,k1,c1=i[-4:]; t,mv=pend
            out.append(dict(mv=mv,k=(k0,k1),c=(c0,c1),dt=t-last if last else None,ds=think.get(len(out))))
            last=t; pend=None
    return out
P='data/games/playok/session-20261018-%s.jsonl'
a=rows(P%'131126'); b=rows(P%'132147'); c=rows(P%'132700')
games={'G1 (131126, white, TreeMB 256)':(a[:110],0,None),
       'G2 (132147, black, 256 MB to ply 20, 2528 MB after)':(a[110:]+b,0,a[109]),
       'G3 (132700 g2, black, full config)':(c[3:],0,c[2])}
for name,(g,us,prev) in games.items():
    print('==',name,'plies',len(g))
    ours=[];opp=[];pred=[]
    for n,r in enumerate(g):
        if r['ds'] is not None:
            before = g[n-1]['c'][us] if n>0 else 300
            ours.append((n,r['ds']/10,r['dt']))
            R=before*1000-800; bb=R/20+1000; s=bb-min(10+bb/100,bb/2)
            if r['ds']>2: pred.append((n,before,s/1000,r['ds']/10,r['dt']))
        elif n>0: opp.append((n,r['dt']))
    book=[x for x in ours if x[1]<=0.2]
    srch=[x for x in ours if x[1]>0.2]
    print(' our moves',len(ours),'book-speed',len(book),'searched',len(srch),
          'think sum %.0f s mean %.2f'%(sum(x[1] for x in srch),st.mean(x[1] for x in srch)))
    print(' first searched ply (0-based)',srch[0][0],'think %.1f'%srch[0][1],' last %.1f'%srch[-1][1])
    print(' opp moves',len(opp),'sum %.0f s mean %.2f median %.2f'%(sum(x[1] for x in opp),st.mean(x[1] for x in opp),st.median(x[1] for x in opp)))
    err=[abs(p[2]-p[3]) for p in pred]; err2=[p[4]-p[3] for p in pred if p[4]]
    print(' formula: mean|pred-ds| %.2f s max %.2f ; wall dt - ds mean %.2f max %.2f'%(st.mean(err),max(err),st.mean(err2),max(err2)))
    print(' clocks at end (us, opp):',g[-1]['c'][us],g[-1]['c'][1-us],' kazans (us,opp)',g[-1]['k'][us],g[-1]['k'][1-us], 'before last', g[-2]['k'][us], g[-2]['k'][1-us])
    # quartiles of our think by game phase
    q=len(srch)//4
    print(' our think by quarter of searched moves:',['%.1f'%st.mean(x[1] for x in srch[i*q:(i+1)*q]) for i in range(4)])
    print(' opp think by quarter:',['%.1f'%st.mean(x[1] for x in opp[i*(len(opp)//4):(i+1)*(len(opp)//4)]) for i in range(4)])
    print(' sample pred:',[('%d'%p[0],p[1],'%.2f'%p[2],p[3]) for p in pred[::10]])
