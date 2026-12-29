//! Two numbers for each group with a line between them, such as before and after a change.

use super::bar_chart::NOTHING;
use super::comparing::Move;
use super::figure::{Axis, Body, Chart, Colour, Figure, Mark, Said, Series, Val};
use super::ranking::without_value;
use super::reading::{Reading, counted, share_of};
use super::rows::{TAKE, described, how_many, names, number_in, position};
use super::{FROM, Group, NO_CLASH, Part, Setting, Takes, look};
use crate::approval::visible;
use crate::run::Failure;

pub(super) const PART: Part = Part {
    name: "dumbbell_chart",
    title: "Dumbbell chart",
    group: Group::Compare,
    about: "Two dots for each group with a line between them, orange where it got less. Take it \
            to see who changed how much, such as before and after a new menu.",
    settings: &[
        FROM,
        Setting::needed("by", Takes::Column, "the column with the groups"),
        Setting::needed(
            "before",
            Takes::Numbers,
            "the column with the numbers before",
        ),
        Setting::needed("after", Takes::Numbers, "the column with the numbers after"),
        Setting::free(
            "take",
            TAKE.takes,
            "what to take if several rows have the same name, such as many days of one shop. \
             Without it, each name must have only one row",
        ),
    ],
    example: r#"show = { part = "dumbbell_chart", from = "shops", by = "shop", before = "old_menu", after = "new_menu" }"#,
    looks: &[look::LYING, &["legend"]],
    clash: NO_CLASH,
    count,
};

const MOST: usize = 30;

fn count(reading: &Reading<'_>) -> Result<Figure, Failure> {
    let by = reading.column("by")?;
    let all_names = names(reading, by)?;
    let more = all_names.len().saturating_sub(MOST) as u64;
    let shown: Vec<String> = all_names.iter().map(|(name, _)| name.clone()).collect();
    let shown = &shown[..shown.len().min(MOST)];
    let rows = format!(
        "SELECT {} AS w, {} AS p, {} AS b, {} AS a FROM {}",
        by.words(),
        position(by, shown),
        reading.numbers("before")?,
        reading.numbers("after")?,
        reading.from()
    );
    let there = "w IS NOT NULL AND b IS NOT NULL AND a IS NOT NULL";
    let (all, full): (u64, u64) = reading.one(
        &format!("SELECT count(*), count(*) FILTER ({there}) FROM ({rows})"),
        |row| Ok((row.get(0)?, row.get(1)?)),
    )?;
    reading.refuse_large(all)?;
    let take = reading.show.text("take");
    let [before, after] = ["b", "a"].map(|side| number_in(take.unwrap_or("sum"), side));
    let sql = format!(
        "SELECT p, {before}, {after}, count(*) FROM ({rows}) WHERE {there} AND p IS NOT NULL
         GROUP BY p ORDER BY p"
    );
    let taken = reading.all(&sql, |row| {
        Ok((
            row.get::<_, usize>(0)?,
            row.get::<_, Option<f64>>(1)?,
            row.get::<_, Option<f64>>(2)?,
            row.get::<_, u64>(3)?,
        ))
    })?;
    if take.is_none() && taken.iter().any(|(.., rows)| *rows > 1) {
        return Err(Failure::new(format!(
            "`{}` has several rows with the same `{}`. Say with `take` what to show of them, such \
             as `take = \"sum\"`",
            visible(&reading.table().called),
            visible(&by.name)
        )));
    }
    let mut words = Vec::new();
    let mut moves: Vec<Move> = Vec::new();
    for (place, before, after, rows) in taken {
        let Some((before, after)) = before.zip(after) else {
            continue;
        };
        let mut said = said(before, after);
        if take.is_some_and(|take| take != "sum") {
            said.push(Said::rows("Rows", rows));
        }
        moves.push(Move {
            up: words.len(),
            before,
            after,
            said,
        });
        words.push(shown[place].clone());
    }
    let change = |one: &Move| (one.after / 2.0 - one.before / 2.0).abs();
    let most = moves.iter().max_by(|one, other| {
        // Of two that changed as much, the first one.
        change(one)
            .total_cmp(&change(other))
            .then(other.up.cmp(&one.up))
    });
    let Some(most) = most else {
        return Ok(Figure::nothing(NOTHING));
    };
    let mut now = vec![Said {
        name: words[most.up].clone(),
        value: Val::Range {
            from: most.before,
            to: most.after,
        },
    }];
    now.extend(
        most.said[2..]
            .iter()
            .filter(|one| one.name != "Rows")
            .cloned(),
    );
    let mut left_out = Vec::new();
    if more > 0 {
        left_out.push(match all_names.len() > 1000 {
            true => format!("only {MOST} of {} shown", how_many(all_names.len())),
            false => format!("{} not shown", counted(more, "more", "more")),
        });
    }
    left_out.extend(without_value(all - full));
    let columns = ["before", "after"].map(|setting| reading.column(setting).map(|one| &one.name));
    let [before, after] = columns;
    let what = [before?, after?].map(|column| described(Some(column), take));
    Ok(Figure {
        about: format!("{} and {} by {}", what[0], what[1], by.name),
        left_out,
        now,
        body: Body::Chart(Chart {
            marks: vec![Mark::Moves { moves }],
            ..Chart::new(
                Axis::number(None, None),
                Axis::words(words),
                vec![
                    Series::new("Before", Colour::Grey),
                    Series::new("After", Colour::Blue),
                ],
            )
        }),
    })
}

