//! Many numbers of each row at once: an upright scale for each column, and a line for each row.

use super::bar_chart::NOTHING;
use super::correlation_matrix::{Numbers, columns, some_of};
use super::figure::{Axis, Body, Chart, Colour, Figure, Mark, Said, Series};
use super::reading::{Reading, counted};
use super::rows::{Wanted, parts};
use super::{FROM, Group, NO_CLASH, Part, Setting, Takes};
use crate::approval::visible;
use crate::run::Failure;

/// The rows of one group. Each list of numbers has one for each column.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Threads {
    pub series: usize,
    /// Where the scale of each column ends, below and above.
    pub ends: Vec<(f64, f64)>,
    pub middles: Vec<Option<f64>>,
    /// How many rows there are, also those without a line.
    pub rows: u64,
    pub lines: Vec<Vec<Option<f64>>>,
    /// How many rows have a number in each column, which is what its middle is made of.
    pub numbers: Vec<u64>,
}

pub(super) const PART: Part = Part {
    name: "parallel_coordinates",
    title: "Parallel coordinates",
    group: Group::Relation,
    about: "Compares rows by many numbers at once: each column with numbers has a scale of its \
            own, and each row is a line from one to the next. A thick line is the median of a \
            group. Take it to see in which numbers groups differ.",
    settings: &[
        FROM,
        Setting::free(
            "by",
            Takes::Column,
            "the column with the groups, one colour each",
        ),
    ],
    example: r#"show = { part = "parallel_coordinates", from = "coffees", by = "country" }"#,
    looks: &[&["colours", "names", "order", "format", "legend", "height"]],
    clash: NO_CLASH,
    count,
};

/// Of more scales, nobody can read the names on a card.
const MOST: usize = 6;
/// Of more lines, nobody can follow one.
const LINES: u64 = 300;

fn count(reading: &Reading<'_>) -> Result<Figure, Failure> {
    let by = match reading.has("by") {
        true => Some(reading.column("by")?.name.clone()),
        false => None,
    };
    let (mut all, rows) = columns(reading)?;
    // Groups can be numbers too, such as years.
    all.retain(|column| Some(&column.name) != by.as_ref());
    if all.len() < 2 {
        return Err(Failure::new(format!(
            "`{}` has only one column with numbers besides `by`, and this needs at least two",
            visible(&reading.table().called)
        )));
    }
    let (there, empty): (Vec<&Numbers>, Vec<&Numbers>) =
        all.iter().partition(|column| column.rows > 0);
    if there.is_empty() {
        return Ok(Figure::nothing(NOTHING));
    }
    if let [only] = there[..] {
        return Ok(Figure::nothing(format!(
            "There is nothing to compare yet, because only `{}` has numbers in it.",
            visible(&only.name)
        )));
    }
    let (shown, more) = there.split_at(there.len().min(MOST));
    let more: Vec<&str> = more.iter().chain(&empty).map(|one| &one.name[..]).collect();
    let mut left_out = Vec::new();
    if !more.is_empty() {
        left_out.push(format!("{} not shown", some_of(&more)));
    }
    let wanted = Wanted {
        by: by.as_ref().map(|_| "by"),
        ..Wanted::NONE
    };
    let (group, groups) = parts(reading, wanted)?.group;
    let numbers = shown.iter().enumerate();
    let numbers: Vec<String> = numbers
        .map(|(i, one)| format!("{} AS c{i}", one.sql))
        .collect();
    let has_any: Vec<String> = (0..shown.len())
        .map(|i| format!("c{i} IS NOT NULL"))
        .collect();
    let own = format!(
        "SELECT * FROM (SELECT ({group})::UBIGINT AS s, {} FROM {}) WHERE s IS NOT NULL AND ({})",
        numbers.join(", "),
        reading.from(),
        has_any.join(" OR ")
    );
    let there = reading.count(&own)?;
    if there == 0 {
        return Ok(Figure::nothing(NOTHING));
    }
    if there < rows {
        let gone = counted(rows - there, "row", "rows");
        left_out.push(format!("{gone} without a value left out"));
    }
    let names = match groups.is_empty() {
        true => vec!["Rows".to_owned()],
        false => groups,
    };
    let ends: Vec<(f64, f64)> = shown.iter().map(|one| (one.least, one.most)).collect();
    let mut each: Vec<Threads> = (0..names.len())
        .map(|series| Threads {
            series,
            ends: ends.clone(),
            middles: vec![None; shown.len()],
            rows: 0,
            lines: Vec::new(),
            numbers: Vec::new(),
        })
        .collect();
    let of_each = |what: &str| {
        let all = (0..shown.len()).map(|i| format!("{what}(c{i})"));
        all.collect::<Vec<String>>().join(", ")
    };
    let medians = format!(
        "SELECT s, count(*)::UBIGINT, {}, {} FROM ({own}) GROUP BY s",
        of_each("median"),
        of_each("count")
    );
    let read = |row: &duckdb::Row<'_>, from: usize| -> duckdb::Result<Vec<Option<f64>>> {
        (0..shown.len()).map(|i| row.get(from + i)).collect()
    };
    reading.each(&medians, |row| {
        let own = &mut each[row.get::<_, usize>(0)?];
        own.rows = row.get(1)?;
        own.middles = read(row, 2)?;
        let numbers = (0..shown.len()).map(|i| row.get(2 + shown.len() + i));
        own.numbers = numbers.collect::<duckdb::Result<_>>()?;
        Ok(())
    })?;
    let some = match there > LINES {
        true => {
            left_out.push(format!(
                "lines for {LINES} of {}",
                counted(there, "row", "rows")
            ));
            format!("FROM ({own}) USING SAMPLE reservoir({LINES} ROWS) REPEATABLE (1)")
        }
        false => own,
    };
    reading.each(&some, |row| {
        each[row.get::<_, usize>(0)?].lines.push(read(row, 1)?);
        Ok(())
    })?;
    let series = match by {
        Some(_) => Series::all(&names),
        None => vec![Series::new("Rows", Colour::Blue)],
    };
    Ok(Figure {
        about: format!(
            "{}, each on the scale of its column",
            counted(there, "row", "rows")
        ),
        left_out,
        now: most_apart(shown, &each, &names),
        body: Body::Chart(Chart {
            marks: each.into_iter().map(Mark::Threads).collect(),
            ..Chart::new(
                Axis::words(shown.iter().map(|one| one.name.clone()).collect()),
                Axis::number(None, None),
                series,
            )
        }),
    })
}

