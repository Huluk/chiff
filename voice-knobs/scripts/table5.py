# Median total and groups per variant, by sex and pitch, from a fit jsonl.
# usage: table5.py OUT variant[,variant...] [ids-file-filter: train|validation|all]
import sys, os, json
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import numpy as np
from fit2 import rows_of
G = ['total', 'd_env', 'd_harm', 'd_noise', 'd_mod', 'd_onset', 'd_fine']
out, variants = sys.argv[1], sys.argv[2].split(',')
split = sys.argv[3] if len(sys.argv) > 3 else 'all'
meta = {r['id']: r for r in rows_of() if split == 'all' or r.get('split', 'train') == split}
best = {}
for l in open(out):
    q = json.loads(l)
    if 'error' in q or q['variant'] not in variants or q['id'] not in meta: continue
    k = (q['variant'], q['id'])
    if k not in best or q['score'] < best[k]['score']: best[k] = q
common = set.intersection(*[{i for (v, i) in best if v == w} for w in variants])
def sub(name, f):
    ids = [i for i in common if f(meta[i])]
    if not ids: return
    print('| %s | %d |' % (name, len(ids)), end='')
    for w in variants:
        vals = [best[(w, i)]['dist'] for i in ids]
        seeds = [np.mean([s['total'] for s in best[(w, i)].get('seeds', [])] or [np.nan]) for i in ids]
        print(' %s: %s (seeds %.2f) |' % (w, ' '.join('%.2f' % np.median([d[g] for d in vals]) for g in G), np.nanmedian(seeds)), end='')
    print()
print('groups:', ' '.join(G))
hi = lambda r: float(r['f0']) >= (600 if r['sex'] == 'female' else 300)
sub('all', lambda r: True)
sub('women', lambda r: r['sex'] == 'female'); sub('men', lambda r: r['sex'] == 'male')
sub('women f0>=600', lambda r: r['sex'] == 'female' and hi(r)); sub('women f0<600', lambda r: r['sex'] == 'female' and not hi(r))
sub('men f0>=300', lambda r: r['sex'] == 'male' and hi(r)); sub('men f0<300', lambda r: r['sex'] == 'male' and not hi(r))
