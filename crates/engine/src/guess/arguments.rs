//! What each known function can be given. The file `arguments.txt` lists every function
//! that the guess knows, and each of its arguments: whether the code of the guess looks at
//! it, or why it can be left out of the thinking. A call that gives anything else is "not
//! known", so that nothing that matters is ever left out without a word.

use std::collections::HashMap;
use std::sync::LazyLock;

use super::size::Size;
use super::value::{Given, Value};
use super::walk::{NS, Reader, Res};
use crate::complexity::Kind;

/// What to do with an argument.
#[derive(Debug, PartialEq)]
pub(super) enum Mark {
    /// The code of the guess looks at it.
    Read,
    /// It never changes how the work grows.
    Free,
    /// It is a number that does not change when there is more data.
    Fixed,
    /// Data that is gone through once.
    Through,
    /// Only with one of these values.
    Only(Vec<&'static str>),
}

/// The arguments of one function.
#[derive(Debug, Default)]
pub(super) struct Line {
    places: Vec<(&'static str, Mark)>,
    /// Any number of others by their place, and whether that number can be unknown.
    many: Option<(Mark, bool)>,
    /// Those that have to be named.
    named: Vec<(&'static str, Mark)>,
    /// Any others with a name.
    others: Option<Mark>,
}

type Lines = HashMap<&'static str, HashMap<&'static str, Line>>;

static LINES: LazyLock<Lines> = LazyLock::new(|| {
    let mut lines = Lines::new();
    let mut group = "";
    for text in include_str!("arguments.txt").lines() {
        if let Some(name) = text.strip_prefix('[') {
            group = name.trim_end_matches(']');
        } else if let (false, Some((names, all))) = (group.is_empty(), text.split_once(':')) {
            for name in names.split_ascii_whitespace() {
                let own = lines.entry(group).or_default();
                own.insert(name, Line::read(all));
            }
        }
    }
    lines
});

fn mark(text: &'static str) -> (&'static str, Mark) {
    if let Some((name, values)) = text.split_once('=') {
        return (name, Mark::Only(values.split('|').collect()));
    }
    let marks = [('~', Mark::Free), ('#', Mark::Fixed), ('+', Mark::Through)];
    for (sign, mark) in marks {
        if let Some(name) = text.strip_suffix(sign) {
            return (name, mark);
        }
    }
    (text, Mark::Read)
}

impl Line {
    fn read(text: &'static str) -> Self {
        let mut line = Self::default();
        let mut has_place = true;
        for word in text.split_ascii_whitespace() {
            if let Some(word) = word.strip_prefix("**") {
                line.others = Some(mark(word).1);
            } else if word == "*" {
                has_place = false;
            } else if let Some(word) = word.strip_prefix('*') {
                has_place = false;
                let open = word.strip_suffix('!');
                line.many = Some((mark(open.unwrap_or(word)).1, open.is_some()));
            } else if has_place {
                line.places.push(mark(word));
            } else {
                line.named.push(mark(word));
            }
        }
        line
    }

    /// The place of an argument, if it can also be given by its name.
    pub fn place(&self, name: &str) -> Option<usize> {
        let place = self.places.iter().position(|(one, _)| *one == name)?;
        // The names of `dict(x=1)` are those of the user.
        (place > 0 || self.others.is_none()).then_some(place)
    }

    pub fn name(&self, place: usize) -> Option<&'static str> {
        self.places.get(place).map(|(name, _)| *name)
    }

    fn named(&self, name: &str) -> Option<&Mark> {
        if let Some(place) = self.place(name) {
            return Some(&self.places[place].1);
        }
        let own = self.named.iter().find(|(one, _)| *one == name);
        own.map(|(_, mark)| mark).or(self.others.as_ref())
    }
}

pub(super) fn find(group: &str, name: &str) -> Option<&'static Line> {
    LINES.get(group)?.get(name)
}

/// Calls of these only matter when they get something that can grow. What the others get
/// decides about work that comes later.
const AT_ONCE: &str = "python text standard files re pattern numpy numpy.random list dict set file";

impl Reader<'_> {
    /// The arguments with their names, if the function is known and all of them are. Nothing
    /// if the function is not listed.
    pub fn fitting(&mut self, group: &str, name: &str, given: &Given) -> Res<Option<Given>> {
        let Some(line) = find(group, name) else {
            return Ok(None);
        };
        let is_free = super::builtin::has(AT_ONCE, group) && self.is_constant(given);
        if !is_free && !self.fits(line, given) {
            return self.stop_at_call(name);
        }
        Ok(Some(given.placed(line)))
    }

    /// Whether nothing in it can grow, or hide what it is.
    fn is_constant(&mut self, given: &Given) -> bool {
        let is_open = given.rest.is_some() || given.others.is_some();
        !is_open && given.every().all(|one| self.is_plain(one))
    }

    fn fits(&mut self, line: &Line, given: &Given) -> bool {
        // Nobody knows which names it has.
        if given.others.is_some() {
            return false;
        }
        for (place, value) in given.all.iter().enumerate() {
            let own = line.places.get(place).map(|(_, mark)| mark);
            let Some(mark) = own.or(line.many.as_ref().map(|(mark, _)| mark)) else {
                return false;
            };
            if !self.is_like(mark, value) {
                return false;
            }
        }
        if let Some(rest) = &given.rest {
            let Some((mark, true)) = &line.many else {
                return false;
            };
            if !self.is_like(mark, rest) {
                return false;
            }
        }
        given
            .named
            .iter()
            .all(|(name, value)| match line.named(name) {
                Some(mark) => self.is_like(mark, value),
                None => false,
            })
    }

