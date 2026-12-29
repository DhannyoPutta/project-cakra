//! What takes from when to when.

use super::bar_chart::NOTHING;
use super::figure::{Axis, Body, Chart, Figure, Kind, Mark, Said, Series, Span, Val};
use super::reading::{Reading, counted};
use super::rows::{
    DAY, Wanted, groups_not_shown, names, number_or_nothing, parts, position, time_column,
};
use super::{FROM, Group, NO_CLASH, Part, Setting, Takes, look};
use crate::duck::draw::Across;
use crate::run::Failure;

pub(super) const PART: Part = Part {
    name: "gantt_chart",
    title: "Gantt chart",
    group: Group::Time,
    about: "A lying bar for each task or period, from its start to its end. Take it for plans, and \
            to see what goes on at the same time.",
    settings: &[
        FROM,
        Setting::needed(
            "name",
            Takes::Column,
            "the column that says what each row is called. Those with the same name share a row",
        ),
        Setting::needed(
            "start",
            Takes::Column,
            "the column with its first day or time",
        ),
        Setting::needed(
            "end",
            Takes::Column,
            "the column with its last day, which still belongs to it, or its last moment",
        ),
        Setting::free(
            "by",
            Takes::Column,
            "the column with the groups, one colour each",
        ),
        Setting::free(
            "today",
            Takes::Yes,
            "whether a line stands at the day on which you look at it",
        ),
    ],
    example: r#"show = { part = "gantt_chart", from = "tasks", name = "task", start = "start", end = "end", by = "who", today = true }"#,
    looks: &[look::CLASSES],
    clash: NO_CLASH,
    count,
};

const MOST_ROWS: usize = 40;
const MOST_SPANS: usize = 400;

fn count(reading: &Reading<'_>) -> Result<Figure, Failure> {
    let name = reading.column("name")?;
    let [start, end] = [time_column(reading, "start")?, time_column(reading, "end")?];
    let [starts_on_day, ends_on_day] = [start, end].map(|one| one.across() == Across::Day);
    let all_names = names(reading, name)?;
    let mut all_names: Vec<String> = all_names.into_iter().map(|(name, _)| name).collect();
    let wanted = Wanted {
        by: reading.has("by").then_some("by"),
        ..Wanted::NONE
    };
    let (group, groups) = parts(reading, wanted)?.group;
    // The last day is a whole one.
    let behind = if ends_on_day { DAY } else { 0.0 };
    let rows = format!(
        "SELECT CASE WHEN {} IS NOT NULL THEN coalesce({}, {}) END AS p, {group} AS s,
                {} AS a, {} + {behind:?} AS b FROM {}",
        name.words(),
        position(name, &all_names),
        all_names.len(),
        number_or_nothing(start),
        number_or_nothing(end),
        reading.from()
    );
    // Of very many names, only the first ones are known.
    all_names.push("all others".to_owned());
    let is_there = "p IS NOT NULL AND s IS NOT NULL AND a IS NOT NULL AND b IS NOT NULL";
    let is_fine = if ends_on_day { "b > a" } else { "b >= a" };
    let (all, empty, wrong) = reading.one(
        &format!(
            "SELECT count(*), count(*) FILTER (NOT ({is_there})),
                    count(*) FILTER ({is_there} AND NOT {is_fine}) FROM ({rows})"
        ),
        |row| {
            Ok((
                row.get::<_, u64>(0)?,
                row.get::<_, u64>(1)?,
                row.get::<_, u64>(2)?,
            ))
        },
    )?;
    reading.refuse_large(all)?;
    let mut left_out = Vec::new();
    if empty > 0 {
        let empty = counted(empty, "row", "rows");
        left_out.push(format!("{empty} without a value left out"));
    }
    if wrong > 0 {
        left_out.push(match wrong {
            1 => "1 row left out, because it ends before it starts".to_owned(),
            _ => format!(
                "{} left out, because they end before they start",
                counted(wrong, "", "rows")
            ),
        });
    }
    let rows = format!("SELECT * FROM ({rows}) WHERE {is_there} AND {is_fine}");
    // Only names that have a bar.
    let places = reading.all(
        &format!("SELECT DISTINCT p FROM ({rows}) ORDER BY p"),
        |row| row.get::<_, usize>(0),
    )?;
    if places.is_empty() {
        return Ok(Figure {
            left_out,
            ..Figure::nothing(match wrong {
                0 => NOTHING,
                _ => "There is nothing to draw, because every row ends before it starts.",
            })
        });
    }
    let shown = &places[..places.len().min(MOST_ROWS)];
    if places.len() > shown.len() {
        left_out.push(groups_not_shown(places.len(), shown.len()));
    }
    let in_shown: Vec<String> = shown.iter().map(usize::to_string).collect();
    let rows = format!(
        "SELECT * FROM ({rows}) WHERE p IN ({})",
        in_shown.join(", ")
    );
    let mut in_all: u64 = 0;
    let spans = reading.all(
        &format!(
            "SELECT p, s, a, b, count(*) OVER () FROM ({rows}) ORDER BY p, a, b LIMIT {MOST_SPANS}"
        ),
        |row| {
            in_all = row.get(4)?;
            Ok((
                row.get::<_, usize>(0)?,
                row.get::<_, usize>(1)?,
                row.get::<_, f64>(2)?,
                row.get::<_, f64>(3)?,
            ))
        },
    )?;
    let hidden = in_all - spans.len() as u64;
    if hidden > 0 {
        left_out.push(format!(
            "{} not shown",
            counted(hidden, "more bar", "more bars")
        ));
    }
    let length = |from: f64, to: f64| match starts_on_day && ends_on_day {
        true => counted(((to - from) / DAY).round() as u64, "day", "days"),
        false => how_long(to - from),
    };
    let when = |name: &str, time: f64, is_day: bool| Said {
        name: name.to_owned(),
        value: Val::When { time, is_day },
    };
    let called = |place: usize| &all_names[place];
    let longest = spans.iter().reduce(|one, other| {
        let is_longer = other.3 - other.2 > one.3 - one.2;
        if is_longer { other } else { one }
    });
    let now = longest.map(|&(place, _, from, to)| {
        vec![
            Said::words("Longest", called(place)),
            Said::words("", &length(from, to)),
        ]
    });
    let series = match groups.is_empty() {
        true => vec![name.name.clone()],
        false => groups,
    };
    let mut marks: Vec<Mark> = (0..series.len())
        .map(|series| {
            let own = spans.iter().filter(|(_, group, ..)| *group == series);
            let spans = own.map(|&(place, _, from, to)| Span {
                up: shown
                    .iter()
                    .position(|one| *one == place)
                    .unwrap_or_default(),
                from,
                to,
                said: vec![
                    when("Start", from, starts_on_day),
                    when("End", to - behind, ends_on_day),
                    Said::words("Length", &length(from, to)),
                ],
            });
            Mark::Spans {
                series,
                spans: spans.collect(),
            }
        })
        .collect();
    if reading.is_on("today") {
        marks.push(Mark::Today);
    }
    let by = match reading.has("by") {
        true => format!(" by {}", reading.column("by")?.name),
        false => String::new(),
    };
    Ok(Figure {
        about: format!("{}, from {} to {}{by}", name.name, start.name, end.name),
        left_out,
        body: Body::Chart(Chart {
            marks,
            ..Chart::new(
                Axis {
                    kind: Kind::Time {
                        is_day: starts_on_day && ends_on_day,
                    },
                    name: None,
                },
                Axis::words(shown.iter().map(|&place| called(place).clone()).collect()),
                Series::all(&series),
            )
        }),
        now: now.unwrap_or_default(),
    })
}

