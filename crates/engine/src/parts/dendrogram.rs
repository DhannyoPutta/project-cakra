//! Which rows are alike, as a tree that joins the most alike ones first.
//!
//! These are the joins of `scipy.cluster.hierarchy.linkage(z, "ward")`, where `z` has each column
//! divided by its spread, so that metres count as much as euros.

use super::correlation_matrix::{Numbers, any_columns, some_of};
use super::figure::{Axis, Body, Chart, Colour, Figure, Mark, Said, Series, Val};
use super::reading::{Reading, counted};
use super::{FROM, Group, NO_CLASH, Part, Setting, Takes};
use crate::approval::visible;
use crate::run::Failure;

/// Two branches that meet.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Join {
    pub name: String,
    pub branches: [Branch; 2],
    /// How far apart they are.
    pub at: f64,
    /// Grey where it joins two groups.
    pub colour: Colour,
    pub said: Vec<Said>,
}

/// It begins at a row, or in the middle of the join before.
#[derive(Debug, Clone, Copy, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Branch {
    /// Between the places of its first and its last word.
    pub up: f64,
    pub from: f64,
    pub colour: Colour,
}

pub(super) const PART: Part = Part {
    name: "dendrogram",
    title: "Dendrogram",
    group: Group::Relation,
    about: "Which things are alike, and which groups they make: a tree that joins the most alike \
            rows first (Ward's method). The farther to the left two of them meet, the more they \
            differ. It goes by all columns with numbers, and each counts the same.",
    settings: &[
        FROM,
        Setting::needed("by", Takes::Column, "the column that says what each row is"),
        Setting::free(
            "groups",
            Takes::Whole { from: 2, to: 12 },
            "into how many groups to cut it, one colour each. Without it, it stays whole",
        ),
    ],
    example: r#"show = { part = "dendrogram", from = "beans", by = "bean", groups = 3 }"#,
    looks: &[&["names", "format", "legend", "grid"]],
    clash: NO_CLASH,
    count,
};

/// Without some of the rows, others would join. So more of them are refused.
const MOST: usize = 50;
/// Names in the box beside the pointer.
const FEW: usize = 5;
/// Grey is for what joins groups.
const COLOURS: [Colour; 4] = [Colour::Blue, Colour::Orange, Colour::Teal, Colour::Purple];

fn count(reading: &Reading<'_>) -> Result<Figure, Failure> {
    let table = visible(&reading.table().called);
    let by = reading.column("by")?;
    let mut own = Vec::new();
    let mut unused = Vec::new();
    let (all, rows) = columns_but(reading, &by.name)?;
    for column in all {
        // Of one value, nothing differs.
        match column.least < column.most {
            true => own.push(column),
            false => unused.push(column),
        }
    }
    let numbers: Vec<String> = own.iter().map(|one| one.sql.clone()).collect();
    let is_there: Vec<String> = own
        .iter()
        .map(|one| format!("{} IS NOT NULL", one.sql))
        .collect();
    if own.is_empty() {
        return Ok(Figure::nothing(match rows {
            0 => "There is nothing to compare yet, because the table has no rows.",
            _ => {
                "There is nothing to compare, because no column with numbers has two different values."
            }
        }));
    }
    let name = by.words();
    let from = format!(
        "SELECT {name}, {} FROM {} WHERE {name} IS NOT NULL AND {}",
        numbers.join(", "),
        reading.from(),
        is_there.join(" AND ")
    );
    let there = reading.count(&from)?;
    if there > MOST as u64 {
        return Err(Failure::new(format!(
            "`{table}` has {}, and there is room for {MOST}. Add a step that takes the average of \
             each kind, or fewer rows",
            counted(there, "row", "rows")
        )));
    }
    if there < 2 {
        return Ok(Figure::nothing(
            "There is nothing to compare yet, because fewer than two rows have a name and all numbers.",
        ));
    }
    let groups = reading.whole("groups").map(|groups| groups as usize);
    if let Some(groups) = groups.filter(|groups| *groups > there as usize) {
        return Err(Failure::new(format!(
            "`groups` is {groups}, and `{table}` has only {} to put into them",
            counted(there, "row", "rows")
        )));
    }
    let mut left_out = Vec::new();
    if there < rows {
        let gone = counted(rows - there, "row", "rows");
        left_out.push(format!("{gone} without a value left out"));
    }
    if !unused.is_empty() {
        let names: Vec<&str> = unused.iter().map(|one| &one.name[..]).collect();
        left_out.push(format!("{} not used, with one value only", some_of(&names)));
    }
    let read = reading.all(&from, |row| {
        let numbers = (0..own.len())
            .map(|i| row.get(i + 1))
            .collect::<Result<Vec<f64>, _>>()?;
        Ok((row.get::<_, String>(0)?, numbers))
    })?;
    let (names, numbers): (Vec<String>, Vec<Vec<f64>>) = read.into_iter().unzip();
    let used = own.len() as u64;
    let steps = joined(&evened(&numbers));
    Ok(Figure {
        about: format!(
            "how much each {} differs, in {}",
            by.name,
            counted(used, "column", "columns")
        ),
        left_out,
        ..drawn(&names, &steps, groups)
    })
}

