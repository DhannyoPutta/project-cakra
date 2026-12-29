//! Two models that name a class, judged on the same rows.

use std::collections::BTreeSet;

use super::confusion_matrix::{Counts, counts, too_many_classes};
use super::figure::{Axis, Body, Chart, Colour, Figure, Length, Mark, Said, Series};
use super::reading::{Reading, counted};
use super::scores::{POSITIVE, positive};
use super::{FROM, Group, NO_CLASH, Part, Setting, Takes};
use crate::run::Failure;

pub(super) const PART: Part = Part {
    name: "model_comparison",
    title: "Model comparison",
    group: Group::Model,
    about: "How often two models are right on the same rows, with precision, recall and F1. Take it \
            to see whether a new model is better than the one before. With more than two classes, \
            each number is the average over all of them.",
    settings: &[
        FROM,
        Setting::needed("truth", Takes::Column, "the column with what is true"),
        Setting::needed(
            "predicted",
            Takes::Column,
            "the column with what the model said",
        ),
        Setting::needed(
            "other",
            Takes::Column,
            "the column with what the model said that it is compared with",
        ),
        POSITIVE,
    ],
    example: r#"show = { part = "model_comparison", from = "guesses", truth = "drink", predicted = "new_guess", other = "old_guess" }"#,
    looks: &[&["colours", "names", "order", "format", "legend"]],
    clash: NO_CLASH,
    count,
};

/// For an average over them. A confusion matrix has less room.
const MOST_CLASSES: u64 = 100;

const WHAT: [&str; 4] = ["Right", "Precision", "Recall", "F1"];

/// So many out of so many, or nothing if it is an average.
type Of = Option<(u64, u64)>;

/// How one model does, in the order of [`WHAT`].
struct Judged([(f64, Of); 4]);

fn count(reading: &Reading<'_>) -> Result<Figure, Failure> {
    let truth = reading.column("truth")?;
    let models = [reading.column("predicted")?, reading.column("other")?];
    let all = format!(
        "SELECT {} AS t, {} AS a, {} AS b FROM {}",
        truth.words(),
        models[0].words(),
        models[1].words(),
        reading.from()
    );
    let own =
        format!("SELECT * FROM ({all}) WHERE t IS NOT NULL AND a IS NOT NULL AND b IS NOT NULL");
    let every: u64 = reading.one(&format!("SELECT count(*) FROM ({all})"), |row| row.get(0))?;
    reading.refuse_large(every)?;
    let (rows, classes) = reading.one(
        &format!(
            "SELECT (SELECT count(*) FROM ({own})),
                    (SELECT count(DISTINCT c) FROM (SELECT unnest([t, a, b]) AS c FROM ({own})))"
        ),
        |row| Ok((row.get::<_, u64>(0)?, row.get::<_, u64>(1)?)),
    )?;
    if rows == 0 {
        return Ok(Figure::nothing(
            "There is nothing to compare yet, because no row has a true class and one of each model.",
        ));
    }
    if classes > MOST_CLASSES {
        let columns = [truth, models[0], models[1]];
        return Err(too_many_classes(&columns, classes, MOST_CLASSES));
    }
    let both = [
        counts(reading, &format!("SELECT t, a AS p FROM ({own})"))?,
        counts(reading, &format!("SELECT t, b AS p FROM ({own})"))?,
    ];
    let classes: BTreeSet<&String> = both
        .iter()
        .flat_map(|counts| counts.keys().flat_map(|(t, p)| [t, p]))
        .collect();
    let classes: Vec<String> = classes.into_iter().cloned().collect();
    let has_one = classes.len() <= 2 || reading.has("positive");
    let wanted = match has_one {
        true => vec![positive(reading, &classes)?],
        false => classes,
    };
    let judged = both.map(|counts| judge(&counts, &wanted, rows));
    let mut marks = Vec::new();
    for (series, (Judged(all), model)) in judged.iter().zip(models).enumerate() {
        let lengths = all.iter().enumerate().map(|(up, &(value, of))| Length {
            up,
            value,
            said: said(&model.name, up, value, of),
        });
        marks.push(Mark::Lengths {
            series,
            lengths: lengths.collect(),
        });
    }
    let [new, old] = judged.map(|Judged(all)| all[0].0);
    let what = match has_one {
        true => format!("`{}` is to be found", wanted[0]),
        false => "the average over all classes".to_owned(),
    };
    let left_out = (every > rows).then(|| {
        let empty = counted(every - rows, "row", "rows");
        format!("{empty} without a value left out")
    });
    Ok(Figure {
        about: format!(
            "{}, {what}, on the same {}",
            truth.name,
            counted(rows, "row", "rows")
        ),
        left_out: left_out.into_iter().collect(),
        body: Body::Chart(Chart {
            marks,
            ..Chart::new(
                Axis::number(Some(0.0), Some(1.0)),
                Axis::words(WHAT.map(str::to_owned).to_vec()),
                vec![
                    Series::new(&models[0].name, Colour::Blue),
                    Series::new(&models[1].name, Colour::Grey),
                ],
            )
        }),
        now: vec![
            Said::words("", "Right"),
            Said::number(&models[0].name, new),
            Said::number(&models[1].name, old),
            Said::number("Difference", new - old),
        ],
    })
}

