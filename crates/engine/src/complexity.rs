//! The complexity score (D6, D14): how heavy work is with today's data, and what
//! happens when the data grows. Only calculates, and looks at nothing.

use std::borrow::Cow;
use std::collections::BTreeMap;
use std::fmt;

use serde::{Deserialize, Serialize};

/// How many bytes a typical value takes. It makes the limits for size and for
/// values agree: 1 GB is about 100 million values.
pub(crate) const PER_VALUE: f64 = 10.0;

/// Where medium, heavy and extreme begin. The same on every computer, so that
/// everyone sees the same grade for the same project.
const BYTES: [f64; 3] = [1e9, 1e11, 1e13];
const CHAIN: [f64; 3] = [20.0, 100.0, 1_000.0];
const EXTERNAL: [f64; 3] = [10.0, 1_000.0, 100_000.0];

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Grade {
    Light,
    Medium,
    Heavy,
    Extreme,
}

impl Grade {
    fn new(number: f64, limits: [f64; 3]) -> Self {
        match limits.iter().filter(|limit| number >= **limit).count() {
            0 => Self::Light,
            1 => Self::Medium,
            2 => Self::Heavy,
            _ => Self::Extreme,
        }
    }
}

impl fmt::Display for Grade {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Self::Light => "light",
            Self::Medium => "medium",
            Self::Heavy => "heavy",
            Self::Extreme => "extreme",
        })
    }
}

/// How work grows with `n`, the number of rows: `n` to a power, and sometimes
/// times `log n`. The larger one grows faster.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Default, Serialize, Deserialize)]
pub struct Growth {
    pub power: u32,
    pub log: bool,
}

impl Growth {
    /// Twice the data, twice the work.
    pub(crate) const ONCE: Self = Self {
        power: 1,
        log: false,
    };

    /// How many times more work there is when `rows` becomes `times` as many.
    fn factor(self, rows: f64, times: f64) -> f64 {
        // With fewer rows, a logarithm says nothing.
        let rows = rows.max(2.0);
        let log = match self.log {
            true => (rows * times).max(2.0).ln() / rows.ln(),
            false => 1.0,
        };
        times.powi(self.power.min(1_000).cast_signed()) * log
    }
}

impl fmt::Display for Growth {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        let raised = |c: char| match c {
            '1' => '¹',
            '2' => '²',
            '3' => '³',
            '0' => '⁰',
            c => char::from_u32(u32::from(c) - u32::from('4') + u32::from('⁴')).unwrap_or(c),
        };
        let n: String = match self.power {
            0 => String::new(),
            1 => "n".to_owned(),
            power => format!(
                "n{}",
                power.to_string().chars().map(raised).collect::<String>()
            ),
        };
        match (&n[..], self.log) {
            ("", false) => write!(f, "O(1)"),
            ("", true) => write!(f, "O(log n)"),
            (n, false) => write!(f, "O({n})"),
            (n, true) => write!(f, "O({n} log n)"),
        }
    }
}

/// How much data something goes through.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub struct Amount {
    pub bytes: f64,
    /// Rows times columns.
    pub values: f64,
    /// What there is to do besides going through the data once, such as sorting
    /// it, as the number of bytes that would take as long to go through.
    pub extra: f64,
}

impl Amount {
    /// One number to compare by, in bytes: the worse of size and values, and
    /// what there is to do besides.
    pub fn weight(self) -> f64 {
        self.through() + self.extra
    }

    /// The worse of size and values, in bytes.
    fn through(self) -> f64 {
        self.bytes.max(self.values * PER_VALUE)
    }

    /// Whether the values say more about the weight than the size. That is so
    /// for many small numbers.
    pub fn is_about_values(self) -> bool {
        Grade::new(self.through(), BYTES) > Grade::new(self.bytes, BYTES)
    }

    pub fn grade(self) -> Grade {
        Grade::new(self.weight(), BYTES)
    }

    /// The same work on the same data so many times.
    fn repeated(self, times: f64) -> Self {
        Self {
            extra: self.extra * times + self.through() * (times - 1.0),
            ..self
        }
    }

    fn times(self, factor: f64) -> Self {
        Self {
            bytes: self.bytes * factor,
            values: self.values * factor,
            extra: self.extra * factor,
        }
    }
}

impl std::iter::Sum for Amount {
    fn sum<I: Iterator<Item = Self>>(all: I) -> Self {
        all.fold(Self::default(), |sum, one| Self {
            bytes: sum.bytes + one.bytes,
            values: sum.values + one.values,
            extra: sum.extra + one.extra,
        })
    }
}

