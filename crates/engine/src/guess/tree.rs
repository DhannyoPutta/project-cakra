//! Reads the text of a Python file into a small tree of our own. Only this file,
//! `scratch/python.rs` and `knobs/python.rs` use Ruff's parser, because its makers may change
//! that at any time.
//!
//! A file can come from a stranger. The parser calls itself for everything that is nested,
//! and would end the whole program when the stack is full. So the pieces of the text are
//! counted first, which needs no nesting.

use std::rc::Rc;

use ruff_python_ast as ast;
use ruff_python_ast::ModModule;
use ruff_python_ast::token::TokenKind;
use ruff_python_parser::{Mode, ParseError, ParseErrorType, Parsed, lexer, parse_module};
use ruff_text_size::{Ranged, TextSize};

use super::Why;

/// Longer files are not read, in bytes. Nobody writes a step like that by hand.
pub(crate) const LONGEST: usize = 512 * 1024;
/// Python itself refuses more than 200 brackets inside each other, and 100 blocks. This
/// also counts what is nested without brackets, such as `not not x` or `a + b + c`.
pub(super) const DEEPEST: usize = 1_000;
const MOST_BLOCKS: usize = 100;

/// What a file consists of.
pub(super) type Body = Vec<Statement>;

pub(super) struct Statement {
    pub line: usize,
    pub does: Does,
}

pub(super) enum Does {
    Def(Rc<Function>),
    Class(Rc<Class>),
    Return(Option<Expr>),
    Delete(Vec<Expr>),
    Assign(Vec<Expr>, Expr),
    /// Such as `x += 1`.
    Change(Expr, Op, Expr),
    For(Box<For>),
    While(Box<While>),
    /// Each test with its lines, and the lines of `else`.
    If(Vec<(Expr, Body)>, Body),
    With(Vec<(Expr, Option<Expr>)>, Body),
    Match(Expr, Vec<Case>),
    Raise(Option<Expr>),
    Try(Box<Try>),
    Assert(Expr),
    /// Each module, and the name it gets.
    Import(Vec<(String, Option<String>)>),
    /// The module with its leading dots, and what is taken out of it.
    From(String, Vec<(String, Option<String>)>),
    /// Names that belong to the file or to the function around.
    Outer(Vec<String>),
    Expr(Expr),
    Break,
    Continue,
    Nothing,
}

pub(super) struct For {
    pub target: Expr,
    pub over: Expr,
    pub body: Body,
    pub after: Body,
}

pub(super) struct While {
    pub test: Expr,
    pub body: Body,
    pub after: Body,
}

pub(super) struct Try {
    pub body: Body,
    pub handlers: Vec<(Option<String>, Body)>,
    pub after: Body,
    pub last: Body,
}

pub(super) struct Case {
    /// The names that the pattern gives to parts.
    pub names: Vec<String>,
    /// The text, number or other value that it compares with, if it is only that.
    pub value: Option<Expr>,
    pub is_any: bool,
    pub guard: Option<Expr>,
    pub body: Body,
}

pub(super) struct Function {
    pub name: String,
    pub line: usize,
    pub decorators: Vec<Expr>,
    pub parameters: Vec<Parameter>,
    pub rest: Option<String>,
    pub named_rest: Option<String>,
    pub body: Body,
    /// It has a `yield` of its own.
    pub makes_items: bool,
}

pub(super) struct Parameter {
    pub name: String,
    pub line: usize,
    pub kind: Option<Expr>,
    pub default: Option<Expr>,
}

pub(super) struct Class {
    pub name: String,
    pub decorators: Vec<Expr>,
    pub bases: Vec<Expr>,
    /// The names that have a type, in their order.
    pub fields: Vec<String>,
    pub body: Body,
}

#[derive(Clone)]
pub(super) struct Expr {
    pub line: usize,
    pub is: Is,
}

