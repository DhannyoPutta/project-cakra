//! Estimates what the expressions of a query do to its rows: how many a filter
//! keeps, and how many different values something has.

use std::cell::RefCell;
use std::collections::{BTreeSet, HashMap};
use std::rc::Rc;
use std::sync::Arc;

use duckdb::Connection;
use serde::Deserialize;
use serde_json::Value;

use super::letters;
use super::look::{Looked, Stat};
use super::texts::{self, Look, Written, either, together, written};
use super::worker::quote;

/// Which part of the rows a filter keeps if nothing is known about it. DuckDB
/// takes the same.
const SOME: f64 = 0.2;
/// The same for `<` and `>`.
const THIRD: f64 = 1.0 / 3.0;

const DAY: f64 = 86_400.0;

/// How random a text looks if nothing is known about it.
pub(super) const SOME_NOISE: f64 = 0.5;
/// How random a number looks as a text, and how a date does.
const DIGITS: f64 = 0.8;
const DATES: f64 = 0.2;
/// What comes again and again within a text looks so many times less random.
const AGAIN: f64 = 3.0;
/// So many values of a table are enough to see what an expression makes of them, and so much
/// of each.
const TRIED: usize = 300;
const LETTERS: usize = 100;
/// More expressions than this in one query are not tried, because each takes a moment.
const MOST_TRIED: usize = 100;

/// One column of what comes out of an operation.
#[derive(Debug, Clone, Default)]
pub(super) struct Field {
    pub name: String,
    pub stat: Stat,
    /// The name was given to an expression. In `hour(d) AS d`, the second `d` is
    /// not the first one.
    pub is_new: bool,
    /// Whether it is a text for sure.
    pub is_text: bool,
}

/// Turns the texts of a plan into trees, with DuckDB's own parser.
pub(super) struct Words<'a> {
    duckdb: &'a Connection,
    /// Has some of the texts that filters are about.
    looked: Option<&'a Connection>,
    /// What the names after `AS` stand for. The plan shows only the names.
    named: HashMap<String, Rc<Value>>,
    known: RefCell<HashMap<String, Option<Rc<Value>>>>,
    /// What came out of expressions that were tried.
    tried: RefCell<HashMap<String, Option<Look>>>,
}

/// What DuckDB's parser makes of a query. Nothing of it runs.
pub(super) fn tree(duckdb: &Connection, sql: &str) -> Option<Value> {
    let json: String = duckdb
        .query_row(
            "SELECT json_serialize_sql(?::VARCHAR)::VARCHAR",
            [sql],
            |row| row.get(0),
        )
        .ok()?;
    let mut deserializer = serde_json::Deserializer::from_str(&json);
    deserializer.disable_recursion_limit();
    let tree = Value::deserialize(&mut deserializer).ok()?;
    (tree["error"] != true).then_some(tree)
}

impl<'a> Words<'a> {
    pub fn new(duckdb: &'a Connection, sql: &str) -> Self {
        let mut named = HashMap::new();
        if let Some(mut tree) = tree(duckdb, sql) {
            find_names(&mut tree, &mut named);
        }
        Self {
            duckdb,
            looked: None,
            named: named
                .into_iter()
                .map(|(name, tree)| (name, Rc::new(tree)))
                .collect(),
            known: RefCell::default(),
            tried: RefCell::default(),
        }
    }

    /// The same, with the DuckDB that has texts to try filters on.
    pub fn with(self, looked: &'a Connection) -> Self {
        Self {
            looked: Some(looked),
            ..self
        }
    }

    pub fn read(&self, text: &str) -> Option<Rc<Value>> {
        if let Some(known) = self.known.borrow().get(text) {
            return known.clone();
        }
        let sql = format!("SELECT {}", places_as_names(text));
        let found = tree(self.duckdb, &sql).map(|mut tree| {
            let expression = tree.pointer_mut("/statements/0/node/select_list/0");
            Rc::new(expression.map(Value::take).unwrap_or_default())
        });
        let mut known = self.known.borrow_mut();
        known.insert(text.to_owned(), found.clone());
        found
    }

    /// Seconds, for the text of a date or a time.
    fn seconds(&self, text: &str, kind: &str) -> Option<f64> {
        let sql = format!("SELECT epoch(TRY_CAST({} AS {kind}))::DOUBLE", quote(text));
        self.duckdb.query_row(&sql, [], |row| row.get(0)).ok()?
    }
}

/// Collects every `… AS name`. If a name is there twice, it says nothing.
fn find_names(value: &mut Value, named: &mut HashMap<String, Value>) {
    match value {
        Value::Array(items) => items.iter_mut().for_each(|item| find_names(item, named)),
        Value::Object(object) => {
            object
                .values_mut()
                .for_each(|value| find_names(value, named));
            let Some(Value::String(alias)) = object.get("alias") else {
                return;
            };
            if alias.is_empty() || !object.contains_key("class") {
                return;
            }
            let alias = alias.clone();
            let is_known = named.contains_key(&alias);
            let tree = if is_known { Value::Null } else { value.clone() };
            named.insert(alias, tree);
        }
        _ => {}
    }
}

/// `#1` is the second column of what comes in. DuckDB's parser would read it as
/// something else, so it becomes a name. In quotation marks it is a text or a
/// name already.
fn places_as_names(text: &str) -> String {
    let mut result = String::new();
    let mut quote = None;
    let mut rest = text;
    while let Some(next) = rest.chars().next() {
        let digits = match (next, quote) {
            ('#', None) => rest[1..].bytes().take_while(u8::is_ascii_digit).count(),
            _ => 0,
        };
        if digits > 0 {
            result += &format!("\"{}\"", &rest[..=digits]);
            rest = &rest[1 + digits..];
            continue;
        }
        match quote {
            None if next == '\'' || next == '"' => quote = Some(next),
            // Two of them in a text close it and open it again.
            Some(open) if open == next => quote = None,
            _ => {}
        }
        result.push(next);
        rest = &rest[next.len_utf8()..];
    }
    result
}

/// Finds a column by its name, or by its place such as `#1`.
pub(super) fn find(fields: &[Field], name: &str) -> Option<usize> {
    if let Some(place) = name.strip_prefix('#')
        && let Ok(place) = place.parse::<usize>()
    {
        return (place < fields.len()).then_some(place);
    }
    fields
        .iter()
        .position(|field| field.name.eq_ignore_ascii_case(name))
}

/// The names in a reference, such as `t` and `a` for `t.a`.
fn parts(tree: &Value) -> Vec<&str> {
    let names = tree["column_names"].as_array();
    names.map_or(Vec::new(), |names| {
        names.iter().filter_map(Value::as_str).collect()
    })
}

/// The column behind a reference. The plan leaves out which table it is from,
/// and a part of a struct counts as the whole.
pub(super) fn column(fields: &[Field], tree: &Value) -> Option<usize> {
    if tree["class"] != "COLUMN_REF" {
        return None;
    }
    let parts = parts(tree);
    let whole = find(fields, &parts.join("."));
    whole.or_else(|| parts.iter().find_map(|part| find(fields, part)))
}

/// Every column that an expression uses.
pub(super) fn uses(tree: &Value, tell: &mut dyn FnMut(&[&str])) {
    match tree {
        Value::Array(items) => items.iter().for_each(|item| uses(item, tell)),
        Value::Object(object) if object.get("class").is_some_and(|c| c == "COLUMN_REF") => {
            tell(&parts(tree));
        }
        Value::Object(object) => object.values().for_each(|value| uses(value, tell)),
        _ => {}
    }
}

