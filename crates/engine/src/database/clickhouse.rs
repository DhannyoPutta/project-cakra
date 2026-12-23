//! ClickHouse, over HTTP. The result of a step comes back as a Parquet file.
//!
//! The SQL of a step always goes inside `SELECT * FROM ( ... )`, and every
//! request says `readonly=1`. Both are needed: some commands that send data to
//! another server also work with `readonly=1`, but not inside the brackets.

mod http;
mod text;
mod trouble;

#[cfg(test)]
mod tests;

use std::collections::{BTreeMap, HashSet};
use std::fs::{self, File};
use std::io::Write;
use std::path::Path;
use std::sync::atomic::AtomicBool;
use std::time::{Duration, Instant};

use serde::Deserialize;

use self::http::{Lost, Reply, Server};
use self::text::{Kind, Token};
use self::trouble::Place;
use super::limits::{size_in_words, time_in_words};
use super::{About, Amount, Answer, Database, Form, Limits, Login, Text};
use crate::run::Failure;

/// The server gets this much longer than the limit, so that it is the one that
/// stops the query and says so.
const PATIENCE: Duration = Duration::from_secs(5);
/// A look at the server should not take longer than this.
const LOOK: Duration = Duration::from_secs(20);
/// Enough for every answer that is not the result of a step.
const SHORT: usize = 4 * 1024 * 1024;

/// What a server does when a limit is reached. With `break` it would give back
/// a wrong answer without any error, and an administrator can make that usual.
const OVERFLOW: &[&str] = &[
    "distinct_overflow_mode",
    "group_by_overflow_mode",
    "join_overflow_mode",
    "read_overflow_mode",
    "read_overflow_mode_leaf",
    "result_overflow_mode",
    "set_overflow_mode",
    "sort_overflow_mode",
    "timeout_overflow_mode",
    "transfer_overflow_mode",
];

/// Types that older servers write as plain numbers, without a word about it, and
/// the settings that decide. The last part converts them on a server without
/// the setting. The one for `Date` came later than the change itself, which was
/// together with `DateTime`.
const AS_NUMBERS: &[(&[&str], &str, &str)] = &[
    (
        &["Enum8", "Enum16"],
        "output_format_parquet_enum_as_byte_array",
        "toString(%)",
    ),
    (
        &["DateTime"],
        "output_format_parquet_datetime_as_uint32",
        "toDateTime64(%, 0)",
    ),
    (
        &["Date"],
        "output_format_parquet_datetime_as_uint32",
        "toDate32(%)",
    ),
];
const WANTED: &[(&str, &str)] = &[
    ("output_format_parquet_enum_as_byte_array", "1"),
    ("output_format_parquet_datetime_as_uint32", "0"),
    ("output_format_parquet_date_as_uint16", "0"),
];

pub(super) fn read(sql: &str) -> Result<Text, Failure> {
    text::read(sql)
}

pub(super) fn open(login: &Login) -> Result<Box<dyn Database>, Failure> {
    let server = Server::new(&login.address, &login.user, login.password.reveal())?;
    Ok(Box::new(ClickHouse {
        server,
        database: login.database.clone(),
        user: login.user.clone(),
        limits: login.limits,
        patience: PATIENCE,
    }))
}

struct ClickHouse {
    server: Server,
    database: String,
    user: String,
    limits: Limits,
    patience: Duration,
}

/// One statement for the server, and where the SQL of the step is in it.
struct Query {
    sql: String,
    place: Option<Place>,
    settings: Settings,
}

