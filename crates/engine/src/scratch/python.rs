//! Makes a step out of a few lines of Python that somebody tries. They have no `def run`, and
//! name the results that they read as if those were there already.
//!
//! What is tried is the same code as the step would have, so its weight can be told in the
//! same way, and nothing is different once it is a step.

use std::collections::{BTreeMap, BTreeSet};
use std::ops::Range;

use ruff_python_ast as ast;
use ruff_python_ast::token::TokenKind;
use ruff_python_ast::visitor::{self, Visitor};
use ruff_python_ast::{Expr, ExprContext, ModModule, Pattern, Stmt};
use ruff_python_parser::Parsed;
use ruff_text_size::Ranged;

use super::{Mistake, Results, Wires};
use crate::command::Type;
use crate::guess::{self, tree};

const INDENT: &str = "    ";

/// The names under which a file imports pandas and pyplot, if it does.
const PANDAS: (&str, &str) = ("pandas", "pd");
const PYPLOT: (&str, &str) = ("matplotlib.pyplot", "plt");

/// The lines of a try, taken apart.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Lines {
    pub wires: Wires,
    /// The packages that it imports, by the name in the code.
    pub modules: BTreeSet<String>,
    /// Each with the line where it was.
    imports: Vec<(usize, String)>,
    /// The same for what comes into `run`. What was an import is empty.
    body: Vec<(usize, String)>,
    /// If the last thing is only a value: where it begins and ends in `body`, as line and byte.
    last: Option<Value>,
    /// The names of those that are tables.
    tables: BTreeSet<String>,
    /// What the file calls pandas and pyplot.
    pandas: Option<String>,
    pyplot: Option<String>,
}

#[derive(Debug, Clone, PartialEq, Eq)]
struct Value {
    /// In `body`, from 0 on.
    line: usize,
    /// The byte in that line.
    column: usize,
    /// The same for its end.
    end: (usize, usize),
    /// Whether something of it can be asked for without brackets around it.
    is_one: bool,
    /// Whether it is `plt.show()`, which a step has no use for.
    is_show: bool,
}

/// Code for a step, and which line of the try each of its lines was.
#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Code {
    pub text: String,
    /// Nothing for a line that was not there.
    pub lines: Vec<Option<usize>>,
}

