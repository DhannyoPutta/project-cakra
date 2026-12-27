//! What Python code says that it takes: the parameters of `run`, and the options that a script
//! gives to `argparse`.

use std::collections::BTreeSet;

use ruff_python_ast as ast;
use ruff_python_ast::visitor::{self, Visitor};
use ruff_python_ast::{Expr, ModModule, Stmt};

use super::{Declared, MOST, Takes};
use crate::guess::{self, tree};

/// What `argparse` is told about, by a script.
#[derive(Clone)]
pub(super) struct Script {
    pub options: Vec<Choice>,
    /// Whether the command line has words that choose a part of the script. An option at its
    /// end would then belong to that part.
    pub has_parts: bool,
}

#[derive(Clone)]
pub(super) struct Choice {
    /// Every way to write it, such as `--days` and `-d`.
    pub words: Vec<String>,
    /// The word that turns it on, and the one that turns it off, if it takes no value.
    pub flag: Option<(String, Option<String>)>,
    pub declared: Declared,
}

/// The parameters of the function `run`. Nothing if there is none, or if this is no Python.
pub(super) fn parameters(text: String) -> Option<Vec<Declared>> {
    in_tree(text, |tree| {
        let mut runs = Runs::default();
        runs.visit_body(&tree.body);
        // As in Python, the last one counts.
        let run = runs.last?;
        let is_sure = run.decorator_list.is_empty()
            && tree.body.iter().any(|statement| match statement {
                Stmt::FunctionDef(function) => std::ptr::eq(function, run),
                _ => false,
            });
        let named = run.parameters.args.iter().chain(&run.parameters.kwonlyargs);
        let named = named.filter_map(parameter).map(|mut one| {
            // Another one may be there when it runs, with other values.
            one.usual = one.usual.filter(|_| is_sure);
            one
        });
        Some(named.take(MOST).collect())
    })
}

/// Finds what `run` is when all of the file has run. Nothing if it is something else than a
/// function of this file.
#[derive(Default)]
struct Runs<'a> {
    last: Option<&'a ast::StmtFunctionDef>,
}

impl<'a> Visitor<'a> for Runs<'a> {
    fn visit_stmt(&mut self, statement: &'a Stmt) {
        let names = |all: &[ast::Alias]| {
            let mut names = all
                .iter()
                .map(|one| one.asname.as_ref().unwrap_or(&one.name));
            names.any(|name| name.as_str() == "run")
        };
        match statement {
            Stmt::FunctionDef(function) if function.name.as_str() == "run" => {
                self.last = Some(function);
            }
            Stmt::ClassDef(class) if class.name.as_str() == "run" => self.last = None,
            // What is inside has names of its own.
            Stmt::FunctionDef(_) | Stmt::ClassDef(_) => {}
            Stmt::Import(one) if names(&one.names) => self.last = None,
            Stmt::ImportFrom(one) if names(&one.names) => self.last = None,
            other => visitor::walk_stmt(self, other),
        }
    }

    fn visit_expr(&mut self, expr: &'a Expr) {
        match expr {
            Expr::Name(one) if one.id.as_str() == "run" && !one.ctx.is_load() => self.last = None,
            Expr::Lambda(_)
            | Expr::ListComp(_)
            | Expr::SetComp(_)
            | Expr::DictComp(_)
            | Expr::Generator(_) => {}
            other => visitor::walk_expr(self, other),
        }
    }
}

pub(super) fn options(text: String) -> Option<Script> {
    in_tree(text, |tree| {
        // First who they are, because a function further up can use one from further down.
        let mut found = Parsers::default();
        found.visit_body(&tree.body);
        let mut options = Options {
            parsers: found,
            all: Vec::new(),
        };
        options.visit_body(&tree.body);
        if options.parsers.has_defaults {
            options
                .all
                .iter_mut()
                .for_each(|one| one.declared.usual = None);
        }
        Some(Script {
            has_parts: options.parsers.has_parts,
            options: options.all,
        })
    })
}

/// Where the stack is large enough for a tree, which is also gone before this ends.
fn in_tree<T: Send + 'static>(
    text: String,
    look: impl FnOnce(&ModModule) -> Option<T> + Send + 'static,
) -> Option<T> {
    if text.len() > tree::LONGEST {
        return None;
    }
    let text = text.strip_prefix('\u{feff}').unwrap_or(&text);
    let text = text.replace("\r\n", "\n").replace('\r', "\n");
    guess::with_room(move || look(tree::parse(&text).ok()?.syntax()))?
}

fn parameter(one: &ast::ParameterWithDefault) -> Option<Declared> {
    let default = one.default.as_deref();
    let usual = default.and_then(literal);
    let (takes, kinds) = match one.parameter.annotation.as_deref() {
        Some(kind) => type_of(kind)?,
        None => (usual.as_ref()?.takes(), Vec::new()),
    };
    Some(Declared {
        name: one.parameter.name.to_string(),
        takes,
        kinds,
        usual: usual.map(|usual| usual.text),
        can_go_back: default.is_some(),
    })
}

