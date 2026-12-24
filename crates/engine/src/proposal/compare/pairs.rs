//! Which rows of two tables stay alone if every other one gets a partner: a row of the other
//! table that is the same, or close. Only for tables without a key.
//!
//! A row can be close to several, so whoever takes the first one that fits can take the only
//! one that another row had. With one column of fractions the rows of both tables are read in
//! the order of its values, and the one that waits the longest goes first. That works for
//! any size. With several, all pairs that are close are listed, and rows change partners
//! until nobody more can get one. That needs time and memory, so there it is limited, and it
//! says how many more could have a partner.

use std::collections::VecDeque;
use std::fs::File;
use std::io::{self, BufRead, BufReader};
use std::path::Path;
use std::sync::PoisonError;
use std::sync::atomic::{AtomicBool, Ordering};

use serde::Deserialize;

use super::{By, Column, EXAMPLES, Failure, MOST_PAIRS, Tables, far, problem};

/// How many different rows can change partners. Those that are the same in both tables and
/// close to nobody else do not count.
const MOST_ROWS: u64 = 2_000_000;
/// How many pairs of them that are close.
const MOST_CLOSE: usize = 8_000_000;
/// What one of them needs in memory at most, with all that is worked out from it.
const PAIR_BYTES: u64 = 64;
/// How many steps it may take to change partners. It is about 3 seconds.
const MOST_WORK: u64 = 150_000_000;
/// The cells are a little wider than two close values can be apart, so that those are in the
/// same one or next to each other.
const CELL_WIDTH: f64 = 1.5;
/// By how many columns the rows are put into cells. With each one, there are three times as
/// many places to look.
const MOST_CELLS: usize = 2;

/// The rows of each table without a partner.
#[derive(Debug, Default, PartialEq)]
pub(super) struct Alone {
    /// In the table from before, and in the one now.
    pub sides: [Side; 2],
    /// How many rows have a partner that is not exactly the same.
    pub close: u64,
    /// How many more of each table could have one, at most. It is 0 if everything was tried.
    pub may_be_close: u64,
}

pub(super) enum Found {
    Alone(Alone),
    /// There is too much to try, and a quicker way leaves more of them alone. These say
    /// which of them could have a partner all the same.
    TooMuch(Cells),
}

/// The values of a few columns with fractions, cut into cells. Two rows that are close are in
/// the same cell or in two next to each other.
pub(super) struct Cells {
    /// More columns of each row with its cells, once for each place to look, and only once.
    around: String,
    own: String,
    /// What makes the row there as many times.
    steps: String,
    /// The columns that are equal then.
    equal: Vec<String>,
}

impl Cells {
    /// `close` are the columns with fractions, and `values` about how many each of them has.
    fn new(columns: usize, close: &[(usize, f64)], values: &[u64]) -> Self {
        // Those with many values make small cells.
        let mut cells: Vec<(u64, usize, f64)> = close
            .iter()
            .zip(values)
            .map(|((at, width), values)| (*values, *at, *width))
            .collect();
        cells.sort_by(|one, other| other.partial_cmp(one).unwrap_or(std::cmp::Ordering::Equal));
        cells.truncate(MOST_CELLS);
        let has_neighbours = |at: usize| format!("coalesce(isfinite(c{at}) AND c{at} <> 0, false)");
        let (mut around, mut own, mut steps) = (String::new(), String::new(), String::new());
        for (_, at, width) in &cells {
            let width = width * CELL_WIDTH;
            let cell = format!(
                "CASE WHEN {} THEN sign(c{at}) * (1e15 + floor(ln(abs(c{at})) / {width:e})) ELSE c{at} END",
                has_neighbours(*at)
            );
            around += &format!(", {cell} + d{at} AS g{at}");
            own += &format!(", {cell} AS g{at}");
            let near = format!("(SELECT unnest([-1, 0, 1]) AS d{at})");
            steps += &format!(" JOIN {near} ON d{at} = 0 OR {}", has_neighbours(*at));
        }
        let is_close = |at: &usize| close.iter().any(|(close, _)| close == at);
        let equal = (0..columns).filter(|at| !is_close(at));
        let equal = equal.map(|at| format!("c{at}"));
        let equal = equal.chain(cells.iter().map(|(_, at, _)| format!("g{at}")));
        Self {
            around,
            own,
            steps,
            equal: equal.collect(),
        }
    }