#[derive(Clone)]
pub(super) enum Is {
    None,
    Bool(bool),
    Number(f64),
    Text(String),
    Bytes(usize),
    /// Text with values inside.
    Format(Vec<Expr>),
    Name(String),
    Of(Box<Expr>, String),
    At(Box<Expr>, Box<Expr>),
    Slice([Option<Box<Expr>>; 3]),
    Call(Box<Expr>, Vec<Argument>),
    Binary(Op, Box<Expr>, Box<Expr>),
    Not(Box<Expr>),
    Minus(Box<Expr>),
    /// `~`
    Invert(Box<Expr>),
    /// `and` or `or`.
    Any(Vec<Expr>),
    All(Vec<Expr>),
    Compare(Vec<Expr>, Vec<Comparison>),
    If(Box<Expr>, Box<Expr>, Box<Expr>),
    Lambda(Rc<Function>),
    List(Vec<Expr>),
    Tuple(Vec<Expr>),
    Set(Vec<Expr>),
    /// Without a key, all of another dict.
    Dict(Vec<(Option<Expr>, Expr)>),
    Comprehension(Makes, Box<Expr>, Option<Box<Expr>>, Vec<Each>),
    Await(Box<Expr>),
    Yield(Option<Box<Expr>>),
    YieldFrom(Box<Expr>),
    Named(String, Box<Expr>),
    Star(Box<Expr>),
}

#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Makes {
    List,
    Set,
    Dict,
    Items,
}

#[derive(Clone)]
pub(super) struct Each {
    pub target: Expr,
    pub over: Expr,
    pub tests: Vec<Expr>,
}

#[derive(Clone)]
pub(super) struct Argument {
    pub name: Option<String>,
    /// 1 for `*x`, 2 for `**x`.
    pub stars: u8,
    pub value: Expr,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Op {
    Add,
    Subtract,
    Multiply,
    /// `@`
    Matrix,
    Divide,
    Whole,
    Modulo,
    Power,
    Left,
    Right,
    Or,
    And,
    Xor,
}

#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub(super) enum Comparison {
    Same,
    NotSame,
    Less,
    LessOrSame,
    More,
    MoreOrSame,
    /// `is` and `is not`.
    Is,
    IsNot,
    In,
    NotIn,
}

/// Whether a function only puts a few names together: it has no loop, and calls nothing
/// but what looks at one value.
pub(super) fn is_short(function: &Function) -> bool {
    function.body.iter().all(|statement| {
        let mut is_short = matches!(
            statement.does,
            Does::Return(_) | Does::Expr(_) | Does::Assign(..) | Does::Nothing
        );
        walk(statement, &mut |expr| {
            is_short &= match &expr.is {
                Is::Call(called, _) => matches!(
                    &called.is,
                    Is::Name(name) if matches!(&name[..], "len" | "type" | "round" | "int" | "id")
                ),
                Is::Comprehension(..) | Is::Await(_) | Is::YieldFrom(_) => false,
                _ => true,
            };
        });
        is_short
    })
}

/// A file that was read.
pub(super) struct File {
    pub path: String,
    pub body: Body,
    lines: Vec<String>,
}

impl File {
    pub fn mentions(&self, words: &[&str]) -> bool {
        let mut lines = self.lines.iter();
        lines.any(|line| words.iter().any(|word| line.contains(word)))
    }

    /// Only its lines, for a file that has no tree.
    pub fn without_tree(path: &str, bytes: &[u8]) -> Self {
        let bytes = bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(bytes);
        let text = String::from_utf8_lossy(bytes);
        Self {
            path: path.to_owned(),
            body: Body::new(),
            lines: lines_of(&text.replace("\r\n", "\n").replace('\r', "\n")),
        }
    }

    /// A line as it was typed.
    pub fn line(&self, line: usize) -> &str {
        let line = line.checked_sub(1).and_then(|line| self.lines.get(line));
        line.map_or("", |line| line.trim())
    }

    pub fn indent(&self, line: usize) -> usize {
        let line = line.checked_sub(1).and_then(|line| self.lines.get(line));
        line.map_or(0, |line| {
            line.chars().take_while(|c| c.is_whitespace()).count()
        })
    }
}

/// The tree of a file, or why there is none, with the line if there is one.
pub(super) fn read(path: &str, bytes: &[u8]) -> Result<File, (Why, Option<usize>)> {
    if bytes.len() > LONGEST {
        return Err((Why::TooLong, None));
    }
    let bytes = bytes.strip_prefix(b"\xef\xbb\xbf").unwrap_or(bytes);
    let text = std::str::from_utf8(bytes).map_err(|_| (Why::NotText, None))?;
    if let Some(line) = other_encoding(text) {
        return Err((Why::NotText, Some(line)));
    }
    let text = text.replace("\r\n", "\n").replace('\r', "\n");
    let parsed = parse(&text)?;
    let body = Lines::new(&text).body(parsed.suite());
    Ok(File {
        path: path.to_owned(),
        body,
        lines: lines_of(&text),
    })
}

