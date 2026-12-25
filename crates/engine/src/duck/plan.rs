//! Works out how much a query has to do from DuckDB's plans for it. DuckDB makes
//! those without running anything.

use std::collections::{BTreeSet, HashMap};
use std::sync::Arc;

use serde::Deserialize;
use serde_json::Value;

use super::cost;
use super::guess::{
    Field, Guess, Once, SOME, SOME_NOISE, Words, arguments, column_exactly, combined, find,
    is_less, thin, uses,
};
use super::inside;
use super::look::{Stat, Table};
use super::sample;
use super::texts::Look;
use crate::complexity::{Amount, Growth, Kind, Open, Part};

/// The function behind our stand-ins for the tables of a query. The SQL of a
/// step may not use it, so whoever reads it reads one of them.
pub(crate) const STAND_IN: &str = "repeat_row";

/// More than any computer can go through. Keeps the numbers finite.
const MOST: f64 = 1e30;

/// A list or text that has at least so many values or bytes is a long one.
const LONG: f64 = 1_000.0;
const LONG_BYTES: f64 = 8.0 * LONG;

/// DuckDB works on this many rows at a time.
pub(super) const AT_ONCE: f64 = 2_048.0;

/// One operation, with those that it gets its rows from.
#[derive(Deserialize)]
pub(super) struct Operation {
    name: String,
    #[serde(default)]
    children: Vec<Operation>,
    #[serde(default)]
    extra_info: Value,
}

impl Operation {
    fn text(&self, name: &str) -> Option<&str> {
        self.extra_info.get(name)?.as_str()
    }

    /// One text is there as it is, and several are a list.
    fn list(&self, name: &str) -> Vec<&str> {
        match self.extra_info.get(name) {
            Some(Value::String(one)) if !one.is_empty() => vec![one],
            Some(Value::Array(many)) => many.iter().filter_map(Value::as_str).collect(),
            _ => Vec::new(),
        }
    }

    /// DuckDB also says 0 where it does not know.
    fn estimate(&self) -> Option<f64> {
        let rows: f64 = self.text("Estimated Cardinality")?.parse().ok()?;
        (rows > 0.0).then_some(rows)
    }

    fn limit(&self) -> Option<f64> {
        let number = |name| self.text(name)?.parse::<f64>().ok();
        let limit = number("Top").or_else(|| number("Limit"))?;
        Some(limit + number("Offset").unwrap_or(0.0))
    }
}

/// Reads what `EXPLAIN (FORMAT json)` gave.
pub(super) fn parse(json: &str) -> Result<Vec<Operation>, serde_json::Error> {
    let mut deserializer = serde_json::Deserializer::from_str(json);
    deserializer.disable_recursion_limit();
    Vec::deserialize(&mut deserializer)
}

/// One time that a query goes through one of its tables.
#[derive(Debug, Clone, Default)]
pub(super) struct Scan {
    /// The position of the table.
    pub table: usize,
    /// The positions of the columns that it needs.
    pub columns: BTreeSet<usize>,
    filters: Vec<String>,
    /// It ends as soon as this many rows are through the filters.
    enough: Option<f64>,
    /// It only looks up the other columns of rows that another scan has found.
    /// DuckDB does this for files where it can go straight to a row.
    looks_up: bool,
    /// What the first rows are the first by. Only for a scan that looks them up.
    first_by: Option<String>,
    /// It finds rows for a scan that looks them up.
    finds: bool,
}

/// A few rows of a Parquet file still need the whole page that they are in, and DuckDB
/// writes one page for each column and part. Others write smaller ones, so in a larger part
/// only so many rows count.
const PAGE: f64 = 122_880.0;
/// So many parts are begun at the same time before the first one has enough rows. It is as
/// many as there are processors, and this is usual for a computer.
const BEGUN: f64 = 8.0;

/// Finds out what a query reads, from its plan over empty tables. `names` are
/// those of the tables, with their columns.
pub(super) fn scans(plan: &[Operation], names: &[(&str, &Table)], words: &Words<'_>) -> Vec<Scan> {
    let mut found = Vec::new();
    for operation in plan {
        find_scans(operation, &Scan::default(), names, words, &mut found);
    }
    found
}

fn find_scans(
    operation: &Operation,
    above: &Scan,
    names: &[(&str, &Table)],
    words: &Words<'_>,
    found: &mut Vec<Scan>,
) {
    let mut scan = above.clone();
    match &operation.name[..] {
        "LIMIT" | "STREAMING_LIMIT" => {
            let limit = operation.limit().unwrap_or(f64::INFINITY);
            scan.enough = Some(scan.enough.unwrap_or(f64::INFINITY).min(limit));
        }
        "PROJECTION" => {}
        "FILTER" => {
            let text = operation.text("Expression");
            scan.filters.extend(text.map(str::to_owned));
        }
        "SEQ_SCAN" => {
            let table = operation.text("Table").unwrap_or_default();
            // In quotation marks if it is a word of SQL too.
            let table = table
                .rsplit('.')
                .next()
                .unwrap_or_default()
                .trim_matches('"');
            let Some(place) = names.iter().position(|(name, _)| *name == table) else {
                return;
            };
            let mut need = |name: &str| {
                let columns = &names[place].1.columns;
                let is_it = |name: &str| {
                    let mut all = columns.iter();
                    all.position(|column| column.name.eq_ignore_ascii_case(name))
                };
                // Only a part of a struct is there as `column.part`.
                let whole = || {
                    name.match_indices('.')
                        .find_map(|(at, _)| is_it(&name[..at]))
                };
                scan.columns.extend(is_it(name).or_else(whole));
            };
            for column in operation.list("Projections") {
                need(column);
            }
            let filters = operation.list("Filters");
            for filter in &filters {
                if let Some(tree) = words.read(filter) {
                    uses(&tree, &mut |parts| need(&parts.join(".")));
                }
            }
            scan.table = place;
            scan.filters.extend(filters.into_iter().map(str::to_owned));
            found.push(scan);
            return;
        }
        name => {
            let (looks_up, finds) = (scan.looks_up, scan.finds);
            scan = Scan::default();
            let conditions = operation.list("Conditions");
            // DuckDB looks rows up by their number, unless a table has a column
            // with that name.
            let mut columns = names.iter().flat_map(|(_, table)| &table.columns);
            let is_column = columns.any(|column| column.name.eq_ignore_ascii_case("rowid"));
            if name == "HASH_JOIN" && conditions == ["rowid = rowid"] && !is_column {
                let [first, second] = &operation.children[..] else {
                    return;
                };
                let limit = second.first_limit();
                let first_scan = Scan {
                    looks_up: true,
                    enough: limit,
                    first_by: second.first_by(),
                    ..Scan::default()
                };
                find_scans(first, &first_scan, names, words, found);
                scan.finds = true;
                find_scans(second, &scan, names, words, found);
                return;
            }
            // What is below them still belongs to the same search.
            (scan.looks_up, scan.finds) = (looks_up, finds);
        }
    }
    for child in &operation.children {
        find_scans(child, &scan, names, words, found);
    }
}

impl Operation {
    fn first_limit(&self) -> Option<f64> {
        let below = || self.children.iter().find_map(Self::first_limit);
        self.limit().or_else(below)
    }