/// What a part of the work is.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Default, Serialize, Deserialize)]
pub enum Kind {
    /// Going through data.
    #[default]
    Through,
    /// Going through every pair of rows.
    Pairs,
    /// Taking a text file apart.
    TextFile,
    /// Finding out what is in a file, each time that DuckDB plans something that reads it.
    /// Like the next one, it takes about as long for few rows as for many.
    Open,
    /// Making the tables and threads for a join or for sorting.
    Begin,
    Sort,
    /// Finding equal values, for a `GROUP BY` or a join.
    Match,
    /// Functions, such as a search in texts.
    Compute,
    /// Writing the result to disk. For a program, writing out the tables that it gets.
    Save,
    /// Making the texts of a result smaller, only in a file of our own.
    Shrink,
    /// Whatever a program did in its last run. Only how long it worked is known.
    Learned,
    /// Python code that goes over things one by one.
    Loops,
    /// Putting rows into groups, in Python.
    Group,
    /// Training a model.
    Fit,
    /// Making a picture.
    Draw,
    /// Python code that sleeps.
    Wait,
}

/// One part of the work of a step, such as reading a table.
#[derive(Debug, Clone, Copy, PartialEq, Serialize, Deserialize)]
pub struct Part {
    pub kind: Kind,
    pub amount: Amount,
    pub growth: Growth,
    /// What `n` is today.
    pub rows: f64,
}

/// How a number of rows is known. The later, the less certain.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Default, Serialize, Deserialize)]
pub enum Basis {
    #[default]
    Counted,
    /// From pieces of the file.
    Sampled,
    /// By DuckDB, for a result that is not there. It can be far off.
    Guessed,
}

/// What is known about the work of one step.
#[derive(Debug, Clone, PartialEq, Default, Serialize, Deserialize)]
pub struct Work {
    /// The rows that go in, from all inputs.
    pub rows: f64,
    /// The columns of the input with the most rows.
    pub columns: usize,
    pub basis: Basis,
    pub parts: Vec<Part>,
    /// Why there can be much more than `parts`, if that is so.
    pub open: Option<Open>,
    /// Set if this comes from the last run and not from the code. One run says
    /// nothing about how the work grows.
    pub learned: Option<Learned>,
    /// It says nothing about the step, so it is not in `amount` and no grade has it. But a
    /// wallet pays for it, see `price`.
    pub starting: Starting,
    /// How it grows by its Python code, if that was read and tells. The weight is a guess
    /// from the code too, unless it is learned.
    #[serde(default)]
    pub by_code: Option<Growth>,
    /// Set if the data is not as large as in the run that it was learned from.
    #[serde(skip)]
    pub since: Option<Since>,
}

/// What a Python step does before its own work begins, learned from the last run. The
/// amounts are bytes that would take as long to go through.
#[derive(Debug, Clone, Copy, PartialEq, Default, Serialize, Deserialize)]
pub struct Starting {
    /// How many times Python starts: once, or for each file of a step with `for_each`.
    pub times: usize,
    /// For starting it and loading packages. It takes as long with any data.
    pub loading: f64,
    /// For reading the input tables, which takes longer with more of them. The data itself
    /// is in `Work::amount`.
    pub reading: f64,
}

impl Starting {
    pub fn plus(self, other: Self) -> Self {
        Self {
            times: self.times + other.times,
            loading: self.loading + other.loading,
            reading: self.reading + other.reading,
        }
    }
}

impl std::iter::Sum for Starting {
    fn sum<I: Iterator<Item = Self>>(all: I) -> Self {
        all.fold(Self::default(), Self::plus)
    }
}

/// How learned work was scaled to other data, as long as nobody knew how it grows.
#[derive(Debug, Clone, Copy, PartialEq)]
pub struct Since {
    /// So many times more data there is now.
    pub times: f64,
    /// So many times more work was counted for that.
    pub counted: f64,
}

/// How the data of a step compares to that of the run it was learned from.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum Learned {
    AsBefore,
    /// There is more or less of it, so the work is a guess.
    Scaled,
}

