//! Goes through the code of a step like Python would, with sizes instead of values, and
//! notes the work of each line. A loop is read once, and what is in it counts as often as
//! the loop turns.

use std::collections::{BTreeMap, BTreeSet, HashMap, HashSet};
use std::rc::Rc;

use super::often::{Ends, Limit};
use super::size::{Is as SymbolIs, Range, SOME, Size, Symbol, Symbols};
use super::tree::{
    self, Body, Comparison, Does, Each, Expr, File, Function, Is as E, Makes, Op, Statement,
};
use super::value::{
    Cell, Charge, Class, Closure, Content, Expression, Given, Is, Items, Name, Number, Picks,
    Scope, Series, Small, TEXT, Unknown, Value,
};
use super::{About, Cause, Heavy, MOST_SHOWN, Own, Place, Repeat, Takes, Told, Untold, Why};
use crate::command::Type;
use crate::complexity::{Growth, Kind};
use crate::similar::similar;

/// So many bytes of a file are as much work as one piece of code.
const BYTES: usize = 16;
/// How deep functions and expressions can be inside each other here.
const DEEPEST: usize = 1_500;
/// So many values can be inside each other.
const MOST_NESTED: usize = 50;
/// Names that belong to each other with dots, as in `a.b.c`, are not longer than this.
const LONGEST_NAME: usize = 300;
/// More files of the project than this are not followed.
const MOST_FILES: usize = 50;
/// The same with more bytes in all of them together.
const MOST_TOGETHER: usize = 2_000_000;

/// One nanosecond of work, in bytes that take as long to go through.
pub(super) const NS: f64 = 1.75;
/// One simple piece of Python code.
const STEP: f64 = 20.0 * NS;
/// Calling a function.
const CALL: f64 = 50.0 * NS;
/// One turn of a loop.
const TURN: f64 = 15.0 * NS;

pub(super) type Stop = Box<Untold>;
pub(super) type Res<T> = Result<T, Stop>;

/// With these, a file can have a function that no line of it defines.
const MAKES_NAMES: &[&str] = &[
    "global run",
    "globals(",
    "locals(",
    "vars(",
    "exec(",
    "setattr",
    "__getattr__",
    "__dict__",
    "sys.modules",
];
/// With these, a function can say that it takes something else than what is written.
const CHANGES_PARAMETERS: &[&str] = &[
    "__signature__",
    "__wrapped__",
    "update_wrapper",
    "defaults__",
    "__code__",
    "setattr",
];

/// Whether what comes after a statement is reached.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Flow {
    Next,
    /// Because of `return`, `break`, `continue` or `raise`.
    Leaves,
}

/// How much a `continue`, `break`, `return` or `raise` can end that was read. The later ones
/// end more.
#[derive(Clone, Copy, Default, PartialEq, Eq, PartialOrd, Ord)]
enum Out {
    #[default]
    Nothing,
    Turn,
    Loop,
    Function,
    Step,
}

pub(super) struct Loop {
    pub turns: Size,
    /// How often the work in it happens, if that is less often.
    pub often: Option<Size>,
    /// What it counts with, from 0 up.
    pub counter: Option<Symbol>,
    /// The name that has the number of the turn, if no line in it changes that.
    counts: Option<String>,
    /// How many of its lines give something to each name.
    pub sets: HashMap<String, usize>,
    /// It is a loop of the user, and the code says exactly how often it turns.
    pub is_known: bool,
    /// It is no loop, but an `if` that is only so every so many turns.
    is_rare: bool,
    /// See the field of `Charge` with this name.
    is_over_pairs: bool,
    at: (usize, usize),
    name: Name,
}

impl Loop {
    fn new(turns: Size, at: (usize, usize), name: Name) -> Self {
        Self {
            turns,
            often: None,
            counter: None,
            counts: None,
            sets: HashMap::new(),
            is_known: false,
            is_rare: false,
            is_over_pairs: false,
            at,
            name,
        }
    }
}

/// The loops around a piece of work.
struct Around {
    /// Whether the code says how often each of them turns, as far as they do not grow.
    is_sure: bool,
    /// See the fields of `Charge` with these names.
    loops: Vec<(usize, usize)>,
    again: Vec<(usize, usize)>,
    times: f64,
}

/// A function that is being read.
#[derive(Default)]
pub(super) struct Running {
    returned: Option<Value>,
    /// What it gave with `yield`, and how many of those.
    items: Option<(Size, Value)>,
    pub born: usize,
    /// What `self` is, for a method.
    owner: Option<Value>,
}

/// A function that calls itself, see `turns.rs`.
pub(super) struct Again {
    pub code: *const Function,
    /// What gets smaller, and how large it is at first.
    pub measure: Measure,
    pub whole: Size,
    pub loops: usize,
    /// How much of it each call gets, and how many calls there are.
    pub shares: Vec<f64>,
    pub calls: usize,
    pub gives: Value,
}

/// What gets smaller when a function calls itself.
#[derive(Clone, Copy)]
pub(super) enum Measure {
    /// A parameter, by its place.
    Argument(usize),
    /// What is between two numbers, such as `high - low`.
    Between(usize, usize),
}

pub(super) struct Reader<'a> {
    pub about: &'a About,
    files: Vec<Rc<File>>,
    /// The bytes in them.
    bytes: usize,
    modules: HashMap<String, Value>,
    pub symbols: Symbols,
    pub cells: Vec<Cell>,
    pub charges: Vec<Charge>,
    pub loops: Vec<Loop>,
    /// How many pieces of code were looked at, and how many may be, counting those in loops
    /// and functions again each time. This also keeps the memory small, because all that
    /// is kept was counted before.
    pub steps: usize,
    most: usize,
    pub depth: usize,
    /// The file and the line that is being read.
    pub at: (usize, usize),
    pub running: Vec<Running>,
    pub active: Vec<*const Function>,
    pub again: Vec<Again>,
    /// Whether Polars did anything yet.
    pub has_tables: bool,
    /// Lists that get only what they do not have yet.
    guarded: Vec<usize>,
    /// The loops that count less for now, with what they were before.
    pub limits: Vec<(usize, Size, Option<Size>)>,
    /// For what comes after an `if`, if it is worked out once.
    rest_once: Option<Symbol>,
    /// For each `if` and the like around the line that is being read, how many loops are
    /// around that. Nobody knows how often those get to the line.
    unsure: Vec<usize>,
    /// What gets the next comprehension takes everything out of it.
    takes_all: bool,
    /// What the lines that were read can end before all of it is done.
    ends: Out,
    /// How many lines of all files give something to a field of this name.
    pub fields: HashMap<String, usize>,
    /// The names of each class, with the class that it takes others from.
    classes: Vec<(Rc<Scope>, Bases)>,
}

/// What `super()` is in a class.
#[derive(Clone)]
enum Bases {
    None,
    One(Rc<Class>),
    Many,
}

/// Reads the file of a step and its function `run`. Looks at no more than `most` pieces of
/// code, and says how many those were.
pub(super) fn read(about: &About, most: usize) -> (Result<Told, Untold>, usize) {
    let mut reader = Reader {
        about,
        files: Vec::new(),
        bytes: 0,
        modules: HashMap::new(),
        symbols: Symbols::new(most),
        cells: Vec::new(),
        charges: Vec::new(),
        loops: Vec::new(),
        steps: 0,
        most,
        depth: 0,
        at: (0, 0),
        running: Vec::new(),
        active: Vec::new(),
        again: Vec::new(),
        guarded: Vec::new(),
        limits: Vec::new(),
        rest_once: None,
        unsure: Vec::new(),
        takes_all: false,
        ends: Out::Nothing,
        fields: HashMap::new(),
        classes: Vec::new(),
        has_tables: false,
    };
    let told = reader.step().map_err(|untold| *untold);
    let looked_at = reader.looked_at().min(most);
    drop(reader);
    Scope::end();
    (told, looked_at)
}

