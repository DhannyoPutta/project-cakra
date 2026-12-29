//! The largest ones first, with their names beside the bars or dots, or in a table.

use super::bar_chart::NOTHING;
use super::figure::{Axis, Body, Chart, Figure, Length, Mark, Said, Series, Val};
use super::reading::{Reading, counted};
use super::rows::{TAKE, described, number_of};
use super::sheet::{Head, Sheet, SheetCell, SheetRow, Shows};
use super::{FROM, Group, Part, Setting, Show, Takes, look};
use crate::run::Failure;

const SETTINGS: &[Setting] = &[
    FROM,
    BY,
    OF,
    TAKE,
    Setting::free(
        "most",
        Takes::Whole { from: 1, to: 50 },
        "how many groups to show. Without it, 10",
    ),
];
pub(super) const BY: Setting = Setting::needed("by", Takes::Column, "the column with the groups");
pub(super) const OF: Setting = Setting::free(
    "of",
    Takes::Numbers,
    "the column with the numbers. Without it, rows are counted",
);

pub(super) const PART: Part = Part {
    name: "horizontal_bar_chart",
    title: "Horizontal bar chart",
    group: Group::Compare,
    about: "Lying bars with the largest one on top and its number beside it. Take it for what \
            sells most, or for groups with long names. Of many groups it shows the first ones.",
    settings: SETTINGS,
    example: r#"show = { part = "horizontal_bar_chart", from = "sales", by = "drink", of = "cups" }"#,
    looks: &[look::LYING],
    clash,
    count: |reading| lying(reading, |series, lengths| Mark::Lengths { series, lengths }),
};

pub(super) const DOTS: Part = Part {
    name: "lollipop_chart",
    title: "Lollipop chart",
    group: Group::Compare,
    about: "The largest one on top, each as a dot at the end of a line. It says the same as \
            `horizontal_bar_chart` with less colour. Take it where many rows of thick bars are too much.",
    settings: SETTINGS,
    example: r#"show = { part = "lollipop_chart", from = "sales", by = "drink", of = "cups" }"#,
    looks: &[look::LYING],
    clash,
    count: |reading| lying(reading, |series, lengths| Mark::Drops { series, lengths }),
};

pub(super) const BAR_TABLE: Part = Part {
    name: "table_with_data_bars",
    title: "Table with data bars",
    group: Group::Table,
    about: "A table with the largest group on top, and a bar beside each number. Take it where \
            people want to read the numbers and still see at once which one is large.",
    settings: SETTINGS,
    example: r#"show = { part = "table_with_data_bars", from = "sales", by = "shop", of = "cups" }"#,
    looks: &[look::TABLE],
    clash,
    count: bar_table,
};

const MOST: u64 = 10;

pub(super) fn clash(show: &Show) -> Option<&'static str> {
    let has = |name: &str| show.settings.contains_key(name);
    (has("take") && !has("of")).then_some("has `take` but no `of`, the column with the numbers")
}

/// The groups by their size.
pub(super) struct Ranked {
    /// Rows with a name `w`, a value `v` and how many rows it is made of `c`.
    sql: String,
    /// The first ones, and how many there are.
    pub shown: Vec<One>,
    pub all: u64,
    pub least: f64,
    /// All of them together, if each is a share of that.
    pub whole: Option<f64>,
    /// What is measured.
    pub what: String,
    pub by: String,
    /// So many rows have no group or no number.
    empty: u64,
}

pub(super) struct One {
    pub name: String,
    pub value: f64,
    pub rows: u64,
}

impl Ranked {
    /// Nothing if no row has all it needs.
    pub fn new(reading: &Reading<'_>, most: u64) -> Result<Option<Self>, Failure> {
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
        // A part without `take` adds up.
        let take = reading.show.text("take").unwrap_or("sum");
        let sql = format!(
            "SELECT w, {} AS v, count(*) AS c FROM ({rows}) WHERE w IS NOT NULL AND n IS NOT NULL \
             GROUP BY w HAVING v IS NOT NULL",
            number_of(take)
        );
        // All of them together, for the shares. What is below zero has none.
        let (whole, all, least) = reading.one(
            &format!("SELECT sum(v), count(v), min(v) FROM ({sql})"),
            |row| {
                Ok((
                    row.get::<_, Option<f64>>(0)?,
                    row.get::<_, u64>(1)?,
                    row.get::<_, Option<f64>>(2)?,
                ))
            },
        )?;
        let Some(least) = least else { return Ok(None) };
        let has_shares = take == "sum" && least >= 0.0;
        let shown = reading.all(
            &format!("SELECT w, v, c FROM ({sql}) ORDER BY v DESC, w LIMIT {most}"),
            |row| {
                Ok(One {
                    name: row.get(0)?,
                    value: row.get(1)?,
                    rows: row.get(2)?,
                })
            },
        )?;
        let of = reading.has("of").then(|| reading.column("of"));
        let of = of.transpose()?.map(|column| &column.name[..]);
        Ok(Some(Self {
            sql,
            shown,
            all,
            least,
            whole: whole.filter(|all| has_shares && all.is_finite()),
            what: described(of, Some(take)),
            by: by.name.clone(),
            empty,
        }))
    }