/// What the parser makes of a text in which every line ends as `\n`, or why it cannot, with
/// the line. This needs the stack of [`super::with_room`].
pub(crate) fn parse(text: &str) -> Result<Parsed<ModModule>, (Why, Option<usize>)> {
    let lines = Lines::new(text);
    // Nobody finds a mistake on the empty lines at the end.
    let last = TextSize::of(text.trim_end());
    let not_python = |error: ParseError| {
        let line = lines.of(error.location.start().min(last));
        (Why::NotPython(in_a_sentence(&error.error)), Some(line))
    };
    check_depth(text).map_err(|odd| match odd {
        Odd::Deep(at) => (Why::TooDeep, Some(lines.of(at))),
        // The parser knows why, and what comes before that place is not too deep for it.
        Odd::Broken(end) => {
            let end_at = end.to_usize();
            // Spaces that do not fit are only a mistake if something follows them.
            let next = text[end_at..].chars().next().map_or(0, char::len_utf8);
            match parse_module(&text[..end_at + next]) {
                Err(error) => not_python(error),
                Ok(_) => {
                    let reason = "its brackets do not fit together".to_owned();
                    (Why::NotPython(reason), Some(lines.of(end)))
                }
            }
        }
    })?;
    parse_module(text).map_err(not_python)
}

fn lines_of(text: &str) -> Vec<String> {
    text.lines().map(str::to_owned).collect()
}

/// What the parser says, for the middle of a sentence.
fn in_a_sentence(error: &ParseErrorType) -> String {
    let reason = error.to_string();
    let mut letters = reason.chars();
    match (letters.next(), letters.next()) {
        // Not for a word such as `IPython`.
        (Some(first), Some(second)) if !second.is_uppercase() => {
            first.to_lowercase().chain(reason.chars().skip(1)).collect()
        }
        _ => reason,
    }
}

/// The line that says that the file is not UTF-8. Python would then read other code than
/// what is seen here.
fn other_encoding(text: &str) -> Option<usize> {
    for (index, line) in text.lines().take(2).enumerate() {
        let Some(comment) = line.trim_start().strip_prefix('#') else {
            // Only a line without code lets the second one count.
            if !line.trim().is_empty() {
                return None;
            }
            continue;
        };
        let Some((_, name)) = comment.split_once("coding") else {
            continue;
        };
        let Some(name) = name.strip_prefix([':', '=']) else {
            continue;
        };
        let is_name = |c: char| c.is_alphanumeric() || "-_.".contains(c);
        let name = name.trim_start_matches([' ', '\t']);
        let name = name.split(|c| !is_name(c)).next().unwrap_or_default();
        let name = name.to_lowercase().replace('_', "-");
        let is_same = matches!(&name[..], "" | "utf-8" | "utf8" | "ascii" | "us-ascii");
        let is_same =
            is_same || name.starts_with("utf-8-") || text.is_ascii() && name.starts_with("latin-1");
        return (!is_same).then_some(index + 1);
    }
    None
}

/// What was opened and is not closed yet: a bracket, or the line itself.
struct Open {
    /// What closes it.
    end: TokenKind,
    /// The words in it that can have something nested behind a comma too, such as `lambda`.
    words: usize,
    /// All other pieces since the last comma.
    pieces: usize,
}

/// Why the parser does not get the whole text.
enum Odd {
    /// It is too deep from here on.
    Deep(TextSize),
    /// A bracket or a text does not end as it should, which is clear from here on.
    Broken(TextSize),
}