/// The columns with numbers without the one that names the rows, which can be numbers too.
fn columns_but(reading: &Reading<'_>, name: &str) -> Result<(Vec<Numbers>, u64), Failure> {
    let (mut all, rows) = any_columns(reading)?;
    all.retain(|column| column.name != name);
    if all.is_empty() {
        return Err(Failure::new(format!(
            "`{}` has no column with numbers besides `{}`, and they say how far two rows are apart",
            visible(&reading.table().called),
            visible(name)
        )));
    }
    Ok((all, rows))
}

/// Each column with an average of 0 and a spread of 1.
fn evened(rows: &[Vec<f64>]) -> Vec<Vec<f64>> {
    let mut all = rows.to_vec();
    let count = rows.len() as f64;
    for i in 0..rows.first().map_or(0, Vec::len) {
        // Divided first, because no square may be too large for a number.
        let largest = rows
            .iter()
            .fold(0.0, |most: f64, row| most.max(row[i].abs()));
        let own: Vec<f64> = rows
            .iter()
            .map(|row| row[i] / largest.max(f64::MIN_POSITIVE))
            .collect();
        let average = own.iter().sum::<f64>() / count;
        let spread = own
            .iter()
            .map(|one| (one - average) * (one - average))
            .sum::<f64>()
            / count;
        for (row, one) in all.iter_mut().zip(own) {
            // Rows that are left out can have had the only other value.
            row[i] = match spread > 0.0 {
                true => (one - average) / spread.sqrt(),
                false => 0.0,
            };
        }
    }
    all
}

/// Two that become one. Rows count from 0, and each step makes the next number after them.
struct Step {
    one: usize,
    other: usize,
    at: f64,
    rows: usize,
}

/// Always the two that are the least apart, by the formula of Ward.
fn joined(rows: &[Vec<f64>]) -> Vec<Step> {
    let apart = |one: &[f64], other: &[f64]| {
        let squares = one.iter().zip(other).map(|(a, b)| (a - b) * (a - b));
        squares.sum::<f64>().sqrt()
    };
    // The number, how many rows it has, and how far it is from each of the others.
    let mut left: Vec<(usize, usize)> = (0..rows.len()).map(|i| (i, 1)).collect();
    let mut far: Vec<Vec<f64>> = rows
        .iter()
        .map(|one| rows.iter().map(|other| apart(one, other)).collect())
        .collect();
    let mut steps = Vec::new();
    while left.len() > 1 {
        let pairs = (0..left.len()).flat_map(|i| (i + 1..left.len()).map(move |j| (i, j)));
        let least = pairs.reduce(|best, one| {
            if far[one.0][one.1] < far[best.0][best.1] {
                one
            } else {
                best
            }
        });
        let (i, j) = least.expect("there are two");
        let ((one, a), (other, b)) = (left[i], left[j]);
        let at = far[i][j];
        for k in (0..left.len()).filter(|k| *k != i && *k != j) {
            let own = left[k].1 as f64;
            let (a, b) = (a as f64, b as f64);
            let square = ((a + own) * far[i][k] * far[i][k] + (b + own) * far[j][k] * far[j][k]
                - own * at * at)
                / (a + b + own);
            let next = square.max(0.0).sqrt();
            far[i][k] = next;
            far[k][i] = next;
        }
        steps.push(Step {
            one: one.min(other),
            other: one.max(other),
            at,
            rows: a + b,
        });
        left[i] = (rows.len() + steps.len() - 1, a + b);
        left.remove(j);
        far.remove(j);
        far.iter_mut().for_each(|row| {
            row.remove(j);
        });
    }
    steps
}

