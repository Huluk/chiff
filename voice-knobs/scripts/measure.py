# Perceptual features of one sung note and the distance between two of them.
import numpy as np
import scipy.fft as sfft
from lib import track_pitch
_WAC = {}; _BANDM = {}

def erb_edges(lo=100.0, hi=10000.0):
    e = lambda f: 21.4 * np.log10(1 + 0.00437 * f)
    inv = lambda n: (10 ** (n / 21.4) - 1) / 0.00437
    n0, n1 = e(lo), e(hi)
    k = int(np.floor(n1 - n0))
    return inv(n0 + np.arange(k + 1) * (n1 - n0) / k)
EDGES = erb_edges()
CENTRES = np.sqrt(EDGES[:-1] * EDGES[1:])
NB = len(CENTRES)

def db(p):
    return 10 * np.log10(np.maximum(p, 1e-20))

def batch_pitch(x, sr, hop=0.005, win=0.05, fmin=70.0, fmax=1250.0):
    n = int(round(win * sr)); h = int(round(hop * sr))
    nf = max(0, (len(x) - n) // h + 1)
    idx = np.arange(n)[None, :] + h * np.arange(nf)[:, None]
    w = np.hanning(n)
    seg = x[idx] * w
    nfft = sfft.next_fast_len(2 * n, real=True)
    lo = int(sr / fmax); hi = min(int(sr / fmin) + 2, n - 2)
    sp = sfft.rfft(seg, nfft, axis=1)
    ac = sfft.irfft(sp.real ** 2 + sp.imag ** 2, nfft, axis=1)[:, :hi + 2]
    e = np.maximum(ac[:, 0], 1e-12)
    ac = ac / e[:, None]
    if (n, nfft) not in _WAC:
        wsp = sfft.rfft(w, nfft)
        wac = sfft.irfft(wsp.real ** 2 + wsp.imag ** 2, nfft)
        _WAC[(n, nfft)] = np.maximum((wac / wac[0])[:hi + 2], 1e-3)
    ac = ac / _WAC[(n, nfft)][None, :]
    sub = ac[:, lo:hi]
    mx = sub.max(axis=1)
    thr = 0.9 * mx
    mid = ac[:, lo:hi]
    peak = (mid >= thr[:, None]) & (ac[:, lo - 1:hi - 1] <= mid) & (ac[:, lo + 1:hi + 1] <= mid)
    first = np.argmax(peak, axis=1) + lo
    k = np.clip(first, 1, ac.shape[1] - 2)
    rows = np.arange(nf)
    a, b, c = ac[rows, k - 1], ac[rows, k], ac[rows, k + 1]
    d = a - 2 * b + c
    off = np.where(d != 0, 0.5 * (a - c) / np.where(d != 0, d, 1), 0.0)
    f0 = sr / (k + off)
    clar = b
    rms = np.sqrt(e / np.sum(w * w))
    t = (np.arange(nf) * h + n / 2) / sr
    f0 = np.where(e > 1e-9, f0, np.nan)
    return t, f0, clar, rms

def stft_power(x, sr, nwin, hop, t0, t1):
    i0 = int(t0 * sr); i1 = int(t1 * sr)
    nf = max(0, (i1 - i0 - nwin) // hop + 1)
    w = np.hanning(nwin)
    idx = i0 + np.arange(nwin)[None, :] + hop * np.arange(nf)[:, None]
    idx = np.clip(idx, 0, len(x) - 1)
    sp = sfft.rfft(x[idx] * w, nwin, axis=1)
    return (sp.real ** 2 + sp.imag ** 2) / np.sum(w * w), (i0 + hop * np.arange(nf) + nwin / 2) / sr

def band_matrix(nbins, sr, nwin):
    key = (nbins, sr, nwin)
    if key not in _BANDM:
        fr = np.arange(nbins) * sr / nwin
        M = np.zeros((nbins, NB)); empty = np.zeros(NB, bool)
        for b in range(NB):
            m = (fr >= EDGES[b]) & (fr < EDGES[b + 1]); M[m, b] = 1.0; empty[b] = not m.any()
        _BANDM[key] = (M, empty)
    return _BANDM[key]

def band_split(spec, sr, nwin):
    """Power per ERB band from power spectra (bins on the last axis)."""
    M, empty = band_matrix(spec.shape[-1], sr, nwin)
    out = spec @ M
    out[..., empty] = 1e-20
    return out

BANDS_N = [(0, 1000), (1000, 2000), (2000, 4000), (4000, 8000)]

def harmonics(P, f0f, K, sr, nwin):
    """Peak power at each harmonic and mean power midway between, per frame, after refining
    each frame's f0 from the peaks of harmonics 1..8."""
    F, nb = P.shape; rows = np.arange(F)[:, None]; q = nwin / sr
    logP = np.log(P + 1e-20)
    fo = f0f.astype(float).copy()
    ks = np.arange(1, min(8, K) + 1)[None, :]
    for it in range(2):
        c = np.rint(ks * fo[:, None] * q).astype(int); lo_ = np.maximum(c - 2, 0)
        win = lo_[:, :, None] + np.arange(5)[None, None, :]
        valid = win < np.minimum(c + 3, nb)[:, :, None]
        vals = np.where(valid, P[rows[:, :, None], np.minimum(win, nb - 1)], -np.inf)
        j = np.argmax(vals, axis=2) + lo_
        a, b, cc = logP[rows, j - 1], logP[rows, j], logP[rows, j + 1]
        d = a - 2 * b + cc
        o = np.where(d != 0, 0.5 * (a - cc) / np.where(d != 0, d, 1.0), 0.0)
        fo = np.median((j + o) / q / ks, axis=1)
    k = np.arange(1, K + 1)[None, :]
    c = k * fo[:, None] * q
    lo_ = np.maximum(c - 2, 0).astype(int); hi_ = (c + 3).astype(int)
    win = lo_[:, :, None] + np.arange(6)[None, None, :]
    valid = win < np.minimum(hi_, nb)[:, :, None]
    hpk = np.where(valid, P[rows[:, :, None], np.minimum(win, nb - 1)], -np.inf).max(axis=2)
    cm = (k + 0.5) * fo[:, None] * q; half = 0.12 * fo[:, None] * q
    lo2 = np.rint(cm - half).astype(int); hi2 = np.minimum(np.rint(cm + half).astype(int) + 1, nb)
    cs = np.concatenate([np.zeros((F, 1)), np.cumsum(P, axis=1)], axis=1)
    lo2c = np.clip(lo2, 0, nb); n_ = hi2 - lo2c
    nz = np.where(n_ > 0, (cs[rows, np.clip(hi2, 0, nb)] - cs[rows, lo2c]) / np.maximum(n_, 1), 1e-20)
    return hpk, nz

def features(x, sr):
    try:
        return features_(x, sr)
    except (ValueError, IndexError):
        return None

def features_(x, sr):
    f = {}
    t, f0, clar, rms = batch_pitch(x, sr)
    L = db(rms ** 2)
    pk = np.percentile(L, 98)
    on = np.where(L > pk - 25)[0]
    f['dur'] = len(x) / sr
    if len(on) < 20:
        return None
    t_on, t_off = t[on[0]], t[on[-1]]
    f['t_on'] = t_on; f['t_off'] = t_off
    s0 = t_on + 0.35; s1 = t_off - 0.25
    if s1 - s0 < 0.35:
        mid = 0.5 * (t_on + t_off); half = 0.2
        s0, s1 = mid - half, mid + half
    f['s0'] = s0; f['s1'] = s1
    st = (t >= s0) & (t <= s1)
    voiced = (clar > 0.8) & np.isfinite(f0)
    sel = st & voiced
    if sel.sum() < 20:
        return None
    f0m = float(np.median(f0[sel]))
    f['f0'] = f0m
    # steady spectra
    nwin = 4096 if f0m < 400 else 2048
    P, tc = stft_power(x, sr, nwin, nwin // 4, s0, s1)
    if len(P) < 2:
        return None
    # per-frame f0 from the tracker at frame centre
    f0f = np.interp(tc, t[sel], f0[sel])
    mean_spec = P.mean(axis=0)
    tot = band_split(mean_spec, sr, nwin)
    f['band_p'] = tot
    # level over 80-5000 Hz for gain matching
    fr = np.arange(P.shape[1]) * sr / nwin
    m80 = (fr >= 80) & (fr <= 5000)
    f['pow_80_5k'] = float(mean_spec[m80].sum())
    # band temporal sd (dB) over frames
    bp = band_split(P, sr, nwin)
    f['band_sd'] = db(bp).std(axis=0) if len(bp) > 2 else np.zeros(NB)
    # harmonics and noise per frame
    K = int(min(60, 8000 / f0m))
    hpk, nz = harmonics(P, f0f, K, sr, nwin)
    f['harm_p'] = hpk.mean(axis=0)
    f['noise_p'] = nz.mean(axis=0)
    f['K'] = K
    kf = f0m * np.arange(1, K + 1)
    hn = []
    for lo_, hi_ in BANDS_N:
        m = (kf >= lo_) & (kf < hi_)
        hn.append(db(f['harm_p'][m].sum()) - db(f['noise_p'][m].sum()) if m.sum() >= 1 else np.nan)
    f['hnr_bands'] = np.array(hn)
    # envelope crest of the 2-5 kHz band per period
    seg = x[int(s0 * sr):int(s1 * sr)]
    Xs = sfft.fft(seg)
    fq = np.abs(np.fft.fftfreq(len(seg), 1 / sr))
    Xs = Xs * ((fq >= 2000) & (fq <= 5000)) * 2.0
    Xs[len(seg) // 2:] = 0
    env = np.abs(sfft.ifft(Xs))
    per = int(round(sr / f0m)); cr = []
    for j in range(0, len(env) - per, per):
        e = env[j:j + per]
        r_ = np.sqrt(np.mean(e ** 2))
        if r_ > 1e-12: cr.append(e.max() / r_)
    f['crest'] = float(np.median(cr)) if cr else np.nan
    # modulations in the steady region
    cents = 1200 * np.log2(f0[sel] / f0m)
    ts = t[sel]
    f['pitch_sd'] = float(cents.std())
    def band_rms(sig, hopt, edges):
        sig = sig - sig.mean()
        n = len(sig); w = np.hanning(n)
        sp = sfft.rfft(sig * w, 4 * n); sp = sp.real ** 2 + sp.imag ** 2
        fr_ = np.fft.rfftfreq(4 * n, hopt)
        norm = np.sum(w ** 2) * 4 * n
        out = []
        for lo_, hi_ in edges:
            m = (fr_ >= lo_) & (fr_ < hi_)
            out.append(np.sqrt(2 * sp[m].sum() / norm * (1.0)) if m.any() else 0.0)
        return np.array(out), fr_, sp
    ed = [(0.4, 3), (3, 9), (9, 40)]
    pr, fr_, sp = band_rms(cents, 0.005, ed)
    f['pitch_mod'] = pr
    m = (fr_ >= 3) & (fr_ < 9)
    f['vib_hz'] = float(fr_[m][np.argmax(sp[m])]) if m.any() else np.nan
    lv = L[sel]
    lr, _, _ = band_rms(lv, 0.005, ed)
    f['level_mod'] = lr
    ed2 = [(0.4, 2), (2, 10), (10, 40)]
    f['pmod2'] = band_rms(cents, 0.005, ed2)[0]
    f['lmod2'] = band_rms(lv, 0.005, ed2)[0]
    m2 = (fr_ >= 2) & (fr_ < 10)
    f['vib_rate'] = float((fr_[m2] * sp[m2]).sum() / sp[m2].sum()) if m2.any() and sp[m2].sum() > 0 else np.nan
    f['level_sd'] = float(lv.std())
    # onset and release
    steady_L = float(np.median(L[sel]))
    Ls = L - steady_L
    def first_cross(level, start=0):
        ix = np.where(Ls[start:] >= level)[0]
        return t[start + ix[0]] if len(ix) else np.nan
    t20 = first_cross(-20); t1 = first_cross(-1.0)
    f['rise_ms'] = (t1 - t20) * 1000
    ix = np.where(voiced & (t >= t20 - 0.2))[0]
    f['voiced_t'] = t[ix[0]] if len(ix) else np.nan
    f['air_ms'] = (f['voiced_t'] - t20) * 1000
    after = t[sel][0] if sel.any() else s0
    on_sel = (t >= f['voiced_t']) & (t < f['voiced_t'] + 0.15) & voiced
    oc = 1200 * np.log2(f0[on_sel] / f0m) if on_sel.sum() >= 3 else np.array([])
    oc = oc[np.abs(oc) < 400]
    f['onset_ct'] = float(np.mean(oc)) if len(oc) >= 3 else np.nan
    # release: last time level above -1 dB to last above -20 dB
    last = np.where(Ls >= -1.0)[0]; last20 = np.where(Ls >= -20.0)[0]
    f['fall_ms'] = (t[last20[-1]] - t[last[-1]]) * 1000 if len(last) and len(last20) else np.nan
    # spectral tilt at onset vs steady: ratio of power above 2k in first 100 ms
    return f

# weights: one unit is about a just-noticeable difference
def distance(fr, fs, gain=True):
    """fr: reference (recording) features, fs: render features. Returns dict of group distances,
    per-band residuals and total."""
    out = {}
    g = db(fr['pow_80_5k']) - db(fs['pow_80_5k'])
    out['gain_db'] = g
    bands_r = db(fr['band_p']); bands_s = db(fs['band_p']) + g
    res_band = bands_s - bands_r
    res_band = 24.0 * np.tanh(res_band / 24.0)
    out['res_band'] = res_band
    keep = EDGES[1:] > 0.8 * fr['f0']
    out['band_keep'] = keep
    out['d_env'] = float(np.sqrt(np.mean((res_band[keep] / 3.0) ** 2)))
    mk = min(fr['K'], fs['K'])
    hr = db(fr['harm_p'][:mk]); hs = db(fs['harm_p'][:mk]) + g
    res_h = hs - hr
    res_h = 24.0 * np.tanh(res_h / 24.0)
    out['res_harm'] = res_h
    out['d_harm'] = float(np.sqrt(np.mean((res_h / 4.0) ** 2)))
    res_n = fs['hnr_bands'] - fr['hnr_bands']
    out['res_hnr'] = res_n
    out['d_noise'] = float(np.sqrt(np.nanmean((res_n / 4.0) ** 2)))
    pm = np.log2((fs['pitch_mod'] + 0.3) / (fr['pitch_mod'] + 0.3))
    lm = np.log2((fs['level_mod'] + 0.05) / (fr['level_mod'] + 0.05))
    out['res_pmod'] = pm; out['res_lmod'] = lm
    out['d_mod_old'] = float(np.sqrt(np.mean(np.concatenate([pm, lm]) ** 2 / 0.7 ** 2)))
    out['d_mod'] = out['d_mod_old']
    if 'pmod2' in fr and 'pmod2' in fs:
        pm2 = np.log2((fs['pmod2'] + 0.3) / (fr['pmod2'] + 0.3))
        lm2 = np.log2((fs['lmod2'] + 0.05) / (fr['lmod2'] + 0.05))
        wv = min(1.0, min(fr['pmod2'][1], fs['pmod2'][1]) / 6.0)
        rr = np.log2(fs['vib_rate'] / fr['vib_rate']) / 0.3 * wv if np.isfinite(fr['vib_rate']) and np.isfinite(fs['vib_rate']) else 0.0
        out['res_pmod2'] = pm2; out['res_lmod2'] = lm2; out['res_rate'] = rr
        out['d_mod'] = float(np.sqrt(np.mean(np.concatenate([pm2 / 0.7, lm2 / 0.7, [rr]]) ** 2)))
    def lg(a, b):
        return np.log2(max(a, 1) / max(b, 1)) / 0.5 if np.isfinite(a) and np.isfinite(b) else np.nan
    def df(a, b, s):
        return (a - b) / s if np.isfinite(a) and np.isfinite(b) else np.nan
    on = np.array([lg(fs['rise_ms'], fr['rise_ms']), df(fs['air_ms'], fr['air_ms'], 30.0),
                   df(fs['onset_ct'], fr['onset_ct'], 15.0), lg(fs['fall_ms'], fr['fall_ms'])])
    out['res_onset'] = on
    out['d_onset'] = float(np.sqrt(np.nanmean(on ** 2))) if np.isfinite(on).any() else 0.0
    out['res_crest'] = (fs['crest'] - fr['crest']) if np.isfinite(fr['crest']) and np.isfinite(fs['crest']) else np.nan
    out['d_fine'] = float(abs(out['res_crest']) / 0.3) if np.isfinite(out['res_crest']) else 0.0
    out['total'] = float(np.sqrt(np.mean([out['d_env'] ** 2, out['d_harm'] ** 2, out['d_noise'] ** 2, out['d_mod'] ** 2, out['d_onset'] ** 2, out['d_fine'] ** 2])))
    return out
