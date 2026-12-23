# Scheme fit with shared values: personal knobs per sample; singer knobs one per singer,
# fitted jointly over that singer's samples; the other values one per sex (shared) or one
# per sex plus a slope per octave of f0 (sloped), fitted jointly over all samples of that
# sex. Alternates: (A) personal knobs per sample, (S) singer knobs per singer, (B) the
# sex's shared and sloped values. "fitsex": false skips (B): the sex values stay at the
# median (shared) and pitch line (sloped) of the per-sample fits.
# usage: fit6.py OUT SCHEMES.json name nproc rounds gensA popA gensB popB subsetB [ids|all]
#   rounds 0: no fitting of shared values; reads OUT-dir/<name>-theta.json and fits only the
#   personal knobs (for validation singers), writing variant <name>-apply.
import sys, os, json, pickle, time
sys.path.insert(0, os.path.dirname(os.path.abspath(__file__)))
import numpy as np
import fit
from fit2 import tounit, fromunit, evaluate, pack, rows_of, FR
from fit5 import BOX, start_of
from synth import Synth

def T(n, v): return float(np.log(v)) if BOX[n][2] == 'log' else float(v)
def Tinv(n, x):
    lo, hi, kind = BOX[n]
    v = float(np.exp(x)) if kind == 'log' else float(x)
    return float(np.clip(v, lo, hi))
def width(n): return T(n, BOX[n][1]) - T(n, BOX[n][0])

def cma_batch(fb, x0, sigma0, lam, gens, rng, patience=15, tol=0.02, least=15):
    n = len(x0); mu = lam // 2
    w = np.log(mu + 0.5) - np.log(np.arange(1, mu + 1)); w /= w.sum(); mueff = 1 / np.sum(w ** 2)
    cc = (4 + mueff / n) / (n + 4 + 2 * mueff / n); cs = (mueff + 2) / (n + mueff + 5)
    c1 = 2 / ((n + 1.3) ** 2 + mueff); cmu = min(1 - c1, 2 * (mueff - 2 + 1 / mueff) / ((n + 2) ** 2 + mueff))
    damps = 1 + 2 * max(0, np.sqrt((mueff - 1) / (n + 1)) - 1) + cs; chiN = np.sqrt(n) * (1 - 1 / (4 * n) + 1 / (21 * n * n))
    xm = np.array(x0, float); sigma = sigma0; pc = np.zeros(n); ps = np.zeros(n); B = np.eye(n); D = np.ones(n); C = np.eye(n)
    f0 = fb(xm[None, :])[0]; best = (f0, xm.copy()); hist = [f0]
    for g in range(gens):
        Z = rng.standard_normal((lam, n)); Y = (B * D) @ Z.T
        X = np.clip(xm[None, :] + sigma * Y.T, 0, 1); fit = np.asarray(fb(X)); order = np.argsort(fit)
        if fit[order[0]] < best[0]: best = (fit[order[0]], X[order[0]].copy())
        hist.append(float(best[0])); print('  gen', g, '%.4f' % best[0], 'sigma %.3f' % sigma, flush=True)
        xold = xm; xm = (w[:, None] * X[order[:mu]]).sum(axis=0); yw = (xm - xold) / sigma
        invsqrtC = B @ np.diag(1 / D) @ B.T
        ps = (1 - cs) * ps + np.sqrt(cs * (2 - cs) * mueff) * (invsqrtC @ yw)
        hsig = np.linalg.norm(ps) / np.sqrt(1 - (1 - cs) ** (2 * (g + 1))) / chiN < 1.4 + 2 / (n + 1)
        pc = (1 - cc) * pc + hsig * np.sqrt(cc * (2 - cc) * mueff) * yw
        Ym = (X[order[:mu]] - xold) / sigma
        C = (1 - c1 - cmu) * C + c1 * (np.outer(pc, pc) + (1 - hsig) * cc * (2 - cc) * C) + cmu * (Ym.T * w) @ Ym
        sigma = min(sigma * np.exp((cs / damps) * (np.linalg.norm(ps) / chiN - 1)), 0.5)
        C = (C + C.T) / 2; ev, B = np.linalg.eigh(C); D = np.sqrt(np.maximum(ev, 1e-14))
        if sigma * D.max() < 1e-3: break
        if len(hist) > max(least, patience) and hist[-1 - patience] - hist[-1] < tol: break
    return best, hist

_S = {}
def init():
    _S['synth'] = Synth(); _S['feats'] = fit.load_feats()
def render_total(task):
    sid, a = task
    try:
        d, _ = evaluate(_S['synth'], a, _S['feats'][sid])
    except Exception:
        _S['synth'] = Synth(); return 50.0
    return 50.0 if d is None else float(d['total'])

def base_args(r, hb, rules):
    a = dict(sex=r['sex'], hz=float(r['f0']), ms=int(round((float(r['t_off']) - float(r['t_on'])) * 1000)), seed=1,
             highband=int(hb), vshare=1.0, vowel=r['vowel'], pwide=1)
    a.update(rules); return a