fn drawn(names: &[String], steps: &[Step], groups: Option<usize>) -> Figure {
    let rows = names.len();
    // The rows of each number, from top to bottom.
    let mut own: Vec<Vec<usize>> = (0..rows).map(|i| vec![i]).collect();
    for step in steps {
        own.push([own[step.one].clone(), own[step.other].clone()].concat());
    }
    let order = &own[own.len() - 1];
    let mut place = vec![0; rows];
    for (at, row) in order.iter().enumerate() {
        place[*row] = at;
    }
    // Without the last joins, there are as many groups as somebody wants.
    let kept = groups.map_or(steps.len(), |groups| rows - groups);
    let mut colours = vec![groups.map_or(Colour::Blue, |_| Colour::Grey); own.len()];
    let mut tops: Vec<usize> = (0..rows + kept).collect();
    tops.retain(|one| {
        !steps[..kept]
            .iter()
            .any(|step| step.one == *one || step.other == *one)
    });
    tops.sort_by_key(|one| place[own[*one][0]]);
    for (i, top) in tops.iter().enumerate() {
        let mut inside = vec![*top];
        while let Some(one) = inside.pop() {
            colours[one] = COLOURS[i % COLOURS.len()];
            if one >= rows {
                inside.extend([steps[one - rows].one, steps[one - rows].other]);
            }
        }
    }
    let mut ups: Vec<f64> = place.iter().map(|at| *at as f64).collect();
    let mut joins = Vec::new();
    for (i, step) in steps.iter().enumerate() {
        let branch = |one: usize| Branch {
            up: ups[one],
            from: if one < rows {
                0.0
            } else {
                steps[one - rows].at
            },
            colour: colours[one],
        };
        let mut both = [step.one, step.other];
        both.sort_by_key(|one| place[own[*one][0]]);
        let branches = both.map(branch);
        ups.push((branches[0].up + branches[1].up) / 2.0);
        joins.push(Join {
            name: match step.rows {
                2 => format!("{} and {}", names[both[0]], names[both[1]]),
                many => format!("{many} together"),
            },
            branches,
            at: step.at,
            colour: colours[rows + i],
            said: said(names, &own[rows + i], step),
        });
    }
    // Between the last join inside of a group and the first one of two groups.
    let cut = groups.map(|groups| {
        (
            groups,
            steps[kept].at,
            if kept == 0 { 0.0 } else { steps[kept - 1].at },
        )
    });
    let mut marks = vec![Mark::Joins { series: 0, joins }];
    if let Some((groups, above, below)) = cut.filter(|(_, above, below)| above > below) {
        marks.push(Mark::Rule(super::Rule {
            is_upright: true,
            at: (above + below) / 2.0,
            name: format!("Where it is cut into {groups} groups"),
            is_event: false,
        }));
    }
    let first = &steps[0];
    Figure {
        about: String::new(),
        left_out: Vec::new(),
        now: vec![
            Said::words(
                "Most alike",
                &format!("{} and {}", names[first.one], names[first.other]),
            ),
            Said::number("Apart", first.at),
        ],
        body: Body::Chart(Chart {
            marks,
            ..Chart::new(
                Axis::number(Some(0.0), None),
                Axis::words(order.iter().map(|row| names[*row].clone()).collect()),
                Series::all(&["Apart".to_owned()]),
            )
        }),
    }
}

fn said(names: &[String], rows: &[usize], step: &Step) -> Vec<Said> {
    let mut said = vec![Said::number("Apart", step.at)];
    if rows.len() > 2 {
        let first: Vec<&str> = rows.iter().take(FEW).map(|row| &names[*row][..]).collect();
        let more = rows.len() - first.len();
        let mut words = first.join(", ");
        if more > 0 {
            words = format!("{words} and {more} more");
        }
        said.push(Said {
            name: "These".to_owned(),
            value: Val::Words(words),
        });
    }
    said
}

#[cfg(test)]
mod tests {
    #[test]
    fn one_column_with_numbers_is_enough_whatever_names_the_rows() {
        for name in ["i", "'r' || i"] {
            let sql = format!("SELECT {name} AS name, i * i AS n FROM range(4) AS r(i)");
            let got = figure(&sql, "dendrogram, by = \"name\"").expect(name);
            assert_eq!(got.about, "how much each name differs, in 1 column");
        }
        for name in ["i", "'r' || i"] {
            let sql = format!("SELECT {name} AS name, 'x' AS n FROM range(4) AS r(i)");
            let why = figure(&sql, "dendrogram, by = \"name\"").expect_err(name);
            assert_eq!(
                why,
                "`t` has no column with numbers besides `name`, and they say how far two rows are apart"
            );
        }
    }

    use super::*;
    use crate::parts::Kind;
    use crate::parts::testing::{chart, close, expected, figure, numbers, why_nothing};

    const SHOW: &str = "dendrogram, by = \"bean\"";

    fn joins(figure: &Figure) -> &[Join] {
        match &chart(figure).marks[0] {
            Mark::Joins { joins, .. } => joins,
            other => panic!("{other:?}"),
        }
    }

    fn words(figure: &Figure) -> &[String] {
        match &chart(figure).up.kind {
            Kind::Words { words } => words,
            other => panic!("{other:?}"),
        }
    }

