//! Two numbers of each row against each other.

use super::bar_chart::{NOTHING, series_of};
use super::figure::{
    Answers, Axis, Body, Chart, Colour, Figure, Kind, Line, Mark, Said, Series, Val,
};
use super::reading::{Reading, counted};
use super::rows::{DAY, Parts, Rows, Scale, Wanted, parts};
use super::{FROM, Group, NO_CLASH, Part, Setting, Takes, look};
use crate::approval::visible;
use crate::duck::draw::Across;
use crate::duck::table::Column;
use crate::run::Failure;

pub(super) const PART: Part = Part {
    name: "scatter_plot",
    title: "Scatter plot",
    group: Group::Relation,
    about: "One point for each row, by two of its numbers. Take it to see whether one number goes \
            with another, with a straight line through them if you like.",
    settings: &[
        FROM,
        Setting::needed(
            "across",
            Takes::Column,
            "the column that goes from left to right",
        ),
        Setting::needed(
            "of",
            Takes::Numbers,
            "the column with the numbers that go up",
        ),
        Setting::free(
            "by",
            Takes::Column,
            "the column with the groups, one colour each",
        ),
        Setting::free(
            "name",
            Takes::Column,
            "the column that says what each point is",
        ),
        Setting::free(
            "trend",
            Takes::Yes,
            "whether to draw the straight line that fits best (least squares)",
        ),
    ],
    example: r#"show = { part = "scatter_plot", from = "daily", across = "temperature", of = "cups", trend = true }"#,
    looks: &[look::AXES, look::POINTS],
    clash: NO_CLASH,
    count,
};

pub(super) const WANTED: Wanted<'static> = Wanted {
    across: Some("across"),
    of: Some("of"),
    scale: Scale::TimeAndNumbers,
    ..Wanted::NONE
};

/// So many other columns of a row have room in the box beside the pointer.
const MOST_OTHERS: usize = 6;

/// Of more, some are picked, and the card says so.
pub(super) const MOST: u64 = 20_000;

/// A straight line through the points of one group.
struct Trend {
    group: usize,
    slope: f64,
    from: (f64, f64),
    to: (f64, f64),
}

fn count(reading: &Reading<'_>) -> Result<Figure, Failure> {
    let wanted = Wanted {
        by: reading.has("by").then_some("by"),
        ..WANTED
    };
    let mut parts = parts(reading, wanted)?;
    if reading.has("name") {
        parts.name = name_of(reading.column("name")?);
    }
    let rows = Rows::new(reading, parts)?;
    if rows.is_empty() {
        return Ok(Figure::nothing(NOTHING));
    }
    let of = &reading.column("of")?.name;
    let across = &reading.column("across")?.name;
    let names = series_of(&rows, of);
    let mut series = Series::all(&names);
    let mut marks = dots(reading, &rows, names.len())?;
    let mut left_out = rows.left_out();
    left_out.extend(sampled(&rows));
    let all = rows.all - rows.empty;
    let mut now = Vec::new();
    let is_words = matches!(rows.across.kind, Kind::Words { .. });
    if reading.is_on("trend") && is_words {
        left_out.push(format!(
            "no trend, because `{}` has no numbers or dates",
            visible(across)
        ));
    }
    if reading.is_on("trend") && !is_words {
        let (trends, missing) = trends(reading, &rows)?;
        left_out.extend(without_trend(&missing, &rows.groups, !trends.is_empty()));
        let (unit, each) = match rows.across.kind {
            Kind::Time { .. } => (DAY, "each day".to_owned()),
            _ => (1.0, format!("each 1 more {across}")),
        };
        for trend in &trends {
            // The only one has a colour of its own, and each of several that of its points.
            let own = match rows.groups.is_empty() {
                true => {
                    series.push(Series::new("Trend", Colour::Orange));
                    series.len() - 1
                }
                false => trend.group,
            };
            marks.push(Mark::Line(Line {
                series: own,
                points: vec![
                    (trend.from.0, Some(trend.from.1)),
                    (trend.to.0, Some(trend.to.1)),
                ],
                is_guide: true,
                ..Line::default()
            }));
            let group = rows.groups.get(trend.group);
            let name = match group {
                Some(group) => format!("{group}, {of} for {each}"),
                None => format!("{of} for {each}"),
            };
            now.push(Said {
                name,
                value: Val::Number(trend.slope * unit),
            });
        }
    }
    Ok(Figure {
        about: format!("{of} by {across}, {}", counted(all, "point", "points")),
        left_out,
        body: Body::Chart(Chart {
            answers: Answers::Nearest,
            marks,
            ..Chart::new(
                Axis {
                    name: Some(across.clone()),
                    ..rows.across
                },
                Axis::number(None, None),
                series,
            )
        }),
        now,
    })
}

