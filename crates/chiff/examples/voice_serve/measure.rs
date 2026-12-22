//! Features of a sung note and their distance to a recording's, as measure.py of the knob
//! study computes them (same operations and order; float rounding may differ).

use std::collections::HashMap;
use std::f64::consts::PI;
use std::sync::Arc;

use rustfft::num_complex::Complex;
use rustfft::{Fft, FftPlanner};

pub type Feats = HashMap<String, Vec<f64>>;

pub struct Measure {
    planner: FftPlanner<f64>,
    plans: HashMap<(usize, bool), Arc<dyn Fft<f64>>>,
    edges: Vec<f64>,
    pitch_fft: usize,
}

fn pyround(x: f64) -> f64 {
    x.round_ties_even()
}

/// The least 2^a 3^b at or above n: an FFT length for which the circular autocorrelation
/// of n samples equals the linear one up to lag (length - n).
fn smooth_at_least(n: usize) -> usize {
    let mut best = usize::MAX;
    let mut p3 = 1;
    while p3 < 2 * n {
        let mut v = p3;
        while v < n {
            v *= 2;
        }
        best = best.min(v);
        p3 *= 3;
    }
    best
}

fn db(p: f64) -> f64 {
    10.0 * p.max(1e-20).log10()
}

fn hanning(n: usize) -> Vec<f64> {
    if n == 1 {
        return vec![1.0];
    }
    (0..n)
        .map(|k| {
            let m = n as f64;
            0.5 + 0.5 * (PI * (2.0 * k as f64 + 1.0 - m) / (m - 1.0)).cos()
        })
        .collect()
}

fn mean(v: &[f64]) -> f64 {
    v.iter().sum::<f64>() / v.len() as f64
}

fn median(v: &[f64]) -> f64 {
    let mut s = v.to_vec();
    s.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let n = s.len();
    if n % 2 == 1 { s[n / 2] } else { (s[n / 2 - 1] + s[n / 2]) / 2.0 }
}

fn percentile(v: &[f64], q: f64) -> f64 {
    let mut s = v.to_vec();
    s.sort_by(|a, b| a.partial_cmp(b).unwrap());
    let pos = q / 100.0 * (s.len() - 1) as f64;
    let lo = pos.floor() as usize;
    let hi = (lo + 1).min(s.len() - 1);
    let t = pos - lo as f64;
    let (a, b) = (s[lo], s[hi]);
    let d = b - a;
    if t >= 0.5 { b - d * (1.0 - t) } else { a + d * t }
}

fn interp(x: f64, xp: &[f64], fp: &[f64]) -> f64 {
    if x <= xp[0] {
        return fp[0];
    }
    if x >= xp[xp.len() - 1] {
        return fp[fp.len() - 1];
    }
    let j = xp.partition_point(|&v| v <= x);
    let (x0, x1, y0, y1) = (xp[j - 1], xp[j], fp[j - 1], fp[j]);
    let s = (y1 - y0) / (x1 - x0);
    s * (x - x0) + y0
}

fn argmax(v: &[f64]) -> usize {
    let mut k = 0;
    for (i, &x) in v.iter().enumerate() {
        if x > v[k] {
            k = i;
        }
    }
    k
}

impl Measure {
    pub fn new() -> Measure {
        let e = |f: f64| 21.4 * (1.0 + 0.00437 * f).log10();
        let inv = |n: f64| (10f64.powf(n / 21.4) - 1.0) / 0.00437;
        let (n0, n1) = (e(100.0), e(10000.0));
        let k = (n1 - n0).floor() as usize;
        let edges = (0..=k).map(|i| inv(n0 + i as f64 * (n1 - n0) / k as f64)).collect();
        Measure { planner: FftPlanner::new(), plans: HashMap::new(), edges, pitch_fft: 0 }
    }

    fn plan(&mut self, n: usize, inverse: bool) -> Arc<dyn Fft<f64>> {
        let planner = &mut self.planner;
        self.plans
            .entry((n, inverse))
            .or_insert_with(|| if inverse { planner.plan_fft_inverse(n) } else { planner.plan_fft_forward(n) })
            .clone()
    }

