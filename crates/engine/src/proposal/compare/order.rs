//! Whether the rows that two tables both have are in the same order.
//!
//! If both have the same rows, each one is compared with the one in its place, and with a key
//! those with the same key are looked at. Otherwise nobody can say for sure which row is
//! which: a close one can be the partner of several. So the order counts as the same if as
//! many rows can have a partner as in any order, without two of these pairs that cross.

use std::path::Path;
use std::sync::atomic::Ordering;

use super::pairs::each;
use super::{By, Column, Counts, Failure, Tables, are_close, problem};

/// How many rows may be only in one of the two tables. The work grows with the square of it.
const MOST_ALONE: u64 = 3000;
/// How many numbers of both tables are in memory at once, with 8 bytes each.
const MOST_NUMBERS: u64 = 12_000_000;
/// How many rows are compared.
const MOST_WORK: u64 = 50_000_000;

impl Tables<'_> {
    /// `rows` and `may_be_close` are what is known about the two tables. Nothing if nobody
    /// can say it.
    pub(super) fn is_in_another_order(
        &self,
        key: Option<&[Column]>,
        all: &[Column],
        rows: Counts,
        may_be_close: u64,
    ) -> Result<Option<bool>, Failure> {
        if rows.same == rows.before.max(rows.now) {
            return self.is_moved(all).map(Some);
        }
        let in_sequence = || match may_be_close {
            0 => self.in_sequence(all, rows),
            _ => Ok(None),
        };
        // Two rows that are close to each other can only seem to have changed places.
        let has_close = key.is_none() && all.iter().any(Column::can_be_close);
        if has_close && let Some(found) = in_sequence()? {
            return Ok(Some(found));
        }
        let (is_other, looked_at) = self.is_crossed(key, all)?;
        if is_other || key.is_some() || looked_at == rows.same {
            return Ok(Some(is_other));
        }
        if has_close { Ok(None) } else { in_sequence() }
    }

    /// For two tables with the same rows: whether another one is in some place.
    fn is_moved(&self, columns: &[Column]) -> Result<bool, Failure> {
        let differs = columns.iter().map(Column::differs);
        let differs = differs.collect::<Vec<_>>().join(" OR ");
        let from = "before b POSITIONAL JOIN now n";
        let (is_other,) = self.ask(&format!("[count(*) FILTER ({differs}) > 0]"), from, 13)?;
        Ok(is_other)
    }

    /// Whether two rows changed places, and how many were looked at. Without a key, those are
    /// the ones that are exactly the same. If one table has more copies of a row, nobody can
    /// say which ones the other has, so none of these count.
    fn is_crossed(&self, key: Option<&[Column]>, all: &[Column]) -> Result<(bool, u64), Failure> {
        let columns = key.unwrap_or(all);
        let names = (0..columns.len()).map(|at| format!("c{at}"));
        let names = names.collect::<Vec<_>>().join(", ");
        let rows = |table: &str, side: &str| {
            let rows = format!(
                "(SELECT * FROM ({}) WHERE NOT lost)",
                numbered(columns, table, side)
            );
            match key {
                Some(_) => rows,
                None => format!(
                    "(SELECT *, row_number() OVER (PARTITION BY {names} ORDER BY r) AS copy, \
                     count(*) OVER (PARTITION BY {names}) AS copies FROM {rows})"
                ),
            }
        };
        let same = (0..columns.len()).map(|at| format!("b.c{at} IS NOT DISTINCT FROM n.c{at}"));
        let mut same: Vec<String> = same.collect();
        if key.is_none() {
            same.push("b.copy = n.copy AND b.copies = n.copies".to_owned());
        }
        let from = format!(
            "(SELECT n, lag(n) OVER (ORDER BY b) AS last \
             FROM (SELECT b.r AS b, n.r AS n FROM {} b JOIN {} n ON {}))",
            rows("before", "b"),
            rows("now", "n"),
            same.join(" AND "),
        );
        let what = "[count(*) FILTER (n < last), count(*)]";
        let (crossed, looked_at): (u64, u64) = self.ask(what, &from, 14)?;
        Ok((crossed > 0, looked_at))
    }

    /// Looks at every row. Nothing if that is too much.
    fn in_sequence(&self, all: &[Column], rows: Counts) -> Result<Option<bool>, Failure> {
        let widths = all.iter().filter_map(|column| match column.compared() {
            By::Closeness(width) => Some(width),
            By::Itself | By::Text => None,
        });
        let widths: Vec<f64> = widths.collect();
        let numbers = (rows.before + rows.now) * (widths.len() as u64 + 1);
        let alone = [rows.gone(), rows.added()];
        if alone[0] + alone[1] > MOST_ALONE || numbers > MOST_NUMBERS {
            return Ok(None);
        }
        let before = self.sequence(all, "before", "b", 15)?;
        let now = self.sequence(all, "now", "n", 16)?;
        let is_same = |b: usize, n: usize| {
            let values = before.values(b, widths.len()).iter();
            let values = values.zip(now.values(n, widths.len())).zip(&widths);
            before.rest[b] == now.rest[n] && { values }
                .all(|((b, n), width)| are_close(*b, *n, *width))
        };
        let mut work = 0;
        let go_on = |more: u64| {
            work += more;
            work <= MOST_WORK && !self.of.stop.load(Ordering::Relaxed)
        };
        let lengths = [before.rest.len(), now.rest.len()];
        let found = keeps_order(lengths, alone.map(|it| it as usize), is_same, go_on);
        if self.of.stop.load(Ordering::Relaxed) {
            return Err(Failure::stopped());
        }
        Ok(found.map(|keeps_order| !keeps_order))
    }

    fn sequence(
        &self,
        all: &[Column],
        table: &str,
        side: &str,
        number: usize,
    ) -> Result<Sequence, Failure> {
        let (mut rest, mut values) = (vec!["1".to_owned()], String::new());
        for (at, column) in all.iter().enumerate() {
            if column.can_be_close() {
                values += &format!(", CASE WHEN isfinite(c{at}) THEN c{at} END");
                rest.push(format!(
                    "CASE WHEN NOT isfinite(c{at}) THEN c{at}::VARCHAR END"
                ));
                rest.push(format!("c{at} IS NULL"));
            } else {
                rest.push(format!("c{at}"));
            }
        }
        // Nothing in the other table is like a row that is lost.
        let lost = usize::from(side == "n");
        let sql = format!(
            "SELECT CASE WHEN lost THEN {lost} ELSE hash({}) END AS rest{values} FROM ({}) ORDER BY r",
            rest.join(", "),
            numbered(all, table, side),
        );
        Sequence::read(&self.write(sql, number)?)
    }
}

