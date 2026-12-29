//! Puts the rows of a table into places and groups, and takes one number of each.

use super::figure::{Axis, Kind};
use super::reading::{Reading, counted};
use super::{Setting, Takes};
use crate::approval::visible;
use crate::duck::draw::{Across, MOST_WORDS};
use crate::duck::table::Column;
use crate::duck::worker::quote;
use crate::run::Failure;

/// In milliseconds, as places in time are.
pub(super) const DAY: f64 = 86_400_000.0;
/// There are so many colours that everybody can tell apart. More groups become one.
const MOST_GROUPS: usize = 5;
/// Of more names than this, nobody needs the exact number.
const MOST_NAMES: usize = 1000;

pub(super) const TAKE: Setting = Setting::free(
    "take",
    Takes::OneOf {
        words: &["sum", "average", "median", "smallest", "largest"],
    },
    "what to take of the numbers that belong together. Without it, their sum",
);

/// For a part that shows single rows too.
pub(super) const TAKE_IF_MANY: Setting = Setting::free(
    "take",
    TAKE.takes,
    "what to take if several rows have the same place, such as many sales on one day. Without it, \
     each place must have only one row",
);

/// Which columns to read, each by the setting that names it.
#[derive(Clone, Copy)]
pub(super) struct Wanted<'a> {
    pub across: Option<&'a str>,
    /// Groups with a colour each.
    pub by: Option<&'a str>,
    /// Without it, rows are counted.
    pub of: Option<&'a str>,
    pub scale: Scale,
    pub most_places: u64,
}

/// What stays on a scale from left to right. Everything else gets a place for each name.
#[derive(Clone, Copy, PartialEq)]
pub(super) enum Scale {
    None,
    Time,
    TimeAndNumbers,
}

/// Rows with a place `p`, a group `s`, a number `n` and a name `w`.
pub(super) struct Rows {
    /// All of them, also those where something is empty.
    pub sql: String,
    pub across: Axis,
    pub groups: Vec<String>,
    pub all: u64,
    /// So many have no place, no group or no number.
    pub empty: u64,
}

/// One place of one group.
#[derive(Debug, Clone, PartialEq)]
pub(super) struct Taken {
    pub place: f64,
    pub group: usize,
    pub value: Option<f64>,
    /// How many rows it is made of.
    pub rows: u64,
}

/// Expressions of SQL for each part of a row.
pub(super) struct Parts {
    pub place: (String, Axis),
    pub group: (String, Vec<String>),
    pub number: String,
    /// What each row is, for the pointer.
    pub name: String,
}

pub(super) fn rows(reading: &Reading<'_>, wanted: Wanted<'_>) -> Result<Rows, Failure> {
    Rows::new(reading, parts(reading, wanted)?)
}

pub(super) fn parts(reading: &Reading<'_>, wanted: Wanted<'_>) -> Result<Parts, Failure> {
    Ok(Parts {
        number: match wanted.of {
            Some(of) => reading.numbers(of)?,
            None => "1::DOUBLE".to_owned(),
        },
        place: match wanted.across {
            Some(across) => place_of(reading, reading.column(across)?, wanted)?,
            None => ("0::DOUBLE".to_owned(), Axis::words(Vec::new())),
        },
        group: match wanted.by {
            Some(by) => group_of(reading, reading.column(by)?)?,
            None => ("0".to_owned(), Vec::new()),
        },
        name: "NULL".to_owned(),
    })
}

fn place_of(
    reading: &Reading<'_>,
    column: &Column,
    wanted: Wanted<'_>,
) -> Result<(String, Axis), Failure> {
    let kind = column.across();
    let is_time = matches!(kind, Across::Day | Across::Time);
    let is_on_scale = match wanted.scale {
        Scale::None => false,
        Scale::Time => is_time,
        Scale::TimeAndNumbers => kind != Across::Word,
    };
    if is_on_scale {
        let axis = match is_time {
            true => Axis {
                kind: Kind::Time {
                    is_day: kind == Across::Day,
                },
                name: None,
            },
            false => Axis::number(None, None).named(&column.name),
        };
        return Ok((number_or_nothing(column), axis));
    }
    let names = names(reading, column)?;
    let most = wanted.most_places;
    if names.len() as u64 > most {
        return Err(too_many(reading, column, names.len(), most));
    }
    let names: Vec<String> = names.into_iter().map(|(name, _)| name).collect();
    let place = format!("{}::DOUBLE", position(column, &names));
    Ok((place, Axis::words(names)))
}

