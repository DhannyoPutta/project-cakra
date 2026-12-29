//! How one number depends on two others, as on a map of hills.

use super::bar_chart::NOTHING;
use super::figure::{Axis, Body, Chart, Figure, Kind, Mark, Ramp, Said};
use super::finding::Hill;
use super::heights::Grid;
use super::histogram::round_up;
use super::reading::{Reading, counted};
use super::rows::{Parts, Rows, Scale, TAKE_IF_MANY, Wanted, described, number_of, parts};
use super::{FROM, Group, NO_CLASH, Part, Setting, Takes};
use crate::approval::visible;
use crate::run::Failure;

pub(super) const PART: Part = Part {
    name: "contour_plot",
    title: "Contour plot",
    group: Group::Relation,
    about: "How one number depends on two others, as on a map of hills: each line goes through all \
            places with the same number, and a stronger colour is more. Take it if both others \
            were tried in steps, such as heat and time, with one row for each pair. For groups \
            instead of numbers there is `heatmap`.",
    settings: &[
        FROM,
        Setting::needed(
            "across",
            Takes::Column,
            "the column with numbers or days that goes from left to right",
        ),
        Setting::needed(
            "by",
            Takes::Numbers,
            "the column with the numbers that go up",
        ),
        Setting::needed(
            "of",
            Takes::Numbers,
            "the column with the number that makes the hills",
        ),
        TAKE_IF_MANY,
    ],
    example: r#"show = { part = "contour_plot", from = "tastings", across = "heat", by = "seconds", of = "points" }"#,
    looks: &[&[
        "names", "up", "across", "amounts", "format", "legend", "height", "opacity",
    ]],
    clash: NO_CLASH,
    count,
};

/// So many places to each side.
const MOST_PLACES: usize = 100;
/// More lines are too close to each other.
const MOST_LINES: f64 = 10.0;
/// Of all lines and edges together. A calm map of 100 by 100 places has about 10,000, and one
/// as uneven as this shows nothing but noise.
const MOST_CORNERS: usize = 50_000;

fn count(reading: &Reading<'_>) -> Result<Figure, Failure> {
    let wanted = Wanted {
        across: Some("across"),
        of: Some("of"),
        scale: Scale::TimeAndNumbers,
        ..Wanted::NONE
    };
    let rows = Rows::new(
        reading,
        Parts {
            group: (reading.numbers("by")?, Vec::new()),
            ..parts(reading, wanted)?
        },
    )?;
    let across = &reading.column("across")?.name;
    let by = &reading.column("by")?.name;
    let table = visible(&reading.table().called);
    if matches!(rows.across.kind, Kind::Words { .. }) {
        return Err(Failure::new(format!(
            "`{}` in `{table}` has no numbers or dates. `heatmap` can show groups",
            visible(across)
        )));
    }
    if rows.is_empty() {
        return Ok(Figure::nothing(NOTHING));
    }
    let take = reading.show.text("take");
    let grid = grid(reading, &rows, take)?;
    let there = grid.values.iter().enumerate();
    let there = there.filter_map(|(i, value)| Some((i, (*value)?)));
    let Some((top, most)) = there.clone().max_by(|one, other| one.1.total_cmp(&other.1)) else {
        return Ok(Figure::nothing(NOTHING));
    };
    let least = there.fold(most, |least, (_, value)| least.min(value));
    let what = described(Some(&reading.column("of")?.name), take);
    if least == most {
        return Ok(Figure::nothing(format!(
            "`{}` is the same everywhere, so there are no hills.",
            visible(&what)
        )));
    }
    let ends = (
        grid.across[0],
        grid.across[grid.across.len() - 1],
        grid.up[0],
        grid.up[grid.up.len() - 1],
    );
    // The page needs no more digits than a screen can show.
    let short = |all: Vec<Vec<(f64, f64)>>| {
        let each = all.into_iter().map(|points| {
            let points = points.into_iter();
            let points =
                points.map(|(x, y)| (shorter(x, ends.1 - ends.0), shorter(y, ends.3 - ends.2)));
            points.collect()
        });
        each.collect::<Vec<Vec<(f64, f64)>>>()
    };
    let levels = levels(least, most);
    let mut hills = Vec::new();
    let mut corners = 0;
    for &level in &levels {
        let ground = grid.higher(level);
        corners += ground.corners();
        if corners > MOST_CORNERS {
            return Err(Failure::new(format!(
                "`{}` in `{table}` goes up and down too often for lines of the same height. Add a \
                 step that rounds `{}` and `{}` more, and takes the average of each pair",
                visible(&reading.column("of")?.name),
                visible(across),
                visible(by)
            )));
        }
        hills.push(Hill {
            level,
            edges: short(ground.edges),
            lines: short(ground.lines),
        });
    }
    let mut left_out = rows.left_out();
    let empty = grid.values.iter().filter(|one| one.is_none()).count();
    if empty > 0 {
        left_out.push(format!(
            "{empty} of {} {} no number and {} empty",
            counted(grid.values.len() as u64, "pair", "pairs"),
            if empty == 1 { "has" } else { "have" },
            if empty == 1 { "stays" } else { "stay" },
        ));
    }
    let up = Axis::number(None, None).named(by);
    let wide = grid.across.len();
    Ok(Figure {
        about: format!("{what} by {across} and {by}"),
        left_out,
        now: vec![
            Said::number(&format!("Highest {what}"), most),
            Said {
                name: across.clone(),
                value: rows.across.at(grid.across[top % wide]),
            },
            Said {
                name: by.clone(),
                value: up.at(grid.up[top / wide]),
            },
        ],
        body: Body::Chart(Chart {
            marks: vec![Mark::Hills {
                hills,
                ground: short(grid.whole()),
                across: grid.across,
                up: grid.up,
                values: grid.values,
                top,
                ramp: Ramp {
                    from: levels[0],
                    to: levels[levels.len() - 1],
                    middle: None,
                    name: what,
                },
            }],
            ..Chart::new(rows.across.named(across), up, Vec::new())
        }),
    })
}

