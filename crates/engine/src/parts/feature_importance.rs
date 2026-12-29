//! What a model looks at, the strongest first.

use super::bar_chart::NOTHING;
use super::figure::{Axis, Body, Chart, Figure, Length, Mark, Reach, Said, Series, Val};
use super::reading::{Reading, counted};
use super::{FROM, Group, Part, Setting, Show, Takes, look};
use crate::approval::visible;
use crate::run::Failure;

pub(super) const PART: Part = Part {
    name: "feature_importance",
    title: "Feature importance",
    group: Group::Model,
    about: "Lying bars for how much each thing counts that a model looks at, the strongest on top. \
            Take it for importances or for the weights of a linear model, of which some are below \
            zero. Of many it shows the first 15.",
    settings: &[
        FROM,
        Setting::needed(
            "by",
            Takes::Column,
            "the column with what the model looks at, one row each",
        ),
        Setting::needed(
            "of",
            Takes::Numbers,
            "the column with how much each one counts",
        ),
        Setting::free(
            "low",
            Takes::Numbers,
            "the column with the lower end of where the number can be",
        ),
        Setting::free("high", Takes::Numbers, "the column with its upper end"),
    ],
    example: r#"show = { part = "feature_importance", from = "weights", by = "feature", of = "weight" }"#,
    looks: &[look::LYING],
    clash,
    count,
};

const MOST: u64 = 15;

fn clash(show: &Show) -> Option<&'static str> {
    let has = |name: &str| show.settings.contains_key(name);
    (has("low") != has("high")).then_some("needs both `low` and `high`")
}

fn count(reading: &Reading<'_>) -> Result<Figure, Failure> {
    let (by, of) = (reading.column("by")?, reading.column("of")?);
    let (low, high) = match reading.has("low") {
        true => (reading.numbers("low")?, reading.numbers("high")?),
        false => ("NULL::DOUBLE".to_owned(), "NULL::DOUBLE".to_owned()),
    };
    let rows = format!(
        "SELECT {} AS w, {} AS n, {low} AS low, {high} AS high FROM {}",
        by.words(),
        reading.numbers("of")?,
        reading.from()
    );
    let there = format!("SELECT * FROM ({rows}) WHERE w IS NOT NULL AND n IS NOT NULL");
    let all: u64 = reading.one(&format!("SELECT count(*) FROM ({rows})"), |row| row.get(0))?;
    reading.refuse_large(all)?;
    let (own, names) = reading.one(
        &format!("SELECT count(*), count(DISTINCT w) FROM ({there})"),
        |row| Ok((row.get::<_, u64>(0)?, row.get::<_, u64>(1)?)),
    )?;
    if own == 0 {
        return Ok(Figure::nothing(NOTHING));
    }
    if own > names {
        return Err(Failure::new(format!(
            "`{}` has several rows with the same `{}`, and there is one bar for each. Add a step \
             that takes the average of them",
            visible(&reading.table().called),
            visible(&by.name),
        )));
    }
    let shown = reading.all(
        &format!("FROM ({there}) ORDER BY abs(n) DESC, w LIMIT {MOST}"),
        |row| {
            let range = row.get::<_, Option<f64>>(2)?.zip(row.get(3)?);
            Ok((row.get::<_, String>(0)?, row.get::<_, f64>(1)?, range))
        },
    )?;
    let said = |value: f64, range: Option<(f64, f64)>| {
        let mut said = vec![Said::number(&of.name, value)];
        said.extend(range.map(|(from, to)| Said {
            name: "From".to_owned(),
            value: Val::Range { from, to },
        }));
        said
    };
    let all_shown = || shown.iter().enumerate();
    let lengths = all_shown().map(|(up, (_, value, range))| Length {
        up,
        value: *value,
        said: said(*value, *range),
    });
    let reaches = all_shown().filter_map(|(up, (_, _, range))| {
        let (from, to) = (*range)?;
        Some(Reach { up, from, to })
    });
    let reaches: Vec<Reach> = reaches.collect();
    let mut marks = vec![Mark::Lengths {
        series: 0,
        lengths: lengths.collect(),
    }];
    if !reaches.is_empty() {
        marks.push(Mark::Reaches { reaches });
    }
    let (first, value, range) = &shown[0];
    let mut now = vec![Said::words("", first)];
    now.extend(said(*value, *range));
    let mut left_out = Vec::new();
    let others = own - shown.len() as u64;
    if others > 0 {
        left_out.push(format!(
            "{} not shown",
            counted(others, "weaker one", "weaker ones")
        ));
    }
    if all > own {
        let empty = counted(all - own, "row", "rows");
        left_out.push(format!("{empty} without a value left out"));
    }
    let words = shown.iter().map(|(name, ..)| name.clone()).collect();
    Ok(Figure {
        about: format!("{} by {}", of.name, by.name),
        left_out,
        body: Body::Chart(Chart {
            marks,
            ..Chart::new(
                Axis::number(None, None),
                Axis::words(words),
                Series::all(std::slice::from_ref(&of.name)),
            )
        }),
        now,
    })
}