/// As scikit-learn does it: what cannot be worked out is 0, and an average counts each class the
/// same.
fn judge(counts: &Counts, wanted: &[String], rows: u64) -> Judged {
    let sum = |is_it: &dyn Fn(&String, &String) -> bool| {
        let all = counts.iter().filter(|((t, p), _)| is_it(t, p));
        all.map(|(_, count)| count).sum::<u64>()
    };
    let share = |count: u64, all: u64| match all {
        0 => 0.0,
        _ => count as f64 / all as f64,
    };
    let each = wanted.iter().filter_map(|class| {
        let hits = sum(&|t, p| t == class && p == class);
        let (says, is) = (sum(&|_, p| p == class), sum(&|t, _| t == class));
        // One that only the other model says is no mistake of this one.
        (wanted.len() == 1 || says + is > 0).then(|| {
            [
                (share(hits, says), Some((hits, says))),
                (share(hits, is), Some((hits, is))),
                (share(2 * hits, says + is), None),
            ]
        })
    });
    let each: Vec<[(f64, Of); 3]> = each.collect();
    let of = |i: usize| match &each[..] {
        [only] => only[i],
        _ => {
            let all = each.iter().map(|one| one[i].0).sum::<f64>();
            (all / each.len() as f64, None)
        }
    };
    let right = sum(&|t, p| t == p);
    Judged([
        (share(right, rows), Some((right, rows))),
        of(0),
        of(1),
        of(2),
    ])
}

/// A share always comes with its count, if it is one.
fn said(model: &str, what: usize, value: f64, of: Of) -> Vec<Said> {
    let mut said = vec![Said::number(model, value)];
    if let Some((count, all)) = of {
        said.push(match what {
            0 => Said::share("Right", count, all, "all"),
            1 => Said::share("Right", count, all, "its hits"),
            _ => Said::share("Found", count, all, "all to be found"),
        });
    }
    said
}

#[cfg(test)]
mod tests {
    use crate::parts::testing::{chart, close, expected, figure, lengths, numbers, why_nothing};
    use crate::parts::{Figure, Said, Val};

    const SHOW: &str = "model_comparison, truth = \"t\", predicted = \"a\", other = \"b\"";

    fn values(figure: &Figure, series: usize) -> Vec<f64> {
        lengths(figure, series)
            .iter()
            .map(|one| one.value)
            .collect()
    }

    #[test]
    fn it_says_the_same_as_scikit_learn() {
        let (sql, says) = expected("model_comparison");
        let show = "model_comparison, truth = \"drink\", predicted = \"new\", other = \"old\"";
        for (name, more) in [("all_classes", ""), ("tea", ", positive = \"Tea\"")] {
            let got = figure(&sql, &format!("{show}{more}")).expect(name);
            for series in [0, 1] {
                let theirs = numbers(&says[name][series]);
                let ours = values(&got, series);
                let is_same = ours.iter().zip(&theirs).all(|(a, b)| close(*a, *b));
                assert!(is_same && ours.len() == 4, "{name}: {ours:?} {theirs:?}");
            }
        }
        let got = figure(&sql, show).expect("models");
        assert_eq!(
            got.about,
            "drink, the average over all classes, on the same 400 rows"
        );
        assert_eq!(chart(&got).series[0].name, "new");
    }

    #[test]
    fn a_class_that_only_the_other_one_says_does_not_count() {
        let sql = "FROM (VALUES ('a', 'a', 'a'), ('b', 'b', 'd'), ('c', 'c', 'c')) AS t(t, a, b)";
        let got = figure(sql, SHOW).expect("models");
        assert_eq!(values(&got, 0), [1.0; 4]);
        // It has four classes, and is right about two of them.
        assert_eq!(values(&got, 1)[1..], [0.5; 3]);
    }

    #[test]
    fn a_share_says_out_of_how_many() {
        let sql = "FROM (VALUES ('yes', 'yes', 'no'), ('yes', 'no', 'no'), ('no', 'yes', 'no'),
                   ('no', 'no', 'no'), ('no', NULL, 'no')) AS t(t, a, b)";
        let got = figure(sql, SHOW).expect("models");
        assert_eq!(got.about, "t, `yes` is to be found, on the same 4 rows");
        assert_eq!(got.left_out, ["1 row without a value left out"]);
        assert_eq!(values(&got, 0), [0.5; 4]);
        // The other one never says yes, so none of its hits can be right.
        assert_eq!(values(&got, 1), [0.5, 0.0, 0.0, 0.0]);
        let precision = &lengths(&got, 1)[1].said;
        assert_eq!(
            precision[..],
            [
                Said::number("b", 0.0),
                Said::share("Right", 0, 0, "its hits")
            ]
        );
        assert_eq!(
            lengths(&got, 0)[2].said[1],
            Said::share("Found", 1, 2, "all to be found")
        );
        assert_eq!(got.now[3].value, Val::Number(0.0));
    }

    #[test]
    fn what_is_to_be_found_must_be_clear() {
        let sql = "FROM (VALUES ('cat', 'cat', 'dog'), ('dog', 'dog', 'dog')) AS t(t, a, b)";
        let why = figure(sql, SHOW).expect_err("not clear");
        assert!(
            why.starts_with("say with `positive` which value of `t`"),
            "{why}"
        );
        assert!(figure(sql, &format!("{SHOW}, positive = \"dog\"")).is_ok());
        for none in [
            "SELECT 1 AS t, 1 AS a, 1 AS b WHERE false",
            "SELECT 1 AS t, 1 AS a, NULL::INTEGER AS b",
        ] {
            assert!(why_nothing(&figure(none, SHOW).expect(none)).starts_with("There is"));
        }
        let many = "SELECT i AS t, i AS a, i AS b FROM range(101) AS r(i)";
        let why = figure(many, SHOW).expect_err("too many");
        assert_eq!(
            why,
            "`t`, `a` and `b` have 101 different classes, and there is room for 100. Add a step \
             that puts rare ones together"
        );
        assert!(figure("SELECT 1 AS t, 1 AS a, 0 AS b", SHOW).is_ok());
    }
}