def resolved(theta_sex, sch, lf):
    p = {}
    for n in sch['shared']: p[n] = Tinv(n, theta_sex[n]['a'])
    for n in sch['sloped']: p[n] = Tinv(n, theta_sex[n]['a'] + theta_sex[n]['b'] * (lf - theta_sex['_lfmean']))
    return p

def personal_task(task):
    import traceback
    sid, name, r, hb, rules, sch, fixed, start, gens, pop = task
    try:
        if 'synth' not in _S: init()
        synth, fr = _S['synth'], _S['feats'][sid]; names = sch['personal']
        x0 = [tounit(*BOX[n][:2], BOX[n][2], float(np.clip(start.get(n, start_of(n, r['sex'])), *BOX[n][:2]))) for n in names]
        def args_of(u):
            p = dict(fixed); p.update({n: fromunit(*BOX[n], u[i]) for i, n in enumerate(names)})
            a = base_args(r, hb, rules); a.update(p); return a, p
        def fb(X):
            out = []
            for u in X:
                d, _ = evaluate(synth, args_of(u)[0], fr); out.append(50.0 if d is None else d['total'])
            return out
        t0 = time.time()
        if names and gens > 0:
            import io, contextlib
            with contextlib.redirect_stdout(io.StringIO()):
                best, _h = cma_batch(fb, x0, 0.12, pop, gens, np.random.default_rng(5), patience=8, tol=0.02, least=10)
            u = best[1]
        else: u = np.array(x0)
        a, p = args_of(u); d, _ = evaluate(synth, a, fr)
        ds = []
        for sd in [2, 3]:
            a2 = dict(a); a2['seed'] = sd; d2, _ = evaluate(synth, a2, fr)
            if d2: ds.append(pack(d2))
        return dict(id=sid, variant=name, hb=hb, params=p, rules=rules, score=d['total'], dist=pack(d), seeds=ds,
                    secs=time.time() - t0, hz=float(r['f0']))
    except Exception:
        return dict(id=sid, variant=name, hb=hb, error=traceback.format_exc()[-600:], score=float('nan'))

def latest(out, variant):
    got = {}
    for l in open(out):
        q = json.loads(l)
        if 'error' not in q and q['variant'] == variant: got[q['id']] = q
    return got

def initial_singers(src_rows, rows, sch):
    out = {}
    for s in sorted({rows[i]['singer'] for i in src_rows}):
        ids = [i for i in src_rows if rows[i]['singer'] == s]
        out[s] = {n: float(np.median([T(n, src_rows[i]['params'].get(n, start_of(n, rows[i]['sex']))) for i in ids])) for n in sch.get('singer', [])}
    return out

def initial_theta(src_rows, rows, sch):
    theta = {}
    for sex in ('female', 'male'):
        ids = [i for i in src_rows if rows[i]['sex'] == sex]
        lf = np.log2([float(rows[i]['f0']) for i in ids]); m = float(lf.mean()); th = {'_lfmean': m}
        for n in sch['shared'] + sch['sloped']:
            y = np.array([T(n, src_rows[i]['params'].get(n, start_of(n, sex))) for i in ids])
            if n in sch['sloped']:
                b, a = np.polyfit(lf - m, y, 1); th[n] = {'a': float(a), 'b': float(b)}
            else: th[n] = {'a': float(np.median(y))}
        theta[sex] = th
    return theta

def to_unit(th, sch):
    u = []
    for n in sch['shared'] + sch['sloped']:
        lo = T(n, BOX[n][0]); u.append(float(np.clip((th[n]['a'] - lo) / width(n), 0, 1)))
        if n in sch['sloped']: u.append(float(np.clip(th[n]['b'] / (2 * width(n)) + 0.5, 0, 1)))
    return u
def from_unit(u, th0, sch):
    th = {'_lfmean': th0['_lfmean']}; k = 0
    for n in sch['shared'] + sch['sloped']:
        th[n] = {'a': T(n, BOX[n][0]) + u[k] * width(n)}; k += 1
        if n in sch['sloped']: th[n]['b'] = (u[k] - 0.5) * 2 * width(n); k += 1
    return th

def fixed_for(r, theta, singers, sch):
    p = resolved(theta[r['sex']], sch, float(np.log2(float(r['f0']))))
    for n, x in singers.get(r['singer'], {}).items(): p[n] = Tinv(n, x)
    return p