/// What a point is called.
pub(super) fn name_of(column: &Column) -> String {
    match column.across() {
        Across::Day => format!("strftime({}, '%-d %B %Y')", column.sql()),
        _ => format!("left({}, 100)", column.words()),
    }
}

/// What to say if there are more points than are drawn.
pub(super) fn sampled(rows: &Rows) -> Option<String> {
    let all = rows.all - rows.empty;
    let shown = counted(MOST, "", "");
    let all = (all > MOST).then(|| counted(all, "point", "points"))?;
    Some(format!("{} of {all} shown", shown.trim_end()))
}

/// The points of each group.
pub(super) fn dots(
    reading: &Reading<'_>,
    rows: &Rows,
    groups: usize,
) -> Result<Vec<Mark>, Failure> {
    let has_names = reading.has("name");
    let sql = format!("SELECT * FROM ({}) WHERE n IS NOT NULL", rows.placed());
    let sql = match rows.all - rows.empty > MOST {
        true => format!("FROM ({sql}) USING SAMPLE reservoir({MOST} ROWS) REPEATABLE (1)"),
        false => sql,
    };
    let all = reading.all(
        &format!("SELECT s, p, n, coalesce(w, '') FROM ({sql}) ORDER BY p, n"),
        |row| {
            Ok((
                row.get::<_, usize>(0)?,
                (row.get::<_, f64>(1)?, row.get::<_, f64>(2)?),
                row.get::<_, String>(3)?,
            ))
        },
    )?;
    let mut each = vec![(Vec::new(), Vec::new()); groups];
    for (group, point, name) in all {
        each[group].0.push(point);
        if has_names {
            each[group].1.push(name);
        }
    }
    let marks = each.into_iter().enumerate();
    Ok(marks
        .map(|(series, (points, names))| Mark::Dots {
            series,
            points,
            names,
            said: Vec::new(),
        })
        .collect())
}

/// How to find the row of a point again.
pub(super) struct Place {
    pub from: String,
    /// Expressions of SQL for where it stands from left to right, and how high.
    pub across: String,
    pub number: String,
    /// The settings whose columns the point says itself.
    pub known: &'static [&'static str],
}

/// `wanted` says which columns the two numbers are from.
pub(super) fn place(reading: &Reading<'_>, wanted: Wanted<'_>) -> Result<Place, Failure> {
    let Parts { place, number, .. } = parts(reading, wanted)?;
    Ok(Place {
        from: reading.from().to_owned(),
        across: place.0,
        number,
        known: &["across", "of", "size", "by", "name"],
    })
}

