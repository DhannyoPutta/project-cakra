//! Turns what PostgreSQL sends into the CSV file that DuckDB reads.
//!
//! PostgreSQL and DuckDB write some values differently. DuckDB would read
//! `0044-03-15 10:00:00 BC` as a year after Christ and `\xdead` as other bytes,
//! both without an error. So those are written again here, and what DuckDB
//! cannot hold stops the step with a way out.

use std::fs::File;
use std::io::{BufWriter, Write};

use tokio_postgres::types::{Kind, Type};

use crate::database::Form;

/// The most digits that an exact number can have in DuckDB.
const DIGITS: usize = 38;

/// The first year with moments that are too late for DuckDB.
const LAST_YEAR: u32 = 294_247;

/// How to write the values of a column.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Shape {
    /// Both write it the same.
    Same,
    Bytes,
    Day,
    Moment,
    Span,
    Number(Digits),
    List(Box<Shape>),
}

/// How many digits an exact number has.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
struct Digits {
    /// Set if the column itself says it: all of them, and those after the point.
    fixed: Option<(usize, usize)>,
    /// The most that appeared before the point.
    whole: usize,
    /// The most that appeared after the point.
    after: usize,
    /// The same without zeros at the end.
    needed: usize,
}

#[derive(Debug)]
struct Column {
    name: String,
    /// In DuckDB. Without the digits of a number and the `[]` of a list.
    kind: &'static str,
    shape: Shape,
}

/// The columns of an answer.
#[derive(Debug)]
pub(super) struct Columns(Vec<Column>);

impl Columns {
    /// Gets the name, the type and the details of the type for each. An error
    /// says how to change the SQL.
    pub fn new<'a>(
        columns: impl IntoIterator<Item = (&'a str, &'a Type, i32)>,
    ) -> Result<Self, String> {
        let mut found: Vec<Column> = Vec::new();
        for (name, type_, detail) in columns {
            // DuckDB does not tell `ID` and `id` apart.
            let same = |other: &&Column| other.name.to_lowercase() == name.to_lowercase();
            if let Some(other) = found.iter().find(same) {
                return Err(twice(&other.name, name));
            }
            let (kind, shape) = shape(type_, detail).ok_or_else(|| unknown(name, type_))?;
            found.push(Column {
                name: name.to_owned(),
                kind,
                shape,
            });
        }
        match found.is_empty() {
            true => Err("the query gives no columns".to_owned()),
            false => Ok(Self(found)),
        }
    }

    /// The names and DuckDB types. Exact numbers need all values first.
    pub fn types(&self) -> Result<Vec<(String, String)>, String> {
        let column = |column: &Column| {
            let kind = column.shape.kind(column.kind).ok_or_else(|| {
                format!(
                    "the numbers in `{}` have too many digits for an exact number in DuckDB, which can hold {DIGITS}; in the SQL, add `::numeric(38, 6)` to round them to 6 digits after the point, or `::float8` for approximate numbers",
                    column.name
                )
            })?;
            Ok((column.name.clone(), kind))
        };
        self.0.iter().map(column).collect()
    }

    fn all_same(&self) -> bool {
        self.0.iter().all(|column| column.shape == Shape::Same)
    }
}

fn twice(first: &str, second: &str) -> String {
    match first {
        // The name PostgreSQL gives to anything without one.
        "?column?" => "two columns have no name; give each one with AS".to_owned(),
        _ if first == second => {
            format!("two columns are called `{first}`; give one of them another name with AS")
        }
        _ => format!(
            "the columns `{first}` and `{second}` differ only in small and capital letters; give one of them another name with AS"
        ),
    }
}

fn unknown(name: &str, type_: &Type) -> String {
    let way = match *type_ {
        Type::MONEY => "add `::numeric` to it",
        // DuckDB would turn a missing item into the JSON value `null`.
        Type::JSON_ARRAY | Type::JSONB_ARRAY => "put `to_jsonb(...)` around it",
        _ => "add `::text` to it",
    };
    format!(
        "the column `{name}` has the type `{}`, which does not fit into a result; in the SQL, {way}",
        type_.name()
    )
}

