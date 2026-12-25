//! What does not happen in every turn of a loop: a line that is only for the first turn,
//! something that is worked out once and then kept, and the end of a loop before it went
//! over everything. Each has to be proven by the code. What could be shorter, but is not
//! proven, is a part that nobody knows.

use std::collections::HashMap;
use std::rc::Rc;

use super::size::{Is as SymbolIs, Size, Symbol};
use super::tree::{self, Body, Comparison, Does, Expr, Is as E, Op, Statement};
use super::value::{Closure, Given, Is, Scope, Value};
use super::walk::{Reader, Res};

/// How a loop can end before it went over everything.
pub(super) enum Ends<'a> {
    AfterAll,
    /// The first turn is the only one.
    AtOnce,
    /// After a number of turns that is written in the code.
    After(&'a Expr),
    /// It counts something, and ends when there is enough of it.
    Early,
}

pub(super) fn leaves(does: &Does) -> bool {
    matches!(does, Does::Break | Does::Return(_) | Does::Raise(_))
}

/// Whether every way through these lines leaves the loop.
fn must_leave(body: &[Statement]) -> bool {
    for one in body {
        let is_end = match &one.does {
            Does::If(tests, last) => tests
                .iter()
                .map(|(_, body)| body)
                .chain([last])
                .all(|body| must_leave(body)),
            Does::With(_, body) => must_leave(body),
            does => leaves(does),
        };
        if is_end {
            return true;
        }
        if has_continue(std::slice::from_ref(one)) {
            return false;
        }
    }
    false
}

pub(super) fn has_continue(body: &[Statement]) -> bool {
    body.iter().any(|one| match &one.does {
        Does::Continue => true,
        Does::If(tests, last) => {
            tests.iter().any(|(_, body)| has_continue(body)) || has_continue(last)
        }
        Does::With(_, body) => has_continue(body),
        Does::Match(_, cases) => cases.iter().any(|one| has_continue(&one.body)),
        Does::Try(one) => {
            let handlers = one.handlers.iter().map(|(_, body)| body);
            let mut all = handlers.chain([&one.body, &one.after, &one.last]);
            all.any(|body| has_continue(body))
        }
        _ => false,
    })
}

/// Every statement in these lines, also inside others, but not in other functions.
pub(super) fn statements<'a>(body: &'a [Statement], see: &mut dyn FnMut(&'a Statement)) {
    for one in body {
        see(one);
        match &one.does {
            Does::For(one) => {
                statements(&one.body, see);
                statements(&one.after, see);
            }
            Does::While(one) => {
                statements(&one.body, see);
                statements(&one.after, see);
            }
            Does::If(tests, last) => {
                tests.iter().for_each(|(_, body)| statements(body, see));
                statements(last, see);
            }
            Does::With(_, body) => statements(body, see),
            Does::Match(_, cases) => cases.iter().for_each(|one| statements(&one.body, see)),
            Does::Try(one) => {
                statements(&one.body, see);
                one.handlers
                    .iter()
                    .for_each(|(_, body)| statements(body, see));
                statements(&one.after, see);
                statements(&one.last, see);
            }
            _ => {}
        }
    }
}

/// The names that a loop counts something with, such as `count += 1`.
fn counted(body: &[Statement]) -> Vec<&str> {
    let mut names = Vec::new();
    statements(body, &mut |one| match &one.does {
        Does::Change(target, Op::Add | Op::Subtract, _) => {
            if let E::Name(name) = &target.is {
                names.push(&name[..]);
            }
        }
        Does::Assign(
            targets,
            Expr {
                is: E::Binary(Op::Add | Op::Subtract, one, _),
                ..
            },
        ) => {
            if let (
                [
                    Expr {
                        is: E::Name(name), ..
                    },
                ],
                E::Name(old),
            ) = (&targets[..], &one.is)
                && name == old
            {
                names.push(name);
            }
        }
        _ => {}
    });
    names
}

/// Whether a test in a comprehension keeps those with a low or high number only.
pub(super) fn is_about_counter(test: &Expr, counters: &[&str]) -> bool {
    is_about(test, counters)
}