type Settings = Vec<(&'static str, String)>;

/// How to get the columns of a step as they are.
struct Columns {
    /// What stands before the SQL of the step.
    before: String,
    settings: Settings,
}

const EVERYTHING: &str = "SELECT * FROM ";

/// How long to wait for the server, together with the other limits.
struct Wait {
    until: Instant,
    limits: Limits,
    /// This is not the work itself, and the limit is ours.
    is_look: bool,
}

impl Query {
    /// The SQL of a step goes between `before` and the end. It is read again
    /// here, so that nothing can get around the check.
    fn around(before: &str, sql: &str) -> Result<Self, Failure> {
        let sql = read(sql)?.sql;
        Ok(Self {
            place: Some(Place {
                start: before.len() + 2,
                length: sql.len(),
            }),
            sql: format!("{before}(\n{sql}\n)"),
            settings: Settings::new(),
        })
    }

    /// For statements without anything from a step.
    fn own(sql: impl Into<String>) -> Self {
        Self {
            sql: sql.into(),
            place: None,
            settings: Settings::new(),
        }
    }
}

impl ClickHouse {
    fn settings(&self, format: &str, limits: &Limits) -> Settings {
        // Zero would mean no limit.
        let at_least_one = |number: u64| number.max(1).to_string();
        let mut settings = vec![
            ("readonly", "1".to_owned()),
            // An error in the middle would otherwise come after a good start.
            ("wait_end_of_query", "1".to_owned()),
            (
                "cancel_http_readonly_queries_on_client_close",
                "1".to_owned(),
            ),
            ("max_execution_time", at_least_one(limits.time.as_secs())),
            ("max_bytes_to_read", at_least_one(limits.read)),
            ("max_result_bytes", at_least_one(limits.result)),
            ("default_format", format.to_owned()),
        ];
        if !self.database.is_empty() {
            settings.push(("database", self.database.clone()));
        }
        settings.extend(OVERFLOW.iter().map(|name| (*name, "throw".to_owned())));
        if format == "Parquet" {
            // Older servers write text as bytes.
            settings.push(("output_format_parquet_string_as_string", "1".to_owned()));
        }
        settings
    }

    /// Sends a query. What comes back is an answer and never an error.
    fn send<'a>(
        &self,
        query: Query,
        format: &str,
        wait: &Wait,
        stop: &'a AtomicBool,
    ) -> Result<Reply<'a>, Failure> {
        let mut settings = self.settings(format, &wait.limits);
        settings.extend(query.settings);
        let lost = |lost| self.lost(lost, wait);
        let mut reply = self
            .server
            .send(query.sql, &settings, wait.until, stop)
            .map_err(lost)?;
        let name = &self.server.name;
        if (300..400).contains(&reply.status) {
            return Err(Failure::new(format!(
                "{name} wants to send you to another address. Cakrawala does not follow, because \
                 your password would go there too. Find out the right address of the database"
            )));
        }
        let is_clickhouse = reply
            .headers
            .keys()
            .any(|header| header.as_str().starts_with("x-clickhouse-"));
        let code = reply.header("x-clickhouse-exception-code");
        if reply.status == 200 && is_clickhouse && code.is_none() {
            return Ok(reply);
        }
        let code = code.and_then(|code| code.parse().ok());
        let status = reply.status;
        let text = reply.text(64 * 1024).map_err(lost)?;
        // Old versions say the number only in the text.
        let code = code.or_else(|| {
            let (code, _) = text.strip_prefix("Code: ")?.split_once('.')?;
            code.parse().ok()
        });
        // The text of something else is not shown. It could repeat the request.
        Err(match code {
            Some(159 | 160) if wait.is_look => self.slow(),
            Some(code) => {
                trouble::explain(code, &text, name, &self.user, &wait.limits, query.place)
            }
            None => Failure::new(format!(
                "{name} does not answer like a ClickHouse (status {status}). Is the address right? \
                 Port 9000 or 9440 is for other programs, Cakrawala needs 8443 or 8123"
            )),
        })
    }

    /// Asks something with a short answer: rows of columns.
    fn ask(
        &self,
        query: Query,
        wait: &Wait,
        stop: &AtomicBool,
    ) -> Result<Vec<Vec<String>>, Failure> {
        let mut reply = self.send(query, "TabSeparated", wait, stop)?;
        let text = reply.text(SHORT).map_err(|lost| self.lost(lost, wait))?;
        Ok(text
            .lines()
            .map(|line| line.split('\t').map(plain).collect())
            .collect())
    }

    fn lost(&self, lost: Lost, wait: &Wait) -> Failure {
        let name = &self.server.name;
        Failure::of_login(match lost {
            Lost::Stopped => return Failure::new("stopped"),
            Lost::TooLong if wait.is_look => return self.slow(),
            Lost::TooLong => format!(
                "this query took longer than your limit of {} (`time` in the limits of this login)",
                time_in_words(self.limits.time)
            ),
            Lost::Broken(error) => self.server.explain(&error),
            Lost::Other(why) => format!("the connection to {name} broke: {why}"),
        })
    }

    fn slow(&self) -> Failure {
        Failure::of_login(format!(
            "{} did not answer within {}. It is busy, or the address is wrong",
            self.server.name,
            time_in_words(LOOK)
        ))
    }

    /// For the work itself.
    fn work(&self) -> Wait {
        Wait {
            until: Instant::now() + self.limits.time + self.patience,
            limits: self.limits,
            is_look: false,
        }
    }

    /// For questions about the server or about the work.
    fn look(&self) -> Wait {
        let limits = Limits {
            time: LOOK.min(self.limits.time),
            ..self.limits
        };
        Wait {
            until: Instant::now() + limits.time + self.patience,
            limits,
            is_look: true,
        }
    }

    /// Refuses columns that would arrive as something else, and returns how to
    /// get the others. This also finds most mistakes in the SQL before the
    /// real work.
    fn check_columns(&self, sql: &str, wait: &Wait, stop: &AtomicBool) -> Result<Columns, Failure> {
        let query = Query::around("DESCRIBE TABLE ", sql)?;
        let answer = self.ask(query, wait, stop)?;
        let columns = answer.iter().filter_map(|row| match row.as_slice() {
            [name, kind, ..] => Some((&name[..], &kind[..])),
            _ => None,
        });
        let mut numbers = Vec::new();
        for (name, kind) in columns {
            if let Some(advice) = advice(name, kind) {
                return Err(Failure::new(advice));
            }
            for (types, setting, instead) in AS_NUMBERS {
                let found = words(kind).into_iter().find(|w| types.contains(&&w[..]));
                numbers.extend(found.map(|word| (name, kind, word, *setting, *instead)));
            }
        }
        if numbers.is_empty() {
            return Ok(Columns {
                before: EVERYTHING.to_owned(),
                settings: Settings::new(),
            });
        }
        let names: Vec<_> = WANTED.iter().map(|(name, _)| literal(name)).collect();
        let query = format!(
            "SELECT name FROM system.settings WHERE name IN ({})",
            names.join(", ")
        );
        let known = self.ask(Query::own(query), wait, stop)?;
        let is_known = |setting: &str| known.iter().flatten().any(|name| name == setting);
        let mut converted = Vec::new();
        for (name, kind, word, setting, instead) in numbers {
            if is_known(setting) {
                continue;
            }
            if !is_whole(kind, &word) {
                let why = format!("{} is too old to send as it is", self.server.name);
                return Err(Failure::new(way_out(name, kind, &word, instead, &why)));
            }
            let column = column(name);
            converted.push(format!("{} AS {column}", instead.replace('%', &column)));
        }
        let wanted = WANTED.iter().filter(|(name, _)| is_known(name));
        let before = match converted.is_empty() {
            true => EVERYTHING.to_owned(),
            false => format!("SELECT * REPLACE ({}) FROM ", converted.join(", ")),
        };
        Ok(Columns {
            before,
            settings: wanted
                .map(|(name, value)| (*name, (*value).to_owned()))
                .collect(),
        })
    }

    /// How many bytes one row of each table has, without compression. Counts
    /// only columns that the SQL mentions, and all of them when in doubt.
    fn widths(
        &self,
        sql: &str,
        tables: &[(&str, &str)],
        wait: &Wait,
        stop: &AtomicBool,
    ) -> Result<BTreeMap<(String, String), f64>, Failure> {
        let (_, tokens) = text::split(sql)?;
        let mentioned: HashSet<&str> = tokens.iter().filter_map(Token::name).collect();
        let has_star = text::has_star(&tokens);
        let list = tables
            .iter()
            .map(|(database, table)| format!("({}, {})", literal(database), literal(table)))
            .collect::<Vec<_>>()
            .join(", ");
        let columns = self.ask(
            Query::own(format!(
                "SELECT c.database, c.table, c.name, c.type, c.default_kind, \
                 c.data_uncompressed_bytes, t.total_rows, t.total_bytes_uncompressed FROM \
                 (SELECT * FROM system.columns WHERE (database, table) IN ({list})) AS c JOIN \
                 (SELECT * FROM system.tables WHERE (database, name) IN ({list})) AS t \
                 ON t.database = c.database AND t.name = c.table"
            )),
            wait,
            stop,
        )?;
        let mut tables: BTreeMap<(String, String), Vec<Column>> = BTreeMap::new();
        for row in &columns {
            let [database, table, name, kind, default, bytes, rows, whole] = row.as_slice() else {
                continue;
            };
            let number = |text: &String| text.parse::<f64>().unwrap_or(0.0);
            // The table is read, but not mentioned: it is behind a view, and
            // nobody knows what that reads.
            let is_hidden = !mentioned.contains(table.as_str());
            // `nested.part` is one column.
            let is_mentioned = name.split('.').any(|part| mentioned.contains(part));
            tables
                .entry((database.clone(), table.clone()))
                .or_default()
                .push(Column {
                    bytes: number(bytes),
                    // Text has its length next to it in memory.
                    extra: match ["String", "Array", "Map"].iter().any(|w| kind.contains(w)) {
                        true => 8.0,
                        false => 0.0,
                    },
                    is_wanted: has_star || is_hidden || is_mentioned,
                    // Reads other columns that the SQL does not mention.
                    is_alias: default == "ALIAS",
                    rows: number(rows),
                    whole: number(whole),
                });
        }
        Ok(tables
            .into_iter()
            .filter_map(|(table, columns)| Some((table, width(&columns)?)))
            .collect())
    }
}