/// Counts how deep the tree can get. Every piece can be nested in the one before, so each
/// counts as if it were. A comma only takes back what cannot go on behind it. Brackets
/// that do not fit are no Python, and nobody knows what the parser would make of what
/// comes after them.
fn check_depth(text: &str) -> Result<(), Odd> {
    use TokenKind as T;
    let mut lexer = lexer::lex(text, Mode::Module);
    let open = |end| Open {
        end,
        words: 0,
        pieces: 0,
    };
    let mut blocks = 0_usize;
    let mut all = vec![open(T::Newline)];
    // Of all that are open, together.
    let mut sum = 0_usize;
    loop {
        let kind = lexer.next_token();
        let ends = match kind {
            T::Lpar => Some(T::Rpar),
            T::Lsqb => Some(T::Rsqb),
            T::Lbrace => Some(T::Rbrace),
            T::FStringStart => Some(T::FStringEnd),
            T::TStringStart => Some(T::TStringEnd),
            _ => None,
        };
        let broken = Err(Odd::Broken(lexer.current_range().end()));
        let Some(last) = all.last_mut() else {
            return broken;
        };
        match kind {
            T::EndOfFile if last.end == T::Newline => return Ok(()),
            T::Unknown | T::EndOfFile => return broken,
            T::Comment | T::NonLogicalNewline => {}
            T::Indent => blocks += 1,
            T::Dedent => blocks = blocks.saturating_sub(1),
            T::Newline | T::Semi if last.end != T::Newline => return broken,
            T::Newline => {
                *last = open(T::Newline);
                sum = 0;
            }
            T::Comma | T::Semi => {
                sum -= last.pieces;
                last.pieces = 0;
            }
            T::Rpar | T::Rsqb | T::Rbrace | T::FStringEnd | T::TStringEnd => {
                if last.end != kind {
                    return broken;
                }
                sum -= last.words + last.pieces;
                all.pop();
            }
            _ => {
                let is_word = kind.is_keyword()
                    && !matches!(
                        kind,
                        T::Not | T::And | T::Or | T::In | T::Is | T::None | T::True | T::False
                    );
                match is_word {
                    true => last.words += 1,
                    false => last.pieces += 1,
                }
                sum += 1;
                if let Some(end) = ends {
                    all.push(open(end));
                }
            }
        }
        if sum > DEEPEST || blocks > MOST_BLOCKS {
            return Err(Odd::Deep(lexer.current_range().start()));
        }
    }
}

/// Where each line begins.
struct Lines(Vec<usize>);

impl Lines {
    fn new(text: &str) -> Self {
        let starts = text.match_indices('\n').map(|(place, _)| place + 1);
        Self([0].into_iter().chain(starts).collect())
    }

    fn of(&self, place: TextSize) -> usize {
        let place = place.to_usize();
        self.0.partition_point(|start| *start <= place)
    }

    fn line(&self, of: &impl Ranged) -> usize {
        self.of(of.start())
    }

    fn body(&self, body: &[ast::Stmt]) -> Body {
        body.iter().map(|one| self.statement(one)).collect()
    }

    fn all(&self, all: &[ast::Expr]) -> Vec<Expr> {
        all.iter().map(|one| self.expr(one)).collect()
    }

    fn boxed(&self, expr: &ast::Expr) -> Box<Expr> {
        Box::new(self.expr(expr))
    }

    fn maybe(&self, expr: Option<&ast::Expr>) -> Option<Expr> {
        expr.map(|expr| self.expr(expr))
    }

    fn decorators(&self, all: &[ast::Decorator]) -> Vec<Expr> {
        all.iter().map(|one| self.expr(&one.expression)).collect()
    }