/// The DuckDB type and how to write it. `detail` is the number that PostgreSQL
/// gives for the `(10, 2)` in `numeric(10, 2)`.
fn shape(type_: &Type, detail: i32) -> Option<(&'static str, Shape)> {
    let same = |kind| Some((kind, Shape::Same));
    match *type_ {
        Type::BOOL => same("BOOLEAN"),
        Type::INT2 => same("SMALLINT"),
        Type::INT4 => same("INTEGER"),
        Type::INT8 => same("BIGINT"),
        Type::OID => same("UINTEGER"),
        Type::FLOAT4 => same("FLOAT"),
        Type::FLOAT8 => same("DOUBLE"),
        Type::TEXT | Type::VARCHAR | Type::BPCHAR | Type::CHAR | Type::NAME => same("VARCHAR"),
        Type::JSON | Type::JSONB => same("JSON"),
        Type::UUID => same("UUID"),
        Type::TIME => same("TIME"),
        Type::TIMETZ => same("TIME WITH TIME ZONE"),
        Type::DATE => Some(("DATE", Shape::Day)),
        Type::TIMESTAMP => Some(("TIMESTAMP", Shape::Moment)),
        Type::TIMESTAMPTZ => Some(("TIMESTAMP WITH TIME ZONE", Shape::Moment)),
        Type::INTERVAL => Some(("INTERVAL", Shape::Span)),
        Type::BYTEA => Some(("BLOB", Shape::Bytes)),
        Type::NUMERIC => Some(("DECIMAL", Shape::Number(Digits::new(detail)))),
        _ => match type_.kind() {
            Kind::Enum(_) => same("VARCHAR"),
            Kind::Domain(inner) => shape(inner, detail),
            // Others are lists only on the inside.
            Kind::Array(inner) if type_.name().starts_with('_') => {
                let (kind, inner) = shape(inner, detail).filter(|(kind, _)| *kind != "JSON")?;
                Some((kind, Shape::List(Box::new(inner))))
            }
            // Text that ignores capitals, from an extension.
            Kind::Simple if type_.name() == "citext" => same("VARCHAR"),
            _ => None,
        },
    }
}

impl Digits {
    fn new(detail: i32) -> Self {
        // Both sizes are in one number, with 4 added. The second can be below 0.
        let sizes = detail.checked_sub(4).filter(|sizes| *sizes >= 0);
        let fixed = sizes.and_then(|sizes| {
            let all = usize::try_from(sizes >> 16 & 0xffff).ok()?;
            let after = usize::try_from(((sizes & 0x7ff) ^ 1024) - 1024).ok()?;
            (all <= DIGITS && after <= all).then_some((all, after))
        });
        Self {
            fixed,
            ..Self::default()
        }
    }

    fn add(&mut self, number: &str) {
        let (whole, after) = number.split_once('.').unwrap_or((number, ""));
        let whole = whole.trim_start_matches(['-', '0']);
        self.whole = self.whole.max(whole.len());
        self.after = self.after.max(after.len());
        self.needed = self.needed.max(after.trim_end_matches('0').len());
    }

    /// `None` if the numbers do not fit.
    fn kind(&self) -> Option<String> {
        let fits = |after: &usize| self.whole + after <= DIGITS;
        // In some places PostgreSQL believes the size without checking it.
        let is_true =
            |(all, after): &(usize, usize)| self.needed <= *after && self.whole <= all - after;
        let (all, after) = match self.fixed.filter(is_true) {
            Some(fixed) => fixed,
            None => {
                let after = [self.after, self.needed].into_iter().find(fits)?;
                (DIGITS, after)
            }
        };
        Some(format!("DECIMAL({all}, {after})"))
    }
}

impl Shape {
    fn kind(&self, base: &str) -> Option<String> {
        Some(match self {
            Self::Number(digits) => digits.kind()?,
            Self::List(inner) => format!("{}[]", inner.kind(base)?),
            _ => base.to_owned(),
        })
    }

    /// Writes one value the way DuckDB reads it. An error is the second half of
    /// a sentence about the column.
    fn write(&mut self, value: &str, out: &mut String) -> Result<(), String> {
        match self {
            Self::Same => out.push_str(value),
            Self::Bytes => bytes(value, out)?,
            Self::Day => day(value, out),
            Self::Moment => moment(value, out)?,
            Self::Span if value.contains("infinity") => {
                return Err("has a time span without end, which does not fit into a result; in the SQL, add `::text` to it".to_owned());
            }
            // DuckDB does not know the `+` in `-1 days +02:00:00`.
            Self::Span => out.extend(value.chars().filter(|c| *c != '+')),
            Self::Number(digits) => {
                if value.ends_with(|c: char| c.is_ascii_alphabetic()) {
                    return Err(format!(
                        "has the value {value}, which an exact number in DuckDB cannot be; in the SQL, add `::float8` to it"
                    ));
                }
                digits.add(value);
                out.push_str(value);
            }
            Self::List(inner) => list(value, inner, out)?,
        }
        Ok(())
    }
}

