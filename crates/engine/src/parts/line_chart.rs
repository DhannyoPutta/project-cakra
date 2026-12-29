//! How something goes on, with what was expected and what happened meanwhile.

use super::bar_chart::{NOTHING, series_of};
use super::figure::{Axis, Body, Chart, Colour, Figure, Kind, Line, Mark, Rule, Series};
use super::reading::{Reading, counted};
use super::rows::{DAY, Rows, Scale, TAKE_IF_MANY, Wanted, described, number_in, rows};
use super::{FROM, Group, Part, Setting, Show, Takes, look};
use crate::approval::visible;
use crate::duck::draw::{MOST, band, shape};
use crate::run::Failure;

pub(super) const PART: Part = Part {
    name: "line_chart",
    title: "Line chart",
    group: Group::Time,
    about: "A line from left to right, or one for each group, with a range behind it and marks for \
            what happened if you like. Take it for numbers over time.",
    settings: &[
        FROM,
        Setting::needed(
            "across",
            Takes::Column,
            "the column that goes from left to right, mostly days",
        ),
        Setting::needed("of", Takes::Numbers, "the column with the numbers"),
        Setting::free(
            "by",
            Takes::Column,
            "the column with the groups, one line each",
        ),
        TAKE_IF_MANY,
        Setting::free(
            "low",
            Takes::Numbers,
            "the column with the lower edge of a range, such as what was expected",
        ),
        Setting::free("high", Takes::Numbers, "the column with its upper edge"),
        Setting::free(
            "with",
            Takes::Table,
            "a result with events, one in each row",
        ),
        Setting::free(
            "at",
            Takes::Column,
            "the column of `with` that says when. Without it, the one called like `across`",
        ),
        Setting::free(
            "event",
            Takes::Column,
            "the column of `with` with the name of each event",
        ),
    ],
    example: r#"show = { part = "line_chart", from = "daily", across = "day", of = "cups", by = "city" }"#,
    looks: &[look::AXES, look::LINES],
    clash,
    count,
};

/// More events hide the line.
const MOST_EVENTS: usize = 12;

fn clash(show: &Show) -> Option<&'static str> {
    let has = |name: &str| show.settings.contains_key(name);
    if has("low") != has("high") {
        return Some("needs both `low` and `high` for a range");
    }
    if has("low") && has("by") {
        return Some("can have either a range or groups, because several ranges hide each other");
    }
    if !has("with") && (has("at") || has("event")) {
        return Some("has `at` or `event` but no `with`, the result with the events");
    }
    None
}

/// The points of one line, and how many rows each of them is made of.
type Points = (Vec<(f64, Option<f64>)>, Vec<u64>);

fn count(reading: &Reading<'_>) -> Result<Figure, Failure> {
    let rows = rows(
        reading,
        Wanted {
            across: Some("across"),
            by: reading.has("by").then_some("by"),
            of: Some("of"),
            scale: Scale::TimeAndNumbers,
            ..Wanted::NONE
        },
    )?;
    let Some(ends) = ends(reading, &rows)? else {
        return Ok(Figure::nothing(NOTHING));
    };
    let take = reading.show.text("take");
    if take.is_none() {
        rows.refuse_twice(reading, "across")?;
    }
    let of = &reading.column("of")?.name;
    let what = described(Some(of), take);
    let names = series_of(&rows, &what);
    let mut series = Series::all(&names);
    let mut marks = Vec::new();
    if reading.has("low") {
        marks.push(range(reading, series.len(), take, ends)?);
        let [low, high] = [reading.column("low")?, reading.column("high")?];
        let name = format!("{} to {}", low.name, high.name);
        series.push(Series::new(name, Colour::Grey));
    }
    for (index, _) in names.iter().enumerate() {
        let (points, counts) = points(reading, &rows, index, take, ends)?;
        marks.push(Mark::Line(Line {
            series: index,
            points,
            rows: counts,
            ..Line::default()
        }));
    }
    let mut left_out = rows.left_out();
    if reading.has("with") {
        let (events, missed) = events(reading, &rows.across, ends)?;
        marks.extend(events.into_iter().map(Mark::Rule));
        left_out.extend(missed);
    }
    let by = match reading.has("by") {
        true => format!(" by {}", reading.column("by")?.name),
        false => String::new(),
    };
    Ok(Figure {
        about: format!("{what}{by}"),
        left_out,
        body: Body::Chart(Chart {
            marks,
            ..Chart::new(rows.across, Axis::number(None, None), series)
        }),
        now: Vec::new(),
    })
}

