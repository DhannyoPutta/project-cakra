//! How often a loop turns that does not go over something, and how often a function calls
//! itself. Only a few ways to write that are known. For all others, nobody knows.

use std::rc::Rc;

use super::Why;
use super::size::Size;
use super::tree::{self, Body, Comparison, Does, Expr, Function, Is as E, Op, While};
use super::value::{Closure, Given, Is, Name, Scope, Value};
use super::walk::{Again, Measure, Reader, Res};

/// How a `for` loop can end before it went over everything.
pub(super) enum Ends<'a> {
    AfterAll,
    /// The first turn is the only one.
    AtOnce,
    /// After a number of turns that is written in the code.
    After(&'a Expr),
    /// When there is enough of something.
    Early,
}

/// For `part = rows[start:start + 100]` in a loop that ends when `part` is empty: the
/// same as going on as long as `start < len(rows)`.
fn pages(test: &Expr, body: &Body) -> Option<Expr> {
    // `not part`, `len(part) == 0`, `part.height == 0`, `part.is_empty()`, `part.empty`
    let empty = match &test.is {
        E::Not(one) => one,
        E::Compare(all, signs) if signs[..] == [Comparison::Same] => match &all[1].is {
            E::Number(number) if *number == 0.0 => &all[0],
            _ => return None,
        },
        _ => test,
    };
    let name = match &empty.is {
        E::Name(name) => name,
        E::Of(of, field) if matches!(&field[..], "height" | "empty") => match &of.is {
            E::Name(name) => name,
            _ => return None,
        },
        E::Call(called, given) => match (&called.is, &given[..]) {
            (E::Of(of, field), []) if field == "is_empty" => match &of.is {
                E::Name(name) => name,
                _ => return None,
            },
            (E::Name(len), [one]) if len == "len" => match &one.value.is {
                E::Name(name) => name,
                _ => return None,
            },
            _ => return None,
        },
        _ => return None,
    };
    let value = body.iter().find_map(|statement| match &statement.does {
        Does::Assign(targets, value) => match &targets[..] {
            [
                Expr {
                    is: E::Name(one), ..
                },
            ] if one == name => Some(value),
            _ => None,
        },
        _ => None,
    })?;
    let (of, start) = match &value.is {
        E::At(of, at) => match &at.is {
            E::Slice([Some(start), Some(_), None]) => (of, start),
            _ => return None,
        },
        E::Call(called, given) => match (&called.is, given.first()) {
            (E::Of(of, slice), Some(start)) if slice == "slice" && given.len() == 2 => {
                (of, &Box::new(start.value.clone()))
            }
            _ => return None,
        },
        _ => return None,
    };
    let of = match &of.is {
        E::Of(of, place) if place == "iloc" => of,
        _ => of,
    };
    let line = test.line;
    let made = |is| Expr { line, is };
    let len = made(E::Name("len".to_owned()));
    let argument = tree::Argument {
        name: None,
        stars: 0,
        value: Expr::clone(of),
    };
    let end = made(E::Call(Box::new(len), vec![argument]));
    Some(made(E::Compare(
        vec![Expr::clone(start), end],
        vec![Comparison::Less],
    )))
}

/// How often a loop turns, the names that count along with how far they go, and what it
/// goes over.
type Turns = (Size, Vec<(String, Size)>, Name);

fn leaves(does: &Does) -> bool {
    matches!(does, Does::Break | Does::Return(_) | Does::Raise(_))
}

/// The test of `if test: break`, and the same for `return`.
fn way_out(does: &Does) -> Option<&Expr> {
    match does {
        Does::If(tests, last) if last.is_empty() => match &tests[..] {
            [(test, body)] if body.last().is_some_and(|last| leaves(&last.does)) => Some(test),
            _ => None,
        },
        _ => None,
    }
}