    fn statement(&self, statement: &ast::Stmt) -> Statement {
        use ast::Stmt as S;
        let names = |all: &[ast::Alias]| {
            let one = |alias: &ast::Alias| {
                let new = alias.asname.as_ref().map(ToString::to_string);
                (alias.name.to_string(), new)
            };
            all.iter().map(one).collect::<Vec<_>>()
        };
        let does = match statement {
            S::FunctionDef(def) => {
                let mut function = self.function(&def.parameters, self.body(&def.body));
                function.name = def.name.to_string();
                function.line = self.line(&def.name);
                function.decorators = self.decorators(&def.decorator_list);
                Does::Def(Rc::new(function))
            }
            S::ClassDef(class) => {
                let arguments = class.arguments.as_deref();
                let bases = arguments.map(|given| self.all(&given.args));
                Does::Class(Rc::new(Class {
                    name: class.name.to_string(),
                    decorators: self.decorators(&class.decorator_list),
                    bases: bases.unwrap_or_default(),
                    fields: {
                        let fields = class.body.iter().filter_map(|one| match one {
                            S::AnnAssign(one) => Some((&*one.target, &*one.annotation)),
                            _ => None,
                        });
                        let fields = fields.filter(|(_, kind)| !is_shared(kind));
                        let names = fields.filter_map(|(target, _)| target.as_name_expr());
                        names.map(|name| name.id.to_string()).collect()
                    },
                    body: self.body(&class.body),
                }))
            }
            S::Return(one) => Does::Return(self.maybe(one.value.as_deref())),
            S::Delete(one) => Does::Delete(self.all(&one.targets)),
            S::Assign(one) => Does::Assign(self.all(&one.targets), self.expr(&one.value)),
            S::AugAssign(one) => {
                Does::Change(self.expr(&one.target), op(one.op), self.expr(&one.value))
            }
            S::AnnAssign(one) => match &one.value {
                Some(value) => Does::Assign(vec![self.expr(&one.target)], self.expr(value)),
                None => Does::Nothing,
            },
            S::For(one) => Does::For(Box::new(For {
                target: self.expr(&one.target),
                over: self.expr(&one.iter),
                body: self.body(&one.body),
                after: self.body(&one.orelse),
            })),
            S::While(one) => Does::While(Box::new(While {
                test: self.expr(&one.test),
                body: self.body(&one.body),
                after: self.body(&one.orelse),
            })),
            S::If(one) => {
                let mut tests = vec![(self.expr(&one.test), self.body(&one.body))];
                let mut last = Vec::new();
                for clause in &one.elif_else_clauses {
                    let body = self.body(&clause.body);
                    match &clause.test {
                        Some(test) => tests.push((self.expr(test), body)),
                        None => last = body,
                    }
                }
                Does::If(tests, last)
            }
            S::With(one) => {
                let items = one.items.iter().map(|item| {
                    let name = self.maybe(item.optional_vars.as_deref());
                    (self.expr(&item.context_expr), name)
                });
                Does::With(items.collect(), self.body(&one.body))
            }
            S::Match(one) => {
                let cases = one.cases.iter().map(|case| self.case(case));
                Does::Match(self.expr(&one.subject), cases.collect())
            }
            S::Raise(one) => Does::Raise(self.maybe(one.exc.as_deref())),
            S::Try(one) => {
                let handlers = one.handlers.iter().map(|handler| {
                    let ast::ExceptHandler::ExceptHandler(handler) = handler;
                    let name = handler.name.as_ref().map(ToString::to_string);
                    (name, self.body(&handler.body))
                });
                Does::Try(Box::new(Try {
                    body: self.body(&one.body),
                    handlers: handlers.collect(),
                    after: self.body(&one.orelse),
                    last: self.body(&one.finalbody),
                }))
            }
            S::Assert(one) => Does::Assert(self.expr(&one.test)),
            S::Import(one) => Does::Import(names(&one.names)),
            S::ImportFrom(one) => {
                let dots = ".".repeat(one.level.min(20) as usize);
                let module = one.module.as_ref().map(ToString::to_string);
                Does::From(dots + &module.unwrap_or_default(), names(&one.names))
            }
            S::Global(one) => Does::Outer(one.names.iter().map(ToString::to_string).collect()),
            S::Nonlocal(one) => Does::Outer(one.names.iter().map(ToString::to_string).collect()),
            S::Expr(one) => Does::Expr(self.expr(&one.value)),
            S::Break(_) => Does::Break,
            S::Continue(_) => Does::Continue,
            S::Pass(_) | S::TypeAlias(_) | S::IpyEscapeCommand(_) => Does::Nothing,
        };
        Statement {
            line: self.line(statement),
            does,
        }
    }

    fn case(&self, case: &ast::MatchCase) -> Case {
        let mut names = Vec::new();
        names_in(&case.pattern, &mut names);
        let value = match &case.pattern {
            ast::Pattern::MatchValue(one) => Some(self.expr(&one.value)),
            _ => None,
        };
        let is_any = matches!(&case.pattern, ast::Pattern::MatchAs(one) if one.pattern.is_none());
        Case {
            names,
            value,
            is_any: is_any && case.guard.is_none(),
            guard: self.maybe(case.guard.as_deref()),
            body: self.body(&case.body),
        }
    }

    fn function(&self, parameters: &ast::Parameters, body: Body) -> Function {
        let one = |one: &ast::ParameterWithDefault| Parameter {
            name: one.parameter.name.to_string(),
            line: self.line(one),
            kind: self.maybe(one.parameter.annotation.as_deref()),
            default: self.maybe(one.default.as_deref()),
        };
        let named = parameters.posonlyargs.iter();
        let named = named.chain(&parameters.args).chain(&parameters.kwonlyargs);
        let name = |one: &Option<Box<ast::Parameter>>| one.as_ref().map(|one| one.name.to_string());
        Function {
            name: "lambda".to_owned(),
            line: self.line(parameters),
            decorators: Vec::new(),
            parameters: named.map(one).collect(),
            rest: name(&parameters.vararg),
            named_rest: name(&parameters.kwarg),
            makes_items: body.iter().any(makes_items),
            body,
        }
    }