    /// Whether `b` has a row around `n`.
    fn on(&self) -> String {
        let equal = self.equal.iter();
        let equal = equal.map(|it| format!("b.{it} IS NOT DISTINCT FROM n.{it}"));
        equal.collect::<Vec<_>>().join(" AND ")
    }

    /// How many of these rows have one of the other table around them. Only those could be
    /// close to one. `r` is a number for each, and `copies` how many are the same.
    pub(super) fn near(&self, rows: &str, others: &str) -> String {
        format!(
            "(SELECT coalesce(sum(copies), 0)::BIGINT FROM (SELECT any_value(copies) AS copies \
              FROM (SELECT *{} FROM (FROM {rows} WHERE lost IS NULL){}) b \
              SEMI JOIN (SELECT DISTINCT {} FROM (SELECT *{} FROM {others} WHERE lost IS NULL)) n ON {} GROUP BY r))",
            self.around,
            self.steps,
            self.equal.join(", "),
            self.own,
            self.on(),
        )
    }
}

#[derive(Debug, Default, PartialEq)]
pub(super) struct Side {
    pub count: u64,
    /// The places of the first ones in their table.
    pub some: Vec<u64>,
}

impl Side {
    /// So many rows that are all the same as this one.
    fn add(&mut self, place: Option<u64>, count: u64) {
        self.count += count;
        let room = EXAMPLES - self.some.len().min(EXAMPLES);
        let copies = usize::try_from(count).unwrap_or(room).min(room);
        self.some.extend(place.into_iter().cycle().take(copies));
    }
}

/// The tables without what is exactly the same.
#[derive(Debug, Deserialize)]
struct Exact {
    gone: u64,
    added: u64,
    /// How many different rows there are, and how many of them not the same number of times.
    all: u64,
    uneven: u64,
    /// Whether two whole numbers could count as different although they are that close.
    has_long: bool,
    /// About how many values each column with fractions has.
    values: Vec<u64>,
    /// The first rows of each table, with how often each of them is there.
    some_gone: Vec<(u64, u64)>,
    some_added: Vec<(u64, u64)>,
}

/// One row of what `Exact` counts, or all that are the same.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Rows {
    /// Only rows with the same number here can be close.
    group: u64,
    value: Option<f64>,
    /// How many there are in each table, and where the first one is.
    counts: [u64; 2],
    places: [Option<u64>; 2],
}