/// What the row of a point has besides what the point itself says.
pub(super) fn row(
    reading: &Reading<'_>,
    place: &Place,
    (at, value): (f64, f64),
) -> Result<Vec<Said>, Failure> {
    // JSON can change the last digit of a number.
    let is_it = |own: &str, number: f64| {
        let near = number.abs() * 1e-14;
        format!("abs(({own}) - {number:?}::DOUBLE) <= {near:?}::DOUBLE")
    };
    let is_it = format!(
        "{} AND {}",
        is_it(&place.across, at),
        is_it(&place.number, value)
    );
    let known = place.known.iter().filter(|setting| reading.has(setting));
    let known = known.map(|setting| Ok(&reading.column(setting)?.name));
    let known = known.collect::<Result<Vec<_>, Failure>>()?;
    let others = reading.table().columns.iter();
    let others: Vec<&Column> = others.filter(|one| !known.contains(&&one.name)).collect();
    let from = &place.from;
    let rows: u64 = reading.one(
        &format!("SELECT count(*) FROM {from} WHERE {is_it}"),
        |row| row.get(0),
    )?;
    match rows {
        0 => return Ok(Vec::new()),
        1 => {}
        // Nobody could know which of them is meant.
        _ => return Ok(vec![Said::rows("Rows here", rows)]),
    }
    let shown = &others[..others.len().min(MOST_OTHERS)];
    if shown.is_empty() {
        return Ok(Vec::new());
    }
    let values = shown.iter().map(|column| {
        // One of the two is empty: a number or a time, or else words.
        let (place, is_there) = column.place();
        match is_amount(column) {
            true => format!("CASE WHEN {is_there} THEN {place} END, {}", column.words()),
            false => format!("NULL::DOUBLE, {}", column.words()),
        }
    });
    let values: Vec<String> = values.collect();
    let sql = format!("SELECT {} FROM {from} WHERE {is_it}", values.join(", "));
    let mut said = reading.one(&sql, |row| {
        let each = shown.iter().enumerate().map(|(i, column)| {
            let number: Option<f64> = row.get(2 * i)?;
            let words: Option<String> = row.get(2 * i + 1)?;
            let is_day = column.across() == Across::Day;
            let value = match (number, words) {
                (Some(time), _) if is_day || column.across() == Across::Time => {
                    Val::When { time, is_day }
                }
                (Some(number), _) => Val::Number(number),
                (None, words) => Val::Words(words.unwrap_or_else(|| "empty".to_owned())),
            };
            Ok(Said {
                name: column.name.clone(),
                value,
            })
        });
        each.collect::<duckdb::Result<Vec<_>>>()
    })?;
    if others.len() > shown.len() {
        let more = counted(
            (others.len() - shown.len()) as u64,
            "more column",
            "more columns",
        );
        said.push(Said::words(&more, ""));
    }
    Ok(said)
}

/// Whether it is written like a number or a time. A whole number can be the number of a customer
/// or a year, so it stays as it is in the table.
fn is_amount(column: &Column) -> bool {
    match column.across() {
        Across::Day | Across::Time => true,
        Across::Number => {
            matches!(&column.kind[..], "FLOAT" | "DOUBLE") || column.kind.starts_with("DECIMAL(")
        }
        Across::Word => false,
    }
}

/// What to say about the groups whose points have no line through them.
fn without_trend(missing: &[usize], groups: &[String], has_any: bool) -> Option<String> {
    match missing {
        [] => None,
        _ if !has_any => Some("no trend, because all points are at one place".to_owned()),
        [one] => {
            let name = visible(groups.get(*one)?);
            Some(format!(
                "no trend for {name}, because its points are at one place"
            ))
        }
        several => Some(format!(
            "no trend for {} groups, because the points of each are at one place",
            several.len()
        )),
    }
}

/// Of all rows, also of those that are not drawn. The second list has the groups without one.
fn trends(reading: &Reading<'_>, rows: &Rows) -> Result<(Vec<Trend>, Vec<usize>), Failure> {
    let sql = format!(
        "SELECT s, regr_slope(n, p), avg(p), avg(n), min(p), max(p)
         FROM ({}) WHERE n IS NOT NULL GROUP BY s ORDER BY s",
        rows.placed()
    );
    let all = reading.all(&sql, |row| {
        let number = |i| row.get::<_, Option<f64>>(i);
        Ok((
            row.get(0)?,
            number(1)?,
            number(2)?,
            number(3)?,
            number(4)?,
            number(5)?,
        ))
    })?;
    let groups: Vec<usize> = all.iter().map(|one| one.0).collect();
    let trends = all
        .into_iter()
        .filter_map(|(group, slope, x, y, low, high)| {
            let (slope, x, y, low, high) = (slope?, x?, y?, low?, high?);
            // From the middle, because a day is far from 1970.
            let at = |place: f64| (place, y + slope * (place - x));
            let (from, to) = (at(low), at(high));
            let is_there =
                slope.is_finite() && from.1.is_finite() && to.1.is_finite() && low < high;
            is_there.then_some(Trend {
                group,
                slope,
                from,
                to,
            })
        });
    let trends: Vec<Trend> = trends.collect();
    let has_none = |group: &usize| trends.iter().all(|trend| trend.group != *group);
    let missing = groups.into_iter().filter(has_none).collect();
    Ok((trends, missing))
}