struct Column {
    bytes: f64,
    /// For each row.
    extra: f64,
    is_wanted: bool,
    is_alias: bool,
    /// Of the whole table.
    rows: f64,
    whole: f64,
}

/// `None` if the server does not say. Never too low on purpose.
fn width(columns: &[Column]) -> Option<f64> {
    let first = columns.first().filter(|first| first.rows > 0.0)?;
    let is_alias = columns
        .iter()
        .any(|column| column.is_alias && column.is_wanted);
    let is_any = columns.iter().any(|column| column.is_wanted);
    let sum = |value: fn(&Column) -> f64| {
        columns
            .iter()
            .filter(|column| is_alias || !is_any || column.is_wanted)
            .map(value)
            .sum::<f64>()
    };
    let known: f64 = columns.iter().map(|column| column.bytes).sum();
    // Small parts of a table do not say how much each column has.
    let missing = (first.whole - known).max(0.0);
    let bytes = sum(|column| column.bytes) + missing;
    (bytes > 0.0).then(|| bytes / first.rows + sum(|column| column.extra))
}

impl Database for ClickHouse {
    fn about(&self, stop: &AtomicBool) -> Result<About, Failure> {
        let wait = &self.look();
        let version = self.ask(Query::own("SELECT version()"), wait, stop)?;
        let version = version.first().and_then(|row| row.first());
        // `CHECK GRANT` always says no together with `readonly=1`. Old versions
        // do not know `FINAL`, which includes the rights from roles.
        let may_write = match self.ask(Query::own("SHOW GRANTS FINAL"), wait, stop) {
            Ok(grants) => Some(grants.iter().flatten().any(|grant| may_write(grant))),
            Err(failure) if failure.message == "stopped" => return Err(failure),
            Err(_) => None,
        };
        Ok(About {
            version: version
                .map(|version| version.split('.').take(2).collect::<Vec<_>>().join("."))
                .unwrap_or_default(),
            may_write,
        })
    }