/// The first and the last place, if any row has a number.
pub(super) fn ends(reading: &Reading<'_>, rows: &Rows) -> Result<Option<(f64, f64)>, Failure> {
    let sql = format!("SELECT min(p), max(p), count(n) FROM ({})", rows.placed());
    let (low, high, numbers) = reading.one(&sql, |row| {
        Ok((
            row.get::<_, Option<f64>>(0)?,
            row.get::<_, Option<f64>>(1)?,
            row.get::<_, u64>(2)?,
        ))
    })?;
    Ok(low.zip(high).filter(|_| numbers > 0))
}

/// Of a long line only what makes a difference in the picture.
pub(super) fn points(
    reading: &Reading<'_>,
    rows: &Rows,
    group: usize,
    take: Option<&str>,
    ends: (f64, f64),
) -> Result<Points, Failure> {
    let own = format!("SELECT p, n FROM ({}) WHERE s = {group}", rows.placed());
    let own = match take {
        Some(take) => format!(
            "SELECT p AS x, {} AS n0, count(n) AS c FROM ({own}) GROUP BY p",
            super::rows::number_of(take)
        ),
        None => format!("SELECT p AS x, n AS n0, 1 AS c FROM ({own})"),
    };
    let all: u64 = reading.one(&format!("SELECT count(*) FROM ({own})"), |row| row.get(0))?;
    if all > MOST {
        let points = reading.all(&shape(&own, ends), |row| Ok((row.get(0)?, row.get(1)?)))?;
        return Ok((points, Vec::new()));
    }
    let all = reading.all(&format!("FROM ({own}) ORDER BY x"), |row| {
        Ok(((row.get(0)?, row.get(1)?), row.get::<_, u64>(2)?))
    })?;
    let (points, counts): Points = all.into_iter().unzip();
    // Of a sum nobody asks from how many rows it is, but of an average.
    let has_counts = take.is_some_and(|take| take != "sum");
    Ok((points, if has_counts { counts } else { Vec::new() }))
}

fn range(
    reading: &Reading<'_>,
    series: usize,
    take: Option<&str>,
    ends: (f64, f64),
) -> Result<Mark, Failure> {
    let edge = |of| {
        rows(
            reading,
            Wanted {
                across: Some("across"),
                of: Some(of),
                scale: Scale::TimeAndNumbers,
                ..Wanted::NONE
            },
        )
    };
    let (low, high) = (edge("low")?, edge("high")?);
    // Of several rows at one place, each edge takes the same as the line. Without a word for it there
    // is only one row.
    let edge_of = |column| number_in(take.unwrap_or("sum"), column);
    // Both read the same table, so each has the rows of the other one.
    let both = format!(
        "SELECT x, {} AS n0, {} AS n1 FROM (
             SELECT p AS x, n AS low, NULL::DOUBLE AS high FROM ({})
             UNION ALL
             SELECT p AS x, NULL::DOUBLE AS low, n AS high FROM ({})
         ) GROUP BY x",
        edge_of("low"),
        edge_of("high"),
        low.placed(),
        high.placed()
    );
    let all: u64 = reading.one(&format!("SELECT count(*) FROM ({both})"), |row| row.get(0))?;
    let sql = match all > MOST {
        true => band(&both, ends),
        false => format!("FROM ({both}) ORDER BY x"),
    };
    let points = reading.all(&sql, |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)))?;
    Ok(Mark::Area {
        series,
        points,
        is_steps: false,
        is_guide: false,
    })
}