pub(super) fn ends<'a>(target: &Expr, body: &'a Body) -> Ends<'a> {
    // Of `for i, row in enumerate(rows)`, or of `range`.
    let counter = match &target.is {
        E::Name(name) => Some(name),
        E::Tuple(all) => match all.first().map(|one| &one.is) {
            Some(E::Name(name)) => Some(name),
            _ => None,
        },
        _ => None,
    };
    for statement in body {
        if leaves(&statement.does) {
            return Ends::AtOnce;
        }
        // What comes after this may never be reached.
        if matches!(statement.does, Does::Continue) {
            break;
        }
        let Some(test) = way_out(&statement.does) else {
            continue;
        };
        let E::Compare(all, signs) = &test.is else {
            continue;
        };
        let ([left, right], [sign]) = (&all[..], &signs[..]) else {
            continue;
        };
        use Comparison as C;
        let is_up = matches!(sign, C::Same | C::More | C::MoreOrSame);
        match &left.is {
            E::Name(name) if is_up && Some(name) == counter && is_written(right) => {
                return Ends::After(right);
            }
            // Such as `if len(found) == 10: break`.
            E::Call(called, _) if is_up && matches!(&called.is, E::Name(name) if name == "len") => {
                return Ends::Early;
            }
            E::Name(_) if is_up && is_written(right) && matches!(right.is, E::Number(_)) => {
                return Ends::Early;
            }
            _ => {}
        }
    }
    Ends::AfterAll
}

/// Whether this is a number or a name, and not something that is worked out.
fn is_written(expr: &Expr) -> bool {
    match &expr.is {
        E::Number(_) | E::Name(_) => true,
        E::Binary(_, one, other) => is_written(one) && is_written(other),
        _ => false,
    }
}

/// Whether a function calls itself by its own name.
pub(super) fn calls_itself(function: &Function) -> bool {
    let mut found = false;
    for statement in &function.body {
        tree::walk(statement, &mut |expr| {
            if let E::Call(called, _) = &expr.is {
                found |= match &called.is {
                    E::Name(name) => *name == function.name,
                    E::Of(of, name) => {
                        *name == function.name && matches!(&of.is, E::Name(of) if of == "self")
                    }
                    _ => false,
                };
            }
        });
    }
    found
}

/// What one turn does to a name that a loop watches.
#[derive(Clone, Copy, PartialEq, Debug)]
enum Step {
    /// By at least that much, up or down.
    By(f64),
    /// By something that has a name, such as `i += size`.
    ByName,
    /// It gets a part of what it was.
    Part(f64),
    /// To the middle of two others, or one next to it.
    Middle,
}

/// What a line does to `name` for sure, in every turn.
fn step_of(does: &Does, name: &str) -> Option<Step> {
    let is_it = |expr: &Expr| matches!(&expr.is, E::Name(one) if one == name);
    let by = |op: &Op, by: &Expr| match (op, &by.is) {
        (Op::Add, E::Number(number)) if *number != 0.0 => Some(Step::By(*number)),
        (Op::Subtract, E::Number(number)) if *number != 0.0 => Some(Step::By(-*number)),
        (Op::Add, E::Name(_)) => Some(Step::ByName),
        (Op::Whole | Op::Divide, E::Number(number)) if *number > 1.0 => {
            Some(Step::Part(1.0 / *number))
        }
        (Op::Multiply, E::Number(number)) if *number > 1.0 => Some(Step::Part(*number)),
        (Op::Right, E::Number(number)) if *number >= 1.0 => Some(Step::Part(0.5)),
        (Op::Left, E::Number(number)) if *number >= 1.0 => Some(Step::Part(2.0)),
        _ => None,
    };
    match does {
        Does::Change(target, op, value) if is_it(target) => by(op, value),
        Does::Assign(targets, value) if targets.iter().any(is_it) => match &value.is {
            E::Binary(op, one, other) if is_it(one) => by(op, other),
            // `low = middle + 1`
            E::Binary(Op::Add | Op::Subtract, one, other)
                if matches!(one.is, E::Name(_)) && matches!(other.is, E::Number(_)) =>
            {
                Some(Step::Middle)
            }
            E::Name(_) => Some(Step::Middle),
            _ => None,
        },
        _ => None,
    }
}

/// Every line, also inside others, that gives something new to one of these names.
fn changes<'a>(body: &'a Body, names: &[&str], found: &mut Vec<&'a Does>) {
    for statement in body {
        let one = std::slice::from_ref(statement);
        let mut assigned = super::walk::assigned(one).into_iter();
        if !assigned.any(|name| names.contains(&&name[..])) {
            continue;
        }
        match &statement.does {
            Does::If(tests, last) => {
                tests
                    .iter()
                    .for_each(|(_, body)| changes(body, names, found));
                changes(last, names, found);
            }
            Does::For(one) => changes(&one.body, names, found),
            Does::While(one) => changes(&one.body, names, found),
            does => found.push(does),
        }
    }
}