    /// Power spectra (bins 0..=n/2) of real frames zero-padded to n, two frames per complex FFT.
    fn power_spectra(&mut self, frames: &[Vec<f64>], n: usize) -> Vec<Vec<f64>> {
        let fft = self.plan(n, false);
        let half = n / 2 + 1;
        let mut out = Vec::with_capacity(frames.len());
        let mut buf = vec![Complex::new(0.0, 0.0); n];
        let mut scratch = vec![Complex::new(0.0, 0.0); fft.get_inplace_scratch_len()];
        for pair in frames.chunks(2) {
            buf.iter_mut().for_each(|c| *c = Complex::new(0.0, 0.0));
            for (i, &v) in pair[0].iter().enumerate() {
                buf[i].re = v;
            }
            if pair.len() > 1 {
                for (i, &v) in pair[1].iter().enumerate() {
                    buf[i].im = v;
                }
            }
            fft.process_with_scratch(&mut buf, &mut scratch);
            let mut p1 = vec![0.0; half];
            let mut p2 = vec![0.0; half];
            for k in 0..half {
                let z = buf[k];
                let zc = buf[(n - k) % n].conj();
                let a = (z + zc) * 0.5;
                let b = (z - zc) * Complex::new(0.0, -0.5);
                p1[k] = a.re * a.re + a.im * a.im;
                p2[k] = b.re * b.re + b.im * b.im;
            }
            out.push(p1);
            if pair.len() > 1 {
                out.push(p2);
            }
        }
        out
    }

    /// The first m lags of the inverse transform of even real spectra given on bins 0..=n/2.
    fn inverse_even(&mut self, spectra: &[Vec<f64>], n: usize, m: usize) -> Vec<Vec<f64>> {
        let fft = self.plan(n, true);
        let mut out = Vec::with_capacity(spectra.len());
        let mut buf = vec![Complex::new(0.0, 0.0); n];
        for pair in spectra.chunks(2) {
            for k in 0..n {
                let kk = if k <= n / 2 { k } else { n - k };
                let im = if pair.len() > 1 { pair[1][kk] } else { 0.0 };
                buf[k] = Complex::new(pair[0][kk], im);
            }
            fft.process(&mut buf);
            out.push(buf[..m].iter().map(|c| c.re / n as f64).collect());
            if pair.len() > 1 {
                out.push(buf[..m].iter().map(|c| c.im / n as f64).collect());
            }
        }
        out
    }

