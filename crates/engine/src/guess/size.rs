//! How large something is, as a formula: `2·n + 5`, where `n` is the number of rows of an
//! input. Also for what nobody can tell exactly, such as the number of different values in
//! a column, which is somewhere between 1 and `n`.

use std::cell::{Cell, RefCell};
use std::collections::{BTreeMap, HashMap};

use super::{Place, Why};
use crate::complexity::Growth;

/// More loops inside each other than this look the same.
const MOST_POWER: u8 = 40;
/// Longer formulas lose their smallest parts.
const MOST_TERMS: usize = 40;

/// What a filter leaves, as far as anybody knows. No share of a list that is written in
/// code, such as a half, comes out as this, so that the two are never mixed up.
pub(super) const SOME: f64 = 0.51;

/// Something that a size depends on, by its place in `Symbols`.
pub(super) type Symbol = u32;

#[derive(Debug, Clone)]
pub(super) enum Is {
    /// The rows of an input. The only thing that is known to grow.
    Rows(usize),
    /// Its columns. They do not grow.
    Columns(usize),
    /// How many groups there are, or how many different values. Between 1 and `whole`.
    /// If `sure` is set, it is that many.
    Groups { whole: Size, sure: Option<Size> },
    /// How large one of those groups is. All of them together are `whole`.
    Members { groups: Symbol },
    /// The counter of a loop, which goes from 0 to `end`.
    Counter { end: Size },
    /// A number from the data, or one that nobody knows.
    Any(Why, Place),
}

/// One product, such as `n² · log n`: each symbol with its power.
#[derive(Debug, Clone, PartialEq, Eq, PartialOrd, Ord, Default)]
pub(super) struct Term {
    symbols: Vec<(Symbol, u8)>,
    log: bool,
}

/// A sum of products.
#[derive(Debug, Clone, PartialEq, Default)]
pub(super) struct Size(BTreeMap<Term, f64>);

/// The least and the most that something can grow, as a power of `n` and whether there is
/// a `log n` too. Nobody knows the end of something without the second.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) struct Range {
    pub least: (u32, bool),
    pub most: Option<(u32, bool)>,
}

impl Size {
    pub fn of(number: f64) -> Self {
        let mut size = Self::default();
        size.add_term(Term::default(), number);
        size
    }

    pub fn one() -> Self {
        Self::of(1.0)
    }

    pub fn symbol(symbol: Symbol) -> Self {
        let symbols = vec![(symbol, 1)];
        let log = false;
        Self(BTreeMap::from([(Term { symbols, log }, 1.0)]))
    }

    fn add_term(&mut self, term: Term, times: f64) {
        if times == 0.0 || !times.is_finite() {
            return;
        }
        let sum = self.0.entry(term.clone()).or_insert(0.0);
        *sum += times;
        if sum.abs() < 1e-12 {
            self.0.remove(&term);
        }
        if self.0.len() > MOST_TERMS {
            self.0.pop_first();
        }
    }

    /// The number, if it depends on nothing.
    pub fn number(&self) -> Option<f64> {
        match self.0.len() {
            0 => Some(0.0),
            1 => self.0.get(&Term::default()).copied(),
            _ => None,
        }
    }

    /// How many products it has.
    pub fn len(&self) -> usize {
        self.0.len()
    }

    pub fn terms(&self) -> impl Iterator<Item = (&Term, f64)> {
        self.0.iter().map(|(term, times)| (term, *times))
    }

    #[must_use]
    pub fn plus(&self, other: &Self) -> Self {
        let mut sum = self.clone();
        for (term, times) in &other.0 {
            sum.add_term(term.clone(), *times);
        }
        sum
    }

    #[must_use]
    pub fn minus(&self, other: &Self) -> Self {
        self.plus(&other.scaled(-1.0))
    }

    #[must_use]
    pub fn scaled(&self, times: f64) -> Self {
        let terms = self.0.iter().map(|(term, old)| (term.clone(), old * times));
        Self(terms.filter(|(_, times)| *times != 0.0).collect())
    }