/// The number of each pair. Those without one stay empty.
fn grid(reading: &Reading<'_>, rows: &Rows, take: Option<&str>) -> Result<Grid, Failure> {
    let table = visible(&reading.table().called);
    let across = visible(&reading.column("across")?.name);
    let by = visible(&reading.column("by")?.name);
    let there = format!(
        "SELECT p, s, n FROM ({}) WHERE n IS NOT NULL",
        rows.placed()
    );
    let (wide, high, pairs, all): (usize, usize, u64, u64) = reading.one(
        &format!(
            "SELECT count(DISTINCT p), count(DISTINCT s), count(DISTINCT (p, s)), count(*)
             FROM ({there})"
        ),
        |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
    )?;
    for (name, places) in [(&across, wide), (&by, high)] {
        if places > MOST_PLACES {
            return Err(Failure::new(format!(
                "`{name}` in `{table}` has {} different values, and there is room for \
                 {MOST_PLACES}. Add a step that rounds it",
                counted(places as u64, "", "").trim_end()
            )));
        }
        if places < 2 {
            return Err(Failure::new(format!(
                "`{name}` in `{table}` has only one value, and a map needs at least two"
            )));
        }
    }
    if take.is_none() && all > pairs {
        return Err(Failure::new(format!(
            "`{table}` has several rows with the same `{across}` and `{by}`. Say with `take` what \
             to show of them, such as `take = \"average\"`"
        )));
    }
    let sql = format!(
        "SELECT p, s, {} FROM ({there}) GROUP BY p, s ORDER BY s, p",
        number_of(take.unwrap_or("sum"))
    );
    let all: Vec<(f64, f64, Option<f64>)> =
        reading.all(&sql, |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)))?;
    let sorted = |mut places: Vec<f64>| {
        places.sort_by(f64::total_cmp);
        places.dedup();
        places
    };
    let mut grid = Grid {
        across: sorted(all.iter().map(|one| one.0).collect()),
        up: sorted(all.iter().map(|one| one.1).collect()),
        values: vec![None; wide * high],
    };
    let place = |all: &[f64], one: f64| all.partition_point(|other| *other < one);
    for (x, y, value) in all {
        let (column, row) = (place(&grid.across, x), place(&grid.up, y));
        grid.values[row * wide + column] = value;
    }
    // Between single points, nobody could know how high it is.
    if pairs * 2 < (wide * high) as u64 || grid.whole().is_empty() {
        return Err(Failure::new(format!(
            "`{table}` has a number for only {pairs} of {} of `{across}` and `{by}`. Add a step \
             that rounds both, so that most pairs have one",
            counted((wide * high) as u64, "pair", "pairs")
        )));
    }
    Ok(grid)
}