/// The column that a setting names, if it has days or times.
pub(super) fn time_column<'a>(
    reading: &'a Reading<'_>,
    setting: &str,
) -> Result<&'a Column, Failure> {
    let column = reading.column(setting)?;
    match column.across() {
        Across::Day | Across::Time => Ok(column),
        _ => Err(Failure::new(format!(
            "`{}` in `{}` has no days or times",
            visible(&column.name),
            visible(&reading.table().called)
        ))),
    }
}

/// Where a value of a time or a number stands, or nothing.
pub(super) fn number_or_nothing(column: &Column) -> String {
    let (at, is_there) = column.place();
    format!("CASE WHEN {is_there} THEN {at} END")
}

/// Rare groups become one, because nobody can tell twenty colours apart.
fn group_of(reading: &Reading<'_>, column: &Column) -> Result<(String, Vec<String>), Failure> {
    let all = names(reading, column)?;
    if all.len() <= MOST_GROUPS {
        let all: Vec<String> = all.into_iter().map(|(name, _)| name).collect();
        return Ok((position(column, &all), all));
    }
    let mut kept = largest(reading, column, &all, MOST_GROUPS - 1)?;
    let group = format!(
        "CASE WHEN {} IS NOT NULL THEN coalesce({}, {}) END",
        column.words(),
        position(column, &kept),
        kept.len()
    );
    kept.push(match all.len() > MOST_NAMES {
        true => "all others".to_owned(),
        false => format!("{} others", all.len() - kept.len()),
    });
    Ok((group, kept))
}

/// Which of the names it is, from 0, or nothing.
pub(super) fn position(column: &Column, names: &[String]) -> String {
    let names: Vec<String> = names.iter().map(|name| quote(name)).collect();
    let words = column.words();
    format!(
        "(list_position([{}]::VARCHAR[], {words}) - 1)",
        names.join(", ")
    )
}

/// Those with the most rows, in the order of `all`, which is what `names` gave. Of names with as
/// many rows, the first ones are taken.
pub(super) fn largest(
    reading: &Reading<'_>,
    column: &Column,
    all: &[(String, u64)],
    most: usize,
) -> Result<Vec<String>, Failure> {
    if all.len() > MOST_NAMES {
        // The largest one can be among those that `names` did not look at.
        let sql = format!(
            "SELECT w, c FROM ({} ORDER BY c DESC, o, w LIMIT {most}) ORDER BY o, w",
            each_name(reading, column)
        );
        return reading.all(&sql, |row| row.get(0));
    }
    let mut by_size: Vec<&(String, u64)> = all.iter().collect();
    by_size.sort_by_key(|(_, rows)| std::cmp::Reverse(*rows));
    by_size.truncate(most);
    let kept = all.iter().filter(|one| by_size.contains(one));
    Ok(kept.map(|(name, _)| name.clone()).collect())
}

/// Each different name `w`, with its rows `c` and its place `o` among the others.
fn each_name(reading: &Reading<'_>, column: &Column) -> String {
    let order = match column.across() {
        Across::Word => "min(i)",
        _ => "min(v)",
    };
    format!(
        "SELECT w, count(*) AS c, {order} AS o FROM (
             SELECT {} AS w, {} AS v, row_number() OVER () AS i FROM {}
         ) WHERE w IS NOT NULL GROUP BY w",
        column.words(),
        column.sql(),
        reading.from()
    )
}

