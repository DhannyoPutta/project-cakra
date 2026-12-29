//! How a model gets better from round to round, and from when on it only learns by heart.

use super::bar_chart::NOTHING;
use super::figure::{Axis, Body, Chart, Colour, Figure, Kind, Line, Mark, Rule, Said, Series};
use super::line_chart::{ends, points};
use super::reading::{Reading, counted};
use super::rows::{Rows, Scale, Wanted, parts, rows};
use super::{FROM, Group, NO_CLASH, Part, Setting, Takes, look};
use crate::approval::visible;
use crate::run::Failure;

pub(super) const PART: Part = Part {
    name: "learning_curve",
    title: "Learning curve",
    group: Group::Model,
    about: "How good a model is after each round, on the data it learned from and on new data. Take \
            it to see when more rounds stop helping: the best round on new data is marked.",
    settings: &[
        FROM,
        Setting::needed(
            "across",
            Takes::Column,
            "the column with the round, one row each",
        ),
        Setting::needed(
            "learned",
            Takes::Numbers,
            "the column with the error on the data it learned from",
        ),
        Setting::needed(
            "new",
            Takes::Numbers,
            "the column with the error on new data",
        ),
        BEST,
    ],
    example: r#"show = { part = "learning_curve", from = "rounds", across = "round", learned = "train_loss", new = "test_loss" }"#,
    looks: &[look::AXES, look::LINES],
    clash: NO_CLASH,
    count,
};

const BEST: Setting = Setting::free(
    "best",
    Takes::OneOf {
        words: &["smallest", "largest"],
    },
    "which number is the best: the smallest one, as for an error, or the largest one, as for a \
     share that is right. Without it, the smallest",
);

fn count(reading: &Reading<'_>) -> Result<Figure, Failure> {
    let wanted = |of| Wanted {
        across: Some("across"),
        of: Some(of),
        scale: Scale::TimeAndNumbers,
        ..Wanted::NONE
    };
    let learned = rows(reading, wanted("learned"))?;
    let mut parts = parts(reading, wanted("new"))?;
    parts.name = reading.numbers("learned")?;
    let new = Rows::new(reading, parts)?;
    // A model is often tried on new data only every few rounds, so one of both is enough.
    let both = format!(
        "SELECT p, n AS new, w AS learned FROM ({}) WHERE p IS NOT NULL AND (n IS NOT NULL OR w IS NOT NULL)",
        new.sql
    );
    let (there, rounds, is_whole) = reading.one(
        &format!("SELECT count(*), count(DISTINCT p), coalesce(bool_and(p = floor(p)), false) FROM ({both})"),
        |row| Ok((row.get::<_, u64>(0)?, row.get::<_, u64>(1)?, row.get::<_, bool>(2)?)),
    )?;
    let across = &reading.column("across")?.name;
    if there > rounds {
        return Err(Failure::new(format!(
            "`{}` has several rows with the same `{}`, and there is one for each round. Add a step \
             that takes the average of them",
            visible(&reading.table().called),
            visible(across),
        )));
    }
    if there == 0 {
        return Ok(Figure::nothing(NOTHING));
    }
    let way = if reading.word("best") == "largest" {
        "DESC"
    } else {
        ""
    };
    let best = reading.all(
        &format!(
            "SELECT p, new, learned FROM ({both}) WHERE new IS NOT NULL ORDER BY new {way}, p LIMIT 1"
        ),
        |row| {
            Ok((
                row.get::<_, f64>(0)?,
                row.get::<_, f64>(1)?,
                row.get::<_, Option<f64>>(2)?,
            ))
        },
    )?;
    let series = [(NEW, Colour::Blue, &new), (LEARNED, Colour::Grey, &learned)];
    let mut marks = Vec::new();
    for (index, (_, _, rows)) in series.iter().enumerate() {
        let Some(ends) = ends(reading, rows)? else {
            continue;
        };
        let (mut points, _) = points(reading, rows, 0, None, ends)?;
        // What was not tried in a round is no gap.
        points.retain(|(_, value)| value.is_some());
        marks.push(Mark::Line(Line {
            series: index,
            points,
            ..Line::default()
        }));
    }
    let axis = whole(new.across.clone(), is_whole).named(across);
    let mut now = Vec::new();
    if let Some(&(at, on_new, on_learned)) = best.first() {
        // The page writes the place behind the name, if it is a number.
        let name = match axis.kind {
            Kind::Number { .. } => "best at",
            _ => "best",
        };
        marks.push(Mark::Rule(Rule {
            is_upright: true,
            at,
            name: name.to_owned(),
            is_event: false,
        }));
        now.push(Said {
            name: format!("Best {across}"),
            value: axis.at(at),
        });
        now.push(Said::number(NEW, on_new));
        now.extend(on_learned.map(|value| Said::number(LEARNED, value)));
    }
    let empty = new.all - there;
    let left_out = (empty > 0).then(|| {
        let empty = counted(empty, "row", "rows");
        format!("{empty} without a value left out")
    });
    Ok(Figure {
        about: format!(
            "{} and {} by {across}",
            reading.column("new")?.name,
            reading.column("learned")?.name,
        ),
        left_out: left_out.into_iter().collect(),
        body: Body::Chart(Chart {
            marks,
            ..Chart::new(
                axis,
                Axis::number(None, None),
                series
                    .map(|(name, colour, _)| Series::new(name, colour))
                    .to_vec(),
            )
        }),
        now,
    })
}