impl Tables<'_> {
    pub(super) fn alone(&self, all: &[Column]) -> Result<Found, Failure> {
        let rows = distinct(all);
        let close = all.iter().enumerate();
        let close = close.filter_map(|(at, column)| match column.compared() {
            By::Closeness(width) => Some((at, width)),
            By::Itself | By::Text => None,
        });
        let close: Vec<(usize, f64)> = close.collect();
        let exact = self.exact(&rows, &close)?;
        if exact.gone == 0 || exact.added == 0 {
            let mut sides = [Side::default(), Side::default()];
            let counts = [exact.gone, exact.added];
            let some = [exact.some_gone, exact.some_added];
            for ((side, count), some) in sides.iter_mut().zip(counts).zip(some) {
                for (place, copies) in some {
                    side.add(Some(place), copies);
                }
                side.count = count;
            }
            return Ok(Found::Alone(Alone {
                sides,
                ..Alone::default()
            }));
        }
        let (sides, may_be_close) = match close[..] {
            [(at, width)] if !exact.has_long => (self.by_value(all, &rows, at, width)?, 0),
            _ => {
                let cells = Cells::new(all.len(), &close, &exact.values);
                match self.by_pairs(&rows, &close, &cells, &exact)? {
                    Some(found) => found,
                    None => return Ok(Found::TooMuch(cells)),
                }
            }
        };
        Ok(Found::Alone(Alone {
            close: exact.gone.saturating_sub(sides[0].count),
            sides,
            may_be_close,
        }))
    }

    fn exact(&self, rows: &str, close: &[(usize, f64)]) -> Result<Exact, Failure> {
        let long = close.iter().map(|(at, width)| {
            let least = 0.5 / width;
            format!("coalesce(c{at} = trunc(c{at}) AND isfinite(c{at}) AND abs(c{at}) >= {least:e}, false)")
        });
        let long = long.collect::<Vec<_>>().join(" OR ");
        let values = close
            .iter()
            .map(|(at, _)| format!("approx_count_distinct(c{at})"));
        let values = values.collect::<Vec<_>>().join(", ");
        let some = |of: &str, other: &str, place: &str| {
            format!(
                "coalesce((SELECT list([{place}, {of} - {other}] ORDER BY id) \
                 FROM (FROM rows WHERE {of} > {other} ORDER BY id LIMIT {EXAMPLES})), [])"
            )
        };
        let what = format!(
            "{{'gone': coalesce(sum(greatest(nb - nn, 0)), 0)::BIGINT, \
             'added': coalesce(sum(greatest(nn - nb, 0)), 0)::BIGINT, 'all': count(*), \
             'uneven': count(*) FILTER (nb <> nn), 'has_long': coalesce(bool_or({long}), false), \
             'values': [{values}], 'some_gone': {}, 'some_added': {}}}",
            some("nb", "nn", "rb"),
            some("nn", "nb", "rn"),
        );
        let from =
            format!("(WITH rows AS MATERIALIZED ({rows}) SELECT {what} AS answer FROM rows)");
        self.ask("answer", &from, 20)
    }

    /// For one column with fractions.
    fn by_value(
        &self,
        all: &[Column],
        rows: &str,
        at: usize,
        width: f64,
    ) -> Result<[Side; 2], Failure> {
        let others: Vec<usize> = (0..all.len()).filter(|other| *other != at).collect();
        let list = |what: &dyn Fn(usize) -> String| -> String {
            others.iter().map(|other| what(*other)).collect()
        };
        let order = list(&|other| format!("c{other}, "));
        let last = list(&|other| format!("lag(c{other}) OVER (ORDER BY id) AS l{other}, "));
        let is_new = list(&|other| format!("c{other} IS DISTINCT FROM l{other} OR "));
        let far = far("last", &format!("c{at}"), width);
        // A group is a row of values without a gap that nobody can be close over. If only
        // one table has rows left in it, the others have a partner already.
        let sql = format!(
            "SELECT part, c{at} AS value, nb, nn, rb, rn FROM ( \
               SELECT *, sum(greatest(nb - nn, 0)) OVER (PARTITION BY part) AS gone, \
                      sum(greatest(nn - nb, 0)) OVER (PARTITION BY part) AS added \
               FROM (SELECT * EXCLUDE (id), id, \
                            sum(CASE WHEN {is_new}{far} THEN 1 ELSE 0 END) OVER (ORDER BY id) AS part \
                     FROM (SELECT *, {last}lag(c{at}) OVER (ORDER BY id) AS last \
                           FROM (SELECT * EXCLUDE (id), row_number() OVER (ORDER BY {order}c{at}, lost) AS id FROM ({rows}))))) \
             WHERE nb <> nn OR (gone > 0 AND added > 0) ORDER BY id"
        );
        let path = self.write(sql, 21)?;
        in_order(&path, width, self.of.stop)?.ok_or_else(Failure::stopped)
    }

    /// For any columns. The number says how many more of each table could have a partner.
    /// Nothing if there is too much to try.
    fn by_pairs(
        &self,
        rows: &str,
        close: &[(usize, f64)],
        cells: &Cells,
        exact: &Exact,
    ) -> Result<Option<([Side; 2], u64)>, Failure> {
        if exact.uneven > MOST_ROWS || exact.all > u64::from(u32::MAX) {
            return Ok(None);
        }
        // A row that is in both tables as often could still give its partner to another one.
        // If that is too much, those keep each other.
        let has_even = exact.uneven < exact.all;
        // The pairs are in the memory of this process, where nothing else limits them.
        let _alone = self.of.pairs.lock().unwrap_or_else(PoisonError::into_inner);
        for is_all in [true, false] {
            if !is_all && !has_even {
                break;
            }
            let some = if is_all { "true" } else { "nb <> nn" };
            let some = format!("SELECT * FROM ({rows}) WHERE {some}");
            let Some(pairs) = self.close_pairs(&some, close, cells)? else {
                continue;
            };
            let Some((sides, is_done)) = self.exchanged(&some, pairs)? else {
                continue;
            };
            if is_all && is_done {
                return Ok(Some((sides, 0)));
            }
            let near = |more: &str, less: &str| {
                let of = format!(
                    "(SELECT *, id AS r, {more} - {less} AS copies FROM rows WHERE {more} > {less})"
                );
                cells.near(&of, &format!("(FROM rows WHERE {less} > 0)"))
            };
            let from = format!(
                "(WITH rows AS MATERIALIZED ({rows}) SELECT least({}, {}) AS near)",
                near("nb", "nn"),
                near("nn", "nb"),
            );
            let (near,): (u64,) = self.ask("[near]", &from, 25)?;
            let [gone, added] = &sides;
            let most = near.min(gone.count).min(added.count);
            return Ok(Some((sides, most)));
        }
        Ok(None)
    }

    /// The numbers of the rows that are close to each other: the one from before, and the one
    /// now. Nothing if they are too many.
    fn close_pairs(
        &self,
        rows: &str,
        close: &[(usize, f64)],
        cells: &Cells,
    ) -> Result<Option<Vec<(u32, u32)>>, Failure> {
        let Cells {
            around, own, steps, ..
        } = cells;
        let on = cells.on();
        let parts = format!(
            "rows AS MATERIALIZED ({rows}), \
             b AS (SELECT *{around} FROM (FROM rows WHERE nb > 0 AND lost IS NULL){steps}), \
             n AS (SELECT *{own} FROM rows WHERE nn > 0 AND lost IS NULL)"
        );
        let equal = cells.equal.join(", ");
        let count = |of: &str| format!("(SELECT {equal}, count(*) AS many FROM {of} GROUP BY ALL)");
        let from = format!(
            "(WITH {parts} SELECT coalesce(sum(b.many::DOUBLE * n.many), 0) AS many FROM {} b JOIN {} n ON {on})",
            count("b"),
            count("n"),
        );
        let (to_look_at,): (f64,) = self.ask("[many]", &from, 22)?;
        if to_look_at > MOST_PAIRS as f64 {
            return Ok(None);
        }
        let far = close.iter().map(|(at, width)| {
            let far = far(&format!("b.c{at}"), &format!("n.c{at}"), *width);
            format!("NOT {far}")
        });
        let far = far.collect::<Vec<_>>().join(" AND ");
        let most = self.most_close() + 1;
        let pairs = format!(
            "SELECT * FROM (WITH {parts} SELECT b.id AS b, n.id AS n FROM b JOIN n \
             ON {on} AND b.id <> n.id AND {far} LIMIT {most})"
        );
        let pairs = self.write(pairs, 23)?;
        let pairs = read(&pairs, |cells| {
            let number = |at: usize| cells.get(at)?.parse::<u32>().ok();
            Some((number(0)?, number(1)?))
        })?;
        Ok((pairs.len() < most).then_some(pairs))
    }

    /// As many as fit into the limit for memory.
    fn most_close(&self) -> usize {
        let memory = self.of.limits.memory.map(|limit| limit.most / PAIR_BYTES);
        memory.map_or(MOST_CLOSE, |most| (most as usize).min(MOST_CLOSE))
    }

    /// See `by_exchange`. Nothing if too many rows could change partners.
    fn exchanged(
        &self,
        rows: &str,
        mut pairs: Vec<(u32, u32)>,
    ) -> Result<Option<([Side; 2], bool)>, Failure> {
        let rows =
            format!("SELECT id AS part, NULL AS value, nb, nn, rb, rn FROM ({rows}) ORDER BY id");
        let path = self.write(rows, 24)?;
        // Who is close to nobody and is there as often in both has nothing to change.
        let mut ids: Vec<u32> = pairs.iter().flat_map(|(b, n)| [*b, *n]).collect();
        ids.sort_unstable();
        ids.dedup();
        let mut some = Vec::new();
        let mut places = Vec::with_capacity(ids.len());
        let mut next = ids.iter().peekable();
        each(&path, |cells| {
            let Some(rows) = row(cells) else {
                return true;
            };
            let has_pair = next.next_if(|id| u64::from(**id) == rows.group).is_some();
            if has_pair {
                places.push(some.len() as u32);
            }
            if has_pair || rows.counts[0] != rows.counts[1] {
                some.push(rows);
            }
            some.len() as u64 <= MOST_ROWS
        })
        .map_err(problem)?;
        if some.len() as u64 > MOST_ROWS {
            return Ok(None);
        }
        let place = |id: u32| ids.binary_search(&id).map_or(0, |at| places[at]);
        for (before, now) in &mut pairs {
            (*before, *now) = (place(*before), place(*now));
        }
        let found = by_exchange(&some, &pairs, MOST_WORK, self.of.stop);
        found.map(Some).ok_or_else(Failure::stopped)
    }
}