/// Both values, and how far they are apart.
fn said(before: f64, after: f64) -> Vec<Said> {
    let name = if after < before { "Less" } else { "More" };
    let change = after - before;
    let mut said = vec![Said::number("Before", before), Said::number("After", after)];
    if change.is_finite() {
        said.push(Said::number(name, change.abs()));
    }
    said.extend(share_of(change, before).map(|value| Said {
        name: "In percent".to_owned(),
        value,
    }));
    said
}

#[cfg(test)]
mod tests {
    use crate::parts::testing::{chart, close, expected, figure, numbers, why_nothing};
    use crate::parts::{Figure, Kind, Mark, Move, Said, Val};

    const SHOW: &str = "dumbbell_chart, by = \"shop\", before = \"old\", after = \"new\"";

    fn moves(figure: &Figure) -> (&[String], &[Move]) {
        let Kind::Words { words } = &chart(figure).up.kind else {
            panic!("no words")
        };
        match &chart(figure).marks[0] {
            Mark::Moves { moves } => (words, moves),
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn it_says_how_far_two_are_apart() {
        let sql = "FROM (VALUES ('Harbour', 142, 188), ('Station', 210, 201), ('Market', 100, 163),
                   ('Closed', 5, NULL)) AS t(shop, old, new)";
        let got = figure(sql, SHOW).expect("moves");
        let (names, all) = moves(&got);
        assert_eq!(names, ["Harbour", "Station", "Market"]);
        assert_eq!((all[1].before, all[1].after), (210.0, 201.0));
        assert_eq!(all[1].said[2], Said::number("Less", 9.0));
        assert_eq!(
            got.now,
            [
                Said {
                    name: "Market".to_owned(),
                    value: Val::Range {
                        from: 100.0,
                        to: 163.0
                    }
                },
                Said::number("More", 63.0),
                Said {
                    name: "In percent".to_owned(),
                    value: Val::Percent { percent: 63.0 }
                },
            ]
        );
        assert_eq!(got.about, "old and new by shop");
        assert_eq!(got.left_out, ["1 row without a value left out"]);
    }

    #[test]
    fn several_rows_need_a_word_of_what_to_take() {
        let (sql, says) = expected("groups");
        let sql = format!("SELECT drink AS shop, cups AS old, cups * 2 AS new FROM ({sql})");
        let why = figure(&sql, SHOW).expect_err("several rows");
        assert!(
            why.contains("`t` has several rows with the same `shop`"),
            "{why}"
        );
        let got = figure(&sql, &format!("{SHOW}, take = \"sum\"")).expect("moves");
        let (names, all) = moves(&got);
        for (name, sum) in says["ranked"]
            .as_array()
            .expect("names")
            .iter()
            .zip(numbers(&says["ranked_sums"]))
        {
            let at = names.iter().position(|one| name == one).expect("a name");
            assert!(close(all[at].before, sum) && close(all[at].after, 2.0 * sum));
        }
        for take in ["average", "median", "smallest", "largest"] {
            let got = figure(&sql, &format!("{SHOW}, take = \"{take}\"")).expect(take);
            let one = &moves(&got).1[0];
            assert!(close(one.after, 2.0 * one.before), "{take}");
            assert_eq!(one.said.last().expect("rows").name, "Rows");
        }
    }

    #[test]
    fn there_is_no_percentage_of_nothing_and_many_are_cut() {
        let sql = "FROM (VALUES ('a', 0, 5), ('b', -3, -4)) AS t(shop, old, new)";
        let got = figure(sql, SHOW).expect("moves");
        assert!(moves(&got).1.iter().all(|one| one.said.len() == 3));
        let many = "SELECT 's' || i AS shop, i AS old, 2 * i AS new FROM range(33) AS r(i)";
        let got = figure(many, SHOW).expect("moves");
        assert_eq!(moves(&got).1.len(), 30);
        assert_eq!(got.left_out, ["3 more not shown"]);
        let none = figure("SELECT 'a' AS shop, 1 AS old, NULL::INTEGER AS new", SHOW);
        assert!(why_nothing(&none.expect("nothing")).starts_with("There is nothing"));
    }

    #[test]
    fn what_is_too_large_for_a_number_is_not_said() {
        for (old, new) in [("1e-300", "1e300"), ("-1.7e308", "1.7e308")] {
            let sql = format!("SELECT 'a' AS shop, {old}::DOUBLE AS old, {new}::DOUBLE AS new");
            let got = figure(&sql, SHOW).expect("moves");
            assert!(!format!("{got:?}").contains("inf"), "{got:?}");
        }
    }
}
