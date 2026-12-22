# v4 fits: all knobs and freed constants, signed onset slide, head F1 floor, with chiff's
# pitch rules lifted (head voice, breath and unsteadiness by pitch) and wider boxes.
# usage: fit5.py OUT variant nproc gens pop [ids|all] [warm-variant]
# variants: v4 (rules lifted), v4k (shipped rules, same boxes and slide, head F1 shipped),
#   v4r (v4 with the values not identifiable per sample fixed at the sex medians of v4)
import sys, os, json, pickle, time
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import numpy as np
import fit
import fit2
from fit2 import tounit, fromunit, evaluate, cma, pack, rows_of, FR, OPENING, FUND
from synth import Synth

BOX = dict(fscale=(0.6, 1.6, 'lin'), f2scale=(0.5, 1.5, 'lin'), closing=(0.02, 0.375, 'lin'), tilt=(-24, 24, 'lin'), h1=(-24, 24, 'lin'),
           breath=(0.0, 10.0, 'lin'), vdepth=(0.0, 300.0, 'lin'), vrate=(1.5, 10.0, 'lin'), attack=(5.0, 3000.0, 'log'),
           pflutter=(0.0, 0.3, 'lin'), pdrift=(0.0, 40.0, 'lin'), pjitter=(0.0, 40.0, 'lin'), pshimmer=(0.0, 0.2, 'lin'),
           pvtilt=(0.0, 1.5, 'lin'), pwander=(0.0, 0.1, 'lin'), popening=(0.2, 0.75, 'lin'), pbw=(0.25, 2.5, 'log'),
           pbw1=(0.5, 3.0, 'log'), pfund=(0.0, 0.5, 'lin'), ppuff=(0.0, 20.0, 'lin'), pjpuff=(0.0, 4.0, 'lin'),
           pocents=(-250.0, 250.0, 'lin'), poglide=(20.0, 600.0, 'log'), phf1=(0.9, 2.0, 'lin'))
START = dict(fscale=1.0, f2scale=1.0, tilt=0.0, h1=0.0, breath=1.0, vdepth=20.0, vrate=5.0, attack=300.0,
             pflutter=0.04, pdrift=4.0, pjitter=12.0, pshimmer=0.06, pvtilt=0.2, pwander=0.03, pbw=1.0, pbw1=1.0,
             ppuff=6.0, pjpuff=1.0, pocents=0.0, poglide=150.0)
HEAD_F1 = {'male': 1.1, 'female': 1.45}; CLOSING = {'male': 0.13, 'female': 0.29}
RULES = {'v4': dict(phead=1, pbrule=0, punrule=0), 'v4r': dict(phead=1, pbrule=0, punrule=0), 'v4k': {}}
FIXED_R = ['pdrift', 'pflutter', 'pwander', 'pbw', 'pbw1', 'pfund', 'pjpuff']
SRC = ('v4', 'v4r')

def cma_plateau(f, x0, sigma0, pop, gens, rng, patience=15, tol=0.02, least=30):
    """fit.cma, stopped once the best has improved by less than tol over patience generations."""
    hist = []
    def stop(h):
        return len(h) > max(least, patience) and h[-1 - patience] - h[-1] < tol
    return fit2.fit.cma_stop(f, x0, sigma0, pop, gens, rng, stop)

def names_of(variant):
    if variant == 'v4r': return [n for n in BOX if n not in FIXED_R]
    return [n for n in BOX if not (variant == 'v4k' and n == 'phf1')]

def start_of(n, sex):
    if n == 'popening': return OPENING[sex]
    if n == 'pfund': return FUND[sex]
    if n == 'phf1': return HEAD_F1[sex]
    if n == 'closing': return CLOSING[sex]
    return START[n]

def warm(out, sid, sex, src, singer=None):
    rows = [json.loads(l) for l in open(out)]
    srcs = SRC if src in SRC else (src,)
    own = [q for q in rows if q.get('id') == sid and q.get('variant') in srcs and 'error' not in q]
    if own: return dict(own[-1]['params']), own[-1]['hb']
    mine = [q['params'] for q in rows if q.get('variant') in srcs and 'error' not in q and singer and q['id'].split('-')[0] == singer]
    if len(mine) >= 2:
        keys = set().union(*mine)
        return {k: float(np.median([p[k] for p in mine if k in p])) for k in keys}, 1
    same = [q['params'] for q in rows if q.get('variant') in srcs and 'error' not in q and q['id'].startswith(sex)]
    if not same: return {}, 1
    keys = set().union(*same)
    return {k: float(np.median([p[k] for p in same if k in p])) for k in keys}, 1