    fn expr(&self, expr: &ast::Expr) -> Expr {
        use ast::Expr as E;
        let is = match expr {
            E::BoolOp(one) => match one.op {
                ast::BoolOp::And => Is::All(self.all(&one.values)),
                ast::BoolOp::Or => Is::Any(self.all(&one.values)),
            },
            E::Named(one) => match &*one.target {
                E::Name(name) => Is::Named(name.id.to_string(), self.boxed(&one.value)),
                _ => return self.expr(&one.value),
            },
            E::BinOp(one) => Is::Binary(op(one.op), self.boxed(&one.left), self.boxed(&one.right)),
            E::UnaryOp(one) => match one.op {
                ast::UnaryOp::Not => Is::Not(self.boxed(&one.operand)),
                ast::UnaryOp::USub => Is::Minus(self.boxed(&one.operand)),
                ast::UnaryOp::Invert => Is::Invert(self.boxed(&one.operand)),
                ast::UnaryOp::UAdd => return self.expr(&one.operand),
            },
            E::Lambda(one) => {
                let value = self.expr(&one.body);
                let line = value.line;
                let does = Does::Return(Some(value));
                let body = vec![Statement { line, does }];
                let none = ast::Parameters::default();
                let mut function = self.function(one.parameters.as_deref().unwrap_or(&none), body);
                function.line = line;
                Is::Lambda(Rc::new(function))
            }
            E::If(one) => Is::If(
                self.boxed(&one.test),
                self.boxed(&one.body),
                self.boxed(&one.orelse),
            ),
            E::Dict(one) => {
                let items = one.items.iter();
                let item =
                    |item: &ast::DictItem| (self.maybe(item.key.as_ref()), self.expr(&item.value));
                Is::Dict(items.map(item).collect())
            }
            E::Set(one) => Is::Set(self.all(&one.elts)),
            E::ListComp(one) => self.makes(Makes::List, &one.elt, None, &one.generators),
            E::SetComp(one) => self.makes(Makes::Set, &one.elt, None, &one.generators),
            E::Generator(one) => self.makes(Makes::Items, &one.elt, None, &one.generators),
            E::DictComp(one) => {
                let key = one.key.as_deref().unwrap_or(&one.value);
                self.makes(Makes::Dict, key, Some(&one.value), &one.generators)
            }
            E::Await(one) => Is::Await(self.boxed(&one.value)),
            E::Yield(one) => Is::Yield(one.value.as_deref().map(|value| self.boxed(value))),
            E::YieldFrom(one) => Is::YieldFrom(self.boxed(&one.value)),
            E::Compare(one) => {
                let signs = one.ops.iter().map(|sign| comparison(*sign)).collect();
                Is::Compare(self.all(&one.operands), signs)
            }
            E::Call(one) => {
                let given = one.arguments.args.iter().map(|value| match value {
                    E::Starred(star) => Argument {
                        name: None,
                        stars: 1,
                        value: self.expr(&star.value),
                    },
                    value => Argument {
                        name: None,
                        stars: 0,
                        value: self.expr(value),
                    },
                });
                let named = one.arguments.keywords.iter().map(|keyword| Argument {
                    name: keyword.arg.as_ref().map(ToString::to_string),
                    stars: if keyword.arg.is_none() { 2 } else { 0 },
                    value: self.expr(&keyword.value),
                });
                let given = given.chain(named).collect();
                Is::Call(self.boxed(&one.func), given)
            }
            E::FString(one) => self.format(&mut one.value.elements()),
            E::TString(one) => self.format(&mut one.value.elements()),
            E::StringLiteral(one) => Is::Text(one.value.to_str().to_owned()),
            E::BytesLiteral(one) => Is::Bytes(one.value.bytes().count()),
            E::NumberLiteral(one) => Is::Number(match &one.value {
                ast::Number::Int(int) => int.as_i64().map_or(1e19, |int| int as f64),
                ast::Number::Float(float) => *float,
                ast::Number::Complex { real, .. } => *real,
            }),
            E::BooleanLiteral(one) => Is::Bool(one.value),
            E::NoneLiteral(_) | E::EllipsisLiteral(_) | E::IpyEscapeCommand(_) => Is::None,
            E::Attribute(one) => Is::Of(self.boxed(&one.value), one.attr.to_string()),
            E::Subscript(one) => Is::At(self.boxed(&one.value), self.boxed(&one.slice)),
            E::Starred(one) => Is::Star(self.boxed(&one.value)),
            E::Name(one) => Is::Name(one.id.to_string()),
            E::List(one) => Is::List(self.all(&one.elts)),
            E::Tuple(one) => Is::Tuple(self.all(&one.elts)),
            E::Slice(one) => {
                let part = |part: &Option<Box<ast::Expr>>| part.as_ref().map(|one| self.boxed(one));
                Is::Slice([part(&one.lower), part(&one.upper), part(&one.step)])
            }
        };
        Expr {
            line: self.line(expr),
            is,
        }
    }