    fn estimate(&self, sql: &str, stop: &AtomicBool) -> Result<Option<Amount>, Failure> {
        let wait = &self.look();
        let query = Query::around("EXPLAIN ESTIMATE SELECT * FROM ", sql)?;
        let answer = match self.ask(query, wait, stop) {
            // This says nothing about how much is read.
            Err(failure) if failure == self.slow() => return Ok(None),
            answer => answer?,
        };
        // The columns are database, table, parts, rows and marks.
        let tables: Vec<((&str, &str), f64)> = answer
            .iter()
            .filter_map(|row| match row.as_slice() {
                [database, table, _, rows, ..] => {
                    Some(((database.as_str(), table.as_str()), rows.parse().ok()?))
                }
                _ => None,
            })
            .collect();
        if tables.is_empty() {
            return Ok(None);
        }
        let names: Vec<_> = tables.iter().map(|(name, _)| *name).collect();
        let widths = match self.widths(sql, &names, wait, stop) {
            Err(failure) if failure.message == "stopped" => return Err(failure),
            // Not every login may see the sizes, and old versions do not know them.
            other => other.unwrap_or_default(),
        };
        let bytes = tables
            .iter()
            .map(|((database, table), rows)| {
                let width = widths.get(&((*database).to_owned(), (*table).to_owned()));
                width.map(|width| rows * width)
            })
            .sum();
        Ok(Some(Amount {
            rows: tables.iter().map(|(_, rows)| rows).sum(),
            bytes,
        }))
    }