    fn is_like(&mut self, mark: &Mark, value: &Value) -> bool {
        match mark {
            Mark::Read => true,
            Mark::Free => !self.has_function(value, 0) && !self.is_large(value),
            Mark::Fixed => self.is_fixed(value, 0),
            Mark::Through => {
                let is_strange = matches!(value, Value::Unknown(_) | Value::Object(_));
                if self.has_function(value, 0) || is_strange && self.is_large(value) {
                    return false;
                }
                if self.is_large(value) {
                    let size = self.volume(value);
                    self.charge(Kind::Compute, &size.scaled(NS), None);
                }
                true
            }
            Mark::Only(values) => match value {
                Value::None => true,
                Value::Bool(Some(value)) => values.contains(&if *value { "True" } else { "False" }),
                Value::Known(path) => {
                    let name = path.rsplit('.').next().unwrap_or(path);
                    values.contains(&name)
                }
                value => match (value.literal(), value.exact()) {
                    (Some(text), _) => values.contains(&text),
                    (_, Some(number)) => values.contains(&&number.to_string()[..]),
                    _ => false,
                },
            },
        }
    }

    /// Whether there is a function of the user in it, which can do anything.
    pub fn has_function(&mut self, value: &Value, depth: usize) -> bool {
        self.steps += 1;
        if depth > 4 || self.is_over() {
            return true;
        }
        match value {
            Value::Known(_) => false,
            Value::Tuple(all) => all.iter().any(|one| self.has_function(one, depth + 1)),
            Value::Cell(cell) => {
                let cell = &self.cells[*cell];
                let fixed = cell.fixed.iter().flatten();
                let inside = fixed.chain(cell.fields.values()).chain(&cell.item);
                let inside: Vec<Value> = inside.cloned().collect();
                inside.iter().any(|one| self.has_function(one, depth + 1))
            }
            Value::Items(items) => self.has_function(&items.item, depth + 1),
            value => value.is_function(),
        }
    }

    /// Whether a function that nobody knows could work longer with more data because of
    /// this: it is large, a number that grows with the data, or something for all rows.
    pub fn depends(&mut self, value: &Value, depth: usize) -> bool {
        self.steps += 1;
        if depth > 4 || self.is_over() || self.is_large(value) {
            return true;
        }
        let inside: Vec<Value> = match value {
            Value::Number(number) => return self.symbols.is_large(&number.size),
            Value::Expr(_) => return true,
            Value::Tuple(all) => all.to_vec(),
            Value::Cell(cell) => {
                let cell = &self.cells[*cell];
                let fixed = cell.fixed.iter().flatten();
                let inside = fixed.chain(cell.fields.values()).chain(&cell.item);
                inside.cloned().collect()
            }
            Value::Items(items) => vec![items.item.clone()],
            _ => return false,
        };
        inside.iter().any(|one| self.depends(one, depth + 1))
    }

    /// Whether it is written in the code, or at least does not change with the data.
    pub fn is_fixed(&mut self, value: &Value, depth: usize) -> bool {
        self.steps += 1;
        if depth > 4 || self.is_over() {
            return false;
        }
        match value {
            Value::None | Value::Bool(_) => true,
            Value::Number(number) => !self.symbols.is_large(&number.size),
            Value::Text(_, text) => text.is_some(),
            Value::Tuple(all) => all.iter().all(|one| self.is_fixed(one, depth + 1)),
            Value::Items(items) => {
                let is_few = |size: &Size| !self.symbols.is_large(size);
                items.size.as_ref().is_some_and(is_few) && self.is_fixed(&items.item, depth + 1)
            }
            Value::Cell(_) => {
                let size = self.volume(value);
                let Value::Cell(cell) = value else {
                    return false;
                };
                let cell = &self.cells[*cell];
                let fixed = cell.fixed.iter().flatten();
                let inside = fixed.chain(cell.fields.values()).chain(&cell.item);
                let inside: Vec<Value> = inside.cloned().collect();
                !self.symbols.is_large(&size)
                    && inside.iter().all(|one| self.is_fixed(one, depth + 1))
            }
            Value::Array(shape) => shape.iter().all(|one| !self.symbols.is_large(one)),
            _ => false,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_says_what_an_argument_is() {
        let line = find("pandas.frame", "apply").expect("a line");
        assert_eq!(line.place("axis"), Some(1));
        assert_eq!(line.named("raw"), Some(&Mark::Free));
        assert_eq!(line.named("result_type"), Some(&Mark::Only(vec!["reduce"])));
        // Whatever else is named goes to the function of the user.
        assert_eq!(line.named("percent"), Some(&Mark::Read));

        let line = find("python", "print").expect("a line");
        assert_eq!(line.many, Some((Mark::Read, true)));
        assert_eq!(line.named("colour"), None);
        assert!(find("python", "eval").is_none());
    }

    /// What has no line is never looked at, so its name in one of the lists would say
    /// something that is not so.
    #[test]
    fn every_name_of_the_lists_has_a_line() {
        let lists = super::super::arrays::LISTS.iter();
        let lists = lists.chain(super::super::models::LISTS);
        let mut missing = Vec::new();
        for (groups, names) in lists.chain(super::super::tables::LISTS) {
            for name in names.split_ascii_whitespace() {
                let is_there = LINES.iter().any(|(group, lines)| {
                    groups.split(' ').any(|one| group.starts_with(one)) && lines.contains_key(name)
                });
                if !is_there {
                    missing.push(name);
                }
            }
        }
        assert!(missing.is_empty(), "{missing:?}");
    }
}