    /// The first column that the rows are sorted by.
    fn first_by(&self) -> Option<String> {
        let below = || self.children.iter().find_map(Self::first_by);
        let order = self.list("Order By");
        let first = order.first().and_then(|first| first.split(' ').next());
        first.map(str::to_owned).or_else(below)
    }
}

impl Scan {
    /// How many bytes have to be unpacked to get to a few rows, besides those of the rows.
    pub fn unpacked(&self, table: &Table, part: &Part) -> f64 {
        let Some(enough) = self.enough.filter(|_| !table.groups.is_empty()) else {
            return 0.0;
        };
        let parts = table.groups.len() as f64;
        let in_part = (table.rows / parts).min(PAGE);
        let begun = match (self.looks_up, &self.first_by) {
            (false, _) => BEGUN,
            (true, Some(by)) if !is_in_order(table, by) => enough,
            // They are next to each other.
            _ => (enough / in_part).ceil(),
        };
        let rows = (begun.min(parts) * in_part).min(table.rows);
        let width = part.amount.bytes / part.rows.max(1.0);
        (rows - part.rows).max(0.0) * width
    }

    /// How much this goes through.
    pub fn part(&self, table: &Table, words: &Words<'_>) -> Option<Part> {
        let is_text = table.whole.is_some();
        // A text file is read once, with everything that is needed.
        if is_text && self.finds {
            return None;
        }
        let fields = fields(table);
        let guess = Guess {
            words,
            fields: &fields,
            rows: table.rows,
        };
        let kept = guess.filter(self.filters.iter().map(|text| &text[..]));
        let is_needed = |ranges: &HashMap<usize, (f64, f64)>| {
            kept.bounds.iter().all(|(column, (low, high))| {
                let range = ranges.get(column);
                range.is_none_or(|(first, last)| first <= high && last >= low)
            })
        };
        let mut rows = match table.groups.is_empty() {
            true => table.rows,
            false => {
                let needed = table.groups.iter().filter(|group| is_needed(&group.ranges));
                needed.fold(0.0, |sum, group| sum + group.rows)
            }
        };
        match self.enough {
            Some(enough) if self.looks_up && !is_text => rows = rows.min(enough.max(AT_ONCE)),
            // It goes on to the end if it does not find enough.
            Some(enough) if !self.looks_up && !kept.can_be_none => {
                rows = rows.min((enough / kept.part.max(1e-9)).max(AT_ONCE));
            }
            _ => {}
        }
        let columns = self.columns.iter().map(|place| &table.columns[*place]);
        let width: f64 = columns.map(super::look::Column::width).sum();
        let bytes = match table.whole {
            // Every line has to be read to find the next one.
            Some(whole) if table.rows > 0.0 => whole * rows / table.rows,
            Some(whole) => whole,
            // Even without any column, the rows are counted.
            None => rows * width.max(1.0),
        };
        Some(Part {
            kind: Kind::Through,
            amount: Amount {
                bytes: bytes.min(MOST),
                values: (rows * self.columns.len() as f64).min(MOST),
                extra: 0.0,
            },
            growth: Growth {
                power: 1,
                log: false,
            },
            rows,
        })
    }
}

/// Whether a file is in the order of a column, so that the first or last few values are in
/// the same part.
fn is_in_order(table: &Table, column: &str) -> bool {
    let name = column.rsplit('.').next().unwrap_or_default();
    let name = name.trim_matches('"');
    let mut columns = table.columns.iter();
    let Some(place) = columns.position(|column| column.name.eq_ignore_ascii_case(name)) else {
        return false;
    };
    let ranges = table.groups.iter().map(|group| group.ranges.get(&place));
    let Some(ranges) = ranges.collect::<Option<Vec<_>>>() else {
        return false;
    };
    let mut pairs = ranges.windows(2);
    let is_up = pairs.clone().all(|pair| pair[0].1 <= pair[1].0);
    is_up || pairs.all(|pair| pair[0].0 >= pair[1].1)
}

fn fields(table: &Table) -> Vec<Field> {
    let columns = table.columns.iter();
    let fields = columns.map(|column| Field {
        name: column.name.clone(),
        stat: Stat {
            bytes: Some(column.width()),
            // Of large ones, nobody has looked at the letters.
            noise: column
                .stat
                .noise
                .or((column.texts() > 0.0).then_some(SOME_NOISE)),
            texts: Some(column.texts()).filter(|texts| *texts > 0.0),
            long_in: (column.width() >= LONG_BYTES)
                .then_some(table.rows)
                .or(column.stat.long_in),
            ..column.stat.clone()
        },
        is_text: column.kind == "VARCHAR",
        ..Field::default()
    });
    fields.collect()
}

/// One table that a query reads.
pub(super) struct Input<'a> {
    /// How many rows its stand-in has. Different for each, to tell them apart.
    pub stand_in: u64,
    pub table: &'a Table,
    /// The places of the columns that the query uses.
    pub needed: &'a BTreeSet<usize>,
}

pub(super) struct Plan {
    /// What it does besides reading.
    pub parts: Vec<Part>,
    pub open: Option<Open>,
    /// What comes out.
    pub rows: f64,
    /// How that grows with the data.
    pub power: u32,
    pub fields: Vec<Field>,
    /// How many times more rows can come out, and how much more work there can be in all, in
    /// bytes. That is what a guess about them hides if it is wrong.
    pub times: f64,
    pub hidden: f64,
}

/// What comes out of one operation.
#[derive(Clone, Default)]
struct Rows {
    count: f64,
    /// There are not more than this, as far as the data tells. `count` is a guess where
    /// this is much more.
    most: f64,
    /// Whether there can be far fewer, or none at all.
    can_be_none: bool,
    /// How `count` grows with the data. 0 for one row, or for a fixed number.
    power: u32,
    /// What DuckDB thinks `count` is.
    theirs: Option<f64>,
    fields: Vec<Field>,
}

struct Reader<'a> {
    inputs: &'a [Input<'a>],
    words: &'a Words<'a>,
    /// The size and the number of columns of the widest row that is read.
    widest: (f64, f64),
    plan: Plan,
    /// What each `WITH` gives, by its number.
    with: HashMap<String, Rows>,
    /// The parts that see one row after the other, up to where it is now.
    passing: Vec<usize>,
    /// How many rows went into the last `unnest`.
    before_unnest: f64,
    /// The most rows that came out of anything so far.
    largest: f64,
    /// How many sets of columns there are for `Field::once`.
    sets: usize,
}