/// The different names in a column, each with its rows. Numbers and days go by their size,
/// weekdays and months as in a calendar, and all others as they come in the table.
pub(super) fn names(reading: &Reading<'_>, column: &Column) -> Result<Vec<(String, u64)>, Failure> {
    let mut names = reading.all(
        &format!(
            "SELECT w, c FROM ({}) ORDER BY o, w LIMIT {MOST_NAMES} + 1",
            each_name(reading, column)
        ),
        |row| Ok((row.get::<_, String>(0)?, row.get(1)?)),
    )?;
    if let Some(places) = in_calendar(names.iter().map(|(name, _)| &name[..])) {
        let mut all: Vec<_> = places.into_iter().zip(names).collect();
        all.sort_by_key(|(place, _)| *place);
        names = all.into_iter().map(|(_, name)| name).collect();
    }
    Ok(names)
}

/// Where each one is in a week or a year, if all of them are days or months, also in short.
fn in_calendar<'a>(names: impl Iterator<Item = &'a str> + Clone) -> Option<Vec<usize>> {
    const DAYS: &[&str] = &[
        "monday",
        "tuesday",
        "wednesday",
        "thursday",
        "friday",
        "saturday",
        "sunday",
    ];
    const MONTHS: &[&str] = &[
        "january",
        "february",
        "march",
        "april",
        "may",
        "june",
        "july",
        "august",
        "september",
        "october",
        "november",
        "december",
    ];
    [DAYS, MONTHS].into_iter().find_map(|calendar| {
        let place = |name: &str| {
            let name = name.trim().trim_end_matches('.').to_lowercase();
            let is_it = |full: &&str| name.len() >= 3 && full.starts_with(&name);
            calendar.iter().position(is_it)
        };
        names.clone().map(place).collect()
    })
}

pub(super) fn too_many(reading: &Reading<'_>, column: &Column, names: usize, most: u64) -> Failure {
    Failure::new(format!(
        "`{}` in `{}` has {} different values, and there is room for {most}. Add a step that \
         puts rare ones together",
        visible(&column.name),
        visible(&reading.table().called),
        how_many(names),
    ))
}

/// `names` looks no further than this.
pub(super) fn how_many(names: usize) -> String {
    match names > MOST_NAMES {
        true => format!("more than {MOST_NAMES}"),
        false => names.to_string(),
    }
}

/// What to say if only some of the groups are shown.
pub(super) fn groups_not_shown(all: usize, shown: usize) -> String {
    let more = counted((all - shown) as u64, "more group", "more groups");
    match all > MOST_NAMES {
        true => format!(
            "more than {} not shown",
            counted((MOST_NAMES - shown) as u64, "", "other groups")
        ),
        false => format!("{more} not shown"),
    }
}

impl Wanted<'_> {
    pub const NONE: Self = Self {
        across: None,
        by: None,
        of: None,
        scale: Scale::None,
        most_places: MOST_WORDS,
    };
}

impl Rows {
    pub fn new(reading: &Reading<'_>, parts: Parts) -> Result<Self, Failure> {
        let (place, across) = parts.place;
        let (group, groups) = parts.group;
        let sql = format!(
            "SELECT {place} AS p, {group} AS s, {} AS n, {} AS w FROM {}",
            parts.number,
            parts.name,
            reading.from()
        );
        let count = format!(
            "SELECT count(*), count(*) FILTER (p IS NULL OR s IS NULL OR n IS NULL) FROM ({sql})"
        );
        let (all, empty) = reading.one(&count, |row| Ok((row.get(0)?, row.get(1)?)))?;
        reading.refuse_large(all)?;
        Ok(Self {
            sql,
            across,
            groups,
            all,
            empty,
        })
    }

    pub fn left_out(&self) -> Vec<String> {
        let empty = counted(self.empty, "row", "rows");
        let all = (self.empty > 0).then(|| format!("{empty} without a value left out"));
        all.into_iter().collect()
    }

    /// What there is to say if no row has all it needs.
    pub fn is_empty(&self) -> bool {
        self.all == self.empty
    }