    fn makes(
        &self,
        makes: Makes,
        item: &ast::Expr,
        value: Option<&ast::Expr>,
        each: &[ast::Comprehension],
    ) -> Is {
        let each = each.iter().map(|each| Each {
            target: self.expr(&each.target),
            over: self.expr(&each.iter),
            tests: self.all(&each.ifs),
        });
        let value = value.map(|value| self.boxed(value));
        Is::Comprehension(makes, self.boxed(item), value, each.collect())
    }

    fn format(&self, parts: &mut dyn Iterator<Item = &ast::InterpolatedStringElement>) -> Is {
        let mut values = Vec::new();
        for part in parts {
            if let ast::InterpolatedStringElement::Interpolation(part) = part {
                values.push(self.expr(&part.expression));
                let mut inside = part.format_spec.iter().flat_map(|spec| &spec.elements);
                if let Is::Format(more) = self.format(&mut inside) {
                    values.extend(more);
                }
            }
        }
        Is::Format(values)
    }
}

/// Whether a function with this statement is one that gives items with `yield`. What is
/// inside another function belongs to that one.
fn makes_items(statement: &Statement) -> bool {
    let mut found = false;
    walk(statement, &mut |expr| {
        found |= matches!(expr.is, Is::Yield(_) | Is::YieldFrom(_));
    });
    found
}

/// Every expression that belongs to a statement and those inside it, without other
/// functions.
pub(super) fn walk<'a>(statement: &'a Statement, see: &mut dyn FnMut(&'a Expr)) {
    let lines = |body: &'a Body, see: &mut dyn FnMut(&'a Expr)| {
        body.iter().for_each(|one| walk(one, see));
    };
    match &statement.does {
        Does::Def(_)
        | Does::Class(_)
        | Does::Import(_)
        | Does::From(..)
        | Does::Outer(_)
        | Does::Break
        | Does::Continue
        | Does::Nothing => {}
        Does::Return(value) | Does::Raise(value) => value.iter().for_each(|one| inside(one, see)),
        Does::Delete(all) => all.iter().for_each(|one| inside(one, see)),
        Does::Assign(targets, value) => {
            targets
                .iter()
                .chain([value])
                .for_each(|one| inside(one, see));
        }
        Does::Change(target, _, value) => {
            inside(target, see);
            inside(value, see);
        }
        Does::For(one) => {
            inside(&one.target, see);
            inside(&one.over, see);
            lines(&one.body, see);
            lines(&one.after, see);
        }
        Does::While(one) => {
            inside(&one.test, see);
            lines(&one.body, see);
            lines(&one.after, see);
        }
        Does::If(tests, last) => {
            for (test, body) in tests {
                inside(test, see);
                lines(body, see);
            }
            lines(last, see);
        }
        Does::With(items, body) => {
            for (item, name) in items {
                inside(item, see);
                name.iter().for_each(|one| inside(one, see));
            }
            lines(body, see);
        }
        Does::Match(value, cases) => {
            inside(value, see);
            for case in cases {
                case.guard.iter().for_each(|one| inside(one, see));
                lines(&case.body, see);
            }
        }
        Does::Try(one) => {
            lines(&one.body, see);
            one.handlers.iter().for_each(|(_, body)| lines(body, see));
            lines(&one.after, see);
            lines(&one.last, see);
        }
        Does::Assert(value) | Does::Expr(value) => inside(value, see),
    }
}