/// `3 h 20 min`, from milliseconds.
fn how_long(time: f64) -> String {
    let minutes = time / 60_000.0;
    let whole = minutes.round() as u64;
    match minutes {
        _ if minutes < 1.0 => format!("{} s", (time / 100.0).round() / 10.0),
        _ if whole < 60 => format!("{whole} min"),
        _ if whole < 48 * 60 && whole.is_multiple_of(60) => format!("{} h", whole / 60),
        _ if whole < 48 * 60 => format!("{} h {} min", whole / 60, whole % 60),
        _ => format!("{} days", (time / DAY * 10.0).round() / 10.0),
    }
}

#[cfg(test)]
mod tests {
    use super::how_long;
    use crate::parts::testing::{chart, figure, why_nothing};
    use crate::parts::{Figure, Kind, Mark, Said, Span, Val};

    const SHOW: &str = "gantt_chart, name = \"task\", start = \"a\", end = \"b\"";

    fn spans(figure: &Figure, i: usize) -> &[Span] {
        match &chart(figure).marks[i] {
            Mark::Spans { spans, .. } => spans,
            other => panic!("{other:?}"),
        }
    }

    fn rows(figure: &Figure) -> &[String] {
        match &chart(figure).up.kind {
            Kind::Words { words } => words,
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn the_last_day_belongs_to_it() {
        let sql = "FROM (VALUES ('Design', DATE '1970-01-01', DATE '1970-01-09', 'us'),
                   ('Wood', DATE '1970-01-07', DATE '1970-01-07', 'others'),
                   ('Design', DATE '1970-01-20', DATE '1970-01-21', 'others')) AS t(task, a, b, who)";
        let got = figure(sql, &format!("{SHOW}, by = \"who\", today = true")).expect("bars");
        assert_eq!(rows(&got), ["Design", "Wood"]);
        let design = &spans(&got, 0)[0];
        let day = 86_400_000.0;
        assert_eq!((design.up, design.from, design.to), (0, 0.0, 9.0 * day));
        let end = Val::When {
            time: 8.0 * day,
            is_day: true,
        };
        assert_eq!(design.said[1].value, end);
        assert_eq!(design.said[2], Said::words("Length", "9 days"));
        assert_eq!(spans(&got, 1)[1].said[2], Said::words("Length", "1 day"));
        assert_eq!(chart(&got).marks.last(), Some(&Mark::Today));
        assert_eq!(got.now[0], Said::words("Longest", "Design"));
        assert_eq!(got.about, "task, from a to b by who");
    }

    #[test]
    fn what_ends_before_it_starts_is_said() {
        let sql = "FROM (VALUES ('x', DATE '2026-01-05', DATE '2026-01-04'), ('y', DATE '2026-01-05', NULL),
                   ('z', DATE '2026-01-05', DATE '2026-01-05')) AS t(task, a, b)";
        let got = figure(sql, SHOW).expect("a bar");
        assert_eq!(rows(&got), ["z"]);
        assert_eq!(
            got.left_out,
            [
                "1 row without a value left out",
                "1 row left out, because it ends before it starts"
            ]
        );
        let all =
            "SELECT 'x' AS task, DATE '2026-01-05' AS a, DATE '2026-01-04' AS b FROM range(2)";
        let got = figure(all, SHOW).expect("nothing");
        assert!(why_nothing(&got).contains("every row ends before it starts"));
        assert_eq!(
            got.left_out,
            ["2 rows left out, because they end before they start"]
        );
    }