/// The column where the medians of two groups are farthest apart, as a share of its scale.
fn most_apart(columns: &[&Numbers], groups: &[Threads], names: &[String]) -> Vec<Said> {
    let farthest = columns.iter().enumerate().filter_map(|(i, column)| {
        let half = column.most / 2.0 - column.least / 2.0;
        let own = groups
            .iter()
            .filter_map(|one| Some((one.series, one.middles[i]?)));
        let own: Vec<(usize, f64)> = own.collect();
        let least = own.iter().min_by(|a, b| a.1.total_cmp(&b.1))?;
        let most = own.iter().max_by(|a, b| a.1.total_cmp(&b.1))?;
        let apart = (most.1 / 2.0 - least.1 / 2.0) / half;
        (apart > 0.0).then_some((apart, i, [*most, *least]))
    });
    let Some((_, i, both)) = farthest.reduce(|best, one| if one.0 > best.0 { one } else { best })
    else {
        return Vec::new();
    };
    let differs = Said::words("Differs most", &columns[i].name);
    let both = both.map(|(series, median)| Said::number(&names[series], median));
    [vec![differs], both.to_vec()].concat()
}

#[cfg(test)]
mod tests {
    #[test]
    fn one_filled_column_has_nothing_to_go_on_to() {
        let sql = "SELECT i AS a, NULL::DOUBLE AS b FROM range(5) AS r(i)";
        let got = figure(sql, "parallel_coordinates").expect("nothing to draw");
        assert_eq!(
            why_nothing(&got),
            "There is nothing to compare yet, because only `a` has numbers in it."
        );
    }

    use super::*;
    use crate::parts::Kind;
    use crate::parts::testing::{chart, close, expected, figure, numbers, why_nothing};

    fn threads(figure: &Figure) -> Vec<&Threads> {
        let marks = chart(figure).marks.iter().map(|mark| match mark {
            Mark::Threads(threads) => threads,
            other => panic!("{other:?}"),
        });
        marks.collect()
    }