/// Follows the rows through a plan, from the tables to the result.
pub(super) fn follow(
    plan: &[Operation],
    inputs: &[Input<'_>],
    words: &Words<'_>,
    widest: (f64, f64),
) -> Plan {
    let mut reader = Reader {
        inputs,
        words,
        widest,
        plan: Plan {
            parts: Vec::new(),
            open: None,
            rows: 1.0,
            power: 0,
            fields: Vec::new(),
            times: 1.0,
            hidden: 0.0,
        },
        with: HashMap::new(),
        passing: Vec::new(),
        before_unnest: f64::INFINITY,
        largest: 1.0,
        sets: 0,
    };
    for operation in plan {
        let rows = reader.follow(operation);
        (reader.plan.rows, reader.plan.power) = (rows.count, rows.power);
        reader.plan.times = rows.times();
        reader.plan.fields = rows.fields;
    }
    reader.plan
}

impl Rows {
    /// How many times more there can be.
    fn times(&self) -> f64 {
        (self.most.min(MOST) / self.count.max(1.0)).max(1.0)
    }
}

impl Reader<'_> {
    fn guess<'b>(&'b self, rows: &'b Rows) -> Guess<'b> {
        Guess {
            words: self.words,
            fields: &rows.fields,
            rows: rows.count,
        }
    }

    fn follow(&mut self, operation: &Operation) -> Rows {
        let mut rows = self.after(operation);
        rows.count = rows.count.clamp(0.0, MOST);
        rows.most = rows.most.clamp(rows.count, MOST);
        rows.theirs = operation.estimate();
        self.largest = self.largest.max(rows.most);
        // DuckDB leaves out what nobody needs, so something reads it in each row.
        let mut long = rows.fields.iter().filter_map(|field| field.stat.long_in);
        if long.any(|own| rows.count > 2.0 * own.max(1.0)) {
            self.plan.open = self.plan.open.or(Some(Open::Inside));
        }
        rows
    }

    /// Adds work that is not simply going through data: so much for each row. There can be
    /// `times` as many of them.
    fn extra(&mut self, kind: Kind, each: f64, rows: f64, times: f64, power: u32) {
        if each <= 0.0 || rows <= 0.0 {
            return;
        }
        self.plan.hidden += (each * rows).min(MOST) * (times - 1.0);
        self.plan.parts.push(Part {
            kind,
            amount: Amount {
                extra: (each * rows).min(MOST),
                ..Amount::default()
            },
            growth: Growth {
                power,
                log: power > 0 && kind == Kind::Sort,
            },
            rows,
        });
    }

    /// The same for functions that see one row after the other, so that a `LIMIT`
    /// further up can end them early.
    fn extra_in_passing(&mut self, each: f64, rows: f64, times: f64, power: u32) {
        let place = self.plan.parts.len();
        self.extra(Kind::Compute, each, rows, times, power);
        self.passing.extend(place..self.plan.parts.len());
    }

    /// Only this part of the rows is needed.
    fn stop_after(&mut self, part: f64) {
        for place in &self.passing {
            let known = &mut self.plan.parts[*place];
            let rows = (known.rows * part).max(AT_ONCE).min(known.rows);
            known.amount.extra *= rows / known.rows;
            known.rows = rows;
        }
    }

    /// What takes as long for few rows as for many.
    fn begin(&mut self) {
        self.extra(Kind::Begin, cost::BEGIN, 1.0, 1.0, 0);
    }

    fn sort(&mut self, rows: &Rows) {
        self.begin();
        let each = cost::sort(&rows.fields);
        self.extra(Kind::Sort, each, rows.count, rows.times(), rows.power);
    }

    /// What the items of an operation take for each row.
    fn cost(&self, rows: &Rows, items: &[&str]) -> f64 {
        let guess = self.guess(rows);
        items.iter().map(|item| guess.cost(item)).sum()
    }

    fn cost_of_aggregates(&self, rows: &Rows, items: &[&str]) -> f64 {
        let guess = self.guess(rows);
        items.iter().map(|item| guess.cost_of_aggregate(item)).sum()
    }

    fn after(&mut self, operation: &Operation) -> Rows {
        let name = &operation.name[..];
        // The first part of a `WITH` has to be known before the second.
        let mut children = Vec::new();
        for (position, child) in operation.children.iter().enumerate() {
            let rows = self.follow(child);
            if name == "CTE"
                && position == 0
                && let Some(number) = operation.text("Table Index")
            {
                self.with.insert(number.to_owned(), rows.clone());
            }
            children.push(rows);
        }
        if !matches!(name, "PROJECTION" | "FILTER" | "LIMIT" | "STREAMING_LIMIT") {
            self.passing.clear();
        }
        let most = children.iter().map(|rows| rows.count).fold(0.0, f64::max);
        let power = children.iter().map(|rows| rows.power).max().unwrap_or(0);
        let at_most = children.iter().map(|rows| rows.most).fold(0.0, f64::max);
        let times = children.iter().map(Rows::times).fold(1.0, f64::max);
        // How many rows DuckDB expects, if as many go in as we expect.
        let or = |other: f64| {
            let theirs = children
                .iter()
                .map(|rows| rows.theirs.unwrap_or(rows.count));
            let theirs = theirs.fold(0.0, f64::max);
            let ours = if theirs > 0.0 { most / theirs } else { 1.0 };
            operation.estimate().map_or(other, |rows| rows * ours)
        };

        match name {
            _ if name.eq_ignore_ascii_case(STAND_IN) => self.table(operation),
            "PROJECTION" if children.len() == 1 => {
                let items = operation.list("Projections");
                let each = self.cost(&children[0], &items);
                let rows = match operation.children[0].name == "UNNEST" {
                    // The plan shows only here what was taken apart.
                    true => children[0].count.min(self.before_unnest),
                    false => children[0].count,
                };
                self.extra_in_passing(each, rows, times, power);
                let guess = self.guess(&children[0]);
                let fields = items.iter().map(|item| {
                    let mut field = guess.item(item);
                    if let Some(look) = made_of(&guess, item, &items)
                        && look.bytes > field.stat.bytes
                    {
                        field.stat = look.on(field.stat);
                    }
                    if field.stat.long_in.is_none() {
                        field.stat.long_in = long_in(&guess, item);
                    }
                    field
                });
                Rows {
                    fields: fields.collect(),
                    ..children[0].clone()
                }
            }
            "FILTER" if children.len() == 1 => {
                let text = operation.text("Expression");
                let each = self.cost(&children[0], text.as_slice());
                let guess = self.guess(&children[0]);
                let kept = guess.filter(text.into_iter());
                let count = guess.rows * kept.part;
                let rows = Rows {
                    count,
                    most: children[0].most * kept.most,
                    can_be_none: children[0].can_be_none || kept.can_be_none,
                    power,
                    theirs: None,
                    fields: guess.after(&kept, count),
                };
                self.extra_in_passing(each, children[0].count, times, power);
                rows
            }
            name if name.ends_with("GROUP_BY") && children.len() == 1 => {
                let items = operation.list("Aggregates");
                let each = self.cost(&children[0], &operation.list("Groups"))
                    + self.cost_of_aggregates(&children[0], &items);
                let count = children[0].count;
                self.extra(Kind::Compute, each, count, times, power);
                let rows = self.groups(operation, &children[0], or(most));
                self.extra(Kind::Match, cost::group(rows.count), count, times, power);
                rows
            }
            "HASH_JOIN" if children.len() == 2 => {
                self.begin();
                let conditions = operation.list("Conditions");
                let both = both(&children);
                let each = self.cost(&both, &conditions);
                self.extra(Kind::Compute, each, most, times, power);
                let each = cost::join(children[1].count);
                self.extra(Kind::Match, each, both.count, times, power);
                self.join(operation, &children, power)
            }
            // They take each row on one side with each row on the other. For
            // `<` and `>` DuckDB sorts first, but as many rows can come out.
            "NESTED_LOOP_JOIN"
            | "BLOCKWISE_NL_JOIN"
            | "CROSS_PRODUCT"
            | "PIECEWISE_MERGE_JOIN"
            | "IE_JOIN"
                if children.len() == 2 =>
            {
                let pairs = children[0].count * children[1].count;
                // One row on one side only adds a column to the other. A table
                // with one row today can have more tomorrow.
                let is_one = |rows: &Rows| rows.power == 0 && rows.count <= 1.0;
                let power_of_pairs = children.iter().map(|rows| rows.power).sum();
                let times_of_pairs = children.iter().map(Rows::times).product();
                if !children.iter().any(is_one) {
                    self.pairs(Kind::Pairs, pairs, times_of_pairs, power_of_pairs, most);
                }
                if name == "PIECEWISE_MERGE_JOIN" || name == "IE_JOIN" {
                    children.iter().for_each(|rows| self.sort(rows));
                }
                // It calculates the sides of `<` and the like once for each row,
                // and any other condition for each pair.
                let both = both(&children);
                let conditions = operation.list("Conditions").into_iter();
                let (sides, mut for_pairs): (Vec<_>, Vec<_>) =
                    conditions.partition(|text| has_two_sides(text));
                for_pairs.extend(operation.text("Condition"));
                let each = self.cost(&both, &sides);
                self.extra(Kind::Compute, each, most, times, power);
                let each = self.cost(&both, &for_pairs);
                self.extra(Kind::Compute, each, pairs, times_of_pairs, power_of_pairs);
                self.join(operation, &children, power_of_pairs)
            }
            "ORDER_BY" => {
                let rows = children.into_iter().next().unwrap_or_default();
                self.sort(&rows);
                rows
            }
            "WINDOW" | "STREAMING_WINDOW" if children.len() == 1 => {
                let items = operation.list("Projections");
                if name == "WINDOW" {
                    self.sort(&children[0]);
                    let guess = self.guess(&children[0]);
                    let own = |item: &&str| match inside::collects(item) {
                        true => cost::AROUND * around(&guess, item).map_or(0.0, |it| it.1),
                        false => 0.0,
                    };
                    let around: f64 = items.iter().map(own).sum();
                    let each = cost::WINDOW * items.len() as f64 + around;
                    self.extra(Kind::Compute, each, most, times, power);
                }
                if items.iter().any(|item| inside::collects_around(item)) && most > LONG {
                    self.plan.open = self.plan.open.or(Some(Open::Inside));
                }
                let guess = self.guess(&children[0]);
                let mut fields = children[0].fields.clone();
                let mut sets = self.sets;
                for item in items {
                    let mut field = window(&guess, item);
                    if let Some(places) = field.counts.clone() {
                        // Each number is there once for each of them.
                        let set = fields.iter_mut().enumerate();
                        let set = set.filter(|(place, _)| places.contains(place));
                        let set = set.map(|(_, field)| field);
                        is_once(sets, set.chain([&mut field]).collect());
                        sets += 1;
                    }
                    fields.push(field);
                }
                self.sets = sets;
                Rows {
                    fields,
                    ..children[0].clone()
                }
            }
            "ASOF_JOIN" => {
                children.iter().for_each(|rows| self.sort(rows));
                Rows {
                    count: children.first().map_or(most, |rows| rows.count),
                    most: children.first().map_or(at_most, |rows| rows.most),
                    can_be_none: false,
                    power,
                    theirs: None,
                    fields: joined(&children),
                }
            }
            "UNGROUPED_AGGREGATE" => {
                let items = operation.list("Aggregates");
                if let [child] = &children[..] {
                    let each = self.cost_of_aggregates(child, &items);
                    self.extra(Kind::Compute, each, child.count, times, power);
                }
                let nothing = Rows::default();
                let guess = self.guess(children.first().unwrap_or(&nothing));
                let fields = items.into_iter().map(|item| single(&guess, item, most));
                Rows {
                    count: 1.0,
                    fields: fields.collect(),
                    ..Rows::default()
                }
            }
            "TOP_N" | "LIMIT" | "STREAMING_LIMIT" => {
                let child = children.into_iter().next().unwrap_or_default();
                if let ("TOP_N", Some(limit)) = (name, operation.limit()) {
                    let (kind, each) = cost::first(limit, &child.fields);
                    self.extra(kind, each, child.count, times, power);
                }
                match operation.limit() {
                    Some(limit) => {
                        let count = limit.min(child.count);
                        // It never stops early if it finds too few.
                        if limit < child.count && !child.can_be_none {
                            self.stop_after(limit / child.count);
                        }
                        let mut fields = thin(&child.fields, child.count, count);
                        // The first ones can be all alike.
                        for field in fields.iter_mut().filter(|_| count < child.count) {
                            field.stat.sample = None;
                        }
                        Rows {
                            count,
                            most: limit.min(child.most),
                            can_be_none: child.can_be_none,
                            power: 0,
                            theirs: None,
                            fields,
                        }
                    }
                    None => child,
                }
            }
            "UNION" => Rows {
                count: children.iter().map(|rows| rows.count).sum(),
                most: children.iter().map(|rows| rows.most).sum(),
                can_be_none: children.iter().all(|rows| rows.can_be_none),
                power,
                theirs: None,
                fields: either(&children),
            },
            "EMPTY_RESULT" => Rows::default(),
            "CTE" => children.pop().unwrap_or_default(),
            "CTE_SCAN" => {
                let known = operation.text("CTE Index").and_then(|n| self.with.get(n));
                known.cloned().unwrap_or(Rows {
                    count: or(1.0),
                    most: self.largest,
                    power: 1,
                    ..Rows::default()
                })
            }
            // Nobody knows how many rounds it takes.
            name if name.starts_with("REC") && name.contains("CTE") => {
                self.plan.open = Some(Open::Rounds);
                Rows {
                    count: or(most.max(1.0)),
                    power: 1,
                    ..Rows::default()
                }
            }
            // The first few rows of each group come out as one list.
            "UNNEST" if first_few(&children).is_some() => {
                let mut child = children.into_iter().next().unwrap_or_default();
                let few = first_few(std::slice::from_ref(&child)).unwrap_or(1.0);
                for field in &mut child.fields {
                    field.once.clear();
                    if field.name == FEW {
                        field.stat = Look::of(&field.stat)
                            .together(1.0 / few)
                            .on(field.stat.clone());
                    }
                }
                self.before_unnest = child.count;
                Rows {
                    count: child.count * few,
                    most: child.most * few,
                    ..child
                }
            }
            // Such as `unnest(x)` or `range(t.x)`, once for each row.
            "UNNEST" | "INOUT_FUNCTION" => {
                self.before_unnest = most;
                self.plan.open = self.plan.open.or(Some(Open::Lists));
                Rows {
                    count: or(most),
                    most: at_most,
                    can_be_none: true,
                    power,
                    theirs: None,
                    fields: joined(&children),
                }
            }
            // Rows that another part of the plan has already.
            "DELIM_SCAN" => Rows {
                count: or(1.0),
                most: self.largest,
                power: 1,
                ..Rows::default()
            },
            // Rows that the query makes itself, such as with `range`.
            _ if children.is_empty() => {
                let mut count = or(1.0).min(MOST);
                // DuckDB says 1 where it does not know, such as for a series of days.
                if count <= 1.0
                    && let Some(function) = operation.text("Function")
                {
                    match self.words.series.filter(|_| function == "GENERATE_SERIES") {
                        Some(series) => count = series.min(MOST),
                        None => self.plan.open = self.plan.open.or(Some(Open::Lists)),
                    }
                }
                if count > 1.0 {
                    self.plan.parts.push(Part {
                        kind: Kind::Through,
                        amount: Amount {
                            bytes: count * 8.0,
                            values: count,
                            extra: 0.0,
                        },
                        growth: Growth::default(),
                        rows: count,
                    });
                }
                Rows {
                    count,
                    ..Rows::default()
                }
            }
            _ => Rows {
                count: or(most),
                most: at_most,
                can_be_none: true,
                power,
                theirs: None,
                fields: joined(&children),
            },
        }
    }

    fn table(&mut self, operation: &Operation) -> Rows {
        let estimate = operation.estimate();
        let mut inputs = self.inputs.iter();
        let found = inputs.find(|input| Some(input.stand_in as f64) == estimate);
        // DuckDB sometimes leaves the number out, for example for a sample.
        let largest = || {
            let inputs = self.inputs.iter();
            inputs.max_by(|one, other| one.table.rows.total_cmp(&other.table.rows))
        };
        let Some(input) = found.or_else(largest) else {
            return Rows::default();
        };
        // The stand-in gives all columns, but the real table only these.
        let fields = fields(input.table).into_iter().enumerate();
        let fields = fields.map(|(place, mut field)| {
            if !input.needed.contains(&place) {
                field.stat.bytes = Some(0.0);
            }
            field
        });
        Rows {
            count: input.table.rows,
            most: input.table.most,
            can_be_none: false,
            power: 1,
            theirs: None,
            fields: fields.collect(),
        }
    }

    /// One row for each different combination.
    fn groups(&mut self, operation: &Operation, child: &Rows, theirs: f64) -> Rows {
        let guess = self.guess(child);
        let groups = operation.list("Groups");
        let mut fields: Vec<Field> = groups.iter().map(|item| guess.item(item)).collect();
        for field in &mut fields {
            field.stat = guess.settled(&field.stat);
        }
        let known = combined(fields.iter().map(|field| field.stat.distinct), child.count);
        let count = known.unwrap_or(theirs).min(child.count);
        let stats: Vec<Stat> = fields.iter().map(|field| field.stat.clone()).collect();
        for (field, sample) in fields.iter_mut().zip(sample::grouped(&stats)) {
            field.stat.sample = sample;
            field.stat.looked = None;
            // A single one is there once. Of several, the same one can be with all others.
            field.stat.common = None;
            if groups.len() == 1 {
                field.stat.distinct = Some(count);
                field.stat.common = Some(1.0 / count.max(1.0));
            }
        }
        is_once(self.sets, fields.iter_mut().collect());
        self.sets += 1;
        let guess = self.guess(child);
        let sums = operation.list("Aggregates").into_iter();
        fields.extend(sums.map(|item| {
            if let Some(few) = few(item) {
                // `arg_min(row, by, 3)`: a list of three rows.
                let stat = guess.item(few).stat;
                let most = stat.points.as_ref().and_then(|points| points.first());
                let rows = (child.count / count.max(1.0)).min(most.copied().unwrap_or(1.0));
                let look = first_argument(&guess, item).map(|each| each.together(rows.max(1.0)));
                return Field {
                    name: FEW.to_owned(),
                    stat: Stat {
                        distinct: None,
                        common: None,
                        ..look.map_or(stat.clone(), |look| look.on(stat))
                    },
                    is_new: true,
                    ..Field::default()
                };
            }
            let kept = ["min(", "max(", "first(", "any_value(", "mode("];
            let inner = kept.iter().find_map(|name| item.strip_prefix(name));
            let inner = inner.map(|inner| guess.item(inner.trim_end_matches(')')).stat);
            let stat = inner.unwrap_or_default();
            let stat = match collected_look(&guess, item, count) {
                Some(look) => look.on(stat),
                None => stat,
            };
            Field {
                name: item.to_owned(),
                stat: Stat {
                    distinct: Some(stat.distinct.unwrap_or(count).min(count.max(1.0))),
                    // Any number of groups can have the same.
                    common: None,
                    looked: None,
                    sample: None,
                    long_in: collected(item, child.count, count).or(stat.long_in),
                    ..stat
                },
                is_new: true,
                ..Field::default()
            }
        }));
        Rows {
            count,
            most: match known {
                Some(_) => (count * child.times()).min(child.most),
                None => child.most,
            },
            can_be_none: child.can_be_none,
            power: child.power,
            theirs: None,
            fields,
        }
    }

    fn join(&mut self, operation: &Operation, children: &[Rows], power: u32) -> Rows {
        let [left, right] = children else {
            return Rows::default();
        };
        // What is left after all conditions but `=`, and at most.
        let (mut others, mut others_most) = (1.0, 1.0_f64);
        let mut keys = Vec::new();
        let mut ranges: Vec<((usize, usize), f64)> = Vec::new();
        for condition in operation.list("Conditions") {
            let Some(condition) = self.condition(condition, left, right) else {
                // Rather too many rows than too few.
                continue;
            };
            if condition.is_equal {
                keys.push(condition);
                continue;
            }
            others_most = others_most.min(condition.most);
            let both = condition.columns.0.zip(condition.columns.1);
            let earlier = ranges
                .iter_mut()
                .find(|(columns, _)| both == Some(*columns));
            match earlier {
                // `a >= b` and `a <= b + 5`: what is above the one and what
                // is above the other overlap.
                Some((_, kept)) => *kept = (*kept + condition.kept - 1.0).max(1e-6),
                None if both.is_some() => ranges.extend(both.map(|it| (it, condition.kept))),
                None => others *= condition.kept,
            }
        }
        others *= ranges.iter().map(|(_, kept)| kept).product::<f64>();
        let is_loose = operation.list("Conditions").len() > keys.len();
        let Matches {
            part: same,
            most: same_most,
            left: lefts_all,
            right: rights_all,
        } = self.matches(&keys, left, right);
        // Then a row on the other side finds one at most.
        let is_once = (
            has_all_of_a_set(&left.fields, keys.iter().filter_map(|key| key.exactly.0)),
            has_all_of_a_set(&right.fields, keys.iter().filter_map(|key| key.exactly.1)),
        );
        let mut pairs = left.count * right.count * same;
        let mut pairs_most = left.most * right.most * same_most;
        for (is_once, other) in [(is_once.0, right), (is_once.1, left)] {
            if is_once {
                (pairs, pairs_most) = (pairs.min(other.count), pairs_most.min(other.most));
            }
        }
        let (inner, inner_most) = (pairs * others, pairs_most * others_most);
        let found = (rights_all / lefts_all).min(1.0);
        let found_right = (lefts_all / rights_all).min(1.0);
        // No more than all rows with one of the other values.
        let at_most = |all: f64, side: &dyn Fn(&Condition) -> Option<f64>| {
            let common = keys.iter().filter_map(side).fold(1.0, f64::min);
            (all * common).min(1.0)
        };
        let join = operation.text("Join Type").unwrap_or("INNER");
        let (count, most, from) = match join {
            "SEMI" => {
                let part = at_most(rights_all, &|key| key.commons.0).max(found);
                (left.count * found, left.most * part, vec![left])
            }
            "ANTI" => (left.count * (1.0 - found).max(0.1), left.most, vec![left]),
            "RIGHT_SEMI" => {
                let part = at_most(lefts_all, &|key| key.commons.1).max(found_right);
                (right.count * found_right, right.most * part, vec![right])
            }
            "RIGHT_ANTI" => (
                right.count * (1.0 - lefts_all / rights_all).max(0.1),
                right.most,
                vec![right],
            ),
            "MARK" | "SINGLE" => (left.count, left.most, vec![left]),
            "LEFT" => (
                inner.max(left.count),
                inner_most.max(left.most),
                vec![left, right],
            ),
            "RIGHT" => (
                inner.max(right.count),
                inner_most.max(right.most),
                vec![left, right],
            ),
            "FULL" | "OUTER" => (
                inner.max(left.count).max(right.count),
                inner_most.max(left.most).max(right.most),
                vec![left, right],
            ),
            _ => (inner, inner_most, vec![left, right]),
        };
        // Rows that find none on the other side are there with nothing from it.
        let alone = |rows: f64, found: f64| rows * (1.0 - found.min(1.0)).max(0.1) / count.max(1.0);
        let (left_less, right_less) = (
            alone(right.count, lefts_all / rights_all),
            alone(left.count, rights_all / lefts_all),
        );
        let missing = match join {
            "LEFT" => [0.0, right_less],
            "RIGHT" => [left_less, 0.0],
            "FULL" | "OUTER" => [left_less, right_less],
            _ => [0.0, 0.0],
        };
        let mut fields = Vec::new();
        for (side, missing) in from.iter().zip(missing) {
            let mut theirs = thin(&side.fields, side.count, count.min(side.count));
            // Each row can be there as often as its key is on the other side.
            let copies = |key: &Condition| match std::ptr::eq(*side, left) {
                true if key.right >= 0.9 * right.count => Some(1.0),
                true => Some(right.count * key.commons.1?),
                false if key.left >= 0.9 * left.count => Some(1.0),
                false => Some(left.count * key.commons.0?),
            };
            let is_other_once = match std::ptr::eq(*side, left) {
                true => is_once.1,
                false => is_once.0,
            };
            let copies = match is_other_once {
                true => Some(1.0),
                false => keys.iter().filter_map(copies).reduce(f64::min),
            };
            for field in &mut theirs {
                // Two sides can come from the same part of a query, with the same sets.
                if from.len() == 2 && (!is_other_once || std::ptr::eq(*side, right)) {
                    field.once.clear();
                }
                let stat = &mut field.stat;
                stat.empty = stat.empty.map(|empty| (empty + missing).min(1.0));
                field.is_joined |= from.len() == 2;
                if from.len() == 2 {
                    let more = copies.map(|it| {
                        let usual = (count / side.count.max(1.0)).max(1.0);
                        (it / usual).max(1.0)
                    });
                    let common = stat.common.zip(more);
                    stat.common = common.map(|(common, more)| (common * more).min(1.0));
                    // The rest of a sample says nothing about how often its rows are there.
                    let copied = more.filter(|more| *more > 1.0);
                    if let (Some(sample), Some(more)) = (&stat.sample, copied) {
                        stat.sample = Some(Arc::new(sample.loosely(more)));
                    }
                    // Nor does it have the rows with nothing from this side.
                    if more.is_none() || missing > 0.0 {
                        stat.sample = None;
                    }
                }
            }
            fields.extend(theirs);
        }
        if from.len() == 2 {
            for key in &keys {
                let places = [
                    key.places.0,
                    key.places.1.map(|place| place + left.fields.len()),
                ];
                for place in places.into_iter().flatten() {
                    let stat = &mut fields[place].stat;
                    let least = key.left.min(key.right);
                    stat.distinct = stat.distinct.map(|all| all.min(least));
                }
            }
        }
        let is_all_with_all = operation.name != "HASH_JOIN";
        // It has to go through all rows with the same key, also if other conditions keep
        // only a few of them.
        let is_looked_at = from.len() == 2 || is_loose;
        if !is_all_with_all && is_looked_at {
            let usual = left.count + right.count;
            let rows = left.count.max(right.count);
            if pairs > usual {
                let times = (pairs_most / pairs).max(1.0);
                self.pairs(Kind::Match, pairs, times, power, rows);
            } else if pairs_most > usual {
                let (bytes, columns) = self.widest;
                let each = bytes.max(10.0 * columns);
                self.plan.hidden += (pairs_most * each).min(MOST);
            }
        }
        let is_filter = from.len() == 1 && is_all_with_all;
        Rows {
            count,
            most,
            can_be_none: left.can_be_none || right.can_be_none || others < 1.0 || found < 0.5,
            power: if is_filter { from[0].power } else { power },
            theirs: None,
            fields,
        }
    }

    /// How often the keys of a join are the same.
    fn matches(&self, keys: &[Condition], left: &Rows, right: &Rows) -> Matches {
        if keys.is_empty() {
            return Matches {
                part: 1.0,
                most: 1.0,
                left: 1.0,
                right: 1.0,
            };
        }
        let all = |side: &dyn Fn(&Condition) -> f64, rows: &Rows| {
            let count = rows.count.max(1.0);
            let keys = keys.iter().map(|key| Some(side(key).min(count)));
            combined(keys, rows.count).unwrap_or(1.0)
        };
        let lefts = all(&|key| key.left, left);
        let rights = all(&|key| key.right, right);
        // Several columns together often say no more than one of them.
        let least = 1.0 / f64::max(lefts, rights).max(1.0);
        let product: f64 = keys.iter().map(|key| key.kept).product();
        let mut part = if keys.len() > 1 {
            product.max(least)
        } else {
            product
        };
        let mut most = keys.iter().map(|key| key.most).fold(1.0, f64::min);
        let one: Vec<&Stat> = keys.iter().map(|key| &key.stats.0).collect();
        let other: Vec<&Stat> = keys.iter().map(|key| &key.stats.1).collect();
        if keys.len() > 1 {
            for (side, rows) in [(&one, left), (&other, right)] {
                let common = self.words.common_together(side, rows.count);
                most = most.min(common.unwrap_or(1.0));
            }
        }
        // In a list with each value once, nothing is common. Otherwise values that are common
        // on both sides meet more often.
        let is_list = lefts >= 0.9 * left.count || rights >= 0.9 * right.count;
        if !is_list {
            let is_with_empty = keys.iter().any(|key| key.is_with_empty);
            if let Some(met) = self.words.meet(&one, &other, is_with_empty)
                && met.is_spread
            {
                part = met.part.unwrap_or(part.min(met.most));
                most = most.min(met.most);
            }
        }
        Matches {
            part,
            most: most.max(part),
            left: lefts,
            right: rights,
        }
    }

    fn condition(&self, text: &str, left: &Rows, right: &Rows) -> Option<Condition> {
        let (ours, theirs) = (self.guess(left), self.guess(right));
        let tree = self.words.read(text);
        if !has_two_sides(text) {
            // It needs both rows, so it is asked for each pair, and nobody can tell.
            return Some(Condition {
                kept: SOME,
                most: 1.0,
                ..Condition::default()
            });
        }
        let (kind, sides) = match &tree {
            Some(tree) if tree["class"] == "COMPARISON" => (
                tree["type"].as_str().unwrap_or_default(),
                (ours.side(&tree["left"]), theirs.side(&tree["right"])),
            ),
            // DuckDB writes names as they are, also those with a space.
            _ => {
                let (one, other) = text.split_once(" = ")?;
                let side =
                    |guess: &Guess<'_>, name| (guess.item(name).stat, find(guess.fields, name));
                ("COMPARE_EQUAL", (side(&ours, one), side(&theirs, other)))
            }
        };
        let ((one, left_place), (other, right_place)) = sides;
        let (one, other) = (ours.settled(&one), theirs.settled(&other));
        // If nothing is known, one of the two is taken for a list in which each
        // value is there once.
        let unknown = left.count.min(right.count).max(1.0);
        let distinct = |stat: &Stat| stat.distinct.unwrap_or(unknown).max(1.0);
        let (many, others) = (distinct(&one), distinct(&other));
        let usual = 1.0 / many.max(others);
        let is_equal = kind == "COMPARE_EQUAL" || kind == "COMPARE_NOT_DISTINCT_FROM";
        let is_known = one.common.is_some() && other.common.is_some();
        // A value is not there more often than the most common one.
        let common = [one.common, other.common].into_iter().flatten();
        let common = common.fold(1.0, f64::min);
        let kept = match kind {
            _ if is_equal => usual.min(common),
            "COMPARE_NOTEQUAL" | "COMPARE_DISTINCT_FROM" => 1.0 - usual,
            _ => match one.points.as_deref().zip(other.points.as_deref()) {
                Some((one, other)) if kind.starts_with("COMPARE_LESS") => is_less(one, other),
                Some((one, other)) if kind.starts_with("COMPARE_GREATER") => is_less(other, one),
                _ => 0.5,
            },
        };
        let base = |guess: &Guess<'_>, side: &str| guess.base(&tree.as_deref()?[side]);
        let exactly = |guess: &Guess<'_>, side: &str| guess.exactly(&tree.as_deref()?[side]);
        Some(Condition {
            kept,
            most: match is_equal {
                true => common.max(kept),
                false if is_known => kept,
                false => 1.0,
            },
            is_equal,
            is_with_empty: kind == "COMPARE_NOT_DISTINCT_FROM",
            left: many,
            right: others,
            commons: (one.common, other.common),
            places: (left_place, right_place),
            exactly: match is_equal && kind != "COMPARE_NOT_DISTINCT_FROM" {
                true => (exactly(&ours, "left"), exactly(&theirs, "right")),
                false => (None, None),
            },
            columns: (base(&ours, "left"), base(&theirs, "right")),
            stats: (one, other),
        })
    }

    /// Each pair is as much to look at as a row of the widest table. There can be `times` as
    /// many of them.
    fn pairs(&mut self, kind: Kind, pairs: f64, times: f64, power: u32, rows: f64) {
        let (bytes, columns) = self.widest;
        let amount = Amount {
            bytes: (pairs * bytes).min(MOST),
            values: (pairs * columns).min(MOST),
            extra: 0.0,
        };
        self.plan.hidden += amount.weight() * (times - 1.0);
        self.plan.parts.push(Part {
            kind,
            amount,
            growth: Growth { power, log: false },
            rows,
        });
    }
}