    /// Times `log n`. The logarithm itself is in the number that this is scaled with.
    #[must_use]
    pub fn with_log(&self) -> Self {
        let mut all = Self::default();
        for (term, times) in &self.0 {
            let log = term.log || !term.symbols.is_empty();
            let symbols = term.symbols.clone();
            all.add_term(Term { symbols, log }, *times);
        }
        all
    }

    /// The logarithm of something that grows.
    pub fn log_of(&self) -> Self {
        let mut all = Self::default();
        let term = Term {
            symbols: Vec::new(),
            log: self.number().is_none(),
        };
        let times = self.number().map_or(1.0, |number| number.max(2.0).log2());
        all.add_term(term, times);
        all
    }

    /// Divided by another one, if that comes out even.
    pub fn over(&self, other: &Self) -> Option<Self> {
        let mut terms = other.0.iter();
        let (by, times) = terms.next()?;
        if terms.next().is_some() {
            // `(a + b) / (a + b)`
            let ratio = self.0.values().next()? / times;
            let is_same = self.minus(&other.scaled(ratio)).0.is_empty();
            return is_same.then(|| Self::of(ratio));
        }
        let mut all = Self::default();
        for (term, old) in &self.0 {
            let mut symbols: BTreeMap<Symbol, u8> = term.symbols.iter().copied().collect();
            for (symbol, power) in &by.symbols {
                let left = symbols.get(symbol)?.checked_sub(*power)?;
                symbols.insert(*symbol, left);
            }
            symbols.retain(|_, power| *power > 0);
            let term = Term {
                symbols: symbols.into_iter().collect(),
                log: term.log && !by.log,
            };
            all.add_term(term, old / times);
        }
        Some(all)
    }
}

impl Term {
    /// The symbol, if the term is nothing else.
    pub fn only(&self) -> Option<(Symbol, u8)> {
        match (&self.symbols[..], self.log) {
            ([one], false) => Some(*one),
            _ => None,
        }
    }

    fn power(&self, symbol: Symbol) -> u8 {
        let found = self.symbols.iter().find(|(one, _)| *one == symbol);
        found.map_or(0, |(_, power)| *power)
    }

    fn times(&self, other: &Self) -> Self {
        let mut symbols: BTreeMap<Symbol, u8> = self.symbols.iter().copied().collect();
        for (symbol, power) in &other.symbols {
            let sum = symbols.entry(*symbol).or_default();
            *sum = sum.saturating_add(*power).min(MOST_POWER);
        }
        Self {
            symbols: symbols.into_iter().collect(),
            log: self.log || other.log,
        }
    }

    fn without(&self, symbol: Symbol, power: u8) -> Self {
        let mut term = self.clone();
        for (one, old) in &mut term.symbols {
            if *one == symbol {
                *old = old.saturating_sub(power);
            }
        }
        term.symbols.retain(|(_, power)| *power > 0);
        term
    }
}

/// What everything depends on.
#[derive(Default)]
pub(super) struct Symbols {
    all: Vec<Is>,
    /// How far each symbol can grow, as long as nothing changes.
    ranges: RefCell<HashMap<Symbol, Range>>,
    /// How many products were looked at so far, and how many may be. After that, nobody
    /// knows how anything grows.
    pub looked: Cell<usize>,
    most: usize,
}

impl Symbols {
    pub fn new(most: usize) -> Self {
        Self {
            most,
            ..Self::default()
        }
    }

    /// So many products are looked at. Whether that is still allowed.
    fn look(&self, count: usize) -> bool {
        self.looked.set(self.looked.get().saturating_add(count));
        self.looked.get() <= self.most
    }

    pub fn add(&mut self, is: Is) -> Symbol {
        self.look(1);
        self.all.push(is);
        Symbol::try_from(self.all.len() - 1).unwrap_or(Symbol::MAX)
    }