    #[test]
    fn each_row_is_a_line_over_the_scales_of_its_columns() {
        let sql = "FROM (VALUES ('x', 1, 'w', -2), ('y', 3, 'w', NULL), ('x', 5, 'w', 4), (NULL, 9, 'w', 9), ('y', NULL, 'w', NULL)) AS t(g, a, w, b)";
        let got = figure(sql, "parallel_coordinates, by = \"g\"").expect("lines");
        let Kind::Words { words } = &chart(&got).across.kind else {
            panic!("no words")
        };
        assert_eq!(words, &["a", "b"]);
        let all = threads(&got);
        assert_eq!(
            all[0].lines,
            [[Some(1.0), Some(-2.0)], [Some(5.0), Some(4.0)]]
        );
        assert_eq!(
            (&all[0].middles, all[0].rows),
            (&vec![Some(3.0), Some(1.0)], 2)
        );
        assert_eq!((&all[1].middles, all[1].rows), (&vec![Some(3.0), None], 1));
        assert_eq!(all[0].ends, [(1.0, 9.0), (-2.0, 9.0)]);
        assert_eq!(got.left_out, ["2 rows without a value left out"]);
        assert_eq!(got.about, "3 rows, each on the scale of its column");
        // The medians of `a` are the same, and `b` has only one.
        assert!(got.now.is_empty());
        let alone = figure(sql, "parallel_coordinates").expect("lines");
        assert_eq!((threads(&alone).len(), threads(&alone)[0].rows), (1, 4));
    }

    #[test]
    fn the_medians_are_those_of_pandas() {
        let (sql, says) = expected("parallel_coordinates");
        let got = figure(&sql, "parallel_coordinates, by = \"country\"").expect("lines");
        for (one, name) in threads(&got).iter().zip(["Ethiopia", "Brazil"]) {
            let wanted = numbers(&says["medians"][name]);
            assert!(
                one.middles
                    .iter()
                    .zip(wanted)
                    .all(|(a, b)| close(a.expect("a median"), b))
            );
        }
        assert_eq!(
            got.now[0],
            Said::words("Differs most", says["differs"].as_str().expect("a name"))
        );
        assert_eq!(got.now[1].name, "Ethiopia");
    }

    #[test]
    fn of_much_some_is_shown_and_said() {
        let sql = "SELECT i % 7 AS g, i AS a, -i AS b, 5 AS c, i AS d, i AS e, i AS f, i AS h, NULL::INTEGER AS z FROM range(1000) AS r(i)";
        let got = figure(sql, "parallel_coordinates, by = \"g\"").expect("lines");
        let all = threads(&got);
        assert_eq!((all.len(), all[0].ends.len()), (5, 6));
        assert_eq!(all.iter().map(|one| one.lines.len()).sum::<usize>(), 300);
        assert_eq!(all.iter().map(|one| one.rows).sum::<u64>(), 1000);
        assert_eq!(
            got.left_out,
            ["`h` and `z` not shown", "lines for 300 of 1,000 rows"]
        );
        assert_eq!(
            figure(sql, "parallel_coordinates, by = \"g\"").expect("again"),
            got
        );
    }

    #[test]
    fn little_and_wrong_data_is_said() {
        assert_eq!(
            threads(&figure("SELECT 1 AS a, 2 AS b", "parallel_coordinates").expect("one")).len(),
            1
        );
        for none in [
            "SELECT 1 AS a, 2 AS b WHERE false",
            "SELECT NULL::DOUBLE AS a, 'nan'::DOUBLE AS b",
        ] {
            assert!(
                why_nothing(&figure(none, "parallel_coordinates").expect(none))
                    .starts_with("There is nothing")
            );
        }
        let why =
            figure("SELECT 1 AS a, 2 AS b", "parallel_coordinates, by = \"a\"").expect_err("one");
        assert!(
            why.starts_with("`t` has only one column with numbers besides `by`"),
            "{why}"
        );
        let large = "FROM (VALUES ('x', 1.7e308, 1), ('y', -1.7e308, 2)) AS t(g, a, b)";
        assert!(figure(large, "parallel_coordinates, by = \"g\"").is_ok());
    }

    #[test]
    fn a_median_says_of_how_many_rows_it_is() {
        let sql = "FROM (VALUES ('x', 1, 2), ('x', 3, NULL), ('x', 5, NULL)) AS t(g, a, b)";
        let got = figure(sql, "parallel_coordinates, by = \"g\"").expect("lines");
        assert_eq!(threads(&got)[0].numbers, [3, 1]);
    }
}