/// Every different row with how often it is in each table and the first place there. `lost`
/// says that it can have no partner, see `Column::is_lost`.
fn distinct(all: &[Column]) -> String {
    let rows = |side: &str, table: &str| {
        let columns = all.iter().enumerate();
        let columns = columns.map(|(at, column)| format!("{} AS c{at}", column.exact("t.")));
        let columns = columns.collect::<Vec<_>>().join(", ");
        let lost = all.iter().filter_map(|column| column.is_lost("t.", side));
        let lost = lost.collect::<Vec<_>>().join(" OR ");
        let lost = match lost.is_empty() {
            true => "NULL".to_owned(),
            false => format!("CASE WHEN {lost} THEN '{side}' END"),
        };
        format!(
            "SELECT {columns}, {lost}::VARCHAR AS lost, '{side}' AS side, row_number() OVER () AS r FROM {table} t"
        )
    };
    let names = (0..all.len()).map(|at| format!("c{at}"));
    let names = names.collect::<Vec<_>>().join(", ");
    format!(
        "SELECT {names}, lost, count(*) FILTER (side = 'b') AS nb, count(*) FILTER (side = 'n') AS nn, \
                min(r) FILTER (side = 'b') AS rb, min(r) FILTER (side = 'n') AS rn, \
                row_number() OVER (ORDER BY {names}, lost) AS id \
         FROM ({} UNION ALL {}) GROUP BY {names}, lost",
        rows("b", "before"),
        rows("n", "now"),
    )
}