pub(super) fn arguments(tree: &Value) -> Vec<&Value> {
    let arguments = tree["arguments"].as_array();
    arguments.map_or(Vec::new(), |arguments| {
        arguments.iter().map(|one| &one["expression"]).collect()
    })
}

fn children(tree: &Value) -> &[Value] {
    tree["children"].as_array().map_or(&[], Vec::as_slice)
}

fn text(tree: &Value) -> Option<&str> {
    match &tree["class"] {
        class if class == "CONSTANT" => tree["literal"]["text"].as_str(),
        class if class == "CAST" => text(&tree["child"]),
        _ => None,
    }
}

/// How many values there are between two points, as seconds. A few that are far
/// off, such as a wrong date, do not count.
fn span(points: &[f64]) -> f64 {
    match points.len() {
        0 | 1 => 0.0,
        // Of so few, none can be left out.
        few @ (2 | 3) => points[few - 1] - points[0],
        many => (points[many - 2] - points[1]) * (many - 1) as f64 / (many - 3) as f64,
    }
}

/// Which part of the rows is below a value, or not above it.
fn below(points: &[f64], value: f64, or_equal: bool) -> f64 {
    let steps = (points.len().max(2) - 1) as f64;
    let is_below = |point: &f64| match or_equal {
        true => *point <= value,
        false => *point < value,
    };
    let place = points.partition_point(is_below);
    match place {
        0 => 0.0,
        place if place == points.len() => 1.0,
        place => {
            let (one, next) = (points[place - 1], points[place]);
            let inside = if next > one {
                (value - one) / (next - one)
            } else {
                0.0
            };
            ((place - 1) as f64 + inside.clamp(0.0, 1.0)) / steps
        }
    }
}

/// How often a value of one column is below a value of another one.
pub(super) fn is_less(one: &[f64], other: &[f64]) -> f64 {
    let all = other.iter().map(|value| below(one, *value, true));
    all.sum::<f64>() / other.len().max(1) as f64
}

/// How many different values are left when `kept` of `rows` rows stay.
fn left(distinct: f64, rows: f64, kept: f64) -> f64 {
    if kept >= rows || distinct <= 1.0 || rows <= 0.0 {
        return distinct.min(kept.max(1.0));
    }
    let copies = (rows / distinct).max(1.0);
    let gone = (1.0 - kept / rows).max(0.0);
    (distinct * (1.0 - gone.powf(copies))).max(1.0)
}

/// The same columns with fewer rows.
pub(super) fn thin(fields: &[Field], rows: f64, kept: f64) -> Vec<Field> {
    let mut fields = fields.to_vec();
    for field in &mut fields {
        field.stat.distinct = field.stat.distinct.map(|all| left(all, rows, kept));
    }
    fields
}

/// How many different combinations several columns have.
pub(super) fn combined(all: impl Iterator<Item = Option<f64>>, rows: f64) -> Option<f64> {
    let all = all.collect::<Option<Vec<f64>>>()?;
    let most = all.iter().fold(1.0, |most, one| (most * one).min(1e300));
    if all.len() < 2 {
        return Some(most.min(rows.max(1.0)));
    }
    // Not all of them occur, if there are not many more rows.
    Some((most * -f64::exp_m1(-rows / most)).clamp(1.0, rows.max(1.0)))
}

/// What a filter asks of single columns, by their place.
pub(super) type Bounds = HashMap<usize, (f64, f64)>;

/// What a filter does.
pub(super) struct Kept {
    /// Which part of the rows it keeps.
    pub part: f64,
    /// What it says about the values of columns.
    pub bounds: Bounds,
    /// How many values it names, for columns.
    picked: HashMap<usize, f64>,
}

pub(super) struct Guess<'a> {
    pub words: &'a Words<'a>,
    pub fields: &'a [Field],
    pub rows: f64,
}

impl Words<'_> {
    /// Which part of all pairs have the same value in two columns, by counting
    /// how often the ones that were looked at meet. `None` if they cannot tell.
    pub fn meet(&self, one: &Stat, other: &Stat) -> Option<f64> {
        /// With fewer, it is chance.
        const ENOUGH: f64 = 30.0;
        if one.is_even || other.is_even {
            return None;
        }
        let (left, right) = (one.looked.as_ref()?, other.looked.as_ref()?);
        if !left.is_spread && !right.is_spread {
            return None;
        }
        let count = |looked: &Looked| {
            let Looked { table, column, .. } = looked;
            format!("SELECT {column} AS v, count(*)::DOUBLE AS n FROM {table} GROUP BY ALL")
        };
        let sql = format!(
            "WITH a AS ({}), b AS ({})
             SELECT (SELECT coalesce(sum(a.n * b.n), 0) FROM a JOIN b ON a.v = b.v),
                    (SELECT sum(n) FROM a) * (SELECT sum(n) FROM b)",
            count(left),
            count(right)
        );
        let answer = self
            .looked?
            .query_row(&sql, [], |row| Ok((row.get(0)?, row.get(1)?)));
        let (met, all): (f64, f64) = answer.ok()?;
        (met >= ENOUGH).then(|| met / all)
    }
}

/// Functions that a filter on texts can be made of. They are quick and only give
/// an answer.
const TEXT_FUNCTIONS: &[&str] = &[
    "lower",
    "upper",
    "trim",
    "length",
    "strlen",
    "contains",
    "prefix",
    "suffix",
    "starts_with",
    "ends_with",
    "regexp_matches",
];
const TEXT_SIGNS: &[&str] = &["~~", "!~~", "~~*", "!~~*", "^@"];

/// More functions that some values can be given to, to see how long the answers are.
const MORE_FUNCTIONS: &[&str] = &[
    "left",
    "right",
    "substr",
    "substring",
    "array_extract",
    "array_slice",
    "split_part",
    "regexp_extract",
    "json_extract",
    "json_extract_string",
    "json_value",
    "concat",
    "concat_ws",
    "nullif",
    "ifnull",
    "md5",
    "sha1",
    "sha256",
];
const MORE_SIGNS: &[&str] = &["->", "->>", "||", "+", "-", "*", "%"];
/// They can make a text many times as long, so one of them is enough, with a short text.
const LONGER: &[&str] = &["replace", "regexp_replace"];
const SHORT: usize = 100;

/// Writes an expression again that is safe to try on a few values.
struct Writer<'a> {
    fields: &'a [Field],
    /// Where those values are from, and the tables with them.
    origin: Option<&'a str>,
    tables: BTreeSet<&'a str>,
    column: Option<usize>,
    /// Filters are about a single column. Otherwise there can be several.
    is_filter: bool,
    is_longer: bool,
}