/// Whether every way through these lines makes a step.
fn always(body: &Body, steps: &dyn Fn(&Does) -> bool) -> bool {
    for statement in body {
        if steps(&statement.does) {
            return true;
        }
        match &statement.does {
            Does::If(tests, last) => {
                let mut bodies = tests.iter().map(|(_, body)| body).chain([last]);
                let leaves = |body: &Body| body.last().is_some_and(|last| self::leaves(&last.does));
                if bodies.all(|body| leaves(body) || always(body, steps)) {
                    return true;
                }
            }
            // The rest is left out in some turns.
            Does::Continue => return false,
            _ => {}
        }
        if has_continue(std::slice::from_ref(statement)) {
            return false;
        }
    }
    false
}

fn has_continue(body: &[tree::Statement]) -> bool {
    body.iter().any(|one| match &one.does {
        Does::Continue => true,
        Does::If(tests, last) => {
            tests.iter().any(|(_, body)| has_continue(body)) || has_continue(last)
        }
        Does::With(_, body) => has_continue(body),
        Does::Try(one) => has_continue(&one.body),
        _ => false,
    })
}

/// The names that a `for` loop counts with, as in `for i in range(n)`.
pub(super) fn counters<'a>(target: &'a Expr, over: &Expr) -> Vec<&'a str> {
    let E::Call(called, _) = &over.is else {
        return Vec::new();
    };
    match (&called.is, &target.is) {
        (E::Name(range), E::Name(name)) if range == "range" => vec![name],
        (E::Name(enumerate), E::Tuple(all)) if enumerate == "enumerate" => {
            let first = all.first().map(|one| &one.is);
            first.map_or(Vec::new(), |first| match first {
                E::Name(name) => vec![name],
                _ => Vec::new(),
            })
        }
        _ => Vec::new(),
    }
}

/// The line that makes a whole number longer in every turn, as `total *= i` does. Python
/// keeps all of its digits, so each turn takes longer than the one before.
pub(super) fn makes_long_number(body: &Body, counters: &[&str]) -> Option<usize> {
    let names = super::walk::assigned(body);
    let names = names.iter().filter(|name| !counters.contains(&&name[..]));
    names.into_iter().find_map(|name| {
        let mut found = Vec::new();
        changes(body, &[name], &mut found);
        let mut lines = found.iter().map(|does| match does {
            Does::Change(_, Op::Multiply, by) if is_whole(by, counters) => Some(by.line),
            Does::Change(_, Op::Left, by) => Some(by.line),
            Does::Assign(_, value) if has_multiple(value, name, counters) => Some(value.line),
            _ => None,
        });
        let first = lines.next()??;
        lines.all(|line| line.is_some()).then_some(first)
    })
}

/// Whether this is a whole number above 1, as far as the code shows it.
fn is_whole(expr: &Expr, counters: &[&str]) -> bool {
    match &expr.is {
        E::Number(number) => *number >= 2.0 && number.fract() == 0.0,
        E::Name(name) => counters.contains(&&name[..]),
        E::Binary(Op::Add | Op::Subtract | Op::Multiply, one, other) => {
            let is_number =
                |expr: &Expr| matches!(expr.is, E::Number(number) if number.fract() == 0.0);
            is_whole(one, counters) && (is_number(other) || is_whole(other, counters))
                || is_number(one) && is_whole(other, counters)
        }
        E::Call(called, _) => matches!(&called.is, E::Name(int) if int == "int" || int == "len"),
        _ => false,
    }
}

/// Such as `name * 3 + 1`.
fn has_multiple(expr: &Expr, name: &str, counters: &[&str]) -> bool {
    let is_it = |expr: &Expr| matches!(&expr.is, E::Name(one) if one == name);
    match &expr.is {
        E::Binary(Op::Multiply, one, other) => {
            is_it(one) && is_whole(other, counters) || is_it(other) && is_whole(one, counters)
        }
        E::Binary(Op::Left, one, _) => is_it(one),
        E::Binary(Op::Add | Op::Subtract | Op::Or | Op::Xor, one, other) => {
            has_multiple(one, name, counters) || has_multiple(other, name, counters)
        }
        _ => false,
    }
}

