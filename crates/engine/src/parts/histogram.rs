//! How often which numbers come.

use super::figure::{Axis, Bin, Body, Chart, Figure, Kind, Mark, Rule, Said, Series};
use super::ranking::without_value;
use super::reading::{Reading, counted, plain};
use super::{Group, NO_CLASH, Part, Setting, Takes, look};
use crate::run::Failure;

pub(super) const PART: Part = Part {
    name: "histogram",
    title: "Histogram",
    group: Group::Spread,
    about: "How often which numbers come in one column, with one bar for each range. Take it to \
            see where most values are, and whether there are two peaks or a long tail.",
    settings: &[
        Setting {
            name: "from",
            about: "the result with the rows",
            takes: Takes::Table,
            is_needed: true,
        },
        Setting {
            name: "of",
            about: "the column with the numbers",
            takes: Takes::Numbers,
            is_needed: true,
        },
        Setting {
            name: "bins",
            about: "how many bars. They are equally wide and go from the smallest number to the \
                    largest. Without it, the bars have round ends, and a long tail is only counted",
            takes: Takes::Whole { from: 1, to: 200 },
            is_needed: false,
        },
    ],
    example: r#"show = { part = "histogram", from = "visits", of = "minutes" }"#,
    looks: &[look::AXES, &["values"]],
    clash: NO_CLASH,
    count,
};

/// Fewer bars than this say little, and more are hard to tell apart.
const FEWEST: f64 = 5.0;
const MOST: f64 = 30.0;

/// What the numbers are like, before anything is counted.
struct Ends {
    rows: u64,
    least: f64,
    most: f64,
    median: f64,
    /// From the smallest number of the middle half to its largest.
    middle: f64,
    /// Nearly all are between these two.
    low: f64,
    high: f64,
    is_whole: bool,
}

/// Where the bars begin and end. Always one more than there are bars.
struct Bins {
    edges: Vec<f64>,
    /// Between whole numbers, the last edge belongs to no bar: from 0 to 5 are 0, 1, 2, 3 and 4.
    is_whole: bool,
}

fn count(reading: &Reading<'_>) -> Result<Figure, Failure> {
    let numbers = reading.numbers("of")?;
    let rows = format!("SELECT {numbers} AS n FROM {}", reading.from());
    let (all, empty) = reading.one(
        &format!("SELECT count(*), count(*) FILTER (n IS NULL) FROM ({rows})"),
        |row| Ok((row.get::<_, u64>(0)?, row.get::<_, u64>(1)?)),
    )?;
    if all == empty {
        return Ok(Figure::nothing(
            "There is nothing to draw yet, because no row has a number.",
        ));
    }
    reading.refuse_large(all)?;
    let rows = format!("SELECT n FROM ({rows}) WHERE n IS NOT NULL");
    let ends = reading.one(
        &format!(
            "SELECT count(*), min(n), max(n),
                    quantile_cont(n, [0.005, 0.25, 0.5, 0.75, 0.995])::DOUBLE[5]::VARCHAR,
                    bool_and(n = floor(n))
             FROM ({rows})"
        ),
        |row| {
            let quantiles: String = row.get(3)?;
            let quantiles = quantiles.trim_matches(['[', ']']).split(", ");
            let q: Vec<f64> = quantiles.filter_map(|one| one.parse().ok()).collect();
            let at = |i: usize| q.get(i).copied().unwrap_or_default();
            Ok(Ends {
                rows: row.get(0)?,
                least: row.get(1)?,
                most: row.get(2)?,
                median: at(2),
                middle: at(3) - at(1),
                low: at(0),
                high: at(4),
                is_whole: row.get(4)?,
            })
        },
    )?;
    let bins = match reading.whole("bins") {
        Some(count) => Bins::even((ends.least, ends.most), count),
        None => Bins::round(&ends),
    };
    let counts = bins.count(reading, &rows)?;
    let (first, last) = (bins.edges[0], bins.edges[bins.edges.len() - 1]);
    let (below, above) = reading.one(
        &format!(
            "SELECT count(*) FILTER (n < {first:?}), count(*) FILTER (NOT n {} {last:?}) FROM ({rows})",
            bins.until(),
        ),
        |row| Ok((row.get::<_, u64>(0)?, row.get::<_, u64>(1)?)),
    )?;

    let column = &reading.column("of")?.name;
    let most = if bins.is_whole { last - 1.0 } else { last };
    let sides = [(below, "below", first), (above, "above", most)];
    let sides = sides.into_iter().filter(|(rows, ..)| *rows > 0);
    let sides = sides.map(|(rows, side, end)| {
        format!(
            "{} {side} {} not shown",
            counted(rows, "row", "rows"),
            plain(end)
        )
    });
    let left_out = without_value(empty).into_iter().chain(sides);
    let shown = bins.with(&counts, ends.rows);
    let median = Rule {
        is_upright: true,
        at: ends.median,
        name: "half are at most".to_owned(),
        is_event: false,
    };
    Ok(Figure {
        about: format!("{column}, {}", counted(ends.rows, "row", "rows")),
        left_out: left_out.collect(),
        body: Body::Chart(Chart {
            marks: vec![
                Mark::Bins {
                    series: 0,
                    bins: shown,
                },
                Mark::Rule(median),
            ],
            ..Chart::new(
                Axis {
                    kind: Kind::Number {
                        from: Some(first),
                        to: Some(last),
                        is_whole: bins.is_whole,
                    },
                    name: Some(column.clone()),
                },
                Axis::number(Some(0.0), None),
                Series::all(std::slice::from_ref(column)),
            )
        }),
        now: vec![
            Said::number("Median", ends.median),
            Said::number("Smallest", ends.least),
            Said::number("Largest", ends.most),
        ],
    })
}