/// The rows of one of our own files with numbers, without the names of the columns.
fn read<T>(path: &Path, parse: impl Fn(&[&str]) -> Option<T>) -> Result<Vec<T>, Failure> {
    let mut found = Vec::new();
    each(path, |cells| {
        found.extend(parse(cells));
        true
    })
    .map_err(problem)?;
    Ok(found)
}

/// Goes on as long as `next` says so.
pub(super) fn each(path: &Path, mut next: impl FnMut(&[&str]) -> bool) -> io::Result<()> {
    let mut lines = BufReader::new(File::open(path)?);
    let mut line = String::new();
    lines.read_line(&mut line)?;
    loop {
        line.clear();
        if lines.read_line(&mut line)? == 0 {
            return Ok(());
        }
        let cells: Vec<&str> = line.trim_end().split(',').collect();
        if !next(&cells) {
            return Ok(());
        }
    }
}

fn row(cells: &[&str]) -> Option<Rows> {
    let number = |at: usize| cells.get(at)?.parse::<u64>().ok();
    Some(Rows {
        group: number(0)?,
        value: cells.get(1)?.parse().ok(),
        counts: [number(2)?, number(3)?],
        places: [number(4), number(5)],
    })
}

/// Reads the rows in the order of their groups and values. Nothing if it was stopped.
fn in_order(path: &Path, width: f64, stop: &AtomicBool) -> Result<Option<[Side; 2]>, Failure> {
    let mut waiting = Waiting::new(width);
    let mut number = 0_u64;
    let mut is_stopped = false;
    each(path, |cells| {
        number += 1;
        is_stopped = number.is_multiple_of(1000) && stop.load(Ordering::Relaxed);
        if let Some(rows) = row(cells) {
            waiting.add(&rows);
        }
        !is_stopped
    })
    .map_err(problem)?;
    Ok((!is_stopped).then(|| waiting.end()))
}