#[cfg(test)]
mod tests {
    use crate::parts::testing::{chart, close, dots, expected, figure, row, why_nothing};
    use crate::parts::{Figure, Line, Mark, Said, Val};

    fn trend(figure: &Figure) -> &Line {
        match chart(figure).marks.last() {
            Some(Mark::Line(line)) => line,
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn the_trend_is_the_same_as_in_scipy() {
        let (sql, says) = expected("trend");
        let got = figure(
            &sql,
            "scatter_plot, across = \"x\", of = \"y\", trend = true",
        )
        .expect("points");
        let says = |name: &str| says[name].as_f64().expect(name);
        assert_eq!(got.now[0].name, "y for each 1 more x");
        let Val::Number(slope) = got.now[0].value else {
            panic!("no number")
        };
        assert!(close(slope, says("slope")));
        for (x, y) in &trend(&got).points {
            assert!(close(
                y.expect("a number"),
                says("intercept") + says("slope") * x
            ));
        }
        assert!(trend(&got).is_guide);
    }

    #[test]
    fn each_point_has_its_name_and_its_group() {
        let sql = "FROM (VALUES (1, 2, 'a', 'Mon'), (2, 3, 'b', 'Tue'), (3, NULL, 'a', 'Wed'),
                   (4, 5, 'a', NULL)) AS t(x, y, g, d)";
        let show = "scatter_plot, across = \"x\", of = \"y\", by = \"g\", name = \"d\"";
        let got = figure(sql, show).expect("points");
        assert_eq!(
            dots(&got, 0),
            (
                &[(1.0, 2.0), (4.0, 5.0)][..],
                &["Mon".to_owned(), String::new()][..]
            )
        );
        assert_eq!(dots(&got, 1).0, [(2.0, 3.0)]);
        let days = "SELECT 1 AS x, 2 AS y, DATE '2026-01-05' AS d";
        let got = figure(
            days,
            "scatter_plot, across = \"x\", of = \"y\", name = \"d\"",
        )
        .expect("points");
        assert_eq!(dots(&got, 0).1, ["5 January 2026"]);
        let got = figure(sql, show).expect("points");
        assert_eq!(got.about, "y by x, 3 points");
        assert_eq!(got.left_out, ["1 row without a value left out"]);
    }

    #[test]
    fn of_very_many_the_same_ones_come_each_time() {
        let sql = "SELECT i AS x, i * 2 AS y FROM range(25000) AS r(i)";
        let show = "scatter_plot, across = \"x\", of = \"y\", trend = true";
        let got = figure(sql, show).expect("points");
        assert_eq!(dots(&got, 0).0.len(), 20_000);
        assert_eq!(got.left_out, ["20,000 of 25,000 points shown"]);
        assert_eq!(got.now[0].value, Val::Number(2.0));
        assert_eq!(figure(sql, show).expect("again"), got);
    }

    #[test]
    fn a_trend_over_days_is_for_each_day() {
        let sql = "SELECT DATE '2026-01-01' + i::INTEGER AS d, i * 3 AS y FROM range(9) AS r(i)";
        let got = figure(
            sql,
            "scatter_plot, across = \"d\", of = \"y\", trend = true",
        )
        .expect("points");
        assert_eq!(got.now[0].name, "y for each day");
        let Val::Number(slope) = got.now[0].value else {
            panic!("no number")
        };
        assert!(close(slope, 3.0), "{slope}");
    }

    #[test]
    fn a_trend_needs_two_places() {
        let show = "scatter_plot, across = \"x\", of = \"y\", trend = true";
        for one in [
            "SELECT 1 AS x, 2 AS y",
            "SELECT 1 AS x, i AS y FROM range(3) AS r(i)",
        ] {
            let got = figure(one, show).expect("points");
            assert_eq!(
                got.left_out,
                ["no trend, because all points are at one place"]
            );
        }
        let none = figure("SELECT 1 AS x, 2 AS y WHERE false", show).expect("nothing");
        assert!(why_nothing(&none).starts_with("There is nothing"));
    }

    #[test]
    fn a_trend_over_words_is_said_to_be_missing() {
        let sql = "FROM (VALUES ('a', 2), ('b', 3)) AS t(x, y)";
        let got = figure(
            sql,
            "scatter_plot, across = \"x\", of = \"y\", trend = true",
        )
        .expect("points");
        assert_eq!(
            got.left_out,
            ["no trend, because `x` has no numbers or dates"]
        );
        assert!(got.now.is_empty());
    }

    /// The page needs them in this order, and takes longer to make it.
    #[test]
    fn points_come_from_left_to_right() {
        let sql = "SELECT (i * 7919) % 101 AS x, i AS y FROM range(100) AS r(i)";
        let got = figure(sql, "scatter_plot, across = \"x\", of = \"y\"").expect("points");
        assert!(dots(&got, 0).0.is_sorted());
    }

    #[test]
    fn a_point_says_what_else_its_row_has() {
        let sql = "FROM (VALUES
            (DATE '2026-01-05', 0.1 + 0.2, 'Ana', 10234, 2.5, NULL, TIMESTAMP '2026-01-05 10:30:00'),
            (DATE '2026-01-06', 7, 'Ben', 9, 1, 'late', NULL)) AS t(day, y, who, id, price, note, sold)";
        let show = "scatter_plot, across = \"day\", of = \"y\", name = \"who\"";
        // JSON can lose the last digit on the way.
        let got = row(sql, show, (1_767_571_200_000.0, 0.3)).expect("a row");
        let time = Val::When {
            time: 1_767_609_000_000.0,
            is_day: false,
        };
        assert_eq!(
            got,
            [
                // No `10,234`, which it would be as an amount.
                Said::words("id", "10234"),
                Said::number("price", 2.5),
                Said::words("note", "empty"),
                Said {
                    name: "sold".to_owned(),
                    value: time
                },
            ]
        );
        assert_eq!(row(sql, show, (1.0, 2.0)).expect("nothing"), []);
    }