if __name__ == '__main__':
    import concurrent.futures as cf, multiprocessing as mp
    out, schf, name, nproc, rounds = sys.argv[1], sys.argv[2], sys.argv[3], int(sys.argv[4]), int(sys.argv[5])
    gA, pA, gB, pB, subB = map(int, sys.argv[6:11])
    only = None if len(sys.argv) < 12 or sys.argv[11] == 'all' else sys.argv[11].split(',')
    sch = json.load(open(schf))[name]; rules = sch.get('rules', dict(phead=1, pbrule=0, punrule=0))
    sch.setdefault('singer', [])
    splits = sch.get('splits', ['train']) if rounds > 0 else ['validation']
    rows = {r['id']: r for r in rows_of() if (only is None or r['id'] in only) and r.get('split', 'train') in splits}
    src = {**latest(out, 'v4r'), **latest(out, sch['src'])} if sch['src'] == 'v4' else latest(out, sch['src'])
    src = {i: q for i, q in src.items() if i in rows}
    thf = os.path.join(os.path.dirname(out), name + '-theta.json')
    ctx = mp.get_context('spawn')
    with cf.ProcessPoolExecutor(nproc, mp_context=ctx, initializer=init) as ex:
        def run_personal(theta, singers, variant, starts):
            todo = [(i, variant, rows[i], src[i]['hb'], rules, sch, fixed_for(rows[i], theta, singers, sch),
                     starts.get(i, src[i]['params']), gA, pA) for i in src]
            got = {}
            for fu in cf.as_completed([ex.submit(personal_task, t) for t in todo]):
                res = fu.result()
                with open(out, 'a') as fh: fh.write(json.dumps(res) + '\n')
                print(res['id'], res['variant'], '%.2f' % res['score'], res.get('error', '')[-300:], flush=True)
                if 'error' not in res: got[res['id']] = res
            return got
        def batch(ids, got, starts, make):
            def fb(X):
                tasks = []
                for u in X:
                    for i in ids:
                        p = dict(starts[i]); p.update(make(u, rows[i]))
                        a = base_args(rows[i], got[i]['hb'], rules); a.update(p); tasks.append((i, a))
                tot = list(ex.map(render_total, tasks, chunksize=4))
                return [float(np.mean(tot[j * len(ids):(j + 1) * len(ids)])) for j in range(len(X))]
            return fb
        def fit_singers(theta, singers, got, starts, label):
            names = sch['singer']
            if not names: return singers
            new = {}
            for s in sorted(singers):
                ids = sorted(i for i in got if rows[i]['singer'] == s)
                if not ids: new[s] = singers[s]; continue
                u0 = [float(np.clip((singers[s][n] - T(n, BOX[n][0])) / width(n), 0, 1)) for n in names]
                def make(u, r):
                    p = resolved(theta[r['sex']], sch, float(np.log2(float(r['f0']))))
                    p.update({n: Tinv(n, T(n, BOX[n][0]) + u[k] * width(n)) for k, n in enumerate(names)}); return p
                best, hist = cma_batch(batch(ids, got, starts, make), u0, 0.1, pA, gA, np.random.default_rng(31), patience=8, tol=0.01, least=10)
                new[s] = {n: T(n, BOX[n][0]) + best[1][k] * width(n) for k, n in enumerate(names)}
                print(label, 'singer', s, len(ids), '%.4f -> %.4f' % (hist[0], best[0]), flush=True)
            return new
        if rounds == 0:
            st = json.load(open(thf)); theta = st['theta']
            singers = initial_singers(src, rows, sch) if sch['singer'] else {}
            if sch['singer']:
                got = run_personal(theta, singers, name + '-apply-r0', {})
                starts = {i: q['params'] for i, q in got.items()}
                singers = fit_singers(theta, singers, got, starts, 'apply')
                run_personal(theta, singers, name + '-apply', starts)
            else:
                run_personal(theta, singers, name + '-apply', {})
            sys.exit(0)
        theta = initial_theta(src, rows, sch); singers = initial_singers(src, rows, sch); starts = {}; log = []
        for k in range(rounds):
            got = run_personal(theta, singers, '%s-r%d' % (name, k), starts)
            starts = {i: q['params'] for i, q in got.items()}
            print('round', k, 'A median %.3f' % np.median([q['score'] for q in got.values()]), flush=True)
            singers = fit_singers(theta, singers, got, starts, 'round %d' % k)
            for sex in ('female', 'male') if sch.get('fitsex', True) else ():
                ids = sorted(i for i in got if rows[i]['sex'] == sex)
                rng = np.random.default_rng(11 + k)
                if len(ids) > subB: ids = sorted(rng.choice(ids, subB, replace=False).tolist())
                th0 = theta[sex]
                def make(u, r, th0=th0):
                    p = resolved(from_unit(u, th0, sch), sch, float(np.log2(float(r['f0']))))
                    for n, x in singers.get(r['singer'], {}).items(): p[n] = Tinv(n, x)
                    return p
                print('round', k, sex, 'B over', len(ids), flush=True)
                best, hist = cma_batch(batch(ids, got, starts, make), to_unit(th0, sch), 0.08, pB, gB, np.random.default_rng(21 + k), patience=10, tol=0.005)
                theta[sex] = from_unit(best[1], th0, sch)
                log.append(dict(round=k, sex=sex, start=hist[0], best=float(best[0])))
                print('round', k, sex, 'B %.4f -> %.4f' % (hist[0], best[0]), flush=True)
            json.dump(dict(theta=theta, singers=singers, log=log, scheme=sch), open(thf, 'w'), indent=1)
        got = run_personal(theta, singers, '%s-final' % name, starts)
        print('final median %.3f' % np.median([q['score'] for q in got.values()]), flush=True)