/// What the last value of a try was, for the step that comes out of it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Ends<'a> {
    /// `run` returns it.
    Returned,
    /// It is a figure, and the step writes it to its result with this name.
    Figure(&'a str),
    /// It is a part of a figure.
    Axes(&'a str),
    /// Something was drawn on the way.
    Drawn(&'a str),
}

/// Takes the lines apart. `results` has what every step gives.
pub(super) fn read(text: &str, results: &Results) -> Result<Lines, Mistake> {
    if text.len() > tree::LONGEST {
        return Err(Mistake::new(None, "This is too long to try."));
    }
    let (text, results) = (text.to_owned(), results.clone());
    let read = guess::with_room(move || {
        let parsed =
            tree::parse(&text).map_err(|(why, line)| Mistake::new(line, in_words(&why)))?;
        take_apart(&text, &parsed, &results)
    });
    read.unwrap_or_else(|| Err(Mistake::new(None, "This is too complex to try.")))
}

fn in_words(why: &guess::Why) -> String {
    match why {
        guess::Why::NotPython(reason) => format!("This is not Python yet: {reason}"),
        guess::Why::TooDeep => "This has too much inside each other.".to_owned(),
        _ => "This cannot be read.".to_owned(),
    }
}

fn take_apart(text: &str, parsed: &Parsed<ModModule>, results: &Results) -> Result<Lines, Mistake> {
    let line_of = |at: usize| text[..at].matches('\n').count() + 1;
    let mut names = Names::new(results);
    names.visit_body(parsed.suite());
    if let Some((at, message)) = names.wrong {
        return Err(Mistake::new(Some(line_of(at)), message));
    }

    // From the end on, so that no place moves.
    let mut changes: Vec<(Range<usize>, String)> = Vec::new();
    let mut wires = Wires::default();
    let mut seen = BTreeSet::new();
    for used in names.used {
        let is_new = seen.insert(used.place.start);
        if !used.is_attribute {
            wires.add_only(&used.step, &used.result);
        } else if is_new {
            if text[used.place.clone()].contains('\n') {
                let message = format!("Write `{}.{}` on one line.", used.step, used.result);
                return Err(Mistake::new(Some(line_of(used.place.start)), message));
            }
            let name = wires.add(&used.step, &used.result, results, text);
            changes.push((used.place, name));
        }
    }
    let mut imports = Vec::new();
    let mut empty: BTreeSet<usize> = BTreeSet::new();
    for statement in parsed.suite() {
        if !matches!(statement, Stmt::Import(_) | Stmt::ImportFrom(_)) {
            continue;
        }
        let place = place(statement);
        let start = text[..place.start].rfind('\n').map_or(0, |at| at + 1);
        let end = text[place.end..]
            .find('\n')
            .map_or(text.len(), |at| place.end + at);
        let rest = text[place.end..end].trim_start();
        let is_alone = text[start..place.start].trim().is_empty()
            && (rest.is_empty() || rest.starts_with('#'));
        let (first, last) = (line_of(place.start), line_of(place.end));
        if is_alone {
            let lines = text[start..end].split('\n').enumerate();
            imports.extend(lines.map(|(more, line)| (first + more, line.trim_end().to_owned())));
            empty.extend(first..=last);
        } else {
            imports.push((first, text[place.clone()].to_owned()));
            changes.push((place, "pass".to_owned()));
        }
    }
    let last = parsed.suite().last().and_then(|last| match last {
        // Of the whole line, with the brackets that can stand around the value.
        Stmt::Expr(last) => Some((place(last), &*last.value)),
        _ => None,
    });
    let inside = inside_texts(parsed);
    let mut lines = Vec::new();
    let mut value = None;
    let mut start = 0;
    for (index, line) in text.split('\n').enumerate() {
        let here = start..start + line.len();
        start = here.end + 1;
        if empty.contains(&(index + 1)) {
            lines.push((index + 1, String::new()));
            continue;
        }
        let is_text = inside
            .iter()
            .any(|inside| inside.start < here.start && here.start < inside.end);
        let indent = if is_text || line.trim().is_empty() {
            ""
        } else {
            INDENT
        };
        let mut new = line.to_owned();
        let moved = |at: usize| {
            let before = changes
                .iter()
                .filter(|(place, _)| here.start <= place.start && place.end <= at);
            let more: isize = before
                .map(|(place, name)| name.len() as isize - place.len() as isize)
                .sum();
            (at - here.start + indent.len()).saturating_add_signed(more)
        };
        if let Some((place, expr)) = &last {
            if here.start <= place.start && place.start <= here.end {
                value = Some(Value {
                    line: index,
                    column: moved(place.start),
                    end: (0, 0),
                    is_one: matches!(
                        expr,
                        Expr::Name(_) | Expr::Attribute(_) | Expr::Call(_) | Expr::Subscript(_)
                    ),
                    is_show: names
                        .pyplot
                        .as_deref()
                        .is_some_and(|pyplot| is_show(expr, pyplot)),
                });
            }
            if here.start <= place.end
                && place.end <= here.end
                && let Some(value) = &mut value
            {
                value.end = (index, moved(place.end));
            }
        }
        let mut here_changes: Vec<_> = changes
            .iter()
            .filter(|(place, _)| here.start <= place.start && place.end <= here.end)
            .collect();
        here_changes.sort_by_key(|(place, _)| std::cmp::Reverse(place.start));
        for (place, name) in here_changes {
            new.replace_range(place.start - here.start..place.end - here.start, name);
        }
        lines.push((index + 1, format!("{indent}{new}")));
    }
    let tables = wires
        .inputs
        .iter()
        .filter(|(_, (step, result))| results[step].get(result).is_some_and(Type::is_table));
    Ok(Lines {
        tables: tables.map(|(name, _)| name.clone()).collect(),
        wires,
        modules: names.modules,
        imports,
        body: lines,
        last: value,
        pandas: names.pandas,
        pyplot: names.pyplot,
    })
}

fn place(of: &impl Ranged) -> Range<usize> {
    of.range().start().to_usize()..of.range().end().to_usize()
}

/// The texts that can go over several lines. What is in there must not move.
fn inside_texts(parsed: &Parsed<ModModule>) -> Vec<Range<usize>> {
    let mut found = Vec::new();
    let mut open: Vec<usize> = Vec::new();
    for token in parsed.tokens() {
        let place = place(token);
        match token.kind() {
            TokenKind::FStringStart | TokenKind::TStringStart => open.push(place.start),
            TokenKind::FStringEnd | TokenKind::TStringEnd => {
                if let Some(start) = open.pop() {
                    found.push(start..place.end);
                }
            }
            TokenKind::String => found.push(place),
            _ => {}
        }
    }
    found
}

fn is_show(expr: &Expr, pyplot: &str) -> bool {
    let Expr::Call(call) = expr else {
        return false;
    };
    let Expr::Attribute(of) = &*call.func else {
        return false;
    };
    of.attr.as_str() == "show"
        && matches!(&*of.value, Expr::Name(name) if name.id.as_str() == pyplot)
}

impl Lines {
    /// The code that runs. Tables are of pandas if `wants_pandas`, and otherwise of Polars.
    pub fn to_run(&self, wants_pandas: bool) -> Code {
        self.code(wants_pandas, Ends::Returned, false)
    }

    /// The same for a file that somebody reads.
    pub fn to_keep(&self, wants_pandas: bool, ends: Ends<'_>) -> String {
        self.code(wants_pandas, ends, true).text
    }

    /// Whether it says nothing but what it imports.
    pub fn is_empty(&self) -> bool {
        self.body.iter().all(|(_, line)| {
            let line = line.trim();
            line.is_empty() || line.starts_with('#')
        })
    }

    fn code(&self, wants_pandas: bool, ends: Ends<'_>, is_neat: bool) -> Code {
        let mut lines: Vec<(Option<usize>, String)> = Vec::new();
        let own = self.imports.iter();
        lines.extend(own.map(|(line, text)| (Some(*line), text.clone())));
        let mut import = |(module, short): (&str, &str), known: &Option<String>| match known {
            Some(known) => known.clone(),
            None => {
                lines.push((None, format!("import {module} as {short}")));
                short.to_owned()
            }
        };
        let kind = (wants_pandas && !self.tables.is_empty())
            .then(|| format!(": {}.DataFrame", import(PANDAS, &self.pandas)));
        let pyplot = matches!(ends, Ends::Drawn(_)).then(|| import(PYPLOT, &self.pyplot));
        if is_neat && !lines.is_empty() {
            lines.extend([(None, String::new()), (None, String::new())]);
        }
        let mut takes: Vec<String> = self
            .wires
            .inputs
            .keys()
            .map(|name| {
                let kind = kind.as_ref().filter(|_| self.tables.contains(name));
                format!("{name}{}", kind.map_or("", String::as_str))
            })
            .collect();
        if let Ends::Figure(result) | Ends::Axes(result) | Ends::Drawn(result) = ends {
            takes.push(result.to_owned());
        }
        lines.push((None, format!("def run({}):", takes.join(", "))));

        let mut body = self.body.clone();
        if let Some(last) = &self.last {
            let (line, column) = last.end;
            let around = |body: &mut Vec<(usize, String)>, after: &str| {
                let (open, close) = if last.is_one { ("", "") } else { ("(", ")") };
                body[line].1.insert_str(column, &format!("{close}{after}"));
                body[last.line].1.insert_str(last.column, open);
            };
            match ends {
                Ends::Returned => body[last.line].1.insert_str(last.column, "return "),
                Ends::Figure(result) => around(&mut body, &format!(".savefig({result})")),
                Ends::Axes(result) => around(&mut body, &format!(".figure.savefig({result})")),
                Ends::Drawn(_) if last.is_show && line == last.line => {
                    body[line].1.replace_range(last.column..column, "");
                    if body[line].1.trim().is_empty() {
                        body.remove(line);
                    }
                }
                Ends::Drawn(_) => {}
            }
        }
        if is_neat {
            // Where the imports were, and what stands empty before and after.
            let is_blank = |line: &(usize, String)| line.1.trim().is_empty();
            let imported: BTreeSet<usize> = self.imports.iter().map(|(line, _)| *line).collect();
            body.retain(|(line, text)| !(text.trim().is_empty() && imported.contains(line)));
            while body.last().is_some_and(is_blank) {
                body.pop();
            }
            let first = body.iter().position(|line| !is_blank(line));
            body.drain(..first.unwrap_or(body.len()));
        }
        lines.extend(body.into_iter().map(|(line, text)| (Some(line), text)));
        if let (Ends::Drawn(result), Some(pyplot)) = (ends, pyplot) {
            lines.push((None, format!("{INDENT}{pyplot}.savefig({result})")));
        } else if self.is_empty() {
            lines.push((None, format!("{INDENT}pass")));
        }
        let (lines, texts): (Vec<_>, Vec<_>) = lines.into_iter().unzip();
        Code {
            text: texts.join("\n") + "\n",
            lines,
        }
    }
}

struct Used {
    step: String,
    result: String,
    /// Whether it is written as `step.result`.
    is_attribute: bool,
    place: Range<usize>,
}

/// Finds the names of steps that the code reads before it gives them another meaning.
struct Names<'a> {
    results: &'a Results,
    /// What has another meaning from here on.
    bound: BTreeSet<String>,
    /// The same inside each function and comprehension around.
    inner: Vec<BTreeSet<String>>,
    used: Vec<Used>,
    modules: BTreeSet<String>,
    pandas: Option<String>,
    pyplot: Option<String>,
    wrong: Option<(usize, String)>,
}

impl<'a> Names<'a> {
    fn new(results: &'a Results) -> Self {
        Self {
            results,
            bound: BTreeSet::new(),
            inner: Vec::new(),
            used: Vec::new(),
            modules: BTreeSet::new(),
            pandas: None,
            pyplot: None,
            wrong: None,
        }
    }

    fn bind(&mut self, name: &str) {
        let scope = self.inner.last_mut().unwrap_or(&mut self.bound);
        scope.insert(name.to_owned());
    }

    fn step(&self, name: &str) -> Option<&'a BTreeMap<String, Type>> {
        let is_other =
            self.bound.contains(name) || self.inner.iter().any(|inner| inner.contains(name));
        self.results.get(name).filter(|_| !is_other)
    }

    fn say(&mut self, of: &impl Ranged, message: String) {
        self.wrong.get_or_insert((place(of).start, message));
    }

    fn read(&mut self, name: &ast::ExprName) {
        let step = name.id.as_str();
        let Some(gives) = self.step(step) else {
            return;
        };
        match super::only_result(step, gives) {
            Ok(result) => self.used.push(Used {
                step: step.to_owned(),
                result: result.to_owned(),
                is_attribute: false,
                place: place(name),
            }),
            Err(message) => self.say(name, message),
        }
    }

    fn within(&mut self, names: BTreeSet<String>, work: impl FnOnce(&mut Self)) {
        self.inner.push(names);
        work(self);
        self.inner.pop();
    }

    fn imports(&mut self, module: &str, name: Option<&str>) {
        let first = module.split('.').next().unwrap_or_default();
        self.modules.insert(first.to_owned());
        self.bind(name.unwrap_or(first));
        // Only one that the whole file sees.
        if self.inner.is_empty() {
            let name = name.or((module == first).then_some(first));
            let known = match module {
                "pandas" => &mut self.pandas,
                "matplotlib.pyplot" => &mut self.pyplot,
                _ => return,
            };
            if let Some(name) = name {
                known.get_or_insert(name.to_owned());
            }
        }
    }
}