/// Work of which nobody can say how much it is before it runs.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum Open {
    /// A recursive query goes on until nothing new comes out.
    Rounds,
    /// It makes rows itself, for example out of lists.
    Lists,
    /// A function can do any amount of work for a single row.
    Inside,
    /// A database says how much it reads, but not what it does with it.
    Database,
    /// It has much more data now than in the run it was learned from.
    Larger,
    /// It has several inputs, and nobody knows how much each of them grew since the run it
    /// was learned from.
    Uneven,
    /// It was learned, but nobody knows yet how much data it gets now.
    Unseen,
    /// It mostly waited, and nobody saw for what.
    Waited,
    /// It went over a limit, and nobody saw the rest.
    Limit,
}

impl Work {
    pub fn amount(&self) -> Amount {
        self.amount_at(1.0)
    }

    /// What a wallet pays for it: the amount, and starting.
    pub fn price(&self) -> Amount {
        let amount = self.amount();
        Amount {
            extra: amount.extra + self.starting.loading + self.starting.reading,
            ..amount
        }
    }

    /// The same for a step that runs inside others. Its result is not saved, but they do its
    /// work so many times, and look into its files `opens` times as often as it would alone.
    #[must_use]
    pub(crate) fn inside_others(mut self, copies: f64, opens: f64) -> Self {
        self.parts
            .retain(|part| !matches!(part.kind, Kind::Save | Kind::Shrink));
        for part in &mut self.parts {
            part.amount = part.amount.repeated(match part.kind {
                Kind::Open => opens,
                _ => copies,
            });
        }
        self
    }

    /// What we do for a program ourselves, which is not in what it is measured by.
    pub(crate) fn beside(&self) -> f64 {
        let parts = self.parts.iter();
        let ours = parts.filter(|part| self.learned.is_some() && part.kind == Kind::Save);
        ours.map(|part| part.amount).sum::<Amount>().weight()
    }

    /// The same when the data has `times` as many rows.
    fn amount_at(&self, times: f64) -> Amount {
        let parts = self.parts.iter();
        parts
            .map(|part| part.amount.times(part.growth.factor(part.rows, times)))
            .sum()
    }

    /// What the work consists of and which share each has, the largest first.
    /// Reading a text file counts as going through it, and so does looking what is in a file.
    /// Making texts smaller is a part of saving.
    pub fn shares(&self) -> Vec<(Kind, f64)> {
        let mut all: BTreeMap<Kind, Amount> = BTreeMap::new();
        for part in &self.parts {
            let kind = match part.kind {
                Kind::TextFile | Kind::Open | Kind::Begin => Kind::Through,
                Kind::Shrink => Kind::Save,
                other => other,
            };
            let sum = all.entry(kind).or_default();
            *sum = [*sum, part.amount].into_iter().sum();
        }
        let weights = all.into_iter().map(|(kind, sum)| (kind, sum.weight()));
        let mut shares: Vec<(Kind, f64)> = weights.filter(|(_, weight)| *weight > 0.0).collect();
        let whole: f64 = shares.iter().map(|(_, weight)| weight).sum();
        for (_, share) in &mut shares {
            *share /= whole;
        }
        shares.sort_by(|one, other| other.1.total_cmp(&one.1));
        shares
    }

    pub fn growth(&self) -> Option<Growth> {
        self.by_code
            .or_else(|| self.can_grow().then(|| self.fastest_part()))
    }

    fn fastest_part(&self) -> Growth {
        let growths = self.parts.iter().map(|part| part.growth);
        growths.max().unwrap_or_default()
    }

    /// Whether the weight was only read from code, and never measured.
    pub fn is_guess(&self) -> bool {
        self.by_code.is_some() && self.learned.is_none()
    }

    /// Measured work, with the growth that the code tells. `parts` is what the code says
    /// about its weight, if it can be said with the data of today. If there is other data
    /// than in the run that was measured, the work is scaled by that growth.
    #[must_use]
    pub(crate) fn growing(mut self, growth: Growth, parts: Option<&[Part]>) -> Self {
        self.by_code = Some(growth);
        let parts = parts.unwrap_or_default();
        let whole: f64 = parts.iter().map(|part| part.amount.weight()).sum();
        if let Some(Since { times, counted }) = self.since.take() {
            // Each part of it was smaller then, in its own way.
            let then = parts.iter().map(|part| {
                let rows = part.rows / times;
                part.amount.weight() / part.growth.factor(rows, times)
            });
            let factor = match whole / then.sum::<f64>() {
                factor if whole > 0.0 && factor.is_finite() => factor,
                _ => growth.factor(self.rows / times, times),
            };
            let learned = self.parts.iter_mut();
            for part in learned.filter(|part| part.kind == Kind::Learned) {
                part.amount = part.amount.times(factor / counted);
            }
            // That is known now, however much more data there is.
            self.open = self.open.filter(|open| *open != Open::Larger);
        }
        if whole <= 0.0 || !whole.is_finite() {
            return self;
        }
        let split = |own: Part| {
            let shares = parts.iter().map(move |part| Part {
                amount: own.amount.times(part.amount.weight() / whole),
                growth: part.growth,
                rows: part.rows,
                ..own
            });
            shares.collect::<Vec<_>>()
        };
        let once = Growth::ONCE.min(growth);
        let all = self.parts.into_iter().flat_map(|part| match part.kind {
            Kind::Learned => split(part),
            _ => vec![Part {
                growth: once,
                ..part
            }],
        });
        self.parts = all.collect();
        self
    }