impl Reader<'_> {
    fn step(&mut self) -> Res<Told> {
        for (input, _) in self.about.inputs.iter().enumerate() {
            // So that input 0 has the symbols 0 and 1, and so on.
            self.symbols.add(SymbolIs::Rows(input));
            self.symbols.add(SymbolIs::Columns(input));
        }
        let scope = self.file(&self.about.path, &self.about.code)?;
        let Some(run) = scope.find("run") else {
            return self.stop(match self.files[0].mentions(MAKES_NAMES) {
                true => Why::Holds("run".to_owned()),
                false => Why::NoRun,
            });
        };
        self.charges.clear();
        let given = self.arguments(&run)?;
        let returned = self.call(&run, given)?;
        let returned = self.finished(returned)?;
        let gives = self.results(&returned)?;
        self.told(gives)
    }

    /// Reads a file of the project, and keeps the names in it.
    fn file(&mut self, path: &str, code: &[u8]) -> Res<Rc<Scope>> {
        self.spend(code.len() / BYTES)?;
        let file = tree::read(path, code).map_err(|(why, line)| {
            let place = line.map(|line| place_in(&File::without_tree(path, code), line));
            Box::new(Untold { why, place })
        })?;
        let file = Rc::new(file);
        self.files.push(file.clone());
        super::often::fields(&file.body, &mut self.fields);
        let index = self.files.len() - 1;
        let scope = Scope::inside(None);
        let name = match index {
            0 => path
                .rsplit('/')
                .next()
                .unwrap_or(path)
                .trim_end_matches(".py"),
            _ => path,
        };
        scope.set(
            "__name__",
            Value::Text(Size::of(TEXT), Some(Rc::from(name))),
        );
        scope.set("__file__", Value::Path(None));
        let before = (self.at, std::mem::take(&mut self.loops));
        let (charges, ends) = (self.charges.len(), self.ends);
        let unsure = std::mem::take(&mut self.unsure);
        self.at = (index, 0);
        self.running.push(Running::default());
        let inside = (
            self.depth,
            self.running.len(),
            self.active.len(),
            self.again.len(),
        );
        for statement in &file.body {
            match self.statement(statement, &scope) {
                Ok(_) => {}
                // What a file does when it is loaded is no work of the step. It only
                // matters if the step uses what comes out of it.
                Err(stop) if !is_final(&stop.why) => {
                    self.depth = inside.0;
                    self.running.truncate(inside.1);
                    self.active.truncate(inside.2);
                    self.again.truncate(inside.3);
                    self.limits.clear();
                    self.unsure.clear();
                    self.loops.clear();
                    self.guarded.clear();
                    self.forget(statement, &scope);
                }
                Err(stop) => return Err(stop),
            }
        }
        self.running.pop();
        self.charges.truncate(charges);
        (self.at, self.loops) = before;
        (self.ends, self.unsure) = (ends, unsure);
        Ok(scope)
    }

    /// Nobody knows what the names in these lines are now, also of what they change.
    fn forget(&mut self, statement: &Statement, scope: &Scope) {
        let mut names = assigned(std::slice::from_ref(statement));
        tree::walk(statement, &mut |expr| {
            if let E::Name(name) = &expr.is
                && matches!(scope.find(name), Some(Value::Cell(_)))
            {
                names.insert(name.clone());
            }
        });
        for name in names {
            let unknown = self.unknown_large(&name);
            scope.set(&name, unknown);
        }
    }

    /// What Cakrawala gives to `run`.
    fn arguments(&mut self, run: &Value) -> Res<Given> {
        let mut given = Given::default();
        let Value::Function(closure) = run else {
            // It can be anything that can be called.
            return self.stop(Why::Holds("run".to_owned()));
        };
        let mut asked = closure.clone();
        while let Some(real) = asked.wraps.clone() {
            asked = real;
        }
        if let Err(untold) = self.agrees(&asked) {
            return match self.is_as_written(closure) {
                true => Err(untold),
                false => self.stop(Why::Holds("run".to_owned())),
            };
        }
        let scope = asked.scope.clone();
        let about = self.about;
        for parameter in &asked.code.parameters {
            let name = &parameter.name[..];
            let input = about.inputs.iter().position(|(input, _)| input == name);
            let value = if let Some(input) = input {
                let kind = self.kind(parameter.kind.as_ref(), &scope);
                self.input(input, &kind)
            } else if let Some(setting) = about.settings.get(name) {
                match (setting.kind, setting.text.replace('_', "").parse::<f64>()) {
                    ("integer" | "float", Ok(number)) => Value::exactly(number),
                    ("integer" | "float", Err(_)) => Value::number(Size::of(10.0)),
                    ("boolean", _) => Value::Bool(Some(setting.text == "true")),
                    _ => Value::Text(Size::of(TEXT), Some(Rc::from(&setting.text[..]))),
                }
            } else if about.gives.contains_key(name) {
                Value::Path(None)
            } else if parameter.default.is_some() {
                continue;
            } else {
                return self.stop(Why::Takes(name.to_owned(), None));
            };
            given.named.push((Rc::from(name), value));
        }
        Ok(given)
    }

    /// Whether this is a function as it is written in a file. Python can say other parameters
    /// for a method, for what a decorator or another function made, and for one that was
    /// changed.
    fn is_as_written(&self, run: &Closure) -> bool {
        run.owner.is_none()
            && run.wraps.is_none()
            && run.scope.around.is_none()
            && run.code.decorators.is_empty()
            && !self.files[run.file].mentions(CHANGES_PARAMETERS)
    }

    /// Whether `run` takes all inputs, and nothing that the step does not get. If not,
    /// `step.py` stops for the same reason. It also refuses a setting that `run` does not
    /// take, which nobody says here.
    fn agrees(&self, run: &Closure) -> Res<()> {
        let about = self.about;
        let parameters = &run.code.parameters;
        let stop = |why, line| {
            let place = Some(self.place((run.file, line)));
            Err(Box::new(Untold { why, place }))
        };
        let inputs = about.inputs.iter().map(|(input, _)| input);
        let given = inputs.chain(about.settings.keys());
        let given: Vec<&String> = given.chain(about.gives.keys()).collect();
        for one in parameters {
            if one.default.is_none() && !given.contains(&&one.name) {
                let is_left = |name: &&&String| parameters.iter().all(|one| one.name != ***name);
                let left = given.iter().filter(is_left).map(|name| &name[..]);
                let meant = similar(&one.name, left).map(str::to_owned);
                return stop(Why::Takes(one.name.clone(), meant), one.line);
            }
        }
        let takes = |input: &str| parameters.iter().any(|one| one.name == input);
        match about.inputs.iter().find(|(input, _)| !takes(input)) {
            Some((input, _)) => stop(Why::Leaves(input.clone()), run.code.line),
            None => Ok(()),
        }
    }

    /// The whole name of the type of a parameter, such as `polars.LazyFrame`.
    fn kind(&mut self, kind: Option<&Expr>, scope: &Rc<Scope>) -> String {
        let Some(kind) = kind else {
            return String::new();
        };
        match &kind.is {
            // Python looks this up later.
            E::Text(text) => {
                let (first, rest) = text.split_once('.').unwrap_or((text, ""));
                match scope.find(first) {
                    Some(Value::Known(path)) if rest.is_empty() => path.to_string(),
                    Some(Value::Known(path)) => format!("{path}.{rest}"),
                    _ => text.clone(),
                }
            }
            _ => match self.eval(kind, scope) {
                Ok(Value::Known(path)) => path.to_string(),
                _ => String::new(),
            },
        }
    }

    fn input(&mut self, input: usize, kind: &str) -> Value {
        let (name, takes) = &self.about.inputs[input];
        let name: Name = Some(Rc::from(&name[..]));
        let symbol = |offset| Symbol::try_from(input * 2 + offset).unwrap_or(Symbol::MAX);
        let (rows, columns) = (Size::symbol(symbol(0)), Size::symbol(symbol(1)));
        let content = |is_folder| {
            Value::Path(Some(Rc::new(Content {
                lines: rows.clone(),
                columns: columns.clone(),
                is_folder,
                name: name.clone(),
            })))
        };
        match takes {
            Takes::Value => match kind.trim_start_matches("builtins.") {
                "int" | "float" => {
                    let place = self.place(self.at);
                    let any = SymbolIs::Any(Why::Number, place);
                    Value::number(Size::symbol(self.symbols.add(any)))
                }
                "bool" => Value::Bool(None),
                _ => Value::text(),
            },
            Takes::File => content(false),
            Takes::Folder => content(true),
            Takes::Table if kind.ends_with("Path") => content(false),
            Takes::Table => {
                let mut frame = super::tables::frame(rows, columns, name);
                frame.pandas = kind.starts_with("pandas") || kind.starts_with("pyarrow");
                frame.waits = kind.ends_with("LazyFrame").then(Rc::default);
                Value::Frame(Rc::new(frame))
            }
        }
    }

    /// What the step makes, as Cakrawala saves it. That is work too.
    fn results(&mut self, returned: &Value) -> Res<BTreeMap<String, Size>> {
        let mut gives = BTreeMap::new();
        let about = self.about;
        let fields = match returned {
            Value::Cell(cell) => self.cells[*cell].fields.clone(),
            _ => BTreeMap::new(),
        };
        let is_all = !about.gives.is_empty()
            && about
                .gives
                .keys()
                .all(|name| fields.contains_key(&name[..]));
        for (name, kind) in &about.gives {
            let value = match is_all {
                true => &fields[&name[..]],
                false if about.gives.len() == 1 => returned,
                false => continue,
            };
            let value = self.finished(value.clone())?;
            if let (true, Value::Unknown(unknown)) = (kind.is_table(), &value) {
                let name = unknown.name.to_string();
                return self.stop(Why::Holds(name));
            }
            let size = self.size(&value).unwrap_or_else(Size::one);
            if kind.is_table() {
                let cells = match &value {
                    Value::Frame(frame) => self.symbols.times(&size, &frame.columns),
                    _ => size.clone(),
                };
                self.charge(Kind::Save, &cells.scaled(60.0 * NS), None);
            } else if matches!(kind, Type::File(_)) {
                self.charge(Kind::Save, &size.scaled(NS), None);
            }
            gives.insert(name.clone(), size);
        }
        Ok(gives)
    }

    /// Adds everything up.
    fn told(&mut self, gives: BTreeMap<String, Size>) -> Res<Told> {
        let mut costs: BTreeMap<Kind, Size> = BTreeMap::new();
        let mut sum = Size::default();
        for charge in &self.charges {
            let one = costs.entry(charge.kind).or_default();
            *one = one.plus(&charge.size);
            sum = sum.plus(&charge.size);
        }
        let range = self.symbols.range(&sum);
        let power = |range: &Range| range.most.map(|(power, _)| power);
        if power(&range) != Some(range.least.0) {
            let is_worst = |charge: &&Charge| {
                let one = self.symbols.range(&charge.size);
                power(&one).is_none_or(|most| most > range.least.0)
            };
            let worst = self.charges.iter().find(is_worst);
            let (why, place) = worst
                .and_then(|charge| Some((charge, self.symbols.doubt(&charge.size)?)))
                .map_or((Why::Turns, None), |(charge, (why, place))| {
                    // The inner loop, or the line itself.
                    let at = charge.loops.last().copied().unwrap_or(charge.at);
                    (why, place.or_else(|| Some(self.place(at))))
                });
            return Err(Box::new(Untold { why, place }));
        }
        let (power, log) = range.least;
        let growth = Growth { power, log };
        let (heavy, pairs) = match self.cross_join(growth) {
            Some((heavy, pairs)) => (Some(heavy), Some(pairs)),
            None => (self.heavy(growth), None),
        };
        let repeats = match heavy {
            Some(_) => Vec::new(),
            None => self.repeats(),
        };
        Ok(Told {
            symbols: std::mem::take(&mut self.symbols),
            costs: costs.into_iter().collect(),
            gives,
            growth,
            heavy,
            pairs,
            repeats,
        })
    }

    /// The line that pairs all rows of two tables, if that is what makes it grow so fast,
    /// with the rows of both. What is then done with all those pairs is only heavy because
    /// of it.
    fn cross_join(&self, growth: Growth) -> Option<(Heavy, (Size, Size))> {
        if growth.power < 2 {
            return None;
        }
        let (place, worst) = self.worst(self.charges.iter())?;
        // Comparing all rows and training pair things themselves.
        let is_own = matches!(worst.kind, Kind::Pairs | Kind::Fit);
        if worst.pairs.is_none() && (is_own || !worst.is_over_pairs) {
            return None;
        }
        let power = |size: &Size| self.symbols.range(size).least.0;
        let pairs = self.charges[..=place].iter().filter(|charge| {
            // Not one that only gets the pairs of another one.
            let is_first = |(one, other): &(Size, Size)| {
                power(one) < growth.power && power(other) < growth.power
            };
            charge.loops.is_empty()
                && charge.pairs.as_ref().is_some_and(is_first)
                && power(&charge.size) == growth.power
        });
        let (_, join) = self.worst(pairs)?;
        let heavy = Heavy {
            cause: Cause::Pairs(None),
            places: vec![self.place(join.at)],
        };
        Some((heavy, join.pairs.clone()?))
    }

    /// The loops that go over an input more often than once, and the code says how often.
    fn repeats(&self) -> Vec<Repeat> {
        // What the loops do more than once, and the largest part that goes over an input.
        type Found<'a> = (Size, Option<(f64, &'a Charge)>);
        let mut all: BTreeMap<&[(usize, usize)], Found<'_>> = BTreeMap::new();
        let today = [(Some(1e4), 5.0); 64];
        for charge in self.charges.iter().filter(|one| !one.again.is_empty()) {
            let (more, largest) = all.entry(&charge.again).or_default();
            *more = more.plus(&charge.size.scaled(1.0 - 1.0 / charge.times));
            let size = self.symbols.today(&charge.size, &today).unwrap_or(0.0);
            if self.symbols.is_large(&charge.size) && largest.is_none_or(|(old, _)| size > old) {
                *largest = Some((size, charge));
            }
        }
        let all = all.into_iter().filter_map(|(places, (more, largest))| {
            let (_, charge) = largest?;
            let cause = Cause::Again(over(&charge.over), charge.times.round() as u64);
            let places = places.iter().map(|at| self.place(*at)).collect();
            let heavy = Heavy { cause, places };
            Some(Repeat { heavy, more })
        });
        all.collect()
    }

    /// The one that grows the most, and of those the largest, with its place among these.
    fn worst<'b>(&self, all: impl Iterator<Item = &'b Charge>) -> Option<(usize, &'b Charge)> {
        let today = [(Some(1e4), 5.0); 64];
        let of = |charge: &Charge| {
            let range = self.symbols.range(&charge.size);
            let size = self.symbols.today(&charge.size, &today).unwrap_or(0.0);
            // What happens after `run` has no line, and only takes as long as what made it.
            (range.least, (charge.at.1 > 0, size))
        };
        all.enumerate().max_by(|(_, one), (_, other)| {
            let (one, other) = (of(one), of(other));
            let by_size = one.1.1.total_cmp(&other.1.1);
            one.0
                .cmp(&other.0)
                .then(one.1.0.cmp(&other.1.0))
                .then(by_size)
        })
    }

    /// The lines that make it grow so fast.
    fn heavy(&self, growth: Growth) -> Option<Heavy> {
        if growth.power < 2 {
            return None;
        }
        let (_, worst) = self.worst(self.charges.iter())?;
        let mut lines = worst.loops.clone();
        let name = over(&worst.over);
        let cause = match lines.len() {
            0 => Cause::Call(name),
            1 => Cause::Inside(name),
            _ if worst.is_loop => Cause::Loops(name),
            _ => Cause::Inside(name),
        };
        if !worst.is_loop {
            lines.push(worst.at);
        }
        lines.dedup();
        let first = lines.len().saturating_sub(4);
        let places = lines[first..].iter().map(|at| self.place(*at));
        Some(Heavy {
            cause,
            places: places.collect(),
        })
    }

    pub fn place(&self, (file, line): (usize, usize)) -> Place {
        match self.files.get(file) {
            Some(file) => place_in(file, line),
            None => Place {
                file: self.about.path.clone(),
                line,
                code: String::new(),
                indent: 0,
            },
        }
    }

    pub fn stop<T>(&self, why: Why) -> Res<T> {
        let place = Some(self.place(self.at));
        Err(Box::new(Untold { why, place }))
    }

    /// The names of what is called are the user's, so they can be long.
    pub fn stop_at_call<T>(&self, name: &str) -> Res<T> {
        let last = name.rsplit('.').next().unwrap_or(name);
        self.stop(Why::Call(last.chars().take(40).collect()))
    }

    pub fn count(&mut self) -> Res<()> {
        self.spend(1)
    }

    /// Looks at so many pieces, or stops if that is too much.
    pub fn spend(&mut self, pieces: usize) -> Res<()> {
        self.steps = self.steps.saturating_add(pieces);
        match self.is_over() {
            true => Err(Box::new(Untold {
                why: Why::TooMuch,
                place: None,
            })),
            false => Ok(()),
        }
    }

    fn looked_at(&self) -> usize {
        self.steps.saturating_add(self.symbols.looked.get())
    }

    /// For what cannot stop itself. Whoever counts next stops everything.
    pub fn is_over(&self) -> bool {
        self.looked_at() > self.most
    }

    // Sizes and work

    /// How often something happens for each time that a thing was made which had so many
    /// loops around it.
    pub fn turns_since(&self, born: usize) -> Size {
        let inner = self.loops.iter().skip(born);
        inner.fold(Size::one(), |all, one| self.symbols.times(&all, &one.turns))
    }

    pub fn charge(&mut self, kind: Kind, size: &Size, over: Name) {
        self.charge_as(kind, size, over, false);
    }

    fn around(&self) -> Around {
        let mut around = Around {
            is_sure: true,
            loops: Vec::new(),
            again: Vec::new(),
            times: 1.0,
        };
        let unsure = self.unsure.iter().copied().max().unwrap_or(0);
        for (place, one) in self.loops.iter().enumerate() {
            if self.symbols.is_large(&one.turns) {
                around.loops.push(one.at);
                continue;
            }
            // What is inside of a loop that grows goes over nothing as a whole.
            if !around.loops.is_empty() {
                continue;
            }
            let turns = one.often.is_none().then_some(&one.turns);
            match turns.and_then(Size::number) {
                Some(_) if (one.is_known || one.is_rare) && place < unsure => {}
                Some(often) if one.is_known || one.is_rare => {
                    if often >= 2.0 {
                        around.again.push(one.at);
                    }
                    around.times *= often;
                }
                Some(often) if (often - 1.0).abs() < 1e-9 => {}
                // Nobody knows how often this one turns, so all of them together neither.
                _ => around.is_sure = false,
            }
        }
        // A part of the turns, such as each third of ten.
        let is_whole = (around.times - around.times.round()).abs() < 1e-6 * around.times;
        if !around.is_sure || !is_whole || around.times < 2.0 {
            around.again.clear();
        }
        if around.again.is_empty() {
            around.times = 1.0;
        }
        around
    }

    /// Whether it grows at least with the square of the data.
    fn is_squared(&self, size: &Size) -> bool {
        self.symbols.range(size).least.0 >= 2
    }

    /// Nobody knows how often the work happens that was found since then.
    fn forget_how_often(&mut self, start: usize) {
        for charge in self.charges.iter_mut().skip(start) {
            charge.again.clear();
            (charge.times, charge.is_sure) = (1.0, false);
        }
    }

    /// Reads something that may not happen each time.
    fn maybe<T>(&mut self, does: impl FnOnce(&mut Self) -> Res<T>) -> Res<T> {
        self.unsure_with(self.loops.len(), does)
    }

    /// Reads something that can stop at any place, also in the middle of a loop in it.
    fn interrupted<T>(&mut self, does: impl FnOnce(&mut Self) -> Res<T>) -> Res<T> {
        self.unsure_with(usize::MAX, does)
    }

    fn unsure_with<T>(&mut self, loops: usize, does: impl FnOnce(&mut Self) -> Res<T>) -> Res<T> {
        let before = self.unsure.len();
        self.unsure.push(loops);
        let done = does(self);
        self.unsure.truncate(before);
        done
    }

    /// At the end of a loop or a function: what ends only that matters no more.
    fn ends_inside(&mut self, own: Out, before: Out) {
        if self.ends <= own {
            self.ends = Out::Nothing;
        }
        self.ends = self.ends.max(before);
    }

    fn charge_as(&mut self, kind: Kind, size: &Size, over: Name, is_loop: bool) {
        let all = self.symbols.times(size, &self.often(0));
        let is_over_pairs = over.is_none() && self.is_squared(size)
            || self.loops.iter().any(|one| one.is_over_pairs);
        let size = self.symbols.amount(&all);
        self.steps += size.len() / 4;
        let is_sure = self.unsure.is_empty();
        let Around {
            is_sure: is_known,
            loops,
            again,
            times,
        } = self.around();
        let is_sure = is_sure && is_known;
        if let Some(last) = self.charges.last_mut()
            && last.kind == kind
            && last.at == self.at
            && last.is_loop == is_loop
            && last.is_over_pairs == is_over_pairs
            && last.is_sure == is_sure
            && last.over == over
            && last.loops == loops
            && last.again == again
            && last.times.total_cmp(&times).is_eq()
        {
            last.size = last.size.plus(&size);
            return;
        }
        self.charges.push(Charge {
            kind,
            size,
            at: self.at,
            loops,
            over,
            is_loop,
            again,
            times,
            is_sure,
            pairs: None,
            is_over_pairs,
        });
    }

    /// Simple Python code, which counts as part of the loops around it.
    pub fn work(&mut self, bytes: f64) {
        let last = self.loops.iter().rev();
        let mut last = last.filter(|one| self.symbols.is_large(&one.turns));
        let name = last.next().and_then(|one| one.name.clone());
        self.charge_as(Kind::Loops, &Size::of(bytes), name, true);
    }

    /// Does something without counting its work, and returns that.
    pub fn aside<T>(&mut self, does: impl FnOnce(&mut Self) -> Res<T>) -> Res<(T, Vec<Charge>)> {
        let start = self.charges.len();
        let loops = std::mem::take(&mut self.loops);
        let unsure = std::mem::take(&mut self.unsure);
        let done = does(self);
        (self.loops, self.unsure) = (loops, unsure);
        let start = start.min(self.charges.len());
        Ok((done?, self.charges.split_off(start)))
    }

    /// Counts work that was put aside.
    pub fn replay(&mut self, charges: &[Charge]) {
        let turns = self.often(0);
        let around = self.around();
        for charge in charges {
            let size = self.symbols.times(&charge.size, &turns);
            let size = self.symbols.amount(&size);
            let mut one = Charge {
                size,
                loops: [&around.loops[..], &charge.loops].concat(),
                ..charge.clone()
            };
            one.is_sure = charge.is_sure && self.unsure.is_empty() && around.is_sure;
            if !around.is_sure {
                (one.again, one.times) = (Vec::new(), 1.0);
            } else if around.loops.is_empty() && !charge.is_sure {
                // Only the loops inside of it count.
            } else if around.loops.is_empty() {
                one.again = [&around.again[..], &charge.again].concat();
                one.times = around.times * charge.times;
            } else {
                (one.again, one.times) = (around.again.clone(), around.times);
            }
            self.charges.push(one);
        }
    }

    /// How many items something has, or how long it is.
    pub fn size(&mut self, value: &Value) -> Option<Size> {
        Some(match value {
            Value::Cell(cell) => self.size_of_cell(*cell),
            Value::Text(size, _) | Value::Tree(size, _) => size.clone(),
            Value::Tuple(all) => Size::of(all.len() as f64),
            Value::Items(items) => items.size.clone()?,
            Value::Frame(frame) => frame.rows.clone(),
            Value::Series(series) => series.rows.clone(),
            Value::Array(shape) => shape.first().cloned().unwrap_or_else(Size::one),
            Value::Grouped(grouped) => Size::symbol(grouped.groups),
            Value::File(Some(content)) | Value::Path(Some(content)) => content.lines.clone(),
            _ => return None,
        })
    }

    pub fn size_of_cell(&mut self, cell: usize) -> Size {
        let Some(found) = self.cells.get_mut(cell) else {
            return Size::one();
        };
        found.was_read = true;
        let size = found.later.clone().unwrap_or_else(|| found.size.clone());
        size.plus(&Size::of(found.fields.len() as f64))
    }

    /// Everything in it, for what goes through all of it. An array has several dimensions.
    pub fn volume(&mut self, value: &Value) -> Size {
        self.volume_within(value, 0)
    }

    fn volume_within(&mut self, value: &Value, depth: usize) -> Size {
        self.steps += 1;
        if self.is_over() {
            return Size::one();
        }
        let own = match value {
            Value::Array(shape) => {
                let all = shape.iter();
                return all.fold(Size::one(), |all, one| self.symbols.times(&all, one));
            }
            Value::Frame(frame) => return self.symbols.times(&frame.rows, &frame.columns),
            Value::Object(object) => return object.fed.borrow().clone(),
            _ => self.size(value).unwrap_or_else(Size::one),
        };
        let inside: Vec<Value> = match value {
            Value::Cell(cell) if depth < 4 => {
                let cell = &self.cells[*cell];
                let fields = cell.fields.values().cloned();
                let mut sum = Size::default();
                for field in fields.collect::<Vec<_>>() {
                    sum = sum.plus(&self.volume_within(&field, depth + 1));
                }
                let item = self.cells.get(match value {
                    Value::Cell(cell) => *cell,
                    _ => 0,
                });
                let item = item.and_then(|cell| cell.item.clone());
                let each = item.map_or_else(Size::one, |item| self.volume_within(&item, depth + 1));
                return sum.plus(&self.symbols.times(&own, &each));
            }
            Value::Tuple(all) if depth < 4 => all.to_vec(),
            Value::Items(items) if depth < 4 => {
                let each = self.volume_within(&items.item, depth + 1);
                return self.symbols.times(&own, &each);
            }
            _ => Vec::new(),
        };
        let mut sum = own;
        for one in inside {
            sum = sum.plus(&self.volume_within(&one, depth + 1));
        }
        sum
    }

    /// Whether there can be as much in it as in an input.
    pub fn is_large(&mut self, value: &Value) -> bool {
        if let Value::Unknown(unknown) = value {
            let turns = self.turns_since(unknown.born);
            return unknown.is_large || self.symbols.is_large(&turns);
        }
        if let Value::Expr(_) | Value::Number(_) = value {
            return false;
        }
        let volume = self.volume(value);
        self.symbols.is_large(&volume)
    }

    pub fn unknown(&self, name: &str) -> Value {
        Value::Unknown(Rc::new(Unknown {
            name: name.chars().take(40).collect::<String>().into(),
            born: self.loops.len(),
            is_large: false,
        }))
    }

    /// A number that nobody knows, such as one from the data.
    pub fn any(&mut self, why: Why) -> Size {
        let place = self.place(self.at);
        Size::symbol(self.symbols.add(SymbolIs::Any(why, place)))
    }

    /// Something between 1 and all of that.
    pub fn part_of(&mut self, whole: &Size) -> Size {
        if !self.symbols.is_large(whole) {
            return whole.clone();
        }
        let (whole, sure) = (self.symbols.amount(whole), None);
        Size::symbol(self.symbols.add(SymbolIs::Groups { whole, sure }))
    }

    pub fn as_number(&mut self, value: &Value) -> Size {
        match value {
            Value::Number(number) => number.size.clone(),
            Value::Bool(_) => Size::one(),
            Value::Known(_) | Value::Object(_) => Size::of(10.0),
            Value::Unknown(unknown) => {
                let why = Why::Holds(unknown.name.to_string());
                self.any(why)
            }
            _ => self.any(Why::Number),
        }
    }

    // Things that change

    pub fn cell(&mut self, is: Is, size: Size, item: Option<Value>) -> Value {
        self.cells.push(Cell::new(is, size, item, self.loops.len()));
        Value::Cell(self.cells.len() - 1)
    }

    pub fn list(&mut self, size: Size, item: Value, name: Name) -> Value {
        let list = self.cell(Is::List, size, Some(item));
        if let Value::Cell(cell) = list {
            self.cells[cell].name = name;
        }
        list
    }

    /// Something is added, as often as the loops say.
    pub fn grow(&mut self, cell: usize, by: &Size) {
        let turns = self.turns_since(self.cells[cell].born);
        let mut more = self.symbols.amount(&self.symbols.times(by, &turns));
        if self.guarded.contains(&cell) {
            more = self.part_of(&more);
        }
        let is_growing = self.loops.len() > self.cells[cell].born;
        let found = &mut self.cells[cell];
        found.fixed = None;
        found.has_grown |= is_growing;
        if let Some(groups) = found.member_of {
            self.symbols.grow(groups, &more);
            return;
        }
        let sum = found.size.plus(&more);
        found.size = match &found.most {
            // As in `deque(maxlen=10)`.
            Some(most) => most.clone(),
            None => sum,
        };
    }

    pub fn put(&mut self, cell: usize, item: &Value) {
        let old = self.cells[cell].item.clone();
        let item = match old {
            Some(old) => self.join(&old, item),
            None => item.clone(),
        };
        self.cells[cell].item = Some(item);
    }

    /// Whether a value is another one in each turn: a whole row, or the counter of a loop.
    pub fn is_different(&self, value: &Value) -> bool {
        self.is_different_within(value, 0)
    }

    fn is_different_within(&self, value: &Value, depth: usize) -> bool {
        match value {
            Value::Small(small) => *small == Small::Row,
            Value::Number(number) => self.symbols.has_counter(&number.size),
            Value::Tuple(all) if depth < 2 => {
                let mut first = all.iter().take(100);
                first.any(|one| self.is_different_within(one, depth + 1))
            }
            _ => false,
        }
    }

    /// Puts something into a dict or set under a key.
    pub fn insert(&mut self, cell: usize, key: &Value, item: Option<&Value>) {
        if let Some(name) = key.literal()
            && let Some(item) = item
        {
            let item = self.weak(cell, item.clone());
            let old = self.cells[cell].fields.get(name).cloned();
            let item = match old {
                Some(old) if self.loops.len() > self.cells[cell].born => self.join(&old, &item),
                _ => item,
            };
            self.cells[cell].fields.insert(Rc::from(name), item);
            return;
        }
        let turns = self.turns_since(self.cells[cell].born);
        let turns = self.symbols.amount(&turns);
        let is_different = self.is_new(key, self.cells[cell].born);
        let is_growing = self.loops.len() > self.cells[cell].born;
        let groups = match self.cells[cell].groups {
            Some(groups) => groups,
            None => {
                let whole = Size::default();
                let groups = SymbolIs::Groups { whole, sure: None };
                let groups = self.symbols.add(groups);
                self.cells[cell].groups = Some(groups);
                groups
            }
        };
        if self.symbols.is_large(&turns) {
            let old = self.symbols.whole(groups);
            // The same loop fills it, also if there are several places in its code.
            if old != turns {
                self.symbols.grow(groups, &turns);
            }
            if is_different {
                self.symbols.be_sure(groups, &turns);
            }
            self.cells[cell].size = Size::symbol(groups);
        } else {
            let size = self.cells[cell].size.plus(&turns);
            self.cells[cell].size = size;
        }
        self.cells[cell].has_grown |= is_growing;
        let old = self.cells[cell].key.clone();
        let key = old.map_or_else(|| key.clone(), |old| self.join(&old, key));
        self.cells[cell].key = Some(key);
        if let Some(item) = item {
            self.put(cell, item);
            if let Some(Value::Cell(inner)) = self.cells[cell].item.clone() {
                self.share(cell, inner, groups);
            }
        }
    }

    /// From now on, `inner` stands for all the values of a dict or list, which share what
    /// is put into them.
    fn share(&mut self, outer: usize, inner: usize, groups: Symbol) {
        if self.cells[inner].member_of.is_some() || inner == outer {
            return;
        }
        let born = self.cells[outer].born;
        let size = self.cells[inner].size.clone();
        self.cells[inner].born = born;
        if !matches!(self.cells[inner].is, Is::List | Is::Tuple | Is::Deque)
            || self.symbols.is_large(&size)
        {
            return;
        }
        let members = SymbolIs::Members { groups };
        let members = self.symbols.add(members);
        self.cells[inner].member_of = Some(groups);
        self.cells[inner].size = Size::symbol(members);
    }

    /// What is kept in something from before a loop is another number in each turn.
    fn weak(&mut self, cell: usize, value: Value) -> Value {
        match self.loops.len() > self.cells[cell].born {
            true => weakened(value),
            false => value,
        }
    }

    /// Something that is one or the other.
    pub fn join(&mut self, one: &Value, other: &Value) -> Value {
        self.steps += 1;
        // Whoever counts next stops everything.
        if self.is_over() {
            return Value::VALUE;
        }
        if self.depth > DEEPEST {
            self.steps = usize::MAX;
            return Value::VALUE;
        }
        match (one, other) {
            (Value::None | Value::Unset, other) => other.clone(),
            (one, Value::None | Value::Unset) => one.clone(),
            (Value::Bool(a), Value::Bool(b)) => Value::Bool(a.filter(|_| a == b)),
            (Value::Number(a), Value::Number(b)) => {
                let is_same = a.size == b.size;
                let exact = a.exact && b.exact && is_same;
                if is_same {
                    let size = a.size.clone();
                    return Value::Number(Number { size, exact });
                }
                Value::number(self.larger(&a.size, &b.size))
            }
            (Value::Text(a, x), Value::Text(b, y)) => {
                let text = x.clone().filter(|_| x == y);
                Value::Text(self.larger(a, b), text)
            }
            (Value::Small(a), Value::Small(b)) => {
                Value::Small(if a == b { *a } else { Small::Value })
            }
            (Value::Cell(a), Value::Cell(b)) => {
                self.unite(*a, *b);
                Value::Cell(*a)
            }
            (Value::Tuple(a), Value::Tuple(b)) if a.len() == b.len() => {
                let all = a.iter().zip(b.iter());
                let all: Vec<Value> = all.map(|(a, b)| self.join(a, b)).collect();
                Value::Tuple(all.into())
            }
            (Value::Frame(a), Value::Frame(b)) => {
                let mut frame = super::value::Frame::clone(a);
                frame.rows = self.larger(&a.rows, &b.rows);
                frame.columns = self.larger(&a.columns, &b.columns);
                frame.is_grouped &= b.is_grouped;
                frame.keys = a.keys.clone().filter(|_| a.keys == b.keys);
                frame.holds = a.holds.max(b.holds);
                frame.is_loose |= b.is_loose;
                if a.lists != b.lists {
                    self.steps += a.lists.len() + b.lists.len();
                    frame.lists = a.lists.iter().chain(b.lists.iter()).cloned().collect();
                }
                frame.name = a.name.clone().filter(|_| a.name == b.name);
                Value::Frame(Rc::new(frame))
            }
            (Value::Series(a), Value::Series(b)) => {
                let mut series = Series::clone(a);
                series.rows = self.larger(&a.rows, &b.rows);
                series.keys = a.keys.clone().filter(|_| a.keys == b.keys);
                series.holds = a.holds.max(b.holds);
                if b.picks == Picks::Same {
                    series.picks = Picks::Same;
                }
                Value::Series(Rc::new(series))
            }
            (Value::Array(a), Value::Array(b)) if a.len() == b.len() => {
                let all = a.iter().zip(b.iter());
                let all: Vec<Size> = all.map(|(a, b)| self.larger(a, b)).collect();
                Value::Array(all.into())
            }
            (Value::Items(a), Value::Items(b)) => {
                let item = self.join(&a.item, &b.item);
                let size = a.size.clone().zip(b.size.clone());
                let size = size.map(|(a, b)| self.larger(&a, &b));
                let name = a.name.clone();
                Value::Items(Rc::new(Items { size, item, name }))
            }
            (Value::Known(a), Value::Known(b)) if a == b => one.clone(),
            (Value::Function(a), Value::Function(b)) if Rc::ptr_eq(a, b) => one.clone(),
            (Value::Class(a), Value::Class(b)) if Rc::ptr_eq(a, b) => one.clone(),
            (Value::Object(a), Value::Object(b)) if a.path == b.path => {
                let fed = b.fed.borrow().clone();
                let sum = self.larger(&a.fed.borrow().clone(), &fed);
                *a.fed.borrow_mut() = sum;
                one.clone()
            }
            (Value::Expr(a), Value::Expr(b)) => Value::Expr(Rc::new(both(a, b))),
            (Value::Path(a), Value::Path(b)) => Value::Path(a.clone().or_else(|| b.clone())),
            (Value::File(a), Value::File(b)) => Value::File(a.clone().or_else(|| b.clone())),
            (Value::Tree(a, name), Value::Tree(b, _)) => {
                Value::Tree(self.larger(a, b), name.clone())
            }
            (one, other) if one.is_function() && other.is_function() => {
                Value::Either(Rc::new((one.clone(), other.clone())))
            }
            // Such as a sum of numbers in the data, before and after the first one.
            (Value::Number(_), other) | (other, Value::Number(_)) if self.is_plain(other) => {
                Value::VALUE
            }
            (one, other) => {
                // Two small things of different kinds are a small thing.
                if self.is_plain(one) && self.is_plain(other) {
                    return Value::VALUE;
                }
                match self.is_large(one) || self.is_large(other) {
                    true => self.unknown_large("this"),
                    false => self.unknown("this"),
                }
            }
        }
    }

    /// Whether nothing about it can grow.
    pub fn is_plain(&mut self, value: &Value) -> bool {
        self.steps += 1;
        if self.is_over() {
            return false;
        }
        match value {
            Value::None | Value::Unset | Value::Bool(_) | Value::Small(_) => true,
            Value::Number(number) => !self.symbols.is_large(&number.size),
            Value::Text(size, _) => !self.symbols.is_large(size),
            Value::Tuple(all) => all.iter().all(|one| self.is_plain(one)),
            Value::Path(content) => content.is_none(),
            _ => false,
        }
    }

    pub fn larger(&self, one: &Size, other: &Size) -> Size {
        let (a, b) = (self.symbols.range(one), self.symbols.range(other));
        let key = |range: &Range| (range.most.is_none(), range.most, range.least);
        let is_less = match key(&a) == key(&b) {
            true => match (one.number(), other.number()) {
                (Some(a), Some(b)) => a < b,
                _ => false,
            },
            false => key(&a) < key(&b),
        };
        if is_less { other.clone() } else { one.clone() }
    }

    /// Two that can be the same thing are one from now on.
    fn unite(&mut self, one: usize, other: usize) {
        if one == other {
            return;
        }
        let from = self.cells[other].clone();
        let into = self.cells[one].clone();
        let mut new = into.clone();
        new.size = self.larger(&into.size, &from.size);
        new.fixed = None;
        new.born = into.born.min(from.born);
        new.most = into.most.clone().or(from.most.clone());
        // Before their items, because one can be in the other.
        self.cells[one] = new.clone();
        self.cells[other] = new;
        let mix = |reader: &mut Self, a: Option<Value>, b: Option<Value>| match (a, b) {
            (Some(a), Some(b)) => Some(reader.join(&a, &b)),
            (a, b) => a.or(b),
        };
        self.depth += 1;
        if self.depth < DEEPEST {
            let item = mix(self, into.item, from.item);
            let key = mix(self, into.key, from.key);
            let mut fields = into.fields;
            for (name, value) in from.fields {
                let old = fields.get(&name).cloned();
                if let Some(value) = mix(self, old, Some(value)) {
                    fields.insert(name, value);
                }
            }
            for cell in [one, other] {
                let cell = &mut self.cells[cell];
                (cell.item, cell.key) = (item.clone(), key.clone());
                cell.fields = fields.clone();
                cell.makes = into.makes.clone().or(from.makes.clone());
                cell.groups = into.groups.or(from.groups);
                cell.member_of = into.member_of.or(from.member_of);
            }
        }
        self.depth -= 1;
    }

    // Statements

    fn body(&mut self, body: &Body, scope: &Rc<Scope>) -> Res<Flow> {
        let unsure = self.unsure.len();
        let done = self.lines(body, scope);
        self.unsure.truncate(unsure);
        done
    }

    fn lines(&mut self, body: &Body, scope: &Rc<Scope>) -> Res<Flow> {
        let (guards, limits) = (self.guarded.len(), self.limits.len());
        let mut can_leave = false;
        let mut flow = Flow::Next;
        let mut once = Vec::new();
        for (place, statement) in body.iter().enumerate() {
            flow = match &statement.does {
                Does::If(tests, last) => {
                    self.count()?;
                    self.at.1 = statement.line;
                    self.depth += 1;
                    if self.depth > DEEPEST {
                        return self.stop(Why::TooDeep);
                    }
                    self.rest_once = None;
                    let flow = self.branches(tests, last, &body[place + 1..], scope)?;
                    self.depth -= 1;
                    if let (Some(symbol), [(test, _)]) = (self.rest_once.take(), &tests[..]) {
                        once.push((symbol, test));
                    }
                    flow
                }
                _ => self.statement(statement, scope)?,
            };
            if flow == Flow::Leaves {
                break;
            }
            // The rest is only reached if nothing before it leaves.
            if self.ends > Out::Nothing && !can_leave {
                can_leave = true;
                self.unsure.push(self.loops.len());
            }
        }
        for (symbol, test) in once {
            if self.is_there(test, false, scope)? {
                self.was_once(symbol);
            }
        }
        self.guarded.truncate(guards);
        self.unlimit(limits);
        Ok(flow)
    }

    fn statement(&mut self, statement: &Statement, scope: &Rc<Scope>) -> Res<Flow> {
        self.count()?;
        self.at.1 = statement.line;
        self.depth += 1;
        if self.depth > DEEPEST {
            return self.stop(Why::TooDeep);
        }
        let flow = self.does(statement, scope);
        self.depth -= 1;
        flow
    }

    fn does(&mut self, statement: &Statement, scope: &Rc<Scope>) -> Res<Flow> {
        match &statement.does {
            Does::Def(function) => {
                let value = self.function(function, scope)?;
                let value = self.decorated(value, &function.decorators, scope)?;
                scope.set(&function.name, value);
            }
            Does::Class(class) => {
                let value = self.class(class, scope)?;
                scope.set(&class.name, value);
            }
            Does::Return(value) => {
                let value = match value {
                    Some(value) => self.eval(value, scope)?,
                    None => Value::None,
                };
                let old = self.running.last_mut().and_then(|one| one.returned.take());
                let value = match old {
                    Some(old) => self.join(&old, &value),
                    None => value,
                };
                if let Some(running) = self.running.last_mut() {
                    running.returned = Some(value);
                }
                self.ends = self.ends.max(Out::Function);
                return Ok(Flow::Leaves);
            }
            Does::Raise(value) => {
                // Whatever is worked out for a message happens once.
                if let Some(value) = value {
                    let (charges, at, depth) = (self.charges.len(), self.at, self.depth);
                    let (loops, limits) = (self.loops.len(), self.limits.len());
                    let (active, running) = (self.active.len(), self.running.len());
                    let _ = self.eval(value, scope);
                    self.charges.truncate(charges);
                    // It can have ended in the middle of something.
                    (self.at, self.depth) = (at, depth);
                    self.unlimit(limits);
                    self.loops.truncate(loops);
                    self.active.truncate(active);
                    self.running.truncate(running);
                }
                self.ends = Out::Step;
                return Ok(Flow::Leaves);
            }
            Does::Break => {
                self.ends = self.ends.max(Out::Loop);
                return Ok(Flow::Leaves);
            }
            Does::Continue => {
                self.ends = self.ends.max(Out::Turn);
                return Ok(Flow::Leaves);
            }
            Does::Delete(all) => {
                for one in all {
                    if let E::At(of, at) = &one.is {
                        let of = self.eval(of, scope)?;
                        let at = self.eval(at, scope)?;
                        if let Value::Cell(cell) = of
                            && matches!(self.cells[cell].is, Is::List)
                        {
                            let is_last = at.exact() == Some(-1.0);
                            let size = self.size_of_cell(cell);
                            if !is_last {
                                let name = self.cells[cell].name.clone();
                                self.charge(Kind::Loops, &size.scaled(0.2), name);
                            }
                        }
                    }
                }
            }
            Does::Assign(targets, value) => {
                let value = self.eval(value, scope)?;
                for target in targets {
                    self.assign(target, value.clone(), scope)?;
                }
            }
            Does::Change(target, op, value) => self.change(target, *op, value, scope)?,
            Does::For(one) => {
                let over = self.eval(&one.over, scope)?;
                self.at.1 = statement.line;
                self.repeat_over(&over, &one.over, &one.target, scope, &one.body)?;
                let after = self.maybe(|reader| reader.body(&one.after, scope));
                return after.map(|_| Flow::Next);
            }
            Does::While(one) => {
                self.repeat_while(one, scope)?;
                let after = self.maybe(|reader| reader.body(&one.after, scope));
                return after.map(|_| Flow::Next);
            }
            Does::If(tests, last) => return self.branches(tests, last, &[], scope),
            Does::With(items, body) => {
                let mut entered = Vec::new();
                let is_quiet = items.iter().any(|(item, _)| hides_errors(item));
                for (item, name) in items {
                    let mut value = self.eval(item, scope)?;
                    if self.is_instance(&value) {
                        entered.push(value.clone());
                        let enter = self.attribute(&value, "__enter__")?;
                        value = self.call(&enter, Given::default())?;
                    }
                    if let Some(name) = name {
                        self.assign(name, value, scope)?;
                    }
                }
                let flow = match is_quiet {
                    true => self.interrupted(|reader| reader.body(body, scope))?,
                    false => self.body(body, scope)?,
                };
                for value in entered.iter().rev() {
                    let exit = self.attribute(value, "__exit__")?;
                    let error = Given {
                        all: vec![Value::None; 3],
                        ..Given::default()
                    };
                    self.call(&exit, error)?;
                }
                return Ok(flow);
            }
            Does::Match(value, cases) => return self.cases(value, cases, scope),
            Does::Try(one) => {
                // An error can come at any place, and everything goes on without the rest.
                let flow = match one.handlers.is_empty() {
                    true => self.body(&one.body, scope)?,
                    false => self.interrupted(|reader| reader.body(&one.body, scope))?,
                };
                let before = scope.names.borrow().clone();
                let mut all = flow == Flow::Leaves;
                for (name, body) in &one.handlers {
                    if let Some(name) = name {
                        scope.set(name, Value::VALUE);
                    }
                    let flow = self.maybe(|reader| reader.body(body, scope))?;
                    self.join_names(scope, &before);
                    all &= flow == Flow::Leaves;
                }
                if flow == Flow::Next {
                    let after = self.maybe(|reader| reader.body(&one.after, scope))?;
                    all &= after == Flow::Leaves;
                }
                if self.body(&one.last, scope)? == Flow::Leaves || all {
                    return Ok(Flow::Leaves);
                }
            }
            Does::Assert(value) => {
                let value = self.eval(value, scope)?;
                if self.truth(&value) != Some(true) {
                    self.ends = Out::Step;
                }
            }
            Does::Expr(value) => {
                self.eval(value, scope)?;
            }
            Does::Import(all) => {
                for (module, name) in all {
                    let first = module.split('.').next().unwrap_or(module);
                    let value = self.import(module)?;
                    match name {
                        Some(name) => scope.set(name, value),
                        // `import a.b` gives `a`.
                        None if first == module => scope.set(first, value),
                        None => {
                            let value = self.import(first)?;
                            scope.set(first, value);
                        }
                    }
                }
            }
            Does::From(module, all) => self.import_from(module, all, scope)?,
            Does::Outer(names) => {
                let names = names.iter().map(|name| Rc::from(&name[..]));
                scope.outer.borrow_mut().extend(names);
            }
            Does::Nothing => {}
        }
        Ok(Flow::Next)
    }

    /// After two ways, a name can be what it was after either.
    fn join_names(&mut self, scope: &Scope, others: &HashMap<Rc<str>, Value>) {
        self.steps += others.len() / 4;
        let own = scope.names.borrow().clone();
        for (name, other) in others {
            let Some(own) = own.get(name) else {
                scope.names.borrow_mut().insert(name.clone(), other.clone());
                continue;
            };
            let joined = self.join(own, other);
            scope.names.borrow_mut().insert(name.clone(), joined);
        }
    }

    /// Reads `if` with its other ways. `rest` is what comes after it.
    fn branches(
        &mut self,
        tests: &[(Expr, Body)],
        last: &Body,
        rest: &[Statement],
        scope: &Rc<Scope>,
    ) -> Res<Flow> {
        // What only holds for the ways after a test, and for the rest if a way leaves.
        let mut others: Vec<Limit> = Vec::new();
        let mut is_rest = Vec::new();
        let mut after: Vec<HashMap<Rc<str>, Value>> = Vec::new();
        let mut is_open = true;
        // Whether one of the ways before can be the one that is taken.
        let mut is_unsure = false;
        let calls = self.calls();
        let mut most_calls = calls.clone();
        for (test, body) in tests {
            self.spend(scope.names.borrow().len() / 4)?;
            self.at.1 = test.line;
            let value = match is_unsure {
                true => self.maybe(|reader| reader.eval(test, scope))?,
                false => self.eval(test, scope)?,
            };
            let truth = self.truth(&value);
            if truth == Some(false) {
                continue;
            }
            let before = scope.names.borrow().clone();
            let guard = self.guard(test, scope)?;
            let guards = self.guarded.len();
            if let Some((cell, true)) = guard {
                self.guarded.push(cell);
            }
            self.set_calls(&calls);
            let limits = self.limits.len();
            others.iter().for_each(|one| self.limit(one));
            let (first, later) = self.first_turns(test, scope)?;
            let after_it = if tests.len() == 1 && last.is_empty() {
                rest
            } else {
                last
            };
            let (kept, kept_after) = match first.is_none() && later.is_none() {
                true => self.kept(test, body, after_it, scope)?,
                false => (None, None),
            };
            let once = kept.as_ref().and_then(|one| one.once);
            first.iter().chain(&kept).for_each(|one| self.limit(one));
            let rarely = self.rarely(test, body, scope)?;
            let unsure = self.unsure.len();
            is_unsure |= truth.is_none();
            if let Some((each, is_counted)) = rarely {
                let (at, name) = (self.at, None);
                let turns = Size::of(1.0 / each);
                self.loops.push(Loop {
                    is_rare: true,
                    ..Loop::new(turns, at, name)
                });
                if !is_counted {
                    self.unsure.push(self.loops.len());
                }
            } else if is_unsure {
                self.unsure.push(self.loops.len());
            }
            let flow = self.body(body, scope)?;
            if rarely.is_some() {
                self.loops.pop();
                self.settle();
            }
            self.unsure.truncate(unsure);
            if let Some(symbol) = once
                && self.is_there(test, true, scope)?
            {
                self.was_once(symbol);
            }
            self.unlimit(limits);
            let start = others.len();
            others.extend(later);
            others.extend(kept_after);
            if flow == Flow::Leaves {
                is_rest.extend(start..others.len());
            }
            most_calls = self.more_calls(&most_calls);
            self.guarded.truncate(guards);
            if flow == Flow::Next {
                after.push(scope.names.borrow().clone());
            } else if let Some((cell, false)) = guard {
                // `if x in seen: continue` guards the rest.
                self.guarded.push(cell);
            }
            *scope.names.borrow_mut() = before;
            if truth == Some(true) {
                is_open = false;
                break;
            }
        }
        if is_open {
            self.set_calls(&calls);
            let limits = self.limits.len();
            others.iter().for_each(|one| self.limit(one));
            let flow = match is_unsure {
                true => self.maybe(|reader| reader.body(last, scope))?,
                false => self.body(last, scope)?,
            };
            if flow == Flow::Next {
                after.push(scope.names.borrow().clone());
            }
            self.unlimit(limits);
            most_calls = self.more_calls(&most_calls);
        }
        self.set_calls(&most_calls);
        let Some(names) = after.pop() else {
            return Ok(Flow::Leaves);
        };
        *scope.names.borrow_mut() = names;
        for others in after {
            self.join_names(scope, &others);
        }
        // Until the end of the lines around it.
        for place in is_rest {
            if let Some(limit) = others.get(place) {
                self.limit(limit);
                self.rest_once = self.rest_once.or(limit.once);
            }
        }
        Ok(Flow::Next)
    }

    /// Every how many turns of a loop this is so, for `if i % 100 == 0` and for
    /// `if len(batch) >= 100`, when the lines then empty the batch. Also whether it is
    /// about the number of the turn, so that this is sure.
    fn rarely(&mut self, test: &Expr, body: &Body, scope: &Rc<Scope>) -> Res<Option<(f64, bool)>> {
        if self.loops.is_empty() {
            return Ok(None);
        }
        let (E::Compare(all, signs), charges) = (&test.is, self.charges.len()) else {
            return Ok(None);
        };
        let ([left, right], [sign]) = (&all[..], &signs[..]) else {
            return Ok(None);
        };
        let number = |reader: &mut Self, expr: &Expr| -> Res<Option<f64>> {
            let value = reader.eval(expr, scope)?;
            reader.charges.truncate(charges);
            Ok(value.exact().filter(|number| *number >= 2.0))
        };
        use Comparison as C;
        match (&left.is, sign) {
            (E::Binary(Op::Modulo, of, by), C::Same) => {
                let counts = self.loops.last().and_then(|one| one.counts.as_deref());
                let is_counted = is_exact(right, scope) && is_moved(of, counts);
                Ok(number(self, by)?.map(|each| (each, is_counted)))
            }
            (E::Call(called, given), C::Same | C::More | C::MoreOrSame)
                if matches!(&called.is, E::Name(name) if name == "len")
                    && scope.find("len").is_none() =>
            {
                let [tree::Argument { value: list, .. }] = &given[..] else {
                    return Ok(None);
                };
                let E::Name(name) = &list.is else {
                    return Ok(None);
                };
                let mut is_emptied = false;
                for statement in body {
                    is_emptied |= match &statement.does {
                        Does::Assign(targets, _) => targets
                            .iter()
                            .any(|one| matches!(&one.is, E::Name(one) if one == name)),
                        Does::Expr(Expr {
                            is: E::Call(called, _),
                            ..
                        }) => {
                            matches!(&called.is, E::Of(of, clear)
                                if clear == "clear" && matches!(&of.is, E::Name(one) if one == name))
                        }
                        _ => false,
                    };
                }
                let Some(Value::Cell(cell)) = scope.find(name).filter(|_| is_emptied) else {
                    return Ok(None);
                };
                let most = number(self, right)?;
                if let Some(most) = most {
                    let found = &mut self.cells[cell];
                    found.most = Some(Size::of(most));
                    (found.size, found.later) = (Size::of(most), None);
                }
                Ok(most.map(|each| (each, false)))
            }
            _ => Ok(None),
        }
    }

    /// What was made in a loop belongs to what is around it afterwards.
    fn settle(&mut self) {
        let depth = self.loops.len();
        for cell in &mut self.cells {
            cell.is_many |= cell.born > depth;
            cell.born = cell.born.min(depth);
        }
    }

    fn calls(&self) -> Vec<usize> {
        self.again.iter().map(|one| one.calls).collect()
    }

    fn set_calls(&mut self, calls: &[usize]) {
        for (one, calls) in self.again.iter_mut().zip(calls) {
            one.calls = *calls;
        }
    }

    fn more_calls(&self, calls: &[usize]) -> Vec<usize> {
        let all = self.again.iter().zip(calls);
        all.map(|(one, calls)| one.calls.max(*calls)).collect()
    }

    /// For `x in seen` and `x not in seen`, the list that this is about, and whether it is
    /// the second. Only what is not there is added to it then.
    fn guard(&mut self, test: &Expr, scope: &Rc<Scope>) -> Res<Option<(usize, bool)>> {
        let E::Compare(all, signs) = &test.is else {
            return Ok(None);
        };
        let ([item, list], [sign @ (Comparison::In | Comparison::NotIn)]) = (&all[..], &signs[..])
        else {
            return Ok(None);
        };
        let (E::Name(_) | E::Of(..), E::Name(_) | E::Tuple(_) | E::At(..)) = (&list.is, &item.is)
        else {
            return Ok(None);
        };
        let charges = self.charges.len();
        let (item, list) = (self.eval(item, scope)?, self.eval(list, scope)?);
        self.charges.truncate(charges);
        Ok(match list {
            Value::Cell(cell) if !self.is_different(&item) => {
                Some((cell, *sign == Comparison::NotIn))
            }
            _ => None,
        })
    }

    fn cases(&mut self, value: &Expr, cases: &[tree::Case], scope: &Rc<Scope>) -> Res<Flow> {
        let value = self.eval(value, scope)?;
        let before = scope.names.borrow().clone();
        let mut after = Vec::new();
        let mut is_open = true;
        for case in cases {
            self.spend(1 + scope.names.borrow().len() / 4)?;
            if let Some(expected) = &case.value {
                let expected = self.eval(expected, scope)?;
                match (value.literal(), expected.literal()) {
                    (Some(one), Some(other)) if one != other => continue,
                    _ => {}
                }
            }
            for name in &case.names {
                let part = match case.is_any {
                    true => value.clone(),
                    false if self.is_large(&value) => self.unknown(name),
                    false => Value::VALUE,
                };
                scope.set(name, part);
            }
            let flow = self.maybe(|reader| {
                if let Some(guard) = &case.guard {
                    reader.eval(guard, scope)?;
                }
                reader.body(&case.body, scope)
            })?;
            if flow == Flow::Next {
                after.push(scope.names.borrow().clone());
            }
            *scope.names.borrow_mut() = before.clone();
            is_open &= !case.is_any;
        }
        if is_open {
            after.push(before);
        }
        let Some(names) = after.pop() else {
            return Ok(Flow::Leaves);
        };
        *scope.names.borrow_mut() = names;
        for others in after {
            self.join_names(scope, &others);
        }
        Ok(Flow::Next)
    }

    /// Reads the body of a loop, which happens so often. Twice if something in it gets
    /// larger and is used in there too.
    pub fn repeat(
        &mut self,
        turns: &Size,
        name: Name,
        names: &BTreeSet<String>,
        scope: &Rc<Scope>,
        does: &mut dyn FnMut(&mut Self) -> Res<()>,
    ) -> Res<()> {
        let at = self.at;
        let turns = self.symbols.amount(turns);
        let mut numbers: Vec<(Rc<str>, Symbol, Size)> = Vec::new();
        for text in names {
            let Some(value) = scope.find(text) else {
                continue;
            };
            let value = match value {
                Value::Number(number) if !self.symbols.has_counter(&number.size) => {
                    let symbol = self.any(Why::Number);
                    if let Some((symbol, _)) = symbol.terms().find_map(|(term, _)| term.only()) {
                        numbers.push((Rc::from(&text[..]), symbol, number.size));
                    }
                    Value::number(symbol)
                }
                other => weakened(other),
            };
            scope.set(text, value);
        }
        let find = |scope: &Scope| -> HashMap<Rc<str>, Value> {
            let found = names
                .iter()
                .filter_map(|name| Some((Rc::from(&name[..]), scope.find(name)?)));
            found.collect()
        };
        let before = find(scope);
        // To copy them takes a while too, when there are many.
        let pieces: usize = self.cells.iter().map(Cell::pieces).sum();
        self.spend(pieces / 4)?;
        let (cells, charges) = (self.cells.clone(), self.charges.len());
        let (reads, grows) = (
            self.cells
                .iter()
                .map(|cell| cell.was_read)
                .collect::<Vec<_>>(),
            self.cells
                .iter()
                .map(|cell| cell.has_grown)
                .collect::<Vec<_>>(),
        );
        for cell in &mut self.cells {
            (cell.was_read, cell.has_grown) = (false, false);
        }
        let turn = |reader: &mut Self| -> Res<()> {
            let turns = turns.clone();
            let (start, before) = (reader.charges.len(), std::mem::take(&mut reader.ends));
            reader.loops.push(Loop::new(turns, at, name.clone()));
            reader.work(TURN);
            let done = does(reader);
            reader.loops.pop();
            reader.settle();
            if reader.ends > Out::Turn {
                reader.forget_how_often(start);
            }
            reader.ends_inside(Out::Loop, before);
            done
        };
        let mut turn = turn;
        turn(self)?;

        // Counters such as `count += 1` are known now.
        for (name, symbol, start) in &numbers {
            let Some(Value::Number(now)) = scope.find(name) else {
                continue;
            };
            let more = now.size.minus(&Size::symbol(*symbol));
            if more.number().is_some_and(|more| more >= 0.0)
                || !self.symbols.mentions(&more, *symbol)
            {
                let more = self.symbols.times(&more, &turns);
                let end = start.plus(&self.symbols.amount(&more));
                self.symbols
                    .set(*symbol, SymbolIs::Counter { end: end.clone() });
                scope.set(name, Value::number(end));
            }
        }

        let after = find(scope);
        let mut again = HashMap::new();
        for (name, now) in &after {
            if numbers.iter().any(|(number, ..)| number == name) {
                continue;
            }
            let Some(old) = before.get(name) else {
                continue;
            };
            if let Some(new) = self.grown(old, now, &turns, name)? {
                again.insert(name.clone(), new);
            }
        }
        let mut is_again = !again.is_empty();
        let mut later: Vec<Option<Size>> = Vec::new();
        for (index, old) in cells.iter().enumerate() {
            let cell = &self.cells[index];
            let is_used = cell.has_grown && cell.was_read && cell.size != old.size;
            is_again |= is_used;
            later.push((cell.has_grown && cell.size != old.size).then(|| cell.size.clone()));
        }
        let mut rounds = 0;
        while is_again {
            rounds += 1;
            self.charges.truncate(charges);
            let items: Vec<_> = self
                .cells
                .iter()
                .map(|cell| (cell.item.clone(), cell.key.clone(), cell.fields.clone()))
                .collect();
            let groups: Vec<_> = self.cells.iter().map(|cell| cell.groups).collect();
            let count = cells.len();
            for (index, old) in cells.iter().cloned().enumerate() {
                let (item, key, fields) = items[index].clone();
                let later = later[index].clone();
                // What is in it still belongs to these, which are empty again.
                let groups = old.groups.or(groups[index]);
                if let (None, Some(groups)) = (old.groups, groups) {
                    let (whole, sure) = (Size::default(), None);
                    self.symbols.set(groups, SymbolIs::Groups { whole, sure });
                }
                self.cells[index] = Cell {
                    groups,
                    item,
                    key,
                    fields,
                    later,
                    was_read: false,
                    has_grown: false,
                    ..old
                };
            }
            for (name, value) in &before {
                let value = again.get(name).cloned().unwrap_or_else(|| value.clone());
                scope.set(name, value);
            }
            let sizes: HashMap<Rc<str>, Option<Size>> = again
                .iter()
                .map(|(name, value)| (name.clone(), self.size(value)))
                .collect();
            turn(self)?;
            // Something that was read can grow by more now, because it goes over another
            // list that grew. If that never ends, it goes over itself.
            is_again = false;
            for index in 0..count {
                let cell = &self.cells[index];
                let Some(old) = later[index].clone().filter(|_| cell.was_read) else {
                    continue;
                };
                let most = |size: &Size| self.symbols.range(size).most;
                if most(&cell.size) <= most(&old) && most(&cell.size).is_some() {
                    continue;
                }
                if rounds > 2 {
                    let name = cell.name.as_deref().unwrap_or("this list").to_owned();
                    return self.stop(Why::Grows(name));
                }
                later[index] = Some(cell.size.clone());
                is_again = true;
            }
            for cell in &mut self.cells[..count] {
                cell.later = None;
            }
            for (name, old) in sizes {
                // If it grows more now that it is larger, nobody knows where that ends.
                let now = scope.find(&name);
                let now = now.and_then(|now| self.size(&now));
                if let (Some(old), Some(now)) = (old, now) {
                    let more = self.symbols.range(&self.symbols.amount(&now.minus(&old)));
                    let turn = self.symbols.range(&old);
                    if more.most >= turn.most && self.symbols.is_large(&now.minus(&old)) {
                        return self.stop(Why::Grows(name.to_string()));
                    }
                }
                if let Some(value) = again.get(&name) {
                    scope.set(&name, value.clone());
                }
            }
        }
        for (index, (read, grown)) in reads.into_iter().zip(grows).enumerate() {
            self.cells[index].was_read |= read;
            self.cells[index].has_grown |= grown;
        }
        Ok(())
    }

    /// If a name has something larger after one turn, what it has in the middle of all
    /// turns.
    fn grown(&mut self, old: &Value, now: &Value, turns: &Size, name: &str) -> Res<Option<Value>> {
        if let (Value::Unset, now) = (old, now) {
            return Ok((!matches!(now, Value::Unset)).then(|| now.clone()));
        }
        if let (Value::Cell(a), Value::Cell(b)) = (old, now)
            && a == b
        {
            return Ok(None);
        }
        // `chain = pl.when(…).then(…)`, longer by one in each turn.
        if let (Value::Expr(before), Value::Expr(after)) = (old, now)
            && after.each > before.each
        {
            let Some(turns) = turns.number() else {
                return self.stop(Why::Grows(name.chars().take(40).collect()));
            };
            let mut new = Expression::clone(after);
            new.each = before.each + (after.each - before.each) * turns.max(1.0);
            return Ok(Some(Value::Expr(Rc::new(new))));
        }
        let (Some(before), Some(after)) = (self.size(old), self.size(now)) else {
            return Ok(None);
        };
        let more = after.minus(&before);
        let positive = more.terms().any(|(_, times)| times > 0.0);
        if !positive || before == after {
            return Ok(None);
        }
        // Something new of the same kind, which does not come from the old one.
        let is_multiple =
            before.number().is_none() && more.over(&before).and_then(|by| by.number()).is_some();
        if is_multiple && self.symbols.is_large(&before) {
            return self.stop(Why::Grows(name.chars().take(40).collect()));
        }
        let more = self.symbols.amount(&more);
        let end = before.plus(&self.symbols.times(&more, turns));
        Ok(Some(self.with_size(now, &end)))
    }

    /// The same thing with another size.
    pub fn with_size(&mut self, value: &Value, size: &Size) -> Value {
        match value {
            Value::Frame(frame) => {
                let mut frame = super::value::Frame::clone(frame);
                frame.rows = size.clone();
                Value::Frame(Rc::new(frame))
            }
            Value::Series(series) => {
                let mut series = Series::clone(series);
                series.rows = size.clone();
                Value::Series(Rc::new(series))
            }
            Value::Array(shape) => {
                let mut shape = shape.to_vec();
                if let Some(first) = shape.first_mut() {
                    *first = size.clone();
                }
                Value::Array(shape.into())
            }
            Value::Text(..) => Value::Text(size.clone(), None),
            Value::Cell(cell) => {
                let mut cell = self.cells[*cell].clone();
                (cell.size, cell.fixed, cell.later) = (size.clone(), None, None);
                (cell.member_of, cell.groups) = (None, None);
                cell.born = self.loops.len();
                self.cells.push(cell);
                Value::Cell(self.cells.len() - 1)
            }
            Value::Tuple(all) => {
                let mut item = Value::Unset;
                for one in all.iter() {
                    item = self.join(&item, one);
                }
                self.cell(Is::Tuple, size.clone(), Some(item))
            }
            Value::Items(items) => {
                Value::items(size.clone(), items.item.clone(), items.name.clone())
            }
            other => other.clone(),
        }
    }

    /// A `for` loop.
    fn repeat_over(
        &mut self,
        over: &Value,
        written: &Expr,
        target: &Expr,
        scope: &Rc<Scope>,
        body: &Body,
    ) -> Res<()> {
        if let Some(few) = self.few(over) {
            for item in few {
                self.work(TURN);
                self.assign(target, item, scope)?;
                self.body(body, scope)?;
            }
            return Ok(());
        }
        let items = self.iterate(over)?;
        let mut turns = items.size.clone();
        let mut item = items.item.clone();
        // The checks here take these for the ones of Python.
        let is_own = ["range", "enumerate", "len"]
            .iter()
            .any(|name| scope.find(name).is_some());
        let (mut counters, all) = match is_own {
            true => (Vec::new(), Vec::new()),
            false => {
                let all = super::turns::counters(target, written);
                (super::turns::plain_counters(target, written), all)
            }
        };
        if turns.is_none()
            && let E::Name(name) = &target.is
            && matches!(item, Value::Number(_))
        {
            counters.push(name);
        }
        match super::often::ends(&counters, &all, body) {
            Ends::AfterAll => {}
            Ends::AtOnce => turns = Some(Size::one()),
            Ends::After(most) => {
                let most = self.eval(most, scope)?;
                let most = self.as_number(&most).plus(&Size::one());
                if !self.symbols.is_large(&most) || turns.is_none() {
                    turns = Some(most.clone());
                } else if turns
                    .as_ref()
                    .is_some_and(|turns| self.symbols.range(turns) != self.symbols.range(&most))
                {
                    turns = turns.map(|turns| self.part_of(&turns));
                }
                if items.size.is_none() && matches!(item, Value::Number(_)) {
                    let symbol = self.symbols.add(SymbolIs::Counter { end: most });
                    item = Value::number(Size::symbol(symbol));
                }
            }
            Ends::Early => {
                turns = turns.map(|turns| self.part_of(&turns));
            }
        }
        let Some(turns) = turns else {
            return self.stop(Why::Turns);
        };
        if self.symbols.is_large(&turns)
            && let Some(line) =
                super::turns::makes_long_number(body, &super::turns::counters(target, written))
        {
            self.at.1 = line;
            return self.stop(Why::Number);
        }
        let name = items.name.clone().or_else(|| written_name(written));
        let mut names = assigned(body);
        let mut counts = super::turns::plain_counters(target, written).into_iter();
        let counts = counts
            .find(|name| !names.contains(*name))
            .map(str::to_owned);
        names.extend(targets(target));
        let list = match over {
            Value::Cell(cell) if matches!(self.cells[*cell].is, Is::List | Is::Deque) => {
                Some((*cell, self.cells[*cell].size.clone()))
            }
            _ => None,
        };
        let counter = match &item {
            _ if all.is_empty() && counters.is_empty() => None,
            Value::Number(number) => Some(number),
            Value::Tuple(all) => match all.first() {
                Some(Value::Number(number)) => Some(number),
                _ => None,
            },
            _ => None,
        };
        let mut terms = counter.into_iter().flat_map(|one| one.size.terms());
        let counter = terms.find_map(|(term, _)| {
            let symbol = term.only()?.0;
            let is_so = matches!(self.symbols.get(symbol), Some(SymbolIs::Counter { .. }));
            is_so.then_some(symbol)
        });
        let sets = super::often::sets(body, Some(target));
        self.spend(sets.len() / 4)?;
        let is_known = !is_own && self.says_how_often(over, written, scope);
        let is_over_pairs = items.name.is_none() && self.is_squared(&turns);
        self.repeat(&turns, name, &names, scope, &mut |reader| {
            if let Some(own) = reader.loops.last_mut() {
                (own.counter, own.sets) = (counter, sets.clone());
                own.counts.clone_from(&counts);
                (own.is_known, own.is_over_pairs) = (is_known, is_over_pairs);
            }
            reader.assign(target, item.clone(), scope)?;
            reader.body(body, scope).map(|_| ())
        })?;
        // It adds to what it goes over, and nobody knows when that ends.
        match list {
            Some((cell, size)) if self.cells[cell].size != size => self.stop(Why::Turns),
            _ => Ok(()),
        }
    }

    /// Whether the code says exactly how many things a loop goes over, as in `range(10)`,
    /// also inside of `enumerate`, `tqdm` and the like.
    fn says_how_often(&self, over: &Value, written: &Expr, scope: &Scope) -> bool {
        match (&written.is, over) {
            (_, Value::Tuple(_)) => true,
            (_, Value::Cell(cell)) if self.cells[*cell].fixed.is_some() => true,
            (E::Call(called, given), _) => {
                let (E::Name(name) | E::Of(_, name)) = &called.is else {
                    return false;
                };
                match (&name[..], given.first()) {
                    ("range" | "trange", _) => given.iter().all(|one| is_exact(&one.value, scope)),
                    ("enumerate" | "tqdm" | "reversed" | "list", Some(first)) => {
                        self.says_how_often(&Value::None, &first.value, scope)
                    }
                    _ => false,
                }
            }
            _ => false,
        }
    }

    /// The items themselves, if they are written in the code and are not all alike.
    fn few(&self, value: &Value) -> Option<Vec<Value>> {
        let all = match value {
            Value::Tuple(all) => all.to_vec(),
            Value::Cell(cell) => self.cells[*cell].fixed.clone()?,
            Value::Items(items) => match &items.item {
                // `{"a": f}.items()`
                Value::Unset => return None,
                _ => return None,
            },
            _ => return None,
        };
        let is_plain =
            |one: &Value| matches!(one, Value::Number(_) | Value::Text(..) | Value::Small(_));
        (all.len() <= 12 && !all.iter().all(is_plain)).then_some(all)
    }

    fn repeat_while(&mut self, one: &tree::While, scope: &Rc<Scope>) -> Res<()> {
        let line = self.at.1;
        let is_known = matches!(&one.test.is, E::Compare(all, _) if all.iter().all(|one| is_exact(one, scope)));
        let turns = self.turns_of(one, scope)?;
        self.at.1 = line;
        let mut names = assigned(&one.body);
        tree::inside(&one.test, &mut |expr| {
            if let E::Named(name, _) = &expr.is {
                names.insert(name.clone());
            }
        });
        let (turns, counters, name) = turns;
        let mut known: Vec<&str> = counters.iter().map(|(name, _)| &name[..]).collect();
        tree::inside(&one.test, &mut |expr| {
            if let E::Name(name) = &expr.is {
                known.push(name);
            }
        });
        if self.symbols.is_large(&turns)
            && let Some(line) = super::turns::makes_long_number(&one.body, &known)
        {
            self.at.1 = line;
            return self.stop(Why::Number);
        }
        let is_one = counters.len() == 1;
        let mut own = None;
        for (counter, end) in counters {
            let symbol = self.symbols.add(SymbolIs::Counter { end });
            scope.set(&counter, Value::number(Size::symbol(symbol)));
            own = is_one.then_some(symbol);
        }
        let sets = super::often::sets(&one.body, None);
        self.spend(sets.len() / 4)?;
        self.repeat(&turns, name, &names, scope, &mut |reader| {
            if let Some(last) = reader.loops.last_mut() {
                (last.counter, last.sets) = (own, sets.clone());
                last.is_known = is_known;
            }
            reader.at.1 = line;
            reader.eval(&one.test, scope)?;
            reader.body(&one.body, scope).map(|_| ())
        })
    }

    // Names

    pub fn assign(&mut self, target: &Expr, value: Value, scope: &Rc<Scope>) -> Res<()> {
        match &target.is {
            E::Name(name) => {
                if self.is_nested(&value, &mut HashSet::new(), 0) {
                    return self.stop(Why::TooDeep);
                }
                // A list that this loop fills starts again.
                if let (Value::Cell(new), Some(Value::Cell(old))) = (&value, scope.find(name))
                    && *new != old
                    && self.cells[old].has_grown
                    && self.cells[old].born < self.loops.len()
                {
                    self.reset(old);
                }
                scope.set(name, value);
            }
            E::Star(target) => {
                let list = self.list(Size::of(5.0), Value::VALUE, None);
                let value = if self.is_plain(&value) { list } else { value };
                self.assign(target, value, scope)?;
            }
            E::Tuple(all) | E::List(all) => {
                let has_star = all.iter().any(|one| matches!(one.is, E::Star(_)));
                let parts: Vec<Value> = match &value {
                    Value::Tuple(parts) if parts.len() == all.len() && !has_star => parts.to_vec(),
                    Value::Cell(cell)
                        if !has_star
                            && self.cells[*cell]
                                .fixed
                                .as_ref()
                                .is_some_and(|fixed| fixed.len() == all.len()) =>
                    {
                        self.cells[*cell].fixed.clone().unwrap_or_default()
                    }
                    _ => {
                        let items = self.iterate(&value)?;
                        let rest = |one: &Expr| matches!(one.is, E::Star(_));
                        let mut parts = Vec::new();
                        for one in all {
                            parts.push(match rest(one) {
                                true => {
                                    let size = items.size.clone().unwrap_or_else(Size::one);
                                    self.list(size, items.item.clone(), items.name.clone())
                                }
                                false => items.item.clone(),
                            });
                        }
                        for (one, part) in all.iter().zip(parts) {
                            match &one.is {
                                E::Star(target) => self.assign(target, part, scope)?,
                                _ => self.assign(one, part, scope)?,
                            }
                        }
                        return Ok(());
                    }
                };
                for (one, part) in all.iter().zip(parts) {
                    self.assign(one, part, scope)?;
                }
            }
            E::Of(of, name) => {
                let of = self.eval(of, scope)?;
                self.set_field(&of, name, value)?;
            }
            E::At(written, at) => {
                let of = self.eval(written, scope)?;
                if let E::Slice(_) = &at.is {
                    self.eval(at, scope)?;
                    let size = self.volume(&value);
                    self.charge(Kind::Loops, &size.scaled(10.0 * NS), None);
                    // `xs[len(xs):] = more` makes it longer.
                    if let (Value::Cell(cell), Some(more)) = (&of, self.size(&value))
                        && self.cells[*cell].is == Is::List
                    {
                        self.grow(*cell, &more);
                    }
                    return Ok(());
                }
                let key = self.eval(at, scope)?;
                self.set_item(&of, written, at, &key, value, scope)?;
            }
            _ => {}
        }
        Ok(())
    }

    /// Whether it has more things inside each other than anyone writes, as after `x = (x,)`
    /// in many lines.
    fn is_nested(&mut self, value: &Value, seen: &mut HashSet<*const ()>, depth: usize) -> bool {
        let (place, inside): (*const (), Vec<&Value>) = match value {
            Value::Tuple(all) => (Rc::as_ptr(all).cast(), all.iter().collect()),
            Value::Items(items) => (Rc::as_ptr(items).cast(), vec![&items.item]),
            Value::Either(both) => (Rc::as_ptr(both).cast(), vec![&both.0, &both.1]),
            Value::Object(object) => (Rc::as_ptr(object).cast(), object.parts.iter().collect()),
            Value::Method(method) => (Rc::as_ptr(method).cast(), vec![&method.0]),
            Value::Partial(partial) => {
                let all = std::iter::once(&partial.0).chain(partial.1.every());
                (Rc::as_ptr(partial).cast(), all.collect())
            }
            _ => return false,
        };
        if depth > MOST_NESTED {
            return true;
        }
        self.steps += 1;
        let is_new = seen.insert(place) && !self.is_over();
        is_new
            && inside
                .into_iter()
                .any(|one| self.is_nested(one, seen, depth + 1))
    }

    pub fn set_field(&mut self, of: &Value, name: &str, value: Value) -> Res<()> {
        match of {
            Value::Cell(cell) if self.cells[*cell].is == Is::Instance => {
                let value = self.weak(*cell, value);
                let is_later = self.loops.len() > self.cells[*cell].born;
                let old = self.cells[*cell].fields.get(name).cloned();
                let value = match old {
                    Some(old) if is_later => self.join(&old, &value),
                    _ => value,
                };
                self.cells[*cell].fields.insert(Rc::from(name), value);
                Ok(())
            }
            // Another function in the place of one that everybody uses.
            Value::Known(_) | Value::Class(_) | Value::Module(_) => self.stop(Why::Patched),
            Value::Unknown(_) if value.is_function() => self.stop(Why::Patched),
            _ => Ok(()),
        }
    }

    fn set_item(
        &mut self,
        of: &Value,
        written: &Expr,
        at: &Expr,
        key: &Value,
        value: Value,
        scope: &Rc<Scope>,
    ) -> Res<()> {
        self.work(STEP);
        match of {
            Value::Cell(cell) => match self.cells[*cell].is {
                Is::Dict | Is::Set => self.insert(*cell, key, Some(&value)),
                Is::Instance => return self.stop_at_call("__setitem__"),
                Is::List | Is::Tuple | Is::Deque => {
                    self.cells[*cell].fixed = None;
                    let value = self.weak(*cell, value);
                    self.put(*cell, &value);
                }
            },
            Value::Known(path) if !path.starts_with("os.environ") => {
                return self.stop(Why::Patched);
            }
            Value::Frame(frame) => {
                let size = self.size(&value).unwrap_or_else(|| frame.rows.clone());
                let each = self.larger(&size, &frame.rows);
                let is_scalar = matches!(key, Value::Tuple(_)) || matches!(key, Value::Small(_));
                if !is_scalar {
                    self.charge(Kind::Compute, &each.scaled(5.0 * NS), frame.name.clone());
                }
                let holds = match &value {
                    Value::Series(one) => one.holds,
                    _ => super::value::Holds::Values,
                };
                self.spend(frame.lists.len())?;
                if let Some(new) = super::tables::with_column(frame, key.literal(), holds) {
                    return self.assign(written, new, scope);
                }
            }
            Value::Method(method) if matches!(&method.0, Value::Frame(_)) => {
                let (Value::Frame(frame), name) = (&method.0, &method.1) else {
                    return Ok(());
                };
                let rows = frame.rows.clone();
                let row = match key {
                    Value::Tuple(parts) => parts.first().cloned().unwrap_or(Value::None),
                    key => key.clone(),
                };
                let is_label = matches!(&**name, "loc" | "at");
                let is_one = !matches!(
                    row,
                    Value::Series(_)
                        | Value::None
                        | Value::Slice(_)
                        | Value::Array(_)
                        | Value::Cell(_)
                );
                // `df.loc[len(df)] = row` copies everything to add one row.
                let is_end = matches!(&at.is, E::Call(..)) && matches!(row, Value::Number(_));
                let is_often = self.symbols.is_large(&self.turns_since(0));
                let is_empty = !self.symbols.is_large(&frame.rows);
                let is_new = is_label
                    && is_one
                    && is_often
                    && (is_end || is_empty || frame.grows_at == Some(self.at));
                // A row that is there, because the loop goes over the same rows.
                let is_there = self.loops.iter().any(|one| {
                    one.name.is_some() && one.name == frame.name || one.turns == frame.rows
                });
                if is_label && is_one && is_often && !is_new && !is_there {
                    return self.stop_at_call(name);
                }
                if is_new {
                    self.charge(Kind::Loops, &rows.scaled(20.0 * NS), frame.name.clone());
                    if let E::Of(target, _) = &written.is
                        && let E::Name(target) = &target.is
                    {
                        let mut new = super::value::Frame::clone(frame);
                        new.rows = rows.plus(&Size::one());
                        new.grows_at = Some(self.at);
                        scope.set(target, Value::Frame(Rc::new(new)));
                    }
                } else if !is_one || is_label && !is_often {
                    self.charge(Kind::Compute, &rows.scaled(10.0 * NS), frame.name.clone());
                } else {
                    self.work(20_000.0 * NS);
                }
            }
            Value::Array(shape) if matches!(key, Value::Tuple(_)) => {
                let part = self.array_item(&shape.clone(), at, key)?;
                if let Value::Array(_) = part {
                    let size = self.volume(&part);
                    self.charge(Kind::Compute, &size.scaled(2.0 * NS), None);
                }
            }
            Value::Array(shape) => {
                let count = match key {
                    Value::Number(_) | Value::Small(_) => 0,
                    _ => 1,
                };
                if count > 0 {
                    let mut size = shape
                        .iter()
                        .fold(Size::one(), |all, one| self.symbols.times(&all, one));
                    if let Some(own) = self.size(&value) {
                        size = own;
                    }
                    self.charge(Kind::Compute, &size.scaled(2.0 * NS), None);
                }
            }
            Value::Unknown(unknown) if self.is_large(&value) => {
                let name = unknown.name.to_string();
                return self.stop(Why::Holds(name));
            }
            _ => {}
        }
        Ok(())
    }

    fn change(&mut self, target: &Expr, op: Op, value: &Expr, scope: &Rc<Scope>) -> Res<()> {
        let old = self.eval(target, scope)?;
        let value = self.eval(value, scope)?;
        match (&old, op, &value) {
            // Changes the list itself, and copies only what is new.
            (Value::Cell(cell), Op::Add, more) if self.cells[*cell].is == Is::List => {
                let items = self.iterate(more)?;
                let size = items.size.clone().unwrap_or_else(Size::one);
                self.charge(Kind::Loops, &size.scaled(10.0 * NS), items.name.clone());
                self.grow(*cell, &size);
                self.put(*cell, &items.item);
                return Ok(());
            }
            (Value::Cell(cell), Op::Or, more)
                if matches!(self.cells[*cell].is, Is::Set | Is::Dict) =>
            {
                return self.update(*cell, &more.clone());
            }
            // Python makes text longer in place, if nobody else has it.
            (Value::Text(a, _), Op::Add, Value::Text(b, _)) if matches!(target.is, E::Name(_)) => {
                self.charge(Kind::Loops, &b.scaled(NS), None);
                let new = Value::Text(a.plus(b), None);
                return self.assign(target, new, scope);
            }
            _ => {}
        }
        let new = self.binary(op, &old, &value)?;
        self.assign(target, new, scope)
    }

    // Expressions

    pub fn eval(&mut self, expr: &Expr, scope: &Rc<Scope>) -> Res<Value> {
        self.count()?;
        let before = self.at.1;
        self.at.1 = expr.line;
        self.depth += 1;
        if self.depth > DEEPEST {
            return self.stop(Why::TooDeep);
        }
        let value = self.value(expr, scope)?;
        self.depth -= 1;
        self.at.1 = before;
        Ok(value)
    }

    fn all(&mut self, all: &[Expr], scope: &Rc<Scope>) -> Res<Vec<Value>> {
        all.iter().map(|one| self.eval(one, scope)).collect()
    }

    fn value(&mut self, expr: &Expr, scope: &Rc<Scope>) -> Res<Value> {
        Ok(match &expr.is {
            E::None => Value::None,
            E::Bool(value) => Value::Bool(Some(*value)),
            E::Number(number) => Value::exactly(*number),
            E::Text(text) => Value::Text(
                Size::of(text.chars().count() as f64),
                Some(Rc::from(&text[..])),
            ),
            E::Bytes(size) => Value::Text(Size::of(*size as f64), None),
            E::Format(all) => {
                self.work(80.0 * NS);
                let mut size = Size::of(TEXT);
                for one in all {
                    let one = self.eval(one, scope)?;
                    if let Value::Text(more, _) = &one {
                        size = size.plus(more);
                    } else if self.is_large(&one) && matches!(one, Value::Cell(_)) {
                        size = size.plus(&self.volume(&one).scaled(5.0));
                    }
                }
                if self.symbols.is_large(&size) {
                    self.charge(Kind::Loops, &size.scaled(5.0 * NS), None);
                }
                Value::Text(size, None)
            }
            E::Name(name) => self.name(name, scope)?,
            E::Of(of, name) => {
                self.work(STEP);
                let of = self.eval(of, scope)?;
                self.attribute(&of, name)?
            }
            E::At(of, at) => {
                self.work(STEP);
                let of = self.eval(of, scope)?;
                let of = self.finished(of)?;
                if let E::Slice(parts) = &at.is {
                    return self.slice(&of, parts, scope);
                }
                let key = self.key(at, scope)?;
                self.item(&of, at, &key)?
            }
            E::Slice(_) => Value::None,
            E::Call(called, given) => return self.called(called, given, scope),
            E::Binary(op, one, other) => {
                self.work(STEP);
                let one = self.eval(one, scope)?;
                let other = self.eval(other, scope)?;
                self.binary(*op, &one, &other)?
            }
            E::Not(one) => {
                let one = self.eval(one, scope)?;
                Value::Bool(self.truth(&one).map(|truth| !truth))
            }
            E::Minus(one) => match self.eval(one, scope)? {
                Value::Number(number) => Value::Number(Number {
                    size: number.size.scaled(-1.0),
                    exact: number.exact,
                }),
                other => self.binary(Op::Multiply, &other, &Value::exactly(1.0))?,
            },
            E::Invert(one) => {
                let one = self.eval(one, scope)?;
                match one {
                    // All but a few are left then.
                    Value::Series(series) => {
                        let series = Series {
                            picks: Picks::Part,
                            ..Series::clone(&series)
                        };
                        self.charge(Kind::Compute, &series.rows.scaled(NS), None);
                        Value::Series(Rc::new(series))
                    }
                    Value::Expr(one) => Value::Expr(Rc::new(Expression {
                        picks: Picks::Part,
                        ..Expression::clone(&one)
                    })),
                    other => other,
                }
            }
            E::Any(all) | E::All(all) => {
                let is_any = matches!(&expr.is, E::Any(_));
                let mut last = Value::Unset;
                let mut is_unsure = false;
                for one in all {
                    let value = match is_unsure {
                        true => self.maybe(|reader| reader.eval(one, scope))?,
                        false => self.eval(one, scope)?,
                    };
                    is_unsure |= self.truth(&value).is_none();
                    match self.truth(&value) {
                        Some(truth) if truth == is_any => {
                            return Ok(match last {
                                Value::Unset => value,
                                last => self.join(&last, &value),
                            });
                        }
                        // It is not the result, the next one is.
                        Some(_) => {}
                        None => last = self.join(&last, &value),
                    }
                    if let (Value::Unset, Some(_)) = (&last, self.truth(&value))
                        && std::ptr::eq(one, all.last().unwrap_or(one))
                    {
                        return Ok(value);
                    }
                }
                last
            }
            E::Compare(all, signs) => return self.compare(all, signs, scope),
            E::If(test, yes, no) => {
                let test = self.eval(test, scope)?;
                match self.truth(&test) {
                    Some(true) => self.eval(yes, scope)?,
                    Some(false) => self.eval(no, scope)?,
                    None => {
                        let yes = self.maybe(|reader| reader.eval(yes, scope))?;
                        let no = self.maybe(|reader| reader.eval(no, scope))?;
                        self.join(&yes, &no)
                    }
                }
            }
            E::Lambda(function) => self.function(function, scope)?,
            E::List(all) => self.written(Is::List, all, scope)?,
            E::Set(all) => self.written(Is::Set, all, scope)?,
            E::Tuple(all) => {
                if all.iter().any(|one| matches!(one.is, E::Star(_))) {
                    return self.written(Is::List, all, scope);
                }
                Value::Tuple(self.all(all, scope)?.into())
            }
            E::Dict(items) => {
                self.work(STEP * items.len() as f64);
                let dict = self.cell(Is::Dict, Size::default(), None);
                let Value::Cell(cell) = dict else {
                    return Ok(dict);
                };
                for (key, value) in items {
                    let value = self.eval(value, scope)?;
                    match key {
                        Some(key) => {
                            let key = self.eval(key, scope)?;
                            self.insert(cell, &key, Some(&value));
                        }
                        None => self.update(cell, &value)?,
                    }
                }
                dict
            }
            E::Comprehension(makes, item, value, each) => {
                self.comprehension(*makes, item, value.as_deref(), each, scope)?
            }
            E::Await(one) => self.eval(one, scope)?,
            E::Yield(one) => {
                let value = match one {
                    Some(one) => self.eval(one, scope)?,
                    None => Value::None,
                };
                self.gives(&Size::one(), &value);
                Value::Unset
            }
            E::YieldFrom(one) => {
                let value = self.eval(one, scope)?;
                let items = self.iterate(&value)?;
                let Some(size) = items.size.clone() else {
                    return self.stop(Why::Turns);
                };
                self.gives(&size, &items.item);
                Value::Unset
            }
            E::Named(name, one) => {
                let value = self.eval(one, scope)?;
                scope.set(name, value.clone());
                value
            }
            E::Star(one) => self.eval(one, scope)?,
        })
    }

    /// What is in the brackets of `x[…]`.
    fn key(&mut self, at: &Expr, scope: &Rc<Scope>) -> Res<Value> {
        let E::Tuple(all) = &at.is else {
            return self.eval(at, scope);
        };
        let mut parts = Vec::new();
        for one in all {
            parts.push(match &one.is {
                E::Slice([None, None, None]) => Value::None,
                E::Slice(places) => {
                    let mut own = [None, None, None];
                    for (own, place) in own.iter_mut().zip(places) {
                        if let Some(place) = place {
                            *own = Some(self.eval(place, scope)?);
                        }
                    }
                    Value::Slice(Rc::new(own))
                }
                _ => self.eval(one, scope)?,
            });
        }
        Ok(Value::Tuple(parts.into()))
    }

    /// A function gives this with `yield`.
    fn gives(&mut self, size: &Size, value: &Value) {
        let Some(born) = self.running.last().map(|one| one.born) else {
            return;
        };
        let turns = self.turns_since(born);
        let size = self.symbols.amount(&self.symbols.times(size, &turns));
        let old = self.running.last_mut().and_then(|one| one.items.take());
        let new = match old {
            Some((old, item)) => (old.plus(&size), self.join(&item, value)),
            None => (size, value.clone()),
        };
        if let Some(running) = self.running.last_mut() {
            running.items = Some(new);
        }
        // Whoever takes these can stop at any of them.
        self.ends = self.ends.max(Out::Function);
    }

    fn name(&mut self, name: &str, scope: &Rc<Scope>) -> Res<Value> {
        if let Some(value) = scope.find(name) {
            return Ok(value);
        }
        if super::builtin::is_known(name) {
            return Ok(Value::known(&format!("builtins.{name}")));
        }
        Ok(self.unknown(name))
    }

    /// A list or set that is written in the code.
    fn written(&mut self, is: Is, all: &[Expr], scope: &Rc<Scope>) -> Res<Value> {
        self.work(STEP + all.len() as f64 * 5.0 * NS);
        let (mut item, mut size) = (None, Size::default());
        let (mut fixed, mut has_star) = (Vec::new(), false);
        for one in all {
            let value = self.eval(one, scope)?;
            let (value, more) = match &one.is {
                E::Star(_) => {
                    has_star = true;
                    let items = self.iterate(&value)?;
                    let Some(size) = items.size.clone() else {
                        return self.stop(Why::Turns);
                    };
                    self.charge(Kind::Loops, &size.scaled(10.0 * NS), items.name.clone());
                    (items.item.clone(), size)
                }
                _ => (value, Size::one()),
            };
            size = size.plus(&more);
            fixed.push(value.clone());
            item = Some(match item {
                // Two lists next to each other stay two lists.
                Some(Value::Cell(_)) if matches!(value, Value::Cell(_)) && all.len() <= 12 => value,
                Some(item) => self.join(&item, &value),
                None => value,
            });
        }
        let made = self.cell(is, size, item);
        if let Value::Cell(cell) = made
            && !has_star
            && all.len() <= 50
        {
            self.cells[cell].fixed = Some(fixed);
        }
        Ok(made)
    }

    fn comprehension(
        &mut self,
        makes: Makes,
        item: &Expr,
        value: Option<&Expr>,
        each: &[Each],
        scope: &Rc<Scope>,
    ) -> Res<Value> {
        let inside = Scope::inside(Some(scope.clone()));
        let (start, takes_all) = (self.charges.len(), std::mem::take(&mut self.takes_all));
        let made = match makes {
            Makes::Dict => self.cell(Is::Dict, Size::default(), None),
            Makes::Set => self.cell(Is::Set, Size::default(), None),
            Makes::List | Makes::Items => self.cell(Is::List, Size::default(), None),
        };
        let Value::Cell(cell) = made else {
            return Ok(made);
        };
        let mut name = None;
        let size = self.each(each, &inside, &mut name, &mut |reader, size| {
            let one = reader.eval(item, &inside)?;
            match (makes, value) {
                (Makes::Dict, Some(value)) => {
                    let value = reader.eval(value, &inside)?;
                    reader.work(20.0 * NS);
                    reader.insert(cell, &one, Some(&value));
                }
                (Makes::Set, _) => {
                    reader.work(20.0 * NS);
                    reader.insert(cell, &one, None);
                }
                _ => {
                    reader.work(10.0 * NS);
                    reader.put(cell, &one);
                }
            }
            Ok(size)
        })?;
        self.cells[cell].name = name.clone();
        self.cells[cell].has_grown = false;
        if matches!(makes, Makes::List | Makes::Items) {
            self.cells[cell].size = size.clone();
            // Lists in a list, each of which can grow by itself.
            if let Some(Value::Cell(inner)) = self.cells[cell].item.clone()
                && self.symbols.is_large(&size)
            {
                let groups = SymbolIs::Groups {
                    whole: Size::default(),
                    sure: Some(size.clone()),
                };
                let groups = self.symbols.add(groups);
                self.cells[cell].groups = Some(groups);
                if self.cells[inner].fixed.as_ref().is_some_and(Vec::is_empty) {
                    self.share(cell, inner, groups);
                }
            }
        }
        if makes == Makes::Items {
            // Python only works out what is asked for.
            if !takes_all {
                self.forget_how_often(start);
            }
            let item = self.cells[cell].item.clone().unwrap_or(Value::VALUE);
            return Ok(Value::items(size, item, name));
        }
        Ok(made)
    }

    /// The loops of a comprehension, one inside the other. Returns how many items come out.
    fn each(
        &mut self,
        each: &[Each],
        scope: &Rc<Scope>,
        name: &mut Name,
        does: &mut dyn FnMut(&mut Self, Size) -> Res<Size>,
    ) -> Res<Size> {
        let Some((first, rest)) = each.split_first() else {
            return does(self, Size::one());
        };
        self.at.1 = first.over.line;
        let over = self.eval(&first.over, scope)?;
        let items = self.iterate(&over)?;
        let Some(turns) = items.size.clone() else {
            return self.stop(Why::Turns);
        };
        let written = items.name.clone().or_else(|| written_name(&first.over));
        if name.is_none() {
            name.clone_from(&items.name);
        }
        let mut names: BTreeSet<String> = targets(&first.target).into_iter().collect();
        for test in &first.tests {
            tree::inside(test, &mut |expr| {
                if let E::Named(name, _) = &expr.is {
                    names.insert(name.clone());
                }
            });
        }
        let mut inner = Size::one();
        let mut picks = Picks::Part;
        let is_known = first.tests.is_empty() && self.says_how_often(&over, &first.over, scope);
        let is_over_pairs = items.name.is_none() && self.is_squared(&turns);
        self.repeat(&turns, written, &names, scope, &mut |reader| {
            if let Some(own) = reader.loops.last_mut() {
                (own.is_known, own.is_over_pairs) = (is_known, is_over_pairs);
            }
            reader.assign(&first.target, items.item.clone(), scope)?;
            for test in &first.tests {
                reader.eval(test, scope)?;
                let counters = super::turns::counters(&first.target, &first.over);
                if reader.asks_for_one(test, &targets(&first.target), scope)
                    || super::often::is_about_counter(test, &counters)
                {
                    picks = Picks::Same;
                }
            }
            inner = reader.each(rest, scope, &mut None, does)?;
            Ok(())
        })?;
        let all = self.symbols.times(&turns, &inner);
        let all = self.symbols.amount(&all);
        Ok(match (first.tests.is_empty(), picks) {
            (true, _) => all,
            (false, Picks::Part) => all.scaled(SOME),
            (false, Picks::Same) => self.part_of(&all),
        })
    }

    /// Whether a test keeps only what is the same as something from outside, such as
    /// `b.key == a.key`. That can be one or all.
    fn asks_for_one(&self, test: &Expr, own: &[String], scope: &Rc<Scope>) -> bool {
        match &test.is {
            E::All(all) => all.iter().any(|one| self.asks_for_one(one, own, scope)),
            E::Compare(all, signs) if signs[..] == [Comparison::Same] => {
                let mut is_own = [false; 2];
                let mut is_fixed = false;
                for (place, side) in all.iter().take(2).enumerate() {
                    let mut has_name = false;
                    tree::inside(side, &mut |expr| {
                        if let E::Name(name) = &expr.is {
                            has_name = true;
                            is_own[place] |= own.contains(name);
                            let value = scope.find(name);
                            is_fixed |= value.is_some_and(|value| {
                                value.exact().is_some() || value.literal().is_some()
                            });
                        }
                    });
                    is_fixed |= !has_name;
                }
                is_own[0] != is_own[1] && !is_fixed
            }
            _ => false,
        }
    }

    pub fn truth(&mut self, value: &Value) -> Option<bool> {
        match value {
            Value::None => Some(false),
            Value::Bool(value) => *value,
            Value::Number(_) => value.exact().map(|number| number != 0.0),
            Value::Text(_, Some(text)) => Some(!text.is_empty()),
            Value::Known(path) if &**path == "typing.TYPE_CHECKING" => Some(false),
            Value::Function(_) | Value::Class(_) | Value::Module(_) => Some(true),
            _ => None,
        }
    }

    fn compare(&mut self, all: &[Expr], signs: &[Comparison], scope: &Rc<Scope>) -> Res<Value> {
        self.work(STEP);
        // In `a < b < c`, the last one only matters if the first two are so.
        let (first, others) = all.split_at(all.len().min(2));
        let mut values = self.all(first, scope)?;
        values.extend(self.maybe(|reader| reader.all(others, scope))?);
        let mut last = Value::Bool(None);
        for (pair, sign) in values.windows(2).zip(signs) {
            last = self.compare_two(&pair[0], *sign, &pair[1])?;
        }
        Ok(match (signs.len(), last) {
            (1, last) => last,
            (_, Value::Bool(_)) => Value::Bool(None),
            (_, last) => last,
        })
    }

    /// `len(rows) > 1000` asks whether there is much data. How the work grows is about much
    /// data, so then there is. Beyond this limit, the other branch can be heavy as well.
    fn compare_count(&self, one: &Value, sign: Comparison, other: &Value) -> Option<bool> {
        use Comparison as C;
        const FEW: f64 = 20_000.0;
        let is_all = |value: &Value| match value {
            // Nobody knows whether anything is left of a part of the rows.
            Value::Number(number) if number.exact => {
                let mut terms = number.size.terms();
                let one = terms.next().filter(|(_, times)| (times - 1.0).abs() < 1e-9);
                let symbol = one.and_then(|(term, _)| term.only());
                let is = symbol.and_then(|(symbol, _)| self.symbols.get(symbol));
                let is_rows = |input: &usize| self.about.inputs[*input].1 != Takes::Value;
                terms.next().is_none()
                    && matches!(is, Some(SymbolIs::Rows(input)) if is_rows(input))
            }
            _ => false,
        };
        let is_few = |value: &Value| value.exact().is_some_and(|number| number.abs() <= FEW);
        let is_more = match (is_all(one) && is_few(other), is_few(one) && is_all(other)) {
            (true, _) => true,
            (_, true) => false,
            _ => return None,
        };
        match sign {
            C::Same => Some(false),
            C::NotSame => Some(true),
            C::More | C::MoreOrSame => Some(is_more),
            C::Less | C::LessOrSame => Some(!is_more),
            _ => None,
        }
    }

    fn compare_two(&mut self, one: &Value, sign: Comparison, other: &Value) -> Res<Value> {
        use Comparison as C;
        let is_none = |value: &Value| match value {
            Value::None => Some(true),
            Value::Unset | Value::Small(_) | Value::Unknown(_) | Value::Tree(..) => None,
            _ => Some(false),
        };
        match sign {
            C::Is | C::IsNot => {
                let same = match (one, other) {
                    (_, Value::None) => is_none(one),
                    (Value::None, _) => is_none(other),
                    _ => None,
                };
                return Ok(Value::Bool(same.map(|same| same == (sign == C::Is))));
            }
            C::In | C::NotIn => {
                let found = self.look_for(one, other)?;
                if let Value::Bool(found) = found {
                    return Ok(Value::Bool(found.map(|found| found == (sign == C::In))));
                }
                return Ok(found);
            }
            _ => {}
        }
        if let (Some(a), Some(b)) = (one.exact(), other.exact()) {
            return Ok(Value::Bool(Some(match sign {
                C::Same => a == b,
                C::NotSame => a != b,
                C::Less => a < b,
                C::LessOrSame => a <= b,
                C::More => a > b,
                _ => a >= b,
            })));
        }
        if let Some(is_so) = self.compare_count(one, sign, other) {
            return Ok(Value::Bool(Some(is_so)));
        }
        if let (Some(a), Some(b)) = (one.literal(), other.literal()) {
            return Ok(Value::Bool(match sign {
                C::Same => Some(a == b),
                C::NotSame => Some(a != b),
                _ => None,
            }));
        }
        let is_table = |value: &Value| {
            matches!(
                value,
                Value::Frame(_) | Value::Series(_) | Value::Expr(_) | Value::Array(_)
            )
        };
        if is_table(one) || is_table(other) {
            let made = self.binary(Op::And, one, other)?;
            let against = if is_table(one) { other } else { one };
            // A value that is written in the code is a part of the rows. One out of the
            // data can be there once, or in all of them.
            let is_from_data = matches!(
                against,
                Value::Small(_) | Value::Unset | Value::Number(_) | Value::Text(_, None)
            );
            let is_from_data = is_from_data && against.exact().is_none();
            let picks = match sign == C::Same && is_from_data {
                true => Picks::Same,
                false => Picks::Part,
            };
            return Ok(match made {
                Value::Series(series) => {
                    let mut series = Series::clone(&series);
                    series.picks = picks;
                    Value::Series(Rc::new(series))
                }
                Value::Expr(made) => {
                    let mut made = Expression::clone(&made);
                    made.picks = picks;
                    Value::Expr(Rc::new(made))
                }
                other => other,
            });
        }
        // Compares what is in them.
        if let (Value::Cell(_) | Value::Text(..), Value::Cell(_) | Value::Text(..)) = (one, other) {
            let size = self.volume(one);
            if self.symbols.is_large(&size) {
                self.charge(Kind::Loops, &size.scaled(10.0 * NS), None);
            }
            if let Value::Cell(cell) = one
                && self.cells[*cell].is == Is::Instance
            {
                return self.stop_at_call("__eq__");
            }
        }
        Ok(Value::Bool(None))
    }

    // Functions and classes

    pub fn function(&mut self, code: &Rc<Function>, scope: &Rc<Scope>) -> Res<Value> {
        let mut defaults = HashMap::new();
        for parameter in &code.parameters {
            if let Some(default) = &parameter.default {
                let value = self.eval(default, scope)?;
                defaults.insert(Rc::from(&parameter.name[..]), value);
            }
        }
        Ok(Value::Function(Rc::new(Closure {
            code: code.clone(),
            file: self.at.0,
            scope: scope.clone(),
            defaults,
            owner: None,
            wraps: None,
            born: self.loops.len(),
        })))
    }

    fn decorated(&mut self, value: Value, decorators: &[Expr], scope: &Rc<Scope>) -> Res<Value> {
        let mut value = value;
        for decorator in decorators.iter().rev() {
            self.at.1 = decorator.line;
            let made = self.eval(decorator, scope)?;
            let name = |reader: &Self| {
                let line = reader.place(reader.at).code;
                let name = line.trim_start_matches('@');
                let name = name.split('(').next().unwrap_or(name);
                name.chars().take(40).collect::<String>()
            };
            value = match &made {
                Value::Function(_) | Value::Partial(_) => self.call(&made, Given::of(value))?,
                Value::Known(path) if super::calls::keeps_function(path) => value,
                Value::Object(object) if super::calls::keeps_function(&object.path) => value,
                Value::Object(object) if &*object.path == "functools.wraps" => {
                    let (Value::Function(own), Some(Value::Function(real))) =
                        (&value, object.parts.first())
                    else {
                        return Ok(value);
                    };
                    Value::Function(Rc::new(Closure {
                        code: own.code.clone(),
                        file: own.file,
                        scope: own.scope.clone(),
                        defaults: own.defaults.clone(),
                        owner: None,
                        wraps: Some(real.clone()),
                        born: own.born,
                    }))
                }
                _ => {
                    let name = name(self);
                    return self.stop(Why::Decorator(name));
                }
            };
        }
        Ok(value)
    }

    fn is_instance(&self, value: &Value) -> bool {
        matches!(value, Value::Cell(cell) if self.cells[*cell].is == Is::Instance)
            && !matches!(value, Value::Cell(cell) if self.cells[*cell].class.is_none())
    }

    fn class(&mut self, code: &Rc<tree::Class>, scope: &Rc<Scope>) -> Res<Value> {
        let inside = Scope::inside(Some(scope.clone()));
        let mut is_strange = false;
        let mut is_record = false;
        let mut fields: Vec<Rc<str>> = Vec::new();
        let mut bases = Bases::None;
        // The first one wins if two have the same name.
        for base in code.bases.iter().rev() {
            let base = self.eval(base, scope)?;
            match &base {
                Value::Known(path) => match &path[..] {
                    "builtins.object" | "abc.ABC" | "typing.Protocol" | "typing.Generic" => {}
                    "typing.NamedTuple" | "typing.TypedDict" => is_record = true,
                    path if path.starts_with("enum.") => {}
                    path if path.starts_with("builtins.") && path.ends_with("Exception")
                        || path.ends_with("Error") => {}
                    _ => is_strange = true,
                },
                Value::Class(base) => {
                    bases = match bases {
                        Bases::None => Bases::One(base.clone()),
                        _ => Bases::Many,
                    };
                    let names = base.scope.names.borrow().clone();
                    is_strange |= base.is_strange;
                    is_record |= base.is_record;
                    fields.extend(base.fields.iter().cloned());
                    inside.names.borrow_mut().extend(names);
                }
                _ => is_strange = true,
            }
        }
        for decorator in &code.decorators {
            let value = self.eval(decorator, scope)?;
            let path = match &value {
                Value::Known(path) => path.to_string(),
                Value::Object(object) => object.path.to_string(),
                _ => String::new(),
            };
            match &path[..] {
                "dataclasses.dataclass" => is_record = true,
                "functools.total_ordering" => is_strange = true,
                _ => return self.stop(Why::Decorator(code.name.clone())),
            }
        }
        for name in &code.fields {
            if !fields.iter().any(|one| **one == **name) {
                fields.push(Rc::from(&name[..]));
            }
        }
        self.classes.push((inside.clone(), bases));
        for statement in &code.body {
            self.statement(statement, &inside)?;
        }
        // Python calls these by itself, where nobody would see it.
        let plain = [
            "__init__",
            "__post_init__",
            "__name__",
            "__file__",
            "__slots__",
            "__doc__",
            "__call__",
            "__enter__",
            "__exit__",
        ];
        is_strange |= code.body.iter().any(|one| match &one.does {
            Does::Def(function) => match &function.name[..] {
                "__repr__" | "__str__" => !tree::is_short(function),
                name => name.starts_with("__") && !plain.contains(&name),
            },
            _ => false,
        });
        Ok(Value::Class(Rc::new(Class {
            code: code.clone(),
            scope: inside,
            is_record,
            fields,
            is_strange,
        })))
    }

    fn called(&mut self, called: &Expr, given: &[tree::Argument], scope: &Rc<Scope>) -> Res<Value> {
        let line = self.at.1;
        self.work(CALL);
        // `super().__init__()` and the like.
        if let E::Of(of, name) = &called.is
            && let E::Call(of, own) = &of.is
            && matches!(&of.is, E::Name(name) if name == "super")
            && scope.find("super").is_none()
        {
            let Some(method) = self.inherited(name, own.len(), scope)? else {
                return Ok(Value::None);
            };
            let given = self.given(given, scope)?;
            self.at.1 = line;
            return self.call(&method, given);
        }
        let function = match &called.is {
            E::Of(of, name) => {
                let of = self.eval(of, scope)?;
                self.at.1 = line;
                match of {
                    // A method of something small out of the data.
                    Value::Small(_)
                    | Value::Number(_)
                    | Value::Bool(_)
                    | Value::Unset
                    | Value::None => super::calls::method(&of, name),
                    of => self.attribute(&of, name)?,
                }
            }
            _ => self.eval(called, scope)?,
        };
        self.takes_all = matches!(given, [first, ..]
            if matches!(&first.value.is, E::Comprehension(Makes::Items, ..)))
            && super::builtin::takes_all(&function);
        let arguments = self.given(given, scope)?;
        self.at.1 = line;
        self.call(&function, arguments)
    }

    /// The method of the class that this one is made from. Nothing if Python has it.
    fn inherited(&mut self, name: &str, count: usize, scope: &Rc<Scope>) -> Res<Option<Value>> {
        let owner = self.running.last().and_then(|one| one.owner.clone());
        let mut around = scope.around.clone();
        while let (Some(owner), 0 | 2, Some(one)) = (&owner, count, around) {
            let own = self
                .classes
                .iter()
                .find(|(class, _)| Rc::ptr_eq(class, &one));
            match own.map(|(_, bases)| bases.clone()) {
                Some(Bases::One(base)) => {
                    let found = base.scope.names.borrow().get(name).cloned();
                    return match found {
                        Some(found) if is_decorated(&found, &["staticmethod"]) => Ok(Some(found)),
                        Some(found @ Value::Function(_)) if !base.is_record => {
                            Ok(Some(owned(&found, owner)))
                        }
                        None if is_of_python(name) && !base.is_record => Ok(None),
                        _ => self.stop_at_call(name),
                    };
                }
                Some(Bases::None) if is_of_python(name) => return Ok(None),
                Some(_) => break,
                None => around = one.around.clone(),
            }
        }
        self.stop_at_call(name)
    }

    fn given(&mut self, given: &[tree::Argument], scope: &Rc<Scope>) -> Res<Given> {
        let mut arguments = Given::default();
        for argument in given {
            let value = self.eval(&argument.value, scope)?;
            match (argument.stars, &argument.name) {
                (0, None) => arguments.all.push(value),
                (0, Some(name)) => arguments.named.push((Rc::from(&name[..]), value)),
                (1, _) => match &value {
                    Value::Tuple(all) => {
                        self.spend(all.len())?;
                        arguments.all.extend(all.iter().cloned());
                    }
                    Value::Cell(cell) if self.cells[*cell].fixed.is_some() => {
                        let fixed = self.cells[*cell].fixed.clone().unwrap_or_default();
                        self.spend(fixed.len())?;
                        arguments.all.extend(fixed);
                    }
                    _ => arguments.rest = Some(value),
                },
                _ => {
                    if let Value::Cell(cell) = &value {
                        let fields = self.cells[*cell].fields.clone();
                        self.spend(fields.len())?;
                        arguments.named.extend(fields);
                        let cell = &self.cells[*cell];
                        if cell.key.is_some() || cell.item.is_some() {
                            arguments.others = Some(value);
                        }
                    } else {
                        arguments.others = Some(value);
                    }
                }
            }
        }
        Ok(arguments)
    }

    pub fn call(&mut self, function: &Value, given: Given) -> Res<Value> {
        match function {
            Value::Function(closure) => self.call_own(closure, given),
            Value::Class(class) => self.make(class, given),
            Value::Either(both) => {
                let one = self.call(&both.0, given.clone())?;
                let other = self.call(&both.1, given)?;
                Ok(self.join(&one, &other))
            }
            Value::Known(path) => {
                let path = path.clone();
                self.call_known(&path, &given)
            }
            Value::Method(method) => {
                let (of, name) = &**method;
                self.call_method(of, name, &given)
            }
            Value::Partial(partial) => {
                let (function, first) = &**partial;
                let mut all = first.clone();
                self.spend(all.all.len() + all.named.len())?;
                all.all.extend(given.all);
                all.named.extend(given.named);
                if all.rest.is_some() && given.rest.is_some() {
                    return self.stop_at_call("partial");
                }
                all.rest = given.rest.or(all.rest);
                all.others = given.others.or(all.others);
                self.call(function, all)
            }
            Value::Cell(cell) if self.cells[*cell].is == Is::Instance => {
                let method = self.attribute(function, "__call__")?;
                match method {
                    Value::Function(_) => self.call(&method, given),
                    _ => self.stop_at_call("this"),
                }
            }
            Value::Unknown(unknown) => {
                let name = unknown.name.clone();
                self.call_unknown(function, &name, &given)
            }
            Value::Object(object) => self.call_object(&object.clone(), &given),
            _ => {
                // What it is depends on the data.
                let mut is_large = false;
                for value in given.every() {
                    is_large |= self.is_large(value);
                }
                match is_large {
                    true => self.stop_at_call("this"),
                    false => Ok(self.unknown("this")),
                }
            }
        }
    }

    /// Nobody knows what it does. That does not matter for something small.
    pub fn call_unknown(&mut self, of: &Value, name: &str, given: &Given) -> Res<Value> {
        let mut is_large = self.depends(of, 0);
        for value in given.every() {
            is_large |=
                self.depends(value, 0) || value.is_function() && !matches!(value, Value::Known(_));
        }
        if is_large || super::calls::is_never_known(name) {
            return self.stop_at_call(name);
        }
        Ok(self.unknown(name.rsplit('.').next().unwrap_or(name)))
    }

    /// Whether the numbers in it are all known, and there is nothing large.
    fn is_exact(&mut self, given: &Given) -> bool {
        let mut has_number = false;
        for value in given.every().cloned().collect::<Vec<_>>() {
            has_number |= value.exact().is_some();
            if value.exact().is_none() && !matches!(value, Value::None | Value::Bool(Some(_))) {
                return false;
            }
        }
        has_number && self.loops.len() < 20
    }

    fn call_own(&mut self, closure: &Rc<Closure>, given: Given) -> Res<Value> {
        let code = Rc::as_ptr(&closure.code);
        let is_again = self.active.contains(&code);
        let limits = self.limits.len();
        if let Some(limit) = self.remembered(closure, &given)? {
            if is_again || super::turns::calls_itself(&closure.code) {
                return self.stop(Why::Recursion);
            }
            self.limit(&limit);
            let done = self.run(closure, given);
            self.unlimit(limits);
            return done;
        }
        if !is_again && !super::turns::calls_itself(&closure.code) {
            return self.run(closure, given);
        }
        if self.is_exact(&given) {
            // `power(2, 10)` can be followed as Python would do it.
            let place = self.at;
            let done = self.run(closure, given);
            return match done {
                Err(stop) if matches!(stop.why, Why::TooDeep | Why::TooMuch) => {
                    self.at = place;
                    self.stop(Why::Recursion)
                }
                done => done,
            };
        }
        match is_again {
            true => self.call_again(closure, &given),
            false => self.divide(closure, given),
        }
    }

    /// Reads the body of a function with these arguments.
    pub fn run(&mut self, closure: &Rc<Closure>, given: Given) -> Res<Value> {
        let scope = Scope::inside(Some(closure.scope.clone()));
        let code = &closure.code;
        let mut all = given.all.into_iter();
        let mut named: HashMap<Rc<str>, Value> = given.named.into_iter().collect();
        let mut parameters = code.parameters.iter();
        if let Some(owner) = &closure.owner
            && let Some(first) = parameters.next()
        {
            scope.set(&first.name, owner.clone());
        }
        let rest = match &given.rest {
            Some(rest) => Some(self.iterate(rest)?),
            None => None,
        };
        if let Some(others) = &given.others
            && self.is_large(others)
        {
            return self.stop(Why::Holds("this".to_owned()));
        }
        for parameter in parameters {
            let name = &parameter.name[..];
            let default = closure.defaults.get(name).cloned();
            // It can be among those whose names nobody knows.
            let default = match given.others {
                Some(_) => default.map(weakened),
                None => default,
            };
            let value = named.remove(name).or_else(|| all.next());
            let value = value.or_else(|| rest.as_ref().map(|rest| rest.item.clone()));
            let value = value.or(default);
            let value = match value {
                Some(value) => value,
                None => self.unknown(name),
            };
            scope.set(name, value);
        }
        if let Some(name) = &code.rest {
            let more: Vec<Value> = all.collect();
            let value = match rest {
                Some(rest) if more.is_empty() => {
                    let size = rest.size.clone().unwrap_or_else(Size::one);
                    self.list(size, rest.item.clone(), None)
                }
                _ => Value::Tuple(more.into()),
            };
            scope.set(name, value);
        }
        if let Some(name) = &code.named_rest {
            let dict = self.cell(Is::Dict, Size::default(), None);
            if let Value::Cell(cell) = dict {
                self.cells[cell].fields = named.into_iter().collect();
            }
            scope.set(name, dict);
        }
        let at = std::mem::replace(&mut self.at, (closure.file, code.line));
        self.active.push(Rc::as_ptr(code));
        self.running.push(Running {
            born: self.loops.len(),
            owner: closure.owner.clone(),
            ..Running::default()
        });
        let guarded = std::mem::take(&mut self.guarded);
        let before = std::mem::take(&mut self.ends);
        let done = self.body(&code.body, &scope);
        self.ends_inside(Out::Function, before);
        self.guarded = guarded;
        let running = self.running.pop().unwrap_or_default();
        self.active.pop();
        done?;
        self.at = at;
        if code.makes_items {
            let (size, item) = running.items.unwrap_or((Size::default(), Value::VALUE));
            return Ok(Value::items(size, item, None));
        }
        Ok(running.returned.unwrap_or(Value::None))
    }

    /// Makes something of a class in the code.
    fn make(&mut self, class: &Rc<Class>, given: Given) -> Res<Value> {
        if class.is_strange {
            return self.stop_at_call(&class.code.name);
        }
        let made = self.cell(Is::Instance, Size::one(), None);
        let Value::Cell(cell) = made else {
            return Ok(made);
        };
        self.cells[cell].class = Some(class.clone());
        let names = class.scope.names.borrow().clone();
        if class.is_record && !names.contains_key("__init__") {
            let fields = class.code.body.iter().filter_map(|one| match &one.does {
                Does::Assign(targets, _) => match &targets[..] {
                    [
                        Expr {
                            is: E::Name(name), ..
                        },
                    ] => Some(name.clone()),
                    _ => None,
                },
                _ => None,
            });
            for name in fields {
                if let Some(value) = names.get(&name[..]) {
                    let value = match value {
                        Value::Object(object) if &*object.path == "dataclasses.field" => {
                            match object.parts.first().cloned() {
                                Some(makes) => self.call(&makes, Given::default())?,
                                None => Value::VALUE,
                            }
                        }
                        value => value.clone(),
                    };
                    self.cells[cell].fields.insert(Rc::from(&name[..]), value);
                }
            }
            self.cells[cell].fields.extend(given.named.iter().cloned());
            // One that the class does not take would be somewhere else than here.
            let has_own = |value: &Value| matches!(value, Value::Object(object) if &*object.path == "dataclasses.field");
            let is_plain = class.fields.iter().all(|name| {
                names.get(name).is_none_or(|value| !has_own(value)) || given.all.is_empty()
            });
            if given.all.len() > class.fields.len() || given.others.is_some() {
                return self.stop_at_call(&class.code.name);
            }
            for (name, value) in class.fields.iter().zip(&given.all).filter(|_| is_plain) {
                self.cells[cell].fields.insert(name.clone(), value.clone());
            }
            // Nobody sees here which one is which.
            let unclear = given.all.iter().filter(|_| !is_plain);
            let rest = match &given.rest {
                Some(rest) => Some(self.iterate(rest)?.item.clone()),
                None => None,
            };
            let mut item = Value::Unset;
            for value in unclear.chain(&rest) {
                item = self.join(&item, value);
            }
            self.cells[cell].item = (!matches!(item, Value::Unset)).then_some(item);
            if let Some(after) = names.get("__post_init__") {
                self.call_with_owner(after, &made, Given::default())?;
            }
            return Ok(made);
        }
        if let Some(init) = names.get("__init__") {
            self.call_with_owner(init, &made, given)?;
        }
        Ok(made)
    }

    fn call_with_owner(&mut self, function: &Value, owner: &Value, given: Given) -> Res<Value> {
        let function = owned(function, owner);
        self.call(&function, given)
    }

    /// `x.name`
    pub fn attribute(&mut self, of: &Value, name: &str) -> Res<Value> {
        if let Value::Known(first) = of
            && first.len() + name.len() > LONGEST_NAME
        {
            return self.stop(Why::TooDeep);
        }
        if let Value::Method(method) = of
            && method.1.len() + name.len() > LONGEST_NAME
        {
            return self.stop(Why::TooDeep);
        }
        Ok(match of {
            Value::Known(path) => {
                let path = format!("{path}.{name}");
                super::calls::constant(&path).unwrap_or_else(|| Value::known(&path))
            }
            Value::Module(scope) => match scope.find(name) {
                Some(value) => value,
                None => self.unknown(name),
            },
            Value::Class(class) => match class.scope.names.borrow().get(name) {
                Some(value) if is_decorated(value, &["classmethod"]) => owned(value, of),
                Some(value) => value.clone(),
                None => self.unknown_large(name),
            },
            Value::Cell(cell) if self.cells[*cell].is == Is::Instance => {
                let found = &self.cells[*cell];
                if let Some(value) = found.fields.get(name).cloned() {
                    return Ok(self.weak(*cell, value));
                }
                let Some(class) = found.class.clone() else {
                    return Ok(Value::VALUE);
                };
                let item = found.item.clone();
                let value = class.scope.names.borrow().get(name).cloned();
                match value {
                    Some(value @ Value::Function(_)) => {
                        if is_decorated(&value, &["staticmethod"]) {
                            return Ok(value);
                        }
                        if is_decorated(&value, &["classmethod"]) {
                            return Ok(owned(&value, &Value::Class(class)));
                        }
                        let own = owned(&value, of);
                        match is_decorated(&value, &["property", "cached_property"]) {
                            true => self.call(&own, Given::default())?,
                            false => own,
                        }
                    }
                    Some(value) => value,
                    // One of the fields that came without a name.
                    None => match item {
                        Some(item) => item,
                        None => self.unknown_large(name),
                    },
                }
            }
            Value::Function(_) | Value::Partial(_) => Value::VALUE,
            Value::Unknown(unknown) => Value::Unknown(Rc::new(Unknown {
                name: Rc::from(name.chars().take(40).collect::<String>()),
                born: unknown.born,
                is_large: unknown.is_large,
            })),
            other => self.member(other, name)?,
        })
    }

    // Other files

    fn import(&mut self, module: &str) -> Res<Value> {
        if let Some(value) = self.modules.get(module) {
            return Ok(value.clone());
        }
        let first = module
            .trim_start_matches('.')
            .split('.')
            .next()
            .unwrap_or_default();
        let value = {
            let here = self.files.get(self.at.0).map(|file| file.path.clone());
            let own = (self.about.own)(&here.unwrap_or_default(), module);
            match own {
                // The folder of the step comes after everything else, so these win.
                _ if super::calls::is_standard(first) && !module.starts_with('.') => {
                    Value::known(module)
                }
                // Which of the two it is depends on what is installed.
                Own::File(..) if super::calls::is_package(first) && !module.starts_with('.') => {
                    return self.stop(Why::Import(module.to_owned()));
                }
                Own::No if module.starts_with('.') => {
                    return self.stop(Why::Import(module.to_owned()));
                }
                // They do the same as Python's own.
                Own::No if matches!(first, "orjson" | "ujson" | "simplejson") => {
                    Value::known("json")
                }
                Own::No if super::calls::is_package(first) => Value::known(module),
                Own::No => self.unknown(module),
                Own::File(_, None) => return self.stop(Why::Import(module.to_owned())),
                Own::File(path, Some(code)) => {
                    // Two files can import each other.
                    let known = self.files.iter().any(|file| file.path == path);
                    self.bytes += code.len();
                    if known || self.files.len() >= MOST_FILES || self.bytes > MOST_TOGETHER {
                        return self.stop(Why::Import(module.to_owned()));
                    }
                    let scope = self.file(&path, &code)?;
                    Value::Module(scope)
                }
            }
        };
        self.modules.insert(module.to_owned(), value.clone());
        Ok(value)
    }

    fn import_from(
        &mut self,
        module: &str,
        all: &[(String, Option<String>)],
        scope: &Rc<Scope>,
    ) -> Res<()> {
        let is_dots = module.chars().all(|c| c == '.');
        let value = match is_dots {
            // `from . import helpers`
            true => Value::None,
            false => self.import(module)?,
        };
        for (name, new) in all {
            if name == "*" {
                let Value::Module(from) = &value else {
                    // Nobody sees which names it brings, and they can be those of
                    // Python itself.
                    if scope.find("run").is_none() {
                        let run = self.unknown_large("run");
                        scope.set("run", run);
                    }
                    return self.stop(Why::Import(module.to_owned() + ".*"));
                };
                let names = from.names.borrow().clone();
                let names = names.into_iter().filter(|(name, _)| !name.starts_with('_'));
                scope.names.borrow_mut().extend(names);
                continue;
            }
            let one = match &value {
                Value::None => self.import(&format!("{module}{name}"))?,
                Value::Module(from) => match from.find(name) {
                    Some(value) => value,
                    None => self.import(&format!("{module}.{name}"))?,
                },
                value => self.attribute(&value.clone(), name)?,
            };
            scope.set(new.as_ref().unwrap_or(name), one);
        }
        Ok(())
    }
}