/// An expression and all inside it.
pub(super) fn inside<'a>(expr: &'a Expr, see: &mut dyn FnMut(&'a Expr)) {
    see(expr);
    match &expr.is {
        Is::None
        | Is::Bool(_)
        | Is::Number(_)
        | Is::Text(_)
        | Is::Bytes(_)
        | Is::Name(_)
        | Is::Lambda(_) => {}
        Is::Format(all)
        | Is::Any(all)
        | Is::All(all)
        | Is::Compare(all, _)
        | Is::List(all)
        | Is::Tuple(all)
        | Is::Set(all) => all.iter().for_each(|one| inside(one, see)),
        Is::Of(one, _)
        | Is::Not(one)
        | Is::Minus(one)
        | Is::Invert(one)
        | Is::Await(one)
        | Is::YieldFrom(one)
        | Is::Named(_, one)
        | Is::Star(one) => inside(one, see),
        Is::Yield(one) => one.iter().for_each(|one| inside(one, see)),
        Is::At(one, other) | Is::Binary(_, one, other) => {
            inside(one, see);
            inside(other, see);
        }
        Is::Slice(parts) => parts.iter().flatten().for_each(|one| inside(one, see)),
        Is::Call(called, given) => {
            inside(called, see);
            given.iter().for_each(|one| inside(&one.value, see));
        }
        Is::If(test, yes, no) => [test, yes, no].iter().for_each(|one| inside(one, see)),
        Is::Dict(items) => {
            for (key, value) in items {
                key.iter().for_each(|one| inside(one, see));
                inside(value, see);
            }
        }
        Is::Comprehension(_, item, value, each) => {
            inside(item, see);
            value.iter().for_each(|one| inside(one, see));
            for each in each {
                inside(&each.target, see);
                inside(&each.over, see);
                each.tests.iter().for_each(|one| inside(one, see));
            }
        }
    }
}

fn names_in(pattern: &ast::Pattern, names: &mut Vec<String>) {
    use ast::Pattern as P;
    match pattern {
        P::MatchValue(_) | P::MatchSingleton(_) => {}
        P::MatchSequence(one) => one.patterns.iter().for_each(|one| names_in(one, names)),
        P::MatchMapping(one) => {
            for item in &one.items {
                match item {
                    ast::MappingPatternItem::KeyPatternPair { pattern, .. } => {
                        names_in(pattern, names);
                    }
                    ast::MappingPatternItem::Rest(name) => names.push(name.to_string()),
                }
            }
        }
        P::MatchClass(one) => {
            for item in &one.arguments.items {
                match item {
                    ast::PatternOrKeyword::Pattern(one) => names_in(one, names),
                    ast::PatternOrKeyword::Keyword(one) => names_in(&one.pattern, names),
                }
            }
        }
        P::MatchStar(one) => names.extend(one.name.as_ref().map(ToString::to_string)),
        P::MatchAs(one) => {
            names.extend(one.name.as_ref().map(ToString::to_string));
            one.pattern.iter().for_each(|one| names_in(one, names));
        }
        P::MatchOr(one) => one.patterns.iter().for_each(|one| names_in(one, names)),
    }
}

fn op(op: ast::Operator) -> Op {
    use ast::Operator as O;
    match op {
        O::Add => Op::Add,
        O::Sub => Op::Subtract,
        O::Mult => Op::Multiply,
        O::MatMult => Op::Matrix,
        O::Div => Op::Divide,
        O::Mod => Op::Modulo,
        O::Pow => Op::Power,
        O::LShift => Op::Left,
        O::RShift => Op::Right,
        O::BitOr => Op::Or,
        O::BitXor => Op::Xor,
        O::BitAnd => Op::And,
        O::FloorDiv => Op::Whole,
    }
}

fn comparison(sign: ast::CmpOp) -> Comparison {
    use ast::CmpOp as C;
    match sign {
        C::Eq => Comparison::Same,
        C::NotEq => Comparison::NotSame,
        C::Lt => Comparison::Less,
        C::LtE => Comparison::LessOrSame,
        C::Gt => Comparison::More,
        C::GtE => Comparison::MoreOrSame,
        C::Is => Comparison::Is,
        C::IsNot => Comparison::IsNot,
        C::In => Comparison::In,
        C::NotIn => Comparison::NotIn,
    }
}

/// `ClassVar`, `typing.ClassVar[int]`: that is no field of `dataclass`.
fn is_shared(kind: &ruff_python_ast::Expr) -> bool {
    use ruff_python_ast::Expr as X;
    match kind {
        X::Subscript(one) => is_shared(&one.value),
        X::Attribute(one) => &one.attr == "ClassVar",
        X::Name(one) => one.id.as_str() == "ClassVar",
        _ => false,
    }
}
