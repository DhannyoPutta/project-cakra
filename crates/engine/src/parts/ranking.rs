//! The largest ones first, with their names beside the bars.

use super::bars::NOTHING;
use super::figure::{Axis, Body, Chart, Figure, Length, Mark, Said, Series};
use super::reading::{Reading, counted};
use super::rows::{TAKE, described, number_of};
use super::{FROM, Group, Part, Setting, Show, Takes, look};
use crate::run::Failure;

pub(super) const PART: Part = Part {
    name: "ranking",
    title: "Ranking",
    group: Group::Compare,
    about: "Lying bars with the largest one on top and its number beside it. Take it for what \
            sells most, or for groups with long names. Of many groups it shows the first ones.",
    settings: &[
        FROM,
        Setting::needed("by", Takes::Column, "the column with the groups"),
        Setting::free(
            "of",
            Takes::Numbers,
            "the column with the numbers. Without it, rows are counted",
        ),
        TAKE,
        Setting::free(
            "most",
            Takes::Whole { from: 1, to: 50 },
            "how many groups to show. Without it, 10",
        ),
    ],
    example: r#"show = { part = "ranking", from = "sales", by = "drink", of = "cups" }"#,
    looks: &[look::LYING],
    clash,
    count,
};

const MOST: u64 = 10;

fn clash(show: &Show) -> Option<&'static str> {
    let has = |name: &str| show.settings.contains_key(name);
    (has("take") && !has("of")).then_some("has `take` but no `of`, the column with the numbers")
}

fn count(reading: &Reading<'_>) -> Result<Figure, Failure> {
    let by = reading.column("by")?;
    let number = match reading.has("of") {
        true => reading.numbers("of")?,
        false => "1::DOUBLE".to_owned(),
    };
    let rows = format!(
        "SELECT {} AS w, {number} AS n FROM {}",
        by.words(),
        reading.from()
    );
    let (all, empty) = reading.one(
        &format!("SELECT count(*), count(*) FILTER (w IS NULL OR n IS NULL) FROM ({rows})"),
        |row| Ok((row.get::<_, u64>(0)?, row.get::<_, u64>(1)?)),
    )?;
    reading.refuse_large(all)?;
    let take = reading.word("take");
    let most = reading.whole("most").unwrap_or(MOST);
    let groups = format!(
        "SELECT w, {} AS v, count(*) AS c FROM ({rows}) WHERE w IS NOT NULL AND n IS NOT NULL GROUP BY w",
        number_of(take)
    );
    // All of them together, for the shares. What is below zero has none.
    let (of_all, groups_of_all, least) = reading.one(
        &format!("SELECT sum(v), count(v), min(v) FROM ({groups})"),
        |row| {
            Ok((
                row.get::<_, Option<f64>>(0)?,
                row.get::<_, u64>(1)?,
                row.get::<_, Option<f64>>(2)?,
            ))
        },
    )?;
    let Some(least) = least else {
        return Ok(Figure::nothing(NOTHING));
    };
    let has_shares = take == "sum" && least >= 0.0;
    let whole = of_all.filter(|all| has_shares && all.is_finite());
    let shown = reading.all(
        &format!(
            "SELECT w, v, c FROM ({groups}) WHERE v IS NOT NULL ORDER BY v DESC, w LIMIT {most}"
        ),
        |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, f64>(1)?,
                row.get::<_, u64>(2)?,
            ))
        },
    )?;
    let of = reading
        .has("of")
        .then(|| reading.column("of"))
        .transpose()?;
    let what = described(of.map(|column| &column.name[..]), Some(take));
    let said = |value: f64, rows: u64| match whole {
        Some(all) => vec![Said::part(&what, value, all, "all")],
        None => vec![
            Said::number(&what, value),
            Said::number("Rows", rows as f64),
        ],
    };
    let lengths = shown
        .iter()
        .enumerate()
        .map(|(up, (_, value, rows))| Length {
            up,
            value: *value,
            said: said(*value, *rows),
        });
    let (first, value, first_rows) = &shown[0];
    let mut now = vec![Said::words("", first)];
    now.extend(said(*value, *first_rows));
    let mut left_out = Vec::new();
    let others = groups_of_all - shown.len() as u64;
    if others > 0 {
        left_out.push(format!("{} not shown", counted(others, "more", "more")));
    }
    if empty > 0 {
        left_out.push(format!(
            "{} without a value left out",
            counted(empty, "row", "rows")
        ));
    }
    let names = shown.iter().map(|(name, ..)| name.clone()).collect();
    Ok(Figure {
        about: format!("{what} by {}", by.name),
        left_out,
        body: Body::Chart(Chart {
            marks: vec![Mark::Lengths {
                series: 0,
                lengths: lengths.collect(),
            }],
            ..Chart::new(
                Axis::number(None, None),
                Axis::words(names),
                Series::all(std::slice::from_ref(&what)),
            )
        }),
        now,
    })
}

#[cfg(test)]
mod tests {
    use crate::parts::testing::{chart, close, expected, figure, numbers, why_nothing};
    use crate::parts::{Figure, Kind, Length, Mark, Said};

    fn lengths(figure: &Figure) -> (&[String], &[Length]) {
        let Kind::Words { words } = &chart(figure).up.kind else {
            panic!("no words")
        };
        match &chart(figure).marks[0] {
            Mark::Lengths { lengths, .. } => (words, lengths),
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn it_ranks_the_same_as_pandas() {
        let (sql, says) = expected("groups");
        let got = figure(&sql, "ranking, by = \"drink\", of = \"cups\"").expect("a ranking");
        let (names, lengths) = lengths(&got);
        assert_eq!(serde_json::json!(names), says["ranked"]);
        for (one, other) in lengths.iter().zip(numbers(&says["ranked_sums"])) {
            assert!(close(one.value, other));
        }
    }

    #[test]
    fn the_first_ones_are_shown_and_the_others_counted() {
        let sql = "SELECT 'g' || (i % 12) AS g, i % 12 AS n FROM range(24) AS r(i)";
        let got = figure(sql, "ranking, by = \"g\", of = \"n\"").expect("a ranking");
        let (names, all) = lengths(&got);
        assert_eq!(
            (names.len(), &names[0][..], all[0].value),
            (10, "g11", 22.0)
        );
        // Of all of them, and not only of those that are shown.
        assert_eq!(all[0].said, [Said::part("n", 22.0, 132.0, "all")]);
        assert_eq!(got.left_out, ["2 more not shown"]);
        let got = figure(sql, "ranking, by = \"g\", most = 1").expect("a ranking");
        assert_eq!(lengths(&got).0, ["g0"]);
    }

    #[test]
    fn numbers_below_zero_have_no_share() {
        let sql = "FROM (VALUES ('a', -2), ('b', 1), (NULL, 4), ('c', NULL)) AS t(g, n)";
        let got = figure(sql, "ranking, by = \"g\", of = \"n\"").expect("a ranking");
        let (names, all) = lengths(&got);
        assert_eq!(names, ["b", "a"]);
        assert_eq!(
            all[1].said,
            [Said::number("n", -2.0), Said::number("Rows", 1.0)]
        );
        assert_eq!(got.left_out, ["2 rows without a value left out"]);
        let none = figure("SELECT 1 AS g WHERE false", "ranking, by = \"g\"").expect("nothing");
        assert!(why_nothing(&none).starts_with("There is nothing"));
        let why = figure(sql, "ranking, by = \"g\", take = \"sum\"").expect_err("no numbers");
        assert!(why.contains("has `take` but no `of`"), "{why}");
    }
}