/// What happened between the two ends, and what to say about the others.
fn events(
    reading: &Reading<'_>,
    across: &Axis,
    (first, last): (f64, f64),
) -> Result<(Vec<Rule>, Vec<String>), Failure> {
    let table = reading.other();
    let wanted = match reading.show.text("at") {
        Some(at) => at,
        None => &reading.column("across")?.name,
    };
    let at = table.column(wanted)?;
    let place = match &across.kind {
        Kind::Words { words } => super::rows::position(at, words),
        _ if at.across() == reading.column("across")?.across() || is_time_too(at, across) => {
            let (place, is_there) = at.place();
            // On an axis of days, a moment belongs to its day, also to the last one.
            let place = match across.kind {
                Kind::Time { is_day: true } => format!("floor({place} / {DAY:?}) * {DAY:?}"),
                _ => place,
            };
            format!("CASE WHEN {is_there} THEN {place} END")
        }
        _ => {
            return Err(Failure::new(format!(
                "`{}` in `{}` has {}, but `{}` in `{}` has {}",
                visible(&at.name),
                visible(&table.called),
                at.kind,
                visible(&reading.column("across")?.name),
                visible(&reading.table().called),
                reading.column("across")?.kind,
            )));
        }
    };
    let name = match reading.show.text("event") {
        Some(event) => table.column(event)?.words(),
        None => "NULL".to_owned(),
    };
    let sql = format!(
        "SELECT p::DOUBLE, coalesce(w, ''), count(*) OVER () FROM (
             SELECT {place} AS p, {name} AS w FROM {}
         ) WHERE p BETWEEN {first:?}::DOUBLE AND {last:?}::DOUBLE ORDER BY p LIMIT {MOST_EVENTS}",
        table.from
    );
    let all: u64 = reading.one(&format!("SELECT count(*) FROM {}", table.from), |row| {
        row.get(0)
    })?;
    let mut inside: u64 = 0;
    let events = reading.all(&sql, |row| {
        inside = row.get(2)?;
        Ok(Rule {
            is_upright: true,
            at: row.get(0)?,
            name: row.get(1)?,
            is_event: true,
        })
    })?;
    let more = inside.saturating_sub(MOST_EVENTS as u64);
    let outside = all - inside;
    let mut missed = Vec::new();
    if more > 0 {
        let events = counted(more, "more event", "more events");
        missed.push(format!("{events} not shown"));
    }
    if outside > 0 {
        let events = counted(outside, "event", "events");
        missed.push(format!("{events} without a place on the line left out"));
    }
    Ok((events, missed))
}

/// A day and a moment stand on the same scale.
fn is_time_too(at: &crate::duck::table::Column, across: &Axis) -> bool {
    use crate::duck::draw::Across;
    matches!(across.kind, Kind::Time { .. }) && matches!(at.across(), Across::Day | Across::Time)
}

#[cfg(test)]
mod tests {
    use crate::parts::testing::{
        chart, close, expected, figure, figure_with, numbers, why_nothing,
    };
    use crate::parts::{Figure, Line, Mark};

    fn lines(figure: &Figure) -> Vec<&Line> {
        let marks = chart(figure).marks.iter();
        marks
            .filter_map(|mark| match mark {
                Mark::Line(line) => Some(line),
                _ => None,
            })
            .collect()
    }

    #[test]
    fn it_takes_the_same_as_pandas() {
        let (sql, says) = expected("groups");
        let got = figure(
            &sql,
            "line_chart, across = \"n\", by = \"drink\", of = \"cups\", take = \"average\"",
        )
        .expect("lines");
        for (line, name) in lines(&got).into_iter().zip(&chart(&got).series) {
            let all = numbers(&says["over_n"][&name.name]);
            assert_eq!(line.points.len(), all.len());
            for ((_, one), other) in line.points.iter().zip(all) {
                assert!(close(one.expect("a number"), other), "{}", name.name);
            }
            assert_eq!(line.rows.len(), line.points.len());
        }
    }

