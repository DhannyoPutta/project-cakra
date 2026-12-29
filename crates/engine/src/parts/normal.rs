//! The normal curve: which number has so many percent below it, and between which two numbers
//! chance alone puts one row of a sorted table.
//!
//! The first is the algorithm AS 241 of Michael Wichura (1988), exact to about 16 digits. For the
//! second, the share of a normal curve below the row in the place `i` of `n` follows the beta
//! distribution with `i` and `n + 1 - i`, whatever is measured.

/// Of all rows in this place, so many are below what chance alone does. As many are above.
const RARE: f64 = 0.025;

/// Where a normal curve with its middle at 0 and a width of 1 has this share below it.
pub(super) fn normal(share: f64) -> f64 {
    let from_middle = share - 0.5;
    if from_middle.abs() <= 0.425 {
        let r = 0.180_625 - from_middle * from_middle;
        let above = [
            2_509.080_928_730_122_7,
            33_430.575_583_588_13,
            67_265.770_927_008_7,
            45_921.953_931_549_87,
            13_731.693_765_509_46,
            1_971.590_950_306_551_3,
            133.141_667_891_784_38,
            3.387_132_872_796_366_5,
        ];
        let below = [
            5_226.495_278_852_854,
            28_729.085_735_721_943,
            39_307.895_800_092_71,
            21_213.794_301_586_597,
            5_394.196_021_424_751,
            687.187_007_492_057_9,
            42.313_330_701_600_91,
            1.0,
        ];
        return from_middle * along(&above, r) / along(&below, r);
    }
    let r = (-share.min(1.0 - share).ln()).sqrt();
    let far = if r <= 5.0 {
        let above = [
            7.745_450_142_783_414e-4,
            0.022_723_844_989_269_184,
            0.241_780_725_177_450_6,
            1.270_458_252_452_368_4,
            3.647_848_324_763_204_5,
            5.769_497_221_460_691,
            4.630_337_846_156_546,
            1.423_437_110_749_683_5,
        ];
        let below = [
            1.050_750_071_644_416_9e-9,
            5.475_938_084_995_345e-4,
            0.015_198_666_563_616_457,
            0.148_103_976_427_480_08,
            0.689_767_334_985_1,
            1.676_384_830_183_803_8,
            2.053_191_626_637_759,
            1.0,
        ];
        along(&above, r - 1.6) / along(&below, r - 1.6)
    } else {
        let above = [
            2.010_334_399_292_288_1e-7,
            2.711_555_568_743_487_6e-5,
            0.001_242_660_947_388_078_4,
            0.026_532_189_526_576_124,
            0.296_560_571_828_504_87,
            1.784_826_539_917_291_3,
            5.463_784_911_164_114,
            6.657_904_643_501_103,
        ];
        let below = [
            2.044_263_103_389_939_8e-15,
            1.421_511_758_316_446e-7,
            1.846_318_317_510_054_8e-5,
            7.868_691_311_456_133e-4,
            0.014_875_361_290_850_615,
            0.136_929_880_922_735_8,
            0.599_832_206_555_888,
            1.0,
        ];
        along(&above, r - 5.0) / along(&below, r - 5.0)
    };
    far.copysign(from_middle)
}

/// Between which two numbers of the normal curve the row in the place `i` of `n` is, 95 times of
/// 100, if the numbers really follow it. The first place is 1.
pub(super) fn by_chance(i: u64, n: u64) -> (f64, f64) {
    // Seen from the other end, the largest one is the smallest.
    (lowest(i, n), -lowest(n + 1 - i, n))
}

fn lowest(i: u64, n: u64) -> f64 {
    let (a, b) = (i as f64, (n + 1 - i) as f64);
    let all = ln_gamma(a + b) - ln_gamma(a) - ln_gamma(b);
    // By how many times a share is of the rest, so that a very small one is as exact as others.
    let (mut low, mut high) = (-800.0, 800.0);
    let mut at = (a / b).ln() + normal(RARE) * (1.0 / a + 1.0 / b).sqrt();
    for _ in 0..100 {
        let (below, slope) = share_below(at, a, b, all);
        if below < RARE {
            low = at;
        } else {
            high = at;
        }
        // The step of Newton, or the middle where that leads away.
        let next = at - (below - RARE) / slope;
        let next = match next > low && next < high {
            true => next,
            false => f64::midpoint(low, high),
        };
        if (next - at).abs() < 1e-14 * at.abs().max(1.0) {
            break;
        }
        at = next;
    }
    normal(1.0 / (1.0 + (-at).exp()))
}

