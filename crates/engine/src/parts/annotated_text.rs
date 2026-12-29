//! A text with some of its words marked.

use super::figure::{Body, Figure, Series};
use super::marked::{Label, MarkedText, Piece, SCORE, sure};
use super::reading::{Reading, counted};
use super::rows::{Wanted, parts};
use super::{FROM, Group, NO_CLASH, Part, Setting, Takes};
use crate::run::Failure;

pub(super) const PART: Part = Part {
    name: "annotated_text",
    title: "Annotated text",
    group: Group::Other,
    about: "A text with marked words, such as the names, places or complaints that a model found in \
            it. Each row of the result is one mark, with the whole text beside it. A text without \
            marks has one row in which `start` and `end` are empty.",
    settings: &[
        FROM,
        Setting::needed("text", Takes::Column, "the column with the whole text"),
        Setting::needed(
            "start",
            Takes::Numbers,
            "the column with how many letters stand before the mark",
        ),
        Setting::needed(
            "end",
            Takes::Numbers,
            "the column with how many letters there are up to its end, as `text[start:end]` in Python",
        ),
        Setting::free(
            "by",
            Takes::Column,
            "the column with the kind of mark, one colour each",
        ),
        SCORE,
        Setting::free(
            "nth",
            Takes::Whole {
                from: 1,
                to: 1_000_000,
            },
            "which text to show, counted from 1. Without it, the first one",
        ),
    ],
    example: r#"show = { part = "annotated_text", from = "found", text = "comment", start = "start", end = "end", by = "kind" }"#,
    looks: &[&["colours", "names", "legend"]],
    clash: NO_CLASH,
    count,
};

/// So many letters are shown of a text.
const MOST_LETTERS: usize = 10_000;
const MOST_MARKS: usize = 500;

struct Found {
    start: f64,
    end: f64,
    group: Option<usize>,
    score: Option<f64>,
}

fn count(reading: &Reading<'_>) -> Result<Figure, Failure> {
    let text = reading.column("text")?.sql();
    let [start, end] = [reading.numbers("start")?, reading.numbers("end")?];
    let score = match reading.has("score") {
        true => reading.numbers("score")?,
        false => "NULL::DOUBLE".to_owned(),
    };
    let by = reading.has("by").then_some("by");
    let wanted = Wanted { by, ..Wanted::NONE };
    let (group, groups) = parts(reading, wanted)?.group;
    let rows = format!(
        "SELECT CAST({text} AS VARCHAR) AS t, row_number() OVER () AS i, {start} AS a, {end} AS b,
                {group} AS s, {score} AS score FROM {}",
        reading.from()
    );
    // Each text once, where it comes first.
    reading.refuse_large(reading.count(&rows)?)?;
    let texts = format!("SELECT t, min(i) AS i FROM ({rows}) WHERE t IS NOT NULL GROUP BY t");
    let all: u64 = reading.one(&format!("SELECT count(*) FROM ({texts})"), |row| row.get(0))?;
    if all == 0 {
        return Ok(Figure::nothing(
            "There is nothing to show yet, because there is no text.",
        ));
    }
    let nth = reading.whole("nth").unwrap_or(1);
    if nth > all {
        return Err(Failure::new(format!(
            "`nth` is {nth}, and there {} only {}",
            if all == 1 { "is" } else { "are" },
            counted(all, "text", "texts")
        )));
    }
    let own = format!(
        "SELECT t FROM ({texts}) ORDER BY i LIMIT 1 OFFSET {}",
        nth - 1
    );
    let (letters, length): (String, u64) = reading.one(
        &format!("SELECT left(t, {MOST_LETTERS}), length(t) FROM ({own})"),
        |row| Ok((row.get(0)?, row.get(1)?)),
    )?;
    let marks = reading.all(
        &format!(
            "SELECT a, b, s, score FROM ({rows}) 
             WHERE t = ({own}) AND a IS NOT NULL AND b IS NOT NULL
             ORDER BY a, b DESC, i LIMIT {}",
            MOST_MARKS + 1
        ),
        |row| {
            Ok(Found {
                start: row.get(0)?,
                end: row.get(1)?,
                group: row.get::<_, Option<u32>>(2)?.map(|group| group as usize),
                score: row.get(3)?,
            })
        },
    )?;
    // Counted on their own, so that they do not take the place of marks that can be shown.
    let open: u64 = reading.one(
        &format!("SELECT count(*) FROM ({rows}) WHERE t = ({own}) AND (a IS NULL) <> (b IS NULL)"),
        |row| row.get(0),
    )?;
    let letters: Vec<char> = letters.chars().collect();
    let mut left_out = Vec::new();
    if length > letters.len() as u64 {
        left_out.push(format!(
            "only the first {}",
            counted(MOST_LETTERS as u64, "letter", "letters")
        ));
    }
    if open > 0 {
        left_out.push(counted(
            open,
            "mark has no start or no end",
            "marks have no start or no end",
        ));
    }
    let (pieces, shown, missed) = pieces(reading, &letters, length, &marks)?;
    left_out.extend(missed);
    let names = match by {
        Some(_) => groups,
        None => vec!["Marked".to_owned()],
    };
    let kind = match by {
        Some(by) => reading.column(by)?.name.clone(),
        None => String::new(),
    };
    let marked = counted(shown, "mark", "marks");
    Ok(Figure {
        about: match all {
            1 => marked,
            _ => format!(
                "text {nth} of {}, {marked}",
                counted(all, "", "").trim_end()
            ),
        },
        left_out,
        body: Body::Text(MarkedText {
            series: Series::all(&names),
            kind,
            pieces,
        }),
        now: Vec::new(),
    })
}