/// `\xdead` becomes `\xde\xad`.
fn bytes(value: &str, out: &mut String) -> Result<(), String> {
    let digits = value
        .strip_prefix("\\x")
        .filter(|digits| digits.bytes().all(|b| b.is_ascii_hexdigit()))
        .ok_or("has bytes that are written in an unknown way")?;
    for (index, digit) in digits.chars().enumerate() {
        if index % 2 == 0 {
            out.push_str("\\x");
        }
        out.push(digit);
    }
    Ok(())
}

/// `0044-03-15 BC` becomes `0044-03-15 (BC)`.
fn day(value: &str, out: &mut String) {
    match value.strip_suffix(" BC") {
        Some(day) => out.extend([day, " (BC)"]),
        None => out.push_str(value),
    }
}

/// `0044-03-15 10:00:00 BC` becomes `0044-03-15 (BC) 10:00:00`.
fn moment(value: &str, out: &mut String) -> Result<(), String> {
    if let Some((day, time)) = value
        .strip_suffix(" BC")
        .and_then(|moment| moment.split_once(' '))
    {
        out.extend([day, " (BC) ", time]);
        return Ok(());
    }
    let year = value.split_once('-').map_or("", |(year, _)| year);
    if year.parse().is_ok_and(|year: u32| year >= LAST_YEAR) {
        return Err(format!(
            "has the date {value}, which is too late for DuckDB; in the SQL, add `::text` to it"
        ));
    }
    out.push_str(value);
    Ok(())
}

/// `{1,NULL,"a b"}` becomes `["1", NULL, "a b"]`.
fn list(value: &str, inner: &mut Shape, out: &mut String) -> Result<(), String> {
    let strange = || "has a list that is written in an unknown way".to_owned();
    // A list that does not start at 1 says so: `[0:1]={1,2}`.
    let value = match value.starts_with('[') {
        true => value.split_once('=').ok_or_else(strange)?.1,
        false => value,
    };
    let value = value.strip_prefix('{').and_then(|v| v.strip_suffix('}'));
    let mut rest = value.ok_or_else(strange)?;
    let mut written = String::new();
    out.push('[');
    while !rest.is_empty() {
        if rest.starts_with('{') {
            return Err(
                "has lists inside lists; in the SQL, put `to_jsonb(...)` around it".to_owned(),
            );
        }
        let (item, after) = item(rest).ok_or_else(strange)?;
        match item {
            Some(item) => {
                written.clear();
                inner.write(&item, &mut written)?;
                out.push('"');
                for c in written.chars() {
                    if matches!(c, '"' | '\\') {
                        out.push('\\');
                    }
                    out.push(c);
                }
                out.push('"');
            }
            None => out.push_str("NULL"),
        }
        rest = match after.strip_prefix(',') {
            Some(after) if !after.is_empty() => {
                out.push_str(", ");
                after
            }
            None if after.is_empty() => after,
            _ => return Err(strange()),
        };
    }
    out.push(']');
    Ok(())
}

/// The first item of a list, `None` in it if it is missing, and what comes
/// after it.
fn item(list: &str) -> Option<(Option<String>, &str)> {
    let Some(quoted) = list.strip_prefix('"') else {
        let end = list.find(',').unwrap_or(list.len());
        let (item, rest) = list.split_at(end);
        return match item {
            "" => None,
            "NULL" => Some((None, rest)),
            _ => Some((Some(item.to_owned()), rest)),
        };
    };
    let mut item = String::new();
    let mut letters = quoted.char_indices();
    loop {
        match letters.next()? {
            (at, '"') => return Some((Some(item), &quoted[at + 1..])),
            (_, '\\') => item.push(letters.next()?.1),
            (_, letter) => item.push(letter),
        }
    }
}

/// The file on its way.
#[derive(Debug)]
pub(super) struct Sheet {
    columns: Columns,
    out: BufWriter<File>,
    /// Came, but the end of the row is still missing.
    waiting: Vec<u8>,
    /// Whether `waiting` ends inside quotes.
    in_quotes: bool,
    /// Only here to be used again for every row.
    line: String,
    /// The most bytes that were written at once, which are whole rows.
    longest: usize,
}