/// The rows that have no partner yet, but could still get one. They are all from the same
/// table: if both had one, those would be partners.
struct Waiting {
    width: f64,
    group: u64,
    side: usize,
    /// The value, how many there are, and where the first one is.
    rows: VecDeque<(f64, u64, Option<u64>)>,
    alone: [Side; 2],
}

impl Waiting {
    fn new(width: f64) -> Self {
        Self {
            width,
            group: 0,
            side: 0,
            rows: VecDeque::new(),
            alone: Default::default(),
        }
    }

    fn add(&mut self, rows: &Rows) {
        if rows.group != self.group {
            self.give_up(|_| true);
            self.group = rows.group;
        }
        let mut counts = rows.counts;
        if let Some(value) = rows.value {
            let width = self.width;
            self.give_up(|waiting| !super::are_close(waiting, value, width));
            // Whoever waits the longest can wait the least.
            let other = &mut counts[1 - self.side];
            while let Some((_, count, _)) = self.rows.front_mut().filter(|_| *other > 0) {
                let pairs = (*count).min(*other);
                *count -= pairs;
                *other -= pairs;
                if *count == 0 {
                    self.rows.pop_front();
                }
            }
        }
        let pairs = counts[0].min(counts[1]);
        for (side, count) in counts.into_iter().enumerate() {
            let left = count - pairs;
            match rows.value {
                _ if left == 0 => {}
                Some(value) => {
                    self.side = side;
                    self.rows.push_back((value, left, rows.places[side]));
                }
                None => self.alone[side].add(rows.places[side], left),
            }
        }
    }

    /// The first ones for which this is so stay alone.
    fn give_up(&mut self, is_over: impl Fn(f64) -> bool) {
        while let Some((_, count, place)) = self.rows.pop_front_if(|row| is_over(row.0)) {
            self.alone[self.side].add(place, count);
        }
    }

    fn end(mut self) -> [Side; 2] {
        self.give_up(|_| true);
        self.alone
    }
}

/// Finds partners for as many rows as possible. `pairs` has the numbers of the rows that are
/// close to each other: the one from before, and the one now. Nothing if it was stopped.
///
/// First every row takes those that are exactly the same. Then, again and again, one that is
/// alone asks the ones that are close. If such a one has a partner, that partner asks further,
/// until someone is alone too. On such a way everyone gets a partner, and nobody loses one.
/// It also says whether it got to the end, because after `most` steps no new round begins.
fn by_exchange(
    rows: &[Rows],
    pairs: &[(u32, u32)],
    most: u64,
    stop: &AtomicBool,
) -> Option<([Side; 2], bool)> {
    // Places 0 to `count` are the rows from before, and the ones after that the rows now.
    let count = rows.len();
    let same = rows.iter().enumerate().filter_map(|(at, rows)| {
        let [before, now] = rows.counts;
        (before > 0 && now > 0).then_some((at, at, before.min(now)))
    });
    let close = pairs
        .iter()
        .map(|(before, now)| (*before as usize, *now as usize, 0));
    let mut ways = Ways::new(count * 2, same.chain(close));
    let mut left: Vec<u64> = Vec::with_capacity(count * 2);
    for side in 0..2 {
        let more = |rows: &Rows| rows.counts[side] - rows.counts[0].min(rows.counts[1]);
        left.extend(rows.iter().map(more));
    }
    let mut is_done = false;
    while ways.work < most {
        if !ways.measure(&left, count) {
            is_done = true;
            break;
        }
        if stop.load(Ordering::Relaxed) {
            return None;
        }
        for start in 0..count {
            while left[start] > 0 {
                let Some(moved) = ways.go(start, left[start], &mut left, count) else {
                    break;
                };
                left[start] -= moved;
            }
        }
    }
    let mut alone: [Side; 2] = Default::default();
    for (at, more) in left.into_iter().enumerate().filter(|(_, more)| *more > 0) {
        let (side, at) = (at / count, at % count);
        alone[side].add(rows[at].places[side], more);
    }
    Some((alone, is_done))
}