const NEW: &str = "New data";
const LEARNED: &str = "Data it learned from";

/// Between two rounds there is nothing.
pub(super) fn whole(axis: Axis, is_it: bool) -> Axis {
    match axis.kind {
        Kind::Number { from, to, .. } => Axis {
            kind: Kind::Number {
                from,
                to,
                is_whole: is_it,
            },
            ..axis
        },
        _ => axis,
    }
}

#[cfg(test)]
mod tests {
    use crate::parts::testing::{chart, figure, line, why_nothing};
    use crate::parts::{Figure, Kind, Mark, Rule, Said, Val};

    const SHOW: &str = "learning_curve, across = \"round\", learned = \"l\", new = \"n\"";

    fn best(figure: &Figure) -> Option<&Rule> {
        chart(figure).marks.iter().find_map(|mark| match mark {
            Mark::Rule(rule) => Some(rule),
            _ => None,
        })
    }

    #[test]
    fn the_first_of_the_best_rounds_is_marked() {
        let sql = "FROM (VALUES (3, 0.2, 0.3), (1, 0.9, 0.8), (2, 0.5, 0.3), (4, 0.1, 0.6), (NULL, 1, 1)) AS t(round, l, n)";
        let got = figure(sql, SHOW).expect("curves");
        assert_eq!(
            line(&got, 0).points,
            [
                (1.0, Some(0.8)),
                (2.0, Some(0.3)),
                (3.0, Some(0.3)),
                (4.0, Some(0.6))
            ]
        );
        assert_eq!(line(&got, 1).points[3], (4.0, Some(0.1)));
        let rule = best(&got).expect("a best round");
        assert_eq!(
            (rule.at, &rule.name[..], rule.is_upright),
            (2.0, "best at", true)
        );
        assert_eq!(
            got.now,
            [
                Said::words("Best round", "2"),
                Said::number("New data", 0.3),
                Said::number("Data it learned from", 0.5)
            ]
        );
        assert_eq!(got.left_out, ["1 row without a value left out"]);
        assert!(matches!(
            chart(&got).across.kind,
            Kind::Number { is_whole: true, .. }
        ));
        let got = figure(sql, &format!("{SHOW}, best = \"largest\"")).expect("curves");
        assert_eq!(best(&got).expect("a best round").at, 1.0);
    }

    #[test]
    fn new_data_can_be_tried_only_now_and_then() {
        let sql =
            "SELECT i AS round, 1.0 / (i + 1) AS l, CASE WHEN i % 5 = 0 THEN 2.0 / (i + 1) END AS n
                   FROM range(11) AS r(i)";
        let got = figure(sql, SHOW).expect("curves");
        assert_eq!(line(&got, 0).points.len(), 3);
        assert_eq!(line(&got, 1).points.len(), 11);
        assert!(got.left_out.is_empty());
        // Without new data there is no best round.
        let sql = "SELECT i AS round, i AS l, NULL::DOUBLE AS n FROM range(3) AS r(i)";
        let got = figure(sql, SHOW).expect("one curve");
        assert!(best(&got).is_none() && got.now.is_empty());
        assert_eq!(line(&got, 0).series, 1);
    }

    #[test]
    fn rounds_can_be_days_or_words() {
        let sql = "SELECT DATE '2026-01-01' + i::INTEGER AS round, -i AS l, -i AS n FROM range(3) AS r(i)";
        let got = figure(sql, SHOW).expect("curves");
        assert_eq!(best(&got).expect("a best day").name, "best");
        let day = Val::When {
            time: 1_767_398_400_000.0,
            is_day: true,
        };
        assert_eq!(got.now[0].value, day);
        let sql = "FROM (VALUES ('small', 3, 4), ('large', 1, 2)) AS t(round, l, n)";
        let got = figure(sql, SHOW).expect("curves");
        assert_eq!(got.now[0], Said::words("Best round", "large"));
    }

    #[test]
    fn a_long_curve_keeps_its_best_round() {
        let sql = "SELECT i AS round, 1.0 / (i + 1) AS l, abs(i - 7001) + 3 AS n FROM range(20000) AS r(i)";
        let got = figure(sql, SHOW).expect("curves");
        assert!(line(&got, 0).points.len() <= 1000);
        assert_eq!(best(&got).expect("a best round").at, 7001.0);
        assert!(line(&got, 0).points.contains(&(7001.0, Some(3.0))));
    }

    #[test]
    fn one_round_and_none_and_the_same_one_twice() {
        let got = figure("SELECT 1 AS round, 2 AS l, 3 AS n", SHOW).expect("one");
        assert_eq!(line(&got, 0).points, [(1.0, Some(3.0))]);
        for none in [
            "SELECT 1 AS round, 2 AS l, 3 AS n WHERE false",
            "SELECT 1 AS round, NULL::DOUBLE AS l, 'nan'::DOUBLE AS n",
        ] {
            assert!(why_nothing(&figure(none, SHOW).expect(none)).starts_with("There is"));
        }
        let why = figure(
            "SELECT 1 AS round, i AS l, i AS n FROM range(2) AS r(i)",
            SHOW,
        );
        assert_eq!(
            why.expect_err("twice"),
            "`t` has several rows with the same `round`, and there is one for each round. Add a \
             step that takes the average of them"
        );
    }
}