impl Sheet {
    pub fn new(columns: Columns, file: File) -> Self {
        Self {
            columns,
            out: BufWriter::new(file),
            waiting: Vec::new(),
            in_quotes: false,
            line: String::new(),
            longest: 0,
        }
    }

    pub fn add(&mut self, piece: &[u8]) -> Result<(), String> {
        self.waiting.extend_from_slice(piece);
        let quotes = piece.iter().filter(|b| **b == b'"').count();
        self.in_quotes ^= quotes % 2 == 1;
        // The server sends whole rows, but nobody promises that.
        if self.in_quotes || self.waiting.last() != Some(&b'\n') {
            return Ok(());
        }
        let rows = std::str::from_utf8(&self.waiting).map_err(|_| {
            "the answer has text in an unknown encoding; the database probably uses SQL_ASCII, so convert the text with `convert_from(...)` in the SQL"
        })?;
        let mut rest = match self.columns.all_same() {
            true => "",
            false => rows,
        };
        while !rest.is_empty() {
            rest = row(rest, &mut self.columns.0, &mut self.line)?;
        }
        let written = match self.columns.all_same() {
            true => rows,
            false => &self.line,
        };
        self.longest = self.longest.max(written.len());
        self.out
            .write_all(written.as_bytes())
            .map_err(|error| cannot_save(&error))?;
        self.line.clear();
        self.waiting.clear();
        Ok(())
    }

    pub fn finish(mut self) -> Result<Form, String> {
        if !self.waiting.is_empty() {
            return Err("the answer stopped in the middle of a row".to_owned());
        }
        self.out.flush().map_err(|error| cannot_save(&error))?;
        Ok(Form::Csv {
            columns: self.columns.types()?,
            longest: self.longest,
        })
    }
}

pub(super) fn cannot_save(error: &std::io::Error) -> String {
    format!("cannot save the answer: {error}")
}

/// Writes one row again and returns what comes after it. Every value has
/// quotes, and a missing one is nothing at all.
fn row<'a>(rows: &'a str, columns: &mut [Column], out: &mut String) -> Result<&'a str, String> {
    let strange = || "the answer does not look like its columns".to_owned();
    let mut rest = rows;
    let mut value = String::new();
    let mut written = String::new();
    let last = columns.len() - 1;
    for (index, column) in columns.iter_mut().enumerate() {
        if let Some(quoted) = rest.strip_prefix('"') {
            let end = end_of_quotes(quoted).ok_or_else(strange)?;
            let raw = &quoted[..end];
            out.push('"');
            if column.shape == Shape::Same {
                out.push_str(raw);
            } else {
                value.clear();
                unquote(raw, &mut value);
                written.clear();
                column
                    .shape
                    .write(&value, &mut written)
                    .map_err(|what| format!("the column `{}` {what}", column.name))?;
                for part in written.split_inclusive('"') {
                    out.push_str(part);
                    if part.ends_with('"') {
                        out.push('"');
                    }
                }
            }
            out.push('"');
            rest = &quoted[end + 1..];
        }
        let sign = if index == last { '\n' } else { ',' };
        rest = rest.strip_prefix(sign).ok_or_else(strange)?;
        out.push(sign);
    }
    Ok(rest)
}

/// Where the quote is that closes a value.
fn end_of_quotes(text: &str) -> Option<usize> {
    let mut at = 0;
    loop {
        at += text.get(at..)?.find('"')?;
        if text.as_bytes().get(at + 1) != Some(&b'"') {
            return Some(at);
        }
        at += 2;
    }
}

/// Two quotes in a row are one.
fn unquote(raw: &str, out: &mut String) {
    let mut rest = raw;
    while let Some(at) = rest.find("\"\"") {
        out.push_str(&rest[..=at]);
        rest = &rest[at + 2..];
    }
    out.push_str(rest);
}

#[cfg(test)]
mod tests {
    use super::*;

    /// `numeric(all, after)` as the server gives it.
    fn sized(all: i32, after: i32) -> i32 {
        ((all << 16) | (after & 0x7ff)) + 4
    }

    fn columns(columns: &[(&str, Type, i32)]) -> Result<Columns, String> {
        Columns::new(columns.iter().map(|(name, type_, d)| (*name, type_, *d)))
    }

