# Per-sample fit of chiff's voice knobs by CMA-ES against the recording's measures.
import sys, os, json, pickle, time
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import numpy as np
from synth import Synth
from measure import features, distance

FR = os.environ.get('KNOBS_FR') or os.path.join(os.path.dirname(os.path.abspath(__file__)), '..', 'frames')
OUT = os.path.join(os.path.dirname(os.path.abspath(__file__)), '..')
SR = 44100
DEFAULT = {'male': dict(fscale=1.0, f2scale=1.0, closing=0.13, tilt=0.0, h1=0.0, breath=1.0, vdepth=70.0, vrate=5.5, attack=60.0),
           'female': dict(fscale=1.0, f2scale=1.0, closing=0.29, tilt=0.0, h1=0.0, breath=1.0, vdepth=70.0, vrate=5.5, attack=60.0)}
BOUNDS = dict(fscale=(0.8, 1.25, 'lin'), f2scale=(0.7, 1.2, 'lin'), closing=(0.05, 0.375, 'lin'), tilt=(-12, 12, 'lin'),
              h1=(-12, 12, 'lin'), breath=(0.0, 3.0, 'lin'), vdepth=(0.0, 140.0, 'lin'), vrate=(3.0, 8.0, 'lin'), attack=(5.0, 300.0, 'log'),
              f1=(0.6, 1.6, 'rel'), f2=(0.6, 1.6, 'rel'), f3=(0.7, 1.4, 'rel'))
# Contemporary vowel formants: geometric mean of first fit and classical fit (kind.rs)
FIRST = {'male': {'a': [710, 1410, 2710], 'e': [510, 1940, 2660]}, 'female': {'a': [890, 1300, 3100], 'e': [500, 2060, 2970]}}
CLASSICAL = {'male': {'a': [647, 1141, 2622], 'e': [444, 1745, 2530]}, 'female': {'a': [710, 1236, 3108], 'e': [514, 1884, 2678]}}
def nominal(sex, v):
    return [float(np.sqrt(a * b)) for a, b in zip(FIRST[sex][v], CLASSICAL[sex][v])]

def to_unit(name, val, sex, v):
    lo, hi, kind = BOUNDS[name]
    if kind == 'rel':
        nom = nominal(sex, v)[{'f1': 0, 'f2': 1, 'f3': 2}[name]]; lo, hi = lo * nom, hi * nom; kind = 'lin'
    if kind == 'log': return (np.log(val) - np.log(lo)) / (np.log(hi) - np.log(lo))
    return (val - lo) / (hi - lo)
def from_unit(name, u, sex, v):
    lo, hi, kind = BOUNDS[name]
    u = float(np.clip(u, 0, 1))
    if kind == 'rel':
        nom = nominal(sex, v)[{'f1': 0, 'f2': 1, 'f3': 2}[name]]; lo, hi = lo * nom, hi * nom; kind = 'lin'
    if kind == 'log': return float(np.exp(np.log(lo) + u * (np.log(hi) - np.log(lo))))
    return lo + u * (hi - lo)

VARIANTS = {
    'v1': ['fscale', 'f2scale', 'closing', 'tilt', 'h1', 'breath', 'vdepth', 'vrate', 'attack'],
    'v2': ['f1', 'f2', 'f3', 'closing', 'tilt', 'h1', 'breath', 'vdepth', 'vrate', 'attack'],
}

def start_vector(variant, sex, v):
    names = VARIANTS[variant]; d = DEFAULT[sex]; nom = nominal(sex, v)
    vals = dict(d); vals.update(f1=nom[0], f2=nom[1], f3=nom[2])
    return [to_unit(n, vals[n], sex, v) for n in names]

def render_args(variant, u, sex, v, hz, ms, hb, seed):
    names = VARIANTS[variant]
    p = {n: from_unit(n, u[i], sex, v) for i, n in enumerate(names)}
    a = dict(sex=sex, hz=float(hz), ms=int(ms), seed=seed, highband=int(hb), vshare=1.0)
    if variant == 'v1':
        a.update(vowel=v, fscale=p['fscale'], f2scale=p['f2scale'])
    else:
        a.update(vowel='f', f1=p['f1'], f2=p['f2'], f3=p['f3'])
    for k in ['closing', 'tilt', 'h1', 'breath', 'vdepth', 'vrate', 'attack']:
        a[k] = p[k]
    return a, p

def default_args(sex, v, hz, ms, hb, seed):
    d = DEFAULT[sex]
    a = dict(sex=sex, hz=float(hz), ms=int(ms), seed=seed, highband=int(hb), vshare=1.0, vowel=v)
    for k in ['closing', 'tilt', 'h1', 'breath', 'vdepth', 'vrate', 'attack']:
        a[k] = d[k]
    a['vshare'] = 0.0  # today's default voice used in the app: its own vibrato share is the caller's; baseline is straight
    return a

