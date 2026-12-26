//! Fitting a model's parameters to data: least squares within bounds, hard
//! outliers counting less.

/// How far a parameter is moved to see what it changes.
const STEP: f64 = 1e-4;

/// The parameters within `bounds` that make `residuals` smallest, from
/// `start` on: the sum of 2 (√(1 + r²) − 1) over the residuals r, so that one
/// well above 1 counts by its size and not by its square
/// (Levenberg-Marquardt, the weights set anew at each step). A local minimum:
/// of a model with several, `start` decides.
pub fn fit(
    start: &[f64],
    bounds: &[(f64, f64)],
    residuals: impl Fn(&[f64]) -> Vec<f64>,
) -> Vec<f64> {
    assert_eq!(start.len(), bounds.len());
    let within = |x: &mut Vec<f64>| {
        for (x, (low, high)) in x.iter_mut().zip(bounds) {
            *x = x.clamp(*low, *high);
        }
    };
    let mut x = start.to_vec();
    within(&mut x);
    let mut now = residuals(&x);
    let mut lowest = cost(&now);
    let mut caution = 1e-2;
    for _ in 0..200 {
        let columns: Vec<Vec<f64>> = (0..x.len())
            .map(|i| {
                let mut moved = x.clone();
                let step = if x[i] + STEP > bounds[i].1 {
                    -STEP
                } else {
                    STEP
                };
                moved[i] += step;
                let there = residuals(&moved);
                there
                    .iter()
                    .zip(&now)
                    .map(|(a, b)| (a - b) / step)
                    .collect()
            })
            .collect();
        let weights: Vec<f64> = now.iter().map(|r| 1.0 / (1.0 + r * r).sqrt()).collect();
        let slope: Vec<f64> = columns
            .iter()
            .map(|c| {
                c.iter()
                    .zip(&now)
                    .zip(&weights)
                    .map(|((c, r), w)| c * r * w)
                    .sum()
            })
            .collect();
        // A parameter pushed against its bound stays there.
        let free: Vec<usize> = (0..x.len())
            .filter(|&i| {
                let (low, high) = bounds[i];
                !(x[i] <= low && slope[i] > 0.0 || x[i] >= high && slope[i] < 0.0)
            })
            .collect();
        let normal: Vec<Vec<f64>> = free
            .iter()
            .map(|&i| {
                let row = free.iter().map(|&j| {
                    let pairs = columns[i].iter().zip(&columns[j]).zip(&weights);
                    pairs.map(|((a, b), w)| a * b * w).sum()
                });
                row.collect()
            })
            .collect();
        let mut better = None;
        while caution < 1e8 {
            let mut damped = normal.clone();
            for (i, row) in damped.iter_mut().enumerate() {
                row[i] += caution * row[i].max(1e-9);
            }
            let down: Vec<f64> = free.iter().map(|&i| -slope[i]).collect();
            if let Some(step) = solve(damped, down) {
                let mut next = x.clone();
                for (&i, step) in free.iter().zip(step) {
                    next[i] += step;
                }
                within(&mut next);
                let there = residuals(&next);
                let cost = cost(&there);
                if cost < lowest {
                    better = Some((next, there, cost));
                    break;
                }
            }
            caution *= 4.0;
        }
        let Some((next, there, cost)) = better else {
            break;
        };
        let gained = lowest - cost;
        (x, now, lowest) = (next, there, cost);
        caution = (caution / 8.0).max(1e-9);
        if gained < 1e-9 * lowest {
            break;
        }
    }
    x
}

/// What [`fit`] makes smallest.
pub fn cost(residuals: &[f64]) -> f64 {
    let each = residuals.iter().map(|r| 2.0 * ((1.0 + r * r).sqrt() - 1.0));
    each.sum()
}

/// `x` where `a` x = `b`, `a` symmetric and positive (Cholesky); none where
/// it is not.
pub fn solve(mut a: Vec<Vec<f64>>, mut b: Vec<f64>) -> Option<Vec<f64>> {
    let n = b.len();
    for i in 0..n {
        for j in 0..=i {
            let known: f64 = (0..j).map(|k| a[i][k] * a[j][k]).sum();
            let left = a[i][j] - known;
            if i > j {
                a[i][j] = left / a[j][j];
            } else if left > 0.0 {
                a[i][i] = left.sqrt();
            } else {
                return None;
            }
        }
        let known: f64 = (0..i).map(|k| a[i][k] * b[k]).sum();
        b[i] = (b[i] - known) / a[i][i];
    }
    for i in (0..n).rev() {
        let known: f64 = (i + 1..n).map(|k| a[k][i] * b[k]).sum();
        b[i] = (b[i] - known) / a[i][i];
    }
    Some(b)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A fall found again, an outlier hardly moving it.
    #[test]
    fn finds_a_fall_despite_an_outlier() {
        let mut heard: Vec<f64> = (0..40).map(|t| 3.0 * (-0.1 * f64::from(t)).exp()).collect();
        heard[7] += 50.0;
        let left = |x: &[f64]| {
            let at = |(t, y): (usize, &f64)| 10.0 * (y - x[0] * (-x[1] * t as f64).exp());
            heard.iter().enumerate().map(at).collect::<Vec<_>>()
        };
        let x = fit(&[1.0, 0.5], &[(0.0, 10.0), (0.0, 1.0)], left);
        assert!(
            (x[0] - 3.0).abs() < 0.03 && (x[1] - 0.1).abs() < 0.002,
            "{x:?}"
        );
        let x = fit(&[1.0, 0.5], &[(0.0, 2.0), (0.0, 1.0)], left);
        assert!(x[0] == 2.0 && x[1] < 0.1, "{x:?}");
    }
}
