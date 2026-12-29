//! The average of each group, and where the true one could be.

use super::bar_chart::NOTHING;
use super::figure::{Axis, Body, Chart, Figure, Mark, Said, Series, Spread, Style, Val};
use super::reading::{Reading, counted};
use super::rows::{Wanted, rows};
use super::student::student;
use super::{FROM, Group, NO_CLASH, Part, Setting, Takes, look};
use crate::approval::visible;
use crate::run::Failure;

pub(super) const PART: Part = Part {
    name: "error_bar_plot",
    title: "Error bar plot",
    group: Group::Certainty,
    about: "The average of each group as a dot, with a line for its uncertainty: where the true \
            average is, 95 times of 100. Take it to see whether groups really differ or only by \
            chance. The fewer rows a group has, the longer its line.",
    settings: &[
        FROM,
        Setting::needed("of", Takes::Numbers, "the column with the numbers"),
        Setting::free(
            "by",
            Takes::Column,
            "the column with the groups, one dot each. Without it, there is one dot",
        ),
    ],
    example: r#"show = { part = "error_bar_plot", from = "sales", of = "cups", by = "day" }"#,
    looks: &[look::AXES, &["order"]],
    clash: NO_CLASH,
    count,
};

const MOST: u64 = 30;

fn count(reading: &Reading<'_>) -> Result<Figure, Failure> {
    let rows = rows(
        reading,
        Wanted {
            across: reading.has("by").then_some("by"),
            of: Some("of"),
            most_places: MOST,
            ..Wanted::NONE
        },
    )?;
    if rows.is_empty() {
        return Ok(Figure::nothing(NOTHING));
    }
    let of = &reading.column("of")?.name;
    // How far they are apart is worked out between 0 and 1, because the square of a large number
    // can be more than a number can be.
    let sql = format!(
        "WITH rows AS (SELECT p, n FROM ({}) WHERE n IS NOT NULL),
              ends AS (SELECT p, count(*) AS c, avg(n) AS m, min(n) AS a, max(n) AS b FROM rows GROUP BY p)
         SELECT p, any_value(c), any_value(m),
                coalesce(stddev_samp(CASE WHEN b > a THEN (n / 2 - a / 2) / (b / 2 - a / 2) ELSE 0 END), 0)
                    * (any_value(b) - any_value(a))
         FROM rows JOIN ends USING (p) GROUP BY p ORDER BY p",
        rows.placed()
    );
    let groups = reading.all(&sql, |row| {
        let (at, rows, average, apart): (f64, u64, f64, f64) =
            (row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?);
        let far = match rows {
            1 => 0.0,
            _ => student(rows - 1) * apart / (rows as f64).sqrt(),
        };
        Ok((at, rows, average, far))
    })?;
    let is_fine = |&(_, _, average, far): &(f64, u64, f64, f64)| (average.abs() + far).is_finite();
    if !groups.iter().all(is_fine) {
        return Err(Failure::new(format!(
            "the numbers of `{}` are too large for an average",
            visible(of)
        )));
    }
    let boxes = groups.iter().map(|&(at, rows, average, far)| Spread {
        at,
        low: average - far,
        from: average,
        middle: average,
        to: average,
        high: average + far,
        far: Vec::new(),
        curve: Vec::new(),
        said: said(rows, average, far),
    });
    let boxes: Vec<Spread> = boxes.collect();
    let (across, by) = match reading.has("by") {
        true => (
            rows.across.clone(),
            format!(" by {}", reading.column("by")?.name),
        ),
        false => (Axis::words(vec![of.clone()]), String::new()),
    };
    // The last one, as in other charts of groups.
    let mut now = Vec::new();
    if let Some(last) = boxes.last() {
        now.push(Said {
            name: String::new(),
            value: across.at(last.at),
        });
        now.extend(last.said.iter().cloned());
    }
    let mut left_out = rows.left_out();
    let single = groups.iter().filter(|(_, rows, ..)| *rows == 1);
    let single: Vec<Val> = single.map(|(at, ..)| across.at(*at)).collect();
    match &single[..] {
        [] => {}
        [Val::Words(name)] if reading.has("by") => {
            let name: String = name.chars().take(40).collect();
            left_out.push(format!(
                "no line for {}, because it has only one row",
                visible(&name)
            ));
        }
        [_] => left_out.push("no line, because there is only one row".to_owned()),
        all => left_out.push(format!(
            "no line for {}, because each has only one row",
            counted(all.len() as u64, "group", "groups")
        )),
    }
    Ok(Figure {
        about: format!("average {of}{by}, the line is where the true average is, 95 times of 100"),
        left_out,
        body: Body::Chart(Chart {
            marks: vec![Mark::Boxes {
                series: 0,
                style: Style::Range,
                boxes,
            }],
            ..Chart::new(
                across,
                Axis::number(None, None),
                Series::all(std::slice::from_ref(of)),
            )
        }),
        now,
    })
}