impl Reader<'_> {
    pub fn turns_of(&mut self, one: &While, scope: &Rc<Scope>) -> Res<Turns> {
        // The checks here take `len` for the one of Python.
        if scope.find("len").is_some() {
            return self.stop(Why::Turns);
        }
        // `while True` with a way out.
        let is_endless = match &one.test.is {
            E::Bool(true) => true,
            E::Number(number) => *number != 0.0,
            _ => false,
        };
        let turns = match is_endless {
            true => {
                let mut found = None;
                for statement in &one.body {
                    if leaves(&statement.does) {
                        return Ok((Size::one(), Vec::new(), None));
                    }
                    if let Some(test) = way_out(&statement.does) {
                        found = self.turns_until(test, false, &one.body, scope)?;
                        if found.is_none()
                            && let Some(test) = pages(test, &one.body)
                        {
                            found = self.turns_until(&test, true, &one.body, scope)?;
                        }
                        if found.is_some() {
                            break;
                        }
                    }
                    if has_continue(std::slice::from_ref(statement)) {
                        break;
                    }
                }
                found
            }
            false => self.turns_until(&one.test, true, &one.body, scope)?,
        };
        match turns {
            Some(turns) => Ok(turns),
            None => self.stop(Why::Turns),
        }
    }

    /// How often a loop turns that goes on as long as this is so, or until it is.
    fn turns_until(
        &mut self,
        test: &Expr,
        while_so: bool,
        body: &Body,
        scope: &Rc<Scope>,
    ) -> Res<Option<Turns>> {
        match &test.is {
            // With another reason to stop, it can only end earlier.
            E::All(all) if while_so => return self.first_of(all, true, body, scope),
            E::Any(all) if !while_so => return self.first_of(all, false, body, scope),
            E::Not(one) => return self.turns_until(one, !while_so, body, scope),
            E::Compare(all, signs) => {
                let ([left, right], [sign]) = (&all[..], &signs[..]) else {
                    return Ok(None);
                };
                return self.turns_between(left, *sign, right, while_so, body, scope);
            }
            _ => {}
        }
        if !while_so {
            return Ok(None);
        }
        // As long as there is something in it, or something to read.
        let over = match &test.is {
            E::Named(_, value) if self.reads(value) => {
                return self.turns_of_reading(value, scope);
            }
            E::Name(_) | E::Of(..) => test,
            E::Call(called, given) if matches!(&called.is, E::Name(name) if name == "len") => {
                match given.first() {
                    Some(one) => &one.value,
                    None => return Ok(None),
                }
            }
            _ => return Ok(None),
        };
        // `chunk = file.read(…)` before the loop and at its end.
        if let E::Name(name) = &over.is {
            for statement in body {
                if let Does::Assign(targets, value) = &statement.does
                    && targets
                        .iter()
                        .any(|one| matches!(&one.is, E::Name(one) if one == name))
                    && self.reads(value)
                {
                    return self.turns_of_reading(value, scope);
                }
            }
        }
        self.turns_of_emptying(over, body, scope)
    }

    fn first_of(
        &mut self,
        all: &[Expr],
        while_so: bool,
        body: &Body,
        scope: &Rc<Scope>,
    ) -> Res<Option<Turns>> {
        // Two places that go through two lists, one step in each turn.
        let mut sum: Option<Turns> = None;
        let mut names = Vec::new();
        for one in all {
            if let E::Compare(sides, _) = &one.is
                && let Some(E::Name(name)) = sides.first().map(|one| &one.is)
            {
                names.push(&name[..]);
            }
        }
        if names.len() == all.len() && names.len() == 2 && names[0] != names[1] {
            let steps = |does: &Does| {
                let step =
                    |name: &&str| matches!(step_of(does, name), Some(Step::By(by)) if by > 0.0);
                names.iter().any(step)
            };
            let mut found = Vec::new();
            changes(body, &names, &mut found);
            if always(body, &steps) && found.iter().all(|does| steps(does)) {
                for one in all {
                    let E::Compare(sides, _) = &one.is else {
                        continue;
                    };
                    let end = self.eval(&sides[1], scope)?;
                    let end = self.as_number(&end);
                    let E::Name(name) = &sides[0].is else {
                        continue;
                    };
                    let (old, mut counters) =
                        sum.map_or((Size::default(), Vec::new()), |(old, all, _)| (old, all));
                    counters.push((name.clone(), end.clone()));
                    sum = Some((old.plus(&end), counters, None));
                }
                return Ok(sum);
            }
        }
        for one in all {
            if let Some((turns, counters, name)) = self.turns_until(one, while_so, body, scope)? {
                let is_whole = all.len() == 1;
                let turns = if is_whole {
                    turns
                } else {
                    self.part_of(&turns)
                };
                return Ok(Some((turns, counters, name)));
            }
        }
        Ok(None)
    }

    fn turns_between(
        &mut self,
        left: &Expr,
        sign: Comparison,
        right: &Expr,
        while_so: bool,
        body: &Body,
        scope: &Rc<Scope>,
    ) -> Res<Option<Turns>> {
        use Comparison as C;
        let sign = match (while_so, sign) {
            (true, sign) => sign,
            (false, C::Less) => C::MoreOrSame,
            (false, C::LessOrSame) => C::More,
            (false, C::More) => C::LessOrSame,
            (false, C::MoreOrSame) => C::Less,
            (false, C::Same) => C::NotSame,
            (false, _) => return Ok(None),
        };
        // `while (line := file.readline()) != ""`
        if sign == C::NotSame
            && let E::Named(_, value) = &left.is
            && self.reads(value)
        {
            return self.turns_of_reading(value, scope);
        }
        // `while len(queue) > 0`
        if let E::Call(called, given) = &left.is
            && matches!(&called.is, E::Name(name) if name == "len")
            && matches!(sign, C::More | C::MoreOrSame | C::NotSame)
            && let [one] = &given[..]
        {
            return self.turns_of_emptying(&one.value, body, scope);
        }
        let (low, high) = match sign {
            C::Less | C::LessOrSame | C::NotSame => (left, right),
            C::More | C::MoreOrSame => (right, left),
            _ => return Ok(None),
        };
        // `low < high`, where one goes up, or the other one down, or both.
        let name = |expr: &Expr| match &expr.is {
            E::Name(name) => Some(name.clone()),
            _ => None,
        };
        let (up, down) = (name(low), name(high));
        let mut found = Vec::new();
        let names: Vec<&str> = up.iter().chain(&down).map(|name| &name[..]).collect();
        changes(body, &names, &mut found);
        if found.is_empty() {
            return Ok(None);
        }
        let step = |does: &Does| {
            let up = up.as_ref().and_then(|name| step_of(does, name));
            let down = down.as_ref().and_then(|name| step_of(does, name));
            match (up, down) {
                (Some(Step::By(by)), _) if by > 0.0 => Some(Step::By(by)),
                (_, Some(Step::By(by))) if by < 0.0 => Some(Step::By(-by)),
                (Some(Step::ByName), _) => Some(Step::ByName),
                (Some(Step::Part(by)), _) if by > 1.0 => Some(Step::Part(by)),
                (_, Some(Step::Part(by))) if by < 1.0 => Some(Step::Part(by)),
                (Some(Step::Middle), _) | (_, Some(Step::Middle)) => Some(Step::Middle),
                _ => None,
            }
        };
        let steps: Option<Vec<Step>> = found.iter().map(|does| step(does)).collect();
        let (Some(steps), true) = (steps, always(body, &|does| step(does).is_some())) else {
            return Ok(None);
        };
        let start = self.eval(low, scope)?;
        let end = self.eval(high, scope)?;
        let (start, end) = (self.as_number(&start), self.as_number(&end));
        let between = end.minus(&start);
        let is_middle = |step: &Step| *step == Step::Middle;
        if steps.iter().any(is_middle) {
            // A binary search: the middle of both has to be worked out in each turn.
            let halves = body.iter().any(|one| match &one.does {
                Does::Assign(_, value) => is_half_of(value, &names),
                _ => false,
            });
            let is_search = halves && names.len() == 2 && steps.iter().all(is_middle);
            let turns = self.symbols.amount(&between).log_of();
            let counters = names.iter().map(|name| ((*name).to_owned(), end.clone()));
            return Ok(is_search.then(|| (turns, counters.collect(), None)));
        }
        if let Some(Step::Part(_)) = steps.iter().find(|step| matches!(step, Step::Part(_))) {
            let is_all = steps.iter().all(|step| matches!(step, Step::Part(_)));
            let turns = self.symbols.amount(&between).log_of();
            return Ok(is_all.then(|| (turns, Vec::new(), None)));
        }
        let mut by = f64::MAX;
        let mut named = false;
        for step in &steps {
            match step {
                Step::By(one) => by = by.min(*one),
                Step::ByName => named = true,
                _ => {}
            }
        }
        let mut turns = match named {
            false => between.scaled(1.0 / by.max(1e-3)),
            true => between.clone(),
        };
        if named {
            // `i += size`, where `size` has to be a number that does not change.
            let sizes = found.iter().filter_map(|does| match does {
                Does::Change(_, _, by) => match &by.is {
                    E::Name(name) => Some(name),
                    _ => None,
                },
                _ => None,
            });
            let Some(size) = sizes.map(|name| scope.find(name)).next().flatten() else {
                return Ok(None);
            };
            let assigned = super::walk::assigned(body);
            let is_fixed = found.len() == 1
                && matches!(found[0], Does::Change(_, _, by)
                    if matches!(&by.is, E::Name(name) if !assigned.contains(name)));
            let size = self.as_number(&size);
            match size.number() {
                Some(number) if is_fixed && number > 0.0 => turns = between.scaled(1.0 / number),
                _ => match between.over(&size) {
                    Some(count) if is_fixed => turns = count,
                    _ => return Ok(None),
                },
            }
        }
        if sign == C::LessOrSame || sign == C::MoreOrSame {
            turns = turns.plus(&Size::one());
        }
        let mut counters = Vec::new();
        if let Some(name) = up.filter(|name| names_step(&found, name)) {
            counters.push((name, end.clone()));
        }
        if let Some(name) = down.filter(|name| names_step(&found, name)) {
            counters.push((name, end));
        }
        // What the end is worked out from says over what it goes.
        let over = match &high.is {
            E::Call(_, given) => given.first().and_then(|one| match &one.value.is {
                E::Name(name) => Some(Rc::from(&name[..])),
                _ => None,
            }),
            _ => None,
        };
        Ok(Some((turns, counters, over)))
    }

    /// `while queue:` with a `pop` in every turn, and nothing new in it.
    fn turns_of_emptying(
        &mut self,
        over: &Expr,
        body: &Body,
        scope: &Rc<Scope>,
    ) -> Res<Option<Turns>> {
        let value = self.eval(over, scope)?;
        let Value::Cell(cell) = value else {
            return Ok(None);
        };
        if self.cells[cell].is == Is::Instance {
            return Ok(None);
        }
        let is_it = |expr: &Expr| match (&expr.is, &over.is) {
            (E::Name(a), E::Name(b)) => a == b,
            (E::Of(a, x), E::Of(b, y)) => {
                x == y && matches!((&a.is, &b.is), (E::Name(a), E::Name(b)) if a == b)
            }
            _ => false,
        };
        let takes = |expr: &Expr| match &expr.is {
            E::Call(called, given) => match &called.is {
                E::Of(of, name) => {
                    is_it(of) && matches!(&name[..], "pop" | "popleft" | "popitem")
                        || matches!(&name[..], "heappop")
                            && given.first().is_some_and(|one| is_it(&one.value))
                }
                E::Name(name) => {
                    name == "heappop" && given.first().is_some_and(|one| is_it(&one.value))
                }
                _ => false,
            },
            _ => false,
        };
        let line_takes = |does: &Does| {
            if let Does::Delete(all) = does
                && let [
                    Expr {
                        is: E::At(of, _), ..
                    },
                ] = &all[..]
            {
                return is_it(of);
            }
            let parts: Vec<&Expr> = match does {
                Does::Assign(_, value) | Does::Expr(value) | Does::Change(_, _, value) => {
                    vec![value]
                }
                _ => Vec::new(),
            };
            let mut found = false;
            for part in parts {
                tree::inside(part, &mut |expr| found |= takes(expr));
            }
            found
        };
        // Whatever else is done with it could put something in.
        let mut others = 0;
        for statement in body {
            tree::walk(statement, &mut |expr| {
                let is_named = match &expr.is {
                    E::Call(called, given) => {
                        let mut on_it = given.iter().any(|one| is_it(&one.value));
                        on_it |= matches!(&called.is, E::Of(of, _) if is_it(of));
                        on_it && !matches!(&called.is, E::Name(name) if name == "len")
                    }
                    _ => false,
                };
                others += usize::from(is_named && !takes(expr));
            });
        }
        let assigned = super::walk::assigned(body);
        let is_new = matches!(&over.is, E::Name(name) if assigned.contains(name));
        if others > 0 || is_new || !always(body, &line_takes) {
            return Ok(None);
        }
        let size = self.size_of_cell(cell);
        let name = self.cells[cell].name.clone();
        let name = name.or_else(|| match &over.is {
            E::Name(name) => Some(Rc::from(&name[..])),
            _ => None,
        });
        Ok(Some((size, Vec::new(), name)))
    }

    /// Whether this reads the next part of a file, or the next item.
    fn reads(&self, value: &Expr) -> bool {
        match &value.is {
            E::Call(called, given) => match &called.is {
                E::Of(_, name) => {
                    name == "readline" || matches!(&name[..], "read" | "read1") && !given.is_empty()
                }
                E::Name(name) => name == "next" && given.len() == 2,
                _ => false,
            },
            _ => false,
        }
    }

    fn turns_of_reading(&mut self, value: &Expr, scope: &Rc<Scope>) -> Res<Option<Turns>> {
        let E::Call(called, given) = &value.is else {
            return Ok(None);
        };
        let of = match &called.is {
            E::Of(of, _) => self.eval(of, scope)?,
            _ => match given.first() {
                Some(one) => self.eval(&one.value, scope)?,
                None => return Ok(None),
            },
        };
        let Some(lines) = self.size(&of) else {
            return Ok(None);
        };
        let is_block = matches!(&called.is, E::Of(_, name) if name != "readline");
        let turns = match given.first().filter(|_| is_block) {
            Some(size) => {
                let size = self.eval(&size.value, scope)?;
                let Some(size) = self.as_number(&size).number() else {
                    return Ok(None);
                };
                lines.scaled(super::files::LINE / size.max(1.0))
            }
            None => lines,
        };
        Ok(Some((turns, Vec::new(), None)))
    }

    // Functions that call themselves

    /// The call inside the function itself.
    pub fn call_again(&mut self, closure: &Rc<Closure>, given: &Given) -> Res<Value> {
        let code = Rc::as_ptr(&closure.code);
        let Some(place) = self.again.iter().rposition(|again| again.code == code) else {
            // Through another function.
            return self.stop(Why::Recursion);
        };
        let size = self.measured(closure, given, self.again[place].measure);
        let share = size
            .and_then(|size| size.over(&self.again[place].whole))
            .and_then(|share| share.number());
        let is_once = self.again[place].loops == self.loops.len();
        // A half or a third. What a filter leaves can be anything.
        let is_part = |share: &f64| {
            let parts = 1.0 / share;
            (1.5..100.0).contains(&parts) && (parts - parts.round()).abs() < 1e-6
        };
        let Some(share) = share.filter(|share| is_part(share) && is_once) else {
            return self.stop(Why::Recursion);
        };
        let again = &mut self.again[place];
        again.shares.push(share);
        again.calls += 1;
        let gives = again.gives.clone();
        // The result of a part is as large as that part of the result.
        Ok(match self.size(&gives) {
            Some(size) if self.symbols.is_large(&size) => {
                self.with_size(&gives, &size.scaled(share))
            }
            _ => gives,
        })
    }

    fn size_or_number(&mut self, value: &Value) -> Option<Size> {
        match value {
            Value::Number(number) => Some(number.size.clone()),
            value => self.size(value),
        }
    }

    /// A function that calls itself for parts of what it gets, such as the two halves of a
    /// list. For anything else, nobody knows how often it does that.
    pub fn divide(&mut self, closure: &Rc<Closure>, given: Given) -> Res<Value> {
        let count = closure.code.parameters.len();
        let pairs = (0..count).flat_map(|low| (0..count).map(move |high| (low, high)));
        let pairs = pairs.filter(|(low, high)| low != high);
        let all = (0..count).map(Measure::Argument);
        let all = all.chain(pairs.map(|(low, high)| Measure::Between(low, high)));
        for measure in all.take(40) {
            let Some(size) = self.measured(closure, &given, measure) else {
                continue;
            };
            if !self.symbols.is_large(&size) || self.symbols.range(&size).most.is_none() {
                continue;
            }
            let start = self.charges.len();
            match self.divide_by(closure, &given, measure, &size) {
                // Maybe another one gets smaller.
                Err(stop) if stop.why == Why::Recursion => {
                    self.charges.truncate(start);
                    self.count()?;
                }
                done => return done,
            }
        }
        self.stop(Why::Recursion)
    }

    fn measured(&mut self, closure: &Closure, given: &Given, by: Measure) -> Option<Size> {
        match by {
            Measure::Argument(place) => {
                let value = argument(closure, given, place).cloned()?;
                self.size_or_number(&value)
            }
            Measure::Between(low, high) => {
                match (
                    argument(closure, given, low)?,
                    argument(closure, given, high)?,
                ) {
                    (Value::Number(low), Value::Number(high)) => Some(high.size.minus(&low.size)),
                    _ => None,
                }
            }
        }
    }

    fn divide_by(
        &mut self,
        closure: &Rc<Closure>,
        given: &Given,
        measure: Measure,
        whole: &Size,
    ) -> Res<Value> {
        // What is left behind when it does not work out.
        let (at, depth) = (self.at, self.depth);
        let (active, running) = (self.active.len(), self.running.len());
        let (loops, again) = (self.loops.len(), self.again.len());
        let done = self.divided(closure, given, measure, whole);
        if done.is_err() {
            (self.at, self.depth) = (at, depth);
            self.active.truncate(active);
            self.running.truncate(running);
            self.loops.truncate(loops);
            self.again.truncate(again);
        }
        done
    }

    fn divided(
        &mut self,
        closure: &Rc<Closure>,
        given: &Given,
        measure: Measure,
        whole: &Size,
    ) -> Res<Value> {
        let start = self.charges.len();
        let mut gives = Value::Unset;
        // Twice, because the first time nobody knows what it returns.
        for _ in 0..2 {
            self.charges.truncate(start);
            self.again.push(Again {
                code: Rc::as_ptr(&closure.code),
                measure,
                whole: whole.clone(),
                loops: self.loops.len(),
                shares: Vec::new(),
                calls: 0,
                gives: gives.clone(),
            });
            let returned = self.run(closure, given.clone());
            let again = self.again.pop();
            gives = returned?;
            let Some(again) = again else {
                return self.stop(Why::Recursion);
            };
            let Some(share) = again.shares.first().copied() else {
                // It can only call itself where these arguments never lead.
                return Ok(gives);
            };
            let is_even = again.shares.iter().all(|one| (one - share).abs() < 0.01);
            if !is_even {
                return self.stop(Why::Recursion);
            }
            self.add_levels(start, again.calls as f64, share, whole)?;
        }
        Ok(gives)
    }

    /// The work of all levels together, from that of the first one.
    fn add_levels(&mut self, start: usize, calls: f64, share: f64, whole: &Size) -> Res<()> {
        // As many as there are pieces at the end, as a power of the whole.
        let pieces = calls.ln() / (1.0 / share).ln();
        let levels = whole.log_of().scaled(1.0 / (1.0 / share).log2());
        for index in start..self.charges.len() {
            let size = self.charges[index].size.clone();
            let mut sum = Size::default();
            for (growth, part) in self.symbols.by_growth(&size) {
                let ratio = calls * share.powi(i32::try_from(growth.power).unwrap_or(i32::MAX));
                sum = sum.plus(&if (ratio - 1.0).abs() < 0.01 {
                    self.symbols.times(&part, &levels)
                } else if ratio < 1.0 {
                    part.scaled(1.0 / (1.0 - ratio))
                } else {
                    let power = pieces.round();
                    if (pieces - power).abs() > 0.01 || !(1.0..=5.0).contains(&power) {
                        return self.stop(Why::Recursion);
                    }
                    let mut all = part;
                    for _ in growth.power..power as u32 {
                        all = self.symbols.times(&all, whole);
                    }
                    all
                });
            }
            self.charges[index].size = sum;
        }
        Ok(())
    }
}