/// Whether a test is about how far something is: a counter, or how much there is so far.
fn is_about(test: &Expr, counters: &[&str]) -> bool {
    match &test.is {
        E::Name(name) => counters.contains(&&name[..]),
        E::Call(called, given) => {
            let is_len = matches!(&called.is, E::Name(name) if name == "len" || name == "sum");
            is_len && !counters.is_empty() || given.iter().any(|one| is_about(&one.value, counters))
        }
        // `rows[i]` is about the data.
        E::At(..) | E::Of(..) => false,
        E::Any(all) | E::All(all) | E::Compare(all, _) => {
            all.iter().any(|one| is_about(one, counters))
        }
        E::Not(one) | E::Minus(one) | E::Named(_, one) => is_about(one, counters),
        E::Binary(_, one, other) => is_about(one, counters) || is_about(other, counters),
        _ => false,
    }
}

/// Whether this is a number or a name, and not something that is worked out.
fn is_written(expr: &Expr) -> bool {
    match &expr.is {
        E::Number(_) | E::Name(_) => true,
        E::Binary(_, one, other) => is_written(one) && is_written(other),
        _ => false,
    }
}

/// How a loop ends. `counters` go up from 0 and one by one, `others` count in another way.
pub(super) fn ends<'a>(counters: &[&str], others: &[&str], body: &'a [Statement]) -> Ends<'a> {
    if must_leave(body) {
        return Ends::AtOnce;
    }
    let changed = super::walk::assigned(body);
    let mut counts = counted(body);
    for one in body {
        if let Does::If(tests, last) = &one.does
            && last.is_empty()
            && let [(test, body)] = &tests[..]
            && must_leave(body)
            && let E::Compare(all, signs) = &test.is
            && let ([left, right], [sign]) = (&all[..], &signs[..])
            && let E::Name(name) = &left.is
            && counters.contains(&&name[..])
            && !changed.contains(name)
            && matches!(
                sign,
                Comparison::Same | Comparison::More | Comparison::MoreOrSame
            )
            && is_written(right)
        {
            let mut is_fixed = true;
            tree::inside(right, &mut |expr| {
                is_fixed &= !matches!(&expr.is, E::Name(name) if changed.contains(name));
            });
            let is_whole =
                !matches!(right.is, E::Number(number) if number.fract() != 0.0 || number < 0.0);
            if is_fixed && (is_whole || *sign != Comparison::Same) {
                return Ends::After(right);
            }
        }
        // What comes after this may never be reached.
        if has_continue(std::slice::from_ref(one)) {
            break;
        }
    }
    counts.extend(counters);
    counts.extend(others);
    match leaves_early(body, &counts, false) {
        true => Ends::Early,
        false => Ends::AfterAll,
    }
}

/// Whether there is a way out that depends on how far something is.
fn leaves_early(body: &[Statement], counts: &[&str], is_inner: bool) -> bool {
    let is_out = |body: &Body| {
        body.iter().any(|one| match one.does {
            Does::Return(_) => true,
            Does::Break => !is_inner,
            _ => false,
        })
    };
    body.iter().any(|one| match &one.does {
        Does::If(tests, last) => {
            let is_so = tests.iter().any(|(test, _)| is_about(test, counts));
            let mut bodies = tests.iter().map(|(_, body)| body).chain([last]);
            bodies.any(|body| is_so && is_out(body) || leaves_early(body, counts, is_inner))
        }
        Does::With(_, body) => leaves_early(body, counts, is_inner),
        Does::Try(one) => leaves_early(&one.body, counts, is_inner),
        Does::For(one) => leaves_early(&one.body, counts, true),
        Does::While(one) => leaves_early(&one.body, counts, true),
        _ => false,
    })
}

/// `x` or `self.x`, as text.
fn path(expr: &Expr) -> Option<String> {
    match &expr.is {
        E::Name(name) => Some(name.clone()),
        E::Of(of, field) => match &of.is {
            E::Name(name) => Some(format!("{name}.{field}")),
            _ => None,
        },
        _ => None,
    }
}