/// The letters cut at their marks, out of a text with this `length`, how many of these are in it, and why others are not.
fn pieces(
    reading: &Reading<'_>,
    letters: &[char],
    length: u64,
    marks: &[Found],
) -> Result<(Vec<Piece>, u64, Vec<String>), Failure> {
    let words = |from: usize, to: usize| letters[from..to].iter().collect::<String>();
    let (mut pieces, mut at) = (Vec::new(), 0);
    let [mut shown, mut behind, mut outside, mut over, mut without] = [0; 5];
    for mark in marks.iter().take(MOST_MARKS) {
        let Found { start, end, .. } = *mark;
        if start < 0.0 || start >= end || end > length as f64 {
            outside += 1;
            continue;
        }
        if end > letters.len() as f64 {
            behind += 1;
            continue;
        }
        let (start, end) = (start as usize, end as usize);
        let Some(series) = mark.group else {
            without += 1;
            continue;
        };
        if start < at || start == end {
            over += 1;
            continue;
        }
        if start > at {
            pieces.push(Piece {
                text: words(at, start),
                mark: None,
            });
        }
        let said = sure(reading, mark.score)?.into_iter().collect();
        pieces.push(Piece {
            text: words(start, end),
            mark: Some(Label { series, said }),
        });
        (at, shown) = (end, shown + 1);
    }
    if at < letters.len() {
        pieces.push(Piece {
            text: words(at, letters.len()),
            mark: None,
        });
    }
    let mut missed = Vec::new();
    for (count, one, many) in [
        (
            behind,
            "mark is in the letters that are not shown",
            "marks are in the letters that are not shown",
        ),
        (
            outside,
            "mark is outside of the text",
            "marks are outside of the text",
        ),
        (
            over,
            "mark lies over another one and is left out",
            "marks lie over others and are left out",
        ),
        (without, "mark has no kind", "marks have no kind"),
    ] {
        if count > 0 {
            missed.push(counted(count, one, many));
        }
    }
    if marks.len() > MOST_MARKS {
        missed.push(format!("only the first {MOST_MARKS} marks"));
    }
    Ok((pieces, shown, missed))
}

#[cfg(test)]
mod tests {
    use crate::parts::testing::{figure, why_nothing};
    use crate::parts::{Body, Figure, MarkedText, Val};

    fn text(figure: &Figure) -> &MarkedText {
        match &figure.body {
            Body::Text(text) => text,
            other => panic!("{other:?}"),
        }
    }

    /// The marked words with their kinds, and all others with `-`.
    fn read(figure: &Figure) -> Vec<(&str, &str)> {
        let text = text(figure);
        let pieces = text.pieces.iter().map(|piece| {
            let kind = piece
                .mark
                .as_ref()
                .map(|mark| &text.series[mark.series].name[..]);
            (&piece.text[..], kind.unwrap_or("-"))
        });
        pieces.collect()
    }

    const SHOW: &str = "annotated_text, text = \"t\", start = \"a\", end = \"b\", by = \"kind\"";

    fn table(rows: &str) -> String {
        format!("SELECT * FROM (VALUES {rows}) AS v(t, a, b, kind, sure)")
    }