    /// Sends one value through a column, and returns it with the DuckDB type.
    fn value(type_: Type, detail: i32, value: &str) -> Result<(String, String), String> {
        let mut columns = columns(&[("a", type_, detail)])?;
        let line = format!("\"{}\"\n", value.replace('"', "\"\""));
        let mut out = String::new();
        assert_eq!(row(&line, &mut columns.0, &mut out)?, "");
        let mut plain = String::new();
        unquote(&out[1..out.len() - 2], &mut plain);
        Ok((plain, columns.types()?.remove(0).1))
    }

    fn written(type_: Type, text: &str) -> String {
        value(type_, -1, text).expect("a good value").0
    }

    #[test]
    fn dates_before_christ_are_written_for_duckdb() {
        assert_eq!(written(Type::DATE, "0044-03-15 BC"), "0044-03-15 (BC)");
        assert_eq!(written(Type::DATE, "2026-12-24"), "2026-12-24");
        assert_eq!(written(Type::DATE, "-infinity"), "-infinity");
        assert_eq!(
            written(Type::TIMESTAMP, "0044-03-15 10:00:00.5 BC"),
            "0044-03-15 (BC) 10:00:00.5"
        );
        assert_eq!(
            written(Type::TIMESTAMPTZ, "0044-03-15 10:00:00+00 BC"),
            "0044-03-15 (BC) 10:00:00+00"
        );
        assert_eq!(written(Type::TIMESTAMPTZ, "infinity"), "infinity");
        let late = value(Type::TIMESTAMP, -1, "294276-12-31 00:00:00").expect_err("a refusal");
        assert!(late.contains("`a`") && late.contains("::text"), "{late}");
    }

    #[test]
    fn bytes_and_spans_are_written_for_duckdb() {
        assert_eq!(written(Type::BYTEA, r"\xdead00"), r"\xde\xad\x00");
        assert_eq!(written(Type::BYTEA, r"\x"), "");
        assert!(value(Type::BYTEA, -1, r"\336").is_err());
        assert_eq!(
            written(Type::INTERVAL, "-1 years +3 days +04:05:06.7"),
            "-1 years 3 days 04:05:06.7"
        );
        assert!(value(Type::INTERVAL, -1, "infinity").is_err());
    }

    #[test]
    fn an_exact_number_keeps_all_its_digits() {
        let kind = |detail, number: &str| value(Type::NUMERIC, detail, number).map(|(_, k)| k);
        assert_eq!(
            kind(sized(10, 2), "1.50").expect("a good value"),
            "DECIMAL(10, 2)"
        );
        assert_eq!(
            kind(sized(38, 38), "0.5").expect("a good value"),
            "DECIMAL(38, 38)"
        );
        // Without a size, for example a sum.
        assert_eq!(
            kind(-1, "-1234.50").expect("a good value"),
            "DECIMAL(38, 2)"
        );
        assert_eq!(kind(-1, "12").expect("a good value"), "DECIMAL(38, 0)");
        // PostgreSQL allows more than DuckDB.
        assert_eq!(
            kind(sized(5, -2), "12300").expect("a good value"),
            "DECIMAL(38, 0)"
        );
        assert_eq!(
            kind(sized(2, 5), "0.00012").expect("a good value"),
            "DECIMAL(38, 5)"
        );
        assert_eq!(
            kind(sized(60, 3), "1.000").expect("a good value"),
            "DECIMAL(38, 3)"
        );
        // The server can be wrong about the size.
        assert_eq!(
            kind(sized(10, 2), "1.2345").expect("a good value"),
            "DECIMAL(38, 4)"
        );
        assert_eq!(
            kind(sized(3, 2), "12").expect("a good value"),
            "DECIMAL(38, 0)"
        );
        // Zeros at the end can go if there is no space for them.
        let long = format!("{}.500", "9".repeat(36));
        assert_eq!(kind(-1, &long).expect("a good value"), "DECIMAL(38, 1)");
        let long = format!("{}.555", "9".repeat(36));
        assert!(
            kind(-1, &long)
                .expect_err("a refusal")
                .contains("::numeric(38, 6)")
        );
        for (detail, number) in [(-1, "NaN"), (-1, "-Infinity"), (sized(10, 2), "NaN")] {
            assert!(
                kind(detail, number)
                    .expect_err("a refusal")
                    .contains("::float8")
            );
        }
    }