PAD = np.zeros(int(0.1 * SR))
def load_feats():
    feats = pickle.load(open(FR + '/rec-features.pkl', 'rb'))
    for k, v in feats.items(): v['_id'] = k
    return feats

def evaluate(synth, args, fr):
    if getattr(synth, 'rust', False) and '_id' in fr:
        try:
            return synth.measure(fr['_id'], **args), None
        except ValueError:
            return None, None
    try:
        y = synth.render(**args)
    except ValueError:
        return None, None
    y = np.concatenate([PAD, y, PAD])
    fs = features(y, SR)
    if fs is None: return None, None
    d = distance(fr, fs)
    return d, fs

def cma(f, x0, sigma0, popsize, gens, rng):
    n = len(x0)
    lam = popsize; mu = lam // 2
    w = np.log(mu + 0.5) - np.log(np.arange(1, mu + 1)); w /= w.sum()
    mueff = 1 / np.sum(w ** 2)
    cc = (4 + mueff / n) / (n + 4 + 2 * mueff / n)
    cs = (mueff + 2) / (n + mueff + 5)
    c1 = 2 / ((n + 1.3) ** 2 + mueff)
    cmu = min(1 - c1, 2 * (mueff - 2 + 1 / mueff) / ((n + 2) ** 2 + mueff))
    damps = 1 + 2 * max(0, np.sqrt((mueff - 1) / (n + 1)) - 1) + cs
    chiN = np.sqrt(n) * (1 - 1 / (4 * n) + 1 / (21 * n * n))
    xm = np.array(x0, float); sigma = sigma0
    pc = np.zeros(n); ps = np.zeros(n); B = np.eye(n); D = np.ones(n); C = np.eye(n)
    best = (np.inf, xm.copy()); hist = []
    f0 = f(xm); best = (f0, xm.copy())
    for g in range(gens):
        Z = rng.standard_normal((lam, n))
        Y = (B * D) @ Z.T
        X = np.clip(xm[None, :] + sigma * Y.T, 0, 1)
        fit = np.array([f(x) for x in X])
        order = np.argsort(fit)
        if fit[order[0]] < best[0]: best = (fit[order[0]], X[order[0]].copy())
        hist.append(best[0])
        xold = xm
        xm = (w[:, None] * X[order[:mu]]).sum(axis=0)
        yw = (xm - xold) / sigma
        invsqrtC = B @ np.diag(1 / D) @ B.T
        ps = (1 - cs) * ps + np.sqrt(cs * (2 - cs) * mueff) * (invsqrtC @ yw)
        hsig = np.linalg.norm(ps) / np.sqrt(1 - (1 - cs) ** (2 * (g + 1))) / chiN < 1.4 + 2 / (n + 1)
        pc = (1 - cc) * pc + hsig * np.sqrt(cc * (2 - cc) * mueff) * yw
        Ym = (X[order[:mu]] - xold) / sigma
        C = (1 - c1 - cmu) * C + c1 * (np.outer(pc, pc) + (1 - hsig) * cc * (2 - cc) * C) + cmu * (Ym.T * w) @ Ym
        sigma *= np.exp((cs / damps) * (np.linalg.norm(ps) / chiN - 1))
        sigma = min(sigma, 0.5)
        C = (C + C.T) / 2
        ev, B = np.linalg.eigh(C); D = np.sqrt(np.maximum(ev, 1e-14))
        if sigma * D.max() < 1e-3: break
    return best, hist

def cma_stop(f, x0, sigma0, popsize, gens, rng, stop):
    n = len(x0)
    lam = popsize; mu = lam // 2
    w = np.log(mu + 0.5) - np.log(np.arange(1, mu + 1)); w /= w.sum()
    mueff = 1 / np.sum(w ** 2)
    cc = (4 + mueff / n) / (n + 4 + 2 * mueff / n)
    cs = (mueff + 2) / (n + mueff + 5)
    c1 = 2 / ((n + 1.3) ** 2 + mueff)
    cmu = min(1 - c1, 2 * (mueff - 2 + 1 / mueff) / ((n + 2) ** 2 + mueff))
    damps = 1 + 2 * max(0, np.sqrt((mueff - 1) / (n + 1)) - 1) + cs
    chiN = np.sqrt(n) * (1 - 1 / (4 * n) + 1 / (21 * n * n))
    xm = np.array(x0, float); sigma = sigma0
    pc = np.zeros(n); ps = np.zeros(n); B = np.eye(n); D = np.ones(n); C = np.eye(n)
    best = (np.inf, xm.copy()); hist = []
    f0 = f(xm); best = (f0, xm.copy())
    for g in range(gens):
        Z = rng.standard_normal((lam, n))
        Y = (B * D) @ Z.T
        X = np.clip(xm[None, :] + sigma * Y.T, 0, 1)
        fit = np.array([f(x) for x in X])
        order = np.argsort(fit)
        if fit[order[0]] < best[0]: best = (fit[order[0]], X[order[0]].copy())
        hist.append(best[0])
        xold = xm
        xm = (w[:, None] * X[order[:mu]]).sum(axis=0)
        yw = (xm - xold) / sigma
        invsqrtC = B @ np.diag(1 / D) @ B.T
        ps = (1 - cs) * ps + np.sqrt(cs * (2 - cs) * mueff) * (invsqrtC @ yw)
        hsig = np.linalg.norm(ps) / np.sqrt(1 - (1 - cs) ** (2 * (g + 1))) / chiN < 1.4 + 2 / (n + 1)
        pc = (1 - cc) * pc + hsig * np.sqrt(cc * (2 - cc) * mueff) * yw
        Ym = (X[order[:mu]] - xold) / sigma
        C = (1 - c1 - cmu) * C + c1 * (np.outer(pc, pc) + (1 - hsig) * cc * (2 - cc) * C) + cmu * (Ym.T * w) @ Ym
        sigma *= np.exp((cs / damps) * (np.linalg.norm(ps) / chiN - 1))
        sigma = min(sigma, 0.5)
        C = (C + C.T) / 2
        ev, B = np.linalg.eigh(C); D = np.sqrt(np.maximum(ev, 1e-14))
        if sigma * D.max() < 1e-3 or stop(hist): break
    return best, hist

