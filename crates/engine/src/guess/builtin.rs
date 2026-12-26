//! What Python itself does: its own functions, lists, dicts, sets, texts and numbers, and
//! what stands between two values.

use std::collections::BTreeSet;
use std::rc::Rc;

use super::Why;
use super::size::{Is as SymbolIs, SOME, Size};
use super::tree::{Expr, Op};
use super::value::{
    Cell, Expression, Given, Holds, Is, Items, Name, Number, Picks, Scope, Series, TEXT, Value,
};
use super::walk::{NS, Reader, Res, both};
use crate::complexity::Kind;

/// The functions of Python. All others are nobody's, unless the code makes them.
const KNOWN: &str = "abs all any ascii bin bool bytes bytearray callable chr classmethod \
    complex delattr dict dir divmod enumerate filter float format frozenset getattr hasattr \
    hash hex id input int isinstance issubclass iter len list map max memoryview min next \
    object oct open ord pow print property range repr reversed round set setattr slice sorted \
    staticmethod str sum super tuple type zip eval exec compile __import__ globals locals vars \
    breakpoint Ellipsis NotImplemented BaseException Exception KeyboardInterrupt StopIteration \
    SystemExit exit quit";

/// Items of something small whose number nobody knows, such as the words in one text.
pub(super) const FEW: f64 = 10.0;

/// Methods of a text or another small value that give several others.
const GIVES_MANY: &str = "split rsplit splitlines partition rpartition keys values items \
    tolist to_list groups groupdict findall elements most_common";

const TAKES_ALL: &str = "builtins.sum builtins.min builtins.max builtins.list builtins.tuple \
    builtins.set builtins.frozenset builtins.dict builtins.sorted polars.concat pandas.concat";

pub(super) fn has(list: &str, name: &str) -> bool {
    list.split_ascii_whitespace().any(|one| one == name)
}

pub(super) fn is_known(name: &str) -> bool {
    has(KNOWN, name) || name.ends_with("Error") || name.ends_with("Warning")
}

/// Whether this goes through all items of what it gets, whatever they are.
pub(super) fn takes_all(function: &Value) -> bool {
    match function {
        Value::Known(path) => has(TAKES_ALL, path),
        Value::Method(method) => &*method.1 == "join",
        _ => false,
    }
}