    /// All after the first `kept` together: their value and their rows.
    pub fn rest(&self, reading: &Reading<'_>, kept: usize) -> Result<(f64, u64), Failure> {
        let sql = format!(
            "SELECT coalesce(sum(v), 0), coalesce(sum(c), 0)::UBIGINT FROM (\
             FROM ({}) ORDER BY v DESC, w OFFSET {kept})",
            self.sql
        );
        reading.one(&sql, |row| Ok((row.get(0)?, row.get(1)?)))
    }

    pub fn about(&self) -> String {
        format!("{} by {}", self.what, self.by)
    }

    pub fn said(&self, value: f64, rows: u64) -> Vec<Said> {
        match self.whole {
            Some(all) => vec![Said::part(&self.what, value, all, "all")],
            None => vec![Said::number(&self.what, value), Said::rows("Rows", rows)],
        }
    }

    /// The largest one, for the line below.
    pub fn now(&self) -> Vec<Said> {
        let first = self.shown.first();
        let said = first.map(|one| {
            let mut now = vec![Said::words("", &one.name)];
            now.extend(self.said(one.value, one.rows));
            now
        });
        said.unwrap_or_default()
    }

    /// `is_all` if every group is there in some way.
    pub fn left_out(&self, is_all: bool) -> Vec<String> {
        let others = self.all - self.shown.len() as u64;
        let mut left_out = Vec::new();
        if others > 0 && !is_all {
            left_out.push(format!("{} not shown", counted(others, "more", "more")));
        }
        left_out.extend(without_value(self.empty));
        left_out
    }
}

/// What to say about rows where something is empty.
pub(super) fn without_value(empty: u64) -> Option<String> {
    let rows = counted(empty, "row", "rows");
    (empty > 0).then(|| format!("{rows} without a value left out"))
}

fn first_ones(reading: &Reading<'_>) -> Result<Option<Ranked>, Failure> {
    Ranked::new(reading, reading.whole("most").unwrap_or(MOST))
}

fn lying(reading: &Reading<'_>, mark: fn(usize, Vec<Length>) -> Mark) -> Result<Figure, Failure> {
    let Some(ranked) = first_ones(reading)? else {
        return Ok(Figure::nothing(NOTHING));
    };
    let lengths = ranked.shown.iter().enumerate().map(|(up, one)| Length {
        up,
        value: one.value,
        said: ranked.said(one.value, one.rows),
    });
    let names = ranked.shown.iter().map(|one| one.name.clone()).collect();
    Ok(Figure {
        about: ranked.about(),
        left_out: ranked.left_out(false),
        now: ranked.now(),
        body: Body::Chart(Chart {
            marks: vec![mark(0, lengths.collect())],
            ..Chart::new(
                Axis::number(None, None),
                Axis::words(names),
                Series::all(std::slice::from_ref(&ranked.what)),
            )
        }),
    })
}

fn bar_table(reading: &Reading<'_>) -> Result<Figure, Failure> {
    let Some(ranked) = first_ones(reading)? else {
        return Ok(Figure::nothing(NOTHING));
    };
    let values = || ranked.shown.iter().map(|one| one.value);
    // Halves, because the whole way can be more than a number can be.
    let (low, high) = (
        values().fold(0.0, f64::min) / 2.0,
        values().fold(0.0, f64::max) / 2.0,
    );
    let place = |value: f64| match high > low {
        true => (value / 2.0 - low) / (high - low),
        false => 0.0,
    };
    let rows = ranked.shown.iter().map(|one| {
        let bar = Shows::Bar {
            from: place(one.value.min(0.0)),
            to: place(one.value.max(0.0)),
        };
        let number = SheetCell::value(Val::Number(one.value));
        let number = number.saying(ranked.said(one.value, one.rows));
        SheetRow::new(&one.name, vec![bar.into(), number])
    });
    Ok(Figure {
        about: ranked.about(),
        left_out: ranked.left_out(false),
        now: ranked.now(),
        body: Body::Table(Sheet {
            heads: vec![
                Head::words(&ranked.by),
                Head::words(""),
                Head::number(&ranked.what),
            ],
            rows: rows.collect(),
        }),
    })
}

#[cfg(test)]
mod tests {
    use crate::parts::sheet::tests::{heads, names, number, sheet};
    use crate::parts::testing::{chart, close, expected, figure, numbers, why_nothing};
    use crate::parts::{Figure, Kind, Length, Mark, Said, Shows};

