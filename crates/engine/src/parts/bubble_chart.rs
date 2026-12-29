//! Points with a size for a third number.

use super::bar_chart::{NOTHING, series_of};
use super::figure::{Answers, Axis, Body, Bubble, Chart, Figure, Mark, Said, Series};
use super::reading::{Reading, counted};
use super::rows::{Parts, Rows, Wanted, parts};
use super::scatter_plot::{WANTED, name_of};
use super::{FROM, Group, NO_CLASH, Part, Setting, Takes, look};
use crate::approval::visible;
use crate::run::Failure;

pub(super) const PART: Part = Part {
    name: "bubble_chart",
    title: "Bubble chart",
    group: Group::Relation,
    about: "One circle for each row, by two of its numbers, and larger for more of a third one. Take \
            it for a few things that have three numbers each, such as shops. The area is the \
            amount, and not the width.",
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
        Setting::needed(
            "size",
            Takes::Numbers,
            "the column with how large each circle is, not below zero",
        ),
        Setting::free(
            "name",
            Takes::Column,
            "the column that says what each circle is. It stands beside those with room",
        ),
        Setting::free(
            "by",
            Takes::Column,
            "the column with the groups, one colour each",
        ),
    ],
    example: r#"show = { part = "bubble_chart", from = "shops", across = "minutes", of = "cups", size = "guests", name = "shop" }"#,
    looks: &[look::AXES],
    clash: NO_CLASH,
    count,
};

/// More circles only cover each other.
const MOST: u64 = 300;

fn count(reading: &Reading<'_>) -> Result<Figure, Failure> {
    let wanted = Wanted {
        by: reading.has("by").then_some("by"),
        ..WANTED
    };
    let Parts {
        place: (place, across),
        group: (group, groups),
        number,
        ..
    } = parts(reading, wanted)?;
    let size = reading.numbers("size")?;
    let name = match reading.has("name") {
        true => name_of(reading.column("name")?),
        false => "NULL".to_owned(),
    };
    let sql = format!(
        "SELECT {place} AS p, {group} AS s, {number} AS n, {size} AS z, {name} AS w FROM {}",
        reading.from()
    );
    let there = "p IS NOT NULL AND s IS NOT NULL AND n IS NOT NULL AND z IS NOT NULL";
    let (all, own, below) = reading.one(
        &format!(
            "SELECT count(*), count(*) FILTER ({there}), count(*) FILTER (z < 0) FROM ({sql})"
        ),
        |row| Ok((row.get(0)?, row.get::<_, u64>(1)?, row.get(2)?)),
    )?;
    let size = &reading.column("size")?.name;
    if below > 0 {
        return Err(Failure::new(format!(
            "`{}` has {} below zero, and no circle can be smaller than nothing. Show them with \
             `scatter_plot`, or add a step that leaves them out",
            visible(size),
            counted(below, "number", "numbers"),
        )));
    }
    let rows = Rows {
        sql,
        across,
        groups,
        all,
        empty: all - own,
    };
    reading.refuse_large(all)?;
    if rows.is_empty() {
        return Ok(Figure::nothing(NOTHING));
    }
    let of = &reading.column("of")?.name;
    let across = &reading.column("across")?.name;
    // The large ones first, so that small ones lie on them.
    let found = reading.all(
        &format!(
            "SELECT s, p, n, z, coalesce(w, '') FROM ({}) WHERE {there}
             ORDER BY z DESC, p, n, w LIMIT {MOST}",
            rows.sql
        ),
        |row| {
            Ok((
                row.get::<_, usize>(0)?,
                Bubble {
                    at: row.get(1)?,
                    value: row.get(2)?,
                    size: row.get(3)?,
                    name: row.get(4)?,
                },
            ))
        },
    )?;
    let names = series_of(&rows, of);
    let mut now = Vec::new();
    if let Some((group, largest)) = found.first() {
        let name = [&largest.name, rows.groups.get(*group).unwrap_or(of)];
        let name = name.into_iter().find(|name| !name.is_empty());
        now.extend(name.map(|name| Said::words("", name)));
        now.push(Said {
            name: across.clone(),
            value: rows.across.at(largest.at),
        });
        now.push(Said::number(of, largest.value));
        now.push(Said::number(size, largest.size));
    }
    let mut left_out = rows.left_out();
    if own > MOST {
        left_out.push(format!(
            "the largest {MOST} of {} shown",
            counted(own, "row", "rows")
        ));
    }
    let mut each = vec![Vec::new(); names.len()];
    for (group, bubble) in found {
        each[group].push(bubble);
    }
    let marks = each.into_iter().enumerate();
    let marks = marks.map(|(series, bubbles)| Mark::Bubbles {
        series,
        bubbles,
        size: size.clone(),
    });
    Ok(Figure {
        about: format!("{of} by {across}, larger for more {size}"),
        left_out,
        body: Body::Chart(Chart {
            answers: Answers::Nearest,
            marks: marks.collect(),
            ..Chart::new(
                rows.across.named(across),
                Axis::number(None, None),
                Series::all(&names),
            )
        }),
        now,
    })
}

