# Step 2b/3: wide-box refit (v1w) and fit with the freed fixed constants (v3), warm-started from v1.
import sys, os, json, pickle, time
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import numpy as np
import fit
from fit import evaluate, cma, pack, rows_of, FR, DEFAULT
from synth import Synth

WIDE = dict(fscale=(0.6, 1.6, 'lin'), f2scale=(0.5, 1.5, 'lin'), closing=(0.02, 0.375, 'lin'), tilt=(-24, 24, 'lin'), h1=(-24, 24, 'lin'),
            breath=(0.0, 6.0, 'lin'), vdepth=(0.0, 300.0, 'lin'), vrate=(2.0, 9.0, 'lin'), attack=(5.0, 1500.0, 'log'))
PROBE = dict(pflutter=(0.0, 0.2, 'lin', 0.04), pdrift=(0.0, 40.0, 'lin', 4.0), pjitter=(0.0, 40.0, 'lin', 12.0), pshimmer=(0.0, 0.2, 'lin', 0.06),
             pvtilt=(0.0, 1.0, 'lin', 0.2), pwander=(0.0, 0.1, 'lin', 0.03), popening=(0.2, 0.75, 'lin', None), pbw=(0.5, 2.5, 'log', 1.0),
             pbw1=(0.5, 2.5, 'log', 1.0), pfund=(0.0, 0.5, 'lin', None), ppuff=(0.0, 20.0, 'lin', 6.0), pjpuff=(0.0, 4.0, 'lin', 1.0))
OPENING = {'male': 0.495, 'female': 0.625}; FUND = {'male': 0.1, 'female': 0.0}
SINGER = ['fscale', 'f2scale', 'closing', 'tilt', 'h1', 'breath', 'vdepth', 'vrate', 'attack']

def tounit(lo, hi, kind, v):
    if kind == 'log': return (np.log(v) - np.log(lo)) / (np.log(hi) - np.log(lo))
    return (v - lo) / (hi - lo)
def fromunit(lo, hi, kind, u):
    u = float(np.clip(u, 0, 1))
    if kind == 'log': return float(np.exp(np.log(lo) + u * (np.log(hi) - np.log(lo))))
    return lo + u * (hi - lo)

EXTRA = dict(pocents=(-150.0, 80.0, 'lin', -30.0), poglide=(20.0, 400.0, 'log', 100.0))
def names_of(variant):
    if variant == 'v3': return SINGER + list(PROBE)
    if variant.startswith('vfc'): return [n for n in SINGER if n != 'tilt']
    if variant == 'vo': return SINGER + list(EXTRA)
    return list(SINGER)
def src_of(variant):
    if variant == 'v1w': return 'v1'
    if variant.startswith('vfc') or variant.startswith('vff') or variant == 'vo': return 'v1n'
    return 'v1w'
def spec(n, sex):
    if n in WIDE: return WIDE[n]
    if n in EXTRA: return EXTRA[n][:3]
    lo, hi, kind, d = PROBE[n]
    return lo, hi, kind
def default_of(n, sex, base):
    if n in base: return base[n]
    if n in EXTRA: return EXTRA[n][3]
    if n == 'popening': return OPENING[sex]
    if n == 'pfund': return FUND[sex]
    return PROBE[n][3]

def args_of(variant, u, sex, v, hz, ms, hb, seed):
    names = names_of(variant); p = {}
    for i, n in enumerate(names):
        lo, hi, kind = spec(n, sex); p[n] = fromunit(lo, hi, kind, u[i])
    a = dict(sex=sex, hz=float(hz), ms=int(ms), seed=seed, highband=int(hb), vshare=1.0, vowel=v, pwide=1)
    a.update(p); a['fscale'] = p['fscale']
    if variant.startswith('vfc'):
        a['tilt'] = 0.0; p['tilt'] = 0.0
        if float(variant[3:]) > 0: a['pfc'] = float(variant[3:])
    if variant.startswith('vff'): a['pfc'] = float(variant[3:])
    return a, p

_S = {}
def worker(task):
    import traceback
    try: return worker_(task)
    except Exception:
        _S.pop('synth', None)
        return dict(id=task[0], variant=task[1], hb=task[2], error=traceback.format_exc()[-600:], score=float('nan'))