    fn lengths(figure: &Figure) -> (&[String], &[Length]) {
        let Kind::Words { words } = &chart(figure).up.kind else {
            panic!("no words")
        };
        match &chart(figure).marks[0] {
            Mark::Lengths { lengths, .. } | Mark::Drops { lengths, .. } => (words, lengths),
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn it_ranks_the_same_as_pandas() {
        let (sql, says) = expected("groups");
        let got =
            figure(&sql, "horizontal_bar_chart, by = \"drink\", of = \"cups\"").expect("a ranking");
        let (names, lengths) = lengths(&got);
        assert_eq!(serde_json::json!(names), says["ranked"]);
        for (one, other) in lengths.iter().zip(numbers(&says["ranked_sums"])) {
            assert!(close(one.value, other));
        }
    }

    #[test]
    fn the_first_ones_are_shown_and_the_others_counted() {
        let sql = "SELECT 'g' || (i % 12) AS g, i % 12 AS n FROM range(24) AS r(i)";
        let got = figure(sql, "horizontal_bar_chart, by = \"g\", of = \"n\"").expect("a ranking");
        let (names, all) = lengths(&got);
        assert_eq!(
            (names.len(), &names[0][..], all[0].value),
            (10, "g11", 22.0)
        );
        // Of all of them, and not only of those that are shown.
        assert_eq!(all[0].said, [Said::part("n", 22.0, 132.0, "all")]);
        assert_eq!(got.left_out, ["2 more not shown"]);
        let got = figure(sql, "horizontal_bar_chart, by = \"g\", most = 1").expect("a ranking");
        assert_eq!(lengths(&got).0, ["g0"]);
    }

    #[test]
    fn numbers_below_zero_have_no_share() {
        let sql = "FROM (VALUES ('a', -2), ('b', 1), (NULL, 4), ('c', NULL)) AS t(g, n)";
        let got = figure(sql, "horizontal_bar_chart, by = \"g\", of = \"n\"").expect("a ranking");
        let (names, all) = lengths(&got);
        assert_eq!(names, ["b", "a"]);
        assert_eq!(
            all[1].said,
            [Said::number("n", -2.0), Said::rows("Rows", 1)]
        );
        assert_eq!(got.left_out, ["2 rows without a value left out"]);
        let none = figure(
            "SELECT 1 AS g WHERE false",
            "horizontal_bar_chart, by = \"g\"",
        )
        .expect("nothing");
        assert!(why_nothing(&none).starts_with("There is nothing"));
        let why = figure(sql, "horizontal_bar_chart, by = \"g\", take = \"sum\"")
            .expect_err("no numbers");
        assert!(why.contains("has `take` but no `of`"), "{why}");
    }

    #[test]
    fn dots_and_the_table_say_the_same_as_the_bars() {
        let (sql, says) = expected("groups");
        let settings = "by = \"drink\", of = \"cups\", take = \"average\"";
        let bars = figure(&sql, &format!("horizontal_bar_chart, {settings}")).expect("a ranking");
        let dots = figure(&sql, &format!("lollipop_chart, {settings}")).expect("dots");
        assert_eq!(lengths(&bars), lengths(&dots));
        assert!(matches!(chart(&dots).marks[0], Mark::Drops { .. }));
        let table = figure(&sql, &format!("table_with_data_bars, {settings}")).expect("a table");
        assert_eq!((&table.now, &table.about), (&bars.now, &bars.about));
        let table = sheet(&table);
        assert_eq!(heads(table), ["drink", "", "average cups"]);
        assert_eq!(names(table), lengths(&bars).0);
        for (row, bar) in table.rows.iter().zip(lengths(&bars).1) {
            assert_eq!(number(&row.cells[1]), Some(bar.value));
            assert_eq!(row.cells[1].said, bar.said);
        }
        let average = numbers(&says["average"][&table.rows[0].name]);
        assert_eq!(average.len(), 4);
    }

    #[test]
    fn a_bar_in_a_table_begins_at_nothing() {
        let bars = |sql: &str| -> Vec<(f64, f64)> {
            let got = figure(sql, "table_with_data_bars, by = \"g\", of = \"n\"").expect("a table");
            let rows = sheet(&got).rows.iter();
            let bars = rows.map(|row| match row.cells[0].shows {
                Shows::Bar { from, to } => (from, to),
                ref other => panic!("{other:?}"),
            });
            bars.collect()
        };
        let sql = "FROM (VALUES ('a', 30), ('b', 15), ('c', 0)) AS t(g, n)";
        assert_eq!(bars(sql), [(0.0, 1.0), (0.0, 0.5), (0.0, 0.0)]);
        let sql = "FROM (VALUES ('a', 30), ('b', -10)) AS t(g, n)";
        assert_eq!(bars(sql), [(0.25, 1.0), (0.0, 0.25)]);
        assert_eq!(bars("SELECT 'a' AS g, 0 AS n"), [(0.0, 0.0)]);
        let most = "FROM (VALUES ('a', 1.7e308), ('b', -1.7e308)) AS t(g, n)";
        assert_eq!(bars(most), [(0.5, 1.0), (0.0, 0.5)]);
        let none = "SELECT NULL::INTEGER AS g, 1 AS n";
        let none = figure(none, "table_with_data_bars, by = \"g\", of = \"n\"").expect("nothing");
        assert!(why_nothing(&none).starts_with("There is nothing"));
    }
}