fn said(rows: u64, average: f64, far: f64) -> Vec<Said> {
    let range = match rows {
        1 => Said::words("True average", "not known from one row"),
        _ => Said {
            name: LIKELY.to_owned(),
            value: Val::Range {
                from: average - far,
                to: average + far,
            },
        },
    };
    vec![
        Said::number("Average", average),
        range,
        Said::rows("Rows", rows),
    ]
}

/// Goes on with the range, as in `Likely from 197 to 239`.
pub(super) const LIKELY: &str = "Likely from";

#[cfg(test)]
mod tests {
    use crate::parts::testing::{chart, close, expected, figure, numbers, why_nothing};
    use crate::parts::{Figure, Kind, Mark, Said, Spread, Val};

    const SHOW: &str = "error_bar_plot, of = \"n\", by = \"g\"";

    fn boxes(figure: &Figure) -> &[Spread] {
        match &chart(figure).marks[0] {
            Mark::Boxes { boxes, .. } => boxes,
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn it_says_the_same_as_scipy() {
        let (sql, says) = expected("error_bar_plot");
        let got = figure(&sql, "error_bar_plot, of = \"cups\", by = \"day\"").expect("averages");
        let Kind::Words { words } = &chart(&got).across.kind else {
            panic!("no words")
        };
        assert_eq!(words.len(), boxes(&got).len());
        for (day, one) in words.iter().zip(boxes(&got)) {
            let says = numbers(&says["days"][day]);
            for (ours, theirs) in [one.middle, one.low, one.high].into_iter().zip(says) {
                assert!(close(ours, theirs), "{day}: {ours} {theirs}");
            }
        }
    }

    #[test]
    fn a_group_with_one_row_has_no_line_and_says_so() {
        let sql = "FROM (VALUES ('Mon', 2), ('Mon', 4), ('Sun', 7), ('Tue', NULL)) AS t(g, n)";
        let got = figure(sql, SHOW).expect("averages");
        let all = boxes(&got);
        // Of 2 and 4, the average is 3 with an error of 1, and t is 12.706.
        assert!((all[0].high - 15.706_204_736).abs() < 1e-8);
        assert_eq!((all[1].low, all[1].high), (7.0, 7.0));
        assert_eq!(
            all[1].said,
            [
                Said::number("Average", 7.0),
                Said::words("True average", "not known from one row"),
                Said::rows("Rows", 1)
            ]
        );
        assert_eq!(
            got.left_out,
            [
                "1 row without a value left out",
                "no line for Sun, because it has only one row"
            ]
        );
        assert_eq!(got.now[0].value, Val::Words("Sun".to_owned()));
        let alone = figure("SELECT 5 AS n", "error_bar_plot, of = \"n\"").expect("a dot");
        assert_eq!(alone.left_out, ["no line, because there is only one row"]);
        let two = "FROM (VALUES ('a', 1), ('b', 2)) AS t(g, n)";
        let two = figure(two, SHOW).expect("dots");
        assert_eq!(
            two.left_out,
            ["no line for 2 groups, because each has only one row"]
        );
    }

    #[test]
    fn odd_numbers_are_no_problem() {
        let same =
            figure("SELECT -3 AS n FROM range(4)", "error_bar_plot, of = \"n\"").expect("same");
        assert_eq!((boxes(&same)[0].low, boxes(&same)[0].high), (-3.0, -3.0));
        // Their squares are more than a number can be.
        let large = "SELECT i * 1e200 AS n FROM range(3) AS r(i)";
        let large = figure(large, "error_bar_plot, of = \"n\"").expect("large");
        assert!((boxes(&large)[0].high / 1e200 - 3.484_137_7).abs() < 1e-6);
        let huge = figure(
            "SELECT 1.7e308 AS n FROM range(3)",
            "error_bar_plot, of = \"n\"",
        );
        let why = huge.expect_err("too large");
        assert_eq!(why, "the numbers of `n` are too large for an average");
    }

    #[test]
    fn nothing_and_too_many_are_said() {
        for sql in [
            "SELECT 'a' AS g, 1 AS n WHERE false",
            "SELECT 'a' AS g, NULL::INTEGER AS n",
        ] {
            let why = figure(sql, SHOW).expect("nothing");
            assert!(why_nothing(&why).starts_with("There is nothing"));
        }
        let many = figure("SELECT 'g' || i AS g, i AS n FROM range(31) AS r(i)", SHOW);
        let why = many.expect_err("too many");
        assert!(why.contains("31 different values"), "{why}");
        let long = format!(
            "SELECT '{}' AS g, i AS n FROM range(2) AS r(i)",
            "w".repeat(3000)
        );
        assert_eq!(boxes(&figure(&long, SHOW).expect("long")).len(), 1);
    }
}
