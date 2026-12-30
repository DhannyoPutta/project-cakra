//! How well each row fits its group, to see whether groups that were found are really apart.

use std::collections::BTreeMap;

use super::bar_chart::NOTHING;
use super::correlation_matrix::some_of;
use super::figure::{Axis, Body, Chart, Figure, Mark, Rule, Said, Series};
use super::finding::Fit;
use super::reading::{Reading, counted, listed};
use super::{FROM, Group, NO_CLASH, Part, Setting, Takes};
use crate::approval::visible;
use crate::duck::table::is_number;
use crate::run::Failure;

pub(super) const PART: Part = Part {
    name: "silhouette_plot",
    title: "Silhouette plot",
    group: Group::Model,
    about: "Whether groups that were found, such as with k-means, are really apart. Each row has a \
            thin bar: near 1 it is much closer to its own group than to the next one, near 0 it is \
            between both, and below 0 it is closer to another group. All other columns with \
            numbers say how far two rows are from each other, so give it only the columns that \
            made the groups, brought to one scale. A number such as a visit number would count too.",
    settings: &[
        FROM,
        Setting::needed("by", Takes::Column, "the column with the groups"),
    ],
    example: r#"show = { part = "silhouette_plot", from = "guests", by = "group" }"#,
    looks: &[&["colours", "names", "order", "format", "legend", "opacity"]],
    clash: NO_CLASH,
    count,
};

/// Each row is held against each other one, so twice as many take four times as long.
const MOST_ROWS: u64 = 5_000;
/// That is done in each column. With more columns than this, fewer rows are counted, so that it
/// takes no longer.
const FULL_COLUMNS: u64 = 10;
const MOST_GROUPS: usize = 12;
/// The page has no room for more bars of one group.
const MOST_BARS: usize = 200;
/// Of more columns, the names would hide everything else.
const MOST_COLUMNS: usize = 3;