    fn run(&self, sql: &str, folder: &Path, stop: &AtomicBool) -> Result<Answer, Failure> {
        let wait = &self.work();
        let columns = self.check_columns(sql, wait, stop)?;
        let mut query = Query::around(&columns.before, sql)?;
        query.settings = columns.settings;
        let mut reply = self.send(query, "Parquet", wait, stop)?;
        let read = reply.header("x-clickhouse-summary").and_then(summary);
        let path = folder.join("answer.parquet");
        let unsaved = |error| Failure::new(format!("could not save the result: {error}"));
        let mut file = File::create_new(&path).map_err(unsaved)?;
        let saved = self.save(&mut reply, &mut file, wait);
        if let Err(failure) = saved {
            drop(file);
            let _ = fs::remove_file(&path);
            return Err(failure);
        }
        Ok(Answer {
            file: path,
            form: Form::Parquet,
            read,
        })
    }
}

impl ClickHouse {
    fn save(&self, reply: &mut Reply<'_>, file: &mut File, wait: &Wait) -> Result<(), Failure> {
        let unsaved = |error| Failure::new(format!("could not save the result: {error}"));
        let mut count = 0;
        let mut start: Vec<u8> = Vec::new();
        let mut end: Vec<u8> = Vec::new();
        while let Some(bytes) = reply.next().map_err(|lost| self.lost(lost, wait))? {
            count += bytes.len() as u64;
            // The server counts in another way, so this is not said twice.
            if count > self.limits.result {
                return Err(Failure::of_login(format!(
                    "the result is larger than your limit of {} (`result` in the limits of this \
                     login). It was not saved",
                    size_in_words(self.limits.result)
                )));
            }
            file.write_all(&bytes).map_err(unsaved)?;
            if start.len() < 4 {
                start.extend(bytes.iter().take(4 - start.len()));
            }
            end.extend(&bytes[bytes.len().saturating_sub(4)..]);
            end.drain(..end.len().saturating_sub(4));
        }
        match start == b"PAR1" && end == b"PAR1" {
            true => Ok(()),
            false => Err(Failure::new(format!(
                "{} did not send a whole table",
                self.server.name
            ))),
        }
    }
}

#[derive(Deserialize)]
struct Summary {
    read_rows: String,
    read_bytes: String,
}

fn summary(text: &str) -> Option<Amount> {
    let summary: Summary = serde_json::from_str(text).ok()?;
    Some(Amount {
        rows: summary.read_rows.parse().ok()?,
        bytes: Some(summary.read_bytes.parse().ok()?),
    })
}

/// A line of `SHOW GRANTS`, such as `GRANT SELECT, INSERT ON shop.* TO sari`.
fn may_write(grant: &str) -> bool {
    let Some(rights) = grant.strip_prefix("GRANT ") else {
        return false;
    };
    let rights = rights.split(" ON ").next().unwrap_or(rights);
    rights.split(", ").any(|right| {
        let writes = ["ALL", "ALTER", "CREATE", "DROP", "INSERT", "TRUNCATE"];
        writes.iter().any(|word| right.starts_with(word)) && !right.contains("TEMPORARY")
    })
}