#[cfg(test)]
mod tests {
    use crate::parts::testing::{chart, figure, row, why_nothing};
    use crate::parts::{Bubble, Figure, Mark, Said};

    const SHOW: &str = "bubble_chart, across = \"x\", of = \"y\", size = \"z\"";

    fn bubbles(figure: &Figure, i: usize) -> &[Bubble] {
        match &chart(figure).marks[i] {
            Mark::Bubbles { bubbles, .. } => bubbles,
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn the_largest_comes_first_and_each_has_its_name() {
        let sql =
            "FROM (VALUES (1, -2, 4, 'Ana', 'a'), (2.5, 3, 9, 'Ben', 'b'), (3, 1, 0, 'Cem', 'a'),
                   (4, 1, NULL, 'Dee', 'a')) AS t(x, y, z, who, g)";
        let got = figure(sql, &format!("{SHOW}, name = \"who\"")).expect("bubbles");
        let names: Vec<&str> = bubbles(&got, 0).iter().map(|one| &one.name[..]).collect();
        assert_eq!(names, ["Ben", "Ana", "Cem"]);
        assert_eq!(got.about, "y by x, larger for more z");
        assert_eq!(got.left_out, ["1 row without a value left out"]);
        assert_eq!(
            got.now,
            [
                Said::words("", "Ben"),
                Said::words("x", "2.5"),
                Said::number("y", 3.0),
                Said::number("z", 9.0)
            ]
        );
        let got = figure(sql, &format!("{SHOW}, by = \"g\"")).expect("bubbles");
        assert_eq!(bubbles(&got, 0).len(), 2);
        assert_eq!(got.now[0], Said::words("", "b"));
        // What the circle does not say itself.
        let rest = row(sql, &format!("{SHOW}, name = \"who\""), (1.0, -2.0)).expect("a row");
        assert_eq!(rest, [Said::words("g", "a")]);
    }

    #[test]
    fn no_circle_is_smaller_than_nothing() {
        let sql = "FROM (VALUES (1, 2, -4), (2, 3, 9)) AS t(x, y, z)";
        let why = figure(sql, SHOW).expect_err("below zero");
        assert_eq!(
            why,
            "`z` has 1 number below zero, and no circle can be smaller than nothing. Show them \
             with `scatter_plot`, or add a step that leaves them out"
        );
    }

    #[test]
    fn of_many_the_largest_are_shown() {
        let sql = "SELECT i AS x, i AS y, i AS z FROM range(1000) AS r(i)";
        let got = figure(sql, SHOW).expect("bubbles");
        assert_eq!(bubbles(&got, 0).len(), 300);
        assert_eq!(bubbles(&got, 0)[299].size, 700.0);
        assert_eq!(got.left_out, ["the largest 300 of 1,000 rows shown"]);
    }

    #[test]
    fn one_and_none() {
        let got = figure("SELECT 'Mon' AS x, 2 AS y, 0 AS z", SHOW).expect("one");
        assert_eq!(bubbles(&got, 0)[0].at, 0.0);
        for none in [
            "SELECT 1 AS x, 2 AS y, 3 AS z WHERE false",
            "SELECT 1 AS x, 2 AS y, NULL::DOUBLE AS z",
        ] {
            assert!(why_nothing(&figure(none, SHOW).expect(none)).starts_with("There is nothing"));
        }
    }
}