/// How often lines give something to each name.
pub(super) fn sets(body: &Body, target: Option<&Expr>) -> HashMap<String, usize> {
    let mut found = HashMap::new();
    let mut one = |expr: &Expr| {
        tree::inside(expr, &mut |expr| {
            if let Some(path) = path(expr) {
                *found.entry(path).or_default() += 1;
            }
        });
    };
    target.into_iter().for_each(&mut one);
    statements(body, &mut |statement| match &statement.does {
        Does::Assign(targets, _) => targets.iter().for_each(&mut one),
        Does::Change(target, ..) => one(target),
        Does::For(inner) => one(&inner.target),
        Does::With(items, _) => items
            .iter()
            .filter_map(|(_, name)| name.as_ref())
            .for_each(&mut one),
        Does::Delete(all) => all.iter().for_each(&mut one),
        _ => {}
    });
    found
}

/// The fields that lines give a value to, as `self.x = 1` does. The `None` that a new
/// thing starts with does not count.
pub(super) fn fields(body: &[Statement], found: &mut HashMap<String, usize>) {
    let mut functions = Vec::new();
    statements(body, &mut |one| match &one.does {
        Does::Def(function) => functions.push(function.clone()),
        Does::Class(class) => fields(&class.body, found),
        Does::Assign(targets, value) if !matches!(value.is, E::None) => {
            for target in targets {
                if let E::Of(_, field) = &target.is {
                    *found.entry(field.clone()).or_default() += 1;
                }
            }
        }
        Does::Change(
            Expr {
                is: E::Of(_, field),
                ..
            },
            ..,
        ) => *found.entry(field.clone()).or_default() += 1,
        _ => {}
    });
    for function in functions {
        fields(&function.body, found);
        // Set back to `None` later, it is worked out again.
        if function.name != "__init__" {
            statements(&function.body, &mut |one| {
                if let Does::Assign(targets, Expr { is: E::None, .. }) = &one.does {
                    for target in targets {
                        if let E::Of(_, field) = &target.is {
                            *found.entry(field.clone()).or_default() += 1;
                        }
                    }
                }
            });
        }
    }
}

fn is_same(one: &Expr, other: &Expr) -> bool {
    path(one).is_some_and(|one| path(other).as_ref() == Some(&one))
}

/// Whether these lines put something into a list, set or dict.
fn fills(body: &[Statement], list: &Expr) -> bool {
    let mut is_so = false;
    statements(body, &mut |one| match &one.does {
        Does::Assign(targets, _) => {
            is_so |= targets
                .iter()
                .any(|one| matches!(&one.is, E::At(of, _) if is_same(of, list)));
        }
        Does::Expr(Expr {
            is: E::Call(called, _),
            ..
        }) => {
            is_so |= matches!(&called.is, E::Of(of, name)
                if is_same(of, list) && matches!(&name[..], "add" | "append" | "update" | "setdefault"));
        }
        _ => {}
    });
    is_so
}

/// The dict that lines keep a value of this name in, as `kept[key] = value` does.
fn keeps<'a>(body: &'a [Statement], name: &Expr) -> Option<&'a Expr> {
    let mut found = None;
    statements(body, &mut |one| {
        if let Does::Assign(targets, value) = &one.does {
            let is_it = is_same(value, name) || targets.iter().any(|one| is_same(one, name));
            for target in targets {
                if let (true, E::At(of, _)) = (is_it, &target.is) {
                    found = Some(&**of);
                }
            }
        }
    });
    found
}

/// The name that has nothing yet if this test is so, or if it is not.
fn missing(test: &Expr) -> Option<(&Expr, bool)> {
    match &test.is {
        E::Not(one) => match &one.is {
            E::Name(_) | E::Of(..) => Some((one, true)),
            _ => missing(one).map(|(name, is_so)| (name, !is_so)),
        },
        E::Name(_) | E::Of(..) => Some((test, false)),
        E::Compare(all, signs) => {
            let ([one, other], [sign]) = (&all[..], &signs[..]) else {
                return None;
            };
            if !matches!(other.is, E::None) || !matches!(one.is, E::Name(_) | E::Of(..)) {
                return None;
            }
            match sign {
                Comparison::Is | Comparison::Same => Some((one, true)),
                Comparison::IsNot | Comparison::NotSame => Some((one, false)),
                _ => None,
            }
        }
        _ => None,
    }
}