impl Writer<'_> {
    fn all(&mut self, trees: Vec<&Value>) -> Option<Vec<String>> {
        trees.into_iter().map(|tree| self.write(tree)).collect()
    }

    fn write(&mut self, tree: &Value) -> Option<String> {
        let kind = tree["type"].as_str()?;
        match tree["class"].as_str()? {
            "COLUMN_REF" => {
                let found = column(self.fields, tree)?;
                if self.is_filter && self.column.is_some_and(|other| other != found) {
                    return None;
                }
                let looked = self.fields[found].stat.looked.as_ref()?;
                if self.origin.is_some_and(|other| other != looked.origin) {
                    return None;
                }
                (self.column, self.origin) = (Some(found), Some(looked.origin.as_str()));
                self.tables.insert(&looked.table);
                Some(looked.column.clone())
            }
            "CONSTANT" => {
                let text = tree["literal"]["text"].as_str()?;
                match tree["literal"]["kind"].as_str()? {
                    "STRING" => Some(quote(text)),
                    "NULL_LITERAL" if !self.is_filter => Some("NULL".to_owned()),
                    _ => text.parse::<f64>().ok().map(|number| number.to_string()),
                }
            }
            "CAST" => {
                let kind = tree["type_expr"]["type_name"].as_str()?;
                let is_plain = ["VARCHAR", "BIGINT", "INTEGER"].contains(&kind);
                is_plain.then(|| self.write(&tree["child"]))?
            }
            "COMPARISON" => {
                let sign = match kind {
                    "COMPARE_EQUAL" => "=",
                    "COMPARE_NOTEQUAL" => "<>",
                    "COMPARE_LESSTHAN" => "<",
                    "COMPARE_GREATERTHAN" => ">",
                    "COMPARE_LESSTHANOREQUALTO" => "<=",
                    "COMPARE_GREATERTHANOREQUALTO" => ">=",
                    _ => return None,
                };
                let sides = self.all(vec![&tree["left"], &tree["right"]])?;
                Some(format!("({} {sign} {})", sides[0], sides[1]))
            }
            "CONJUNCTION" if !self.is_filter => {
                let sign = match kind {
                    "CONJUNCTION_AND" => " AND ",
                    _ => " OR ",
                };
                let sides = self.all(children(tree).iter().collect())?;
                Some(format!("({})", sides.join(sign)))
            }
            "CASE" if !self.is_filter => {
                let mut text = "CASE".to_owned();
                for check in tree["case_checks"].as_array()? {
                    let both = self.all(vec![&check["when_expr"], &check["then_expr"]])?;
                    text += &format!(" WHEN {} THEN {}", both[0], both[1]);
                }
                let last = self.all(vec![&tree["else_expr"]])?;
                Some(format!("({text} ELSE {} END)", last[0]))
            }
            "OPERATOR" if kind == "OPERATOR_COALESCE" && !self.is_filter => {
                let given = self.all(children(tree).iter().collect())?;
                Some(format!("coalesce({})", given.join(", ")))
            }
            "OPERATOR" if ["ARRAY_EXTRACT", "ARRAY_SLICE"].contains(&kind) && !self.is_filter => {
                let given = self.all(children(tree).iter().collect())?;
                Some(format!("{}({})", kind.to_lowercase(), given.join(", ")))
            }
            "OPERATOR" if kind.contains("IS_NULL") || kind.contains("IS_NOT_NULL") => {
                let one = self.all(children(tree).iter().collect())?;
                let not = if kind.contains("NOT") { "NOT " } else { "" };
                (!self.is_filter).then(|| format!("({} IS {not}NULL)", one[0]))
            }
            "OPERATOR" if kind == "COMPARE_IN" => {
                let (one, values) = children(tree).split_first()?;
                let one = self.all(vec![one])?;
                let values = self.all(values.iter().collect())?;
                Some(format!("({} IN ({}))", one[0], values.join(", ")))
            }
            "FUNCTION" => {
                let name = tree["function_name"].as_str()?;
                let given = arguments(tree);
                if LONGER.contains(&name) {
                    let is_short = given.get(2).and_then(|new| text(new))?.len() <= SHORT;
                    if self.is_filter || self.is_longer || !is_short {
                        return None;
                    }
                    self.is_longer = true;
                }
                let is_more = LONGER.contains(&name) || MORE_FUNCTIONS.contains(&name);
                let given = self.all(given)?;
                match &given[..] {
                    [one, other]
                        if TEXT_SIGNS.contains(&name)
                            || !self.is_filter && MORE_SIGNS.contains(&name) =>
                    {
                        Some(format!("({one} {name} {other})"))
                    }
                    _ if TEXT_FUNCTIONS.contains(&name) => {
                        Some(format!("{name}({})", given.join(", ")))
                    }
                    _ if is_more && !self.is_filter => {
                        Some(format!("\"{name}\"({})", given.join(", ")))
                    }
                    _ => None,
                }
            }
            _ => None,
        }
    }
}