_S = {}
def worker(task):
    import traceback
    try:
        return worker_(task)
    except Exception:
        _S.pop('synth', None)
        return dict(id=task[0], variant=task[1], hb=task[2], error=traceback.format_exc()[-600:], score=float('nan'))

def worker_(task):
    sid, variant, hb, gens, pop, seed = task
    if 'synth' not in _S: _S['synth'] = Synth(); _S['feats'] = pickle.load(open(FR + '/rec-features.pkl', 'rb')); _S['rows'] = {r['id']: r for r in rows_of()}
    synth = _S['synth']; fr = _S['feats'][sid]; r = _S['rows'][sid]
    sex, v, hz = r['sex'], r['vowel'], float(r['f0'])
    ms = int(round((float(r['t_off']) - float(r['t_on'])) * 1000))
    t0 = time.time()
    if variant == 'v0':
        a = default_args(sex, v, hz, ms, hb, 1)
        d, fs = evaluate(synth, a, fr)
        return dict(id=sid, variant=variant, hb=hb, params={}, score=d['total'], dist=pack(d), secs=time.time() - t0)
    rng = np.random.default_rng(1234)
    def obj(u):
        a, _ = render_args(variant, u, sex, v, hz, ms, hb, 1)
        d, _ = evaluate(synth, a, fr)
        return 50.0 if d is None else d['total']
    x0 = start_vector(variant, sex, v)
    (best, hist) = cma(obj, x0, 0.25, pop, gens, rng)
    a, p = render_args(variant, best[1], sex, v, hz, ms, hb, 1)
    d, fs = evaluate(synth, a, fr)
    # seed spread at the fitted point
    ds = []
    for sd in [2, 3, 4, 5, 6]:
        a2 = dict(a); a2['seed'] = sd
        d2, _ = evaluate(synth, a2, fr)
        if d2: ds.append(pack(d2))
    return dict(id=sid, variant=variant, hb=hb, params=p, score=d['total'], dist=pack(d), seeds=ds, hist=[float(h) for h in hist][::5], secs=time.time() - t0, ms=ms, hz=hz)

def pack(d):
    return {k: (v.tolist() if isinstance(v, np.ndarray) else float(v)) for k, v in d.items() if k != 'band_keep'}

def rows_of():
    L = open(FR + '/samples.tsv').read().strip().split('\n')
    h = L[0].split('\t')
    return [dict(zip(h, l.split('\t'))) for l in L[1:]]

if __name__ == '__main__':
    import concurrent.futures as cf, multiprocessing as mp
    out = sys.argv[1]; variants = sys.argv[2].split(','); nproc = int(sys.argv[3]); gens = int(sys.argv[4]); pop = int(sys.argv[5])
    only = sys.argv[6].split(',') if len(sys.argv) > 6 and sys.argv[6] != 'all' else None
    rows = rows_of()
    done = set()
    if os.path.exists(out):
        for l in open(out):
            r = json.loads(l); done.add((r['id'], r['variant'], r['hb']))
    tasks = []
    for r in rows:
        if only and r['id'] not in only: continue
        for v in variants:
            for hb in ([0] if v == 'v2' else [0, 1]):
                if (r['id'], v, hb) not in done: tasks.append((r['id'], v, hb, gens, pop, 1))
    print(len(tasks), 'tasks', flush=True)
    ctx = mp.get_context('spawn')
    with cf.ProcessPoolExecutor(nproc, mp_context=ctx) as ex:
        futs = [ex.submit(worker, t) for t in tasks]
        for fu in cf.as_completed(futs):
            res = fu.result()
            with open(out, 'a') as fh: fh.write(json.dumps(res) + '\n')
            print(res['id'], res['variant'], res['hb'], '%.2f' % res['score'], '%.0fs' % res.get('secs', 0), res.get('error', '')[-300:], flush=True)