    fn batch_pitch(&mut self, x: &[f64], sr: f64) -> (Vec<f64>, Vec<f64>, Vec<f64>, Vec<f64>) {
        let n = pyround(0.05 * sr) as usize;
        let h = pyround(0.005 * sr) as usize;
        let nf = if x.len() >= n { (x.len() - n) / h + 1 } else { 0 };
        let w = hanning(n);
        let lo = (sr / 1250.0) as usize;
        let hi = ((sr / 70.0) as usize + 2).min(n - 2);
        if self.pitch_fft == 0 {
            self.pitch_fft = smooth_at_least(n + hi + 1);
        }
        let nfft = self.pitch_fft;
        let m = hi + 2;
        let fwd = self.plan(nfft, false);
        let inv = self.plan(nfft, true);
        let mut scratch = vec![Complex::new(0.0, 0.0); fwd.get_inplace_scratch_len().max(inv.get_inplace_scratch_len())];
        let mut buf = vec![Complex::new(0.0, 0.0); nfft];
        let half = nfft / 2;
        let mut autocorr = |frames: [Option<&[f64]>; 2], buf: &mut Vec<Complex<f64>>, scratch: &mut Vec<Complex<f64>>, out: &mut [Vec<f64>; 2]| {
            for c in buf.iter_mut() {
                *c = Complex::new(0.0, 0.0);
            }
            for (slot, frame) in frames.iter().enumerate() {
                if let Some(fr) = frame {
                    for j in 0..n {
                        let v = fr[j] * w[j];
                        if slot == 0 { buf[j].re = v } else { buf[j].im = v }
                    }
                }
            }
            fwd.process_with_scratch(buf, scratch);
            let z0 = buf[0];
            let mut spec = vec![(0.0, 0.0); half + 1];
            for k in 0..=half {
                let z = if k == 0 { z0 } else { buf[k] };
                let zc = if k == 0 { z0.conj() } else { buf[nfft - k].conj() };
                let a = (z + zc) * 0.5;
                let b = (z - zc) * Complex::new(0.0, -0.5);
                spec[k] = (a.re * a.re + a.im * a.im, b.re * b.re + b.im * b.im);
            }
            for k in 0..nfft {
                let kk = if k <= half { k } else { nfft - k };
                buf[k] = Complex::new(spec[kk].0, spec[kk].1);
            }
            inv.process_with_scratch(buf, scratch);
            for j in 0..m {
                out[0][j] = buf[j].re / nfft as f64;
                out[1][j] = buf[j].im / nfft as f64;
            }
        };
        let mut pair = [vec![0.0; m], vec![0.0; m]];
        autocorr([Some(&w.iter().map(|_| 1.0).collect::<Vec<f64>>()), None], &mut buf, &mut scratch, &mut pair);
        let wac: Vec<f64> = pair[0].iter().map(|v| (v / pair[0][0]).max(1e-3)).collect();
        let sw: f64 = w.iter().map(|v| v * v).sum();
        let (mut t, mut f0, mut clar, mut rms) = (vec![0.0; nf], vec![0.0; nf], vec![0.0; nf], vec![0.0; nf]);
        let mut ac = vec![0.0; m];
        let mut i = 0;
        while i < nf {
            let second = if i + 1 < nf { Some(&x[(i + 1) * h..(i + 1) * h + n]) } else { None };
            autocorr([Some(&x[i * h..i * h + n]), second], &mut buf, &mut scratch, &mut pair);
            for (slot, raw) in pair.iter().enumerate() {
                let fi = i + slot;
                if fi >= nf {
                    break;
                }
                let e = raw[0].max(1e-12);
                for j in 0..m {
                    ac[j] = raw[j] / e / wac[j];
                }
                let mx = ac[lo..hi].iter().cloned().fold(f64::NEG_INFINITY, f64::max);
                let thr = 0.9 * mx;
                let mut first = lo;
                for j in lo..hi {
                    if ac[j] >= thr && ac[j - 1] <= ac[j] && ac[j + 1] <= ac[j] {
                        first = j;
                        break;
                    }
                }
                let k = first.clamp(1, m - 2);
                let (a, b, c) = (ac[k - 1], ac[k], ac[k + 1]);
                let d = a - 2.0 * b + c;
                let off = if d != 0.0 { 0.5 * (a - c) / d } else { 0.0 };
                f0[fi] = if e > 1e-9 { sr / (k as f64 + off) } else { f64::NAN };
                clar[fi] = b;
                rms[fi] = (e / sw).sqrt();
                t[fi] = ((fi * h) as f64 + n as f64 / 2.0) / sr;
            }
            i += 2;
        }
        (t, f0, clar, rms)
    }

    fn band_split(&self, spec: &[f64], sr: f64, nwin: usize) -> Vec<f64> {
        let nb = self.edges.len() - 1;
        let mut out = vec![0.0; nb];
        let mut any = vec![false; nb];
        for (k, &p) in spec.iter().enumerate() {
            let f = k as f64 * sr / nwin as f64;
            let b = self.edges.partition_point(|&e| e <= f);
            if b >= 1 && b <= nb && f >= self.edges[b - 1] && f < self.edges[b] {
                out[b - 1] += p;
                any[b - 1] = true;
            }
        }
        for b in 0..nb {
            if !any[b] {
                out[b] = 1e-20;
            }
        }
        out
    }

    fn band_rms(&mut self, sig: &[f64], hopt: f64, edges: &[(f64, f64)]) -> (Vec<f64>, Vec<f64>, Vec<f64>) {
        let m = mean(sig);
        let n = sig.len();
        let w = hanning(n);
        let frame: Vec<f64> = sig.iter().zip(&w).map(|(s, w)| (s - m) * w).collect();
        let sp = self.power_spectra(&[frame], 4 * n).remove(0);
        let fr: Vec<f64> = (0..sp.len()).map(|k| k as f64 / (4.0 * n as f64 * hopt)).collect();
        let norm = w.iter().map(|v| v * v).sum::<f64>() * 4.0 * n as f64;
        let out = edges
            .iter()
            .map(|&(lo, hi)| {
                let (mut s, mut any) = (0.0, false);
                for k in 0..sp.len() {
                    if fr[k] >= lo && fr[k] < hi {
                        s += sp[k];
                        any = true;
                    }
                }
                if any { (2.0 * s / norm).sqrt() } else { 0.0 }
            })
            .collect();
        (out, fr, sp)
    }