impl Guess<'_> {
    fn writer(&self, is_filter: bool) -> Writer<'_> {
        Writer {
            fields: self.fields,
            origin: None,
            tables: BTreeSet::new(),
            column: None,
            is_filter,
            is_longer: false,
        }
    }

    /// What an expression makes of some values that were looked at. This says more than any
    /// rule about `split_part` or `CASE`, which can give a word or everything.
    fn tried_on_some(&self, tree: &Value) -> Option<Look> {
        let duckdb = self.words.looked?;
        let mut writer = self.writer(false);
        let expression = writer.write(tree)?;
        let sql = format!(
            "SELECT avg(coalesce(strlen(v), 0))::DOUBLE,
                    to_json(list(left(v, {LETTERS})) FILTER (v IS NOT NULL))::VARCHAR
             FROM (SELECT ({expression})::VARCHAR AS v FROM {all}
                   WHERE {one}.rowid % ((SELECT count(*) FROM {one}) // {TRIED} + 1) = 0)",
            all = Vec::from_iter(writer.tables.iter().copied()).join(" POSITIONAL JOIN "),
            one = writer.tables.first()?
        );
        if let Some(known) = self.words.tried.borrow().get(&sql) {
            return *known;
        }
        if self.words.tried.borrow().len() >= MOST_TRIED {
            return None;
        }
        let answer = duckdb.query_row(&sql, [], |row| {
            Ok((row.get::<_, Option<f64>>(0)?, row.get(1)?))
        });
        let look = answer.ok().and_then(|(bytes, texts): (_, Option<String>)| {
            let texts: Vec<String> = serde_json::from_str(&texts.unwrap_or("[]".into())).ok()?;
            let noise = letters::noise(texts.iter().map(|text| &text[..]));
            Some(Look {
                bytes: Some(bytes?),
                // Too short to look like anything.
                noise: noise.or(Some(0.0)),
                texts: None,
            })
        });
        self.words.tried.borrow_mut().insert(sql, look);
        look
    }

    /// Which part of the texts that were looked at gets through a filter. The
    /// filter is written again from its tree, and anything that is not known to
    /// be quick and harmless ends this.
    fn tried(&self, tree: &Value) -> Option<f64> {
        let duckdb = self.words.looked?;
        let mut writer = self.writer(true);
        let filter = writer.write(tree)?;
        let sql = format!(
            "SELECT avg(coalesce({filter}, false)::INTEGER), count(*)::DOUBLE FROM {}",
            writer.tables.first()?
        );
        let answer = duckdb.query_row(&sql, [], |row| Ok((row.get(0)?, row.get(1)?)));
        let (part, rows): (f64, f64) = answer.ok()?;
        // None of them does not mean none at all.
        Some(part.max(0.5 / rows.max(1.0)))
    }

    /// What is known about one item of a plan, such as a name, `#1` or an
    /// expression.
    pub fn item(&self, item: &str) -> Field {
        let Some(tree) = self.tree(item) else {
            let found = find(self.fields, item).map(|place| self.fields[place].clone());
            return found.unwrap_or_else(|| Field {
                name: item.to_owned(),
                is_new: true,
                ..Field::default()
            });
        };
        Field {
            name: item.to_owned(),
            stat: self.stat(&tree, 0),
            is_new: true,
            is_text: false,
        }
    }

    /// The expression behind an item. `None` if it is a column that is there.
    pub fn tree(&self, item: &str) -> Option<Rc<Value>> {
        let found = find(self.fields, item).map(|place| &self.fields[place]);
        let named = self.words.named.get(item).filter(|tree| !tree.is_null());
        match (found, named) {
            (Some(_), None) => None,
            (Some(field), Some(_)) if field.is_new || item.starts_with('#') => None,
            (_, Some(tree)) => Some(Rc::clone(tree)),
            (None, None) => self.words.read(item),
        }
    }

    /// What is known about an expression, and which column it is if it is one.
    pub fn side(&self, tree: &Value) -> (Stat, Option<usize>) {
        (self.stat(tree, 0), column(self.fields, tree))
    }

    /// The only column that an expression uses, such as `d` in `d + 5`.
    pub fn base(&self, tree: &Value) -> Option<usize> {
        let mut names = Vec::new();
        uses(tree, &mut |parts| {
            let found = parts.iter().find_map(|part| find(self.fields, part));
            names.push(find(self.fields, &parts.join(".")).or(found));
        });
        let first = names.first().copied().flatten()?;
        names
            .iter()
            .all(|name| *name == Some(first))
            .then_some(first)
    }

    fn stat(&self, tree: &Value, depth: usize) -> Stat {
        // Names can stand for each other.
        if depth > 100 {
            return Stat::default();
        }
        if let Some(place) = column(self.fields, tree) {
            return self.fields[place].stat.clone();
        }
        let of = |distinct: f64| Stat {
            distinct: Some(distinct),
            ..Stat::default()
        };
        if let Some(value) = self.constant(tree) {
            return Stat {
                points: Some(Arc::from([value, value])),
                empty: Some(0.0),
                ..of(1.0)
            };
        }
        match tree["class"].as_str().unwrap_or_default() {
            "COLUMN_REF" => match parts(tree)[..] {
                [name] => match self.words.named.get(name) {
                    Some(named) => self.stat(named, depth + 1),
                    None => Stat::default(),
                },
                _ => Stat::default(),
            },
            "CONSTANT" => Stat {
                bytes: text(tree).map(|text| text.len() as f64),
                noise: Some(0.0),
                ..of(1.0)
            },
            "CAST" => {
                let inner = self.stat(&tree["child"], depth + 1);
                let kind = tree["type_expr"]["type_name"].as_str().unwrap_or_default();
                match kind.to_uppercase().as_str() {
                    "DATE" => in_steps(&inner, DAY),
                    "VARCHAR" | "BLOB" | "JSON" => {
                        let digits = Look {
                            noise: Some(DIGITS),
                            ..Look::default()
                        };
                        let look = match inner.noise {
                            Some(_) => Look::of(&inner),
                            None => self.tried_or(tree, digits),
                        };
                        look.on(Stat {
                            points: None,
                            ..inner
                        })
                    }
                    // A text that becomes a number is no longer than others.
                    kind if inner.noise.is_some()
                        && !texts::holds_text(kind)
                        && !["LIST", "STRUCT", "MAP"].contains(&kind) =>
                    {
                        Look::default().on(inner)
                    }
                    _ => inner,
                }
            }
            "COLLATE" => self.stat(&tree["child"], depth + 1),
            "COMPARISON" | "CONJUNCTION" | "BETWEEN" => of(2.0),
            "OPERATOR" => {
                let all = children(tree).iter().map(|one| self.stat(one, depth + 1));
                let all: Vec<Stat> = all.collect();
                let looks = all.iter().map(Look::of);
                let look = match tree["type"].as_str().unwrap_or_default() {
                    "OPERATOR_COALESCE" => self.tried_or(tree, either(looks)),
                    "ARRAY_CONSTRUCTOR" => together(&looks.collect::<Vec<_>>()),
                    "OPERATOR_NOT" | "COMPARE_IN" | "COMPARE_NOT_IN" => return of(2.0),
                    kind if kind.ends_with("NULL") => return of(2.0),
                    // Such as `text[1:9]`.
                    _ => self.tried_or(tree, all.first().map(Look::of).unwrap_or_default()),
                };
                look.on(self.of_several(&all))
            }
            "CASE" => {
                let checks = tree["case_checks"].as_array();
                let answers = checks
                    .into_iter()
                    .flatten()
                    .map(|check| &check["then_expr"]);
                let answers = answers.chain([&tree["else_expr"]]);
                let answers = answers.map(|answer| self.stat(answer, depth + 1));
                let answers: Vec<Stat> = answers.collect();
                let sum = answers.iter().map(|answer| answer.distinct);
                let sum = sum.sum::<Option<f64>>();
                let look = self.tried_or(tree, either(answers.iter().map(Look::of)));
                look.on(Stat {
                    distinct: sum.map(|sum| sum.min(self.rows.max(1.0))),
                    ..Stat::default()
                })
            }
            "FUNCTION" => self.function(tree, depth),
            _ => Stat::default(),
        }
    }

    fn function(&self, tree: &Value, depth: usize) -> Stat {
        let name = tree["function_name"].as_str().unwrap_or_default();
        let arguments = arguments(tree);
        let first = arguments.first().map(|one| self.stat(one, depth + 1));
        let first = first.unwrap_or_default();
        let number = |place: usize| arguments.get(place).and_then(|one| self.constant(one));

        // `date_trunc('month', d)` and `date_part('hour', d)`.
        let is_cut = name == "date_trunc" || name == "datetrunc";
        if is_cut || name == "date_part" || name == "datepart" {
            let unit = arguments.first().and_then(|unit| text(unit));
            let unit = unit.unwrap_or_default().to_lowercase();
            let date = arguments.get(1).map(|one| self.stat(one, depth + 1));
            let date = date.unwrap_or_default();
            let found = match (is_cut, length(&unit)) {
                (true, Some(length)) => in_steps(&date, length),
                (true, None) => Stat::default(),
                (false, _) => part_of_date(&unit, &date),
            };
            // Such as `epoch`, which can be different for each row.
            return match found.distinct {
                Some(_) => found,
                None => self.of_several(&[first, date]),
            };
        }
        if arguments.len() == 1 {
            let part = part_of_date(name, &first);
            if part.distinct.is_some() {
                return part;
            }
        }
        match (name, number(0), number(1)) {
            ("+" | "-", None, Some(by)) => {
                let by = if name == "-" { -by } else { by };
                moved(first, |value| value + by)
            }
            ("+", Some(by), None) => moved(self.stat(arguments[1], depth + 1), |value| value + by),
            ("*", None, Some(by)) if by > 0.0 => moved(first, |value| value * by),
            ("/", None, Some(by)) if by > 0.0 => moved(first, |value| value / by),
            ("//", None, Some(by)) if by > 0.0 => {
                moved(in_steps(&first, by), |value| (value / by).floor())
            }
            // What is left over of 0.3 is not a whole number.
            ("%" | "mod", None, Some(by)) if is_whole(by) && first.is_whole() => Stat {
                distinct: first.distinct.map(|all| all.min(by.abs().max(1.0))),
                ..Stat::default()
            },
            ("floor" | "ceil" | "ceiling", ..) | ("round", _, None) if arguments.len() == 1 => {
                in_steps(&first, 1.0)
            }
            ("round", None, Some(digits)) => in_steps(&first, 10_f64.powf(-digits)),
            _ if name == "random" => Stat {
                distinct: Some(self.rows.max(1.0)),
                ..Stat::default()
            },
            _ if name == "uuid" || name == "gen_random_uuid" => Stat {
                distinct: Some(self.rows.max(1.0)),
                bytes: Some(36.0),
                noise: Some(1.0),
                ..Stat::default()
            },
            ("strftime", ..) if arguments.len() == 2 => {
                let format = |place: usize| text(arguments[place]).filter(|it| it.contains('%'));
                let other = self.stat(arguments[1], depth + 1);
                // DuckDB takes them in either order.
                let (format, date) = match (format(1), format(0)) {
                    (Some(format), _) => (Some(format), Some(&first)),
                    (None, Some(format)) => (Some(format), Some(&other)),
                    (None, None) => (None, None),
                };
                let step = format.and_then(finest);
                let stat = match date.zip(step) {
                    Some((date, step)) => in_steps(date, step),
                    None => self.of_several(&[first, other]),
                };
                Stat {
                    // `%Y` gives four letters, and most others two.
                    bytes: format.map(|format| (format.len() as f64 * 1.5).max(8.0)),
                    noise: Some(DATES),
                    points: None,
                    ..stat
                }
            }
            _ if arguments.is_empty() => Stat::default(),
            // Nearly every function gives the same for the same. Ones that give
            // true or false are not told apart, so this can be too much.
            _ => {
                // Looking at the first one again would double the work with each
                // `+` in `a + b + c`.
                let others = arguments.iter().skip(1);
                let others = others.map(|one| self.stat(one, depth + 1));
                let all: Vec<Stat> = std::iter::once(first).chain(others).collect();
                let looks: Vec<Look> = all.iter().map(Look::of).collect();
                let like = looks[0];
                let with = |bytes: Option<f64>, noise: Option<f64>| Look {
                    bytes,
                    noise,
                    texts: None,
                };
                let look = match written(name) {
                    Written::Code(longer, noise) => {
                        with(Some(longer(like.bytes.unwrap_or(8.0))), Some(noise))
                    }
                    Written::Piece => self.tried_or(tree, like),
                    Written::Cut(place) => {
                        let left = |bytes: f64| match number(place) {
                            // All but the last few, or the ones before.
                            Some(most) if most < 0.0 && place == 1 => (bytes + most).max(0.0),
                            Some(most) => bytes.min(most.abs()),
                            None => bytes,
                        };
                        with(like.bytes.map(left), like.noise)
                    }
                    Written::Repeated => {
                        let times = arguments.get(1).and_then(|one| self.about(one, depth));
                        let bytes = like.bytes.unwrap_or(8.0) * times.unwrap_or(1.0).max(0.0);
                        with(Some(bytes), like.noise.map(|noise| noise / AGAIN))
                    }
                    Written::Filled => {
                        let length = arguments.get(1).and_then(|one| self.about(one, depth));
                        let noise = like.noise.map(|noise| noise / AGAIN);
                        with(length.map(|all| all.max(0.0)).or(like.bytes), noise)
                    }
                    Written::Together => together(&looks),
                    Written::Either(from) => {
                        self.tried_or(tree, either(looks.into_iter().skip(from)))
                    }
                    Written::Words => like.words(),
                    Written::Like if texts::gives_number(self.words.duckdb, name) => {
                        Look::default()
                    }
                    Written::Like => like,
                };
                look.on(self.of_several(&all))
            }
        }
    }

    /// What came out of trying it, if it gives a text and that worked.
    fn tried_or(&self, tree: &Value, usual: Look) -> Look {
        let tried = usual.noise.and_then(|_| self.tried_on_some(tree));
        tried.unwrap_or(usual)
    }

    /// A number that is the same for all rows, or the middle of several.
    fn about(&self, tree: &Value, depth: usize) -> Option<f64> {
        self.constant(tree).or_else(|| {
            let points = self.stat(tree, depth + 1).points?;
            points.get(points.len() / 2).copied()
        })
    }

    /// Something made out of several others.
    fn of_several(&self, all: &[Stat]) -> Stat {
        // What is always the same changes nothing.
        let all = all.iter().map(|stat| stat.distinct);
        Stat {
            distinct: combined(all.filter(|one| *one != Some(1.0)), self.rows),
            ..Stat::default()
        }
    }

    /// A number that is written in the query. Dates count as seconds.
    fn constant(&self, tree: &Value) -> Option<f64> {
        match tree["class"].as_str()? {
            "CONSTANT" => {
                let literal = &tree["literal"];
                match literal["kind"].as_str()? {
                    "STRING" => self.words.seconds(literal["text"].as_str()?, "TIMESTAMP"),
                    "BOOLEAN" => Some(f64::from(literal["text"].as_str()? == "true")),
                    _ => literal["text"].as_str()?.parse().ok(),
                }
            }
            "CAST" => {
                let kind = tree["type_expr"]["type_name"].as_str().unwrap_or_default();
                let child = &tree["child"];
                let is_text = child["literal"]["kind"] == "STRING";
                match kind.to_uppercase().as_str() {
                    "INTERVAL" if is_text => self
                        .words
                        .seconds(child["literal"]["text"].as_str()?, "INTERVAL"),
                    "VARCHAR" => None,
                    "DATE" => self
                        .constant(child)
                        .map(|value| (value / DAY).floor() * DAY),
                    kind if is_text && !kind.starts_with("TIMESTAMP") => {
                        child["literal"]["text"].as_str()?.parse().ok()
                    }
                    _ => self.constant(child),
                }
            }
            "FUNCTION" => {
                let arguments = arguments(tree);
                let number = |place: usize| self.constant(arguments.get(place)?);
                match (tree["function_name"].as_str()?, arguments.len()) {
                    ("+", 2) => Some(number(0)? + number(1)?),
                    ("-", 2) => Some(number(0)? - number(1)?),
                    ("*", 2) => Some(number(0)? * number(1)?),
                    ("/", 2) => Some(number(0)? / number(1)?),
                    ("-", 1) => Some(-number(0)?),
                    (name, 1) => {
                        let unit = name.strip_prefix("to_")?;
                        Some(number(0)? * length(unit)?)
                    }
                    _ => None,
                }
            }
            _ => None,
        }
    }

    /// What several filters keep that all have to be true.
    pub fn filter<'t>(&self, texts: impl Iterator<Item = &'t str>) -> Kept {
        let mut kept = Kept {
            part: 1.0,
            bounds: HashMap::new(),
            picked: HashMap::new(),
        };
        for text in texts {
            match self.words.read(text) {
                Some(tree) => self.also(&tree, &mut kept),
                None => kept.part *= SOME,
            }
        }
        for (place, (low, high)) in &kept.bounds {
            if kept.picked.contains_key(place) {
                continue;
            }
            let stat = &self.fields[*place].stat;
            kept.part *= match &stat.points {
                Some(points) => {
                    let part = below(points, *high, true) - below(points, *low, false);
                    // One of the values, at least.
                    part.max(1.0 / self.rows.max(1.0))
                }
                None if low.is_finite() && high.is_finite() => THIRD * THIRD,
                None => THIRD,
            };
        }
        kept
    }

    /// Adds one more filter.
    fn also(&self, tree: &Value, kept: &mut Kept) {
        let kind = tree["type"].as_str().unwrap_or_default();
        match kind {
            "CONJUNCTION_AND" => {
                for child in children(tree) {
                    self.also(child, kept);
                }
                return;
            }
            "COMPARE_BETWEEN" => {
                let (low, high) = (self.constant(&tree["lower"]), self.constant(&tree["upper"]));
                if let (Some(place), Some(low), Some(high)) =
                    (column(self.fields, &tree["input"]), low, high)
                {
                    kept.within(place, low, high);
                    return;
                }
            }
            "COMPARE_IN" => {
                let (first, values) = children(tree).split_first().unwrap_or((tree, &[]));
                if let Some(place) = column(self.fields, first) {
                    let numbers = values.iter().map(|value| self.constant(value));
                    let numbers: Option<Vec<f64>> = numbers.collect();
                    let part = match &numbers {
                        Some(numbers) => numbers.iter().map(|n| self.equal(place, Some(*n))).sum(),
                        None => values.len() as f64 * self.equal(place, None),
                    };
                    let part = self.tried(tree).unwrap_or(part);
                    kept.pick(place, values.len() as f64, part, numbers.as_deref());
                    return;
                }
            }
            _ if kind.starts_with("COMPARE_") => {
                let (left, right) = (&tree["left"], &tree["right"]);
                // `5 < x` is `x > 5`.
                let sides = match (self.is_constant(left), self.is_constant(right)) {
                    (false, true) => Some((left, right, false)),
                    (true, false) => Some((right, left, true)),
                    _ => None,
                };
                if let Some((other, value, is_turned)) = sides
                    && let Some(place) = column(self.fields, other)
                {
                    let value = self.constant(value);
                    if kind == "COMPARE_EQUAL" {
                        let numbers = value.map(|value| [value]);
                        let usual = || self.equal(place, value);
                        let part = self.tried(tree).unwrap_or_else(usual);
                        kept.pick(place, 1.0, part, numbers.as_ref().map(<[f64; 1]>::as_slice));
                        return;
                    }
                    if let Some(value) = value {
                        let is_less = kind.starts_with("COMPARE_LESS");
                        if is_less || kind.starts_with("COMPARE_GREATER") {
                            match is_less != is_turned {
                                true => kept.within(place, f64::NEG_INFINITY, value),
                                false => kept.within(place, value, f64::INFINITY),
                            }
                            return;
                        }
                    }
                }
            }
            _ => {}
        }
        kept.part *= self.part(tree);
    }

    /// Whether the plan needs no row to know it.
    fn is_constant(&self, tree: &Value) -> bool {
        text(tree).is_some() || self.constant(tree).is_some()
    }

    /// How many rows have this value in this column.
    fn equal(&self, place: usize, value: Option<f64>) -> f64 {
        let stat = &self.fields[place].stat;
        let usual = 1.0 / stat.distinct.unwrap_or(1.0 / SOME).max(1.0);
        let Some((value, points)) = value.zip(stat.points.as_deref()) else {
            return usual;
        };
        if points.first().is_some_and(|low| value < *low)
            || points.last().is_some_and(|high| value > *high)
        {
            return 1.0 / self.rows.max(1.0);
        }
        // One that is there several times is common.
        let same = points.iter().filter(|point| **point == value).count();
        match same {
            0 | 1 => usual,
            many => (many as f64 / points.len() as f64).max(usual),
        }
    }

    /// Which part of the rows something is true for.
    fn part(&self, tree: &Value) -> f64 {
        let kind = tree["type"].as_str().unwrap_or_default();
        let alone = |tree: &Value| {
            let mut kept = Kept {
                part: 1.0,
                bounds: HashMap::new(),
                picked: HashMap::new(),
            };
            self.also(tree, &mut kept);
            self.close(kept)
        };
        let empty = |tree: &Value| self.stat(tree, 0).empty.unwrap_or(SOME);
        if let Some(part) = self.tried(tree) {
            return part;
        }
        match kind {
            "CONJUNCTION_AND" => alone(tree),
            "CONJUNCTION_OR" => {
                let parts = children(tree).iter().map(alone);
                1.0 - parts.map(|part| 1.0 - part).product::<f64>()
            }
            "OPERATOR_NOT" => 1.0 - children(tree).first().map_or(SOME, alone),
            "OPERATOR_IS_NULL" => children(tree).first().map_or(SOME, empty),
            "OPERATOR_IS_NOT_NULL" => 1.0 - children(tree).first().map_or(SOME, empty),
            "COMPARE_NOT_IN" => 1.0 - SOME,
            "COMPARE_EQUAL" | "COMPARE_NOT_DISTINCT_FROM" => self.same(tree),
            "COMPARE_NOTEQUAL" | "COMPARE_DISTINCT_FROM" => 1.0 - self.same(tree),
            "COMPARE_BETWEEN" => THIRD * THIRD,
            _ if kind.starts_with("COMPARE_LESS") || kind.starts_with("COMPARE_GREATER") => {
                let (left, right) = (&tree["left"], &tree["right"]);
                let is_less = kind.starts_with("COMPARE_LESS");
                let (points, value, is_less) = match self.constant(right) {
                    Some(value) => (self.stat(left, 0).points, Some(value), is_less),
                    None => (self.stat(right, 0).points, self.constant(left), !is_less),
                };
                match points.zip(value) {
                    Some((points, value)) if is_less => below(&points, value, true),
                    Some((points, value)) => 1.0 - below(&points, value, false),
                    None => THIRD,
                }
            }
            "COLUMN_REF" => 0.5,
            "VALUE_CONSTANT" => self.constant(tree).unwrap_or(1.0).clamp(0.0, 1.0),
            _ => SOME,
        }
    }

    /// How often two expressions are the same.
    fn same(&self, tree: &Value) -> f64 {
        let of = |side: &Value| self.stat(side, 0).distinct;
        let (left, right) = (of(&tree["left"]), of(&tree["right"]));
        match (left, right) {
            (None, None) => SOME,
            (left, right) => 1.0 / left.unwrap_or(1.0).max(right.unwrap_or(1.0)).max(1.0),
        }
    }

    /// The part that is kept, with what is asked of single columns.
    fn close(&self, kept: Kept) -> f64 {
        let bounds = kept.bounds.iter();
        let open = bounds.filter(|(place, _)| !kept.picked.contains_key(place));
        let parts = open.map(
            |(place, (low, high))| match &self.fields[*place].stat.points {
                Some(points) => below(points, *high, true) - below(points, *low, false),
                None => THIRD,
            },
        );
        (kept.part * parts.product::<f64>()).clamp(0.0, 1.0)
    }

    /// The columns behind a filter.
    pub fn after(&self, kept: &Kept, rows: f64) -> Vec<Field> {
        let mut fields = thin(self.fields, self.rows, rows);
        for (place, (low, high)) in &kept.bounds {
            let stat = &mut fields[*place].stat;
            let Some(points) = self.fields[*place].stat.points.as_deref() else {
                continue;
            };
            let inside = points.iter().copied();
            let mut inside: Vec<f64> = inside.filter(|p| p >= low && p <= high).collect();
            if inside.len() < 2 {
                let first = low.max(points.first().copied().unwrap_or(*low));
                let last = high.min(points.last().copied().unwrap_or(*high));
                inside = vec![first, last.max(first)];
            }
            let part = below(points, *high, true) - below(points, *low, false);
            let all = self.fields[*place].stat.distinct;
            stat.distinct = all.map(|all| (all * part).ceil().clamp(1.0, rows.max(1.0)));
            stat.points = Some(Arc::from(inside));
        }
        for (place, values) in &kept.picked {
            let stat = &mut fields[*place].stat;
            stat.distinct = Some(stat.distinct.map_or(*values, |all| all.min(*values)));
        }
        fields
    }
}