    #[test]
    fn times_have_a_length_too() {
        let sql = "SELECT 'x' AS task, TIMESTAMP '1970-01-01 10:00:00' AS a, TIMESTAMP '1970-01-01 13:20:00' AS b";
        let got = figure(sql, SHOW).expect("a bar");
        assert_eq!(
            spans(&got, 0)[0].said[2],
            Said::words("Length", "3 h 20 min")
        );
        assert_eq!(chart(&got).across.kind, Kind::Time { is_day: false });
        let mixed =
            "SELECT 'x' AS task, TIMESTAMP '1970-01-01 12:00:00' AS a, DATE '1970-01-01' AS b";
        let got = figure(mixed, SHOW).expect("a bar");
        assert_eq!(spans(&got, 0)[0].said[2], Said::words("Length", "12 h"));
        for (time, words) in [
            (1500.0, "1.5 s"),
            (59.7 * 60_000.0, "1 h"),
            (25.0 * 60_000.0, "25 min"),
            (60.0 * 3_600_000.0, "2.5 days"),
        ] {
            assert_eq!(how_long(time), words);
        }
    }

    #[test]
    fn many_and_no_rows_are_said() {
        let sql = "SELECT 't' || (i % 45) AS task, DATE '2026-01-05' AS a, DATE '2026-01-06' AS b
                   FROM range(450) AS r(i)";
        let got = figure(sql, SHOW).expect("bars");
        assert_eq!(rows(&got).len(), 40);
        assert_eq!(got.left_out, ["5 more groups not shown"]);
        let much = "SELECT 't' AS task, DATE '2026-01-05' + i::INTEGER AS a, DATE '2028-01-06' AS b
                    FROM range(450) AS r(i)";
        let got = figure(much, SHOW).expect("bars");
        assert_eq!(spans(&got, 0).len(), 400);
        assert_eq!(got.left_out, ["50 more bars not shown"]);
        for none in [
            "SELECT 'x' AS task, DATE '2026-01-05' AS a, DATE '2026-01-06' AS b WHERE false",
            "SELECT NULL::VARCHAR AS task, DATE '2026-01-05' AS a, DATE '2026-01-06' AS b",
        ] {
            let got = figure(none, SHOW).expect("nothing");
            assert!(why_nothing(&got).starts_with("There is nothing"));
        }
        let why = figure("SELECT 'x' AS task, 1 AS a, 2 AS b", SHOW).expect_err("no days");
        assert_eq!(why, "`a` in `t` has no days or times");
    }

    #[test]
    fn of_thousands_of_names_the_later_ones_share_a_row() {
        // Only the last names have an end, and those are beyond the known ones.
        let sql = "SELECT 'task ' || i AS task, DATE '2026-01-01' AS start,
                          CASE WHEN i > 1100 THEN DATE '2026-01-02' END AS \"end\"
                   FROM range(1500) r(i)";
        let show = "gantt_chart, name = \"task\", start = \"start\", end = \"end\"";
        let got = figure(sql, show).expect("a chart");
        assert_eq!(
            chart(&got).up.kind,
            Kind::Words {
                words: vec!["all others".to_owned()]
            }
        );
    }
}