/// Each row with its place `r`, and whether it can have a partner at all.
fn numbered(columns: &[Column], table: &str, side: &str) -> String {
    let cells = columns.iter().enumerate();
    let cells = cells.map(|(at, column)| format!("{} AS c{at}", column.exact("t.")));
    let cells = cells.collect::<Vec<_>>().join(", ");
    let lost = columns.iter();
    let lost = lost.filter_map(|column| column.is_lost("t.", side));
    let lost: String = lost.map(|lost| format!(" OR {lost}")).collect();
    format!("SELECT row_number() OVER () AS r, {cells}, (false{lost}) AS lost FROM {table} t")
}

/// The rows of a table one after the other.
#[derive(Default)]
struct Sequence {
    /// For each row, a hash of all that has to be the same.
    rest: Vec<u64>,
    /// The numbers that may be close, row by row. It is 0 where `rest` says that there is
    /// none, or one without an end.
    numbers: Vec<f64>,
}

impl Sequence {
    fn read(path: &Path) -> Result<Self, Failure> {
        let mut all = Self::default();
        let mut is_whole = true;
        each(path, |cells| {
            let mut cells = cells.iter();
            let rest: Option<u64> = cells.next().and_then(|cell| cell.parse().ok());
            is_whole = rest.is_some();
            all.rest.extend(rest);
            all.numbers
                .extend(cells.map(|cell| cell.parse().unwrap_or(0.0)));
            is_whole
        })
        .map_err(problem)?;
        let unreadable = || Failure::new("could not read the rows to compare their order");
        is_whole.then_some(all).ok_or_else(unreadable)
    }