/// Whether one of the lines makes a step for that name.
fn names_step(found: &[&Does], name: &str) -> bool {
    found.iter().any(|does| step_of(does, name).is_some())
}

/// `(low + high) // 2`, or `low + (high - low) // 2`.
fn is_half_of(value: &Expr, names: &[&str]) -> bool {
    let (mut halves, mut seen) = (false, Vec::new());
    tree::inside(value, &mut |expr| match &expr.is {
        E::Binary(Op::Whole | Op::Divide, _, by) => {
            halves |= matches!(by.is, E::Number(number) if number == 2.0);
        }
        E::Binary(Op::Right, _, by) => {
            halves |= matches!(by.is, E::Number(number) if number == 1.0);
        }
        E::Name(name) => seen.push(name.clone()),
        _ => {}
    });
    halves && names.iter().all(|name| seen.iter().any(|one| one == name))
}

fn argument<'a>(closure: &Closure, given: &'a Given, place: usize) -> Option<&'a Value> {
    let parameter = closure.code.parameters.get(place)?;
    let named = given.named(&parameter.name);
    match &closure.owner {
        // `self` is not among them.
        Some(_) => named.or_else(|| given.all.get(place.checked_sub(1)?)),
        None => named.or_else(|| given.all.get(place)),
    }
}