/// One thing that has to be true for two rows to be joined.
#[derive(Default)]
struct Condition {
    /// Which part of all pairs it is true for, and at most.
    kept: f64,
    most: f64,
    is_equal: bool,
    /// Nothing is the same as nothing here.
    is_with_empty: bool,
    /// How many different values each side has.
    left: f64,
    right: f64,
    places: (Option<usize>, Option<usize>),
    /// The same if it is this column for sure, and a match has something in it.
    exactly: (Option<usize>, Option<usize>),
    /// The column behind each side, also inside of an expression.
    columns: (Option<usize>, Option<usize>),
    /// See `Stat::common`.
    commons: (Option<f64>, Option<f64>),
    stats: (Stat, Stat),
}

/// What all keys of a join say together.
struct Matches {
    /// Which part of all pairs have the same, and at most.
    part: f64,
    most: f64,
    /// How many different ones each side has.
    left: f64,
    right: f64,
}

/// Notes that no two rows have the same in all of these columns.
fn is_once(set: usize, fields: Vec<&mut Field>) {
    let of = fields.len();
    for (member, field) in fields.into_iter().enumerate() {
        field.once.push(Once { set, member, of });
    }
}

/// Whether two rows can not have the same in all of these places.
fn has_all_of_a_set(fields: &[Field], places: impl Iterator<Item = usize>) -> bool {
    let sets = places.flat_map(|place| &fields[place].once);
    let mut found: HashMap<usize, BTreeSet<usize>> = HashMap::new();
    let mut sets = sets.map(|once| {
        let members = found.entry(once.set).or_default();
        members.insert(once.member);
        members.len() == once.of
    });
    sets.any(|is_whole| is_whole)
}