    pub fn get(&self, symbol: Symbol) -> Option<&Is> {
        self.all.get(symbol as usize)
    }

    /// More was put into the groups.
    pub fn grow(&mut self, groups: Symbol, by: &Size) {
        self.ranges.get_mut().clear();
        if let Some(Is::Groups { whole, .. }) = self.all.get_mut(groups as usize) {
            *whole = whole.plus(by);
        }
    }

    pub fn whole(&self, groups: Symbol) -> Size {
        match self.get(groups) {
            Some(Is::Groups { whole, .. }) => whole.clone(),
            _ => Size::one(),
        }
    }

    /// There are really that many groups, because each key is another one.
    pub fn be_sure(&mut self, groups: Symbol, count: &Size) {
        self.ranges.get_mut().clear();
        if let Some(Is::Groups { sure, .. }) = self.all.get_mut(groups as usize) {
            *sure = Some(count.clone());
        }
    }

    pub fn set(&mut self, symbol: Symbol, is: Is) {
        self.ranges.get_mut().clear();
        if let Some(old) = self.all.get_mut(symbol as usize) {
            *old = is;
        }
    }

    pub fn has_counter(&self, size: &Size) -> bool {
        let mut symbols = size.0.keys().flat_map(|term| &term.symbols);
        symbols.any(|(symbol, _)| matches!(self.get(*symbol), Some(Is::Counter { .. })))
    }

    pub fn mentions(&self, size: &Size, symbol: Symbol) -> bool {
        size.0.keys().any(|term| term.power(symbol) > 0)
    }

    pub fn times(&self, one: &Size, other: &Size) -> Size {
        let mut all = Size::default();
        for (a, a_times) in &one.0 {
            for (b, b_times) in &other.0 {
                self.add_product(&mut all, a.times(b), a_times * b_times, 0);
            }
        }
        all
    }

    /// All groups together are the whole, however many there are.
    fn add_product(&self, all: &mut Size, term: Term, times: f64, depth: usize) {
        if !self.look(1 + term.symbols.len() / 4) {
            return;
        }
        for (symbol, _) in &term.symbols {
            if let Some(Is::Members { groups }) = self.get(*symbol)
                && term.power(*groups) > 0
                && depth < 20
            {
                let rest = term.without(*symbol, 1).without(*groups, 1);
                for (part, part_times) in &self.whole(*groups).0 {
                    self.add_product(all, rest.times(part), times * part_times, depth + 1);
                }
                return;
            }
        }
        all.add_term(term, times);
    }

    /// With the middle value for each counter of a loop.
    pub fn settled(&self, size: &Size) -> Size {
        let mut size = size.clone();
        for _ in 0..50 {
            self.look(1 + size.0.len() / 8);
            let counters = size.0.keys().flat_map(|term| &term.symbols);
            let last = counters.map(|(symbol, _)| *symbol);
            let last = last.filter(|symbol| matches!(self.get(*symbol), Some(Is::Counter { .. })));
            // The newest first, because its end can depend on others.
            let Some(symbol) = last.max() else {
                return size;
            };
            let Some(Is::Counter { end }) = self.get(symbol) else {
                return size;
            };
            let middle = end.scaled(0.5);
            size = self.replace(&size, symbol, &middle);
        }
        size
    }

    fn replace(&self, size: &Size, symbol: Symbol, by: &Size) -> Size {
        let mut all = Size::default();
        for (term, times) in &size.0 {
            let power = term.power(symbol);
            let mut one = Size(BTreeMap::from([(term.without(symbol, power), *times)]));
            for _ in 0..power {
                one = self.times(&one, by);
            }
            all = all.plus(&one);
        }
        all
    }