/// Round numbers between these two.
fn levels(least: f64, most: f64) -> Vec<f64> {
    let step = round_up(most / MOST_LINES - least / MOST_LINES);
    let (from, to) = ((least / step).floor(), (most / step).ceil());
    let levels = (0..=(to - from) as u32).map(|i| shorter((from + f64::from(i)) * step, step));
    // A line nearly at the top would only be a small ring around it.
    let edge = step / 10.0;
    let levels = levels.filter(|level| *level - least > edge && most - *level > edge);
    let mut levels: Vec<f64> = levels.collect();
    levels.dedup();
    match levels.is_empty() {
        // So near to each other that no round number is between them.
        true => vec![least / 2.0 + most / 2.0],
        false => levels,
    }
}

/// Without digits that say nothing on a way as long as this.
fn shorter(value: f64, way: f64) -> f64 {
    let unit = 10_f64.powf(way.abs().log10().floor() - 6.0);
    let rounded = (value / unit).round();
    // Dividing by a whole number has no last digits that are wrong.
    let shorter = match unit < 1.0 {
        true => rounded / (1.0 / unit).round(),
        false => rounded * unit,
    };
    if shorter.is_finite() && unit > 1e-300 {
        shorter
    } else {
        value
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parts::figure::Val;
    use crate::parts::testing::{chart, expected, figure, numbers, why_nothing};

    const SHOW: &str = "contour_plot, across = \"x\", by = \"y\", of = \"n\"";

    fn hills(figure: &Figure) -> &[Hill] {
        match &chart(figure).marks[0] {
            Mark::Hills { hills, .. } => hills,
            other => panic!("{other:?}"),
        }
    }

    /// Close enough for a picture.
    fn near(one: f64, other: f64) -> bool {
        (one - other).abs() <= 1e-3 * other.abs().max(1.0)
    }

    #[test]
    fn the_lines_are_those_of_contourpy() {
        let (sql, says) = expected("contour_plot");
        let show = "contour_plot, across = \"east\", by = \"north\", of = \"height\"";
        let got = figure(&sql, show).expect("hills");
        let levels: Vec<f64> = hills(&got).iter().map(|one| one.level).collect();
        assert_eq!(levels, numbers(&says["levels"]));
        let both = numbers(&says["long"])
            .into_iter()
            .zip(numbers(&says["ground"]));
        for (hill, (long, ground)) in hills(&got).iter().zip(both) {
            let steps = hill.lines.iter().flat_map(|line| line.windows(2));
            let ours: f64 = steps
                .map(|to| (to[1].0 - to[0].0).hypot(to[1].1 - to[0].1))
                .sum();
            assert!(near(ours, long), "{}: {ours} {long}", hill.level);
            // Holes go the other way around, so they take away.
            let around = |ring: &Vec<(f64, f64)>| {
                let next = ring.iter().cycle().skip(1);
                ring.iter()
                    .zip(next)
                    .map(|(a, b)| a.0 * b.1 - b.0 * a.1)
                    .sum::<f64>()
                    / 2.0
            };
            let ours: f64 = hill.edges.iter().map(around).sum();
            assert!(near(ours, ground), "{}: {ours} {ground}", hill.level);
        }
        assert_eq!(got.about, "height by east and north");
    }

    #[test]
    fn the_highest_place_is_said() {
        let sql = "SELECT x, y, 9 - abs(x - 2) - abs(y - 30) / 10 AS n
                   FROM range(5) AS a(x), (SELECT unnest([10, 20, 30, 40]) AS y)";
        let got = figure(sql, SHOW).expect("hills");
        assert_eq!(
            got.now,
            [
                Said::number("Highest n", 9.0),
                Said {
                    name: "x".to_owned(),
                    value: Val::Words("2".to_owned())
                },
                Said {
                    name: "y".to_owned(),
                    value: Val::Words("30".to_owned())
                },
            ]
        );
        let Mark::Hills {
            across,
            up,
            values,
            top,
            ramp,
            ..
        } = &chart(&got).marks[0]
        else {
            panic!("no hills")
        };
        assert_eq!((across.len(), up.len(), values.len()), (5, 4, 20));
        assert_eq!((*top, values[*top]), (12, Some(9.0)));
        // Below the lowest line, and above the highest one.
        assert_eq!((ramp.from, ramp.to), (5.5, 8.5));
    }

    #[test]
    fn a_line_nearly_at_the_top_is_left_out() {
        assert_eq!(levels(0.0, 9.03), (1..9).map(f64::from).collect::<Vec<_>>());
        assert_eq!(levels(-0.3, 0.3), [-0.2, -0.1, 0.0, 0.1, 0.2]);
        let near = levels(1.0, 1.0 + 1e-15);
        assert!(!near.is_empty() && near.windows(2).all(|both| both[0] < both[1]));
    }

    #[test]
    fn a_pair_without_a_number_stays_empty() {
        let all = "SELECT x, y, x * y AS n FROM range(6) AS a(x), range(6) AS b(y)";
        let some = figure(&format!("{all} WHERE x + y > 0"), SHOW).expect("hills");
        assert_eq!(
            some.left_out,
            ["1 of 36 pairs has no number and stays empty"]
        );
        let few = figure(
            "SELECT i AS x, i * i AS y, i AS n FROM range(30) AS r(i)",
            SHOW,
        );
        assert_eq!(
            few.expect_err("a line"),
            "`t` has a number for only 30 of 900 pairs of `x` and `y`. Add a step that rounds both, \
             so that most pairs have one"
        );
        let many = figure(
            "SELECT i AS x, i % 4 AS y, i AS n FROM range(400) AS r(i)",
            SHOW,
        );
        assert_eq!(
            many.expect_err("many"),
            "`x` in `t` has 400 different values, and there is room for 100. Add a step that rounds \
             it"
        );
    }

    #[test]
    fn what_cannot_be_a_map_says_why() {
        let twice = "SELECT x % 3 AS x, y, x AS n FROM range(6) AS a(x), range(3) AS b(y)";
        assert_eq!(
            figure(twice, SHOW).expect_err("twice"),
            "`t` has several rows with the same `x` and `y`. Say with `take` what to show of them, \
             such as `take = \"average\"`"
        );
        assert!(figure(twice, &format!("{SHOW}, take = \"average\"")).is_ok());
        let words = figure("SELECT 'a' AS x, 1 AS y, 1 AS n", SHOW);
        assert_eq!(
            words.expect_err("words"),
            "`x` in `t` has no numbers or dates. `heatmap` can show groups"
        );
        let flat = "SELECT x, y, 3 AS n FROM range(3) AS a(x), range(3) AS b(y)";
        let flat = figure(flat, SHOW).expect("nothing");
        assert_eq!(
            why_nothing(&flat),
            "`n` is the same everywhere, so there are no hills."
        );
        let line = figure("SELECT i AS x, 1 AS y, i AS n FROM range(5) AS r(i)", SHOW);
        assert_eq!(
            line.expect_err("one row"),
            "`y` in `t` has only one value, and a map needs at least two"
        );
        let none = figure("SELECT 1 AS x, 1 AS y, NULL::INTEGER AS n", SHOW).expect("nothing");
        assert_eq!(why_nothing(&none), NOTHING);
        let large = "SELECT x, y, (x - 1) * 1e308 AS n FROM range(3) AS a(x), range(3) AS b(y)";
        assert!(figure(large, SHOW).is_ok());
        let small = "SELECT x, y, x * 1e-300 AS n FROM range(3) AS a(x), range(3) AS b(y)";
        assert!(!hills(&figure(small, SHOW).expect("small")).is_empty());
    }

    #[test]
    fn a_map_that_goes_up_and_down_everywhere_is_refused() {
        let rough = "SELECT x, y, hash(x * 1000 + y) % 1000 AS n FROM range(100) AS a(x), range(100) AS b(y)";
        assert_eq!(
            figure(rough, SHOW).expect_err("rough"),
            "`n` in `t` goes up and down too often for lines of the same height. Add a step that \
             rounds `x` and `y` more, and takes the average of each pair"
        );
        // A calm map as large as this has room, also with several hills.
        let calm =
            "SELECT x, y, sin(x / 8) * cos(y / 8) AS n FROM range(100) AS a(x), range(100) AS b(y)";
        assert!(!hills(&figure(calm, SHOW).expect("calm")).is_empty());
    }
}
