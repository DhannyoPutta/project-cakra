//! What a name in the code stands for: not the value itself, but what kind of thing it is
//! and how large.

use std::cell::RefCell;
use std::collections::BTreeMap;
use std::collections::HashMap;
use std::rc::{Rc, Weak};

use super::arguments::Line;
use super::size::{Size, Symbol};
use super::tree::{self, Function};

/// The mean text, in characters.
pub(super) const TEXT: f64 = 20.0;

#[derive(Clone)]
pub(super) enum Value {
    None,
    /// It was `None` before a loop, and can be something else in there.
    Unset,
    Bool(Option<bool>),
    Number(Number),
    /// With its length, and the text itself if it is written in the code.
    Text(Size, Option<Rc<str>>),
    /// Something small out of the data, such as one value or one row. Whatever is done
    /// with it alone does not grow.
    Small(Small),
    /// Something that can change, by its place in the list of cells.
    Cell(usize),
    Tuple(Rc<[Value]>),
    /// Items that come one after another, as from `zip` or a function with `yield`.
    Items(Rc<Items>),
    Frame(Rc<Frame>),
    Series(Rc<Series>),
    /// Of NumPy, with the size of each dimension.
    Array(Rc<[Size]>),
    /// An expression of Polars.
    Expr(Rc<Expression>),
    Grouped(Rc<Grouped>),
    /// A part of a dimension, as in `x[a:b, 0]`. All of it is `None`.
    Slice(Rc<[Option<Value>; 3]>),
    /// Something of a known package, by its whole name.
    Known(Rc<str>),
    /// A function that belongs to a value.
    Method(Rc<(Value, Rc<str>)>),
    /// A function with some of its arguments.
    Partial(Rc<(Value, Given)>),
    Function(Rc<Closure>),
    /// One function or another. Which one is not known.
    Either(Rc<(Value, Value)>),
    Class(Rc<Class>),
    /// Something that a known package made.
    Object(Rc<Object>),
    /// A path to something, if it is one of the inputs.
    Path(Option<Rc<Content>>),
    /// An open file.
    File(Option<Rc<Content>>),
    /// What was in a JSON file.
    Tree(Size, Name),
    /// A file of the project.
    Module(Rc<Scope>),
    Unknown(Rc<Unknown>),
}

/// Where something came from, for the user.
pub(super) type Name = Option<Rc<str>>;

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Small {
    /// Probably no other one is the same.
    Row,
    Value,
}

#[derive(Clone)]
pub(super) struct Number {
    pub size: Size,
    /// Whether the number is exactly that. Otherwise only its size is known.
    pub exact: bool,
}

pub(super) struct Items {
    /// Nothing if they never end.
    pub size: Option<Size>,
    pub item: Value,
    pub name: Name,
}

#[derive(Clone)]
pub(super) struct Frame {
    pub rows: Size,
    pub columns: Size,
    pub pandas: bool,
    /// The input that its rows come from, as long as each is there once.
    pub name: Name,
    /// The columns that it was grouped by, so each value is there once.
    pub is_grouped: bool,
    /// Columns in which nothing is there twice, all of them together.
    pub keys: Option<Keys>,
    pub holds: Holds,
    /// The columns that hold several things in each value.
    pub lists: Rc<[Rc<str>]>,
    /// Its index was made of a column in which something can be there twice.
    pub is_loose: bool,
    /// The line that adds one row after another to it.
    pub grows_at: Option<(usize, usize)>,
    /// What there is to do for a lazy one.
    pub waits: Option<Rc<Vec<Charge>>>,
}

pub(super) type Keys = Rc<[Rc<str>]>;

/// What one value of a column can be.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub(super) enum Holds {
    Values,
    /// Several things, such as the words of a text.
    Lists,
    /// As many as there are rows in a group. Nobody knows how many those are.
    Groups,
}

#[derive(Clone)]
pub(super) struct Series {
    pub rows: Size,
    pub pandas: bool,
    pub name: Name,
    pub keys: Option<Keys>,
    pub holds: Holds,
    pub picks: Picks,
}

