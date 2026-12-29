//! How much each group has, also for several groups beside or on each other.

use super::figure::{Axis, Body, Chart, Figure, Mark, Series, Stand};
use super::reading::Reading;
use super::rows::{Rows, Scale, TAKE, Wanted, described, rows};
use super::{FROM, Group, Part, Setting, Show, Takes, look};
use crate::duck::draw::MOST_BARS;
use crate::run::Failure;

pub(super) const PART: Part = Part {
    name: "bar_chart",
    title: "Bar chart",
    group: Group::Compare,
    about: "One bar for each day, weekday, class or other group: name its \
            column in `across` or in `by`. With both there are several bars at each place, beside \
            or on each other. Take it to compare a few groups. For \
            many groups or long names, `horizontal_bar_chart` is easier to read.",
    settings: &[
        FROM,
        Setting::free(
            "across",
            Takes::Column,
            "the column that goes from left to right",
        ),
        Setting::free(
            "by",
            Takes::Column,
            "the column with the groups. With `across` they get a colour each, and without it a \
             bar each",
        ),
        Setting::free(
            "of",
            Takes::Numbers,
            "the column with the numbers. Without it, rows are counted",
        ),
        TAKE,
        Setting::free(
            "groups",
            Takes::OneOf {
                words: &["beside", "stacked", "shares"],
            },
            "how the groups stand at one place: beside each other, on each other, or on each \
             other as shares of 100%",
        ),
    ],
    example: r#"show = { part = "bar_chart", from = "sales", across = "day", by = "drink", of = "cups", groups = "stacked" }"#,
    looks: &[look::AXES, look::GROUPS],
    clash,
    count,
};

fn clash(show: &Show) -> Option<&'static str> {
    let has = |name: &str| show.settings.contains_key(name);
    let is_sum = matches!(show.text("take"), None | Some("sum"));
    match show.text("groups") {
        _ if !has("across") && !has("by") => {
            Some("needs `by` or `across`, the column with one bar for each value")
        }
        _ if has("take") && !has("of") => {
            Some("has `take` but no `of`, the column with the numbers")
        }
        Some(_) if !has("across") || !has("by") => {
            Some("has `groups`, and for these it needs both `across` and `by`")
        }
        Some("stacked" | "shares") if !is_sum => {
            Some("can only put sums on each other. Leave out `take`, or use `groups = \"beside\"`")
        }
        _ => None,
    }
}

fn count(reading: &Reading<'_>) -> Result<Figure, Failure> {
    let has = |name| reading.has(name);
    // One column alone goes from left to right, whatever it is called.
    let (across, by) = match (has("across"), has("by")) {
        (true, true) => ("across", Some("by")),
        (true, false) => ("across", None),
        _ => ("by", None),
    };
    let rows = rows(
        reading,
        Wanted {
            across: Some(across),
            by,
            of: has("of").then_some("of"),
            scale: Scale::Time,
            ..Wanted::NONE
        },
    )?;
    if rows.is_empty() {
        return Ok(Figure::nothing(NOTHING));
    }
    let take = reading.word("take");
    let taken = rows.taken(reading, take)?;
    let stand = match reading.word("groups") {
        "stacked" => Stand::Stacked,
        "shares" => Stand::Shares,
        _ => Stand::Beside,
    };
    if taken.len() as u64 > MOST_BARS {
        return Err(Failure::new(format!(
            "this makes {} bars, and there is room for {MOST_BARS}. Use `line_chart`, or add a step that \
             makes fewer groups",
            taken.len()
        )));
    }
    if stand == Stand::Shares && taken.iter().any(|one| one.value.is_some_and(|n| n < 0.0)) {
        return Err(Failure::new(
            "shares of 100% need numbers that are not below zero. Use `groups = \"beside\"`",
        ));
    }
    let of = has("of").then(|| reading.column("of")).transpose()?;
    let what = described(of.map(|column| &column.name[..]), Some(take));
    let names = series_of(&rows, &what);
    let marks = names.iter().enumerate().map(|(series, _)| {
        let own = taken.iter().filter(|one| one.group == series);
        let (points, counts) = own.map(|one| ((one.place, one.value), one.rows)).unzip();
        Mark::Bars {
            series,
            points,
            // Of a sum nobody asks from how many rows it is, but of an average.
            rows: if take == "sum" { Vec::new() } else { counts },
        }
    });
    let marks = marks.collect();
    let mut columns = vec![&reading.column(across)?.name[..]];
    if let Some(by) = by {
        columns.push(&reading.column(by)?.name);
    }
    Ok(Figure {
        about: format!("{what} by {}", columns.join(" and ")),
        left_out: rows.left_out(),
        body: Body::Chart(Chart {
            bars: stand,
            what: by.is_some().then_some(what),
            marks,
            ..Chart::new(rows.across, Axis::number(None, None), Series::all(&names))
        }),
        now: Vec::new(),
    })
}