/// Who can ask whom. Each pair is there twice, one after the other: from the row before to the
/// one now, which is always possible, and back, for as many partners as they are.
struct Ways {
    to: Vec<u32>,
    room: Vec<u64>,
    /// The numbers of the ways that begin at each place are from one of these to the next.
    starts: Vec<u32>,
    of: Vec<u32>,
    /// How far each place is from one that is alone.
    level: Vec<u32>,
    /// Which of its ways are tried already.
    tried: Vec<u32>,
    /// How many steps were taken.
    work: u64,
}

const NEVER: u32 = u32::MAX;

impl Ways {
    fn new(places: usize, pairs: impl Iterator<Item = (usize, usize, u64)>) -> Self {
        let (mut to, mut room) = (Vec::new(), Vec::new());
        for (before, now, partners) in pairs {
            to.extend([(now + places / 2) as u32, before as u32]);
            room.extend([u64::MAX / 4, partners]);
        }
        // A way begins where the other one of the two ends.
        let from = |way: usize| to[way ^ 1] as usize;
        let mut starts = vec![0; places + 1];
        for way in 0..to.len() {
            starts[from(way) + 1] += 1;
        }
        for place in 0..places {
            starts[place + 1] += starts[place];
        }
        let mut next = starts.clone();
        let mut of = vec![0; to.len()];
        for way in 0..to.len() {
            let place = &mut next[from(way)];
            of[*place as usize] = way as u32;
            *place += 1;
        }
        Self {
            to,
            room,
            starts,
            of,
            level: vec![NEVER; places],
            tried: vec![0; places],
            work: 0,
        }
    }

    /// Finds out how far everyone is from a row before that is alone. Says whether one of
    /// those now can be reached that is alone too.
    fn measure(&mut self, left: &[u64], count: usize) -> bool {
        self.level.fill(NEVER);
        self.tried
            .copy_from_slice(&self.starts[..self.starts.len() - 1]);
        let mut waiting: VecDeque<u32> = VecDeque::new();
        for (place, _) in left[..count]
            .iter()
            .enumerate()
            .filter(|(_, left)| **left > 0)
        {
            self.level[place] = 0;
            waiting.push_back(place as u32);
        }
        let mut is_found = false;
        while let Some(place) = waiting.pop_front() {
            let place = place as usize;
            self.work += u64::from(self.starts[place + 1] - self.starts[place]);
            is_found |= place >= count && left[place] > 0;
            for at in self.starts[place]..self.starts[place + 1] {
                let way = self.of[at as usize] as usize;
                let to = self.to[way] as usize;
                if self.room[way] > 0 && self.level[to] == NEVER {
                    self.level[to] = self.level[place] + 1;
                    waiting.push_back(to as u32);
                }
            }
        }
        is_found
    }