_S = {}
def worker(task):
    import traceback
    try: return worker_(task)
    except Exception:
        _S.pop('synth', None)
        return dict(id=task[0], variant=task[1], hb=-1, error=traceback.format_exc()[-600:], score=float('nan'))

def worker_(task):
    sid, variant, gens, pop, out, src, fixed = task
    if 'synth' not in _S:
        _S['synth'] = Synth(); _S['feats'] = fit.load_feats(); _S['rows'] = {r['id']: r for r in rows_of()}
    synth = _S['synth']; fr = _S['feats'][sid]; r = _S['rows'][sid]
    sex, v, hz = r['sex'], r['vowel'], float(r['f0'])
    ms = int(round((float(r['t_off']) - float(r['t_on'])) * 1000))
    base, hb = warm(out, sid, sex, src, r['singer'])
    if fr['pmod2'][1] >= 6.0 and np.isfinite(fr['vib_rate']): base['vrate'] = float(fr['vib_rate'])
    if 'pocents' not in base and np.isfinite(fr.get('onset_ct', np.nan)): base['pocents'] = float(fr['onset_ct'])
    names = names_of(variant)
    x0 = []
    for n in names:
        lo, hi, kind = BOX[n]
        x0.append(tounit(lo, hi, kind, float(np.clip(base.get(n, start_of(n, sex)), lo, hi))))
    def args_of(u):
        p = {n: fromunit(*BOX[n], u[i]) for i, n in enumerate(names)}
        a = dict(sex=sex, hz=hz, ms=ms, seed=1, highband=int(hb), vshare=1.0, vowel=v, pwide=1)
        a.update(RULES[variant]); a.update(fixed.get(sex, {})); a.update(p)
        return a, p
    rng = np.random.default_rng(99); t0 = time.time()
    def obj(u):
        a, _ = args_of(u); d, _ = evaluate(synth, a, fr)
        return 50.0 if d is None else d['total']
    best, _h = (cma_plateau if variant == 'v4r' else cma)(obj, x0, 0.15, pop, gens, rng)
    a, p = args_of(best[1]); p.update(fixed.get(sex, {})); d, _ = evaluate(synth, a, fr)
    ds = []
    for sd in [2, 3, 4]:
        a2 = dict(a); a2['seed'] = sd; d2, _ = evaluate(synth, a2, fr)
        if d2: ds.append(pack(d2))
    return dict(id=sid, variant=variant, hb=hb, params=p, rules=RULES[variant], score=d['total'], dist=pack(d), seeds=ds,
                hist=[float(h) for h in _h], secs=time.time() - t0, ms=ms, hz=hz)

if __name__ == '__main__':
    import concurrent.futures as cf, multiprocessing as mp
    out, variant, nproc, gens, pop = sys.argv[1], sys.argv[2], int(sys.argv[3]), int(sys.argv[4]), int(sys.argv[5])
    only = None if len(sys.argv) < 7 or sys.argv[6] == 'all' else sys.argv[6].split(',')
    src = sys.argv[7] if len(sys.argv) > 7 else 'v3'
    done = {(q['id'], q['variant']) for q in map(json.loads, open(out)) if 'error' not in q}
    srcs = SRC if variant in SRC else (variant,)
    have = {q['id'] for q in map(json.loads, open(out)) if 'error' not in q and q['variant'] in srcs}
    todo = [r for r in rows_of() if r.get('split') != 'excluded' and (only is None or r['id'] in only) and (r['id'], variant) not in done and not (variant == 'v4r' and r['id'] in have)]
    rank = {}
    for r in todo: rank[r['id']] = sum(1 for q in todo[:todo.index(r)] if q['singer'] == r['singer'])
    ids = [r['id'] for r in sorted(todo, key=lambda r: (rank[r['id']], r['singer']))]
    fixed = {}
    if variant == 'v4r':
        v4 = [q for q in map(json.loads, open(out)) if 'error' not in q and q['variant'] == 'v4']
        for sex in ('female', 'male'):
            ps = [q['params'] for q in v4 if q['id'].startswith(sex)]
            fixed[sex] = {n: float(np.median([p[n] for p in ps])) for n in FIXED_R}
        print('fixed at sex medians of', len(v4), 'v4 fits:', json.dumps(fixed), flush=True)
    print(len(ids), 'tasks', flush=True)
    with cf.ProcessPoolExecutor(nproc, mp_context=mp.get_context('spawn')) as ex:
        for fu in cf.as_completed([ex.submit(worker, (i, variant, gens, pop, out, src, fixed)) for i in ids]):
            res = fu.result()
            with open(out, 'a') as fh: fh.write(json.dumps(res) + '\n')
            print(res['id'], res['variant'], '%.2f' % res['score'], '%.0fs' % res.get('secs', 0), res.get('error', '')[-300:], flush=True)
