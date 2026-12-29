//! A few columns with numbers, each against each other.

use super::correlations::{Numbers, columns, some_of, strongest, together};
use super::figure::{Axis, Body, Chart, Colour, Column, Figure, Mark, Series};
use super::histogram::even_bins;
use super::reading::{Reading, counted};
use super::{FROM, Group, NO_CLASH, Part};
use crate::run::Failure;

pub(super) const PART: Part = Part {
    name: "pair_plot",
    title: "Everything against everything",
    group: Group::Relation,
    about: "The first four columns with numbers, each against each other as points, and how often \
            which numbers come in each. Take it for a first look at a table.",
    settings: &[FROM],
    example: r#"show = { part = "pair_plot", from = "daily" }"#,
    looks: &[&["colours", "names", "format", "opacity"]],
    clash: NO_CLASH,
    count,
};

/// More have too little room on a card.
const MOST: usize = 4;
/// Points in each small chart.
const POINTS: u64 = 300;
const BINS: u64 = 10;

fn count(reading: &Reading<'_>) -> Result<Figure, Failure> {
    let (all, rows) = columns(reading)?;
    let (there, empty): (Vec<&Numbers>, Vec<&Numbers>) =
        all.iter().partition(|column| column.rows > 0);
    if there.is_empty() {
        return Ok(Figure::nothing(
            "There is nothing to draw yet, because no row has a number.",
        ));
    }
    let (shown, more) = there.split_at(there.len().min(MOST));
    let more: Vec<&str> = more.iter().chain(&empty).map(|one| &one.name[..]).collect();
    let mut left_out = Vec::new();
    if !more.is_empty() {
        left_out.push(format!("{} not shown", some_of(&more)));
    }
    let from = reading.from();
    let mut own = Vec::new();
    for column in shown {
        let numbers = format!("SELECT {} AS n FROM {from}", column.sql);
        let numbers = format!("SELECT n FROM ({numbers}) WHERE n IS NOT NULL");
        let ends = (column.least, column.most);
        own.push(Column {
            name: column.name.clone(),
            bins: even_bins(reading, &numbers, ends, column.rows, BINS)?,
        });
    }
    // A row with one number has no place against anything.
    let numbers: Vec<String> = shown
        .iter()
        .enumerate()
        .map(|(i, one)| format!("{} AS c{i}", one.sql))
        .collect();
    let count: Vec<String> = (0..shown.len())
        .map(|i| format!("(c{i} IS NOT NULL)::INTEGER"))
        .collect();
    let points = format!(
        "SELECT * FROM (SELECT {} FROM {from}) WHERE {} > 1",
        numbers.join(", "),
        count.join(" + ")
    );
    let there: u64 = reading.one(&format!("SELECT count(*) FROM ({points})"), |row| {
        row.get(0)
    })?;
    let points = match there > POINTS {
        true => {
            left_out.push(format!(
                "points for {POINTS} of {}",
                counted(there, "row", "rows")
            ));
            format!("FROM ({points}) USING SAMPLE reservoir({POINTS} ROWS) REPEATABLE (1)")
        }
        false => points,
    };
    let points = reading.all(&points, |row| {
        (0..shown.len()).map(|i| row.get(i)).collect()
    })?;
    let found = together(reading, shown, false, rows)?;
    let names: Vec<String> = own.iter().map(|column| column.name.clone()).collect();
    Ok(Figure {
        about: counted(rows, "row", "rows"),
        left_out,
        now: strongest(shown, &found),
        body: Body::Chart(Chart {
            marks: vec![Mark::Pairs {
                series: 0,
                columns: own,
                rows: points,
            }],
            ..Chart::new(
                Axis::words(names.clone()),
                Axis::words(names),
                vec![Series::new("rows", Colour::Blue)],
            )
        }),
    })
}

#[cfg(test)]
mod tests {
    use crate::parts::testing::{chart, figure, why_nothing};
    use crate::parts::{Column, Figure, Mark, Said};

    type Points = Vec<Vec<Option<f64>>>;

    fn pairs(figure: &Figure) -> (&[Column], &Points) {
        match &chart(figure).marks[0] {
            Mark::Pairs { columns, rows, .. } => (columns, rows),
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn each_row_has_its_place_in_every_pair() {
        let sql = "FROM (VALUES (1, 'x', -2, 0.5), (3, 'y', NULL, 1.5), (NULL, 'z', NULL, 9)) AS t(a, w, b, c)";
        let got = figure(sql, "pair_plot").expect("pairs");
        let (columns, points) = pairs(&got);
        let names: Vec<&str> = columns.iter().map(|one| &one.name[..]).collect();
        assert_eq!(names, ["a", "b", "c"]);
        let first = vec![Some(1.0), Some(-2.0), Some(0.5)];
        assert_eq!(*points, [first, vec![Some(3.0), None, Some(1.5)]]);
        assert_eq!(columns[0].bins.len(), 10);
        assert_eq!((columns[0].bins[0].from, columns[0].bins[9].to), (1.0, 3.0));
        assert_eq!(columns[0].bins[9].said, [Said::share("Rows", 1, 2, "all")]);
        assert_eq!(got.now[1], Said::number("c and a", 1.0));
        assert_eq!(got.about, "3 rows");
        assert!(got.left_out.is_empty());
    }

    #[test]
    fn of_many_rows_and_columns_some_are_shown() {
        let sql = "SELECT i AS a, -i AS b, i % 7 AS c, 5 AS d, i AS e, NULL::INTEGER AS f FROM range(9000) AS r(i)";
        let got = figure(sql, "pair_plot").expect("pairs");
        let (columns, points) = pairs(&got);
        assert_eq!((columns.len(), points.len()), (4, 300));
        assert_eq!(
            got.left_out,
            ["`e` and `f` not shown", "points for 300 of 9,000 rows"]
        );
        // All of the same number stand in one bar, and every row counts in the bars.
        assert_eq!(
            columns[3].bins.iter().map(|one| one.value).sum::<f64>(),
            9000.0
        );
        assert_eq!(figure(sql, "pair_plot").expect("again"), got);
    }

    #[test]
    fn little_is_no_mistake() {
        let one = figure("SELECT 1 AS a, 2 AS b", "pair_plot").expect("one");
        assert_eq!(pairs(&one).1.len(), 1);
        assert!(one.now.is_empty());
        for none in [
            "SELECT 1 AS a, 2 AS b WHERE false",
            "SELECT NULL::DOUBLE AS a, 'inf'::DOUBLE AS b",
        ] {
            assert!(why_nothing(&figure(none, "pair_plot").expect(none)).starts_with("There is"));
        }
        let why = figure("SELECT 'x' AS a", "pair_plot").expect_err("words");
        assert_eq!(
            why,
            "`t` has 0 columns with numbers, and this needs at least two"
        );
        let large = "FROM (VALUES (1.7e308, 1), (-1.7e308, 2)) AS t(a, b)";
        assert!(figure(large, "pair_plot").is_ok());
    }
}