    /// How often something happens, or how much there is of it. A difference of two
    /// counters can be anything up to the larger one, and is not nothing in the middle.
    pub fn amount(&self, size: &Size) -> Size {
        let settled = self.settled(size);
        let positive = settled.0.iter().filter(|(_, times)| **times > 0.0);
        let positive = Size(
            positive
                .map(|(term, times)| (term.clone(), *times))
                .collect(),
        );
        // Compared with what it is made of.
        let parts = Size(
            size.0
                .iter()
                .map(|(term, times)| (term.clone(), times.abs()))
                .collect(),
        );
        let could = self.range(&self.settled(&parts));
        let is = self.range(&positive);
        if positive.0.is_empty() && size.0.is_empty() {
            return positive;
        }
        if is.least.0 < could.least.0 || positive.0.is_empty() {
            let grows = size.0.iter().filter(|(_, times)| **times > 0.0);
            let grows = Size(grows.map(|(term, times)| (term.clone(), *times)).collect());
            let upper = self.settled(&grows);
            return match upper.0.is_empty() {
                true => Size::one(),
                false => upper.scaled(0.3),
            };
        }
        positive
    }

    /// How a size grows with `n`.
    pub fn range(&self, size: &Size) -> Range {
        self.range_within(size, 0)
    }

    fn range_within(&self, size: &Size, depth: usize) -> Range {
        let mut all = Range {
            least: (0, false),
            most: Some((0, false)),
        };
        for (term, _) in size.terms() {
            if !self.look(1 + term.symbols.len() / 4) {
                all.most = None;
                return all;
            }
            let (mut least, mut most) = (0_u32, Some(0_u32));
            for (symbol, power) in &term.symbols {
                let power = u32::from(*power);
                match self.get(*symbol) {
                    Some(Is::Rows(_)) => {
                        least = least.saturating_add(power);
                        most = most.map(|most| most.saturating_add(power));
                    }
                    Some(Is::Columns(_)) => {}
                    Some(Is::Groups {
                        sure: Some(sure), ..
                    }) => {
                        let range = self.end_of(*symbol, sure, depth);
                        least = least.saturating_add(power.saturating_mul(range.least.0));
                        most = up_to(range, power, most);
                    }
                    Some(Is::Groups { whole, .. }) => {
                        most = up_to(self.end_of(*symbol, whole, depth), power, most);
                    }
                    Some(Is::Members { groups }) => {
                        let range = self.end_of(*symbol, &self.whole(*groups), depth);
                        most = up_to(range, power, most);
                    }
                    Some(Is::Counter { end }) => {
                        let range = self.end_of(*symbol, end, depth);
                        least = least.saturating_add(power.saturating_mul(range.least.0));
                        most = up_to(range, power, most);
                    }
                    Some(Is::Any(..)) | None => most = None,
                }
            }
            // The logarithm of the number of groups says nothing.
            let sure_log = term.log && self.is_sure_log(term);
            all.least = all.least.max((least, sure_log));
            let most = most.map(|most| (most, term.log));
            all.most = all.most.zip(most).map(|(one, other)| one.max(other));
        }
        all
    }

    fn is_sure_log(&self, term: &Term) -> bool {
        let mut symbols = term.symbols.iter().map(|(symbol, _)| self.get(*symbol));
        term.symbols.is_empty() || symbols.any(|is| !matches!(is, Some(Is::Groups { .. })))
    }

    /// The range of what a symbol goes up to.
    fn end_of(&self, symbol: Symbol, whole: &Size, depth: usize) -> Range {
        if let Some(known) = self.ranges.borrow().get(&symbol) {
            return *known;
        }
        let range = match depth < 20 {
            true => self.range_within(whole, depth + 1),
            false => Range {
                least: (0, false),
                most: None,
            },
        };
        self.ranges.borrow_mut().insert(symbol, range);
        range
    }

    /// Whether it can be as large as an input.
    pub fn is_large(&self, size: &Size) -> bool {
        self.range(size).most.is_none_or(|(power, _)| power > 0)
    }