    /// The rows with a place and a group. Those without a number are there, because a day
    /// without one is a gap.
    pub fn placed(&self) -> String {
        format!(
            "SELECT * FROM ({}) WHERE p IS NOT NULL AND s IS NOT NULL",
            self.sql
        )
    }

    /// One number for each place of each group, from left to right.
    pub fn taken(&self, reading: &Reading<'_>, take: &str) -> Result<Vec<Taken>, Failure> {
        let sql = format!(
            "SELECT p, s, {}, count(n) FROM ({}) GROUP BY p, s ORDER BY s, p",
            number_of(take),
            self.placed()
        );
        reading.all(&sql, |row| {
            Ok(Taken {
                place: row.get(0)?,
                group: row.get(1)?,
                value: row.get(2)?,
                rows: row.get(3)?,
            })
        })
    }

    /// Refuses several rows at one place, if nobody said what to take of them.
    pub fn refuse_twice(&self, reading: &Reading<'_>, across: &str) -> Result<(), Failure> {
        let last = self.groups.len().saturating_sub(1);
        let (is_twice, is_twice_before): (bool, bool) = reading.one(
            &format!(
                "SELECT count(*) > count(DISTINCT (s, p)),
                        count(*) FILTER (s < {last}) > count(DISTINCT (s, p)) FILTER (s < {last})
                 FROM ({})",
                self.placed()
            ),
            |row| Ok((row.get(0)?, row.get(1)?)),
        )?;
        if !is_twice {
            return Ok(());
        }
        let across = visible(&reading.column(across)?.name);
        let table = visible(&reading.table().called);
        let help = "Say with `take` what to show of them, such as `take = \"sum\"`";
        // The last group can be made of several, and then its rows meet though they are fine.
        if !is_twice_before && self.groups.len() == MOST_GROUPS && reading.has("by") {
            let by = reading.column("by")?;
            if names(reading, by)?.len() > MOST_GROUPS {
                return Err(Failure::new(format!(
                    "`{}` in `{table}` has more values than there are colours, so the rare ones \
                     become one, with several rows at the same `{across}`. {help}",
                    visible(&by.name)
                )));
            }
        }
        Err(Failure::new(format!(
            "`{table}` has several rows with the same `{across}`. {help}"
        )))
    }
}

/// What DuckDB calls it. A number that is too large for a number is none.
pub(super) fn number_of(take: &str) -> String {
    number_in(take, "n")
}

/// The same for another column.
pub(super) fn number_in(take: &str, n: &str) -> String {
    let number = match take {
        "average" => format!("avg({n})"),
        "median" => format!("quantile_cont({n}, 0.5)"),
        "smallest" => format!("min({n})"),
        "largest" => format!("max({n})"),
        _ => format!("sum({n})"),
    };
    format!("CASE WHEN isfinite({number}) THEN {number} END")
}

/// `cups`, `average minutes` or `rows`.
pub(super) fn described(of: Option<&str>, take: Option<&str>) -> String {
    match (of, take) {
        (None, _) => "rows".to_owned(),
        (Some(of), None | Some("sum")) => of.to_owned(),
        (Some(of), Some(take)) => format!("{take} {of}"),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn days_and_months_are_known() {
        let places = |names: &[&str]| in_calendar(names.iter().copied());
        assert_eq!(places(&["Fri", "Mon", "tues."]), Some(vec![4, 0, 1]));
        assert_eq!(places(&["September", "Mar"]), Some(vec![8, 2]));
        assert_eq!(places(&["Mon", "March"]), None);
        assert_eq!(places(&["Mo", "Tu"]), None);
        assert_eq!(places(&["Monday", "Mondays"]), None);
    }

    #[test]
    fn what_is_taken_is_said() {
        assert_eq!(described(Some("cups"), Some("sum")), "cups");
        assert_eq!(described(Some("cups"), Some("average")), "average cups");
        assert_eq!(described(None, Some("sum")), "rows");
    }
}
