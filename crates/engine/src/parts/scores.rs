//! What all parts share that judge how sure a model is: which class is to be found, one curve for
//! each model, and what is found from every limit on.

use super::figure::{Colour, Figure};
use super::reading::Reading;
use super::rows::{Parts, Rows, Wanted, how_many, names, parts};
use super::{Setting, Takes};
use crate::approval::visible;
use crate::duck::worker::quote;
use crate::run::Failure;

pub(super) const TRUTH: Setting = Setting::needed(
    "truth",
    Takes::Column,
    "the column with what is true, with two classes",
);
pub(super) const SCORE: Setting = Setting::needed(
    "score",
    Takes::Numbers,
    "the column with how sure the model is, higher for yes",
);
pub(super) const BY: Setting = Setting::free(
    "by",
    Takes::Column,
    "the column with the model, one curve each",
);
pub(super) const POSITIVE: Setting = Setting::free(
    "positive",
    Takes::Text,
    "the class in `truth` that is to be found. It is only needed if that is not clear, as \
     it is with yes and no, true and false, or 1 and 0",
);

/// One colour each. Grey is for guessing.
const COLOURS: [Colour; 4] = [Colour::Blue, Colour::Orange, Colour::Teal, Colour::Purple];

/// Points of one curve. More make no difference in the picture.
const MOST: u64 = 400;

/// These say that something is so, and not what.
const YES: &[&str] = &["true", "yes", "1", "positive"];

const NOTHING: &str =
    "There is nothing to draw yet, because both classes are needed, each with a score.";

/// The rows of every model. Their place is 1 if they are of the class to be found, or else 0.
pub(super) struct Scores {
    pub rows: Rows,
    /// The column with what is true.
    pub truth: String,
    /// What those are called that are to be found.
    pub found: String,
    names: Vec<String>,
}

/// What a model finds from every limit on.
pub(super) struct Steps {
    pub yes: f64,
    pub no: f64,
    /// Under the curve of found against false alarms.
    pub area: f64,
    /// How many of its hits are right, on average over all that it finds.
    pub precision: f64,
    /// The lowest score that counts as yes, and how many it finds then, rightly and wrongly.
    pub limits: Vec<(f64, f64, f64)>,
}

impl Scores {
    pub fn read(reading: &Reading<'_>) -> Result<Option<Self>, Failure> {
        let truth = reading.column("truth")?;
        let classes: Vec<String> = names(reading, truth)?
            .into_iter()
            .map(|(name, _)| name)
            .collect();
        if classes.is_empty() {
            return Ok(None);
        }
        let positive = positive(reading, &classes)?;
        if reading.has("by") {
            refuse_many(reading)?;
        }
        let wanted = Wanted {
            by: reading.has("by").then_some("by"),
            of: Some("score"),
            ..Wanted::NONE
        };
        let mut parts: Parts = parts(reading, wanted)?;
        parts.place.0 = format!("(({}) = {})::INTEGER", truth.words(), quote(&positive));
        let rows = Rows::new(reading, parts)?;
        let mut names = rows.groups.clone();
        if names.is_empty() {
            names.push(reading.column("score")?.name.clone());
        }
        let found = match YES.contains(&&positive.to_lowercase()[..]) {
            true => truth.name.clone(),
            false => positive,
        };
        Ok(Some(Self {
            rows,
            truth: truth.name.clone(),
            found,
            names,
        }))
    }

    /// Each model with its number, its name and its colour.
    pub fn models(&self) -> impl Iterator<Item = (usize, &str, Colour)> {
        let all = self.names.iter().zip(COLOURS).enumerate();
        all.map(|(group, (name, colour))| (group, &name[..], colour))
    }

    /// The rows of one model that have all they need.
    pub fn own(&self, group: usize) -> String {
        format!(
            "SELECT p, n FROM ({}) WHERE s = {group} AND p IS NOT NULL AND n IS NOT NULL",
            self.rows.sql
        )
    }