    #[test]
    fn a_text_is_cut_at_its_marks() {
        let sql = table(
            "('A tea at the harbour.', 13, 20, 'Place', 0.88), ('A tea at the harbour.', 2, 5, 'Drink', 0.975),
             ('No marks', NULL, NULL, NULL, NULL), ('Café 5', 0, 4, 'Place', 7.0)",
        );
        let got = figure(&sql, &format!("{SHOW}, score = \"sure\"")).expect("a text");
        assert_eq!(
            read(&got),
            [
                ("A ", "-"),
                ("tea", "Drink"),
                (" at the ", "-"),
                ("harbour", "Place"),
                (".", "-")
            ]
        );
        assert_eq!(got.about, "text 1 of 3, 2 marks");
        let tea = text(&got).pieces[1].mark.as_ref().expect("a mark");
        assert_eq!(tea.said[0].name, "sure");
        assert_eq!(tea.said[0].value, Val::Percent { percent: 97.5 });

        let none = figure(&sql, &format!("{SHOW}, nth = 2")).expect("a text");
        assert_eq!(read(&none), [("No marks", "-")]);
        assert_eq!(none.about, "text 2 of 3, 0 marks");
        // Letters are counted as Python does, and not in bytes. A score above 1 is no share.
        let third = figure(&sql, &format!("{SHOW}, score = \"sure\", nth = 3")).expect("a text");
        assert_eq!(read(&third), [("Café", "Place"), (" 5", "-")]);
        let cafe = text(&third).pieces[0].mark.as_ref().expect("a mark");
        assert_eq!(cafe.said[0].value, Val::Number(7.0));

        let why = figure(&sql, &format!("{SHOW}, nth = 4")).expect_err("only three");
        assert_eq!(why, "`nth` is 4, and there are only 3 texts");
    }

    #[test]
    fn marks_that_do_not_fit_are_said() {
        let sql = table(
            "('One two three', 0, 7, 'x', 1), ('One two three', 4, 7, 'x', 1), ('One two three', 8, 99, 'x', 1),
             ('One two three', -1, 2, 'x', 1), ('One two three', 9, 9, 'x', 1), ('One two three', 8, 13, NULL, 1)",
        );
        let got = figure(&sql, SHOW).expect("a text");
        assert_eq!(read(&got), [("One two", "x"), (" three", "-")]);
        assert_eq!(
            got.left_out,
            [
                "3 marks are outside of the text",
                "1 mark lies over another one and is left out",
                "1 mark has no kind",
            ]
        );
    }

    #[test]
    fn a_long_text_and_no_text() {
        let long = "SELECT repeat('é', 20000) AS t, i * 2 AS a, i * 2 + 1 AS b, 'k' AS kind FROM range(600) AS r(i)";
        let got = figure(long, SHOW).expect("a text");
        let letters = text(&got).pieces.iter().map(|one| one.text.chars().count());
        assert_eq!(letters.sum::<usize>(), 10_000);
        assert_eq!(got.about, "500 marks");
        assert_eq!(
            got.left_out,
            ["only the first 10,000 letters", "only the first 500 marks"]
        );
        let none = figure(&format!("{long} WHERE false"), SHOW).expect("nothing");
        assert!(why_nothing(&none).contains("there is no text"));
        // Without kinds there is one colour.
        let plain = "SELECT 'a b' AS t, 0 AS a, 1 AS b";
        let got = figure(
            plain,
            "annotated_text, text = \"t\", start = \"a\", end = \"b\"",
        )
        .expect("a text");
        assert_eq!(read(&got), [("a", "Marked"), (" b", "-")]);
        assert_eq!(text(&got).kind, "");
    }

    #[test]
    fn a_mark_with_only_one_end_and_one_behind_the_shown_letters_are_said() {
        let sql = table(
            "('One two', 0, NULL, 'x', 1), ('One two', NULL, 3, 'x', 1), ('One two', NULL, NULL, 'x', 1)",
        );
        let got = figure(&sql, SHOW).expect("a text");
        assert_eq!(got.left_out, ["2 marks have no start or no end"]);
        // However many these are, they do not take the place of others.
        let many = "SELECT 'One two' AS t, unnest(repeat([0], 600) || [4]) AS a, 'x' AS kind,
                           CASE WHEN a = 4 THEN 7 END AS b";
        let got = figure(many, SHOW).expect("a text");
        assert_eq!(read(&got), [("One ", "-"), ("two", "x")]);
        assert_eq!(got.left_out, ["600 marks have no start or no end"]);
        let long = "SELECT repeat('é', 20000) AS t, a, a + 5 AS b, 'x' AS kind
                    FROM (VALUES (0), (9998), (15000), (19998)) AS v(a)";
        let got = figure(long, SHOW).expect("a text");
        assert_eq!(
            got.left_out,
            [
                "only the first 10,000 letters",
                "2 marks are in the letters that are not shown",
                "1 mark is outside of the text",
            ]
        );
    }
}