impl Kept {
    fn within(&mut self, place: usize, low: f64, high: f64) {
        let old = self.bounds.get(&place).copied();
        let (from, to) = old.unwrap_or((f64::NEG_INFINITY, f64::INFINITY));
        self.bounds.insert(place, (from.max(low), to.min(high)));
    }

    /// Only these values stay.
    fn pick(&mut self, place: usize, values: f64, part: f64, numbers: Option<&[f64]>) {
        if self.picked.insert(place, values).is_none() {
            self.part *= part.min(1.0);
        }
        if let Some(numbers) = numbers {
            let low = numbers.iter().copied().fold(f64::INFINITY, f64::min);
            let high = numbers.iter().copied().fold(f64::NEG_INFINITY, f64::max);
            self.within(place, low, high);
        }
    }
}

/// The smallest step that a format for dates shows, in seconds. `None` if there is anything
/// in it that is not known.
fn finest(format: &str) -> Option<f64> {
    let mut least = f64::INFINITY;
    let mut rest = format;
    while let Some((_, after)) = rest.split_once('%') {
        let after = after.strip_prefix('-').unwrap_or(after);
        let letter = after.chars().next()?;
        rest = &after[letter.len_utf8()..];
        least = least.min(match letter {
            'n' => 1e-9,
            'f' => 1e-6,
            'g' => 1e-3,
            'S' | 'c' | 'X' | 'T' | 's' => 1.0,
            'M' => 60.0,
            'H' | 'I' | 'p' => 3_600.0,
            'd' | 'j' | 'x' | 'a' | 'A' | 'u' | 'w' => DAY,
            'U' | 'W' | 'V' => 7.0 * DAY,
            'm' | 'b' | 'B' | 'h' => 30.44 * DAY,
            'y' | 'Y' | 'G' => 365.25 * DAY,
            _ => return None,
        });
    }
    least.is_finite().then_some(least)
}