    pub fn features(&mut self, x: &[f64], sr: f64) -> Option<Feats> {
        let mut f = Feats::new();
        let put = |f: &mut Feats, k: &str, v: f64| {
            f.insert(k.to_string(), vec![v]);
        };
        let (t, f0, clar, rms) = self.batch_pitch(x, sr);
        let l: Vec<f64> = rms.iter().map(|r| db(r * r)).collect();
        if l.is_empty() {
            return None;
        }
        let pk = percentile(&l, 98.0);
        let on: Vec<usize> = (0..l.len()).filter(|&i| l[i] > pk - 25.0).collect();
        if on.len() < 20 {
            return None;
        }
        let (t_on, t_off) = (t[on[0]], t[on[on.len() - 1]]);
        let (mut s0, mut s1) = (t_on + 0.35, t_off - 0.25);
        if s1 - s0 < 0.35 {
            let mid = 0.5 * (t_on + t_off);
            s0 = mid - 0.2;
            s1 = mid + 0.2;
        }
        let voiced: Vec<bool> = (0..t.len()).map(|i| clar[i] > 0.8 && f0[i].is_finite()).collect();
        let sel: Vec<usize> = (0..t.len()).filter(|&i| t[i] >= s0 && t[i] <= s1 && voiced[i]).collect();
        if sel.len() < 20 {
            return None;
        }
        let f0s: Vec<f64> = sel.iter().map(|&i| f0[i]).collect();
        let ts: Vec<f64> = sel.iter().map(|&i| t[i]).collect();
        let f0m = median(&f0s);
        put(&mut f, "f0", f0m);
        let nwin = if f0m < 400.0 { 4096 } else { 2048 };
        let hop = nwin / 4;
        let i0 = (s0 * sr) as i64;
        let i1 = (s1 * sr) as i64;
        let nf = ((i1 - i0 - nwin as i64).div_euclid(hop as i64) + 1).max(0) as usize;
        let w = hanning(nwin);
        let sw: f64 = w.iter().map(|v| v * v).sum();
        let frames: Vec<Vec<f64>> = (0..nf)
            .map(|i| {
                (0..nwin)
                    .map(|j| {
                        let ix = (i0 + j as i64 + (hop * i) as i64).clamp(0, x.len() as i64 - 1) as usize;
                        x[ix] * w[j]
                    })
                    .collect()
            })
            .collect();
        if frames.len() < 2 {
            return None;
        }
        let p: Vec<Vec<f64>> = self.power_spectra(&frames, nwin).into_iter().map(|s| s.into_iter().map(|v| v / sw).collect()).collect();
        let tc: Vec<f64> = (0..nf).map(|i| (i0 as f64 + (hop * i) as f64 + nwin as f64 / 2.0) / sr).collect();
        let f0f: Vec<f64> = tc.iter().map(|&x| interp(x, &ts, &f0s)).collect();
        let nbins = p[0].len();
        let mean_spec: Vec<f64> = (0..nbins).map(|k| p.iter().map(|s| s[k]).sum::<f64>() / p.len() as f64).collect();
        f.insert("band_p".into(), self.band_split(&mean_spec, sr, nwin));
        let pow: f64 = (0..nbins)
            .filter(|&k| {
                let fr = k as f64 * sr / nwin as f64;
                (80.0..=5000.0).contains(&fr)
            })
            .map(|k| mean_spec[k])
            .sum();
        put(&mut f, "pow_80_5k", pow);
        let kk = (60.0f64.min(8000.0 / f0m)) as usize;
        let mut hp = vec![0.0; kk];
        let mut nz = vec![0.0; kk];
        for (i, ps) in p.iter().enumerate() {
            let mut fo = f0f[i];
            for _ in 0..2 {
                let mut pos = Vec::new();
                for k in 1..=kk.min(8) {
                    let c = pyround(k as f64 * fo * nwin as f64 / sr) as i64;
                    let lo_ = (c - 2).max(0) as usize;
                    let hi_ = ((c + 3).max(0) as usize).min(nbins);
                    if lo_ >= hi_ {
                        return None;
                    }
                    let j = argmax(&ps[lo_..hi_]) + lo_;
                    if j + 1 >= nbins {
                        return None;
                    }
                    let jm = if j == 0 { nbins - 1 } else { j - 1 };
                    let (a, b, cc) = ((ps[jm] + 1e-20).ln(), (ps[j] + 1e-20).ln(), (ps[j + 1] + 1e-20).ln());
                    let d = a - 2.0 * b + cc;
                    let o = if d != 0.0 { 0.5 * (a - cc) / d } else { 0.0 };
                    pos.push((j as f64 + o) * sr / nwin as f64 / k as f64);
                }
                fo = median(&pos);
            }
            for k in 1..=kk {
                let c = k as f64 * fo * nwin as f64 / sr;
                let lo_ = (c - 2.0).max(0.0) as usize;
                let hi_ = ((c + 3.0) as usize).min(nbins);
                if lo_ >= hi_ {
                    return None;
                }
                hp[k - 1] += ps[lo_..hi_].iter().cloned().fold(f64::NEG_INFINITY, f64::max);
                let cm = (k as f64 + 0.5) * fo * nwin as f64 / sr;
                let half = 0.12 * fo * nwin as f64 / sr;
                let lo2 = pyround(cm - half) as i64;
                let hi2 = ((pyround(cm + half) as i64) + 1).min(nbins as i64);
                nz[k - 1] += if hi2 > lo2 { mean(&ps[lo2 as usize..hi2 as usize]) } else { 1e-20 };
            }
        }
        let np_ = p.len() as f64;
        let harm: Vec<f64> = hp.iter().map(|v| v / np_).collect();
        let noise: Vec<f64> = nz.iter().map(|v| v / np_).collect();
        let mut hn = Vec::new();
        for &(lo_, hi_) in &[(0.0, 1000.0), (1000.0, 2000.0), (2000.0, 4000.0), (4000.0, 8000.0)] {
            let (mut sh, mut sn, mut cnt) = (0.0, 0.0, 0);
            for k in 0..kk {
                let kf = f0m * (k + 1) as f64;
                if kf >= lo_ && kf < hi_ {
                    sh += harm[k];
                    sn += noise[k];
                    cnt += 1;
                }
            }
            hn.push(if cnt >= 1 { db(sh) - db(sn) } else { f64::NAN });
        }
        f.insert("harm_p".into(), harm);
        f.insert("noise_p".into(), noise);
        put(&mut f, "K", kk as f64);
        f.insert("hnr_bands".into(), hn);
        let a0 = (s0 * sr) as usize;
        let a1 = ((s1 * sr) as usize).min(x.len());
        let seg = &x[a0.min(a1)..a1];
        let ln = seg.len();
        let mut buf: Vec<Complex<f64>> = seg.iter().map(|&v| Complex::new(v, 0.0)).collect();
        self.plan(ln, false).process(&mut buf);
        let npos = (ln - 1) / 2 + 1;
        for k in 0..ln {
            let fq = if k < npos { k as f64 } else { (ln - k) as f64 } / (ln as f64 * (1.0 / sr));
            let keep = (2000.0..=5000.0).contains(&fq) && k < ln / 2;
            buf[k] = if keep { buf[k] * 2.0 } else { Complex::new(0.0, 0.0) };
        }
        self.plan(ln, true).process(&mut buf);
        let env: Vec<f64> = buf.iter().map(|c| c.norm() / ln as f64).collect();
        let per = pyround(sr / f0m) as usize;
        let mut cr = Vec::new();
        let mut j = 0;
        while j + per < env.len() {
            let e = &env[j..j + per];
            let r = (e.iter().map(|v| v * v).sum::<f64>() / per as f64).sqrt();
            if r > 1e-12 {
                cr.push(e.iter().cloned().fold(f64::NEG_INFINITY, f64::max) / r);
            }
            j += per;
        }
        put(&mut f, "crest", if cr.is_empty() { f64::NAN } else { median(&cr) });
        let cents: Vec<f64> = f0s.iter().map(|v| 1200.0 * (v / f0m).log2()).collect();
        let ed = [(0.4, 3.0), (3.0, 9.0), (9.0, 40.0)];
        let ed2 = [(0.4, 2.0), (2.0, 10.0), (10.0, 40.0)];
        let (pm, fr_, sp) = self.band_rms(&cents, 0.005, &ed);
        f.insert("pitch_mod".into(), pm);
        let lv: Vec<f64> = sel.iter().map(|&i| l[i]).collect();
        f.insert("level_mod".into(), self.band_rms(&lv, 0.005, &ed).0);
        f.insert("pmod2".into(), self.band_rms(&cents, 0.005, &ed2).0);
        f.insert("lmod2".into(), self.band_rms(&lv, 0.005, &ed2).0);
        let (mut num, mut den, mut any) = (0.0, 0.0, false);
        for k in 0..sp.len() {
            if fr_[k] >= 2.0 && fr_[k] < 10.0 {
                num += fr_[k] * sp[k];
                den += sp[k];
                any = true;
            }
        }
        put(&mut f, "vib_rate", if any && den > 0.0 { num / den } else { f64::NAN });
        let steady = median(&lv);
        let ls: Vec<f64> = l.iter().map(|v| v - steady).collect();
        let first_cross = |level: f64| ls.iter().position(|&v| v >= level).map_or(f64::NAN, |i| t[i]);
        let (t20, t1) = (first_cross(-20.0), first_cross(-1.0));
        put(&mut f, "rise_ms", (t1 - t20) * 1000.0);
        let vt = (0..t.len()).find(|&i| voiced[i] && t[i] >= t20 - 0.2).map_or(f64::NAN, |i| t[i]);
        put(&mut f, "air_ms", (vt - t20) * 1000.0);
        let on_sel: Vec<usize> = (0..t.len()).filter(|&i| t[i] >= vt && t[i] < vt + 0.15 && voiced[i]).collect();
        let oc: Vec<f64> = if on_sel.len() >= 3 {
            on_sel.iter().map(|&i| 1200.0 * (f0[i] / f0m).log2()).filter(|v| v.abs() < 400.0).collect()
        } else {
            Vec::new()
        };
        put(&mut f, "onset_ct", if oc.len() >= 3 { mean(&oc) } else { f64::NAN });
        let last = ls.iter().rposition(|&v| v >= -1.0);
        let last20 = ls.iter().rposition(|&v| v >= -20.0);
        put(&mut f, "fall_ms", match (last, last20) {
            (Some(a), Some(b)) => (t[b] - t[a]) * 1000.0,
            _ => f64::NAN,
        });
        Some(f)
    }

