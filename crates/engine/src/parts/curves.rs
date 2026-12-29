//! How the numbers of a group spread, as a smooth curve.
//!
//! It is the same curve as `scipy.stats.gaussian_kde` with Scott's rule: every row is a small hill,
//! and the curve is all of them together. DuckDB puts rows that are close to each other into one
//! hill where their average is. As these are 40 times closer than a hill is wide, nobody can see
//! that, and fifty million rows become a few thousand hills.

use std::f64::consts::PI;

use super::figure::{Said, Val};
use super::histogram::round_up;
use super::reading::{Reading, counted, plain};
use super::{Setting, Show, Takes};
use crate::approval::visible;
use crate::run::Failure;

pub(super) const SMOOTH: Setting = Setting::free(
    "smooth",
    Takes::Number,
    "how smooth the curve is, from 0.1 to 10. 1 is usual, less shows more detail, and more hides it",
);

/// So many of them in the width of one hill.
const FINE: f64 = 40.0;
/// Farther away than so many widths, a hill is flat.
const FAR: f64 = 9.0;
/// About so many points has a curve that goes through a whole chart.
const POINTS: f64 = 250.0;
/// A curve between fewer of them has corners, so it gets some more for itself.
const NARROW: f64 = 40.0;
const CLOSER: u32 = 60;

pub(super) fn clash(show: &Show) -> Option<&'static str> {
    match show.settings.get("smooth") {
        Some(super::Given::Number(smooth)) if !(0.1..=10.0).contains(smooth) => {
            Some("takes a `smooth` from 0.1 to 10")
        }
        _ => None,
    }
}

/// What the numbers of a group are like, or those of all groups together.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Own {
    pub group: usize,
    pub rows: u64,
    pub least: f64,
    pub most: f64,
    /// The middle half, and the middle of all.
    pub from: f64,
    pub median: f64,
    pub to: f64,
    /// Nearly all are between these two.
    low: f64,
    high: f64,
    /// How wide each hill is. Without different numbers, there is no curve.
    pub wide: Option<f64>,
}

/// `numbers` is a query for the columns `k`, a whole number for the group, and `n`.
pub(super) fn groups(
    reading: &Reading<'_>,
    numbers: &str,
    smooth: f64,
) -> Result<(Own, Vec<Own>), Failure> {
    // How far they are apart is worked out between 0 and 1, because the square of a large number
    // can be more than a number can be, and small steps between large numbers would get lost.
    let sql = format!(
        "WITH numbers AS ({numbers}), ends AS (
             SELECT k, count(*) AS c, min(n) AS a, max(n) AS b,
                    quantile_cont(n, [0.005, 0.25, 0.5, 0.75, 0.995])::DOUBLE[5]::VARCHAR AS q
             FROM numbers GROUP BY GROUPING SETS ((k), ())
         ), apart AS (
             SELECT k, stddev_samp((n / 2 - a / 2) / (b / 2 - a / 2)) AS d
             FROM numbers JOIN ends USING (k) WHERE b > a GROUP BY k
         )
         SELECT k, c, a, b, q, d FROM ends LEFT JOIN apart USING (k) ORDER BY k NULLS FIRST"
    );
    let mut all = reading.all(&sql, |row| {
        let quantiles: String = row.get(4)?;
        let quantiles = quantiles.trim_matches(['[', ']']).split(", ");
        let q: Vec<f64> = quantiles.filter_map(|one| one.parse().ok()).collect();
        let at = |i: usize| q.get(i).copied().unwrap_or_default();
        let rows: u64 = row.get(1)?;
        let (least, most): (f64, f64) = (row.get(2)?, row.get(3)?);
        let apart: Option<f64> = row.get(5)?;
        let wide = apart.map(|apart| apart * (most - least) * smooth * (rows as f64).powf(-0.2));
        // Between numbers that are nearly the same, there is no room for a curve.
        let is_there = |wide: &f64| {
            let least_room = 1e3 * f64::EPSILON * least.abs().max(most.abs());
            wide.is_finite() && *wide > least_room.max(1e-290)
        };
        Ok(Own {
            group: row.get::<_, Option<usize>>(0)?.unwrap_or_default(),
            rows,
            least,
            most,
            from: at(1),
            median: at(2),
            to: at(3),
            low: at(0),
            high: at(4),
            wide: wide.filter(is_there),
        })
    })?;
    let whole = all.remove(0);
    Ok((whole, all))
}

