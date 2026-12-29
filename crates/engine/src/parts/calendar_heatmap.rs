//! A cell for each day, in weeks.

use super::bar_chart::NOTHING;
use super::figure::{Axis, Body, Chart, Day, Figure, Kind, Mark, Ramp, Said, Val};
use super::reading::{Reading, counted};
use super::rows::{DAY, Scale, TAKE, Wanted, described, rows, time_column};
use super::{FROM, Group, Part, Setting, Show, Takes, look};
use crate::run::Failure;

pub(super) const PART: Part = Part {
    name: "calendar_heatmap",
    title: "Calendar heatmap",
    group: Group::Time,
    about: "A cell for each day in weeks from left to right, with Monday on top, stronger in colour for more. \
            Take it to see which days stand out. Of a longer time, the newest 53 weeks are shown.",
    settings: &[
        FROM,
        Setting::needed("across", Takes::Column, "the column with the day"),
        Setting::free(
            "of",
            Takes::Numbers,
            "the column with the numbers. Without it, rows are counted",
        ),
        TAKE,
    ],
    example: r#"show = { part = "calendar_heatmap", from = "sales", across = "day", of = "cups" }"#,
    looks: &[look::DAYS],
    clash,
    count,
};

const WEEK: f64 = 7.0 * DAY;
const MOST_WEEKS: f64 = 53.0;

fn clash(show: &Show) -> Option<&'static str> {
    let has = |name: &str| show.settings.contains_key(name);
    (has("take") && !has("of")).then_some("has `take` but no `of`, the column with the numbers")
}

fn count(reading: &Reading<'_>) -> Result<Figure, Failure> {
    time_column(reading, "across")?;
    let has_of = reading.has("of");
    let mut rows = rows(
        reading,
        Wanted {
            across: Some("across"),
            of: has_of.then_some("of"),
            scale: Scale::Time,
            ..Wanted::NONE
        },
    )?;
    // A moment belongs to its day.
    rows.sql = format!(
        "SELECT * REPLACE (floor(p / {DAY:?}) * {DAY:?} AS p) FROM ({})",
        rows.sql
    );
    let ends = reading.one(
        &format!(
            "SELECT min(p), max(p), max(p) FILTER (n IS NOT NULL) FROM ({})",
            rows.placed()
        ),
        |row| {
            let day = |i| row.get::<_, Option<f64>>(i);
            Ok(day(0)?.zip(day(1)?).zip(day(2)?))
        },
    )?;
    let Some(((first, last), last_value)) = ends else {
        return Ok(Figure::nothing(NOTHING));
    };
    let earliest = |last: f64| monday(last) - (MOST_WEEKS - 1.0) * WEEK;
    // If only the newest weeks are without values, the others are still worth a look.
    let last = if last_value < earliest(last) {
        last_value
    } else {
        last
    };
    let from = first.max(earliest(last));
    let take = reading.word("take");
    let of = has_of.then(|| reading.column("of")).transpose()?;
    let what = described(of.map(|column| &column.name[..]), Some(take));
    let sql = format!(
        "SELECT p, {}, count(n) FROM ({}) WHERE p BETWEEN {from:?}::DOUBLE AND {last:?}::DOUBLE
         GROUP BY p ORDER BY p",
        super::rows::number_of(take),
        rows.placed()
    );
    let there = reading.all(&sql, |row| {
        Ok((
            row.get::<_, f64>(0)?,
            row.get::<_, Option<f64>>(1)?,
            row.get::<_, u64>(2)?,
        ))
    })?;
    let values = there
        .iter()
        .filter_map(|(at, value, _)| Some((*at, (*value)?)));
    let Some(best) = values.clone().reduce(|a, b| if b.1 > a.1 { b } else { a }) else {
        return Ok(Figure::nothing(NOTHING));
    };
    // Nothing is the weakest colour, unless there is less than nothing.
    let least = values.map(|(_, value)| value).fold(0.0, f64::min);
    let all = (0..).map(|i| from + f64::from(i) * DAY);
    let mut there = there.into_iter().peekable();
    let days = all.take_while(|at| *at <= last).map(|at| {
        let own = there.next_if(|one| one.0 == at);
        let said = match own {
            Some((_, Some(value), rows)) => {
                let mut said = vec![Said::number(&what, value)];
                if has_of && take != "sum" {
                    said.push(Said::rows("Rows", rows));
                }
                said
            }
            Some(_) => vec![Said::words(&what, "empty")],
            None => vec![Said::words(&what, "no rows")],
        };
        Day {
            at,
            value: own.and_then(|(_, value, _)| value),
            said,
        }
    });
    let days = days.collect();
    let mut left_out = rows.left_out();
    let earlier = ((monday(from) - monday(first)) / WEEK) as u64;
    if earlier > 0 {
        left_out.push(format!(
            "{} not shown",
            counted(earlier, "earlier week", "earlier weeks")
        ));
    }
    let is_day = true;
    Ok(Figure {
        about: format!("{what} by {}", reading.column("across")?.name),
        left_out,
        body: Body::Chart(Chart {
            marks: vec![Mark::Days {
                days,
                ramp: Ramp {
                    from: least,
                    to: best.1.max(least),
                    middle: None,
                    name: what.clone(),
                },
            }],
            ..Chart::new(
                Axis {
                    kind: Kind::Time { is_day },
                    name: None,
                },
                Axis::number(None, None),
                Vec::new(),
            )
        }),
        now: vec![
            Said {
                name: "Most".to_owned(),
                value: Val::When {
                    time: best.0,
                    is_day,
                },
            },
            Said::number(&what, best.1),
        ],
    })
}