/// Stands for a list with the first rows of a group. What is known about it is
/// how many.
const FEW: &str = "the first few";

/// The last argument of `arg_min(row, by, how many)` or `max(row, how many)`.
fn few(item: &str) -> Option<&str> {
    let by = ["arg_min", "arg_max", "min_by", "max_by"];
    let own = ["min(", "max("];
    let others = match by.iter().any(|name| item.starts_with(name)) {
        true => 2,
        false if own.iter().any(|name| item.starts_with(name)) => 1,
        false => return None,
    };
    let inside = item.split_once('(')?.1.strip_suffix(')')?;
    let mut arguments = inside.rsplit(", ");
    let last = arguments.next()?;
    (arguments.count() == others).then_some(last)
}

fn first_few(children: &[Rows]) -> Option<f64> {
    let mut fields = children.first()?.fields.iter();
    let list = fields.find(|field| field.name == FEW)?;
    list.stat.points.as_ref()?.first().copied()
}

/// `Stat::long_in` for an aggregate that makes `count` rows out of so many.
fn collected(item: &str, rows: f64, count: f64) -> Option<f64> {
    let is_long = inside::collects(item) && rows / count.max(1.0) > LONG;
    is_long.then_some(count)
}

/// How large such a list or text gets, also a short one, and what it looks like.
fn collected_look(guess: &Guess<'_>, item: &str, count: f64) -> Option<Look> {
    let each = inside::collects(item).then(|| first_argument(guess, item));
    Some(each??.together(guess.rows / count.max(1.0)))
}