/// The names that a function gives a meaning of its own.
#[derive(Default)]
struct Own(BTreeSet<String>);

impl<'a> Visitor<'a> for Own {
    fn visit_expr(&mut self, expr: &'a Expr) {
        match expr {
            Expr::Name(name) if name.ctx == ExprContext::Store => {
                self.0.insert(name.id.to_string());
            }
            Expr::Lambda(_) => {}
            _ => visitor::walk_expr(self, expr),
        }
    }

    fn visit_stmt(&mut self, statement: &'a Stmt) {
        match statement {
            Stmt::FunctionDef(function) => {
                self.0.insert(function.name.to_string());
            }
            Stmt::ClassDef(class) => {
                self.0.insert(class.name.to_string());
            }
            Stmt::Import(import) => {
                for alias in &import.names {
                    self.0.insert(name_of(alias).to_owned());
                }
            }
            Stmt::ImportFrom(import) => {
                for alias in &import.names {
                    self.0.insert(name_of(alias).to_owned());
                }
            }
            _ => visitor::walk_stmt(self, statement),
        }
    }
}

/// The name that an import gives.
fn name_of(alias: &ast::Alias) -> &str {
    match &alias.asname {
        Some(name) => name.as_str(),
        None => alias.name.as_str().split('.').next().unwrap_or_default(),
    }
}

