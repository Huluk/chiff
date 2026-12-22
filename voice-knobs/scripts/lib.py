# helpers: wav reading, pitch tracking, note finding. Run with python -I.
import numpy as np, wave

def load_wav(path):
    from scipy.io import wavfile
    sr, d = wavfile.read(path)
    if d.dtype == np.int16: x = d.astype(np.float64) / 32768.0
    elif d.dtype == np.int32: x = d.astype(np.float64) / 2147483648.0
    elif d.dtype == np.uint8: x = (d.astype(np.float64) - 128) / 128.0
    else: x = d.astype(np.float64)
    if x.ndim > 1: x = x.mean(axis=1)
    return x, int(sr)

def write_wav(path, x, sr):
    y = np.clip(x, -1, 1)
    w = wave.open(path, 'wb')
    w.setnchannels(1); w.setsampwidth(2); w.setframerate(sr)
    w.writeframes((y * 32767).astype('<i2').tobytes())
    w.close()

def track_pitch(x, sr, hop=0.005, win=0.05, fmin=70.0, fmax=1250.0):
    """Normalised autocorrelation pitch track. Returns times, f0 (nan unvoiced), clarity, rms."""
    n = int(round(win * sr)); h = int(round(hop * sr))
    nfft = 1 << int(np.ceil(np.log2(2 * n)))
    lo = int(sr / fmax); hi = min(int(sr / fmin) + 2, n - 2)
    w = np.hanning(n)
    nf = max(0, (len(x) - n) // h + 1)
    t = np.zeros(nf); f0 = np.full(nf, np.nan); cl = np.zeros(nf); rms = np.zeros(nf)
    # window autocorrelation for normalisation
    wac = np.fft.irfft(np.abs(np.fft.rfft(w * w, nfft)) ** 2 * 0 + np.fft.rfft(w, nfft) * np.conj(np.fft.rfft(w, nfft)), nfft)[:n]
    wac = wac / wac[0]
    for i in range(nf):
        seg = x[i * h:i * h + n] * w
        t[i] = (i * h + n / 2) / sr
        e = float(np.dot(seg, seg))
        rms[i] = np.sqrt(e / np.sum(w * w))
        if e < 1e-9:
            continue
        sp = np.fft.rfft(seg, nfft)
        ac = np.fft.irfft(sp * np.conj(sp), nfft)[:hi + 2] / e
        ac = ac / np.maximum(wac[:hi + 2], 1e-3)
        seg_ac = ac[lo:hi]
        k = int(np.argmax(seg_ac)) + lo
        # prefer the first strong peak (avoid octave-down errors)
        thr = 0.9 * seg_ac.max()
        cand = [j for j in range(lo + 1, hi - 1) if ac[j] >= thr and ac[j] >= ac[j - 1] and ac[j] >= ac[j + 1]]
        if cand:
            k = cand[0]
        if 1 <= k < len(ac) - 1:
            a, b, c = ac[k - 1], ac[k], ac[k + 1]
            d = a - 2 * b + c
            off = 0.5 * (a - c) / d if d != 0 else 0.0
            per = k + off
            cl[i] = b
            f0[i] = sr / per
    return t, f0, cl, rms

def cents(a, b):
    return 1200 * np.log2(a / b)

def find_notes(t, f0, cl, rms, clar=0.8, tol=70.0, min_len=0.4, hop=0.005):
    """Stable-pitch notes: runs of voiced frames within tol cents of the run's running median."""
    notes = []; i = 0; n = len(f0)
    lvl = rms > (rms.max() * 0.03)
    ok = (cl >= clar) & np.isfinite(f0) & lvl
    while i < n:
        if not ok[i]:
            i += 1; continue
        j = i; buf = [f0[i]]
        while j + 1 < n and ok[j + 1] and abs(cents(f0[j + 1], np.median(buf[-40:]))) < tol:
            j += 1; buf.append(f0[j])
        if (j - i + 1) * hop >= min_len:
            notes.append((t[i], t[j], float(np.median(f0[i:j + 1]))))
        i = j + 1
    return notes