/// How high the curve of a group is at each of these places. The area below it is 1.
pub(super) fn curves(
    reading: &Reading<'_>,
    numbers: &str,
    wanted: &[(&Own, Vec<f64>)],
) -> Result<Vec<Vec<f64>>, Failure> {
    let mut heights: Vec<Vec<f64>> = wanted.iter().map(|(_, at)| vec![0.0; at.len()]).collect();
    let hills = wanted.iter().filter_map(|(own, at)| {
        let (wide, first, last) = (own.wide?, at.first()?, at.last()?);
        Some(format!(
            "({}, {first:?}::DOUBLE, {:?}::DOUBLE, {:?}::DOUBLE, {:?}::DOUBLE)",
            own.group,
            wide / FINE,
            first - FAR * wide,
            last + FAR * wide
        ))
    });
    let hills: Vec<String> = hills.collect();
    if hills.is_empty() {
        return Ok(heights);
    }
    let sql = format!(
        "SELECT k, count(*)::DOUBLE, avg(n - first)
         FROM ({numbers}) JOIN (VALUES {}) AS hills(k, first, step, low, high) USING (k)
         WHERE n BETWEEN low AND high GROUP BY k, floor((n - first) / step)",
        hills.join(", ")
    );
    let hills = reading.all(&sql, |row| {
        Ok((
            row.get::<_, usize>(0)?,
            row.get::<_, f64>(1)?,
            row.get::<_, f64>(2)?,
        ))
    })?;
    for (group, rows, middle) in hills {
        let Some(i) = wanted.iter().position(|(own, _)| own.group == group) else {
            continue;
        };
        let (own, at) = &wanted[i];
        let (Some(wide), Some(first)) = (own.wide, at.first()) else {
            continue;
        };
        let from = at.partition_point(|one| (one - first) - middle < -FAR * wide);
        for (one, height) in at.iter().zip(&mut heights[i]).skip(from) {
            let far = ((one - first) - middle) / wide;
            if far > FAR {
                break;
            }
            *height += rows * (-far * far / 2.0).exp();
        }
    }
    for ((own, _), heights) in wanted.iter().zip(&mut heights) {
        let all = own.rows as f64 * own.wide.unwrap_or(1.0) * (2.0 * PI).sqrt();
        heights.iter_mut().for_each(|height| *height /= all);
    }
    Ok(heights)
}

/// From where to where nearly all numbers are. A tail of a few rows far away would press all of
/// the others into one place.
pub(super) fn ends(whole: &Own) -> (f64, f64) {
    let nearly = whole.high - whole.low;
    let is_far = |end: f64, near: f64| nearly > 0.0 && (end - near).abs() > nearly / 2.0;
    let pick = |end, near| if is_far(end, near) { near } else { end };
    (pick(whole.least, whole.low), pick(whole.most, whole.high))
}