fn first_argument(guess: &Guess<'_>, item: &str) -> Option<Look> {
    let tree = guess.tree(item)?;
    let given = arguments(&tree).into_iter().next()?;
    Some(Look::of(&guess.side(given).0))
}

/// The plan can call something by another name above it. Then an item is made of columns
/// that are gone, so it is made of what no other item is.
fn made_of(guess: &Guess<'_>, item: &str, items: &[&str]) -> Option<Look> {
    let named = guess
        .tree(item)
        .filter(|_| find(guess.fields, item).is_none())?;
    let mut is_gone = false;
    uses(&named, &mut |parts| {
        is_gone |= !parts.iter().any(|part| find(guess.fields, part).is_some());
    });
    let is_text = is_gone && named["class"] == "FUNCTION" && !guess.is_number(&named);
    let taken: BTreeSet<usize> = items
        .iter()
        .filter_map(|it| find(guess.fields, it))
        .collect();
    let left = guess.fields.iter().enumerate();
    let left = left.filter(|(place, _)| is_text && !taken.contains(place));
    let looks = left.map(|(_, field)| Look::of(&field.stat));
    looks
        .filter(|look| look.bytes.is_some())
        .max_by(|one, other| {
            let bytes = |look: &Look| look.bytes.unwrap_or(0.0);
            bytes(one).total_cmp(&bytes(other))
        })
}

