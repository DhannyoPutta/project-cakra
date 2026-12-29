//! Where a table is empty, from its first row to its last.

use std::cmp::Reverse;

use super::comparing::Band;
use super::figure::{Axis, Body, Chart, Colour, Figure, Mark, Said, Series};
use super::reading::{Reading, counted};
use super::{FROM, Group, NO_CLASH, Part};
use crate::duck::table::Column;
use crate::run::Failure;

pub(super) const PART: Part = Part {
    name: "missing_values",
    title: "Missing values",
    group: Group::Table,
    about: "Which columns are empty and in which rows, from the first row to the last. Take it \
            before a model, to see whether values are missing here and there or for a whole time.",
    settings: &[FROM],
    example: r#"show = { part = "missing_values", from = "visits" }"#,
    looks: &[&["colours", "names", "order", "legend"]],
    clash: NO_CLASH,
    count,
};

const BANDS: u64 = 100;
/// Narrower ones have no room for their names.
const MOST: usize = 10;

/// What pandas takes for missing too: also the result of 0/0.
pub(super) fn is_empty(column: &Column) -> String {
    let name = column.sql();
    match &column.kind[..] {
        "FLOAT" | "DOUBLE" => format!("({name} IS NULL OR isnan({name}))"),
        _ => format!("{name} IS NULL"),
    }
}

fn count(reading: &Reading<'_>) -> Result<Figure, Failure> {
    let columns = &reading.table().columns;
    let each = |columns: &mut dyn Iterator<Item = String>| {
        let each = columns.map(|empty| format!(", count(*) FILTER ({empty})"));
        each.collect::<String>()
    };
    let sql = format!(
        "SELECT count(*){} FROM {}",
        each(&mut columns.iter().map(is_empty)),
        reading.from()
    );
    let counts: Vec<u64> = reading.one(&sql, |row| {
        (0..=columns.len()).map(|i| row.get(i)).collect()
    })?;
    let (all, empty) = (counts[0], &counts[1..]);
    reading.refuse_large(all)?;
    if all == 0 {
        return Ok(Figure::nothing(
            "There is nothing to show yet, because the table has no rows.",
        ));
    }
    // Of many columns, those that miss the most, in the order of the table.
    let mut shown: Vec<usize> = (0..columns.len()).collect();
    shown.sort_by_key(|&at| Reverse(empty[at]));
    let first = shown[0];
    let others = shown.split_off(shown.len().min(MOST));
    shown.sort_unstable();
    let are_full = others.iter().all(|&at| empty[at] == 0);
    let left_out = (!others.is_empty()).then(|| {
        let others = counted(others.len() as u64, "more column", "more columns");
        match are_full {
            true => format!("{others} without anything missing not shown"),
            false => format!("{others}, which miss less, not shown"),
        }
    });

    let rows = shown.iter().enumerate();
    let rows = rows.map(|(i, &at)| format!(", {} AS e{i}", is_empty(&columns[at])));
    let sql = format!(
        "SELECT min(i) + 1, count(*){} FROM (
             SELECT row_number() OVER () - 1 AS i{} FROM {}
         ) GROUP BY i * {bands} // {all} ORDER BY 1",
        each(&mut (0..shown.len()).map(|i| format!("e{i}"))),
        rows.collect::<String>(),
        reading.from(),
        bands = BANDS.min(all),
    );
    let bands = reading.all(&sql, |row| {
        Ok(Band {
            first: row.get(0)?,
            rows: row.get(1)?,
            empty: (0..shown.len())
                .map(|i| row.get(i + 2))
                .collect::<Result<_, _>>()?,
        })
    })?;
    let about = match all {
        ..=BANDS => "each line is a row".to_owned(),
        _ if all.is_multiple_of(BANDS) => format!("each line stands for {} rows", all / BANDS),
        _ => format!(
            "each line stands for about {}",
            counted((all + BANDS / 2) / BANDS, "row", "rows")
        ),
    };
    let now = match empty[first] {
        0 => vec![Said::words("", "Nothing is empty")],
        empty => vec![
            Said::words("", &columns[first].name),
            Said::share("Empty", empty, all, "all"),
        ],
    };
    let names = shown.iter().map(|&at| columns[at].name.clone());
    Ok(Figure {
        about: format!("{about}, from the first to the last"),
        left_out: left_out.into_iter().collect(),
        now,
        body: Body::Chart(Chart {
            marks: vec![Mark::Bands { bands }],
            ..Chart::new(
                Axis::words(names.collect()),
                Axis::words(Vec::new()),
                vec![
                    Series::new("There", Colour::Calm),
                    Series::new("Empty", Colour::Orange),
                ],
            )
        }),
    })
}