/// What something goes over, for the user.
fn over(name: &Name) -> String {
    let name = name.as_ref();
    name.map_or("the rows".to_owned(), |name| name.to_string())
}

/// Whether this is a name, or `name + 1` and the like.
fn is_moved(expr: &Expr, name: Option<&str>) -> bool {
    match &expr.is {
        E::Name(one) => name == Some(one),
        E::Binary(Op::Add | Op::Subtract, one, by) => {
            is_moved(one, name) && matches!(by.is, E::Number(_))
        }
        _ => false,
    }
}

/// Whether this is `suppress(ValueError)`, for a `with`.
fn hides_errors(item: &Expr) -> bool {
    let E::Call(called, _) = &item.is else {
        return false;
    };
    matches!(&called.is, E::Name(name) | E::Of(_, name) if name == "suppress")
}

/// Whether this is a number that the code says exactly.
fn is_exact(expr: &Expr, scope: &Scope) -> bool {
    match &expr.is {
        E::Number(_) => true,
        E::Name(name) => scope
            .find(name)
            .is_some_and(|value| value.exact().is_some()),
        E::Binary(_, one, other) => is_exact(one, scope) && is_exact(other, scope),
        E::Minus(one) => is_exact(one, scope),
        _ => false,
    }
}

fn place_in(file: &File, line: usize) -> Place {
    let code = file.line(line);
    let code = match code.char_indices().nth(MOST_SHOWN) {
        Some((end, _)) => format!("{}…", &code[..end]),
        None => code.to_owned(),
    };
    Place {
        file: file.path.clone(),
        line,
        code,
        indent: file.indent(line),
    }
}