/// Round places through a whole chart with curves, a little beyond the last numbers. Where there
/// is nothing below 0, such as with minutes, it begins there.
pub(super) fn places(whole: &Own, all: &[Own]) -> Vec<f64> {
    let widest = all.iter().filter_map(|own| own.wide).fold(0.0, f64::max);
    let (low, high) = ends(whole);
    let (mut from, mut to) = (low - 3.0 * widest, high + 3.0 * widest);
    if whole.least >= 0.0 {
        from = from.max(0.0);
    }
    if whole.most <= 0.0 {
        to = to.min(0.0);
    }
    let step = round_up((to - from) / POINTS);
    // Not 0.30000000000000004.
    let digits = ((from.abs().max(to.abs()) / step).log10().ceil() + 3.0).clamp(13.0, 16.0);
    let digits = digits as usize;
    let (first, last) = ((from / step + 1e-9).floor(), (to / step - 1e-9).ceil());
    let place = |i: u64| {
        let place = (first + i as f64) * step;
        format!("{place:.digits$e}").parse().unwrap_or(place)
    };
    (0..=(last - first) as u64).map(place).collect()
}

/// The same places, and closer ones where a group has all of its numbers between a few of them.
/// Otherwise its curve would be a single corner, or nothing at all.
pub(super) fn closer(places: &[f64], groups: &[&Own]) -> Vec<f64> {
    let (Some(first), Some(last)) = (places.first(), places.last()) else {
        return Vec::new();
    };
    let step = (last - first) / (places.len() - 1) as f64;
    let narrow = groups.iter().filter_map(|own| {
        let wide = own.wide?;
        let (from, to) = (own.low - 5.0 * wide, own.high + 5.0 * wide);
        (to - from < NARROW * step).then_some((from, to))
    });
    let own = narrow.flat_map(|(from, to)| {
        let places =
            (0..=CLOSER).map(move |i| from + (to - from) * f64::from(i) / f64::from(CLOSER));
        places.filter(|at| at > first && at < last)
    });
    let mut all: Vec<f64> = places.iter().copied().chain(own).collect();
    all.sort_by(f64::total_cmp);
    all.dedup();
    all
}

/// Places from the smallest number of a group to its largest.
pub(super) fn between(own: &Own, count: u32) -> Vec<f64> {
    let way = own.most - own.least;
    let place = |i| match i == count {
        true => own.most,
        false => own.least + way * f64::from(i) / f64::from(count),
    };
    (0..=count).map(place).collect()
}

/// How many rows are beyond the ends of a chart. The curve knows of them.
pub(super) fn beyond(
    reading: &Reading<'_>,
    numbers: &str,
    (from, to): (f64, f64),
) -> Result<Vec<String>, Failure> {
    let (below, above) = reading.one(
        &format!(
            "SELECT count(*) FILTER (n < {from:?}::DOUBLE), count(*) FILTER (n > {to:?}::DOUBLE)
             FROM ({numbers})"
        ),
        |row| Ok((row.get::<_, u64>(0)?, row.get::<_, u64>(1)?)),
    )?;
    let all = [(below, "below", from), (above, "above", to)];
    let all = all.into_iter().filter(|(rows, ..)| *rows > 0);
    let all = all.map(|(rows, side, end)| {
        let rows = counted(rows, "row", "rows");
        format!("{rows} {side} {} not shown", plain(end))
    });
    Ok(all.collect())
}

/// What to say about groups without a curve.
pub(super) fn without(all: &[Own], names: &[String]) -> Option<String> {
    let mut without = all.iter().filter(|own| own.wide.is_none());
    let one = without.next()?;
    let more = without.count() as u64;
    if more > 0 {
        let groups = counted(more + 1, "", "groups");
        return Some(format!(
            "no curve for {groups}, because each needs several different numbers"
        ));
    }
    let name: String = names.get(one.group)?.chars().take(40).collect();
    let why = match one.rows {
        1 => "it has only one number",
        _ if one.least == one.most => "all of its numbers are the same",
        _ => "its numbers are too close to each other or too far apart",
    };
    Some(format!("no curve for {}, because {why}", visible(&name)))
}

impl Own {
    pub fn said(&self) -> Vec<Said> {
        vec![
            Said::number("Median", self.median),
            Said {
                name: "Middle half".to_owned(),
                value: Val::Range {
                    from: self.from,
                    to: self.to,
                },
            },
            Said::rows("Rows", self.rows),
        ]
    }
}
