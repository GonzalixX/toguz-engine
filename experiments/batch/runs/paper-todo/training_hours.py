import json,glob,re,collections,os
tot=collections.defaultdict(float); n=collections.Counter(); keys=set()
for f in glob.glob('data/nets/kazakh/*.train.json'):
    try: d=json.load(open(f,encoding='utf-8'))
    except Exception: continue
    ep=d.get('epochs') or d.get('series') or []
    s=0.0
    for e in ep:
        if isinstance(e,dict):
            keys|=set(e.keys())
            for k in ('duration_seconds','seconds','elapsed_s'):
                if k in e: s+=float(e[k]); break
    name=os.path.basename(f)[:-len('.train.json')]
    camp=re.match(r'([a-z]+[0-9]*[a-z]*)',name).group(1)
    tot[camp]+=s; n[camp]+=1
print(sorted(keys)[:40])
for c in sorted(tot,key=lambda c:-tot[c])[:20]: print(f"{c:12} nets={n[c]:3} train_h={tot[c]/3600:6.2f}")
print("TOTAL train h", round(sum(tot.values())/3600,2), "nets", sum(n.values()))