/// The same for an item that is made out of such a list. The name of a list can be gone
/// by then.
fn long_in(guess: &Guess<'_>, item: &str) -> Option<f64> {
    let long = guess.fields.iter().filter_map(|field| field.stat.long_in);
    let least = long.reduce(f64::min)?;
    let is_long = |tree: &Value| guess.side(tree).0.long_in.is_some();
    let tree = guess.tree(item)?;
    inside::passes_on(&tree, &is_long).then_some(least)
}

fn single(guess: &Guess<'_>, item: &str, rows: f64) -> Field {
    let look = collected_look(guess, item, 1.0).unwrap_or_default();
    Field {
        name: item.to_owned(),
        stat: look.on(Stat {
            distinct: Some(1.0),
            long_in: collected(item, rows, 1.0),
            common: Some(1.0),
            ..Stat::default()
        }),
        is_new: true,
        ..Field::default()
    }
}

/// Whether it compares something of one row with something of the other, as in
/// `(a + 1) < (b + 1)`. If a condition needs both rows for one side of it, DuckDB
/// writes `(f(a, b) < 5)` or `f(a, b)`.
fn has_two_sides(text: &str) -> bool {
    const COMPARISONS: [&str; 8] = [
        " = ",
        " != ",
        " < ",
        " > ",
        " <= ",
        " >= ",
        " IS DISTINCT FROM ",
        " IS NOT DISTINCT FROM ",
    ];
    let (mut depth, mut quote) = (0, None);
    text.char_indices().any(|(place, letter)| {
        match (quote, letter) {
            (Some(open), _) if open == letter => quote = None,
            (Some(_), _) => {}
            (None, '\'' | '"') => quote = Some(letter),
            (None, '(') => depth += 1,
            (None, ')') => depth -= 1,
            _ => {}
        }
        let is_outside = depth == 0 && quote.is_none();
        is_outside && COMPARISONS.iter().any(|it| text[place..].starts_with(it))
    })
}