/// Bars that are equally wide, from the smallest number to the largest. `rows` has the numbers
/// `n`, and there are `all` of them.
pub(super) fn even_bins(
    reading: &Reading<'_>,
    rows: &str,
    ends: (f64, f64),
    all: u64,
    count: u64,
) -> Result<Vec<Bin>, Failure> {
    let bins = Bins::even(ends, count);
    Ok(bins.with(&bins.count(reading, rows)?, all))
}

/// At most so many bars for a small picture, from the smallest number to the largest. `rows` has
/// the numbers as `n`, and each bar says its share of them.
pub(super) fn few(
    reading: &Reading<'_>,
    rows: &str,
    (least, most): (f64, f64),
    is_whole: bool,
    bars: u64,
) -> Result<Vec<Bin>, Failure> {
    // Above this, a number cannot hold every whole one, and two bars would begin at the same place.
    const EXACT: f64 = 9_007_199_254_740_992.0;
    let is_exact = least.abs().max(most.abs()) < EXACT;
    // A few whole numbers get a bar each, because there is nothing between them.
    let bins = match is_whole && is_exact && most - least < bars as f64 {
        true => Bins {
            edges: (0..=(most - least) as u64 + 1)
                .map(|i| least + i as f64)
                .collect(),
            is_whole,
        },
        false => Bins::even((least, most), bars),
    };
    let counts = bins.count(reading, rows)?;
    let all = counts.iter().sum();
    Ok(bins.with(&counts, all))
}

impl Bins {
    /// The bars themselves, each with its share of all rows.
    fn with(&self, counts: &[u64], all: u64) -> Vec<Bin> {
        let each = counts.iter().zip(self.edges.windows(2));
        let each = each.map(|(&count, edges)| Bin {
            from: edges[0],
            to: edges[1],
            value: count as f64,
            said: vec![Said::share("Rows", count, all, "all")],
        });
        each.collect()
    }

    /// All equally wide, from the smallest number to the largest, as in NumPy.
    fn even((least, most): (f64, f64), count: u64) -> Self {
        // If all numbers are the same, there still is a bar around them.
        let (from, to) = match least == most {
            true => around(least),
            false => (least, most),
        };
        // Halves, because the whole way can be more than a number can be.
        let step = (to / 2.0 - from / 2.0) / count as f64;
        let edge = |i: u64| match i == count {
            true => to,
            false => (from / 2.0 + step * i as f64) * 2.0,
        };
        let mut edges: Vec<f64> = (0..=count).map(edge).collect();
        // Between numbers that are nearly the same, there is no room for more bars.
        edges.dedup();
        Self {
            edges,
            is_whole: false,
        }
    }

