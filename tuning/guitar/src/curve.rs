//! Curves over Hz, given at nodes and read between them over the logarithm
//! of the Hz, and what holds them smooth in a fit.

/// Where `hz` lies among `nodes`: the node below it and how far on it is to
/// the next, from 0 to 1.
pub fn place(nodes: &[f64], hz: f64) -> (usize, f64) {
    let next = nodes
        .partition_point(|&at| at < hz)
        .clamp(1, nodes.len() - 1);
    let (from, to) = (nodes[next - 1], nodes[next]);
    let t = (hz / from).ln() / (to / from).ln();
    (next - 1, t.clamp(0.0, 1.0))
}

/// The curve of `values` at `nodes`, at `hz`.
pub fn read(nodes: &[f64], values: &[f64], hz: f64) -> f64 {
    let (i, t) = place(nodes, hz);
    values[i] + (values[i + 1] - values[i]) * t
}

/// The squares of a fit: `a` x = `b` where they are least.
#[derive(Clone)]
pub struct Squares {
    pub a: Vec<Vec<f64>>,
    pub b: Vec<f64>,
}

impl Squares {
    /// `count` unknowns, each held to 0 by `hold`.
    pub fn new(count: usize, hold: f64) -> Squares {
        let mut a = vec![vec![0.0; count]; count];
        for (i, row) in a.iter_mut().enumerate() {
            row[i] = hold;
        }
        Squares {
            a,
            b: vec![0.0; count],
        }
    }

    /// Asks that the sum of the unknowns `at`, each times its factor, be
    /// `value`.
    pub fn ask(&mut self, at: &[(usize, f64)], value: f64, weight: f64) {
        for &(i, x) in at {
            self.b[i] += weight * x * value;
            for &(j, y) in at {
                self.a[i][j] += weight * x * y;
            }
        }
    }

    /// Asks that each of the unknowns `which` be 0.
    pub fn hold(&mut self, which: std::ops::Range<usize>, weight: f64) {
        for i in which {
            self.ask(&[(i, 1.0)], 0.0, weight);
        }
    }

    /// Asks that the curve of `count` unknowns from `from` on bend little.
    pub fn unbent(&mut self, from: usize, count: usize, weight: f64) {
        for i in from..from + count - 2 {
            self.ask(&[(i, 1.0), (i + 1, -2.0), (i + 2, 1.0)], 0.0, weight);
        }
    }

    /// Asks that the curve of `count` unknowns from `from` on, 0 before
    /// them, be level.
    pub fn level(&mut self, from: usize, count: usize, weight: f64) {
        self.ask(&[(from, 1.0)], 0.0, weight);
        for i in from + 1..from + count {
            self.ask(&[(i - 1, -1.0), (i, 1.0)], 0.0, weight);
        }
    }
}

/// How much an error counts that is `size` times what is usual.
pub fn weight(size: f64) -> f64 {
    1.0 / (1.0 + size * size).sqrt()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_over_the_logarithm_and_holds_the_ends() {
        let nodes = [100.0, 400.0, 1600.0];
        let values = [0.0, 2.0, -2.0];
        assert!((read(&nodes, &values, 200.0) - 1.0).abs() < 1e-12);
        assert!((read(&nodes, &values, 800.0)).abs() < 1e-12);
        assert_eq!(read(&nodes, &values, 50.0), 0.0);
        assert_eq!(read(&nodes, &values, 5000.0), -2.0);
    }
}