/// What part of the rows a filter leaves.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Picks {
    /// Some of them, more if there are more rows.
    Part,
    /// Those with one value out of the data. That can be one row or all.
    Same,
}

#[derive(Clone)]
pub(super) struct Expression {
    /// The work for each row.
    pub each: f64,
    pub sorts: bool,
    /// It gives one value for all rows.
    pub is_one: bool,
    pub picks: Picks,
    /// The column that comes out, if that is known, and how many there are.
    pub name: Name,
    pub count: f64,
    /// Functions of the user, and whether they run for each row.
    pub calls: Vec<(Value, bool)>,
}

#[derive(Clone)]
pub(super) struct Grouped {
    pub frame: Frame,
    pub groups: Symbol,
    pub members: Symbol,
    /// What it was grouped by, if those are columns.
    pub by: Option<Keys>,
    pub is_column: bool,
}

pub(super) struct Object {
    pub path: Rc<str>,
    /// Others that it was made of, such as the steps of a pipeline.
    pub parts: Vec<Value>,
    /// How often it does its work, such as the number of trees.
    pub times: Size,
    /// How much data it has learned from.
    pub fed: RefCell<Size>,
}

#[derive(Clone)]
pub(super) struct Content {
    /// Its lines.
    pub lines: Size,
    pub columns: Size,
    pub is_folder: bool,
    pub name: Name,
}

pub(super) struct Unknown {
    pub name: Rc<str>,
    /// How many loops were around it when it was made.
    pub born: usize,
    /// It came out of something as large as an input.
    pub is_large: bool,
}

/// One piece of work.
#[derive(Clone)]
pub(super) struct Charge {
    pub kind: crate::complexity::Kind,
    pub size: Size,
    /// The file and the line.
    pub at: (usize, usize),
    /// The loops around it, from outside, as far as they grow: where they are.
    pub loops: Vec<(usize, usize)>,
    /// What it goes over, or the name of what does it.
    pub over: Name,
    pub is_loop: bool,
    /// The loops around those, as far as the code says how often they turn: where they
    /// are, and how often all of them together do this.
    pub again: Vec<(usize, usize)>,
    pub times: f64,
    /// Whether it happens each time that the loops around it turn.
    pub is_sure: bool,
    /// The rows of the two tables, if it pairs all of them.
    pub pairs: Option<(Size, Size)>,
    /// It goes over more things than an input has, and those have no name, such as all rows
    /// of a cross join.
    pub is_over_pairs: bool,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Is {
    List,
    /// A tuple whose length is not written in the code.
    Tuple,
    Set,
    Dict,
    Deque,
    /// Of a class in the code.
    Instance,
}

/// Something that can change after it was made. Every name for it sees that.
#[derive(Clone)]
pub(super) struct Cell {
    pub is: Is,
    pub size: Size,
    /// What it will have at the end of the loops that are read a second time.
    pub later: Option<Size>,
    pub item: Option<Value>,
    pub key: Option<Value>,
    /// Each item, if they are all written in the code.
    pub fixed: Option<Vec<Value>>,
    /// What is kept under a name that is written in the code.
    pub fields: BTreeMap<Rc<str>, Value>,
    /// How many loops were around it when it was made.
    pub born: usize,
    /// It was made in a loop, so it stands for all that were made there.
    pub is_many: bool,
    /// How many different keys there are, for a dict or set that was filled in a loop.
    pub groups: Option<Symbol>,
    /// Set if this one stands for many, each of which is in one of those groups.
    pub member_of: Option<Symbol>,
    /// What a new value is made with, as in `defaultdict(list)`.
    pub makes: Option<Value>,
    pub class: Option<Rc<Class>>,
    pub name: Name,
    pub most: Option<Size>,
    pub was_read: bool,
    pub has_grown: bool,
}

impl Cell {
    /// How many pieces a copy of it has.
    pub fn pieces(&self) -> usize {
        let fixed = self.fixed.as_ref().map_or(0, Vec::len);
        1 + self.fields.len() + fixed + self.size.len() / 4
    }