/// The Monday of its week. The first day of 1970 was a Thursday.
fn monday(at: f64) -> f64 {
    ((at / DAY + 3.0) / 7.0).floor() * WEEK - 3.0 * DAY
}

#[cfg(test)]
mod tests {
    use super::{DAY, monday};
    use crate::parts::testing::{chart, figure, why_nothing};
    use crate::parts::{Day, Figure, Mark, Ramp, Said, Val};

    fn days(figure: &Figure) -> (&[Day], &Ramp) {
        match &chart(figure).marks[0] {
            Mark::Days { days, ramp } => (days, ramp),
            other => panic!("{other:?}"),
        }
    }

    const SHOW: &str = "calendar_heatmap, across = \"d\", of = \"n\"";

    #[test]
    fn a_week_begins_on_monday() {
        // 5 January 1970 was the first Monday.
        assert_eq!(monday(4.0 * DAY), 4.0 * DAY);
        assert_eq!(monday(10.0 * DAY), 4.0 * DAY);
        assert_eq!(monday(3.0 * DAY), -3.0 * DAY);
        // 29 December 2025 too.
        assert_eq!(monday(1_767_225_600_000.0), 1_766_966_400_000.0);
    }

    #[test]
    fn a_day_without_rows_is_not_0() {
        let sql = "FROM (VALUES (TIMESTAMP '2026-01-01 08:00:00', 3), (TIMESTAMP '2026-01-01 23:59:59', 4),
                   (TIMESTAMP '2026-01-03 00:00:00', 0), (TIMESTAMP '2026-01-04 00:00:00', NULL)) AS t(d, n)";
        let got = figure(sql, SHOW).expect("a calendar");
        let (all, ramp) = days(&got);
        let values: Vec<_> = all.iter().map(|day| day.value).collect();
        assert_eq!(values, [Some(7.0), None, Some(0.0), None]);
        assert_eq!(all[0].at, 1_767_225_600_000.0);
        assert_eq!(all[1].said, [Said::words("n", "no rows")]);
        assert_eq!(all[3].said, [Said::words("n", "empty")]);
        assert_eq!((ramp.from, ramp.to, &ramp.name[..]), (0.0, 7.0, "n"));
        let most = Val::When {
            time: 1_767_225_600_000.0,
            is_day: true,
        };
        assert_eq!(got.now[0].value, most);
        assert_eq!(got.left_out, ["1 row without a value left out"]);
        let rows = figure(sql, "calendar_heatmap, across = \"d\"").expect("a calendar");
        assert_eq!(days(&rows).0[0].value, Some(2.0));
        assert_eq!(rows.about, "rows by d");
    }

    #[test]
    fn the_newest_53_weeks_are_shown() {
        let sql = "SELECT DATE '2025-01-01' + i::INTEGER AS d, -i AS n FROM range(500) AS r(i)";
        let got = figure(sql, &format!("{SHOW}, take = \"average\"")).expect("a calendar");
        let (all, ramp) = days(&got);
        assert_eq!(monday(all[0].at), all[0].at);
        assert_eq!(monday(all[all.len() - 1].at) - all[0].at, 52.0 * 7.0 * DAY);
        assert_eq!(all[all.len() - 1].value, Some(-499.0));
        assert_eq!(
            (ramp.from, ramp.to),
            (-499.0, all[0].value.expect("a number"))
        );
        assert_eq!(all[0].said[1], Said::rows("Rows", 1));
        assert_eq!(got.left_out, ["19 earlier weeks not shown"]);
    }

    #[test]
    fn little_and_wrong_data_is_said() {
        let one = figure("SELECT DATE '2026-01-05' AS d, -2 AS n", SHOW).expect("one day");
        assert_eq!(days(&one).0.len(), 1);
        for none in [
            "SELECT DATE '2026-01-05' AS d, 1 AS n WHERE false",
            "SELECT DATE '2026-01-05' AS d, NULL::INTEGER AS n",
            "SELECT NULL::DATE AS d, 1 AS n",
        ] {
            let got = figure(none, SHOW).expect("nothing");
            assert!(why_nothing(&got).starts_with("There is nothing"));
        }
        let why = figure("SELECT 'Mon' AS d, 1 AS n", SHOW).expect_err("no days");
        assert_eq!(why, "`d` in `t` has no days or times");
    }

    #[test]
    fn weeks_without_values_at_the_end_do_not_hide_the_others() {
        let sql = "SELECT DATE '2024-01-01' + i::INTEGER AS d,
                          CASE WHEN i BETWEEN 30 AND 99 THEN i END AS n
                   FROM range(800) AS r(i)";
        let got = figure(sql, SHOW).expect("days");
        let (days, _) = days(&got);
        assert_eq!(days.len(), 100);
        assert_eq!((days[0].value, days[99].value), (None, Some(99.0)));
        assert_eq!(got.left_out, ["730 rows without a value left out"]);
    }
}