    /// Measured work of a step with several inputs that are not as they were. Only their
    /// sum is known of that run, and a small one that is much larger now hardly shows in it.
    /// So it is at least what the code says about the data of today, which is `guessed`.
    #[must_use]
    pub(crate) fn at_least(mut self, guessed: f64) -> Self {
        self.open = self.open.or(Some(Open::Uneven));
        let learned = self.parts.iter().filter(|part| part.kind == Kind::Learned);
        let own: f64 = learned.map(|part| part.amount.weight()).sum();
        if guessed <= own || !guessed.is_finite() {
            return self;
        }
        let more = Part {
            kind: Kind::Learned,
            amount: Amount {
                extra: guessed - own,
                ..Amount::default()
            },
            growth: self.by_code.unwrap_or_default(),
            rows: self.rows,
        };
        self.parts.push(more);
        self
    }

    /// Whether anything says how the work grows.
    fn can_grow(&self) -> bool {
        self.open.is_none() && self.learned.is_none()
    }

    /// How many times more work there is with twice the data.
    pub fn when_doubled(&self) -> Option<f64> {
        let now = self.amount().weight();
        let is_known = match self.by_code {
            // Otherwise the size of its data is missing, so nobody knows what counts most.
            Some(growth) => self.open.is_none() && self.fastest_part() == growth,
            None => self.can_grow(),
        };
        is_known.then(|| match now > 0.0 {
            true => self.amount_at(2.0).weight() / now,
            false => 1.0,
        })
    }

    /// How much larger the data has to be for this step to be heavier than
    /// `other`, if that ever happens within reason.
    pub fn overtakes(&self, other: &Self) -> Option<f64> {
        const REASON: f64 = 1e6;
        if self.learned.or(other.learned).is_some() || self.by_code.or(other.by_code).is_some() {
            return None;
        }
        let is_heavier =
            |times: f64| self.amount_at(times).weight() > other.amount_at(times).weight();
        if is_heavier(1.0) || !is_heavier(REASON) {
            return None;
        }
        let (mut below, mut above) = (1.0, REASON);
        for _ in 0..60 {
            let middle = f64::sqrt(below * above);
            match is_heavier(middle) {
                true => above = middle,
                false => below = middle,
            }
        }
        Some(above)
    }
}

/// One of the four parts of the grade.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct Axis {
    pub grade: Grade,
    /// Whether that is all. Otherwise it is at least this.
    pub complete: bool,
}

/// What the score is worked out from.
#[derive(Debug, Clone, Default)]
pub struct Load<'a> {
    /// The steps whose work is known.
    pub known: Vec<(&'a str, Cow<'a, Work>)>,
    pub unknown: usize,
    /// The growth of those among the unknown steps of which it is known.
    pub grows: Vec<Growth>,
    /// The number of steps on the longest chain.
    pub chain: usize,
    /// Web files and outside services.
    pub external: usize,
}

impl<'a> Load<'a> {
    pub fn amount(&self) -> Amount {
        self.known.iter().map(|(_, work)| work.amount()).sum()
    }

    /// What a wallet pays for all of them. The grades come from `amount`.
    pub fn price(&self) -> Amount {
        self.known.iter().map(|(_, work)| work.price()).sum()
    }

    /// The part of that which is for starting.
    pub fn starting(&self) -> Starting {
        self.known.iter().map(|(_, work)| work.starting).sum()
    }

    pub fn data(&self) -> Axis {
        Axis {
            grade: self.amount().grade(),
            complete: self.unknown == 0 && self.known.iter().all(|(_, work)| work.open.is_none()),
        }
    }

    pub fn structure(&self) -> Axis {
        Axis {
            grade: Grade::new(self.chain as f64, CHAIN),
            complete: true,
        }
    }