#[cfg(test)]
mod tests {
    use crate::parts::testing::{chart, expected, figure, why_nothing};
    use crate::parts::{Band, Figure, Kind, Mark, Said};

    fn bands(figure: &Figure) -> (&[String], &[Band]) {
        let Kind::Words { words } = &chart(figure).across.kind else {
            panic!("no columns")
        };
        match &chart(figure).marks[0] {
            Mark::Bands { bands } => (words, bands),
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn it_finds_the_same_as_pandas() {
        let (sql, says) = expected("profile");
        let got = figure(&sql, "missing_values").expect("bands");
        let (names, all) = bands(&got);
        assert_eq!(names.len(), 3);
        for (at, name) in names.iter().enumerate() {
            let empty: u64 = all.iter().map(|band| band.empty[at]).sum();
            assert_eq!(Some(empty), says["empty"][name].as_u64());
        }
    }

    #[test]
    fn a_band_counts_its_own_rows() {
        let sql = "SELECT i AS a, CASE WHEN i >= 20 THEN i END AS b FROM range(250) AS r(i)";
        let got = figure(sql, "missing_values").expect("bands");
        let (names, all) = bands(&got);
        assert_eq!((names.len(), all.len()), (2, 100));
        assert_eq!(all.iter().map(|band| band.rows).sum::<u64>(), 250);
        assert!(all.iter().all(|band| (2..=3).contains(&band.rows)));
        // The first 8 bands are rows 1 to 20.
        let end = &all[7];
        assert_eq!((end.first + end.rows, &end.empty), (21, &vec![0, end.rows]));
        assert_eq!(all[8].empty, [0, 0]);
        assert_eq!(
            got.about,
            "each line stands for about 3 rows, from the first to the last"
        );
        assert_eq!(
            got.now,
            [Said::words("", "b"), Said::share("Empty", 20, 250, "all")]
        );
        let few = figure("SELECT 1 AS a FROM range(3)", "missing_values").expect("bands");
        assert_eq!(bands(&few).1.len(), 3);
        assert_eq!(few.now, [Said::words("", "Nothing is empty")]);
    }

    #[test]
    fn of_many_columns_those_that_miss_the_most_are_shown() {
        let columns: Vec<String> = (0..20)
            .map(|c| format!("CASE WHEN i >= {c} THEN i END AS c{c}"))
            .collect();
        let sql = format!("SELECT {} FROM range(30) AS r(i)", columns.join(", "));
        let got = figure(&sql, "missing_values").expect("bands");
        let (names, _) = bands(&got);
        assert_eq!((names.len(), &names[0][..]), (10, "c10"));
        assert_eq!(
            got.left_out,
            ["10 more columns, which miss less, not shown"]
        );
        let none = figure("SELECT 1 AS a WHERE false", "missing_values").expect("nothing");
        assert!(why_nothing(&none).contains("no rows"));
        // What is no number is missing too.
        let odd = figure("SELECT 'nan'::DOUBLE AS a", "missing_values").expect("bands");
        assert_eq!(bands(&odd).1[0].empty, [1]);
    }
}