    /// With round ends. A tail of a few rows far away is left out, because it would press all of
    /// the others into one bar.
    fn round(ends: &Ends) -> Self {
        if ends.least == ends.most || !(ends.most - ends.least).is_finite() {
            let bars = if ends.least == ends.most { 1.0 } else { MOST };
            return Self::even((ends.least, ends.most), bars as u64);
        }
        let nearly = ends.high - ends.low;
        let is_far = |end: f64, near: f64| nearly > 0.0 && (end - near).abs() > nearly / 2.0;
        let low = if is_far(ends.least, ends.low) {
            ends.low
        } else {
            ends.least
        };
        let high = if is_far(ends.most, ends.high) {
            ends.high
        } else {
            ends.most
        };
        let span = high - low;
        // The rule of Freedman and Diaconis: narrower for more rows, wider for a wider middle.
        let wanted = match ends.middle > 0.0 {
            true => 2.0 * ends.middle / (ends.rows as f64).cbrt(),
            false => span / FEWEST,
        };
        let wanted = wanted.clamp(span / MOST, span / FEWEST);
        // There is nothing between two whole numbers.
        let step = match ends.is_whole {
            // Few of them get a bar each.
            true if span < MOST => 1.0,
            true => round_up(wanted).max(1.0).ceil(),
            false => round_up(wanted),
        };
        // Large numbers have gaps between them, and round ends would fall together.
        let largest = low.abs().max(high.abs());
        if step < 8.0 * f64::EPSILON * largest {
            return Self::even(
                (ends.least, ends.most),
                (span / step).ceil().clamp(1.0, MOST) as u64,
            );
        }
        // A bar begins at its edge, so the largest number needs one that ends behind it.
        let first = (low / step + 1e-9).floor();
        let last = match ends.is_whole {
            true => (high / step + 1e-9).floor() + 1.0,
            false => (high / step - 1e-9).ceil().max(first + 1.0),
        };
        let count = (last - first) as u64;
        // Not 0.30000000000000004, but as exact as bars that are narrow for such numbers need.
        let digits = ((largest / step).log10().ceil() + 3.0).clamp(13.0, 16.0) as usize;
        let edge = |i: u64| {
            let edge = (first + i as f64) * step;
            format!("{edge:.digits$e}").parse().unwrap_or(edge)
        };
        Self {
            edges: (0..=count).map(edge).collect(),
            is_whole: ends.is_whole,
        }
    }

    /// Whether the last edge is still in the last bar.
    fn until(&self) -> &'static str {
        if self.is_whole { "<" } else { "<=" }
    }

    /// How many rows are in each. An edge belongs to the bar that begins there, and the last one
    /// to the last bar.
    fn count(&self, reading: &Reading<'_>, rows: &str) -> Result<Vec<u64>, Failure> {
        let bins = self.edges.len() - 1;
        let (first, last) = (self.edges[0], self.edges[bins]);
        let edges: Vec<String> = self
            .edges
            .iter()
            .map(|edge| format!("{edge:?}::DOUBLE"))
            .collect();
        let edges = edges.join(", ");
        let until = self.until();
        // Halves, because the whole way can be more than a number can be. Dividing can end just
        // beside an edge, so the edges themselves decide.
        let sql = format!(
            "WITH near AS (
                 SELECT n, least(greatest(CAST(floor(
                     (n / 2 - {first:?}::DOUBLE / 2) / ({last:?}::DOUBLE / 2 - {first:?}::DOUBLE / 2) * {bins}
                 ) AS INTEGER), 0), {bins} - 1) AS i
                 FROM ({rows}) WHERE n >= {first:?}::DOUBLE AND n {until} {last:?}::DOUBLE
             ), edges AS MATERIALIZED (SELECT [{edges}] AS e)
             SELECT CASE WHEN n < e[i + 1] AND i > 0 THEN i - 1
                         WHEN n >= e[i + 2] AND i < {bins} - 1 THEN i + 1
                         ELSE i END AS bin, count(*)
             FROM near, edges GROUP BY bin"
        );
        let mut counts = vec![0; bins];
        for (bin, count) in reading.all(&sql, |row| Ok((row.get::<_, usize>(0)?, row.get(1)?)))? {
            counts[bin] = count;
        }
        Ok(counts)
    }
}