    /// The distance groups and total of render features fs against recording features fr.
    pub fn distance(&self, fr: &Feats, fs: &Feats) -> Vec<(&'static str, Vec<f64>)> {
        let g1 = |f: &Feats, k: &str| f[k][0];
        let mut out: Vec<(&'static str, Vec<f64>)> = Vec::new();
        let g = db(g1(fr, "pow_80_5k")) - db(g1(fs, "pow_80_5k"));
        out.push(("gain_db", vec![g]));
        let res_band: Vec<f64> = fr["band_p"].iter().zip(&fs["band_p"]).map(|(r, s)| 24.0 * ((db(*s) + g - db(*r)) / 24.0).tanh()).collect();
        let f0 = g1(fr, "f0");
        let kept: Vec<f64> = res_band.iter().enumerate().filter(|(b, _)| self.edges[b + 1] > 0.8 * f0).map(|(_, v)| (v / 3.0).powi(2)).collect();
        let d_env = mean(&kept).sqrt();
        out.push(("res_band", res_band));
        out.push(("d_env", vec![d_env]));
        let mk = (g1(fr, "K").min(g1(fs, "K"))) as usize;
        let res_h: Vec<f64> = (0..mk).map(|k| 24.0 * ((db(fs["harm_p"][k]) + g - db(fr["harm_p"][k])) / 24.0).tanh()).collect();
        let d_harm = mean(&res_h.iter().map(|v| (v / 4.0).powi(2)).collect::<Vec<_>>()).sqrt();
        out.push(("res_harm", res_h));
        out.push(("d_harm", vec![d_harm]));
        let res_n: Vec<f64> = fs["hnr_bands"].iter().zip(&fr["hnr_bands"]).map(|(s, r)| s - r).collect();
        let fin: Vec<f64> = res_n.iter().filter(|v| v.is_finite()).map(|v| (v / 4.0).powi(2)).collect();
        let d_noise = if fin.is_empty() { f64::NAN } else { mean(&fin).sqrt() };
        out.push(("res_hnr", res_n));
        out.push(("d_noise", vec![d_noise]));
        let lr = |a: &[f64], b: &[f64], c: f64| -> Vec<f64> { a.iter().zip(b).map(|(s, r)| ((s + c) / (r + c)).log2()).collect() };
        let pm = lr(&fs["pitch_mod"], &fr["pitch_mod"], 0.3);
        let lm = lr(&fs["level_mod"], &fr["level_mod"], 0.05);
        let old = mean(&pm.iter().chain(&lm).map(|v| v * v / (0.7 * 0.7)).collect::<Vec<_>>()).sqrt();
        out.push(("res_pmod", pm));
        out.push(("res_lmod", lm));
        out.push(("d_mod_old", vec![old]));
        let pm2 = lr(&fs["pmod2"], &fr["pmod2"], 0.3);
        let lm2 = lr(&fs["lmod2"], &fr["lmod2"], 0.05);
        let wv = (fr["pmod2"][1].min(fs["pmod2"][1]) / 6.0).min(1.0);
        let (vr, vs) = (g1(fr, "vib_rate"), g1(fs, "vib_rate"));
        let rr = if vr.is_finite() && vs.is_finite() { (vs / vr).log2() / 0.3 * wv } else { 0.0 };
        let all: Vec<f64> = pm2.iter().map(|v| v / 0.7).chain(lm2.iter().map(|v| v / 0.7)).chain([rr]).collect();
        let d_mod = mean(&all.iter().map(|v| v * v).collect::<Vec<_>>()).sqrt();
        out.push(("d_mod", vec![d_mod]));
        out.push(("res_pmod2", pm2));
        out.push(("res_lmod2", lm2));
        out.push(("res_rate", vec![rr]));
        let lg = |a: f64, b: f64| if a.is_finite() && b.is_finite() { (a.max(1.0) / b.max(1.0)).log2() / 0.5 } else { f64::NAN };
        let df = |a: f64, b: f64, s: f64| if a.is_finite() && b.is_finite() { (a - b) / s } else { f64::NAN };
        let on = vec![
            lg(g1(fs, "rise_ms"), g1(fr, "rise_ms")),
            df(g1(fs, "air_ms"), g1(fr, "air_ms"), 30.0),
            df(g1(fs, "onset_ct"), g1(fr, "onset_ct"), 15.0),
            lg(g1(fs, "fall_ms"), g1(fr, "fall_ms")),
        ];
        let fin: Vec<f64> = on.iter().filter(|v| v.is_finite()).map(|v| v * v).collect();
        let d_onset = if fin.is_empty() { 0.0 } else { mean(&fin).sqrt() };
        out.push(("res_onset", on));
        out.push(("d_onset", vec![d_onset]));
        let (cr, cs) = (g1(fr, "crest"), g1(fs, "crest"));
        let res_c = if cr.is_finite() && cs.is_finite() { cs - cr } else { f64::NAN };
        let d_fine = if res_c.is_finite() { res_c.abs() / 0.3 } else { 0.0 };
        out.push(("res_crest", vec![res_c]));
        out.push(("d_fine", vec![d_fine]));
        let total = mean(&[d_env, d_harm, d_noise, d_mod, d_onset, d_fine].map(|v| v * v)).sqrt();
        out.push(("total", vec![total]));
        out
    }
}

/// Reference features from a text file: lines "id key v1 v2 ...".
pub fn load(path: &str) -> Result<HashMap<String, Feats>, String> {
    let text = std::fs::read_to_string(path).map_err(|e| e.to_string())?;
    let mut all: HashMap<String, Feats> = HashMap::new();
    for line in text.lines() {
        let mut w = line.split_whitespace();
        let (Some(id), Some(key)) = (w.next(), w.next()) else { continue };
        let vals = w.map(|v| if v == "nan" { f64::NAN } else { v.parse::<f64>().unwrap_or(f64::NAN) }).collect();
        all.entry(id.to_string()).or_default().insert(key.to_string(), vals);
    }
    Ok(all)
}

pub fn json(d: &[(&'static str, Vec<f64>)], scalar: &[&str]) -> String {
    let num = |v: f64| if v.is_finite() { format!("{v:e}") } else { "NaN".to_string() };
    let parts: Vec<String> = d
        .iter()
        .map(|(k, v)| {
            if scalar.contains(k) {
                format!("\"{k}\": {}", num(v[0]))
            } else {
                format!("\"{k}\": [{}]", v.iter().map(|x| num(*x)).collect::<Vec<_>>().join(", "))
            }
        })
        .collect();
    format!("{{{}}}", parts.join(", "))
}