/// These are about the whole file, however it goes on.
fn is_final(why: &Why) -> bool {
    matches!(
        why,
        Why::Patched
            | Why::Made
            | Why::Import(_)
            | Why::TooMuch
            | Why::TooDeep
            | Why::NotPython(_)
            | Why::NotText
            | Why::TooLong
            | Why::Decorator(_)
    )
}

/// Whether a function of a class has one of these on top.
fn is_decorated(function: &Value, names: &[&str]) -> bool {
    let Value::Function(closure) = function else {
        return false;
    };
    let mut decorators = closure.code.decorators.iter();
    decorators.any(|one| match &one.is {
        E::Name(name) | E::Of(_, name) => names.contains(&&name[..]),
        _ => false,
    })
}

/// Methods that every class has. They do nothing that grows.
fn is_of_python(name: &str) -> bool {
    matches!(
        name,
        "__init__" | "__init_subclass__" | "__enter__" | "__exit__" | "__post_init__"
    )
}

/// The same function with a `self`.
fn owned(function: &Value, owner: &Value) -> Value {
    match function {
        Value::Function(closure) => Value::Function(Rc::new(Closure {
            code: closure.code.clone(),
            file: closure.file,
            scope: closure.scope.clone(),
            defaults: closure.defaults.clone(),
            owner: Some(owner.clone()),
            wraps: None,
            born: closure.born,
        })),
        other => other.clone(),
    }
}