    /// Goes from a row before that is alone to one now, and says how many of its copies got a
    /// partner. Every step has to lead further away.
    fn go(&mut self, start: usize, most: u64, left: &mut [u64], count: usize) -> Option<u64> {
        let mut path: Vec<usize> = Vec::new();
        let mut place = start;
        loop {
            self.work += 1;
            if place >= count && left[place] > 0 {
                let rooms = path.iter().map(|way| self.room[*way]);
                let moved = rooms.min()?.min(most).min(left[place]);
                for way in path {
                    self.room[way] -= moved;
                    self.room[way ^ 1] += moved;
                }
                left[place] -= moved;
                return Some(moved);
            }
            let at = self.tried[place];
            if at < self.starts[place + 1] {
                let way = self.of[at as usize] as usize;
                let to = self.to[way] as usize;
                match self.room[way] > 0 && self.level[to] == self.level[place] + 1 {
                    true => {
                        path.push(way);
                        place = to;
                    }
                    false => self.tried[place] += 1,
                }
            } else {
                // Nobody gets on from here, so go back one step and try the next.
                let way = path.pop()?;
                place = self.to[way ^ 1] as usize;
                self.tried[place] += 1;
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// How many pairs are possible, found by trying everything.
    fn most(before: &[f64], now: &[f64], is_close: &dyn Fn(f64, f64) -> bool) -> u64 {
        let Some((first, rest)) = before.split_first() else {
            return 0;
        };
        let alone = most(rest, now, is_close);
        let tries = (0..now.len()).filter(|at| is_close(*first, now[*at]));
        let tries = tries.map(|at| {
            let others = [&now[..at], &now[at + 1..]].concat();
            1 + most(rest, &others, is_close)
        });
        tries.fold(alone, u64::max)
    }

    #[test]
    fn as_many_as_possible_get_a_partner() {
        let stop = AtomicBool::new(false);
        let mut seed = 1_u64;
        let mut random = |most: u64| {
            seed = seed
                .wrapping_mul(6_364_136_223_846_793_005)
                .wrapping_add(1_442_695_040_888_963_407);
            (seed >> 33) % most
        };
        for _ in 0..3000 {
            let width = 0.02;
            // Many are the same, and many are close to several.
            let mut some = |count: u64| -> Vec<f64> {
                (0..count)
                    .map(|_| 1.005 + random(12) as f64 / 100.0)
                    .collect()
            };
            let (before, now) = (some(6), some(7));
            let mut values = [&before[..], &now].concat();
            values.sort_by(f64::total_cmp);
            values.dedup();
            let rows = values.iter().map(|value| {
                let count = |of: &[f64]| of.iter().filter(|it| *it == value).count() as u64;
                Rows {
                    group: 1,
                    value: Some(*value),
                    counts: [count(&before), count(&now)],
                    places: [Some(1), Some(1)],
                }
            });
            let rows: Vec<Rows> = rows.collect();
            let is_close = |b: f64, n: f64| super::super::are_close(b, n, width);
            let most = most(&before, &now, &is_close);
            let expected = [before.len() as u64 - most, now.len() as u64 - most];

            let mut waiting = Waiting::new(width);
            rows.iter().for_each(|rows| waiting.add(rows));
            let found = waiting.end().map(|side| side.count);
            assert_eq!(found, expected, "{before:?} {now:?}");

            let mut pairs = Vec::new();
            for (b, one) in values.iter().enumerate() {
                let close = values.iter().enumerate();
                let close = close.filter(|(n, other)| *n != b && is_close(*one, **other));
                pairs.extend(close.map(|(n, _)| (b as u32, n as u32)));
            }
            let (found, is_done) =
                by_exchange(&rows, &pairs, u64::MAX, &stop).expect("nobody stopped it");
            assert!(is_done);
            assert_eq!(found.map(|side| side.count), expected, "{before:?} {now:?}");
        }
    }

    #[test]
    fn a_long_chain_of_partners_can_change() {
        // Each row is the same as one now, and close to the next one. Only the first one from
        // before and the last one now are alone.
        let count = 100_000_u32;
        let rows = (0..=count).map(|at| Rows {
            group: 1,
            value: None,
            counts: [u64::from(at < count), u64::from(at > 0)],
            places: [Some(1), Some(1)],
        });
        let rows: Vec<Rows> = rows.collect();
        let pairs: Vec<(u32, u32)> = (0..count).map(|at| (at, at + 1)).collect();
        let found = |most| by_exchange(&rows, &pairs, most, &AtomicBool::new(false));
        assert_eq!(found(u64::MAX), Some((Default::default(), true)));
        // Without the time for that, the two are alone and it says so.
        let (sides, is_done) = found(0).expect("nobody stopped it");
        assert_eq!((sides.map(|side| side.count), is_done), ([1, 1], false));
    }
}