pub(super) const NOTHING: &str =
    "There is nothing to draw yet, because no row has a value in every column that is needed.";

/// The groups, or what is measured if there are none.
pub(super) fn series_of(rows: &Rows, what: &str) -> Vec<String> {
    match rows.groups.is_empty() {
        true => vec![what.to_owned()],
        false => rows.groups.clone(),
    }
}

#[cfg(test)]
mod tests {
    use crate::parts::testing::{chart, close, expected, figure, numbers, why_nothing};
    use crate::parts::{Figure, Kind, Mark, Stand};

    /// The bars of one series, each with its place.
    fn bars(figure: &Figure, series: usize) -> Vec<(f64, Option<f64>)> {
        match &chart(figure).marks[series] {
            Mark::Bars { points, .. } => points.clone(),
            other => panic!("{other:?}"),
        }
    }

    fn places(figure: &Figure) -> &[String] {
        match &chart(figure).across.kind {
            Kind::Words { words } => words,
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn it_takes_the_same_as_pandas() {
        let (sql, says) = expected("groups");
        for take in ["sum", "average", "median", "smallest", "largest"] {
            let show = format!(
                "bar_chart, across = \"day\", by = \"drink\", of = \"cups\", take = \"{take}\""
            );
            let got = figure(&sql, &show).expect(take);
            assert_eq!(serde_json::json!(places(&got)), says["days"]);
            for (series, name) in chart(&got).series.iter().enumerate() {
                let all = numbers(&says[take][&name.name]);
                let bars = bars(&got, series);
                assert_eq!(bars.len(), all.len());
                for ((_, one), other) in bars.iter().zip(all) {
                    let one = one.expect("a number");
                    assert!(close(one, other), "{take} {}: {one} {other}", name.name);
                }
            }
        }
    }

    #[test]
    fn one_column_is_enough_and_weekdays_are_in_order() {
        let sql =
            "FROM (VALUES ('Sun', 2), ('Mon', 5), ('Fri', 1), ('Mon', 1), (NULL, 9)) AS t(d, c)";
        let got = figure(sql, "bar_chart, by = \"d\"").expect("bars");
        assert_eq!(places(&got), ["Mon", "Fri", "Sun"]);
        assert_eq!(
            bars(&got, 0),
            [(0.0, Some(2.0)), (1.0, Some(1.0)), (2.0, Some(1.0))]
        );
        assert_eq!(got.about, "rows by d");
        assert_eq!(got.left_out, ["1 row without a value left out"]);
        let got = figure(
            sql,
            "bar_chart, across = \"d\", of = \"c\", take = \"average\"",
        )
        .expect("bars");
        assert_eq!(got.about, "average c by d");
        assert_eq!(bars(&got, 0)[0], (0.0, Some(3.0)));
        let Mark::Bars { rows, .. } = &chart(&got).marks[0] else {
            panic!("no bars")
        };
        assert_eq!(rows, &[2, 1, 1]);
    }

    #[test]
    fn many_groups_become_five_and_none_is_lost() {
        let sql = "SELECT 'g' || (i % 9) AS g, 'x' AS x FROM range(100) AS r(i)";
        let got = figure(
            sql,
            "bar_chart, across = \"x\", by = \"g\", groups = \"shares\"",
        )
        .expect("bars");
        let names: Vec<&str> = chart(&got).series.iter().map(|one| &one.name[..]).collect();
        assert_eq!(names, ["g0", "g1", "g2", "g3", "5 others"]);
        let all: f64 = (0..5).filter_map(|i| bars(&got, i)[0].1).sum();
        assert!(close(all, 100.0));
        assert_eq!(chart(&got).bars, Stand::Shares);
        // Each series is a group, so the pointer has to say what is counted.
        assert_eq!(chart(&got).what.as_deref(), Some("rows"));
    }

    #[test]
    fn days_stay_on_a_scale() {
        let sql = "SELECT DATE '2026-01-01' + i::INTEGER * 7 AS d, i AS c FROM range(3) AS r(i)";
        let got = figure(sql, "bar_chart, across = \"d\", of = \"c\"").expect("bars");
        assert_eq!(chart(&got).across.kind, Kind::Time { is_day: true });
        assert_eq!(bars(&got, 0)[1].0 - bars(&got, 0)[0].0, 7.0 * 86_400_000.0);
    }

    #[test]
    fn numbers_are_groups_in_their_order() {
        let sql = "SELECT 12.0 - i AS hour, 1 AS c FROM range(4) AS r(i)";
        let got = figure(sql, "bar_chart, by = \"hour\", of = \"c\"").expect("bars");
        assert_eq!(places(&got), ["9", "10", "11", "12"]);
    }

    #[test]
    fn what_cannot_be_drawn_is_said() {
        let one = "SELECT 1 AS a, -1 AS b, 'x' AS c";
        for (show, why) in [
            ("bar_chart", "`bar_chart` needs `by` or `across`"),
            (
                "bar_chart, by = \"a\", take = \"sum\"",
                "`bar_chart` has `take` but no `of`",
            ),
            ("bar_chart, by = \"a\", groups = \"shares\"", "needs both"),
            (
                "bar_chart, across = \"a\", by = \"c\", of = \"b\", take = \"average\", groups = \"stacked\"",
                "can only put sums on each other",
            ),
            (
                "bar_chart, across = \"a\", by = \"c\", of = \"b\", groups = \"shares\"",
                "not below zero",
            ),
            ("bar_chart, by = \"nope\"", "`t` has no column `nope`"),
            (
                "bar_chart, by = \"a\", of = \"c\"",
                "`c` in `t` has no numbers",
            ),
        ] {
            let got = figure(one, show).expect_err(show);
            assert!(got.contains(why), "{show}: {got}");
        }
        let many = "SELECT i AS a FROM range(101) AS r(i)";
        let got = figure(many, "bar_chart, by = \"a\"").expect_err("too many");
        assert_eq!(
            got,
            "`a` in `t` has 101 different values, and there is room for 100. Add a step that puts \
             rare ones together"
        );
        for none in ["SELECT 1 AS a WHERE false", "SELECT NULL::INTEGER AS a"] {
            let got = figure(none, "bar_chart, by = \"a\"").expect("nothing");
            assert!(why_nothing(&got).starts_with("There is nothing"));
        }
    }

    /// Texts of a project end up in SQL here.
    #[test]
    fn a_name_is_only_a_name() {
        let sql = "FROM (VALUES ('it''s'), ('a\\''); DROP TABLE t; --'), ('\"')) AS t(g)";
        let got = figure(sql, "bar_chart, by = \"g\"").expect("bars");
        assert_eq!(places(&got), ["it's", "a\\'); DROP TABLE t; --", "\""]);
        assert!(bars(&got, 0).iter().all(|(_, one)| *one == Some(1.0)));
    }
}