impl Reader<'_> {
    // Going over something

    pub fn iterate(&mut self, value: &Value) -> Res<Items> {
        let few = |item| Items {
            size: Some(Size::of(FEW)),
            item,
            name: None,
        };
        let value = self.finished(value.clone())?;
        Ok(match &value {
            Value::Items(items) => Items {
                size: items.size.clone(),
                item: items.item.clone(),
                name: items.name.clone(),
            },
            Value::Cell(cell) => {
                let size = Some(self.size_of_cell(*cell));
                let found = &self.cells[*cell];
                let item = match found.is {
                    Is::List | Is::Tuple | Is::Deque => found.item.clone(),
                    Is::Set | Is::Dict if found.key.is_none() && !found.fields.is_empty() => {
                        Some(Value::text())
                    }
                    Is::Set | Is::Dict => found.key.clone().or_else(|| found.item.clone()),
                    Is::Instance => return Ok(few(Value::VALUE)),
                };
                let item = item.unwrap_or(Value::VALUE);
                let name = found.name.clone();
                Items { size, item, name }
            }
            Value::Tuple(all) => {
                let mut item = Value::Unset;
                for one in all.iter() {
                    item = self.join(&item, one);
                }
                let size = Some(Size::of(all.len() as f64));
                let name = None;
                Items { size, item, name }
            }
            Value::Text(size, _) => Items {
                size: Some(size.clone()),
                item: Value::VALUE,
                name: None,
            },
            Value::Frame(frame) if frame.pandas => Items {
                size: Some(frame.columns.clone()),
                item: Value::text(),
                name: None,
            },
            Value::Frame(frame) => Items {
                size: Some(frame.columns.clone()),
                item: super::tables::column(frame),
                name: frame.name.clone(),
            },
            Value::Series(series) if series.holds == Holds::Groups => {
                return self.stop(Why::Different);
            }
            Value::Series(series) => Items {
                size: Some(series.rows.clone()),
                item: Value::VALUE,
                name: series.name.clone(),
            },
            Value::Array(shape) => {
                let size = shape.first().cloned();
                let item = match shape.get(1..) {
                    Some(rest) if !rest.is_empty() => Value::Array(rest.into()),
                    _ => Value::VALUE,
                };
                let name = None;
                Items { size, item, name }
            }
            Value::Grouped(grouped) => {
                let part = super::tables::group(grouped);
                Items {
                    size: Some(Size::symbol(grouped.groups)),
                    item: Value::Tuple([Value::VALUE, part].into()),
                    name: grouped.frame.name.clone(),
                }
            }
            Value::File(Some(content)) => Items {
                size: Some(content.lines.clone()),
                item: Value::text(),
                name: content.name.clone(),
            },
            Value::File(None) => return self.stop(Why::Holds("this file".to_owned())),
            Value::Tree(size, name) => Items {
                size: Some(size.clone()),
                item: Value::ROW,
                name: name.clone(),
            },
            Value::Unknown(unknown) if self.is_large(&value) => {
                return self.stop(Why::Holds(unknown.name.to_string()));
            }
            Value::Object(object) if self.is_large(&value) => {
                return self.stop(Why::Holds(object.path.to_string()));
            }
            // `for ax in axes.flat`
            Value::Object(object) if is_drawing(object) => few(value.clone()),
            Value::Method(method) if matches!(&method.0, Value::Object(object) if is_drawing(object)) => {
                few(method.0.clone())
            }
            Value::Known(path) if path.starts_with("string.") => Items {
                size: Some(Size::of(50.0)),
                item: Value::VALUE,
                name: None,
            },
            _ => few(Value::VALUE),
        })
    }

    /// The items of something that ends.
    pub fn all_of(&mut self, value: &Value) -> Res<(Size, Value, Name)> {
        let items = self.iterate(value)?;
        match items.size {
            Some(size) => Ok((size, items.item, items.name)),
            None => self.stop(Why::Turns),
        }
    }

    /// Calls a function for each of so many things. Returns what the calls give.
    pub fn each_call(
        &mut self,
        turns: &Size,
        name: Name,
        function: &Value,
        given: &Given,
    ) -> Res<Value> {
        let mut gives = Value::VALUE;
        let scope = Scope::inside(None);
        self.repeat(turns, name, &BTreeSet::new(), &scope, &mut |reader| {
            gives = reader.call(function, given.clone())?;
            Ok(())
        })?;
        Ok(gives)
    }

    /// `n log n` for that many things, each of which takes so many nanoseconds to compare.
    pub fn sort(&mut self, size: &Size, each: f64, name: Name) {
        self.charge(Kind::Sort, &size.with_log().scaled(each * NS), name);
    }

    /// How many different ones there are among so many.
    pub fn different(&mut self, size: &Size, item: &Value) -> Size {
        if !self.symbols.is_large(size) {
            return size.clone();
        }
        let whole = self.symbols.amount(size);
        if self.is_different(item) {
            return whole;
        }
        let groups = SymbolIs::Groups { whole, sure: None };
        Size::symbol(self.symbols.add(groups))
    }

    // Parts of something

    pub fn item(&mut self, of: &Value, at: &Expr, key: &Value) -> Res<Value> {
        Ok(match of {
            Value::Cell(cell) => match self.cells[*cell].is {
                Is::List | Is::Tuple | Is::Deque => {
                    let found = &self.cells[*cell];
                    if let (Some(fixed), Some(place)) = (&found.fixed, key.exact()) {
                        let place = match place < 0.0 {
                            true => fixed.len() as f64 + place,
                            false => place,
                        };
                        if let Some(value) = fixed.get(place as usize) {
                            return Ok(value.clone());
                        }
                    }
                    found.item.clone().unwrap_or(Value::VALUE)
                }
                Is::Instance => return self.stop_at_call("__getitem__"),
                Is::Dict | Is::Set => self.under(*cell, key)?,
            },
            Value::Tuple(all) => {
                if let Some(place) = key.exact() {
                    let place = match place < 0.0 {
                        true => all.len() as f64 + place,
                        false => place,
                    };
                    if let Some(value) = all.get(place as usize) {
                        return Ok(value.clone());
                    }
                }
                self.iterate(of)?.item
            }
            Value::Method(method) if matches!(&method.0, Value::Object(object) if is_drawing(object)) => {
                method.0.clone()
            }
            Value::Frame(_) | Value::Series(_) | Value::Grouped(_) | Value::Method(_) => {
                return self.table_item(of, at, key);
            }
            Value::Array(shape) => return self.array_item(shape, at, key),
            Value::Tree(size, name) => match key.literal() {
                Some(_) => Value::Tree(size.clone(), name.clone()),
                None => Value::ROW,
            },
            Value::Known(path) if path.starts_with("os.environ") => Value::text(),
            Value::Known(path) if path.starts_with("numpy.") => match self.is_large(key) {
                true => return self.stop_at_call(path),
                false => Value::VALUE,
            },
            // `list[int]` and the like.
            Value::Known(_) | Value::Class(_) => of.clone(),
            Value::Unknown(unknown) => match self.is_large(of) {
                true => return self.stop(Why::Holds(unknown.name.to_string())),
                false => of.clone(),
            },
            Value::Object(object) if is_drawing(object) => of.clone(),
            Value::Object(object) => match self.is_large(of) {
                true => return self.stop(Why::Holds(object.path.to_string())),
                false => Value::VALUE,
            },
            _ => Value::VALUE,
        })
    }

    /// What a dict has under a key.
    fn under(&mut self, cell: usize, key: &Value) -> Res<Value> {
        let literal = key.literal();
        if let Some(value) = literal.and_then(|name| self.cells[cell].fields.get(name)) {
            return Ok(value.clone());
        }
        if let Some(makes) = self.cells[cell].makes.clone() {
            let is_new = self.cells[cell].item.is_none() || literal.is_some();
            if is_new {
                let new = self.call(&makes, Given::default())?;
                self.insert(cell, key, Some(&new));
            } else {
                let item = self.cells[cell].item.clone();
                self.insert(cell, key, item.as_ref());
            }
        }
        if let Some(value) = literal.and_then(|name| self.cells[cell].fields.get(name)) {
            return Ok(value.clone());
        }
        let mut value = self.cells[cell].item.clone().unwrap_or(Value::Unset);
        let fields: Vec<Value> = self.cells[cell].fields.values().cloned().collect();
        for field in fields {
            value = self.join(&value, &field);
        }
        Ok(match value {
            Value::Unset => Value::VALUE,
            value => value,
        })
    }

    /// `x[a:b:c]`
    pub fn slice(
        &mut self,
        of: &Value,
        parts: &[Option<Box<Expr>>; 3],
        scope: &Rc<Scope>,
    ) -> Res<Value> {
        let mut values = [None, None, None];
        for (value, part) in values.iter_mut().zip(parts) {
            if let Some(part) = part {
                *value = Some(self.eval(part, scope)?);
            }
        }
        let of = match of {
            // `df.iloc[a:b]`
            Value::Method(method) if &*method.1 == "iloc" || &*method.1 == "loc" => &method.0,
            of => of,
        };
        if let Value::Unknown(unknown) = of {
            return match self.is_large(of) {
                true => self.stop(Why::Holds(unknown.name.to_string())),
                false => Ok(of.clone()),
            };
        }
        let Some(whole) = self.size(of) else {
            return Ok(Value::VALUE);
        };
        let size = self.length(&whole, &values);
        if let Value::Tuple(all) = of
            && let (Some(from), None, None) = (&values[0], &values[1], &values[2])
            && let Some(from) = from.exact().filter(|from| *from >= 0.0)
        {
            return Ok(Value::Tuple(
                all.iter().skip(from as usize).cloned().collect(),
            ));
        }
        if let Value::Cell(_) | Value::Text(..) = of {
            self.charge(Kind::Loops, &size.scaled(2.0 * NS), None);
        }
        if let Value::Cell(cell) = of
            && self.cells[*cell].is == Is::Instance
        {
            return self.stop_at_call("__getitem__");
        }
        Ok(self.with_size(of, &size))
    }

    /// How many are left of `whole` between two places.
    pub fn length(&mut self, whole: &Size, parts: &[Option<Value>; 3]) -> Size {
        let [start, stop, step] = parts;
        if !self.symbols.is_large(whole) {
            return whole.clone();
        }
        let part = |value: &Option<Value>| match value {
            None | Some(Value::None) => Ok(None),
            Some(Value::Number(number)) => Ok(Some(number.size.clone())),
            Some(_) => Err(()),
        };
        let (Ok(start), Ok(stop)) = (part(start), part(stop)) else {
            return self.part_of(whole);
        };
        // A place from the end.
        let is_back = |size: &Size| size.number().is_some_and(|number| number < 0.0);
        let from_end = |size: Size| match is_back(&size) {
            true => whole.plus(&size),
            false => size,
        };
        let size = match (start, stop) {
            (None, None) => whole.clone(),
            (start, stop) => {
                let start = start.map_or_else(Size::default, from_end);
                let stop = stop.map_or_else(|| whole.clone(), from_end);
                // `x[i:i + 10]`, `x[:i]`, `x[i:]`
                let size = stop.minus(&start);
                match size.number() {
                    Some(number) => Size::of(number.max(0.0)),
                    None => {
                        let size = self.symbols.amount(&size);
                        // Never more than there are.
                        let (one, all) = (self.symbols.range(&size), self.symbols.range(whole));
                        match one.most.is_none() || one.most > all.most {
                            true => self.part_of(whole),
                            false => size,
                        }
                    }
                }
            }
        };
        match step.as_ref().map(Value::exact) {
            Some(Some(step)) if step != 0.0 => size.scaled(1.0 / step.abs()),
            None => size,
            Some(_) if matches!(step, Some(Value::None)) => size,
            Some(_) => self.part_of(&size),
        }
    }

    // Operators

    pub fn binary(&mut self, op: Op, one: &Value, other: &Value) -> Res<Value> {
        for value in [one, other] {
            match value {
                Value::Unknown(unknown) if self.is_large(value) => {
                    return self.stop(Why::Holds(unknown.name.to_string()));
                }
                Value::Object(object) if self.is_large(value) => {
                    return self.stop(Why::Holds(object.path.to_string()));
                }
                Value::Cell(cell) if self.cells[*cell].is == Is::Instance => {
                    return self.stop_at_call("this");
                }
                _ => {}
            }
        }
        let is_expr = |value: &Value| matches!(value, Value::Expr(_));
        if is_expr(one) || is_expr(other) {
            let part = |value: &Value| match value {
                Value::Expr(one) => Expression::clone(one),
                _ => Expression {
                    is_one: true,
                    ..Expression::plain()
                },
            };
            return Ok(Value::Expr(Rc::new(both(&part(one), &part(other)))));
        }
        let is_table =
            |value: &Value| matches!(value, Value::Frame(_) | Value::Series(_) | Value::Array(_));
        if is_table(one) || is_table(other) {
            return self.elementwise(op, one, other);
        }
        Ok(match (one, other) {
            (Value::Number(a), Value::Number(b)) => self.calculate(op, a, b),
            (Value::Text(a, x), Value::Text(b, y)) if op == Op::Add => {
                let size = a.plus(b);
                if self.symbols.is_large(&size) {
                    self.charge(Kind::Loops, &size.scaled(NS), None);
                }
                let text = x.as_ref().zip(y.as_ref());
                let text = text.filter(|(a, b)| a.len() + b.len() < 1_000);
                Value::Text(size, text.map(|(a, b)| format!("{a}{b}").into()))
            }
            (Value::Text(size, _), Value::Number(_) | Value::Small(_)) if op == Op::Multiply => {
                let times = self.as_number(other);
                let size = self.symbols.times(size, &times);
                self.charge(Kind::Loops, &size.scaled(NS), None);
                Value::Text(size, None)
            }
            // `"%s" % x`
            (Value::Text(size, _), other) if op == Op::Modulo => {
                let more = match other {
                    Value::Cell(_) => self.volume(other).scaled(TEXT),
                    Value::Text(more, _) => more.clone(),
                    _ => Size::of(TEXT),
                };
                Value::Text(size.plus(&more), None)
            }
            (Value::Text(size, _), Value::Small(_)) => Value::Text(size.clone(), None),
            (Value::Small(_), Value::Text(size, _)) => Value::Text(size.clone(), None),
            (Value::Path(content), _) if op == Op::Divide => {
                Value::Path(content.as_ref().map(|content| {
                    let mut content = super::value::Content::clone(content);
                    content.is_folder = false;
                    Rc::new(content)
                }))
            }
            (_, Value::Path(content)) if op == Op::Divide => Value::Path(content.clone()),
            (Value::Tuple(a), Value::Tuple(b)) if op == Op::Add && a.len() + b.len() <= 50 => {
                Value::Tuple(a.iter().chain(b.iter()).cloned().collect())
            }
            (Value::Cell(_) | Value::Tuple(_), Value::Number(_) | Value::Small(_))
            | (Value::Number(_) | Value::Small(_), Value::Cell(_) | Value::Tuple(_))
                if op == Op::Multiply =>
            {
                let is_first = matches!(one, Value::Number(_) | Value::Small(_));
                let (list, times) = if is_first { (other, one) } else { (one, other) };
                let times = self.as_number(times);
                let (size, item, name) = self.all_of(list)?;
                let size = self.symbols.times(&size, &times);
                let size = self.symbols.amount(&size);
                self.charge(Kind::Loops, &size.scaled(2.0 * NS), None);
                self.list(size, item, name)
            }
            (Value::Cell(cell), _) if self.cells[*cell].is == Is::Set => {
                self.combine(op, *cell, other)?
            }
            (Value::Cell(cell), Value::Cell(_)) if self.cells[*cell].is == Is::Dict => {
                let new = self.copy(*cell);
                if let Value::Cell(new) = new {
                    self.update(new, other)?;
                }
                new
            }
            // Makes a new list out of both.
            (Value::Cell(_) | Value::Tuple(_), _) | (_, Value::Cell(_)) if op == Op::Add => {
                let (a, x, name) = self.all_of(one)?;
                let (b, y, _) = self.all_of(other)?;
                let size = a.plus(&b);
                self.charge(Kind::Loops, &size.scaled(5.0 * NS), name.clone());
                let item = self.join(&x, &y);
                self.list(size, item, name)
            }
            _ => match self.is_large(one) || self.is_large(other) {
                true if matches!(one, Value::Text(..)) || matches!(other, Value::Text(..)) => {
                    Value::text()
                }
                true => self.unknown_large("this"),
                false => Value::VALUE,
            },
        })
    }

    fn calculate(&mut self, op: Op, one: &Number, other: &Number) -> Value {
        let (a, b) = (&one.size, &other.size);
        if one.exact
            && other.exact
            && let (Some(a), Some(b)) = (a.number(), b.number())
        {
            let made = match op {
                Op::Add => a + b,
                Op::Subtract => a - b,
                Op::Multiply => a * b,
                Op::Divide => a / b,
                Op::Whole => (a / b).floor(),
                Op::Modulo => a - b * (a / b).floor(),
                Op::Power => a.powf(b),
                Op::Left => a * b.exp2(),
                Op::Right => (a / b.exp2()).floor(),
                _ => f64::NAN,
            };
            if made.is_finite() {
                return Value::exactly(made);
            }
            return Value::number(self.any(Why::Number));
        }
        let size = match op {
            Op::Add => Some(a.plus(b)),
            Op::Subtract => Some(a.minus(b)),
            Op::Multiply => Some(self.symbols.times(a, b)),
            Op::Divide | Op::Whole => match b.number() {
                Some(b) if b != 0.0 => Some(a.scaled(1.0 / b)),
                _ => a.over(b),
            },
            // Always less than that.
            Op::Modulo => Some(b.scaled(0.5)),
            Op::Power => match b.number() {
                Some(b) if b.fract() == 0.0 && (0.0..=6.0).contains(&b) => {
                    let all =
                        (0..b as usize).fold(Size::one(), |all, _| self.symbols.times(&all, a));
                    Some(all)
                }
                _ => None,
            },
            _ => None,
        };
        Value::number(size.unwrap_or_else(|| self.any(Why::Number)))
    }

    /// `a | b`, `a & b` and `a - b` of two sets.
    fn combine(&mut self, op: Op, cell: usize, other: &Value) -> Res<Value> {
        let a = self.size_of_cell(cell);
        let (b, item, _) = self.all_of(other)?;
        self.charge(Kind::Loops, &a.plus(&b).scaled(20.0 * NS), None);
        let size = match op {
            Op::Or | Op::Xor => a.plus(&b),
            Op::And => {
                let larger = self.larger(&a, &b);
                let smaller = if larger == a { b } else { a };
                smaller.scaled(SOME)
            }
            _ => a.scaled(SOME),
        };
        let new = self.copy(cell);
        if let Value::Cell(new) = new {
            self.cells[new].size = size;
            self.cells[new].groups = None;
            if matches!(op, Op::Or | Op::Xor) {
                self.put(new, &item);
            }
        }
        Ok(new)
    }

    /// Another list or dict with the same things in it.
    pub fn copy(&mut self, cell: usize) -> Value {
        self.steps += self.cells[cell].pieces() / 4;
        let born = self.loops.len();
        let size = self.cells[cell].later.clone();
        let size = size.unwrap_or_else(|| self.cells[cell].size.clone());
        let new = Cell {
            size,
            born,
            later: None,
            groups: None,
            member_of: None,
            most: None,
            ..self.cells[cell].clone()
        };
        self.cells.push(new);
        Value::Cell(self.cells.len() - 1)
    }

    /// `item in container`
    pub fn look_for(&mut self, item: &Value, container: &Value) -> Res<Value> {
        let container = self.finished(container.clone())?;
        let fixed = match &container {
            Value::Tuple(all) => Some(all.to_vec()),
            Value::Cell(cell) => self.cells[*cell].fixed.clone(),
            _ => None,
        };
        if let (Some(fixed), Some(item)) = (fixed, item.literal()) {
            let all: Option<Vec<&str>> = fixed.iter().map(Value::literal).collect();
            if let Some(all) = all {
                return Ok(Value::Bool(Some(all.contains(&item))));
            }
        }
        let through = |reader: &mut Self, size: &Size, each: f64, name: Name| {
            // On average it is in the middle, or not there at all.
            reader.charge(Kind::Loops, &size.scaled(each * NS), name);
        };
        match &container {
            Value::Cell(cell) => match self.cells[*cell].is {
                Is::List | Is::Tuple | Is::Deque => {
                    let size = self.size_of_cell(*cell);
                    let name = self.cells[*cell].name.clone();
                    through(self, &size, 10.0, name);
                }
                Is::Set | Is::Dict => {}
                Is::Instance => return self.stop_at_call("__contains__"),
            },
            Value::Text(size, _) => through(self, size, 0.2, None),
            Value::Series(series) if series.pandas => {}
            Value::Series(series) => through(self, &series.rows, 1.0, series.name.clone()),
            Value::Array(_) => {
                let size = self.volume(&container);
                through(self, &size, 1.0, None);
            }
            Value::Items(_) | Value::File(_) => {
                let (size, _, name) = self.all_of(&container)?;
                through(self, &size, 20.0, name);
            }
            // The keys of an object, or all of a list.
            Value::Tree(size, name) if item.literal().is_none() => {
                let size = self.part_of(size);
                through(self, &size, 10.0, name.clone());
            }
            Value::Unknown(unknown) if self.is_large(&container) => {
                return self.stop(Why::Holds(unknown.name.to_string()));
            }
            Value::Object(object) if self.is_large(&container) => {
                return self.stop(Why::Holds(object.path.to_string()));
            }
            _ => {}
        }
        Ok(Value::Bool(None))
    }

    /// Puts all of something into a dict or set.
    pub fn update(&mut self, cell: usize, value: &Value) -> Res<()> {
        let (size, item, _) = self.all_of(value)?;
        self.charge(Kind::Loops, &size.scaled(20.0 * NS), None);
        let mut key = item.clone();
        let mut inner = None;
        match value {
            Value::Cell(from) if self.cells[*from].is == Is::Dict => {
                let from = self.cells[*from].clone();
                for (name, value) in from.fields {
                    self.insert(cell, &Value::Text(Size::one(), Some(name)), Some(&value));
                }
                if from.size.number() == Some(0.0) {
                    return Ok(());
                }
                (key, inner) = (from.key.unwrap_or(Value::VALUE), from.item);
            }
            _ if self.cells[cell].is == Is::Dict => {
                if let Value::Tuple(pair) = &item
                    && let [first, second] = &pair[..]
                {
                    (key, inner) = (first.clone(), Some(second.clone()));
                }
            }
            _ => {}
        }
        let turns = self.turns_since(self.cells[cell].born);
        let more = self.symbols.amount(&self.symbols.times(&size, &turns));
        let more = self.different(&more, &key);
        let is_growing = self.loops.len() > self.cells[cell].born;
        self.cells[cell].size = self.cells[cell].size.plus(&more);
        self.cells[cell].has_grown |= is_growing;
        self.cells[cell].fixed = None;
        let old = self.cells[cell].key.clone();
        let key = match old {
            Some(old) => self.join(&old, &key),
            None => key,
        };
        self.cells[cell].key = Some(key);
        if let Some(inner) = inner {
            self.put(cell, &inner);
        }
        Ok(())
    }

    // Functions

    pub fn call_builtin(&mut self, name: &str, given: &Given) -> Res<Value> {
        if let Some((kind, method)) = name.split_once('.') {
            return self.call_unbound(kind, method, given);
        }
        let first = given.all.first().cloned();
        let first = first.or_else(|| given.rest.clone());
        let nothing = Value::None;
        let one = first.as_ref().unwrap_or(&nothing);
        Ok(match name {
            "eval" | "exec" | "compile" | "__import__" | "globals" | "locals" | "vars" => {
                return self.stop(Why::Made);
            }
            "input" | "breakpoint" => return self.stop_at_call(name),
            "len" => match self.size(one) {
                Some(size) => {
                    // A number that does not grow with the data can be a guess of ours.
                    let exact = matches!(one, Value::Tuple(_))
                        || one.literal().is_some()
                        || size.number().is_none();
                    Value::Number(Number { size, exact })
                }
                None if self.is_large(one) => {
                    let size = self.as_number(one);
                    Value::number(size)
                }
                None => Value::number(Size::of(FEW)),
            },
            "range" => self.range(given)?,
            "enumerate" => {
                let items = self.iterate(one)?;
                let place = self.counter(items.size.as_ref());
                let item = Value::Tuple([place, items.item].into());
                let (size, name) = (items.size, items.name);
                Value::Items(Rc::new(Items { size, item, name }))
            }
            "zip" => {
                let mut size: Option<Size> = None;
                let (mut all, mut name) = (Vec::new(), None);
                let mut counts = Vec::new();
                for value in given.all.iter().chain(&given.rest) {
                    let items = self.iterate(value)?;
                    // What `itertools.count()` counts goes as far as the others.
                    let is_counter = items.size.is_none() && matches!(items.item, Value::Number(_));
                    counts.push(is_counter);
                    size = match (size, items.size) {
                        (Some(a), Some(b)) => Some(self.smaller(&a, &b)),
                        (a, b) => a.or(b),
                    };
                    name = name.or(items.name);
                    all.push(items.item);
                }
                for (one, _) in all.iter_mut().zip(counts).filter(|(_, is_so)| *is_so) {
                    *one = self.counter(size.as_ref());
                }
                let item = Value::Tuple(all.into());
                Value::Items(Rc::new(Items { size, item, name }))
            }
            "map" | "filter" => {
                let is_filter = name == "filter";
                let mut size: Option<Size> = None;
                let (mut all, mut name) = (Vec::new(), None);
                for value in given.all.iter().skip(1) {
                    let items = self.iterate(value)?;
                    size = match (size, items.size) {
                        (Some(a), Some(b)) => Some(self.smaller(&a, &b)),
                        (a, b) => a.or(b),
                    };
                    name = name.or(items.name);
                    all.push(items.item);
                }
                let Some(size) = size else {
                    return self.stop(Why::Turns);
                };
                let item = all.first().cloned().unwrap_or(Value::VALUE);
                let given = Given {
                    all,
                    ..Given::default()
                };
                let made = match one {
                    Value::None => Value::VALUE,
                    one => self.each_call(&size, name.clone(), one, &given)?,
                };
                match is_filter {
                    true => Value::items(size.scaled(SOME), item, name),
                    false => Value::items(size, made, name),
                }
            }
            "sorted" => {
                let (size, item, name) = self.all_of(one)?;
                self.sort_items(&size, &item, name.clone(), given)?;
                self.list(size, item, name)
            }
            "reversed" | "iter" => {
                let items = self.iterate(one)?;
                Value::Items(Rc::new(items))
            }
            "next" => self.iterate(one)?.item,
            "sum" | "min" | "max" | "any" | "all" => self.reduce(name, one, given)?,
            "list" | "tuple" if first.is_none() => self.cell(Is::List, Size::default(), None),
            "tuple" if matches!(one, Value::Tuple(_)) => one.clone(),
            "list" | "tuple" => {
                let (size, item, name) = self.all_of(one)?;
                self.charge(Kind::Loops, &size.scaled(5.0 * NS), name.clone());
                self.list(size, item, name)
            }
            "set" | "frozenset" | "dict" => {
                let is = if name == "dict" { Is::Dict } else { Is::Set };
                let made = self.cell(is, Size::default(), None);
                if let Value::Cell(cell) = made {
                    if first.is_some() {
                        self.update(cell, one)?;
                    }
                    for (name, value) in &given.named {
                        self.cells[cell].fields.insert(name.clone(), value.clone());
                    }
                }
                made
            }
            "str" | "repr" | "format" | "ascii" | "bytes" | "bytearray" => match one {
                Value::Text(..) => one.clone(),
                Value::Number(number) if name.starts_with("byte") => {
                    let size = self.symbols.amount(&number.size);
                    self.charge(Kind::Loops, &size.scaled(0.1 * NS), None);
                    Value::Text(size, None)
                }
                Value::Cell(_) | Value::Tuple(_) if self.is_large(one) => {
                    let size = self.volume(one).scaled(FEW);
                    self.charge(Kind::Loops, &size.scaled(5.0 * NS), None);
                    Value::Text(size, None)
                }
                _ => Value::text(),
            },
            "int" | "float" | "abs" | "round" | "bool" | "complex" => match one {
                Value::Number(number) => {
                    let whole = |number: f64| match name {
                        "int" => number.trunc(),
                        "round" if given.all.len() < 2 => number.round(),
                        "abs" => number.abs(),
                        _ => number,
                    };
                    match one.exact() {
                        Some(number) => Value::exactly(whole(number)),
                        None => Value::number(number.size.clone()),
                    }
                }
                Value::Series(_) | Value::Array(_) | Value::Frame(_) | Value::Expr(_) => {
                    self.binary(Op::Add, one, &Value::exactly(0.0))?
                }
                _ if name == "bool" => Value::Bool(self.truth(one)),
                Value::Unknown(_) => one.clone(),
                Value::Text(_, Some(text)) => match text.trim().parse::<f64>() {
                    Ok(number) if number.is_finite() => Value::exactly(number),
                    _ => Value::VALUE,
                },
                _ => Value::VALUE,
            },
            "divmod" | "pow" => {
                let other = given.all.get(1).unwrap_or(&nothing);
                match name {
                    "pow" => self.binary(Op::Power, one, other)?,
                    _ => {
                        let whole = self.binary(Op::Whole, one, other)?;
                        let rest = self.binary(Op::Modulo, one, other)?;
                        Value::Tuple([whole, rest].into())
                    }
                }
            }
            "print" => {
                self.work(1_000.0 * NS);
                for value in given.every().cloned().collect::<Vec<_>>() {
                    if let Value::Cell(_) | Value::Text(..) = value
                        && self.is_large(&value)
                    {
                        let size = self.volume(&value);
                        self.charge(Kind::Loops, &size.scaled(50.0 * NS), None);
                    }
                }
                Value::None
            }
            "open" => return self.open(given),
            "isinstance" | "issubclass" | "callable" | "hasattr" => Value::Bool(None),
            "getattr" => match (one, given.text(1, "name")) {
                (_, Some(field)) => {
                    let field = field.to_owned();
                    self.attribute(one, &field)?
                }
                (Value::Small(_) | Value::None, _) => Value::VALUE,
                _ => return self.stop_at_call(name),
            },
            "setattr" => match (one, given.text(1, "name"), given.all.get(2)) {
                (_, Some(field), Some(value)) => {
                    let field = field.to_owned();
                    self.set_field(one, &field, value.clone())?;
                    Value::None
                }
                _ => return self.stop(Why::Patched),
            },
            "delattr" => return self.stop(Why::Patched),
            "staticmethod" | "classmethod" | "property" => one.clone(),
            "type" => match one {
                Value::Cell(cell) => match self.cells[*cell].class.clone() {
                    Some(class) => Value::Class(class),
                    None => self.unknown_large("type"),
                },
                _ => self.unknown_large("type"),
            },
            "hash" | "hex" | "id" | "oct" | "ord" | "bin" | "chr" | "object" | "exit" | "quit"
            | "SystemExit" | "KeyboardInterrupt" | "StopIteration" | "Exception"
            | "BaseException" => Value::VALUE,
            _ => return self.stop_at_call(name),
        })
    }

    /// `str.lower(x)`, which is the same as `x.lower()`.
    fn call_unbound(&mut self, kind: &str, method: &str, given: &Given) -> Res<Value> {
        if (kind, method) == ("dict", "fromkeys") {
            let made = self.cell(Is::Dict, Size::default(), None);
            if let (Value::Cell(cell), Some(keys)) = (&made, given.all.first()) {
                let (size, item, name) = self.all_of(keys)?;
                self.charge(Kind::Loops, &size.scaled(20.0 * NS), name);
                self.cells[*cell].size = self.different(&size, &item);
                self.cells[*cell].key = Some(item);
                self.cells[*cell].item = given.all.get(1).cloned();
            }
            return Ok(made);
        }
        let Some(of) = given.all.first() else {
            return self.stop_at_call(method);
        };
        let given = given.skip(1);
        if kind == "object" {
            return self.stop(Why::Patched);
        }
        let of = of.clone();
        self.call_method(&of, method, &given)
    }

    /// The value of a counter that goes from 0 to that.
    pub fn counter(&mut self, end: Option<&Size>) -> Value {
        match end {
            Some(end) if self.symbols.is_large(end) => {
                let end = SymbolIs::Counter { end: end.clone() };
                Value::number(Size::symbol(self.symbols.add(end)))
            }
            Some(end) => Value::number(end.scaled(0.5)),
            None => Value::VALUE,
        }
    }

    fn range(&mut self, given: &Given) -> Res<Value> {
        let mut all = Vec::new();
        for value in &given.all {
            all.push(self.as_number(value));
        }
        let (start, stop) = match &all[..] {
            [stop] => (Size::default(), stop.clone()),
            [start, stop, ..] => (start.clone(), stop.clone()),
            _ => return self.stop(Why::Turns),
        };
        let step = match given.all.get(2) {
            Some(step) => step.exact(),
            None => Some(1.0),
        };
        let is_back = step.is_some_and(|step| step < 0.0);
        let (low, high) = if is_back {
            (stop, start)
        } else {
            (start, stop)
        };
        let mut span = high.minus(&low);
        if let Some(number) = span.number() {
            span = Size::of(number.max(0.0));
        }
        let turns = match step {
            Some(step) if step != 0.0 => span.scaled(1.0 / step.abs()),
            _ => match all.get(2).and_then(|step| span.over(step)) {
                Some(turns) => turns,
                None => self.any(Why::Number),
            },
        };
        let item = match self.counter(Some(&span)) {
            Value::Number(counter) => Value::number(low.plus(&counter.size)),
            other => other,
        };
        let turns = match turns.number() {
            Some(turns) => Size::of(turns.ceil()),
            None => turns,
        };
        Ok(Value::items(turns, item, None))
    }

    /// The one of two sizes that is not larger.
    pub fn smaller(&self, one: &Size, other: &Size) -> Size {
        match self.larger(one, other) == *one {
            true => other.clone(),
            false => one.clone(),
        }
    }

    fn sort_items(&mut self, size: &Size, item: &Value, name: Name, given: &Given) -> Res<()> {
        let each = match item {
            Value::Tuple(_) | Value::Cell(_) => 25.0,
            _ => 8.0,
        };
        self.sort(size, each, name.clone());
        if let Some(key) = given.named("key").cloned()
            && !matches!(key, Value::None)
        {
            if let Value::Object(object) = &key
                && &*object.path == "functools.cmp_to_key"
                && let Some(function) = object.parts.first()
            {
                // It compares two of them each time.
                let mut pair = Given::of(item.clone());
                pair.all.push(item.clone());
                self.each_call(&size.with_log(), name, function, &pair)?;
                return Ok(());
            }
            self.each_call(size, name, &key, &Given::of(item.clone()))?;
        }
        Ok(())
    }

    /// `sum`, `min` and others that make one value out of many.
    fn reduce(&mut self, name: &str, one: &Value, given: &Given) -> Res<Value> {
        let is_end = matches!(name, "min" | "max");
        if is_end && given.all.len() > 1 {
            let mut sizes = Vec::new();
            for value in &given.all {
                if let Value::Series(_) | Value::Array(_) = value {
                    return self.binary(Op::Add, one, value);
                }
                let Value::Number(_) = value else {
                    return Ok(match self.is_large(value) {
                        true => self.unknown_large("this"),
                        false => Value::VALUE,
                    });
                };
                sizes.push(value.clone());
            }
            let exact: Option<Vec<f64>> = sizes.iter().map(Value::exact).collect();
            if let Some(exact) = exact {
                let all = exact.into_iter();
                return Ok(Value::exactly(match name {
                    "min" => all.fold(f64::MAX, f64::min),
                    _ => all.fold(f64::MIN, f64::max),
                }));
            }
            let mut size = self.as_number(one);
            for value in &sizes[1..] {
                let other = self.as_number(value);
                // `min(i + 10, len(xs))` is the end of a few that begin at `i`.
                let is_near = |reader: &Self, one: &Size, other: &Size| {
                    reader.symbols.has_counter(one) && !reader.symbols.has_counter(other)
                };
                let is_bound = |other: &Size| (name == "min") != other.number().is_some();
                if is_near(self, &other, &size) && is_bound(&size) {
                    size = other;
                    continue;
                }
                if is_near(self, &size, &other) && is_bound(&other) {
                    continue;
                }
                size = match name {
                    "min" => self.smaller(&size, &other),
                    _ => self.larger(&size, &other),
                };
            }
            return Ok(Value::number(size));
        }
        if let Value::Frame(_) | Value::Series(_) | Value::Array(_) | Value::Expr(_) = one
            && !matches!(one, Value::Array(shape) if shape.len() > 1)
        {
            // Python goes over each value of it.
            let size = self.volume(one);
            self.charge(Kind::Loops, &size.scaled(50.0 * NS), None);
            return Ok(if matches!(one, Value::Expr(_)) {
                one.clone()
            } else {
                Value::VALUE
            });
        }
        let (size, item, over) = self.all_of(one)?;
        self.charge(Kind::Loops, &size.scaled(15.0 * NS), over.clone());
        if let Some(key) = given.named("key").cloned() {
            self.each_call(&size, over, &key, &Given::of(item.clone()))?;
        }
        Ok(match (name, &item) {
            ("any" | "all", _) => Value::Bool(None),
            ("min" | "max", _) => item,
            (_, Value::Number(number)) => {
                let sum = self.symbols.times(&size, &number.size);
                Value::number(self.symbols.amount(&sum))
            }
            // `sum(lists, [])` copies what it has each time.
            (_, Value::Cell(_) | Value::Tuple(_)) if given.all.len() > 1 => {
                let (each, inner, _) = self.all_of(&item)?;
                let all = self.symbols.times(&size, &each);
                let work = self.symbols.times(&all, &size);
                self.charge(Kind::Loops, &work.scaled(3.0 * NS), None);
                self.list(all, inner, None)
            }
            (_, Value::Array(_) | Value::Series(_) | Value::Expr(_) | Value::Frame(_)) => {
                let each = self.volume(&item);
                let work = self.symbols.times(&size, &each);
                self.charge(Kind::Compute, &work.scaled(NS), None);
                item
            }
            // Whatever is added to it makes it longer, and is copied again each time.
            _ if given
                .named("start")
                .is_some_and(|start| !matches!(start, Value::Number(_) | Value::Small(_)))
                && self.symbols.is_large(&size) =>
            {
                return self.stop_at_call(name);
            }
            _ => Value::VALUE,
        })
    }

    /// Something from a call that can be as large as an input, but nobody knows more.
    pub fn unknown_large(&self, name: &str) -> Value {
        Value::Unknown(Rc::new(super::value::Unknown {
            name: name.chars().take(40).collect::<String>().into(),
            born: self.loops.len(),
            is_large: true,
        }))
    }

    // Methods

    pub fn call_method(&mut self, of: &Value, name: &str, given: &Given) -> Res<Value> {
        let group = match of {
            Value::Cell(cell) => match self.cells[*cell].is {
                Is::List | Is::Tuple | Is::Deque => "list",
                Is::Set => "set",
                Is::Dict => "dict",
                Is::Instance => return self.stop_at_call(name),
            },
            Value::Text(..) => "text",
            Value::Tuple(_) => "tuple",
            Value::Frame(_) | Value::Series(_) | Value::Expr(_) | Value::Grouped(_) => {
                super::tables::group_of(of, name)
            }
            Value::Array(_) => "array",
            Value::Path(_) | Value::File(_) => "file",
            _ => return self.call_the_method(of, name, given),
        };
        let part = name.split_once('.').map(|(_, part)| part);
        let part = part.filter(|_| super::arguments::find(group, name).is_none());
        // Tables of PyArrow count as those of pandas.
        let group = match super::arguments::find(group, part.unwrap_or(name)) {
            None if group == "pandas.frame" => "pyarrow.frame",
            _ => group,
        };
        match self.fitting(group, part.unwrap_or(name), given)? {
            Some(given) => self.call_the_method(of, name, &given),
            None => self.call_unknown(of, name, given),
        }
    }

    fn call_the_method(&mut self, of: &Value, name: &str, given: &Given) -> Res<Value> {
        match of {
            Value::Cell(cell) => self.call_on_cell(*cell, name, given),
            Value::Text(size, text) => self.call_on_text(size, text.as_deref(), name, given),
            Value::Frame(_) | Value::Series(_) | Value::Expr(_) | Value::Grouped(_) => {
                self.call_on_table(of, name, given)
            }
            Value::Method(method) => {
                let (inner, first) = &**method;
                self.call_method(inner, &format!("{first}.{name}"), given)
            }
            Value::Array(shape) => self.call_on_array(shape, name, given),
            Value::Path(_) | Value::File(_) => self.call_on_file(of, name, given),
            Value::Object(object) => self.call_on_object(&object.clone(), name, given),
            Value::Tuple(_) => {
                self.look_for(&Value::VALUE, of)?;
                Ok(Value::number(Size::one()))
            }
            Value::Tree(size, over) => Ok(match name {
                // An object has a few names, a list has none of these.
                "get" => match given.text(0, "key") {
                    Some(_) => of.clone(),
                    None => Value::ROW,
                },
                "items" | "values" | "keys" => {
                    let item = match name {
                        "items" => Value::Tuple([Value::VALUE, Value::ROW].into()),
                        "values" => Value::ROW,
                        _ => Value::VALUE,
                    };
                    Value::items(size.clone(), item, over.clone())
                }
                _ => return self.stop_at_call(name),
            }),
            Value::Items(_) => match name {
                "close" => Ok(Value::None),
                "__next__" => Ok(self.iterate(of)?.item),
                "writerow" | "writerows" => self.call_on_file(&Value::File(None), name, given),
                _ => self.stop_at_call(name),
            },
            Value::Small(_) | Value::Number(_) | Value::Bool(_) | Value::Unset | Value::None => {
                if name == "join" {
                    return self.call_on_text(&Size::one(), None, name, given);
                }
                for value in given.every().cloned().collect::<Vec<_>>() {
                    if self.depends(&value, 0) || matches!(value, Value::Function(_)) {
                        return self.stop_at_call(name);
                    }
                }
                self.work(100.0 * NS);
                Ok(match name {
                    "items" => {
                        let pair = Value::Tuple([Value::VALUE, Value::VALUE].into());
                        Value::items(Size::of(FEW), pair, None)
                    }
                    name if has(GIVES_MANY, name) => self.list(Size::of(FEW), Value::VALUE, None),
                    _ => Value::VALUE,
                })
            }
            _ => self.call_unknown(of, name, given),
        }
    }

    fn call_on_text(
        &mut self,
        size: &Size,
        text: Option<&str>,
        name: &str,
        given: &Given,
    ) -> Res<Value> {
        let is_large = self.symbols.is_large(size);
        let has_start = given.named("start").is_some() || given.named("end").is_some();
        if is_large && has_start && !name.ends_with("with") {
            // From there to the next one, which can be near.
            return self.stop_at_call(name);
        }
        if is_large && !name.ends_with("with") {
            self.charge(Kind::Loops, &size.scaled(2.0 * NS), None);
        } else {
            self.work(60.0 * NS);
        }
        Ok(match name {
            "join" => {
                let Some(items) = given.all.first() else {
                    return Ok(Value::text());
                };
                let (count, item, name) = self.all_of(items)?;
                let each = match &item {
                    Value::Text(each, _) => each.clone(),
                    _ => Size::of(TEXT),
                };
                let all = self.symbols.times(&count, &each);
                let all = self.symbols.amount(&all);
                self.charge(Kind::Loops, &count.scaled(20.0 * NS), name);
                Value::Text(all, None)
            }
            "split" | "rsplit" | "splitlines" => {
                if let Some(text) = text {
                    let by = given.text(0, "sep");
                    let parts = || -> Box<dyn Iterator<Item = &str>> {
                        match by {
                            _ if name == "splitlines" => Box::new(text.lines()),
                            Some(by) if !by.is_empty() => Box::new(text.split(by)),
                            _ => Box::new(text.split_whitespace()),
                        }
                    };
                    // A long text would be kept again in each of its parts.
                    self.steps += text.len() / 100;
                    let count = parts().count();
                    let list = self.list(Size::of(count as f64), Value::text(), None);
                    if let Value::Cell(cell) = list
                        && count <= 50
                    {
                        let parts: Vec<Value> = parts().map(literal).collect();
                        self.cells[cell].fixed = Some(parts);
                    }
                    return Ok(list);
                }
                let most = given.named("maxsplit").map(Value::exact);
                if let (true, Some(most)) = (is_large, most) {
                    let Some(most) = most.filter(|most| (0.0..100.0).contains(most)) else {
                        return self.stop_at_call(name);
                    };
                    let rest = Value::Text(size.clone(), None);
                    return Ok(self.list(Size::of(most + 1.0), rest, None));
                }
                let by = given.named("sep").filter(|by| !matches!(by, Value::None));
                let by = by.map(|by| by.literal().unwrap_or("?").to_owned());
                let is_usual = by.as_ref().is_none_or(|by| {
                    matches!(&by[..], "\n" | " " | "," | ";" | "\t" | "\r\n" | ", ")
                });
                if is_large && !is_usual {
                    let whole = self.symbols.amount(size);
                    let groups = SymbolIs::Groups { whole, sure: None };
                    let groups = self.symbols.add(groups);
                    let part = self.symbols.add(SymbolIs::Members { groups });
                    let part = Value::Text(Size::symbol(part), None);
                    return Ok(self.list(Size::symbol(groups), part, None));
                }
                let is_lines = name == "splitlines" || by.is_some_and(|by| by.ends_with('\n'));
                let each = if is_lines { super::files::LINE } else { 6.0 };
                let count = match is_large {
                    true => size.scaled(1.0 / each),
                    false => Size::of(FEW),
                };
                self.list(count, Value::text(), None)
            }
            "partition" | "rpartition" => {
                let part = Value::Text(size.clone(), None);
                Value::Tuple([part.clone(), Value::text(), part].into())
            }
            "encode" | "decode" => Value::Text(size.clone(), text.map(Rc::from)),
            "lower" | "upper" | "strip" | "lstrip" | "rstrip" | "title" | "capitalize"
            | "casefold" | "swapcase" | "replace" | "translate" | "center" | "ljust" | "rjust"
            | "zfill" | "expandtabs" | "removeprefix" | "removesuffix" | "hex" | "format"
            | "format_map" => {
                let mut size = size.clone();
                if name.starts_with("format") {
                    for value in given.every().cloned().collect::<Vec<_>>() {
                        if let Value::Text(more, _) = value {
                            size = size.plus(&more);
                        } else if self.is_large(&value) {
                            size = size.plus(&self.volume(&value).scaled(5.0));
                        }
                    }
                }
                Value::Text(size, None)
            }
            "startswith" | "endswith" => Value::Bool(None),
            name if name.starts_with("is") => Value::Bool(None),
            "count" | "find" | "rfind" | "index" | "rindex" | "maketrans" => Value::VALUE,
            _ => return self.stop_at_call(name),
        })
    }

    fn call_on_cell(&mut self, cell: usize, name: &str, given: &Given) -> Res<Value> {
        let first = given.all.first().cloned();
        let size = self.size_of_cell(cell);
        let over = self.cells[cell].name.clone();
        let item = |reader: &Self| reader.cells[cell].item.clone().unwrap_or(Value::VALUE);
        let is_list = matches!(self.cells[cell].is, Is::List | Is::Tuple | Is::Deque);
        let is_deque = self.cells[cell].is == Is::Deque;
        // Changing it is no reason to read a loop again.
        let was_read = self.cells[cell].was_read;
        let is_dict = self.cells[cell].is == Is::Dict;
        self.work(20.0 * NS);
        let is_blind = matches!(
            name,
            "append" | "add" | "extend" | "appendleft" | "update" | "clear"
        );
        if is_blind && !was_read {
            self.cells[cell].was_read = false;
        }
        Ok(match name {
            "append" | "appendleft" if is_list => {
                let value = first.unwrap_or(Value::None);
                self.grow(cell, &Size::one());
                self.put(cell, &value);
                Value::None
            }
            "extend" | "extendleft" if is_list => {
                let (more, value, _) = self.all_of(&first.unwrap_or(Value::None))?;
                self.charge(Kind::Loops, &more.scaled(5.0 * NS), None);
                self.grow(cell, &more);
                self.put(cell, &value);
                Value::None
            }
            "insert" if is_list => {
                let is_end = matches!(&first, Some(Value::Number(place)) if place.size == size);
                if !is_end {
                    self.charge(Kind::Loops, &size.scaled(0.5 * NS), over);
                }
                self.grow(cell, &Size::one());
                let value = given.all.get(1).cloned().unwrap_or(Value::None);
                self.put(cell, &value);
                Value::None
            }
            "pop" | "popleft" if is_list => {
                let is_end = first
                    .as_ref()
                    .is_none_or(|place| place.exact() == Some(-1.0));
                if !is_end && !is_deque {
                    self.charge(Kind::Loops, &size.scaled(0.5 * NS), over);
                }
                item(self)
            }
            "remove" | "index" | "count" if is_list => {
                self.charge(Kind::Loops, &size.scaled(10.0 * NS), over);
                match name {
                    "remove" => Value::None,
                    _ => self.counter(Some(&size)),
                }
            }
            "sort" if is_list => {
                let value = item(self);
                self.sort_items(&size, &value, over, given)?;
                Value::None
            }
            "reverse" | "rotate" if is_list => {
                let is_near = name == "rotate" && first.is_none_or(|by| by.exact().is_some());
                if !is_near {
                    self.charge(Kind::Loops, &size.scaled(2.0 * NS), over);
                }
                Value::None
            }
            "copy" => {
                self.charge(Kind::Loops, &size.scaled(5.0 * NS), over);
                self.copy(cell)
            }
            "clear" => {
                self.reset(cell);
                Value::None
            }
            "add" => {
                self.insert(cell, &first.unwrap_or(Value::None), None);
                Value::None
            }
            "discard" | "remove" | "move_to_end" => Value::None,
            "pop" if !is_dict => {
                let found = self.cells[cell].key.clone();
                found.unwrap_or(Value::VALUE)
            }
            "union" | "intersection" | "difference" | "symmetric_difference" => {
                let op = match name {
                    "union" => Op::Or,
                    "intersection" => Op::And,
                    "difference" => Op::Subtract,
                    _ => Op::Xor,
                };
                let mut made = Value::Cell(cell);
                for other in given.all.iter().chain(&given.rest) {
                    if let Value::Cell(cell) = made {
                        made = self.combine(op, cell, other)?;
                    }
                }
                made
            }
            "issubset" | "issuperset" | "isdisjoint" => {
                let (other, ..) = self.all_of(&first.unwrap_or(Value::None))?;
                self.charge(Kind::Loops, &size.plus(&other).scaled(10.0 * NS), over);
                Value::Bool(None)
            }
            "difference_update" | "intersection_update" => {
                let (other, ..) = self.all_of(&first.unwrap_or(Value::None))?;
                self.charge(Kind::Loops, &size.plus(&other).scaled(10.0 * NS), over);
                Value::None
            }
            "update" | "subtract" => {
                let is_counter = matches!(&self.cells[cell].makes, Some(Value::Known(path)) if &**path == "builtins.int");
                if let Some(first) = first.as_ref().filter(|_| is_counter) {
                    self.count_up(cell, first)?;
                } else if let Some(first) = &first {
                    self.update(cell, first)?;
                    if self.cells[cell].makes.is_some() && self.cells[cell].item.is_none() {
                        // A `Counter` counts what it gets.
                        self.cells[cell].item = Some(Value::number(Size::of(FEW)));
                    }
                }
                for (name, value) in &given.named {
                    let key = Value::Text(Size::one(), Some(name.clone()));
                    self.insert(cell, &key, Some(value));
                }
                Value::None
            }
            "get" | "pop" | "setdefault" if is_dict => {
                let key = first.unwrap_or(Value::None);
                let default = given.all.get(1).cloned();
                let is_there = self.cells[cell].item.is_some()
                    || key
                        .literal()
                        .is_some_and(|key| self.cells[cell].fields.contains_key(key))
                    || key.literal().is_none() && !self.cells[cell].fields.is_empty();
                if name == "setdefault" {
                    let value = match (is_there, &default) {
                        (true, _) | (_, None) => None,
                        (false, value) => value.clone(),
                    };
                    let old = self.cells[cell].item.clone();
                    self.insert(cell, &key, value.or(old).as_ref());
                    return self.under(cell, &key);
                }
                // Without `under`, a `defaultdict` makes nothing here.
                let makes = self.cells[cell].makes.take();
                let found = self.under(cell, &key);
                self.cells[cell].makes = makes;
                match (is_there, default) {
                    (true, Some(default)) => {
                        let found = found?;
                        self.join(&found, &default)
                    }
                    (true, None) => found?,
                    // It can be there later, if a loop fills it.
                    (false, Some(default)) => match default {
                        Value::Number(number) => Value::number(number.size),
                        Value::None => Value::Unset,
                        default => default,
                    },
                    (false, None) => Value::Unset,
                }
            }
            "popitem" => {
                let key = self.cells[cell].key.clone().unwrap_or(Value::VALUE);
                Value::Tuple([key, item(self)].into())
            }
            // All of it is written in the code, and each one can be something else.
            "values" | "items" if is_dict && self.has_only_fields(cell) => {
                let fields = self.cells[cell].fields.clone().into_iter();
                let all: Vec<Value> = fields
                    .map(|(key, value)| match name {
                        "items" => {
                            let size = Size::of(key.len() as f64);
                            Value::Tuple([Value::Text(size, Some(key)), value].into())
                        }
                        _ => value,
                    })
                    .collect();
                Value::Tuple(all.into())
            }
            "keys" | "values" | "items" if is_dict => {
                let keys = self.iterate(&Value::Cell(cell))?;
                let value = self.under(cell, &Value::VALUE);
                let value = match self.cells[cell].makes.is_some() {
                    true => item(self),
                    false => value?,
                };
                if name == "keys" {
                    let made = self.cell(Is::Set, size, None);
                    if let Value::Cell(made) = made {
                        self.cells[made].key = Some(keys.item);
                        self.cells[made].name = over;
                    }
                    return Ok(made);
                }
                let item = match name {
                    "items" => Value::Tuple([keys.item, value].into()),
                    _ => value,
                };
                Value::items(size, item, over)
            }
            "most_common" | "elements" | "total" => {
                let key = self.cells[cell].key.clone().unwrap_or(Value::VALUE);
                let few = first.filter(|count| !matches!(count, Value::None));
                let few = few.map(|count| self.as_number(&count));
                match (name, few) {
                    ("total", _) => {
                        self.charge(Kind::Loops, &size.scaled(10.0 * NS), over);
                        return Ok(Value::VALUE);
                    }
                    ("most_common", Some(few)) => {
                        self.charge(Kind::Loops, &size.scaled(30.0 * NS), over);
                        let count = item(self);
                        return Ok(self.list(few, Value::Tuple([key, count].into()), None));
                    }
                    ("elements", _) => return self.stop_at_call(name),
                    _ => {}
                }
                self.sort(&size, 25.0, over.clone());
                let count = item(self);
                self.list(size, Value::Tuple([key, count].into()), over)
            }
            _ => return self.stop_at_call(name),
        })
    }

    fn has_only_fields(&self, cell: usize) -> bool {
        let found = &self.cells[cell];
        let is_more = found.item.is_some() || found.key.is_some() || found.makes.is_some();
        !is_more && !found.fields.is_empty() && found.fields.len() <= 50
    }

    /// It starts from nothing again, in the middle of a loop that fills it. Nobody knows
    /// how much was in it.
    pub fn reset(&mut self, cell: usize) {
        if self.loops.len() <= self.cells[cell].born {
            let found = &mut self.cells[cell];
            (found.size, found.item, found.key) = (Size::default(), None, None);
            (found.fixed, found.groups) = (Some(Vec::new()), None);
            found.fields.clear();
            return;
        }
        if self.cells[cell].most.is_none() {
            let name = self.cells[cell].name.as_ref().map_or("this", |name| name);
            let most = self.any(Why::Grows(name.to_owned()));
            self.cells[cell].most = Some(most.clone());
            self.cells[cell].size = most;
            self.cells[cell].has_grown = true;
        }
    }
}

/// `arange(9, step=3)` as `range` takes it.
pub(super) fn stepped(given: &Given) -> Given {
    let mut all = given.all.clone();
    if let Some(step) = given.named("step") {
        if all.len() == 1 {
            all.insert(0, Value::exactly(0.0));
        }
        all.push(step.clone());
    }
    Given {
        all,
        ..Given::default()
    }
}

/// A picture, or several of them.
fn is_drawing(object: &super::value::Object) -> bool {
    object.path.starts_with("matplotlib")
}

fn literal(text: &str) -> Value {
    let size = Size::of(text.chars().count() as f64);
    Value::Text(size, Some(Rc::from(text)))
}

/// The same series, or whatever it was, with other rows.
pub(super) fn series(rows: Size, pandas: bool, name: Name) -> Value {
    Value::Series(Rc::new(Series {
        rows,
        pandas,
        name,
        keys: None,
        holds: Holds::Values,
        picks: Picks::Part,
    }))
}
