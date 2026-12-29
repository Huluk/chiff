//! A Fourier transform for filtering: its spectra stay in the order the
//! transform leaves them in, that of the bits reversed.

use core::f64::consts::PI;

use super::tail::Spectra;

/// Transforms of one length, a power of two from 2 on.
#[derive(Debug, Clone)]
pub(super) struct Fft {
    length: usize,
    /// The cosines and sines of each stage, that of the whole length first.
    cos: Vec<f64>,
    sin: Vec<f64>,
}

impl Fft {
    pub(super) fn new(length: usize) -> Fft {
        debug_assert!(length.is_power_of_two() && length >= 2);
        let halves = core::iter::successors(Some(length / 2), |half| Some(half / 2));
        let angles = halves
            .take_while(|&half| half > 0)
            .flat_map(|half| (0..half).map(move |i| PI * i as f64 / half as f64));
        let (cos, sin) = angles.map(|angle| (angle.cos(), angle.sin())).unzip();
        Fft { length, cos, sin }
    }

    /// The frequency, in cycles over the length, at place `i` of a spectrum;
    /// and the place of a frequency.
    pub(super) fn cycles(&self, i: usize) -> usize {
        i.reverse_bits() >> (usize::BITS - self.length.trailing_zeros())
    }

    /// `re` and `im` to their spectrum.
    pub(super) fn forward(&self, re: &mut [f64], im: &mut [f64]) {
        let mut half = self.length / 2;
        let mut at = 0;
        while half > 0 {
            let (cos, sin) = (&self.cos[at..at + half], &self.sin[at..at + half]);
            let both = re
                .chunks_exact_mut(2 * half)
                .zip(im.chunks_exact_mut(2 * half));
            for (re, im) in both {
                let (re_a, re_b) = re.split_at_mut(half);
                let (im_a, im_b) = im.split_at_mut(half);
                let (re_b, im_b) = (&mut re_b[..half], &mut im_b[..half]);
                for i in 0..half {
                    let (x, y) = (re_a[i] - re_b[i], im_a[i] - im_b[i]);
                    re_a[i] += re_b[i];
                    im_a[i] += im_b[i];
                    re_b[i] = x * cos[i] + y * sin[i];
                    im_b[i] = y * cos[i] - x * sin[i];
                }
            }
            at += half;
            half /= 2;
        }
    }

    /// A spectrum back to `re` and `im`, times the length.
    pub(super) fn backward(&self, re: &mut [f64], im: &mut [f64]) {
        let mut half = 1;
        let mut at = self.length - 1;
        while half < self.length {
            at -= half;
            let (cos, sin) = (&self.cos[at..at + half], &self.sin[at..at + half]);
            let both = re
                .chunks_exact_mut(2 * half)
                .zip(im.chunks_exact_mut(2 * half));
            for (re, im) in both {
                let (re_a, re_b) = re.split_at_mut(half);
                let (im_a, im_b) = im.split_at_mut(half);
                let (re_b, im_b) = (&mut re_b[..half], &mut im_b[..half]);
                for i in 0..half {
                    let x = re_b[i] * cos[i] - im_b[i] * sin[i];
                    let y = im_b[i] * cos[i] + re_b[i] * sin[i];
                    re_b[i] = re_a[i] - x;
                    im_b[i] = im_a[i] - y;
                    re_a[i] += x;
                    im_a[i] += y;
                }
            }
            half *= 2;
        }
    }
}

impl Fft {
    /// The spectrum of real `samples`, silence after them, up to half the
    /// length in place `at` of `to`; `work` holds as many as a transform.
    pub(super) fn spectrum(
        &self,
        samples: &[f64],
        work: &mut [Vec<f64>; 2],
        to: &mut Spectra,
        at: usize,
    ) {
        let [re, im] = work;
        re[..samples.len()].copy_from_slice(samples);
        re[samples.len()..].fill(0.0);
        im.fill(0.0);
        self.forward(re, im);
        let half = self.length / 2 + 1;
        for (to, from) in [(&mut to.re, re), (&mut to.im, im)] {
            for (cycles, to) in to[at * half..][..half].iter_mut().enumerate() {
                *to = from[self.cycles(cycles)] as f32;
            }
        }
    }

    /// The real samples of spectra `a` and `b` up to half the length, times the
    /// length, in the two of `work`.
    pub(super) fn samples(&self, a: &Spectra, b: &Spectra, work: &mut [Vec<f64>; 2]) {
        let [re, im] = work;
        for cycles in 0..=self.length / 2 {
            let (at, back) = (
                self.cycles(cycles),
                self.cycles((self.length - cycles) % self.length),
            );
            let (a_re, a_im) = (f64::from(a.re[cycles]), f64::from(a.im[cycles]));
            let (b_re, b_im) = (f64::from(b.re[cycles]), f64::from(b.im[cycles]));
            // As one spectrum of complex samples, b's the imaginary parts.
            (re[back], im[back]) = (a_re + b_im, b_re - a_im);
            (re[at], im[at]) = (a_re - b_im, a_im + b_re);
        }
        self.backward(re, im);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn transforms_as_defined_and_back() {
        for length in [2, 8, 64] {
            let fft = Fft::new(length);
            let signal = |i: usize| ((i * i % 7) as f64 - 3.0, (i * 5 % 11) as f64 / 4.0);
            let (mut re, mut im): (Vec<f64>, Vec<f64>) = (0..length).map(signal).unzip();
            fft.forward(&mut re, &mut im);
            for i in 0..length {
                let turn = 2.0 * PI * fft.cycles(i) as f64 / length as f64;
                let (mut x, mut y) = (0.0, 0.0);
                for n in 0..length {
                    let ((a, b), (s, c)) = (signal(n), (turn * n as f64).sin_cos());
                    x += a * c + b * s;
                    y += b * c - a * s;
                }
                assert!((re[i] - x).abs() < 1e-9 && (im[i] - y).abs() < 1e-9);
            }
            fft.backward(&mut re, &mut im);
            for i in 0..length {
                let (a, b) = signal(i);
                let scale = length as f64;
                assert!((re[i] / scale - a).abs() < 1e-12 && (im[i] / scale - b).abs() < 1e-12);
            }
        }
    }
}