fn is_whole(number: f64) -> bool {
    number.fract() == 0.0
}

/// The length of a unit of time in seconds, on average.
fn length(unit: &str) -> Option<f64> {
    Some(match unit.trim_end_matches('s') {
        "second" => 1.0,
        "minute" => 60.0,
        "hour" => 3_600.0,
        "day" => DAY,
        "week" => 7.0 * DAY,
        "month" => 30.44 * DAY,
        "quarter" => 91.31 * DAY,
        "year" => 365.25 * DAY,
        "decade" => 3_652.5 * DAY,
        _ => return None,
    })
}

/// `hour(d)` and the like: what comes around again.
fn part_of_date(unit: &str, date: &Stat) -> Stat {
    // How many there are, and after which time they come around.
    let (most, step) = match unit {
        "second" => (60.0, 1.0),
        "minute" => (60.0, 60.0),
        "hour" => (24.0, 3_600.0),
        "dayofweek" | "isodow" | "weekday" | "dow" | "dayname" => (7.0, DAY),
        "day" | "dayofmonth" => (31.0, DAY),
        "dayofyear" | "doy" => (366.0, DAY),
        "week" | "weekofyear" => (53.0, 7.0 * DAY),
        "month" | "monthname" => (12.0, 30.44 * DAY),
        "quarter" => (4.0, 91.31 * DAY),
        "year" | "isoyear" => (f64::INFINITY, 365.25 * DAY),
        _ => return Stat::default(),
    };
    let steps = in_steps(date, step).distinct.unwrap_or(f64::INFINITY);
    let distinct = f64::min(most, steps);
    Stat {
        // A query for one year is far more usual than one for a century.
        distinct: Some(if distinct.is_finite() { distinct } else { 10.0 }),
        points: (unit != "year").then(|| Arc::from([0.0, most])),
        empty: date.empty,
        ..Stat::default()
    }
}