    #[test]
    fn several_rows_at_one_point_are_counted_and_many_columns_are_cut() {
        let sql = "SELECT 1 AS x, 2 AS y, i AS id FROM range(3) AS r(i)";
        let show = "scatter_plot, across = \"x\", of = \"y\"";
        let got = row(sql, show, (1.0, 2.0)).expect("rows");
        assert_eq!(got, [Said::rows("Rows here", 3)]);
        let wide = "SELECT 1 AS x, 2 AS y, 3 AS a, 4 AS b, 5 AS c, 6 AS d, 7 AS e, 8 AS f, 9 AS g, 10 AS h";
        let got = row(wide, show, (1.0, 2.0)).expect("a row");
        assert_eq!(got.len(), 7);
        assert_eq!(got[6], Said::words("2 more columns", ""));
        // Words from left to right have places too.
        let words = "FROM (VALUES ('a', 1, 'x'), ('b', 1, 'y')) AS t(x, y, z)";
        let got = row(words, show, (1.0, 1.0)).expect("a row");
        assert_eq!(got, [Said::words("z", "y")]);
        // The group is the name of the point already.
        let grouped = "scatter_plot, across = \"x\", of = \"y\", by = \"z\"";
        assert_eq!(row(words, grouped, (1.0, 1.0)).expect("a row"), []);
        let bars = row(sql, "histogram, of = \"y\"", (1.0, 2.0)).expect("nothing");
        assert_eq!(bars, []);
    }

    #[test]
    fn a_group_without_a_trend_is_said() {
        let show = "scatter_plot, across = \"x\", of = \"y\", by = \"g\", trend = true";
        let sql = "FROM (VALUES (1, 1, 'a'), (2, 3, 'a'), (5, 1, 'b'), (5, 2, 'b')) AS t(x, y, g)";
        let got = figure(sql, show).expect("points");
        assert_eq!(
            got.left_out,
            ["no trend for b, because its points are at one place"]
        );
        let sql = format!("{sql} UNION ALL SELECT 1, 1, 'c'");
        let got = figure(&sql, show).expect("points");
        assert_eq!(
            got.left_out,
            ["no trend for 2 groups, because the points of each are at one place"]
        );
    }
}