    /// `linkage(zscore(v), "ward")`, `dendrogram(...)["ivl"]` and `fcluster(..., "maxclust")`.
    #[test]
    fn the_joins_and_groups_are_those_of_scipy() {
        let (sql, says) = expected("dendrogram");
        let got = figure(&sql, &format!("{SHOW}, groups = 3")).expect("a tree");
        let at: Vec<f64> = joins(&got).iter().map(|one| one.at).collect();
        assert!(
            at.iter()
                .zip(numbers(&says["at"]))
                .all(|(one, other)| close(*one, other)),
            "{at:?}"
        );
        let order: Vec<&str> = says["order"]
            .as_array()
            .expect("names")
            .iter()
            .filter_map(|one| one.as_str())
            .collect();
        assert_eq!(words(&got), order);
        // The colour of each row is that of the branch that begins there.
        let colour_of = |name: &str| {
            let place = order.iter().position(|one| *one == name).expect("a row") as f64;
            let mut branches = joins(&got).iter().flat_map(|one| one.branches);
            branches
                .find(|one| one.from == 0.0 && one.up == place)
                .expect("a branch")
                .colour
        };
        for group in says["groups"].as_array().expect("groups") {
            let own: Vec<Colour> = group
                .as_array()
                .expect("rows")
                .iter()
                .map(|one| colour_of(one.as_str().expect("a name")))
                .collect();
            assert!(own.windows(2).all(|two| two[0] == two[1]), "{own:?}");
        }
        let colours = joins(&got).iter().map(|one| one.colour);
        assert_eq!(colours.filter(|one| *one == Colour::Grey).count(), 2);
        let Mark::Rule(rule) = &chart(&got).marks[1] else {
            panic!("no cut")
        };
        assert!(rule.at < at[at.len() - 2] && rule.at > at[at.len() - 3]);
    }

    #[test]
    fn two_rows_meet_as_far_apart_as_they_are() {
        // Each column is -1 and 1 once it is even, so the way is √(2² + 2²).
        let sql = "FROM (VALUES ('a', 1, 100, 7), ('b', 3, 500, 7), ('c', NULL, 1, 7)) AS t(bean, x, y, z)";
        let got = figure(sql, SHOW).expect("a tree");
        assert!(close(joins(&got)[0].at, 8_f64.sqrt()));
        assert_eq!(joins(&got)[0].name, "a and b");
        assert_eq!(
            got.left_out,
            [
                "1 row without a value left out",
                "`z` not used, with one value only"
            ]
        );
        assert_eq!(got.about, "how much each bean differs, in 2 columns");
        assert_eq!(chart(&got).marks.len(), 1);
        assert_eq!(got.now[0], Said::words("Most alike", "a and b"));
        // Each row is a group of its own.
        let apart = figure(sql, &format!("{SHOW}, groups = 2")).expect("a tree");
        assert_eq!(
            joins(&apart)[0].branches.map(|one| one.colour),
            [Colour::Blue, Colour::Orange]
        );
    }

    #[test]
    fn little_and_much_data_is_said() {
        for (sql, says) in [
            ("SELECT 'a' AS bean, 1 AS x, 2 AS y WHERE false", "no rows"),
            (
                "SELECT 'a' AS bean, 1 AS x, 2 AS y",
                "no column with numbers has two",
            ),
            (
                "FROM (VALUES ('a', 1, 2), (NULL, 2, 3)) AS t(bean, x, y)",
                "fewer than two rows",
            ),
        ] {
            let got = figure(sql, SHOW).expect(sql);
            assert!(why_nothing(&got).contains(says), "{}", why_nothing(&got));
        }
        let many = "SELECT i AS bean, i AS x, i * i AS y FROM range(51) AS r(i)";
        let why = figure(many, SHOW).expect_err("too many");
        assert!(
            why.starts_with("`t` has 51 rows, and there is room for 50"),
            "{why}"
        );
        let few = "SELECT i AS bean, i AS x, i * i AS y FROM range(3) AS r(i)";
        let why = figure(few, &format!("{SHOW}, groups = 4")).expect_err("too few");
        assert_eq!(
            why,
            "`groups` is 4, and `t` has only 3 rows to put into them"
        );
        // The same rows are 0 apart, and between them there is no cut.
        let same = "SELECT 'a' AS bean, (i // 4)::INTEGER AS x, 1.7e308 * (i // 4) AS y FROM range(5) AS r(i)";
        let got = figure(same, &format!("{SHOW}, groups = 3")).expect("a tree");
        assert_eq!(joins(&got)[0].at, 0.0);
        assert_eq!(chart(&got).marks.len(), 1);
        let long = "SELECT repeat('w', 3000) || i AS bean, i AS x, -i AS y FROM range(9) AS r(i)";
        let got = figure(long, SHOW).expect("a tree");
        assert!(joins(&got).iter().all(|one| one.at.is_finite()));
    }
}
