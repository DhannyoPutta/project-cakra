//! How far an average of a few numbers can be from the true one: the t distribution of Student.
//!
//! DuckDB does not know it. Of a small sample there is an exact formula with a short sum (Abramowitz
//! and Stegun, "Handbook of Mathematical Functions", 26.7.3 and 26.7.4). The one for a large sample
//! (26.7.5) begins at the normal distribution and gets better the larger the sample is.

use std::f64::consts::{FRAC_2_PI, FRAC_PI_2};

/// So many times its usual error, a normal number is not farther from the true one, 95 times of 100.
pub(super) const NORMAL: f64 = 1.959_963_984_540_054;

const SURE: f64 = 0.95;
/// From here on, both formulas give the same twelve digits.
const LARGE: u64 = 200;

/// The same for an average whose spread is only known from its own rows. `free` is one less than
/// there are rows, and at least 1.
pub(super) fn student(free: u64) -> f64 {
    let v = free as f64;
    if free > LARGE {
        let z = NORMAL;
        let z2 = z * z;
        let one = z * (z2 + 1.0) / 4.0;
        let two = z * ((5.0 * z2 + 16.0) * z2 + 3.0) / 96.0;
        let three = z * (((3.0 * z2 + 19.0) * z2 + 17.0) * z2 - 15.0) / 384.0;
        let four = z * ((((79.0 * z2 + 776.0) * z2 + 1482.0) * z2 - 1920.0) * z2 - 945.0) / 92160.0;
        return z + (one + (two + (three + four / v) / v) / v) / v;
    }
    // The share only grows with the angle, so halving the way finds where it is 95%.
    let (mut low, mut high) = (0.0, FRAC_PI_2);
    for _ in 0..60 {
        let middle = f64::midpoint(low, high);
        if share_within(middle, free) < SURE {
            low = middle;
        } else {
            high = middle;
        }
    }
    v.sqrt() * low.tan()
}

/// How much is between `-t` and `t`, where the tangent of `angle` is `t / sqrt(free)`.
fn share_within(angle: f64, free: u64) -> f64 {
    let (sine, cosine) = angle.sin_cos();
    let is_odd = free % 2 == 1;
    let mut term = if is_odd { cosine } else { 1.0 };
    let mut sum = 0.0;
    for i in 0..free / 2 {
        sum += term;
        let i = i as f64;
        let next = match is_odd {
            true => (2.0 * i + 2.0) / (2.0 * i + 3.0),
            false => (2.0 * i + 1.0) / (2.0 * i + 2.0),
        };
        term *= next * cosine * cosine;
    }
    match is_odd {
        true => FRAC_2_PI * (angle + sine * sum),
        false => sine * sum,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parts::testing::{expected, numbers};

    #[test]
    fn it_is_the_same_as_that_of_scipy() {
        let (_, says) = expected("student");
        let all = numbers(&says["free"]).into_iter().zip(numbers(&says["t"]));
        assert!(all.len() > 200);
        for (free, t) in all {
            let ours = student(free as u64);
            assert!((ours / t - 1.0).abs() < 1e-11, "{free}: {ours} {t}");
        }
    }

    #[test]
    fn it_goes_down_to_the_normal_one() {
        assert!((student(1) - 12.706_204_736).abs() < 1e-8);
        assert!((1..2000).all(|free| student(free) > student(free + 1)));
        assert!((student(50_000_000) - NORMAL).abs() < 1e-7);
    }
}