    #[test]
    fn lists_are_written_for_duckdb() {
        assert_eq!(
            written(Type::INT4_ARRAY, "{1,NULL,3}"),
            r#"["1", NULL, "3"]"#
        );
        assert_eq!(written(Type::INT4_ARRAY, "{}"), "[]");
        assert_eq!(written(Type::INT4_ARRAY, "[0:1]={1,2}"), r#"["1", "2"]"#);
        assert_eq!(
            written(
                Type::TEXT_ARRAY,
                r#"{a,"","NULL","q\"x","b\\c","x,y","{}"}"#
            ),
            r#"["a", "", "NULL", "q\"x", "b\\c", "x,y", "{}"]"#
        );
        assert_eq!(
            written(Type::BYTEA_ARRAY, r#"{"\\xdead"}"#),
            r#"["\\xde\\xad"]"#
        );
        let numbers = value(Type::NUMERIC_ARRAY, -1, "{1.5,2.25,NULL}").expect("a good value");
        assert_eq!(numbers.1, "DECIMAL(38, 2)[]");
        let nested = value(Type::INT4_ARRAY, -1, "{{1,2},{3,4}}").expect_err("a refusal");
        assert!(nested.contains("to_jsonb"), "{nested}");
        for broken in ["", "1", "{1,}", "{,1}", "{\"a}", "{\"a\"b}"] {
            assert!(value(Type::TEXT_ARRAY, -1, broken).is_err(), "{broken}");
        }
    }

    #[test]
    fn a_type_that_does_not_fit_has_a_way_out() {
        let inet = columns(&[("ip", Type::INET, -1)]).expect_err("a refusal");
        assert!(inet.contains("`ip`") && inet.contains("::text"), "{inet}");
        let money = columns(&[("price", Type::MONEY, -1)]).expect_err("a refusal");
        assert!(money.contains("::numeric"), "{money}");
        assert!(columns(&[("v", Type::INT2_VECTOR, -1)]).is_err());
        assert!(columns(&[("v", Type::INET_ARRAY, -1)]).is_err());
        let json = columns(&[("v", Type::JSONB_ARRAY, -1)]).expect_err("a refusal");
        assert!(json.contains("to_jsonb"), "{json}");
        assert!(columns(&[]).expect_err("a refusal").contains("no columns"));
    }

    #[test]
    fn two_columns_with_one_name_are_refused() {
        let two =
            |a, b| columns(&[(a, Type::INT4, -1), (b, Type::INT4, -1)]).expect_err("a refusal");
        assert!(two("id", "id").contains("`id`"));
        assert!(two("ID", "id").contains("capital"));
        assert!(two("?column?", "?column?").contains("no name"));
    }

    #[test]
    fn rows_can_arrive_in_any_pieces() {
        let folder = tempfile::tempdir().expect("a folder");
        let sent = "\"1\",\"a \"\"b\"\",\nc\",\"\\xff\"\n,\"\",\n\"3\",,\"\\x\"\n";
        let right = sent.replace("\"\\x\"\n", "\"\"\n");
        for size in 1..sent.len() {
            let path = folder.path().join(size.to_string());
            let columns = columns(&[
                ("n", Type::INT4, -1),
                ("t", Type::TEXT, -1),
                ("b", Type::BYTEA, -1),
            ]);
            let mut sheet = Sheet::new(
                columns.expect("an answer"),
                File::create(&path).expect("a file"),
            );
            for piece in sent.as_bytes().chunks(size) {
                sheet.add(piece).expect("a good row");
            }
            let form = sheet.finish().expect("a good row");
            let Form::Csv { columns, longest } = form else {
                panic!("{form:?}");
            };
            assert_eq!(columns.len(), 3);
            assert!(right.lines().all(|line| line.len() < longest));
            assert_eq!(std::fs::read_to_string(&path).expect("a file"), right);
        }
    }

    #[test]
    fn an_answer_that_is_cut_off_is_refused() {
        let folder = tempfile::tempdir().expect("a folder");
        let sheet = |sent: &[u8]| {
            let file = File::create(folder.path().join("answer")).expect("a file");
            let mut sheet = Sheet::new(
                columns(&[("a", Type::DATE, -1)]).expect("good columns"),
                file,
            );
            sheet.add(sent)?;
            sheet.finish()
        };
        assert!(sheet(b"\"2026-12-24\"\n").is_ok());
        assert!(sheet(b"\"2026-12-24\"").is_err());
        assert!(sheet(b"\"2026\n").is_err());
        assert!(sheet(b"\"a\",\"b\"\n").is_err());
        assert!(
            sheet(b"\"\xff\"\n")
                .expect_err("a refusal")
                .contains("encoding")
        );
    }
}