fn parameters(parameters: &ast::Parameters) -> BTreeSet<String> {
    let names = parameters.iter();
    names
        .map(|parameter| parameter.name().to_string())
        .collect()
}

impl<'a> Visitor<'a> for Names<'_> {
    fn visit_expr(&mut self, expr: &'a Expr) {
        match expr {
            Expr::Name(name) => match name.ctx {
                ExprContext::Load => self.read(name),
                _ => self.bind(name.id.as_str()),
            },
            Expr::Attribute(of) => {
                if let Expr::Name(name) = &*of.value
                    && let Some(gives) = self.step(name.id.as_str())
                    && gives.contains_key(of.attr.as_str())
                {
                    self.used.push(Used {
                        step: name.id.to_string(),
                        result: of.attr.to_string(),
                        is_attribute: true,
                        place: place(of),
                    });
                    return;
                }
                visitor::walk_expr(self, expr);
            }
            Expr::Lambda(lambda) => {
                let own = lambda.parameters.as_deref().map(parameters);
                for default in lambda.parameters.iter().flat_map(|all| all.iter()) {
                    if let Some(default) = default.default() {
                        self.visit_expr(default);
                    }
                }
                self.within(own.unwrap_or_default(), |names| {
                    names.visit_expr(&lambda.body)
                });
            }
            Expr::ListComp(_) | Expr::SetComp(_) | Expr::DictComp(_) | Expr::Generator(_) => {
                let generators: &[ast::Comprehension] = match expr {
                    Expr::ListComp(of) => &of.generators,
                    Expr::SetComp(of) => &of.generators,
                    Expr::DictComp(of) => &of.generators,
                    Expr::Generator(of) => &of.generators,
                    _ => &[],
                };
                let mut own = Own::default();
                for generator in generators {
                    own.visit_expr(&generator.target);
                }
                // The first one is read outside.
                if let Some(first) = generators.first() {
                    self.visit_expr(&first.iter);
                }
                self.within(own.0, |names| visitor::walk_expr(names, expr));
            }
            _ => visitor::walk_expr(self, expr),
        }
    }

    fn visit_stmt(&mut self, statement: &'a Stmt) {
        match statement {
            Stmt::FunctionDef(function) => {
                self.bind(function.name.as_str());
                for decorator in &function.decorator_list {
                    self.visit_decorator(decorator);
                }
                for parameter in function.parameters.iter() {
                    if let Some(default) = parameter.default() {
                        self.visit_expr(default);
                    }
                }
                let mut own = Own(parameters(&function.parameters));
                own.visit_body(&function.body);
                self.within(own.0, |names| names.visit_body(&function.body));
            }
            Stmt::ClassDef(class) => {
                self.bind(class.name.as_str());
                let mut own = Own::default();
                own.visit_body(&class.body);
                self.within(own.0, |names| visitor::walk_stmt(names, statement));
            }
            // It reads the old one first.
            Stmt::AugAssign(change) => {
                if let Expr::Name(name) = &*change.target {
                    self.read(name);
                }
                visitor::walk_stmt(self, statement);
            }
            Stmt::Import(import) => {
                for alias in &import.names {
                    let name = alias.asname.as_ref().map(ast::Identifier::as_str);
                    self.imports(alias.name.as_str(), name);
                }
            }
            Stmt::ImportFrom(import) => {
                let module = import.module.as_ref().map_or("", ast::Identifier::as_str);
                if import.level == 0 {
                    self.modules
                        .insert(module.split('.').next().unwrap_or_default().to_owned());
                }
                for alias in &import.names {
                    if module == "matplotlib"
                        && alias.name.as_str() == "pyplot"
                        && self.inner.is_empty()
                    {
                        self.pyplot.get_or_insert(name_of(alias).to_owned());
                    }
                    self.bind(name_of(alias));
                }
            }
            Stmt::Global(global) => {
                self.say(
                    global,
                    "`global` does not work in a try. Give the value to the function instead."
                        .to_owned(),
                );
            }
            _ => visitor::walk_stmt(self, statement),
        }
    }

    fn visit_except_handler(&mut self, handler: &'a ast::ExceptHandler) {
        let ast::ExceptHandler::ExceptHandler(own) = handler;
        if let Some(name) = &own.name {
            self.bind(name.as_str());
        }
        visitor::walk_except_handler(self, handler);
    }

    fn visit_pattern(&mut self, pattern: &'a Pattern) {
        let name = match pattern {
            Pattern::MatchAs(of) => of.name.as_ref(),
            Pattern::MatchStar(of) => of.name.as_ref(),
            Pattern::MatchMapping(of) => of.rest(),
            _ => None,
        };
        if let Some(name) = name {
            self.bind(name.as_str());
        }
        visitor::walk_pattern(self, pattern);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn results() -> Results {
        let gives = |all: &[(&str, Type)]| {
            let all = all
                .iter()
                .map(|(name, kind)| ((*name).to_owned(), kind.clone()));
            all.collect::<BTreeMap<_, _>>()
        };
        [
            ("daily", gives(&[("output", Type::Table)])),
            (
                "forecast",
                gives(&[("cups", Type::Table), ("model", Type::Value)]),
            ),
            ("is_ready", gives(&[("output", Type::Choice)])),
            (
                "picture",
                gives(&[("output", Type::File("png".to_owned()))]),
            ),
        ]
        .into_iter()
        .map(|(name, gives)| (name.to_owned(), gives))
        .collect()
    }

    fn lines(text: &str) -> Lines {
        read(text, &results()).expect(text)
    }

    fn inputs(text: &str) -> Vec<String> {
        lines(text).wires.inputs.into_keys().collect()
    }

    #[test]
    fn lines_become_a_function_that_takes_what_they_read() {
        let code = lines("import polars as pl\n\nbest = daily.sort(\"cups\")\nbest.head(3)\n")
            .to_run(false);
        assert_eq!(
            code.text,
            "import polars as pl\ndef run(daily):\n\n\n    best = daily.sort(\"cups\")\n    return best.head(3)\n\n"
        );
        let numbers: Vec<Option<usize>> = code.lines;
        assert_eq!(
            numbers[..6],
            [Some(1), None, Some(1), Some(2), Some(3), Some(4)]
        );
    }

    /// Long chains stand in brackets.
    #[test]
    fn a_last_value_in_brackets_is_returned_with_them() {
        for (text, wanted) in [
            ("(daily)", "    return (daily)\n"),
            (
                "(\n    daily\n    .head(3)\n)",
                "    return (\n        daily\n        .head(3)\n    )\n",
            ),
        ] {
            let code = lines(text).to_run(false).text;
            assert_eq!(code, format!("def run(daily):\n{wanted}"));
        }
        let code = lines("(\n    f(daily)\n)").to_keep(false, Ends::Figure("picture"));
        assert_eq!(
            code,
            "def run(daily, picture):\n    (\n        f(daily)\n    ).savefig(picture)\n"
        );
    }

    #[test]
    fn a_name_counts_only_until_the_lines_give_it_another_meaning() {
        for (text, wanted) in [
            ("daily", &["daily"][..]),
            ("daily = daily.head()\ndaily", &["daily"]),
            ("daily = 5\ndaily", &[]),
            ("daily += 1", &["daily"]),
            ("def f(daily):\n    return daily\nf(1)", &[]),
            ("def f():\n    return daily\nf()", &["daily"]),
            ("def f():\n    daily = 1\n    return daily\nf()", &[]),
            ("[daily for daily in range(3)]", &[]),
            ("[row for row in daily]", &["daily"]),
            ("[daily for daily in daily]", &["daily"]),
            ("lambda daily: daily", &[]),
            ("import daily\ndaily", &[]),
            ("for daily in [1]:\n    print(daily)", &[]),
            ("x.daily", &[]),
            ("f(daily=1)", &[]),
            ("'daily'", &[]),
            ("f'{daily} {forecast.cups}'", &["daily", "forecast_cups"]),
            ("try:\n    pass\nexcept E as daily:\n    daily", &[]),
            ("1", &[]),
        ] {
            assert_eq!(inputs(text), wanted, "{text}");
        }
    }

    #[test]
    fn one_of_several_results_gets_a_name_of_its_own() {
        let text = "a = forecast.cups.head()\nforecast.model, forecast.cups";
        let found = lines(text);
        let code = found.to_run(false).text;
        assert_eq!(
            code,
            "def run(forecast_cups, forecast_model):\n    a = forecast_cups.head()\n    return forecast_model, forecast_cups\n"
        );
        // The lines have that name already.
        let code = lines("forecast_cups = 1\nforecast.cups").to_run(false).text;
        assert!(code.contains("return forecast_cups_\n"), "{code}");
    }

    #[test]
    fn what_cannot_be_read_says_why_with_its_line() {
        for (text, line, message) in [
            (
                "1\nforecast",
                Some(2),
                "`forecast` gives several results. Write `forecast.cups` or `forecast.model`.",
            ),
            (
                "is_ready",
                Some(1),
                "`is_ready` only says yes or no, so there is nothing to read.",
            ),
            (
                "(forecast\n.cups)",
                Some(1),
                "Write `forecast.cups` on one line.",
            ),
            ("x = 1\n\nx = (", Some(3), "This is not Python yet: "),
            (
                "def f():\n    global x",
                Some(2),
                "`global` does not work in a try. ",
            ),
        ] {
            let mistake = read(text, &results()).expect_err(text);
            assert_eq!(mistake.line, line, "{text}: {}", mistake.message);
            assert!(mistake.message.starts_with(message), "{}", mistake.message);
        }
    }

    /// Spaces inside a text are a part of it.
    #[test]
    fn a_text_over_several_lines_stays_as_it_is() {
        let text =
            "a = \"\"\"one\n  two\n\"\"\"\nb = f\"\"\"{a}\nthree\"\"\"\nif a:\n    b = (\n  1)\n";
        let code = lines(text).to_run(false).text;
        assert_eq!(
            code,
            "def run():\n    a = \"\"\"one\n  two\n\"\"\"\n    b = f\"\"\"{a}\nthree\"\"\"\n    if a:\n        b = (\n      1)\n\n"
        );
    }

    #[test]
    fn an_import_moves_up_also_from_the_middle_of_a_line() {
        let code =
            lines("import a; b = a.x\nif b:\n    import c\nfrom d import (  # why\n    e,\n)\nb")
                .to_run(false)
                .text;
        assert_eq!(
            code,
            "import a\nfrom d import (  # why\n    e,\n)\ndef run():\n    pass; b = a.x\n    if b:\n        import c\n\n\n\n    return b\n"
        );
        for text in ["", "# only a thought\n", "import a"] {
            let code = lines(text).to_run(false).text;
            assert!(code.ends_with("    pass\n"), "{code}");
        }
    }

    #[test]
    fn a_table_can_be_one_of_pandas() {
        let code = lines("import pandas\ndaily, picture").to_run(true).text;
        assert!(
            code.contains("def run(daily: pandas.DataFrame, picture):"),
            "{code}"
        );
        let code = lines("daily").to_run(true).text;
        assert!(
            code.starts_with("import pandas as pd\ndef run(daily: pd.DataFrame):"),
            "{code}"
        );
    }

    #[test]
    fn a_step_out_of_it_is_neat_and_writes_its_picture() {
        let text = "\nimport polars as pl\n# The best\nbest = daily.head()\n\nbest\n\n";
        assert_eq!(
            lines(text).to_keep(false, Ends::Returned),
            "import polars as pl\n\n\ndef run(daily):\n    # The best\n    best = daily.head()\n\n    return best\n"
        );
        let text = "import matplotlib.pyplot as plt\nfig, ax = plt.subplots()\nax.plot([1])\n";
        let step = |more: &str, ends| lines(&(text.to_owned() + more)).to_keep(false, ends);
        let start = "import matplotlib.pyplot as plt\n\n\ndef run(picture):\n    fig, ax = plt.subplots()\n    ax.plot([1])\n";
        for (more, ends, last) in [
            ("fig", Ends::Figure("picture"), "    fig.savefig(picture)\n"),
            (
                "ax",
                Ends::Axes("picture"),
                "    ax.figure.savefig(picture)\n",
            ),
            (
                "1 + 1",
                Ends::Drawn("picture"),
                "    1 + 1\n    plt.savefig(picture)\n",
            ),
            (
                "plt.show()",
                Ends::Drawn("picture"),
                "    plt.savefig(picture)\n",
            ),
        ] {
            assert_eq!(step(more, ends), format!("{start}{last}"));
        }
    }
}