fn count(reading: &Reading<'_>) -> Result<Figure, Failure> {
    let by = reading.column("by")?;
    let table = reading.table();
    let called = visible(&table.called);
    let own = table.columns.iter();
    let own = own.filter(|column| column.name != by.name && is_number(&column.kind));
    let mut names: Vec<String> = own.map(|column| column.name.clone()).collect();
    if names.is_empty() {
        return Err(Failure::new(format!(
            "`{called}` has no column with numbers besides `{}`, and they say how far two rows are \
             apart",
            visible(&by.name)
        )));
    }
    // One that is empty everywhere would take all rows away.
    let mut empty = Vec::new();
    let each = names.iter().map(|name| table.numbers(name));
    let each = each.map(|sql| Ok(format!("count({})", sql?)));
    let each = each.collect::<Result<Vec<_>, Failure>>()?.join(", ");
    let there: Vec<u64> = reading
        .one(&format!("SELECT {each} FROM {}", reading.from()), |row| {
            (0..names.len()).map(|i| row.get(i)).collect()
        })?;
    let mut there = there.into_iter();
    names.retain(|name| {
        let has_any = there.next().is_some_and(|rows| rows > 0);
        if !has_any {
            empty.push(name.clone());
        }
        has_any
    });
    if names.is_empty() {
        return Ok(Figure::nothing(NOTHING));
    }
    let numbers = names.iter().enumerate();
    let numbers = numbers.map(|(i, name)| Ok(format!("{} AS c{i}", table.numbers(name)?)));
    let numbers: Vec<String> = numbers.collect::<Result<_, Failure>>()?;
    let sql = format!(
        "SELECT {} AS g, {} FROM {}",
        by.words(),
        numbers.join(", "),
        reading.from()
    );
    let is_full: Vec<String> = (0..names.len())
        .map(|i| format!("c{i} IS NOT NULL"))
        .collect();
    let is_full = format!("g IS NOT NULL AND {}", is_full.join(" AND "));
    let (all, full): (u64, u64) = reading.one(
        &format!("SELECT count(*), count(*) FILTER ({is_full}) FROM ({sql})"),
        |row| Ok((row.get(0)?, row.get(1)?)),
    )?;
    reading.refuse_large(all)?;
    if full == 0 {
        return Ok(Figure::nothing(NOTHING));
    }
    let mut left_out = Vec::new();
    if !empty.is_empty() {
        let empty: Vec<&str> = empty.iter().map(|name| &name[..]).collect();
        left_out.push(format!("{} not used, without a number", some_of(&empty)));
    }
    if all > full {
        let empty = counted(all - full, "row", "rows");
        left_out.push(format!("{empty} without a value left out"));
    }
    let full_ones = format!("SELECT * FROM ({sql}) WHERE {is_full}");
    // Asked of all rows, because chance can miss a small group.
    let there: u64 = reading.one(
        &format!("SELECT count(DISTINCT g) FROM ({full_ones})"),
        |row| row.get(0),
    )?;
    if there < 2 {
        return Err(Failure::new(format!(
            "`{}` in `{called}` has only one group, and this holds at least two against each other",
            visible(&by.name)
        )));
    }
    if there == full {
        return Err(Failure::new(format!(
            "each group of `{}` in `{called}` has a single row, so nothing can fit. Choose the \
             column with the groups that were found",
            visible(&by.name)
        )));
    }
    let most = most_rows(names.len() as u64);
    let sql = match full > most {
        true => {
            left_out.push(format!(
                "{} of {} counted, picked by chance{}",
                counted(most, "", "").trim_end(),
                counted(full, "row", "rows"),
                match most < MOST_ROWS {
                    true => ", because of so many columns",
                    false => "",
                }
            ));
            format!(
                "SELECT * FROM ({full_ones}) USING SAMPLE reservoir({most} ROWS) REPEATABLE (1)"
            )
        }
        false => full_ones,
    };
    let rows: Vec<(String, Vec<f64>)> = reading.all(&sql, |row| {
        let numbers = (0..names.len()).map(|i| row.get(i + 1));
        Ok((row.get(0)?, numbers.collect::<duckdb::Result<_>>()?))
    })?;
    let mut groups = fits(rows);
    let single = groups.iter().filter(|(_, fits)| fits.len() == 1).count();
    if groups.len() < 2 || single == groups.len() {
        let counts = counted(most, "row", "rows");
        return Err(Failure::new(format!(
            "`{}` in `{called}` has {}, and {} of the {counts} that were picked by chance. Add a \
             step that takes about as many rows of each group, and not more than that in all",
            visible(&by.name),
            counted(there, "group", "groups"),
            match groups.len() < 2 {
                true => "only one of them is among",
                false => "none of them has two",
            },
        )));
    }
    let missed = there - groups.len() as u64;
    if missed > 0 && groups.len() <= MOST_GROUPS {
        let missed = counted(missed, "small group", "small groups");
        left_out.push(format!("{missed} not among them"));
    }
    let count: usize = groups.iter().map(|(_, fits)| fits.len()).sum();
    let average = groups.iter().flat_map(|(_, fits)| fits).sum::<f64>() / count as f64;
    if single > 0 {
        let groups = counted(single as u64, "group", "groups");
        let have = if single == 1 { "has" } else { "have" };
        let row = if full > most { "row counted" } else { "row" };
        left_out.push(format!("{groups} with a single {row} {have} 0"));
    }
    if groups.len() > MOST_GROUPS {
        left_out.push(super::rows::groups_not_shown(there as usize, MOST_GROUPS));
        groups.sort_by_key(|(_, fits)| std::cmp::Reverse(fits.len()));
        groups.truncate(MOST_GROUPS);
    }
    let average_of = |fits: &[f64]| fits.iter().sum::<f64>() / fits.len() as f64;
    groups.sort_by(|(_, one), (_, other)| average_of(other).total_cmp(&average_of(one)));

    let mut now = vec![Said::number("Average", average)];
    let mut marks = Vec::new();
    for (series, (name, fits)) in groups.iter().enumerate() {
        let name = visible(name);
        let below = fits.iter().filter(|one| **one < 0.0).count() as u64;
        let below = |words: &str| Said::share(words, below, fits.len() as u64, &name);
        if series == groups.len() - 1 {
            now.push(below(&format!("Below 0 in {name}")));
        }
        marks.push(Mark::Fit(Fit {
            series,
            rows: fits.len() as u64,
            average: average_of(fits),
            values: evenly(fits),
            said: vec![
                Said::number("Average", average_of(fits)),
                Said::rows("Rows", fits.len() as u64),
                below("Below 0"),
            ],
        }));
    }
    marks.push(Mark::Rule(Rule {
        is_upright: true,
        at: average,
        name: "Average".to_owned(),
        is_event: false,
    }));
    let measured = match names.len() > MOST_COLUMNS {
        true => counted(names.len() as u64, "column", "columns"),
        false => listed(&names),
    };
    let names: Vec<String> = groups.into_iter().map(|(name, _)| name).collect();
    Ok(Figure {
        about: format!("how well each row fits its group, by {measured}"),
        left_out,
        now,
        body: Body::Chart(Chart {
            marks,
            ..Chart::new(
                Axis::number(None, Some(1.0)),
                Axis::number(None, None),
                Series::all(&names),
            )
        }),
    })
}