/// Both sides of a join, for conditions that use columns of both.
fn both(children: &[Rows]) -> Rows {
    Rows {
        count: children.iter().map(|rows| rows.count).sum(),
        most: children.iter().map(|rows| rows.most).sum(),
        can_be_none: false,
        power: 1,
        theirs: None,
        fields: joined(children),
    }
}

fn joined(children: &[Rows]) -> Vec<Field> {
    let is_joined = children.len() > 1;
    let fields = children.iter().flat_map(|rows| rows.fields.clone());
    let fields = fields.map(|field| Field {
        is_joined: field.is_joined || is_joined,
        once: Vec::new(),
        ..field
    });
    fields.collect()
}

/// Rows from one or the other.
fn either(children: &[Rows]) -> Vec<Field> {
    let largest = children
        .iter()
        .max_by(|one, other| one.count.total_cmp(&other.count));
    let mut fields = largest.map_or(Vec::new(), |rows| rows.fields.clone());
    let count: f64 = children.iter().map(|rows| rows.count).sum();
    let sides: Vec<_> = children
        .iter()
        .map(|it| (it.count, &it.fields[..]))
        .collect();
    let mut samples = sample::united(&sides).into_iter();
    for (place, field) in fields.iter_mut().enumerate() {
        let others = || {
            let stat = |rows: &'_ Rows| rows.fields.get(place).map(|it| it.stat.clone());
            children.iter().map(move |rows| (rows.count, stat(rows)))
        };
        let own = &mut field.stat;
        // They can have the same values, or all other ones.
        let distinct = others().map(|(_, stat)| stat?.distinct);
        own.distinct = distinct.sum::<Option<f64>>().map(|all| all.min(count));
        let common = others().map(|(rows, stat)| Some(stat?.common? * rows));
        own.common = common.sum::<Option<f64>>().map(|all| all / count.max(1.0));
        field.once.clear();
        own.looked = None;
        own.sample = samples.next().flatten();
    }
    fields
}

/// What each row gets from collecting the rows around it, and how many those are.
fn around(guess: &Guess<'_>, item: &str) -> Option<(Look, f64)> {
    let tree = guess.words.read(item)?;
    let given = arguments(&tree).into_iter().next()?;
    let each = Look::of(&guess.side(given).0);
    let by = tree["partitions"].as_array().into_iter().flatten();
    let by = by.map(|one| guess.settled(&guess.side(one).0).distinct);
    let groups = combined(by, guess.rows).unwrap_or(1.0);
    let count = inside::frame(item)
        .min(guess.rows / groups.max(1.0))
        .max(1.0);
    let look = match item.starts_with("string_agg(") || item.starts_with("group_concat(") {
        true => Look {
            texts: Some(1.0),
            ..each.together(count)
        },
        // The rows next to it have nearly the same.
        false => each.again(count),
    };
    Some((look, count))
}

/// `row_number() OVER (PARTITION BY p …)` counts up to how many rows each `p`
/// has. That tells how many are left after `= 1`.
fn window(guess: &Guess<'_>, item: &str) -> Field {
    let unknown = Field {
        name: item.to_owned(),
        is_new: true,
        ..Field::default()
    };
    if inside::collects(item) {
        let look = around(guess, item);
        return Field {
            stat: look.map_or(Stat::default(), |(look, _)| look.on(Stat::default())),
            ..unknown
        };
    }
    let counts = ["row_number(", "rank(", "dense_rank("];
    if !counts.iter().any(|name| item.starts_with(name)) {
        return unknown;
    }
    let Some(tree) = guess.words.read(item) else {
        return unknown;
    };
    let by: Vec<&Value> = tree["partitions"]
        .as_array()
        .into_iter()
        .flatten()
        .collect();
    let places = by.iter().map(|one| column_exactly(guess.fields, one));
    let places: Option<Vec<usize>> = places.collect();
    let by = by
        .iter()
        .map(|one| guess.settled(&guess.side(one).0).distinct);
    let Some(groups) = combined(by, guess.rows) else {
        return unknown;
    };
    let each = (guess.rows / groups).max(1.0);
    Field {
        stat: Stat {
            distinct: Some(each),
            points: Some([1.0, each + 1.0].into()),
            empty: Some(0.0),
            is_whole: true,
            // Of the others, many rows can have the same.
            common: item.starts_with("row_number(").then_some(1.0 / each),
            ..Stat::default()
        },
        counts: places.filter(|_| item.starts_with("row_number(")),
        ..unknown
    }
}