/// How much of the beta distribution is below this place, and how fast that grows there.
fn share_below(at: f64, a: f64, b: f64, all: f64) -> (f64, f64) {
    let share = 1.0 / (1.0 + (-at).exp());
    let rest = 1.0 / (1.0 + at.exp());
    let slope = (all + a * share.ln() + b * rest.ln()).exp();
    let below = match share < (a + 1.0) / (a + b + 2.0) {
        true => slope * fraction(a, b, share) / a,
        false => 1.0 - slope * fraction(b, a, rest) / b,
    };
    (below, slope)
}

/// The continued fraction of the incomplete beta function (Abramowitz and Stegun, 26.5.8), worked
/// out from its beginning on, as Lentz does it.
fn fraction(a: f64, b: f64, x: f64) -> f64 {
    const TINY: f64 = 1e-300;
    let there = |number: f64| if number.abs() < TINY { TINY } else { number };
    let mut c = 1.0;
    let mut d = 1.0 / there(1.0 - (a + b) * x / (a + 1.0));
    let mut sum = d;
    for m in 1..100_000 {
        let m = f64::from(m);
        let even = m * (b - m) * x / ((a + 2.0 * m - 1.0) * (a + 2.0 * m));
        let odd = -(a + m) * (a + b + m) * x / ((a + 2.0 * m) * (a + 2.0 * m + 1.0));
        let mut last = 1.0;
        for part in [even, odd] {
            d = 1.0 / there(1.0 + part * d);
            c = there(1.0 + part / c);
            last = c * d;
            sum *= last;
        }
        if (last - 1.0).abs() < 1e-15 {
            break;
        }
    }
    sum
}

/// The logarithm of the gamma function above 0, by the series of Stirling.
fn ln_gamma(mut x: f64) -> f64 {
    let mut before = 0.0;
    while x < 15.0 {
        before += x.ln();
        x += 1.0;
    }
    let part = 1.0 / (x * x);
    let series = [
        -691.0 / 360_360.0,
        1.0 / 1188.0,
        -1.0 / 1680.0,
        1.0 / 1260.0,
        -1.0 / 360.0,
        1.0 / 12.0,
    ];
    let half = (2.0 * std::f64::consts::PI).ln() / 2.0;
    (x - 0.5) * x.ln() - x + half + along(&series, part) / x - before
}

/// A polynomial, its highest power first.
fn along(all: &[f64], x: f64) -> f64 {
    all.iter().fold(0.0, |sum, one| sum * x + one)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parts::testing::{expected, numbers};

    #[test]
    fn it_is_the_same_as_in_scipy() {
        let (_, says) = expected("normal");
        let shares = [
            1e-300,
            1e-20,
            1e-9,
            0.001,
            0.02425,
            0.07,
            0.3,
            0.5,
            0.61,
            0.925,
            0.99,
            1.0 - 1e-9,
        ];
        for (share, at) in shares.into_iter().zip(numbers(&says["at"])) {
            let ours = normal(share);
            assert!(
                (ours - at).abs() < 1e-13 * at.abs().max(1.0),
                "{share}: {ours} {at}"
            );
        }
    }

    #[test]
    fn chance_alone_is_the_same_as_in_scipy() {
        let (_, says) = expected("normal");
        let places = says["places"].as_array().expect("places").iter();
        for (place, low) in places.zip(numbers(&says["low"])) {
            let place = numbers(place);
            let (ours, _) = by_chance(place[0] as u64, place[1] as u64);
            assert!((ours - low).abs() < 1e-7, "{place:?}: {ours} {low}");
        }
        let (low, high) = by_chance(1, 1);
        assert!((low + high).abs() < 1e-12);
    }
}