/// The ends of a bar around one number. Half to each side is nothing for a very large one.
fn around(number: f64) -> (f64, f64) {
    let half = (number.abs() * f64::EPSILON).max(0.5);
    let end = |end: f64| end.clamp(f64::MIN, f64::MAX);
    (end(number - half), end(number + half))
}

/// The next of 1, 2, 2.5 and 5, or ten times these.
pub(super) fn round_up(wanted: f64) -> f64 {
    let power = 10_f64.powf(wanted.log10().floor());
    let units = [1.0, 2.0, 2.5, 5.0, 10.0];
    let units = units.map(|unit| unit * power);
    let fits = units
        .into_iter()
        .find(|unit| *unit >= wanted * (1.0 - 1e-9));
    fits.unwrap_or(wanted)
}

#[cfg(test)]
mod tests {
    use crate::parts::testing::{bins, chart, close, expected, figure, numbers, why_nothing};
    use crate::parts::{Figure, Kind, Mark, Val};

    fn counts(figure: &Figure) -> Vec<f64> {
        bins(figure).iter().map(|bar| bar.value).collect()
    }

    fn edges(figure: &Figure) -> Vec<f64> {
        let bars = bins(figure);
        let last = bars.last().map(|bar| bar.to);
        bars.iter().map(|bar| bar.from).chain(last).collect()
    }