/// What to do about a column whose type does not survive the way back.
fn advice(name: &str, kind: &str) -> Option<String> {
    let (_, tokens) = text::split(kind).ok()?;
    let bad = tokens.iter().enumerate().find_map(|(at, token)| {
        let Kind::Word(word) = &token.kind else {
            return None;
        };
        let next = tokens.get(at + 1).map(|token| &token.kind);
        // The part of a `Tuple(Time UInt8)` can have the name of a type.
        if matches!(next, Some(Kind::Word(_))) {
            return None;
        }
        let instead = match word.as_str() {
            "Int128" | "UInt128" | "Int256" | "UInt256" => "toString(%), or toInt64(%) if it fits",
            "Decimal" => {
                let digits = match tokens.get(at + 2).map(|token| &token.kind) {
                    Some(Kind::Word(digits)) => digits.parse().unwrap_or(0),
                    _ => 0,
                };
                match digits > 38 {
                    true => "toString(%), or toDecimal128(%, 2) if it fits",
                    false => return None,
                }
            }
            "FixedString" => "toStringCutToZero(%), or hex(%) if it is not text",
            "IPv4" | "IPv6" | "BFloat16" | "Time" | "Time64" | "Dynamic" | "Variant" | "Point"
            | "Ring" | "LineString" | "MultiLineString" | "Polygon" | "MultiPolygon"
            | "Geometry" => "toString(%)",
            "Nothing" => "CAST(% AS Nullable(String))",
            "AggregateFunction" => "finalizeAggregation(%)",
            _ if word.starts_with("Interval") => "toInt64(toString(%))",
            _ => return None,
        };
        Some((word, instead))
    });
    let (word, instead) = bad?;
    Some(way_out(
        name,
        kind,
        word,
        instead,
        "would not arrive as it is",
    ))
}

/// The words of a type, without the names of parts.
fn words(kind: &str) -> Vec<String> {
    let tokens = text::split(kind).map_or(Vec::new(), |(_, tokens)| tokens);
    let next = tokens.iter().skip(1).map(Some).chain([None]);
    let words = tokens.iter().zip(next);
    let words = words.filter_map(|(token, next)| match (&token.kind, next) {
        (Kind::Word(_), Some(next)) if matches!(next.kind, Kind::Word(_)) => None,
        (Kind::Word(word), _) => Some(word.clone()),
        _ => None,
    });
    words.collect()
}

/// Whether the column itself has this type, and not only something inside it.
fn is_whole(kind: &str, word: &str) -> bool {
    kind.starts_with(word)
        || kind.starts_with(&format!("Nullable({word}"))
        || kind.starts_with(&format!("LowCardinality({word}"))
}

/// The name of a column, for SQL.
fn column(name: &str) -> String {
    format!("`{}`", name.replace('\\', "\\\\").replace('`', "\\`"))
}

/// How to change the SQL for a column with a type that does not work. `word` is
/// the part of the type that is wrong.
fn way_out(name: &str, kind: &str, word: &str, instead: &str, why: &str) -> String {
    let column = column(name);
    match is_whole(kind, word) {
        true => format!(
            "the column {column} has the type {kind}, which {why}. Convert it in the SQL: {}",
            instead.replace('%', &column)
        ),
        false => format!(
            "the column {column} has the type {kind}. The {word} in it {why}, so convert it in \
             the SQL, for example with toString({column})"
        ),
    }
}

/// Undoes the escapes of ClickHouse's format `TabSeparated`.
fn plain(field: &str) -> String {
    let mut plain = String::with_capacity(field.len());
    let mut letters = field.chars();
    while let Some(letter) = letters.next() {
        match letter {
            '\\' => plain.push(match letters.next() {
                Some('n') => '\n',
                Some('t') => '\t',
                Some('r') => '\r',
                Some('b') => '\u{8}',
                Some('f') => '\u{c}',
                Some('0') => '\0',
                Some(other) => other,
                None => '\\',
            }),
            _ => plain.push(letter),
        }
    }
    plain
}

fn literal(text: &str) -> String {
    format!("'{}'", text.replace('\\', "\\\\").replace('\'', "\\'"))
}