    #[test]
    fn several_rows_at_one_place_need_a_word() {
        let sql =
            "FROM (VALUES (1, 2.0), (1, 4.0), (2, NULL), (3, 'nan'::DOUBLE), (4, 1.0)) AS t(x, n)";
        let why = figure(sql, "line_chart, across = \"x\", of = \"n\"").expect_err("twice");
        assert_eq!(
            why,
            "`t` has several rows with the same `x`. Say with `take` what to show of them, such as \
             `take = \"sum\"`"
        );
        let got = figure(
            sql,
            "line_chart, across = \"x\", of = \"n\", take = \"sum\"",
        )
        .expect("a line");
        // A day without a number is a gap, and not a straight way across.
        assert_eq!(
            lines(&got)[0].points,
            [(1.0, Some(6.0)), (2.0, None), (3.0, None), (4.0, Some(1.0))]
        );
        assert!(lines(&got)[0].rows.is_empty());
        assert_eq!(got.left_out, ["2 rows without a value left out"]);
    }

    #[test]
    fn a_long_line_keeps_its_peak_and_its_range() {
        let sql =
            "SELECT i AS x, CASE WHEN i = 4321 THEN 900 ELSE i % 3 END AS n, -i AS low, i AS high
                   FROM range(9000) AS r(i)";
        let show = "line_chart, across = \"x\", of = \"n\", low = \"low\", high = \"high\"";
        let got = figure(sql, show).expect("a line");
        let line = lines(&got)[0];
        assert!(line.points.len() <= 1000, "{}", line.points.len());
        assert!(line.points.contains(&(4321.0, Some(900.0))));
        let Mark::Area { points, series, .. } = &chart(&got).marks[0] else {
            panic!("no range")
        };
        assert!(points.len() <= 250);
        assert_eq!(chart(&got).series[*series].name, "low to high");
        assert_eq!(points[points.len() - 1].2, Some(8999.0));
    }