    fn median(figure: &Figure) -> f64 {
        match &figure.now[0].value {
            Val::Number(median) => *median,
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn it_counts_like_numpy() {
        for (name, of, bins) in [
            ("histogram", "minutes", 12),
            ("histogram_on_edges", "n", 10),
        ] {
            let (sql, says) = expected(name);
            let got =
                figure(&sql, &format!("histogram, of = \"{of}\", bins = {bins}")).expect(name);
            assert_eq!(counts(&got), numbers(&says["counts"]), "{name}");
            let edges = edges(&got);
            let same = edges
                .iter()
                .zip(numbers(&says["edges"]))
                .all(|(one, other)| close(*one, other));
            assert!(same, "{name}: {edges:?}");
            assert!(
                close(median(&got), says["median"].as_f64().expect("median")),
                "{name}"
            );
        }
    }

    #[test]
    fn it_has_round_ends_and_every_row_in_one_bar() {
        let (sql, _) = expected("histogram");
        let got = figure(&sql, "histogram, of = \"minutes\"").expect("a histogram");
        let edges = edges(&got);
        assert!((6..=31).contains(&edges.len()), "{edges:?}");
        let step = edges[1] - edges[0];
        assert!([0.5, 1.0].iter().any(|one| close(*one, step)), "{edges:?}");
        assert!(counts(&got).iter().sum::<f64>() <= 300.0);
    }

    #[test]
    fn whole_numbers_get_bars_with_whole_ends() {
        let got = figure(
            "SELECT range % 6 AS n FROM range(60)",
            "histogram, of = \"n\"",
        )
        .expect("a histogram");
        assert_eq!(edges(&got), [0.0, 1.0, 2.0, 3.0, 4.0, 5.0, 6.0]);
        assert_eq!(counts(&got), [10.0; 6]);
    }

    /// One wrong number would press all of the others into one bar.
    #[test]
    fn a_far_tail_is_counted_and_not_drawn() {
        let sql = "SELECT CASE WHEN range = 0 THEN 1000000 WHEN range = 1 THEN -500000 ELSE range % 20 END AS n
                   FROM range(2000)";
        let got = figure(sql, "histogram, of = \"n\"").expect("a histogram");
        assert_eq!(counts(&got).iter().sum::<f64>(), 1998.0);
        assert_eq!(got.about, "n, 2,000 rows");
        assert_eq!(
            got.left_out,
            ["1 row below 0 not shown", "1 row above 19 not shown"]
        );
        // Whoever asks for a number of bars gets all of it.
        let all = figure(sql, "histogram, of = \"n\", bins = 4").expect("a histogram");
        assert_eq!(counts(&all).iter().sum::<f64>(), 2000.0);
    }

    #[test]
    fn a_table_with_little_in_it_is_no_mistake() {
        let none = figure("SELECT 1.5 AS n WHERE false", "histogram, of = \"n\"").expect("nothing");
        assert_eq!(
            why_nothing(&none),
            "There is nothing to draw yet, because no row has a number."
        );
        let empty = "SELECT NULL::DOUBLE AS n UNION ALL SELECT 'nan'::DOUBLE UNION ALL SELECT 'inf'::DOUBLE";
        assert!(
            why_nothing(&figure(empty, "histogram, of = \"n\"").expect("nothing"))
                .starts_with("There is")
        );
        for sql in ["SELECT 7 AS n", "SELECT -7.5 AS n FROM range(3)"] {
            let one = figure(sql, "histogram, of = \"n\"").expect(sql);
            assert_eq!(bins(&one).len(), 1, "{sql}");
            assert!(bins(&one)[0].value >= 1.0, "{sql}");
        }
    }

    #[test]
    fn negative_and_very_large_numbers_have_their_place() {
        let got = figure(
            "SELECT (range - 50) / 10 AS n FROM range(101)",
            "histogram, of = \"n\"",
        )
        .expect("some");
        assert_eq!(counts(&got).iter().sum::<f64>(), 101.0);
        let sql = "FROM (VALUES (-1.7e308), (0.0), (1.7e308)) AS t(n)";
        let got = figure(sql, "histogram, of = \"n\"").expect("some");
        assert_eq!(counts(&got).iter().sum::<f64>(), 3.0);
        assert!(edges(&got).is_sorted());
    }

    #[test]
    fn a_line_shows_where_half_of_them_are() {
        let got =
            figure("SELECT range AS n FROM range(101)", "histogram, of = \"n\"").expect("some");
        let rule = chart(&got).marks.iter().find_map(|mark| match mark {
            Mark::Rule(rule) => Some(rule),
            _ => None,
        });
        assert_eq!(
            rule.map(|rule| (rule.at, rule.is_upright)),
            Some((50.0, true))
        );
        assert!(matches!(
            chart(&got).up.kind,
            Kind::Number {
                from: Some(0.0),
                ..
            }
        ));
    }

    #[test]
    fn a_wrong_column_is_said() {
        let why = figure("SELECT 'a' AS word", "histogram, of = \"word\"").expect_err("no numbers");
        assert_eq!(why, "`word` in `t` has no numbers");
        let why =
            figure("SELECT 1 AS minutes", "histogram, of = \"minuts\"").expect_err("no column");
        assert_eq!(why, "`t` has no column `minuts`. Did you mean `minutes`?");
    }

    /// Such as times in nanoseconds, or long numbers of customers.
    #[test]
    fn large_numbers_close_together_have_bars_too() {
        for (sql, rows) in [
            ("SELECT 1e15 + i / 8 AS n FROM range(9) AS r(i)", 9.0),
            (
                "SELECT 1798000000000000000 + i * 1000 AS n FROM range(500) AS r(i)",
                500.0,
            ),
            (
                "SELECT 9007199254740993::BIGINT + i * 2 AS n FROM range(6) AS r(i)",
                6.0,
            ),
            ("SELECT 1e17 AS n FROM range(3)", 3.0),
            ("SELECT -1.7976931348623157e308 AS n", 1.0),
            ("SELECT 5e-324 AS n", 1.0),
        ] {
            for bins in ["", ", bins = 12"] {
                let got = figure(sql, &format!("histogram, of = \"n\"{bins}")).expect(sql);
                assert_eq!(counts(&got).iter().sum::<f64>(), rows, "{sql}{bins}");
                let edges = edges(&got);
                assert!(
                    edges.windows(2).all(|two| two[0] < two[1]),
                    "{sql}{bins}: {edges:?}"
                );
            }
        }
    }

    #[test]
    fn rows_without_a_number_are_said() {
        let got = figure(
            "FROM (VALUES (1), (2), (NULL)) AS t(n)",
            "histogram, of = \"n\"",
        );
        assert_eq!(
            got.expect("bars").left_out,
            ["1 row without a value left out"]
        );
    }
}