#[cfg(test)]
mod tests {
    use crate::parts::testing::{chart, figure, lengths, why_nothing};
    use crate::parts::{Kind, Mark, Reach, Said, Val};

    const SHOW: &str = "feature_importance, by = \"what\", of = \"n\"";

    #[test]
    fn the_strongest_is_on_top_also_below_zero() {
        let sql =
            "FROM (VALUES ('rain', -0.5, -0.6, -0.4), ('warm', 0.9, 0.8, 1), ('day', 0.1, NULL, 1),
                   (NULL, 3, 1, 1), ('none', NULL, 1, 1)) AS t(what, n, low, high)";
        let got = figure(sql, &format!("{SHOW}, low = \"low\", high = \"high\"")).expect("bars");
        let Kind::Words { words } = &chart(&got).up.kind else {
            panic!("no words")
        };
        assert_eq!(words[..], ["warm", "rain", "day"]);
        let values: Vec<f64> = lengths(&got, 0).iter().map(|one| one.value).collect();
        assert_eq!(values, [0.9, -0.5, 0.1]);
        let Mark::Reaches { reaches } = &chart(&got).marks[1] else {
            panic!("no reaches")
        };
        let (from, to) = (-0.6, -0.4);
        assert_eq!(reaches[1..], [Reach { up: 1, from, to }]);
        let ends = Said {
            name: "From".to_owned(),
            value: Val::Range { from, to },
        };
        assert_eq!(lengths(&got, 0)[1].said, [Said::number("n", -0.5), ends]);
        assert_eq!(got.left_out, ["2 rows without a value left out"]);
        assert_eq!(got.now[0], Said::words("", "warm"));
        assert_eq!(figure(sql, SHOW).map(|got| chart(&got).marks.len()), Ok(1));
    }

    #[test]
    fn of_many_only_the_strongest_are_shown() {
        let sql = "SELECT repeat('long ', 60) || i AS what, i AS n FROM range(40) AS r(i)";
        let got = figure(sql, SHOW).expect("bars");
        assert_eq!(lengths(&got, 0).len(), 15);
        assert_eq!(lengths(&got, 0)[0].value, 39.0);
        assert_eq!(got.left_out, ["25 weaker ones not shown"]);
    }

    #[test]
    fn one_none_twice_and_half_a_range() {
        assert_eq!(
            lengths(&figure("SELECT 'a' AS what, 0 AS n", SHOW).expect("one"), 0).len(),
            1
        );
        for none in [
            "SELECT 'a' AS what, 1 AS n WHERE false",
            "SELECT 'a' AS what, NULL::DOUBLE AS n",
        ] {
            assert!(why_nothing(&figure(none, SHOW).expect(none)).starts_with("There is"));
        }
        let why = figure("SELECT 'a' AS what, i AS n FROM range(2) AS r(i)", SHOW);
        let why = why.expect_err("twice");
        assert!(
            why.starts_with("`t` has several rows with the same `what`"),
            "{why}"
        );
        let why = figure(
            "SELECT 'a' AS what, 1 AS n",
            &format!("{SHOW}, low = \"n\""),
        );
        assert_eq!(
            why.expect_err("half"),
            "`feature_importance` needs both `low` and `high`"
        );
    }
}
