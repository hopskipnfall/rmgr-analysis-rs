//! Arithmetic that agrees with the TypeScript library, and gives the same results on every
//! platform. The standard library's trigonometry depends on the platform, so use this instead.

pub(crate) use libm::{acos, atan2, cos, sin};

/// `Math.round`: halves go up, not away from zero.
pub(crate) fn round(x: f64) -> f64 {
    let floor = x.floor();
    if x - floor >= 0.5 {
        floor + 1.0
    } else {
        floor
    }
}

/// `Math.sign`: zero stays zero, unlike [`f64::signum`].
pub(crate) fn sign(x: f64) -> f64 {
    if x == 0.0 {
        x
    } else {
        x.signum()
    }
}

/// `Math.hypot` as V8 computes it: scaled, with Kahan summation.
pub(crate) fn hypot(x: f64, y: f64) -> f64 {
    let max = x.abs().max(y.abs());
    if max == 0.0 {
        return 0.0;
    }
    let mut sum = 0.0;
    let mut compensation = 0.0;
    for v in [x, y] {
        let n = v.abs() / max;
        let summand = n * n - compensation;
        let preliminary = sum + summand;
        compensation = (preliminary - sum) - summand;
        sum = preliminary;
    }
    sum.sqrt() * max
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rounds_halves_up() {
        assert_eq!(round(2.5), 3.0);
        assert_eq!(round(-2.5), -2.0);
        assert_eq!(round(0.49999999999999994), 0.0);
    }

    #[test]
    fn sign_of_zero_is_zero() {
        assert_eq!(sign(0.0), 0.0);
        assert_eq!(sign(-3.0), -1.0);
    }
}