    #[test]
    fn events_stand_where_they_happened() {
        let sql = "SELECT DATE '2026-01-01' + i::INTEGER AS day, i AS n FROM range(10) AS r(i)";
        let events = "FROM (VALUES (DATE '2026-01-05', 'new menu'), (DATE '2025-01-05', 'before'),
                      (NULL, 'never')) AS t(day, what)";
        let show = "line_chart, across = \"day\", of = \"n\", with = \"e\", event = \"what\"";
        let got = figure_with(sql, events, show).expect("a line");
        let rules: Vec<_> = chart(&got)
            .marks
            .iter()
            .filter_map(|mark| match mark {
                Mark::Rule(rule) => Some(rule),
                _ => None,
            })
            .collect();
        assert_eq!(rules.len(), 1);
        assert_eq!((&rules[0].name[..], rules[0].is_event), ("new menu", true));
        assert_eq!(rules[0].at, lines(&got)[0].points[4].0);
        assert_eq!(
            got.left_out,
            ["2 events without a place on the line left out"]
        );
        // Also if the events have the time of the day.
        let moment = "SELECT TIMESTAMP '2026-01-05 12:00:00' AS day";
        let show = "line_chart, across = \"day\", of = \"n\", with = \"e\"";
        assert!(figure_with(sql, moment, show).is_ok());
        let why = figure_with(sql, "SELECT 'Mon' AS day", show).expect_err("no time");
        assert_eq!(why, "`day` in `e` has VARCHAR, but `day` in `t` has DATE");
        let many = "SELECT DATE '2026-01-02' AS day FROM range(15)";
        let got = figure_with(sql, many, show).expect("a line");
        assert_eq!(got.left_out, ["3 more events not shown"]);
    }

    #[test]
    fn a_range_takes_of_several_rows_what_its_line_takes() {
        let sql =
            "FROM (VALUES (1, 10, 8, 12), (1, 20, 17, 23), (2, 5, NULL, NULL)) AS t(x, n, a, b)";
        for (take, range) in [("sum", (25.0, 35.0)), ("average", (12.5, 17.5))] {
            let show = format!(
                "line_chart, across = \"x\", of = \"n\", low = \"a\", high = \"b\", take = \"{take}\""
            );
            let got = figure(sql, &show).expect("a line");
            let Mark::Area { points, .. } = &chart(&got).marks[0] else {
                panic!("no range")
            };
            let gap = (2.0, None, None);
            assert_eq!(
                points[..],
                [(1.0, Some(range.0), Some(range.1)), gap],
                "{take}"
            );
        }
    }

    #[test]
    fn what_cannot_be_drawn_is_said() {
        let one = "SELECT 1 AS x, 1 AS n, 'a' AS g";
        for (show, why) in [
            (
                "line_chart, across = \"x\", of = \"n\", low = \"n\"",
                "needs both `low` and `high`",
            ),
            (
                "line_chart, across = \"x\", of = \"n\", low = \"n\", high = \"n\", by = \"g\"",
                "either a range or groups",
            ),
            (
                "line_chart, across = \"x\", of = \"n\", event = \"g\"",
                "but no `with`",
            ),
            ("line_chart, across = \"x\"", "`line_chart` needs `of`"),
        ] {
            let got = figure(one, show).expect_err(show);
            assert!(got.contains(why), "{show}: {got}");
        }
        for none in [
            "SELECT 1 AS x, 1 AS n WHERE false",
            "SELECT 1 AS x, NULL::INTEGER AS n",
        ] {
            let got = figure(none, "line_chart, across = \"x\", of = \"n\"").expect("nothing");
            assert!(why_nothing(&got).starts_with("There is nothing"));
        }
        assert!(figure(one, "line_chart, across = \"g\", of = \"n\"").is_ok());
    }

    /// Rare groups become one line, so their rows meet though each group has only one.
    #[test]
    fn many_groups_without_a_word_say_why_rows_meet() {
        let sql = "SELECT i // 7 AS x, i AS n, 'g' || i % 7 AS g FROM range(14) AS r(i)";
        let show = "line_chart, across = \"x\", of = \"n\", by = \"g\"";
        let why = figure(sql, show).expect_err("they meet");
        assert_eq!(
            why,
            "`g` in `t` has more values than there are colours, so the rare ones become one, with \
             several rows at the same `x`. Say with `take` what to show of them, such as \
             `take = \"sum\"`"
        );
        let got = figure(sql, &format!("{show}, take = \"sum\"")).expect("lines");
        assert_eq!(chart(&got).series[4].name, "3 others");
        let twice = "SELECT 1 AS x, i AS n, 'g' || i % 7 AS g FROM range(14) AS r(i)";
        let why = figure(twice, show).expect_err("twice");
        assert!(
            why.starts_with("`t` has several rows with the same `x`"),
            "{why}"
        );
    }

    #[test]
    fn an_event_during_the_last_day_is_there() {
        let sql = "SELECT DATE '2026-01-01' + i::INTEGER AS day, i AS n FROM range(10) AS r(i)";
        let events = "FROM (VALUES (TIMESTAMP '2026-01-10 15:00:00'), (TIMESTAMP '2026-01-11 00:00:00')) AS t(day)";
        let show = "line_chart, across = \"day\", of = \"n\", with = \"e\"";
        let got = figure_with(sql, events, show).expect("a line");
        let rules: Vec<f64> = chart(&got)
            .marks
            .iter()
            .filter_map(|mark| match mark {
                Mark::Rule(rule) => Some(rule.at),
                _ => None,
            })
            .collect();
        assert_eq!(rules, [lines(&got)[0].points[9].0]);
    }
}