/// In a loop, a value from before is another one in each turn.
fn weakened(value: Value) -> Value {
    match value {
        Value::None => Value::Unset,
        Value::Bool(_) => Value::Bool(None),
        Value::Number(number) => Value::Number(Number {
            exact: false,
            ..number
        }),
        Value::Text(size, _) => Value::Text(size, None),
        other => other,
    }
}

/// Two expressions of Polars together.
pub(super) fn both(one: &Expression, other: &Expression) -> Expression {
    let is_same = one.picks == Picks::Same || other.picks == Picks::Same;
    Expression {
        each: one.each + other.each + NS,
        sorts: one.sorts || other.sorts,
        // The first one gives its name, if it is a column.
        name: one.name.clone(),
        count: one.count.max(other.count),
        is_one: one.is_one && other.is_one,
        picks: if is_same { Picks::Same } else { Picks::Part },
        calls: one.calls.iter().chain(&other.calls).cloned().collect(),
    }
}

fn written_name(expr: &Expr) -> Name {
    match &expr.is {
        E::Name(name) => Some(Rc::from(&name[..])),
        E::Of(_, name) => Some(Rc::from(&name[..])),
        E::Call(_, given) => given.first().and_then(|one| written_name(&one.value)),
        E::At(of, _) => written_name(of),
        _ => None,
    }
}