    pub fn new(is: Is, size: Size, item: Option<Value>, born: usize) -> Self {
        Self {
            is,
            size,
            later: None,
            item,
            key: None,
            fixed: None,
            fields: BTreeMap::new(),
            born,
            is_many: false,
            groups: None,
            member_of: None,
            makes: None,
            class: None,
            name: None,
            most: None,
            was_read: false,
            has_grown: false,
        }
    }
}

pub(super) struct Closure {
    pub code: Rc<Function>,
    pub file: usize,
    pub scope: Rc<Scope>,
    /// The defaults of its parameters.
    pub defaults: HashMap<Rc<str>, Value>,
    /// What `self` is.
    pub owner: Option<Value>,
    /// The function that this one says it is, with `functools.wraps`.
    pub wraps: Option<Rc<Closure>>,
    /// How many loops were around it when it was made.
    pub born: usize,
}

pub(super) struct Class {
    pub code: Rc<tree::Class>,
    pub scope: Rc<Scope>,
    /// Its fields are its parameters, as with `dataclass`.
    pub is_record: bool,
    /// Those of the classes that it is made from come first.
    pub fields: Vec<Rc<str>>,
    /// What it takes from others, or does by itself, is not clear.
    pub is_strange: bool,
}

/// The names in a file or in a function.
pub(super) struct Scope {
    pub names: RefCell<HashMap<Rc<str>, Value>>,
    pub around: Option<Rc<Scope>>,
    /// Those that are looked up outside, because of `global`.
    pub outer: RefCell<Vec<Rc<str>>>,
}

thread_local! {
    /// Every scope that was made. A function knows the names around it, and those know the
    /// function, so nothing of that would ever be freed by itself.
    static SCOPES: RefCell<Vec<Weak<Scope>>> = const { RefCell::new(Vec::new()) };
}

impl Scope {
    pub fn inside(around: Option<Rc<Self>>) -> Rc<Self> {
        let scope = Rc::new(Self {
            names: RefCell::default(),
            around,
            outer: RefCell::default(),
        });
        SCOPES.with_borrow_mut(|all| all.push(Rc::downgrade(&scope)));
        scope
    }

    /// Frees what all scopes of this thread hold.
    pub fn end() {
        let all = SCOPES.take();
        for scope in &all {
            // They can hold the last of another scope, so nothing may be borrowed then.
            let names = scope.upgrade().map(|scope| scope.names.take());
            drop(names);
        }
        debug_assert!(all.iter().all(|scope| scope.strong_count() == 0));
    }

    pub fn find(&self, name: &str) -> Option<Value> {
        let mut scope = Some(self);
        while let Some(one) = scope {
            if let Some(value) = one.names.borrow().get(name) {
                return Some(value.clone());
            }
            scope = one.around.as_deref();
        }
        None
    }

    pub fn set(&self, name: &str, value: Value) {
        let is_outer = self.outer.borrow().iter().any(|outer| &**outer == name);
        let mut scope = self.around.as_deref();
        while is_outer && let Some(one) = scope {
            if one.names.borrow().contains_key(name) || one.around.is_none() {
                one.names.borrow_mut().insert(Rc::from(name), value);
                return;
            }
            scope = one.around.as_deref();
        }
        self.names.borrow_mut().insert(Rc::from(name), value);
    }
}

/// The arguments of a call.
#[derive(Clone, Default)]
pub(super) struct Given {
    pub all: Vec<Value>,
    pub named: Vec<(Rc<str>, Value)>,
    /// Those of `*x`.
    pub rest: Option<Value>,
    /// Those of `**x`, if nobody knows their names.
    pub others: Option<Value>,
    /// What the function takes, so that each can be found by its name or by its place.
    pub line: Option<&'static Line>,
}

impl Given {
    pub fn of(value: Value) -> Self {
        Self {
            all: vec![value],
            ..Self::default()
        }
    }

    pub fn named(&self, name: &str) -> Option<&Value> {
        let found = self.named.iter().find(|(one, _)| &**one == name);
        let place = || self.line?.place(name);
        found
            .map(|(_, value)| value)
            .or_else(|| self.all.get(place()?))
    }