/// A value that is written in the code as it is.
struct Literal {
    text: String,
    kind: &'static str,
}

impl Literal {
    fn takes(&self) -> Takes {
        match self.kind {
            "integer" => Takes::Whole,
            "float" => Takes::Number,
            "boolean" => Takes::Switch,
            _ => Takes::Text,
        }
    }
}

fn literal(expr: &Expr) -> Option<Literal> {
    let (text, kind) = match expr {
        Expr::StringLiteral(one) => (one.value.to_str().to_owned(), "text"),
        Expr::BooleanLiteral(one) => (one.value.to_string(), "boolean"),
        Expr::NumberLiteral(one) => match &one.value {
            ast::Number::Int(number) => (number.as_i64()?.to_string(), "integer"),
            ast::Number::Float(number) => (format!("{number:?}"), "float"),
            ast::Number::Complex { .. } => return None,
        },
        Expr::UnaryOp(one) if matches!(one.op, ast::UnaryOp::USub) => {
            let number =
                literal(&one.operand).filter(|one| matches!(one.kind, "integer" | "float"));
            let number = number.filter(|number| !number.text.starts_with('-'))?;
            (format!("-{}", number.text), number.kind)
        }
        _ => return None,
    };
    Some(Literal { text, kind })
}

/// What the type of a parameter lets one choose, and the kind of each text. Nothing for a type
/// that nobody can type in, such as a table.
fn type_of(kind: &Expr) -> Option<(Takes, Vec<&'static str>)> {
    let plain = |takes| Some((takes, Vec::new()));
    let named = |name: &str| match name {
        "int" => plain(Takes::Whole),
        "float" => plain(Takes::Number),
        "bool" => plain(Takes::Switch),
        "str" => plain(Takes::Text),
        _ => None,
    };
    match kind {
        Expr::Name(one) => named(one.id.as_str()),
        // Written as a text, which means the same.
        Expr::StringLiteral(one) => named(one.value.to_str().trim()),
        Expr::BinOp(one) if matches!(one.op, ast::Operator::BitOr) => {
            match (&*one.left, &*one.right) {
                (kind, Expr::NoneLiteral(_)) | (Expr::NoneLiteral(_), kind) => type_of(kind),
                _ => None,
            }
        }
        Expr::Subscript(one) => {
            let inside = match &*one.slice {
                Expr::Tuple(all) => &all.elts[..],
                other => std::slice::from_ref(other),
            };
            match last_name(&one.value)? {
                "Literal" => one_of(inside),
                "Annotated" | "Optional" => type_of(inside.first()?),
                "Union" => match inside {
                    [kind, Expr::NoneLiteral(_)] | [Expr::NoneLiteral(_), kind] => type_of(kind),
                    _ => None,
                },
                _ => None,
            }
        }
        _ => None,
    }
}

/// A choice between these. More than anybody can look through are a text like any other.
fn one_of(all: &[Expr]) -> Option<(Takes, Vec<&'static str>)> {
    let all = all
        .iter()
        .filter(|one| !matches!(one, Expr::NoneLiteral(_)));
    let all: Vec<Literal> = all.take(MOST + 1).map(literal).collect::<Option<_>>()?;
    if all.is_empty() || all.len() > MOST {
        return None;
    }
    let kinds = all.iter().map(|one| one.kind).collect();
    let texts = all.into_iter().map(|one| one.text).collect();
    Some((Takes::OneOf(texts), kinds))
}

/// `b` of both `b` and `a.b`.
fn last_name(expr: &Expr) -> Option<&str> {
    match expr {
        Expr::Name(one) => Some(one.id.as_str()),
        Expr::Attribute(one) => Some(one.attr.as_str()),
        _ => None,
    }
}

/// The names of everything that options can be added to.
#[derive(Default)]
struct Parsers {
    names: BTreeSet<String>,
    has_parts: bool,
    /// Whether the script gives options their values in another place too.
    has_defaults: bool,
}

impl<'a> Visitor<'a> for Parsers {
    fn visit_stmt(&mut self, statement: &'a Stmt) {
        if let Stmt::Assign(one) = statement
            && let [Expr::Name(name)] = &one.targets[..]
            && let Expr::Call(call) = &*one.value
        {
            let is_group = || match &*call.func {
                Expr::Attribute(of) => {
                    let is_ours = last_name(&of.value).is_some_and(|of| self.names.contains(of));
                    let adds = matches!(
                        of.attr.as_str(),
                        "add_argument_group" | "add_mutually_exclusive_group"
                    );
                    is_ours && adds
                }
                _ => false,
            };
            if last_name(&call.func) == Some("ArgumentParser") || is_group() {
                self.names.insert(name.id.to_string());
            }
        }
        visitor::walk_stmt(self, statement);
    }