/// The same values, cut down to multiples of something.
fn in_steps(stat: &Stat, step: f64) -> Stat {
    let steps = stat
        .points
        .as_deref()
        .map(|points| span(points) / step + 1.0);
    let distinct = match (stat.distinct, steps) {
        (Some(all), Some(steps)) => Some(all.min(steps.max(1.0))),
        (known, _) => known,
    };
    Stat {
        distinct,
        looked: None,
        ..stat.clone()
    }
}

/// The same values, each changed in a way that keeps their order.
fn moved(stat: Stat, change: impl Fn(f64) -> f64) -> Stat {
    Stat {
        points: stat
            .points
            .as_deref()
            .map(|points| points.iter().map(|p| change(*p)).collect()),
        // Those are the values from before.
        looked: None,
        ..stat
    }
}

impl Stat {
    /// Whether nothing speaks against whole numbers.
    fn is_whole(&self) -> bool {
        let mut points = self.points.as_deref().unwrap_or_default().iter();
        points.all(|point| is_whole(*point))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// 10,000 rows. `n` goes from 0 to 999, `d` over the year 2025, `kind` has
    /// three values, and nine of ten rows have a 1 in `skew`.
    fn fields() -> Vec<Field> {
        let evenly = |from: f64, to: f64| {
            (0..=32)
                .map(|step| from + (to - from) * f64::from(step) / 32.0)
                .collect()
        };
        let field = |name: &str, distinct: f64, points: Option<Arc<[f64]>>, empty: f64| Field {
            name: name.to_owned(),
            stat: Stat {
                distinct: Some(distinct),
                points,
                empty: Some(empty),
                ..Stat::default()
            },
            is_new: false,
            is_text: false,
        };
        let year = 1_735_689_600.0;
        let whole = (0..=32).map(|step| (999.0 * f64::from(step) / 32.0).round());
        let skew = (0..=32).map(|step| if step < 30 { 1.0 } else { f64::from(step) });
        vec![
            field("n", 1_000.0, Some(whole.collect()), 0.0),
            field("d", 10_000.0, Some(evenly(year, year + 365.0 * DAY)), 0.0),
            field("kind", 3.0, None, 0.25),
            field("skew", 100.0, Some(skew.collect()), 0.0),
            field("share", 5_000.0, Some(evenly(0.0, 0.9)), 0.0),
        ]
    }

    fn close(guessed: f64, right: f64) -> bool {
        (guessed - right).abs() <= right * 0.1 + 1e-3
    }

    #[test]
    fn filters_keep_about_the_right_part() {
        let duckdb = super::super::worker::open().expect("open");
        let fields = fields();
        let words = Words::new(&duckdb, "SELECT 1");
        let guess = Guess {
            words: &words,
            fields: &fields,
            rows: 1e4,
        };
        for (filter, right) in [
            ("n < 100", 0.1),
            ("100 > n", 0.1),
            ("n >= 900", 0.1),
            ("n BETWEEN 100 AND 299", 0.2),
            ("(n >= 100) AND (n < 300)", 0.2),
            ("n = 5", 0.001),
            ("n > 5000", 0.0),
            ("skew = 1", 0.9),
            ("kind = 'a'", 0.333),
            ("kind IN ('a', 'b')", 0.667),
            ("kind <> 'a'", 0.667),
            ("(n < 100) OR (n >= 900)", 0.19),
            ("NOT (n < 100)", 0.9),
            ("kind IS NULL", 0.25),
            ("d >= '2025-07-02'::DATE", 0.5),
            (
                "d < ('2025-01-01'::DATE + to_months(CAST(3 AS INTEGER)))",
                0.25,
            ),
            (
                "d < (CAST('2025-01-01' AS DATE) + '3 months'::INTERVAL)",
                0.25,
            ),
            ("hour(d) = 5", 0.042),
        ] {
            let kept = guess.filter([filter].into_iter());
            assert!(close(kept.part, right), "{filter}: {}", kept.part);
        }
    }

    #[test]
    fn different_values_follow_from_the_expression() {
        let duckdb = super::super::worker::open().expect("open");
        let fields = fields();
        let sql = "SELECT date_trunc('month', t.d) AS month, hour(d) AS h, month AS again,
                          n // 100 AS n FROM t";
        let words = Words::new(&duckdb, sql);
        let guess = Guess {
            words: &words,
            fields: &fields,
            rows: 1e4,
        };
        for (item, right) in [
            ("#0", 1_000.0),
            ("month", 13.0),
            ("h", 24.0),
            ("again", 13.0),
            // Not the column that was there before.
            ("n", 10.0),
            ("CAST(d AS DATE)", 366.0),
            ("dayofweek(d)", 7.0),
            ("(n % 7)", 7.0),
            ("(\"#0\" // 10)", 100.0),
            ("(n > 5)", 2.0),
            (
                "CASE WHEN n > 5 THEN 'a' WHEN n > 3 THEN 'b' ELSE 'c' END",
                3.0,
            ),
            ("lower(kind)", 3.0),
            ("concat(kind, n)", 2_890.0),
            ("'x'", 1.0),
            ("strftime(d, '%Y-%m')", 13.0),
            ("strftime(d, 'on %-d.%-m.')", 366.0),
            ("strftime(d, '%H:%M')", 10_000.0),
            // DuckDB takes them in either order.
            ("strftime('%Y-%m', d)", 13.0),
            ("strftime('%c', d)", 10_000.0),
            // Whatever is not known to make fewer does not.
            ("strftime(d, kind)", 8_504.0),
            ("strftime(d, '%Y %?')", 10_000.0),
            ("strftime(d, 'on %%d')", 10_000.0),
            ("date_part('epoch', d)", 10_000.0),
            ("date_trunc('milliseconds', d)", 10_000.0),
            ("array_slice(n, 1, 2)", 1_000.0),
            ("n[1:2]", 1_000.0),
            ("[n]", 1_000.0),
            ("TRY(n)", 1_000.0),
            ("(share % 1)", 5_000.0),
            ("(n % 0.5)", 1_000.0),
        ] {
            let guessed = guess.item(item).stat.distinct.expect(item);
            assert!(close(guessed, right), "{item}: {guessed}");
        }
        assert!(guess.item("something").stat.distinct.is_none());
    }

    /// 10,000 rows in one second, so the parts of it make the difference.
    #[test]
    fn a_format_can_show_parts_of_a_second() {
        let duckdb = super::super::worker::open().expect("open");
        let mut fields = fields();
        let second = [1_735_689_600.0, 1_735_689_600.5, 1_735_689_601.0];
        fields[1].stat.points = Some(Arc::from(second));
        let words = Words::new(&duckdb, "SELECT 1");
        let guess = Guess {
            words: &words,
            fields: &fields,
            rows: 1e4,
        };
        for (item, right) in [
            ("strftime(d, '%S')", 2.0),
            ("strftime(d, '%S.%g')", 1_001.0),
            ("strftime('%S.%f', d)", 10_000.0),
            ("strftime(d, '%n')", 10_000.0),
        ] {
            let guessed = guess.item(item).stat.distinct.expect(item);
            assert!(close(guessed, right), "{item}: {guessed}");
        }
    }

    /// Saving takes far longer for texts that look random.
    #[test]
    fn it_knows_how_long_and_how_random_a_new_text_is() {
        let duckdb = super::super::worker::open().expect("open");
        let mut fields = fields();
        fields[2].stat.bytes = Some(100.0);
        fields[2].stat.noise = Some(0.1);
        let words = Words::new(&duckdb, "SELECT 1");
        let guess = Guess {
            words: &words,
            fields: &fields,
            rows: 1e4,
        };
        for (item, bytes, noise) in [
            ("lower(kind)", 100.0, 0.1),
            ("sha256(kind)", 64.0, 1.0),
            ("\"left\"(kind, 5)", 5.0, 0.1),
            ("substr(kind, 3, 7)", 7.0, 0.1),
            ("(kind || md5(kind))", 132.0, 0.32),
            ("CAST(kind AS VARCHAR)", 100.0, 0.1),
            ("CAST(uuid() AS VARCHAR)", 36.0, 1.0),
            // All but the last five.
            ("\"left\"(kind, -5)", 95.0, 0.1),
            ("\"right\"(kind, -200)", 0.0, 0.1),
            ("substr(kind, 9, -8)", 8.0, 0.1),
            // Nobody knows how much of it, so it can be everything.
            ("split_part(kind, '/', 2)", 100.0, 0.1),
            ("(kind ->> 'name')", 100.0, 0.1),
            ("COALESCE(kind, '')", 100.0, 0.1),
            ("CASE WHEN n > 5 THEN sha256(kind) ELSE '' END", 64.0, 1.0),
            ("if((n > 5), '', kind)", 100.0, 0.1),
            ("struct_pack(a := kind, b := sha256(kind))", 164.0, 0.45),
            ("list_value(kind, kind)", 200.0, 0.1),
            ("repeat(kind, 7)", 700.0, 0.033),
            ("rpad(kind, 900, 'x')", 900.0, 0.033),
        ] {
            let stat = guess.item(item).stat;
            let (long, random) = (stat.bytes.expect(item), stat.noise.expect(item));
            assert!(close(long, bytes), "{item}: {long}");
            assert!(close(random, noise), "{item}: {random}");
        }
    }

    /// `length(body)` is no longer than any other number, however long `body` is.
    #[test]
    fn a_number_made_from_a_text_is_no_text() {
        let duckdb = super::super::worker::open().expect("open");
        let mut fields = fields();
        fields[2].stat.bytes = Some(5_000.0);
        fields[2].stat.noise = Some(0.1);
        let words = Words::new(&duckdb, "SELECT 1");
        let guess = Guess {
            words: &words,
            fields: &fields,
            rows: 1e4,
        };
        for item in [
            "length(kind)",
            "CAST(length(kind) AS VARCHAR)",
            "concat(instr(kind, 'a'), ' letters')",
            "CAST(json_array_length(kind) AS VARCHAR)",
            "CAST(CAST(kind AS INTEGER) AS VARCHAR)",
        ] {
            let bytes = guess.item(item).stat.bytes.unwrap_or(8.0);
            assert!(bytes <= 20.0, "{item}: {bytes}");
        }
    }

    #[test]
    fn a_name_that_stands_for_itself_ends() {
        let duckdb = super::super::worker::open().expect("open");
        let words = Words::new(&duckdb, "SELECT a + 1 AS b, b + 1 AS a");
        let guess = Guess {
            words: &words,
            fields: &[],
            rows: 1.0,
        };
        assert!(guess.item("a").stat.distinct.is_none());
    }
}