    pub fn external(&self) -> Axis {
        Axis {
            grade: Grade::new(self.external as f64, EXTERNAL),
            complete: true,
        }
    }

    /// Nothing that Cakrawala starts itself costs money yet.
    pub fn money(&self) -> Axis {
        Axis {
            grade: Grade::Light,
            complete: true,
        }
    }

    /// The worst of the four, never an average.
    pub fn overall(&self) -> Axis {
        let all = [self.data(), self.structure(), self.external(), self.money()];
        let grade = all.iter().map(|axis| axis.grade).max();
        let grade = grade.unwrap_or(Grade::Light);
        Axis {
            grade,
            // Nothing is worse than extreme.
            complete: grade == Grade::Extreme || all.iter().all(|axis| axis.complete),
        }
    }

    /// The growth of the fastest-growing step, if it is known of every step.
    pub fn growth(&self) -> Option<Growth> {
        let growths = self.known.iter().map(|(_, work)| work.growth());
        let mut growths: Vec<Growth> = growths.collect::<Option<_>>()?;
        growths.extend(&self.grows);
        (self.unknown == self.grows.len()).then(|| growths.into_iter().max().unwrap_or_default())
    }

    pub fn heaviest(&self) -> Option<(&'a str, &Work)> {
        self.first_by(Work::amount)
    }

    /// The step that costs a wallet the most.
    pub fn dearest(&self) -> Option<(&'a str, &Work)> {
        self.first_by(Work::price)
    }

    fn first_by(&self, amount: fn(&Work) -> Amount) -> Option<(&'a str, &Work)> {
        // The first of several, because `max_by` would take the last.
        self.known
            .iter()
            .rev()
            .max_by(|(_, one), (_, other)| {
                let (one, other) = (amount(one).weight(), amount(other).weight());
                one.total_cmp(&other)
            })
            .map(|(name, work)| (*name, &**work))
    }

    /// The step that grows fastest, and of several the heaviest.
    pub fn fastest(&self) -> Option<(&'a str, &Work)> {
        let fastest = self.known.iter().filter_map(|(_, work)| work.growth());
        let fastest = fastest.max()?;
        let known = self.known.iter().rev();
        let same = known.filter(|(_, work)| work.growth() == Some(fastest));
        let weight = |work: &Work| work.amount().weight();
        let heaviest = same.max_by(|(_, one), (_, other)| weight(one).total_cmp(&weight(other)));
        heaviest.map(|(name, work)| (*name, &**work))
    }

    /// Which part of all the work this is, from 0 to 1.
    pub fn share(&self, work: &Work) -> f64 {
        let all = self.known.iter().map(|(_, work)| work.amount().weight());
        match all.sum::<f64>() {
            0.0 => 0.0,
            all => work.amount().weight() / all,
        }
    }
}