def worker_(task):
    sid, variant, hb, gens, pop, base_file = task
    vname, vseed = variant, 1
    if len(variant) == 4 and variant.startswith('v3s'): vseed = int(variant[3]); variant = 'v3'
    if 'synth' not in _S:
        _S['synth'] = Synth(); _S['feats'] = fit.load_feats(); _S['rows'] = {r['id']: r for r in rows_of()}
    synth = _S['synth']; fr = _S['feats'][sid]; r = _S['rows'][sid]
    sex, v, hz = r['sex'], r['vowel'], float(r['f0'])
    ms = int(round((float(r['t_off']) - float(r['t_on'])) * 1000))
    # warm start: the v1 result for this sample and hb, or the last variant's result
    prev = None
    for l in open(base_file):
        q = json.loads(l)
        if 'error' not in q and q['id'] == sid and q['variant'] == src_of(variant) and q['hb'] == hb: prev = q
    if prev is None: raise RuntimeError('no warm start for %s %s' % (sid, hb))
    base = dict(prev['params'])
    if variant in ('v3', 'v1n') and fr['pmod2'][1] >= 6.0 and np.isfinite(fr['vib_rate']): base['vrate'] = float(np.clip(fr['vib_rate'], 2.0, 9.0))
    if variant == 'vo': base['pocents'] = float(np.clip(fr['onset_ct'], -150, 80)) if np.isfinite(fr['onset_ct']) else -30.0
    names = names_of(variant)
    x0 = []
    for n in names:
        lo, hi, kind = spec(n, sex)
        x0.append(tounit(lo, hi, kind, np.clip(default_of(n, sex, base), lo, hi) if kind != 'log' else max(lo, min(hi, default_of(n, sex, base)))))
    rng = np.random.default_rng(98 + vseed); t0 = time.time()
    def obj(u):
        a, _ = args_of(variant, u, sex, v, hz, ms, hb, vseed)
        d, _ = evaluate(synth, a, fr)
        return 50.0 if d is None else d['total']
    best, hist = cma(obj, x0, 0.15, pop, gens, rng)
    a, p = args_of(variant, best[1], sex, v, hz, ms, hb, vseed)
    d, fs = evaluate(synth, a, fr)
    ds = []
    for sd in [2, 3, 4, 5, 6]:
        a2 = dict(a); a2['seed'] = sd
        d2, _ = evaluate(synth, a2, fr)
        if d2: ds.append(pack(d2))
    return dict(id=sid, variant=vname, hb=hb, params=p, score=d['total'], dist=pack(d), seeds=ds, secs=time.time() - t0, ms=ms, hz=hz)

if __name__ == '__main__':
    import concurrent.futures as cf, multiprocessing as mp
    out, variant, nproc, gens, pop = sys.argv[1], sys.argv[2], int(sys.argv[3]), int(sys.argv[4]), int(sys.argv[5])
    base_file = out  # results and warm starts live in the same jsonl
    done = set(); rows_done = [json.loads(l) for l in open(out)]
    for r in rows_done: done.add((r['id'], r['variant'], r['hb']))
    tasks = []
    for r in rows_of():
        sid = r['id']
        src = src_of(variant)
        for hb in (0, 1):
            ok = [q for q in rows_done if q['id'] == sid and q['variant'] == src and q['hb'] == hb and 'error' not in q]
            if not ok: continue
            # only the better high-band setting of v1
            if variant == 'v1w':
                other = [q for q in rows_done if q['id'] == sid and q['variant'] == 'v1' and q['hb'] == 1 - hb and 'error' not in q]
                if other and other[0]['score'] < ok[0]['score']: continue
            elif variant == 'v3':
                other = [q for q in rows_done if q['id'] == sid and q['variant'] == 'v1w' and q['hb'] == 1 - hb and 'error' not in q]
                if other and other[0]['score'] < ok[0]['score']: continue
            if (sid, variant, hb) not in done: tasks.append((sid, variant, hb, gens, pop, base_file))
    if len(sys.argv) > 6 and sys.argv[6] != 'all': tasks = [t for t in tasks if t[0] in sys.argv[6].split(',')]
    print(len(tasks), 'tasks', flush=True)
    with cf.ProcessPoolExecutor(nproc, mp_context=mp.get_context('spawn')) as ex:
        for fu in cf.as_completed([ex.submit(worker, t) for t in tasks]):
            res = fu.result()
            with open(out, 'a') as fh: fh.write(json.dumps(res) + '\n')
            print(res['id'], res['variant'], res['hb'], '%.2f' % res['score'], '%.0fs' % res.get('secs', 0), res.get('error', '')[-300:], flush=True)