fn most_rows(columns: u64) -> u64 {
    match columns > FULL_COLUMNS {
        true => (MOST_ROWS * MOST_ROWS * FULL_COLUMNS / columns).isqrt(),
        false => MOST_ROWS,
    }
}

/// The silhouette of each row, the best one of a group first, as scikit-learn counts it: how much
/// closer the rows of its own group are on average than those of the nearest other one, as a part of
/// the larger of both.
fn fits(rows: Vec<(String, Vec<f64>)>) -> Groups {
    // Only how the distances compare matters, and the square of a very large number is too large.
    let numbers = rows.iter().flat_map(|(_, numbers)| numbers);
    let largest = numbers.fold(0.0_f64, |most, one| most.max(one.abs()));
    let size = if largest > 0.0 { largest } else { 1.0 };
    let mut names: BTreeMap<String, usize> = BTreeMap::new();
    let mut points = Vec::with_capacity(rows.len());
    for (name, numbers) in rows {
        let next = names.len();
        let group = *names.entry(name).or_insert(next);
        let numbers: Vec<f64> = numbers.iter().map(|one| one / size).collect();
        points.push((group, numbers));
    }
    let mut counts = vec![0_u32; names.len()];
    for (group, _) in &points {
        counts[*group] += 1;
    }
    let mut fits = vec![Vec::new(); names.len()];
    let mut far = vec![0.0; names.len()];
    for (own, point) in &points {
        far.fill(0.0);
        for (group, other) in &points {
            let squares = point.iter().zip(other).map(|(a, b)| (a - b) * (a - b));
            far[*group] += squares.sum::<f64>().sqrt();
        }
        // It is not far from itself, and does not count.
        let inside = far[*own] / f64::from((counts[*own] - 1).max(1));
        let others = (0..far.len()).filter(|group| group != own);
        let others = others.map(|group| far[group] / f64::from(counts[group]));
        let outside = others.fold(f64::INFINITY, f64::min);
        let larger = inside.max(outside);
        let is_nothing = counts[*own] == 1 || larger == 0.0 || larger.is_infinite();
        fits[*own].push(if is_nothing {
            0.0
        } else {
            (outside - inside) / larger
        });
    }
    let named = names.into_iter().map(|(name, group)| {
        let mut own = std::mem::take(&mut fits[group]);
        own.sort_by(|one, other| other.total_cmp(one));
        (name, own)
    });
    named.collect()
}

/// Each group with its rows.
type Groups = Vec<(String, Vec<f64>)>;