    fn values(&self, row: usize, columns: usize) -> &[f64] {
        &self.numbers[row * columns..(row + 1) * columns]
    }
}

/// Whether both can become the same by only leaving out so many rows of each. `go_on` hears
/// how many rows were compared since the last time. Nothing if it says no.
///
/// This is the way of Myers, by which most programs find the lines that changed. A place in
/// both tables is reached with some rows left out, and from there it goes on for free as long
/// as the next rows are the same. `reached` has the furthest place for each difference
/// between the two, with one more row left out in each round.
fn keeps_order(
    lengths: [usize; 2],
    alone: [usize; 2],
    is_same: impl Fn(usize, usize) -> bool,
    mut go_on: impl FnMut(u64) -> bool,
) -> Option<bool> {
    let [before, now] = lengths;
    let [gone, added] = alone;
    // At `added + b - n`, with one more on each side that is never reached.
    let mut reached: Vec<Option<usize>> = vec![None; gone + added + 3];
    let end = (added + 1 + before).checked_sub(now)?;
    for left_out in 0..=gone + added {
        let mut work = 1;
        let (first, last) = (added.saturating_sub(left_out), added + left_out.min(gone));
        for at in first..=last {
            // Every one that is left out leads to the next difference.
            if (at + added + left_out) % 2 != 0 {
                continue;
            }
            let at = at + 1;
            let place = |b: usize| (b + added + 1).checked_sub(at).map(|n| (b, n));
            let start = match left_out {
                0 => Some(0),
                _ => {
                    let of_before = reached[at - 1].map(|b| b + 1);
                    let ways = [of_before, reached[at + 1]].into_iter().flatten();
                    let ways = ways.filter_map(place);
                    let ways = ways.filter(|(b, n)| *b <= before && *n <= now);
                    ways.map(|(b, _)| b).max()
                }
            };
            let Some((mut b, mut n)) = start.and_then(place) else {
                reached[at] = None;
                continue;
            };
            while b < before && n < now && is_same(b, n) {
                (b, n) = (b + 1, n + 1);
                work += 1;
            }
            if at == end && b == before {
                return Some(true);
            }
            work += 1;
            reached[at] = Some(b);
        }
        if !go_on(work) {
            return None;
        }
    }
    Some(false)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// How many rows find a partner without two pairs that cross, found by trying everything.
    fn most(before: &[u64], now: &[u64], is_same: &dyn Fn(u64, u64) -> bool) -> usize {
        let (Some((b, before_rest)), Some((n, now_rest))) =
            (before.split_first(), now.split_first())
        else {
            return 0;
        };
        let both = match is_same(*b, *n) {
            true => 1 + most(before_rest, now_rest, is_same),
            false => 0,
        };
        let one = most(before_rest, now, is_same);
        both.max(one).max(most(before, now_rest, is_same))
    }

    #[test]
    fn it_finds_out_whether_leaving_out_so_many_is_enough() {
        let mut seed = 1_u64;
        let mut random = |most: u64| {
            seed = seed
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            (seed >> 33) % most
        };
        for _ in 0..3000 {
            let mut some = |count: u64| -> Vec<u64> { (0..count).map(|_| random(6)).collect() };
            let (before, now) = (some(7), some(6));
            // One is like several others, and those are not like each other.
            let is_same = |b: u64, n: u64| b.abs_diff(n) <= 1;
            let most = most(&before, &now, &is_same);
            for same in 0..=6 {
                let found = keeps_order(
                    [before.len(), now.len()],
                    [before.len() - same, now.len() - same],
                    |b, n| is_same(before[b], now[n]),
                    |_| true,
                );
                assert_eq!(found, Some(same <= most), "{before:?} {now:?} {same}");
            }
        }
    }

    #[test]
    fn too_much_work_gives_no_answer() {
        let found = keeps_order([100, 100], [50, 50], |_, _| false, |_| false);
        assert_eq!(found, None);
    }
}