    /// By its place, or by its name.
    pub fn get(&self, place: usize, name: &str) -> Option<&Value> {
        match self.line {
            Some(line) => {
                let is_it = |_: &&Value| line.name(place) == Some(name);
                let own = self.named(name);
                own.or_else(|| self.all.get(place).filter(is_it))
            }
            None => self.all.get(place).or_else(|| self.named(name)),
        }
    }

    pub fn every(&self) -> impl Iterator<Item = &Value> {
        let named = self.named.iter().map(|(_, value)| value);
        let all = self.all.iter().chain(named).chain(&self.rest);
        all.chain(&self.others)
    }

    /// With those that come one after another in their places, however they were given.
    pub fn placed(&self, line: &'static Line) -> Self {
        let mut new = self.clone();
        while let Some(name) = line.name(new.all.len())
            && line.place(name).is_some()
            && new.rest.is_none()
            && let Some(at) = new.named.iter().position(|(one, _)| &**one == name)
        {
            new.all.push(new.named.remove(at).1);
        }
        new.line = Some(line);
        new
    }

    /// Without the first ones, for a function that takes the others in the same way.
    pub fn skip(&self, count: usize) -> Self {
        let mut new = Self {
            named: self.named.clone(),
            rest: self.rest.clone(),
            others: self.others.clone(),
            ..Self::default()
        };
        for (place, value) in self.all.iter().enumerate().skip(count) {
            match self.line.and_then(|line| line.name(place)) {
                Some(name) => new.named.push((Rc::from(name), value.clone())),
                None => new.all.push(value.clone()),
            }
        }
        new
    }

    /// With another one before them, as `x.sum(axis=1)` is `sum(x, axis=1)`.
    pub fn after(&self, first: Value) -> Self {
        let mut new = self.skip(0);
        new.all.insert(0, first);
        new
    }

    pub fn text(&self, place: usize, name: &str) -> Option<&str> {
        self.get(place, name)?.literal()
    }

    pub fn is_true(&self, name: &str) -> bool {
        matches!(self.named(name), Some(Value::Bool(Some(true))))
    }

    /// The number, if it is known exactly.
    pub fn number(&self, place: usize, name: &str) -> Option<f64> {
        self.get(place, name)?.exact()
    }
}

impl Expression {
    /// A plain column.
    pub const fn plain() -> Self {
        Self {
            each: 0.0,
            sorts: false,
            is_one: false,
            picks: Picks::Part,
            name: None,
            count: 1.0,
            calls: Vec::new(),
        }
    }
}

impl Value {
    pub const VALUE: Self = Self::Small(Small::Value);
    pub const ROW: Self = Self::Small(Small::Row);

    pub fn number(size: Size) -> Self {
        Self::Number(Number { size, exact: false })
    }

    /// How many there are of something, and not only a number up to that.
    pub fn count_of(size: Size) -> Self {
        Self::Number(Number { size, exact: true })
    }

    pub fn exactly(number: f64) -> Self {
        Self::Number(Number {
            size: Size::of(number),
            exact: true,
        })
    }

    pub fn text() -> Self {
        Self::Text(Size::of(TEXT), None)
    }

    pub fn known(path: &str) -> Self {
        Self::Known(Rc::from(path))
    }

    pub fn object(path: &str) -> Self {
        Self::Object(Rc::new(Object {
            path: Rc::from(path),
            parts: Vec::new(),
            times: Size::one(),
            fed: RefCell::new(Size::one()),
        }))
    }

    pub fn items(size: Size, item: Self, name: Name) -> Self {
        let size = Some(size);
        Self::Items(Rc::new(Items { size, item, name }))
    }

    pub fn literal(&self) -> Option<&str> {
        match self {
            Self::Text(_, text) => text.as_deref(),
            _ => None,
        }
    }

    pub fn exact(&self) -> Option<f64> {
        match self {
            Self::Number(number) if number.exact => number.size.number(),
            _ => None,
        }
    }

    pub fn is_function(&self) -> bool {
        matches!(
            self,
            Self::Function(_)
                | Self::Either(_)
                | Self::Method(_)
                | Self::Known(_)
                | Self::Partial(_)
                | Self::Class(_)
        )
    }
}