/// Whether this always gives something, whatever is in the data.
fn is_never_none(expr: &Expr) -> bool {
    match &expr.is {
        E::Number(_) | E::Text(_) | E::Bytes(_) | E::Format(_) | E::Bool(_) => true,
        E::List(_) | E::Tuple(_) | E::Set(_) | E::Dict(_) | E::Comprehension(..) => true,
        E::Binary(..) | E::Compare(..) | E::Not(_) | E::Minus(_) => true,
        E::Call(called, _) => matches!(&called.is, E::Name(name)
            if matches!(&name[..], "sum" | "len" | "sorted" | "list" | "dict" | "set" | "tuple"
                | "float" | "int" | "str" | "abs" | "round" | "frozenset")),
        _ => false,
    }
}

/// What happens less often than the loops around it turn.
pub(super) struct Limit {
    /// The turns of the loops from here on.
    from: usize,
    /// All of them together, for these lines.
    times: Size,
    /// Whether what grows in there also grows less.
    is_exact: bool,
    /// For something that is worked out once, if it turns out that it was.
    pub once: Option<Symbol>,
}

/// For a test, the limits for when it is so and for when it is not.
pub(super) type Limits = (Option<Limit>, Option<Limit>);

impl Reader<'_> {
    /// From now on, until `unlimit`.
    pub fn limit(&mut self, limit: &Limit) {
        for place in limit.from..self.loops.len() {
            let one = &mut self.loops[place];
            self.limits
                .push((place, one.turns.clone(), one.often.clone()));
            let times = match place == limit.from {
                true => limit.times.clone(),
                false => Size::one(),
            };
            match limit.is_exact {
                true => {
                    self.loops[place].turns = times;
                    break;
                }
                false => self.loops[place].often = Some(times),
            }
        }
    }

    pub fn unlimit(&mut self, count: usize) {
        while self.limits.len() > count
            && let Some((place, turns, often)) = self.limits.pop()
        {
            if let Some(one) = self.loops.get_mut(place) {
                (one.turns, one.often) = (turns, often);
            }
        }
    }

    /// How often work happens in the loops around it.
    pub fn often(&self, from: usize) -> Size {
        let inner = self.loops.iter().skip(from);
        inner.fold(Size::one(), |all, one| {
            let turns = one.often.as_ref().unwrap_or(&one.turns);
            self.symbols.times(&all, turns)
        })
    }

    /// Something in the loops from here on happens at most so often as they turn, and
    /// nobody knows how often.
    fn some_turns(&mut self, from: usize) -> Option<Limit> {
        let all = self.often(from);
        if !self.symbols.is_large(&all) {
            return None;
        }
        let whole = self.symbols.amount(&all);
        let symbol = self.symbols.add(SymbolIs::Groups { whole, sure: None });
        Some(Limit {
            from,
            times: Size::symbol(symbol),
            is_exact: false,
            once: Some(symbol),
        })
    }

    fn once(&self, from: usize) -> Option<Limit> {
        (from < self.loops.len()).then(|| Limit {
            from,
            times: Size::one(),
            is_exact: false,
            once: None,
        })
    }

    /// It was proven that this happened once.
    pub fn was_once(&mut self, symbol: Symbol) {
        let one = SymbolIs::Groups {
            whole: Size::one(),
            sure: Some(Size::one()),
        };
        self.symbols.set(symbol, one);
    }

    /// `i == 0` and `i < 10` for the counter of a loop are only so in a few turns.
    pub fn first_turns(&mut self, test: &Expr, scope: &Rc<Scope>) -> Res<Limits> {
        if self.loops.iter().all(|one| one.counter.is_none()) {
            return Ok((None, None));
        }
        let charges = self.charges.len();
        let (left, sign, right) = match &test.is {
            E::Not(one) if matches!(one.is, E::Name(_)) => (&**one, Comparison::Same, None),
            E::Not(one) => {
                let (so, not) = self.first_turns(one, scope)?;
                return Ok((not, so));
            }
            E::Name(_) => (test, Comparison::NotSame, None),
            E::All(all) => {
                for one in all {
                    if let (Some(limit), _) = self.first_turns(one, scope)? {
                        return Ok((Some(limit), None));
                    }
                }
                return Ok((None, None));
            }
            E::Compare(all, signs) => match (&all[..], &signs[..]) {
                ([left, right], [sign]) => (left, *sign, Some(right)),
                _ => return Ok((None, None)),
            },
            _ => return Ok((None, None)),
        };
        // Only for what is quickly worked out, and changes nothing.
        let is_simple = |expr: &Expr| {
            let mut is_so = true;
            tree::inside(expr, &mut |expr| {
                is_so &= matches!(
                    &expr.is,
                    E::Name(_) | E::Number(_) | E::Minus(_) | E::Binary(..)
                ) || matches!(&expr.is, E::Call(called, _) if matches!(&called.is, E::Name(len) if len == "len"));
            });
            is_so
        };
        if !is_simple(left) || right.is_some_and(|right| !is_simple(right)) {
            return Ok((None, None));
        }
        let one = self.eval(left, scope)?;
        let other = match right {
            Some(right) => self.eval(right, scope)?,
            None => Value::exactly(0.0),
        };
        self.charges.truncate(charges);
        let (one, sign, other) = match (self.loop_of(&one), self.loop_of(&other)) {
            (Some(place), None) => (place, sign, other),
            (None, Some(place)) => {
                let sign = match sign {
                    Comparison::Less => Comparison::More,
                    Comparison::LessOrSame => Comparison::MoreOrSame,
                    Comparison::More => Comparison::Less,
                    Comparison::MoreOrSame => Comparison::LessOrSame,
                    sign => sign,
                };
                (place, sign, one)
            }
            _ => return Ok((None, None)),
        };
        let Value::Number(end) = &other else {
            return Ok((None, None));
        };
        let limit = |times: Size| Limit {
            from: one,
            times,
            is_exact: true,
            once: None,
        };
        let before = match end.size.number() {
            Some(number) => Size::of(number.max(1.0)),
            None => end.size.clone(),
        };
        let end = before.plus(&Size::one());
        let is_few = !self.symbols.is_large(&end);
        Ok(match sign {
            Comparison::Same => (Some(limit(Size::one())), None),
            Comparison::NotSame => (None, Some(limit(Size::one()))),
            Comparison::Less if is_few => (Some(limit(before)), None),
            Comparison::LessOrSame if is_few => (Some(limit(end)), None),
            Comparison::More if is_few => (None, Some(limit(end))),
            Comparison::MoreOrSame if is_few => (None, Some(limit(before))),
            _ => (None, None),
        })
    }

    /// The loop that counts with this number.
    fn loop_of(&self, value: &Value) -> Option<usize> {
        let Value::Number(number) = value else {
            return None;
        };
        let mut symbols = number
            .size
            .terms()
            .filter(|(_, times)| (times - 1.0).abs() < 1e-9);
        let symbol = symbols
            .find_map(|(term, _)| term.only().filter(|(_, power)| *power == 1))?
            .0;
        let is_plain = number
            .size
            .terms()
            .all(|(term, _)| term.only().is_none_or(|(one, _)| one == symbol));
        let place = self
            .loops
            .iter()
            .position(|one| one.counter == Some(symbol));
        place.filter(|_| is_plain)
    }

    /// Something that is only worked out when it is not there yet: `if x is None`, with
    /// `x = …` in it, or `if key not in kept`, with `kept[key] = …`. The first limit is for
    /// `body`, the second for what comes after the test.
    pub fn kept(
        &mut self,
        test: &Expr,
        body: &[Statement],
        rest: &[Statement],
        scope: &Rc<Scope>,
    ) -> Res<Limits> {
        if self.loops.is_empty() {
            return Ok((None, None));
        }
        if let E::Compare(all, signs) = &test.is
            && let ([item, list], [sign @ (Comparison::In | Comparison::NotIn)]) =
                (&all[..], &signs[..])
        {
            let is_so = *sign == Comparison::NotIn;
            let lines = if is_so { body } else { rest };
            if !fills(lines, list) {
                return Ok((None, None));
            }
            let charges = self.charges.len();
            let (item, list) = (self.eval(item, scope)?, self.eval(list, scope)?);
            self.charges.truncate(charges);
            let Value::Cell(cell) = list else {
                return Ok((None, None));
            };
            let born = self.cells[cell].born;
            let limit = match self.is_new(&item, born) {
                true => None,
                false => self.some_turns(born),
            };
            return Ok(if is_so { (limit, None) } else { (None, limit) });
        }
        // `if (x := kept.get(key)) is None`
        if let E::Compare(all, signs) = &test.is
            && let (
                [
                    Expr {
                        is: E::Named(name, _),
                        line,
                    },
                    other,
                ],
                [sign],
            ) = (&all[..], &signs[..])
        {
            let name = Expr {
                line: *line,
                is: E::Name(name.clone()),
            };
            let test = Expr {
                line: *line,
                is: E::Compare(vec![name, tree::Expr::clone(other)], vec![*sign]),
            };
            return self.kept_under(&test, body, rest, scope);
        }
        // `if i % 100 == 0 and model is None`
        if let E::All(all) = &test.is {
            for one in all {
                if let (Some(limit), _) = self.kept_under(one, body, &[], scope)? {
                    return Ok((Some(limit), None));
                }
            }
            return Ok((None, None));
        }
        self.kept_under(test, body, rest, scope)
    }

    fn kept_under(
        &mut self,
        test: &Expr,
        body: &[Statement],
        rest: &[Statement],
        scope: &Rc<Scope>,
    ) -> Res<Limits> {
        let Some((name, is_so)) = missing(test) else {
            return Ok((None, None));
        };
        let lines = if is_so { body } else { rest };
        let charges = self.charges.len();
        let limit = if let Some(dict) = keeps(lines, name) {
            let dict = self.eval(dict, scope)?;
            match dict {
                Value::Cell(cell) => self.some_turns(self.cells[cell].born),
                _ => None,
            }
        } else {
            let gives = |lines: &[Statement], is_it: &dyn Fn(&Expr) -> bool| {
                lines.iter().any(|one| {
                    matches!(&one.does, Does::Assign(targets, value)
                        if targets.iter().any(|one| is_same(one, name)) && is_it(value))
                })
            };
            // `if first:` with `first = False` in it.
            let is_flag = matches!(test.is, E::Name(_) | E::Of(..))
                && gives(body, &|value| matches!(value.is, E::Bool(false)));
            if !is_flag && !gives(lines, &|value| !matches!(value.is, E::None)) {
                return Ok((None, None));
            }
            let from = self.set_once(name, scope)?;
            self.charges.truncate(charges);
            let limit = from.and_then(|from| self.some_turns(from));
            let is_none_test = matches!(test.is, E::Compare(..));
            if let Some(Limit {
                once: Some(symbol), ..
            }) = &limit
                && is_none_test
                && gives(lines, &is_never_none)
                && !self.is_field_of_many(name, scope)?
            {
                self.was_once(*symbol);
            }
            if is_flag {
                return Ok((limit, None));
            }
            limit
        };
        self.charges.truncate(charges);
        Ok(if is_so { (limit, None) } else { (None, limit) })
    }

    /// The first of the loops around in which nothing else is given to this name.
    fn set_once(&mut self, name: &Expr, scope: &Rc<Scope>) -> Res<Option<usize>> {
        let Some(path) = path(name) else {
            return Ok(None);
        };
        match &name.is {
            E::Of(of, field) => {
                if self.fields.get(field) != Some(&1) {
                    return Ok(None);
                }
                let of = self.eval(of, scope)?;
                Ok(match of {
                    Value::Cell(cell) if self.cells[cell].is == Is::Instance => {
                        Some(self.cells[cell].born)
                    }
                    _ => None,
                })
            }
            _ => {
                let first = self.running.last().map_or(0, |one| one.born);
                let is_once = |place: &usize| self.loops[*place].sets.get(&path) == Some(&1);
                Ok((first..self.loops.len()).rev().take_while(is_once).last())
            }
        }
    }

    /// Whether the thing in front of the dot stands for many.
    fn is_field_of_many(&mut self, name: &Expr, scope: &Rc<Scope>) -> Res<bool> {
        let E::Of(of, _) = &name.is else {
            return Ok(false);
        };
        let of = self.eval(of, scope)?;
        Ok(!matches!(of, Value::Cell(cell) if !self.cells[cell].is_many))
    }

    /// Whether what was worked out for the first time is there from then on.
    pub fn is_there(&mut self, test: &Expr, is_flag: bool, scope: &Rc<Scope>) -> Res<bool> {
        let Some((name, _)) = missing(test) else {
            return Ok(false);
        };
        let charges = self.charges.len();
        if self.is_field_of_many(name, scope)? {
            return Ok(false);
        }
        let value = self.eval(name, scope)?;
        self.charges.truncate(charges);
        let is_none_test = matches!(&test.is, E::Compare(..));
        Ok(match value {
            // Of `if first:`, and of `if not done:`.
            Value::Bool(Some(value)) => match &test.is {
                E::Name(_) | E::Of(..) => !value || !is_flag,
                E::Not(_) => value,
                _ => true,
            },
            Value::None | Value::Unset | Value::Small(_) | Value::Unknown(_) | Value::Bool(_) => {
                false
            }
            Value::Known(_) | Value::Either(_) => false,
            Value::Object(_) | Value::Function(_) | Value::Class(_) | Value::Frame(_) => true,
            // Zero and an empty list count as nothing.
            _ => is_none_test,
        })
    }

    /// Whether this is another one in each turn of all loops from here on.
    pub fn is_new(&self, value: &Value, from: usize) -> bool {
        let inner = self.loops.iter().skip(from);
        let count = inner
            .filter(|one| self.symbols.is_large(&one.turns))
            .count();
        self.is_different(value) && self.differences(value, 0) >= count
    }

    fn differences(&self, value: &Value, depth: usize) -> usize {
        match value {
            Value::Tuple(all) if depth < 3 => {
                let first = all.iter().take(20);
                first.map(|one| self.differences(one, depth + 1)).sum()
            }
            value => usize::from(self.is_different(value)),
        }
    }

    /// For a function that keeps what it gave, how often it really runs.
    pub fn remembered(&mut self, closure: &Closure, given: &Given) -> Res<Option<Limit>> {
        // Only those of Python itself. Somebody can call their own function `cache`.
        let name = |expr: &Expr| {
            let expr = match &expr.is {
                E::Call(called, _) => called,
                _ => expr,
            };
            let found = |name: &str| match closure.scope.find(name) {
                Some(Value::Known(path)) => Some(path.to_string()),
                _ => None,
            };
            let path = match &expr.is {
                E::Name(name) => found(name)?,
                E::Of(of, name) => match &of.is {
                    E::Name(of) => format!("{}.{name}", found(of)?),
                    _ => return None,
                },
                _ => return None,
            };
            path.strip_prefix("functools.").map(str::to_owned)
        };
        let mut kind = None;
        for decorator in &closure.code.decorators {
            if let Some(name) = name(decorator)
                && matches!(&name[..], "cache" | "lru_cache" | "cached_property")
            {
                // With `maxsize=0` it keeps nothing.
                if let E::Call(_, given) = &decorator.is
                    && let Some(first) = given.first()
                    && matches!(first.value.is, E::Number(number) if number < 1.0)
                {
                    return Ok(None);
                }
                kind = Some(name);
            }
        }
        let Some(kind) = kind else {
            return Ok(None);
        };
        let mut from = closure.born.min(self.loops.len());
        let mut is_many = false;
        if let Some(Value::Cell(owner)) = &closure.owner {
            from = self.cells[*owner].born.min(self.loops.len());
            is_many = self.cells[*owner].is_many;
        }
        let is_open = given.rest.is_some() || given.others.is_some();
        let is_fixed = !is_open
            && given
                .every()
                .all(|one| one.exact().is_some() || one.literal().is_some());
        if !is_many && (kind == "cached_property" || is_fixed) {
            return Ok(self.once(from));
        }
        if !is_open && given.every().any(|one| self.is_new(one, from)) {
            return Ok(None);
        }
        Ok(self.some_turns(from))
    }
}