    /// Why nobody knows how a size grows: the first symbol in it that is not clear.
    pub fn doubt(&self, size: &Size) -> Option<(Why, Option<Place>)> {
        let symbols = size.0.keys().flat_map(|term| &term.symbols);
        let mut groups = None;
        for (symbol, _) in symbols {
            match self.get(*symbol) {
                Some(Is::Any(why, place)) => return Some((why.clone(), Some(place.clone()))),
                Some(Is::Groups { .. } | Is::Members { .. }) => {
                    groups = Some((Why::Different, None));
                }
                Some(Is::Counter { end }) if groups.is_none() => groups = self.doubt(end),
                _ => {}
            }
        }
        groups
    }

    /// Splits a size into parts that grow alike.
    pub fn by_growth(&self, size: &Size) -> Vec<(Growth, Size)> {
        let mut all: BTreeMap<Growth, Size> = BTreeMap::new();
        for (term, times) in size.terms() {
            let mut one = Size::default();
            one.add_term(term.clone(), times);
            let (power, log) = self.range(&one).least;
            all.entry(Growth { power, log })
                .or_default()
                .add_term(term.clone(), times);
        }
        all.into_iter().collect()
    }

    /// The number for today, if everything in it is known. `of` has the rows and columns
    /// of each input.
    pub fn today(&self, size: &Size, of: &[(Option<f64>, f64)]) -> Option<f64> {
        self.sum_today(size, of, &mut HashMap::new(), 0)
    }

    fn sum_today(
        &self,
        size: &Size,
        of: &[(Option<f64>, f64)],
        known: &mut HashMap<Symbol, Option<f64>>,
        depth: usize,
    ) -> Option<f64> {
        let terms = size.0.iter();
        let numbers =
            terms.map(|(term, times)| Some(times * self.today_of(term, of, known, depth)?));
        numbers.sum()
    }

    fn today_of(
        &self,
        term: &Term,
        of: &[(Option<f64>, f64)],
        known: &mut HashMap<Symbol, Option<f64>>,
        depth: usize,
    ) -> Option<f64> {
        let mut all = 1.0_f64;
        for (symbol, power) in &term.symbols {
            let one = match known.get(symbol) {
                Some(one) => *one,
                None => {
                    let one = self.symbol_today(*symbol, of, known, depth);
                    known.insert(*symbol, one);
                    one
                }
            };
            all *= one?.max(0.0).powi(i32::from(*power));
        }
        if term.log {
            // Whatever is in it, all of them grow with the rows.
            let rows = of.iter().filter_map(|(rows, _)| *rows).fold(2.0, f64::max);
            all *= rows.log2();
        }
        Some(all)
    }

    fn symbol_today(
        &self,
        symbol: Symbol,
        of: &[(Option<f64>, f64)],
        known: &mut HashMap<Symbol, Option<f64>>,
        depth: usize,
    ) -> Option<f64> {
        if depth > 20 {
            return None;
        }
        let mut today = |size: &Size| self.sum_today(size, of, known, depth + 1);
        Some(match self.get(symbol)? {
            Is::Rows(input) => of.get(*input)?.0?,
            Is::Columns(input) => of.get(*input)?.1,
            // Nobody knows how many there are. This is the middle, in a way.
            Is::Groups {
                sure: Some(sure), ..
            } => today(sure)?,
            Is::Groups { whole, .. } => today(whole)?.max(1.0).sqrt(),
            Is::Members { groups } => {
                let whole = today(&self.whole(*groups))?.max(1.0);
                match self.get(*groups)? {
                    Is::Groups {
                        sure: Some(sure), ..
                    } => whole / today(sure)?.max(1.0),
                    _ => whole.sqrt(),
                }
            }
            Is::Counter { end } => today(end)? * 0.5,
            Is::Any(..) => 10.0,
        })
    }
}

fn up_to(end: Range, power: u32, most: Option<u32>) -> Option<u32> {
    Some(most?.saturating_add(power.saturating_mul(end.most?.0)))
}