fn targets(target: &Expr) -> Vec<String> {
    match &target.is {
        E::Name(name) => vec![name.clone()],
        E::Star(one) => targets(one),
        E::Tuple(all) | E::List(all) => all.iter().flat_map(targets).collect(),
        // `x[i] = 1` gives nothing new to `x` or `i`.
        _ => Vec::new(),
    }
}

/// The names that get something new in these lines.
pub(super) fn assigned(body: &[Statement]) -> BTreeSet<String> {
    let mut names = BTreeSet::new();
    for statement in body {
        collect(statement, &mut names);
        tree::walk(statement, &mut |expr| {
            if let E::Named(name, _) = &expr.is {
                names.insert(name.clone());
            }
        });
    }
    names
}

fn collect(statement: &Statement, names: &mut BTreeSet<String>) {
    let lines = |body: &Body, names: &mut BTreeSet<String>| {
        body.iter().for_each(|one| collect(one, names));
    };
    let target = |target: &Expr, names: &mut BTreeSet<String>| match &target.is {
        // `df.loc[len(df)] = row` makes it larger.
        E::At(of, _)
            if let E::Of(of, name) = &of.is
                && matches!(&name[..], "loc" | "at") =>
        {
            names.extend(targets(of));
        }
        // `x[0] = 1` changes what is in it, and not which one it is.
        E::At(..) | E::Of(..) => {}
        _ => names.extend(targets(target)),
    };
    match &statement.does {
        Does::Assign(all, _) => all.iter().for_each(|one| target(one, names)),
        Does::Change(one, ..) => target(one, names),
        Does::For(one) => {
            target(&one.target, names);
            lines(&one.body, names);
            lines(&one.after, names);
        }
        Does::While(one) => {
            lines(&one.body, names);
            lines(&one.after, names);
        }
        Does::If(tests, last) => {
            tests.iter().for_each(|(_, body)| lines(body, names));
            lines(last, names);
        }
        Does::With(items, body) => {
            let new = items.iter().filter_map(|(_, name)| name.as_ref());
            new.for_each(|one| target(one, names));
            lines(body, names);
        }
        Does::Match(_, cases) => {
            for case in cases {
                names.extend(case.names.iter().cloned());
                lines(&case.body, names);
            }
        }
        Does::Try(one) => {
            lines(&one.body, names);
            one.handlers.iter().for_each(|(_, body)| lines(body, names));
            lines(&one.after, names);
            lines(&one.last, names);
        }
        Does::Def(one) => {
            names.insert(one.name.clone());
        }
        Does::Class(one) => {
            names.insert(one.name.clone());
        }
        Does::Import(all) | Does::From(_, all) => {
            let new = all.iter().map(|(name, new)| new.as_ref().unwrap_or(name));
            names.extend(new.cloned());
        }
        _ => {}
    }
}