/// The number of steps on the longest chain. Each step comes with the positions
/// of those it waits for, which come before it.
pub(crate) fn longest_chain(waits_for: &[Vec<usize>]) -> usize {
    let mut lengths: Vec<usize> = Vec::new();
    for before in waits_for {
        let longest = before.iter().map(|step| lengths[*step]).max();
        lengths.push(longest.unwrap_or(0) + 1);
    }
    lengths.into_iter().max().unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::*;

    const ONCE: Growth = Growth {
        power: 1,
        log: false,
    };

    fn part(bytes: f64, values: f64, power: u32, log: bool) -> Part {
        Part {
            kind: Kind::Through,
            amount: Amount {
                bytes,
                values,
                extra: 0.0,
            },
            growth: Growth { power, log },
            rows: 30_000.0,
        }
    }

    fn work(parts: Vec<Part>) -> Work {
        Work {
            parts,
            ..Work::default()
        }
    }

    /// Random numbers that are the same in every run.
    struct Random(u64);

    impl Random {
        fn below(&mut self, limit: usize) -> usize {
            self.0 ^= self.0 << 13;
            self.0 ^= self.0 >> 7;
            self.0 ^= self.0 << 17;
            usize::try_from(self.0 % limit as u64).expect("small")
        }

        /// From 1 to 10 to the power of `digits`, small ones as often as large.
        fn number(&mut self, digits: usize) -> f64 {
            10_f64.powf(self.below(1_000) as f64 / 1_000.0 * digits as f64)
        }
    }

    #[test]
    fn a_grade_begins_exactly_at_its_limit() {
        for (gigabytes, grade) in [
            (0.0, Grade::Light),
            (0.999, Grade::Light),
            (1.0, Grade::Medium),
            (99.9, Grade::Medium),
            (100.0, Grade::Heavy),
            (9_999.0, Grade::Heavy),
            (10_000.0, Grade::Extreme),
        ] {
            let size = Amount {
                bytes: gigabytes * 1e9,
                ..Amount::default()
            };
            let values = Amount {
                values: gigabytes * 1e8,
                ..Amount::default()
            };
            assert_eq!((size.grade(), values.grade()), (grade, grade));
        }
        for (chain, external, expected) in [
            (19, 9, Grade::Light),
            (20, 10, Grade::Medium),
            (100, 1_000, Grade::Heavy),
            (1_000, 100_000, Grade::Extreme),
        ] {
            let load = Load {
                chain,
                external,
                ..Load::default()
            };
            assert_eq!(load.structure().grade, expected);
            assert_eq!(load.external().grade, expected);
        }
    }

    #[test]
    fn growth_is_written_as_big_o() {
        for (power, log, expected) in [
            (0, false, "O(1)"),
            (0, true, "O(log n)"),
            (1, false, "O(n)"),
            (1, true, "O(n log n)"),
            (2, false, "O(n²)"),
            (3, true, "O(n³ log n)"),
            (4, false, "O(n⁴)"),
            (10, false, "O(n¹⁰)"),
            (59, false, "O(n⁵⁹)"),
        ] {
            assert_eq!(Growth { power, log }.to_string(), expected);
        }
    }

    /// Beginning takes as long with more rows, and inside other steps it is there more often.
    #[test]
    fn beginning_counts_but_does_not_grow() {
        let begin = Part {
            kind: Kind::Open,
            ..part(60e6, 0.0, 0, false)
        };
        let shrink = Part {
            kind: Kind::Shrink,
            ..part(40e6, 0.0, 1, false)
        };
        let step = work(vec![begin, part(100e6, 0.0, 1, false), shrink]);
        assert_eq!(step.growth(), Some(ONCE));
        assert_eq!(step.when_doubled(), Some(1.7));
        assert_eq!(step.shares()[0], (Kind::Through, 0.8));
        assert_eq!(step.shares()[1], (Kind::Save, 0.2));
        // Three others do its work, and look into its files ten times.
        let inside = step.inside_others(3.0, 10.0).amount();
        assert_eq!(inside.weight(), 900e6);
        // There is not more data because of that.
        assert_eq!(inside.bytes, 160e6);
    }

    #[test]
    fn one_run_says_nothing_about_growth() {
        let learned = Work {
            learned: Some(Learned::AsBefore),
            ..work(vec![part(1e9, 0.0, 0, false)])
        };
        let other = work(vec![part(1e8, 0.0, 2, false)]);
        assert_eq!((learned.growth(), learned.when_doubled()), (None, None));
        assert_eq!(other.overtakes(&learned), None);
        let load = Load {
            known: vec![("a", Cow::Borrowed(&learned)), ("b", Cow::Borrowed(&other))],
            ..Load::default()
        };
        assert_eq!(load.growth(), None);
        // But the grade is all of it.
        assert!(load.overall().complete);
    }

    #[test]
    fn starting_is_in_the_price_and_in_no_grade() {
        let starting = Starting {
            times: 1,
            loading: 2e9,
            reading: 1e9,
        };
        let loads = Work {
            starting,
            ..work(vec![part(1e6, 0.0, 0, false)])
        };
        let works = work(vec![part(5e8, 0.0, 1, false)]);
        let load = Load {
            known: vec![
                ("loads", Cow::Borrowed(&loads)),
                ("works", Cow::Borrowed(&works)),
            ],
            ..Load::default()
        };
        assert_eq!(load.overall().grade, Grade::Light);
        assert_eq!(load.amount().weight(), 501e6);
        assert_eq!(
            (load.price().weight(), load.starting()),
            (3.501e9, starting)
        );
        assert_eq!(load.heaviest().expect("a step").0, "works");
        assert_eq!(load.dearest().expect("a step").0, "loads");
    }

    #[test]
    fn code_tells_how_measured_work_grows() {
        let n = |power| Growth { power, log: false };
        let learned = || Work {
            learned: Some(Learned::AsBefore),
            ..work(vec![Part {
                kind: Kind::Learned,
                ..part(1e9, 0.0, 0, false)
            }])
        };
        // By the code, a fifth of it goes over all pairs.
        let parts = [part(400.0, 0.0, 1, false), part(100.0, 0.0, 2, false)];
        let known = learned().growing(n(2), Some(&parts));
        assert_eq!(known.growth(), Some(n(2)));
        assert_eq!(known.amount().weight().round(), 1e9);
        assert_eq!((known.when_doubled(), known.is_guess()), (Some(2.4), false));
        // Without the size of its data, only the growth is known.
        let known = learned().growing(n(2), None);
        assert_eq!((known.growth(), known.when_doubled()), (Some(n(2)), None));
        let unknown = Load {
            unknown: 1,
            grows: vec![n(3)],
            known: vec![("a", Cow::Borrowed(&known))],
            ..Load::default()
        };
        assert_eq!(unknown.growth(), Some(n(3)));
        assert!(!unknown.overall().complete);
    }

    /// 728 MB with 5,000 rows, and then there are more rows, or fewer.
    #[test]
    fn measured_work_is_scaled_by_the_growth_of_the_code() {
        let pairs = Growth {
            power: 2,
            log: false,
        };
        let learned = |times: f64| {
            let counted = times.max(1.0 / 3.0);
            Work {
                rows: 5_000.0 * times,
                learned: Some(Learned::Scaled),
                open: (times > 3.0).then_some(Open::Larger),
                since: Some(Since { times, counted }),
                ..work(vec![Part {
                    kind: Kind::Learned,
                    ..part(728e6 * counted, 0.0, 0, false)
                }])
            }
        };
        let weight = |work: &Work| work.amount().weight();
        let is = |found: f64, expected: f64| {
            assert!(
                (found / expected - 1.0).abs() < 0.001,
                "{found}, not {expected}"
            );
        };
        is(weight(&learned(2.8).growing(pairs, None)), 5.70752e9);
        let far = learned(120.0).growing(pairs, None);
        is(weight(&far), 10.4832e12);
        assert_eq!((far.amount().grade(), far.open), (Grade::Extreme, None));
        is(weight(&learned(0.1).growing(pairs, None)), 7.28e6);
        // Nobody knows more about what was stopped, however it grows.
        let stopped = Work {
            open: Some(Open::Limit),
            ..learned(120.0)
        };
        assert_eq!(stopped.growing(pairs, None).open, Some(Open::Limit));
        // Today half of it goes over all pairs. With half the rows that was a third.
        let parts = [part(100.0, 0.0, 1, false), part(100.0, 0.0, 2, false)];
        let half = learned(2.0).growing(pairs, Some(&parts));
        is(weight(&half), 728e6 * 200.0 / 75.0);
        // Without its code, it stays as it was.
        is(weight(&learned(120.0)), 728e6 * 120.0);
    }

    /// The numbers of the screens that the owner agreed to.
    #[test]
    fn the_agreed_example_comes_out_as_agreed() {
        let busy = work(vec![part(480e9, 48e9, 1, false)]);
        let similar = work(vec![part(180e9, 18e9, 2, false)]);
        let quiet = work(vec![part(6e6, 6e5, 1, true)]);
        let load = Load {
            known: vec![
                ("busy", Cow::Borrowed(&busy)),
                ("similar", Cow::Borrowed(&similar)),
                ("quiet", Cow::Borrowed(&quiet)),
            ],
            chain: 1,
            ..Load::default()
        };
        assert_eq!(load.overall().grade, Grade::Heavy);
        assert_eq!(load.growth().expect("known").to_string(), "O(n²)");
        assert_eq!(load.heaviest().expect("a step").0, "busy");
        assert_eq!(load.fastest().expect("a step").0, "similar");
        assert_eq!(format!("{:.0}%", load.share(&busy) * 100.0), "73%");
        let times = similar.overtakes(&busy).expect("it does");
        assert_eq!(format!("{times:.1}"), "2.7");
        assert_eq!(busy.overtakes(&similar), None);
        let doubled = |work: &Work| format!("{:.1}", work.when_doubled().expect("known"));
        assert_eq!(doubled(&busy), "2.0");
        assert_eq!(doubled(&similar), "4.0");
        assert_eq!(doubled(&quiet), "2.1");
    }

    #[test]
    fn a_small_step_that_never_catches_up_does_not_overtake() {
        let large = work(vec![part(1e12, 0.0, 1, false)]);
        let small = work(vec![part(1.0, 0.0, 1, true)]);
        assert_eq!(small.overtakes(&large), None);
    }

    #[test]
    fn what_is_not_known_is_never_called_light() {
        let known = work(vec![part(1e3, 0.0, 1, false)]);
        let mut load = Load {
            known: vec![("a", Cow::Borrowed(&known))],
            unknown: 1,
            ..Load::default()
        };
        assert!(!load.overall().complete);
        assert_eq!(load.growth(), None);
        // Nothing can make this worse.
        load.chain = 1_000;
        assert!(load.overall().complete);

        let endless = Work {
            open: Some(Open::Rounds),
            ..known.clone()
        };
        let load = Load {
            known: vec![("a", Cow::Borrowed(&endless)), ("b", Cow::Borrowed(&known))],
            ..Load::default()
        };
        assert_eq!((load.growth(), endless.when_doubled()), (None, None));
        assert!(!load.data().complete);
        assert_eq!(load.fastest().expect("a step").0, "b");
    }

    #[test]
    fn sums_peaks_and_the_grade_match_brute_force() {
        let mut random = Random(42);
        let mut seen = [0; 4];
        for _ in 0..2_000 {
            let steps: Vec<Work> = (0..random.below(4))
                .map(|_| {
                    let parts = (0..=random.below(2)).map(|_| Part {
                        kind: Kind::Sort,
                        amount: Amount {
                            bytes: random.number(14),
                            values: random.number(13),
                            extra: random.number(14),
                        },
                        growth: ONCE,
                        rows: 10.0,
                    });
                    work(parts.collect())
                })
                .collect();
            let names: Vec<String> = (0..steps.len()).map(|step| step.to_string()).collect();
            let load = Load {
                known: names
                    .iter()
                    .map(|name| &name[..])
                    .zip(steps.iter().map(Cow::Borrowed))
                    .collect(),
                unknown: random.below(2),
                grows: Vec::new(),
                chain: random.number(4) as usize,
                external: random.number(6) as usize,
            };

            let (mut bytes, mut values, mut extra, mut peak) = (0.0, 0.0, 0.0, 0.0);
            for step in &steps {
                let (mut own_bytes, mut own_values, mut own_extra) = (0.0, 0.0, 0.0);
                for part in &step.parts {
                    own_bytes += part.amount.bytes;
                    own_values += part.amount.values;
                    own_extra += part.amount.extra;
                }
                bytes += own_bytes;
                values += own_values;
                extra += own_extra;
                let own = f64::max(own_bytes, own_values * 10.0) + own_extra;
                peak = f64::max(peak, own);
            }
            let close = |one: f64, other: f64| (one - other).abs() <= other * 1e-9;
            assert!(close(load.amount().bytes, bytes));
            assert!(close(load.amount().values, values));
            let heaviest = load
                .heaviest()
                .map_or(0.0, |(_, work)| work.amount().weight());
            assert!(close(heaviest, peak));

            // Every limit written out once more, on purpose.
            let level = |is: [bool; 3]| is.iter().filter(|is| **is).count();
            let (chain, external) = (load.chain, load.external);
            let worst = [
                level([
                    f64::max(bytes, values * 10.0) + extra >= 1e9,
                    f64::max(bytes, values * 10.0) + extra >= 100e9,
                    f64::max(bytes, values * 10.0) + extra >= 10e12,
                ]),
                level([chain >= 20, chain >= 100, chain >= 1_000]),
                level([external >= 10, external >= 1_000, external >= 100_000]),
            ];
            let worst = worst.into_iter().max().expect("four");
            let overall = load.overall();
            assert_eq!(overall.grade as usize, worst);
            assert_eq!(overall.complete, load.unknown == 0 || worst == 3);
            seen[worst] += 1;
        }
        assert!(seen.iter().all(|times| *times > 20), "{seen:?}");
    }

    #[test]
    fn the_longest_chain_matches_brute_force() {
        /// Follows every way back to a start.
        fn longest(step: usize, waits_for: &[Vec<usize>]) -> usize {
            let before = waits_for[step].iter();
            1 + before
                .map(|step| longest(*step, waits_for))
                .max()
                .unwrap_or(0)
        }
        let mut random = Random(7);
        for _ in 0..500 {
            let waits_for: Vec<Vec<usize>> = (0..random.below(12))
                .map(|step| (0..step).filter(|_| random.below(4) == 0).collect())
                .collect();
            let all = (0..waits_for.len()).map(|step| longest(step, &waits_for));
            assert_eq!(longest_chain(&waits_for), all.max().unwrap_or(0));
        }
    }
}