fn evenly(all: &[f64]) -> Vec<f64> {
    if all.len() <= MOST_BARS {
        return all.to_vec();
    }
    let place = |i: usize| i * (all.len() - 1) / (MOST_BARS - 1);
    (0..MOST_BARS).map(|i| all[place(i)]).collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parts::testing::{chart, close, expected, figure, numbers, why_nothing};

    const SHOW: &str = "silhouette_plot, by = \"g\"";

    fn fits(figure: &Figure) -> Vec<&Fit> {
        let marks = chart(figure).marks.iter();
        let fits = marks.filter_map(|mark| match mark {
            Mark::Fit(fit) => Some(fit),
            _ => None,
        });
        fits.collect()
    }

    fn names(figure: &Figure) -> Vec<&str> {
        let all = &chart(figure).series;
        fits(figure)
            .iter()
            .map(|one| &all[one.series].name[..])
            .collect()
    }

    #[test]
    fn it_is_the_same_as_in_sklearn() {
        let (sql, says) = expected("silhouette_plot");
        let got = figure(&sql, "silhouette_plot, by = \"group\"").expect("groups");
        for (one, name) in fits(&got).iter().zip(names(&got)) {
            let theirs = numbers(&says["groups"][name]);
            assert_eq!(one.values.len(), theirs.len());
            assert!(
                one.values.iter().zip(&theirs).all(|(a, b)| close(*a, *b)),
                "{name}"
            );
            assert!(close(
                one.average,
                theirs.iter().sum::<f64>() / theirs.len() as f64
            ));
        }
        // The best one stands on top.
        assert!(fits(&got).is_sorted_by(|one, other| one.average >= other.average));
        let all = says["all"].as_f64().expect("a number");
        let Mark::Rule(rule) = chart(&got).marks.last().expect("marks") else {
            panic!("no average")
        };
        assert!(rule.is_upright && close(rule.at, all));
        assert_eq!(
            got.about,
            "how well each row fits its group, by spend and visits"
        );
        assert_eq!(got.now[0].name, "Average");
        assert_eq!(got.left_out, ["1 group with a single row has 0"]);
    }

    #[test]
    fn known_distances_give_known_numbers() {
        // 0 and 1 are 1 apart, and 10 and 9 from the other group: (10.5 - 1) / 10.5.
        let sql = "SELECT * FROM (VALUES (1, 0), (1, 1), (2, 10), (2, 11)) AS t(g, n)";
        let got = figure(sql, SHOW).expect("groups");
        assert_eq!(names(&got), ["1", "2"]);
        assert!(close(fits(&got)[0].values[0], 9.5 / 10.5));
        assert!(close(fits(&got)[0].values[1], 8.5 / 9.5));
        // The numbers of the groups say nothing about how far they are apart.
        assert_eq!(got.about, "how well each row fits its group, by n");
        // The size of the numbers changes nothing, however large.
        let large = figure(
            &sql.replace("t(g, n)", "t(g, m)")
                .replace('*', "g, m * 1e307 AS n"),
            SHOW,
        );
        assert!(close(
            fits(&large.expect("groups"))[0].values[0],
            9.5 / 10.5
        ));
        let same = figure("SELECT i % 2 AS g, 5 AS n FROM range(6) AS r(i)", SHOW).expect("groups");
        assert!(
            fits(&same)
                .iter()
                .all(|one| one.values.iter().all(|value| *value == 0.0))
        );
    }

    #[test]
    fn a_row_in_the_wrong_group_is_said() {
        let sql = "SELECT * FROM (VALUES ('a', 0), ('a', 1), ('b', 10), ('b', 11), ('b', 0.5)) AS t(g, n)";
        let got = figure(sql, SHOW).expect("groups");
        let last = fits(&got)[1];
        assert!(last.values[2] < 0.0);
        assert_eq!(last.said[2], Said::share("Below 0", 1, 3, "b"));
        assert_eq!(got.now[1], Said::share("Below 0 in b", 1, 3, "b"));
    }

    /// Each row is held against each other one in each column.
    #[test]
    fn of_more_columns_fewer_rows_are_counted() {
        let columns: Vec<String> = (0..1000)
            .map(|c| format!("i % {} AS c{c}", c + 2))
            .collect();
        let sql = format!(
            "SELECT i % 2 AS g, {} FROM range(2000) AS r(i)",
            columns.join(", ")
        );
        let got = figure(&sql, SHOW).expect("groups");
        assert_eq!(
            got.left_out,
            ["500 of 2,000 rows counted, picked by chance, because of so many columns"]
        );
        assert_eq!(fits(&got).iter().map(|one| one.rows).sum::<u64>(), 500);
    }

    #[test]
    fn without_groups_or_numbers_it_says_what_to_do() {
        let one = figure("SELECT 'a' AS g, i AS n FROM range(9) AS r(i)", SHOW);
        assert!(one.expect_err("one group").contains("only one group"));
        let none = figure("SELECT i % 2 AS g, 'x' AS n FROM range(9) AS r(i)", SHOW);
        assert_eq!(
            none.expect_err("no numbers"),
            "`t` has no column with numbers besides `g`, and they say how far two rows are apart"
        );
        let single = figure("SELECT i AS g, i AS n FROM range(9) AS r(i)", SHOW);
        assert!(single.expect_err("all alone").contains("a single row"));
        let empty = figure("SELECT 'a' AS g, NULL::INTEGER AS n", SHOW).expect("nothing");
        assert_eq!(why_nothing(&empty), NOTHING);
        let some = "SELECT i % 2 AS g, CASE WHEN i > 0 THEN i END AS n FROM range(9) AS r(i)";
        let some = figure(some, SHOW).expect("groups");
        assert_eq!(some.left_out, ["1 row without a value left out"]);
    }

    #[test]
    fn of_very_many_rows_and_groups_some_are_shown() {
        let sql = "SELECT 'g' || (i % 14) AS g, (i % 14) * 10 + i % 100 * 0.01 AS n
                   FROM range(20000) AS r(i)";
        let got = figure(sql, SHOW).expect("groups");
        assert_eq!(fits(&got).len(), 12);
        assert!(
            fits(&got)
                .iter()
                .all(|one| one.values.len() <= 200 && one.average > 0.8)
        );
        assert_eq!(
            got.left_out,
            [
                "5,000 of 20,000 rows counted, picked by chance",
                "2 more groups not shown"
            ]
        );
    }

    /// Which rows are counted is by chance, and a small group can have none of them.
    #[test]
    fn groups_that_chance_missed_are_not_denied() {
        let of = |small: &str| {
            let sql = format!("SELECT {small} AS g, i AS n FROM range(1000000) AS r(i)");
            figure(&sql, SHOW)
        };
        let two = of("CASE WHEN i < 3 THEN 'b' ELSE 'a' END").expect_err("one of them is missing");
        assert!(!two.contains("only one group"), "{two}");
        assert!(two.contains("`g` in `t` has 2 groups"), "{two}");
        let three = of("CASE WHEN i < 3 THEN 'c' WHEN i % 2 = 0 THEN 'a' ELSE 'b' END");
        let three = three.expect("two of them");
        assert_eq!(names(&three).len(), 2);
        assert_eq!(three.left_out[1], "1 small group not among them");
        let pairs = of("i // 2").expect("some are together").left_out.join("; ");
        assert!(
            pairs.contains("with a single row counted have 0"),
            "{pairs}"
        );
        assert!(
            pairs.contains("more than 988 other groups not shown"),
            "{pairs}"
        );
        assert!(of("i").expect_err("all alone").contains("a single row"));
    }

    #[test]
    fn a_column_without_numbers_is_left_out_and_named() {
        let sql = "SELECT * FROM (VALUES (1, 0, NULL::DOUBLE), (1, 1, NULL), (2, 10, NULL), (2, 11, 'nan')) AS t(g, n, note)";
        let got = figure(sql, SHOW).expect("groups");
        assert_eq!(got.left_out, ["`note` not used, without a number"]);
        assert_eq!(got.about, "how well each row fits its group, by n");
        assert!(close(fits(&got)[0].values[0], 9.5 / 10.5));
        let none = "SELECT 1 AS g, NULL::DOUBLE AS n";
        assert_eq!(why_nothing(&figure(none, SHOW).expect("nothing")), NOTHING);
    }
}