    fn visit_expr(&mut self, expr: &'a Expr) {
        if let Expr::Call(call) = expr {
            let name = last_name(&call.func);
            // This one takes all words that are left, also those that look like options.
            let takes_rest = || {
                let mut all = call.arguments.keywords.iter();
                let nargs = all.find(|one| one.arg.as_ref().is_some_and(|arg| arg == "nargs"));
                nargs.is_some_and(|nargs| match &nargs.value {
                    Expr::StringLiteral(one) => one.value.to_str() == "...",
                    other => last_name(other) == Some("REMAINDER"),
                })
            };
            self.has_parts |=
                name == Some("add_subparsers") || name == Some("add_argument") && takes_rest();
            self.has_defaults |= name == Some("set_defaults");
        }
        visitor::walk_expr(self, expr);
    }
}

struct Options {
    parsers: Parsers,
    all: Vec<Choice>,
}

impl<'a> Visitor<'a> for Options {
    fn visit_expr(&mut self, expr: &'a Expr) {
        if let Expr::Call(call) = expr
            && let Expr::Attribute(of) = &*call.func
            && of.attr.as_str() == "add_argument"
            && last_name(&of.value).is_some_and(|of| self.parsers.names.contains(of))
            && self.all.len() < MOST
        {
            self.all.extend(option(&call.arguments));
        }
        visitor::walk_expr(self, expr);
    }
}

/// One `add_argument`. Nothing if it is no option, or one that takes more than one value.
fn option(arguments: &ast::Arguments) -> Option<Choice> {
    let words: Option<Vec<String>> = arguments
        .args
        .iter()
        .map(|word| match word {
            Expr::StringLiteral(one) => Some(one.value.to_str().to_owned()),
            _ => None,
        })
        .collect();
    let words = words?;
    let is_option = |word: &String| word.len() > 1 && word.starts_with('-');
    if words.is_empty() || !words.iter().all(is_option) {
        return None;
    }
    let named = |name: &str| {
        let mut all = arguments.keywords.iter();
        let one = all.find(|one| one.arg.as_ref().is_some_and(|arg| arg.as_str() == name));
        one.map(|one| &one.value)
    };
    // Something else can say more about it.
    if arguments.keywords.iter().any(|one| one.arg.is_none()) || named("nargs").is_some() {
        return None;
    }
    let long = words.iter().find(|word| word.starts_with("--"));
    let name = long.unwrap_or(&words[0]).clone();
    let default = named("default");
    let usual = default.and_then(literal);
    let action = match named("action") {
        None => "store",
        Some(Expr::StringLiteral(one)) => one.value.to_str(),
        Some(other) => last_name(other)?,
    };
    let flag = match action {
        "store" => None,
        "store_true" | "store_false" => Some((name.clone(), None)),
        "BooleanOptionalAction" => {
            let off = format!("--no-{}", name.strip_prefix("--")?);
            Some((name.clone(), Some(off)))
        }
        _ => return None,
    };
    let (takes, usual) = match (&flag, named("choices"), named("type")) {
        (Some((_, None)), ..) => {
            // Something else than usual, such as one that is on already.
            let is_plain = match default {
                None | Some(Expr::NoneLiteral(_)) => true,
                Some(Expr::BooleanLiteral(one)) => one.value == (action == "store_false"),
                Some(_) => false,
            };
            if !is_plain {
                return None;
            }
            (Takes::Switch, Some("false".to_owned()))
        }
        (Some(_), ..) => {
            let usual = usual.filter(|one| one.kind == "boolean");
            (Takes::Switch, usual.map(|one| one.text))
        }
        (None, Some(choices), _) => {
            let choices = match choices {
                Expr::List(all) => &all.elts,
                Expr::Tuple(all) => &all.elts,
                _ => return None,
            };
            (one_of(choices)?.0, usual.map(|one| one.text))
        }
        (None, None, kind) => {
            let takes = match kind {
                Some(Expr::Name(kind)) if kind.id.as_str() == "int" => Takes::Whole,
                Some(Expr::Name(kind)) if kind.id.as_str() == "float" => Takes::Number,
                _ => Takes::Text,
            };
            (takes, usual.map(|one| one.text))
        }
    };
    let is_needed = matches!(named("required"), Some(Expr::BooleanLiteral(one)) if one.value);
    let mut all = words;
    all.extend(flag.iter().filter_map(|(_, off)| off.clone()));
    Some(Choice {
        words: all,
        flag,
        declared: Declared {
            name,
            takes,
            kinds: Vec::new(),
            usual,
            can_go_back: !is_needed,
        },
    })
}
