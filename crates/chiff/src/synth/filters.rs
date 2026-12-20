/// A biquad's coefficients, `a0` = 1.
#[derive(Debug, Clone, Copy)]
pub(crate) struct Biquad {
    pub(crate) b0: f64,
    pub(crate) b1: f64,
    pub(crate) b2: f64,
    pub(crate) a1: f64,
    pub(crate) a2: f64,
}

/// `values` through `filter`, in place, from rest.
pub(crate) fn filter_in_place(filter: Biquad, values: &mut [f64]) {
    let Biquad { b0, b1, b2, a1, a2 } = filter;
    let (mut x1, mut x2, mut y1, mut y2) = (0.0, 0.0, 0.0, 0.0);
    for value in values {
        let x = *value;
        let y = b0 * x + b1 * x1 + b2 * x2 - a1 * y1 - a2 * y2;
        x2 = x1;
        x1 = x;
        y2 = y1;
        y1 = y;
        *value = y;
    }
}