    /// The rows with the same score belong to one limit, because no limit can tell them apart.
    /// Nothing comes if one of both classes is missing.
    pub fn steps(&self, reading: &Reading<'_>, group: usize) -> Result<Option<Steps>, Failure> {
        let steps = format!(
            "WITH each AS (
                 SELECT n, sum(p) AS y, count(*) - sum(p) AS f FROM ({}) GROUP BY n
             ), steps AS (
                 SELECT n, y, f, sum(y) OVER so_far AS found, sum(f) OVER so_far AS wrong,
                        sum(y) OVER () AS yes, sum(f) OVER () AS no
                 FROM each WINDOW so_far AS (ORDER BY n DESC)
             )",
            self.own(group)
        );
        let ends = reading.all(
            &format!(
                "{steps} SELECT any_value(yes)::DOUBLE, any_value(no)::DOUBLE,
                        sum(f::DOUBLE * (found - y / 2.0)),
                        sum(y::DOUBLE * found / (found + wrong)) FROM steps"
            ),
            |row| {
                let number = |i| row.get::<_, Option<f64>>(i);
                Ok((number(0)?, number(1)?, number(2)?, number(3)?))
            },
        )?;
        let Some(&(Some(yes), Some(no), Some(area), Some(precision))) = ends.first() else {
            return Ok(None);
        };
        if yes == 0.0 || no == 0.0 {
            return Ok(None);
        }
        // Of many limits, the last one of each short part of the way.
        let sql = format!(
            "{steps} SELECT n, found::DOUBLE, wrong::DOUBLE FROM steps
             QUALIFY count(*) OVER () <= {MOST} OR row_number() OVER (
                 PARTITION BY floor((found / {yes:?} + wrong / {no:?}) * {MOST} / 2) ORDER BY n
             ) = 1
             ORDER BY found, wrong"
        );
        let limits = reading.all(&sql, |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)))?;
        Ok(Some(Steps {
            yes,
            no,
            area: area / yes / no,
            precision: precision / yes,
            limits,
        }))
    }
}

/// Nothing is wrong, but there is no score to judge.
pub(super) fn nothing() -> Figure {
    Figure::nothing(NOTHING)
}

/// As it stands beside a curve, and in the line below.
pub(super) fn rounded(share: f64) -> f64 {
    (share * 1000.0).round() / 1000.0
}

/// Elsewhere rare groups become one, but one curve of several models says nothing about any.
fn refuse_many(reading: &Reading<'_>) -> Result<(), Failure> {
    let by = reading.column("by")?;
    let models = names(reading, by)?.len();
    if models <= COLOURS.len() {
        return Ok(());
    }
    Err(Failure::new(format!(
        "`{}` in `{}` has {} different values, and there is room for {} curves. Add a step that \
         keeps those to compare",
        visible(&by.name),
        visible(&reading.table().called),
        how_many(models),
        COLOURS.len()
    )))
}

/// Which class is to be found.
pub(super) fn positive(reading: &Reading<'_>, classes: &[String]) -> Result<String, Failure> {
    let column = &reading.column("truth")?.name;
    if let Some(wanted) = reading.show.text("positive") {
        return match classes.iter().find(|one| *one == wanted) {
            Some(one) => Ok(one.clone()),
            None => Err(Failure::new(format!(
                "`{}` never has the value `{}`, which `positive` names",
                visible(column),
                visible(wanted)
            ))),
        };
    }
    if classes.len() > 2 {
        return Err(Failure::new(format!(
            "`{}` has {} different values. Say with `positive` which one is to be found",
            visible(column),
            classes.len()
        )));
    }
    let is_known = |one: &&String| YES.contains(&&one.to_lowercase()[..]);
    if let Some(one) = classes.iter().find(is_known) {
        return Ok(one.clone());
    }
    // Only the other one ever came.
    let others = ["false", "no", "0", "negative"];
    if let [only] = classes
        && others.contains(&&only.to_lowercase()[..])
    {
        return Ok("yes".to_owned());
    }
    let either: Vec<String> = classes
        .iter()
        .map(|one| format!("`{}`", visible(one)))
        .collect();
    Err(Failure::new(format!(
        "say with `positive` which value of `{}` is to be found: {}",
        visible(column),
        either.join(" or ")
    )))
}
