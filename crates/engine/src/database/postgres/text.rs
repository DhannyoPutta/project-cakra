//! Reads the SQL of a step without a server.
//!
//! The SQL goes inside brackets, so that it can only ask. This file makes sure
//! that it cannot get out of them. For that it has to see the same strings,
//! comments and brackets as PostgreSQL does (`scan.l` in its source). Where
//! versions or settings differ, the SQL is refused.

use std::collections::BTreeMap;
use std::ops::Range;

use crate::database::Text;
use crate::run::Failure;

/// Functions that give something else each time they are called. `now()` is not
/// one of them: it stays the same until the query is over.
const VARYING: &[&str] = &[
    "array_sample",
    "array_shuffle",
    "clock_timestamp",
    "gen_random_bytes",
    "gen_random_uuid",
    "gen_salt",
    "normal_rand",
    "random",
    "random_normal",
    "timeofday",
    "uuid_generate_v1",
    "uuid_generate_v1mc",
    "uuid_generate_v4",
    "uuidv4",
    "uuidv7",
];

/// Functions that change the answer or run SQL that they get as text, where
/// nobody has looked at it. The server is asked about all others, but it says
/// that some of these are harmless.
const REFUSED: &[&str] = &["connectby", "set_config", "xpath_table"];

/// The same, for every function that begins with this.
const REFUSED_BEGINNINGS: &[&str] = &["crosstab", "dblink"];

/// Functions that PostgreSQL marks like those with side effects, but that only
/// read, wait or choose rows.
const HARMLESS: &[&str] = &[
    "bernoulli",
    "pg_database_size",
    "pg_indexes_size",
    "pg_is_in_recovery",
    "pg_last_xact_replay_timestamp",
    "pg_partition_ancestors",
    "pg_partition_tree",
    "pg_relation_size",
    "pg_sleep",
    "pg_sleep_for",
    "pg_sleep_until",
    "pg_stat_statements",
    "pg_table_size",
    "pg_tablespace_size",
    "pg_total_relation_size",
    "setseed",
    "system",
    "system_rows",
    "system_time",
    "timezone",
];

/// PostgreSQL cuts off the rest of a name.
const LONGEST_NAME: usize = 63;

/// What the SQL is made of, as far as it matters here.
#[derive(Debug, Clone, PartialEq, Eq)]
enum Piece {
    /// As PostgreSQL reads it, so in small letters unless it has quotes.
    Name {
        name: String,
        quoted: bool,
    },
    Open(u8),
    Close(u8),
    Dot,
    /// The `;`.
    End,
    /// A value, or a sign such as `+`.
    Other,
}

/// What is known about the SQL before it goes to a server.
#[derive(Debug)]
pub(super) struct Query {
    pub text: Text,
    /// Where the query is in the SQL that was given.
    pub place: Range<usize>,
    /// Every name that could be a function, and where it is first.
    pub calls: BTreeMap<String, usize>,
}

/// The functions that are fine although PostgreSQL warns about them.
pub(super) fn harmless() -> Vec<&'static str> {
    [HARMLESS, VARYING].concat()
}

pub(super) fn cannot_use(name: &str) -> String {
    format!("`{name}` can do more than read, so a step cannot use it")
}

pub(super) fn read(sql: &str) -> Result<Query, Failure> {
    // Some editors put this at the start of a file. PostgreSQL would take it
    // for a part of the first word.
    let start = sql.len() - sql.trim_start_matches('\u{feff}').len();
    let mut reader = Reader { sql, at: start };
    let mut pieces = Vec::new();
    while let Some(piece) = reader.next()? {
        pieces.push(piece);
    }
    let end = one_query(&pieces, sql.len())?;
    let pieces: Vec<_> = pieces.into_iter().filter(|(at, _)| *at < end).collect();
    only_asks(&pieces, start)?;
    brackets(&pieces)?;

    let all = &sql[start..end];
    let start = start + (all.len() - all.trim_ascii_start().len());
    let all = all.trim_ascii();
    let mut query = Query {
        text: Text {
            sql: all.to_owned(),
            ..Text::default()
        },
        place: start..start + all.len(),
        calls: BTreeMap::new(),
    };
    names(&pieces, &mut query)?;
    Ok(query)
}

fn wrong(at: usize, message: impl Into<String>) -> Failure {
    Failure {
        offset: Some(at),
        ..Failure::new(message)
    }
}

/// Returns where the query ends.
fn one_query(pieces: &[(usize, Piece)], length: usize) -> Result<usize, Failure> {
    let mut end = None;
    for (at, piece) in pieces {
        match (piece, end) {
            (Piece::End, None) => end = Some(*at),
            (Piece::End, Some(_)) | (_, None) => {}
            (_, Some(_)) => {
                return Err(wrong(*at, "only one query is possible in a step"));
            }
        }
    }
    Ok(end.unwrap_or(length))
}

/// The server refuses changes too. This explains it before anything is sent.
fn only_asks(pieces: &[(usize, Piece)], start: usize) -> Result<(), Failure> {
    let first = pieces.iter().find(|(_, piece)| *piece != Piece::Open(b'('));
    let Some((at, first)) = first else {
        return Err(wrong(start, "there is no query here"));
    };
    let begins = ["select", "table", "values", "with"];
    match first {
        Piece::Name {
            name,
            quoted: false,
        } if begins.contains(&&name[..]) => Ok(()),
        _ => Err(wrong(
            *at,
            "a step in a database can only ask, so it has to start with SELECT or WITH",
        )),
    }
}

fn brackets(pieces: &[(usize, Piece)]) -> Result<(), Failure> {
    let mut open = Vec::new();
    for (at, piece) in pieces {
        match piece {
            Piece::Open(bracket) => open.push((*at, *bracket)),
            Piece::Close(bracket) => {
                let expected = if *bracket == b')' { b'(' } else { b'[' };
                if open.pop().is_none_or(|(_, bracket)| bracket != expected) {
                    let bracket = char::from(*bracket);
                    return Err(wrong(*at, format!("nothing opens this `{bracket}`")));
                }
            }
            _ => {}
        }
    }
    match open.pop() {
        Some((at, bracket)) => {
            let bracket = char::from(bracket);
            Err(wrong(at, format!("nothing closes this `{bracket}`")))
        }
        None => Ok(()),
    }
}

/// Sorts the names into tables and functions.
fn names(pieces: &[(usize, Piece)], query: &mut Query) -> Result<(), Failure> {
    for (index, (at, piece)) in pieces.iter().enumerate() {
        let Piece::Name { name, quoted } = piece else {
            continue;
        };
        let near = |index: Option<usize>| index.and_then(|i| pieces.get(i)).map(|(_, p)| p);
        let is_behind = near(index.checked_sub(1)) == Some(&Piece::Dot);
        let after = near(Some(index + 1));
        // `t.f` can be the same as `f(t)`.
        if after == Some(&Piece::Open(b'(')) || is_behind {
            function(*at, name, query)?;
        } else if after != Some(&Piece::Dot) {
            // In `sales.orders` neither can be the name of a step.
            *query.text.names.entry(name.clone()).or_default() += 1;
        }
        if name == "tablesample" && !quoted && !is_repeatable(&pieces[index..]) {
            varies(name, query);
        }
    }
    Ok(())
}

/// Whether `TABLESAMPLE method (...)` ends with `REPEATABLE (...)`, and so
/// chooses the same rows every time.
fn is_repeatable(sample: &[(usize, Piece)]) -> bool {
    let mut depth = 0_usize;
    for (index, (_, piece)) in sample.iter().enumerate() {
        match piece {
            Piece::Open(_) => depth += 1,
            Piece::Close(_) => depth = depth.saturating_sub(1),
            _ => continue,
        }
        if depth == 0 {
            let next = sample.get(index + 1).map(|(_, piece)| piece);
            return matches!(next, Some(Piece::Name { name, quoted: false }) if name == "repeatable");
        }
    }
    false
}

fn function(at: usize, name: &str, query: &mut Query) -> Result<(), Failure> {
    let begins = |start: &&str| name.starts_with(start);
    if REFUSED.contains(&name) || REFUSED_BEGINNINGS.iter().any(begins) {
        return Err(wrong(at, cannot_use(name)));
    }
    if VARYING.contains(&name) {
        varies(name, query);
    }
    query.calls.entry(name.to_owned()).or_insert(at);
    Ok(())
}

fn varies(name: &str, query: &mut Query) {
    let known = &mut query.text.varies;
    if !known.iter().any(|known| known == name) {
        known.push(name.to_owned());
    }
}

/// Goes through the SQL from left to right.
struct Reader<'a> {
    sql: &'a str,
    at: usize,
}

impl Reader<'_> {
    /// The next piece and where it begins.
    fn next(&mut self) -> Result<Option<(usize, Piece)>, Failure> {
        self.skip_space()?;
        let start = self.at;
        let Some(first) = self.byte(0) else {
            return Ok(None);
        };
        let piece = match first {
            0 => return Err(wrong(start, "there is a character here that is not text")),
            b'\'' => {
                self.quoted(b'\'', false)?;
                Piece::Other
            }
            b'"' => self.quoted_name()?,
            b'$' => {
                self.dollar_text()?;
                Piece::Other
            }
            b'0'..=b'9' => {
                self.number()?;
                Piece::Other
            }
            b if begins_name(b) => self.word()?,
            _ => {
                self.at += 1;
                match first {
                    b'(' | b'[' => Piece::Open(first),
                    b')' | b']' => Piece::Close(first),
                    b';' => Piece::End,
                    b'.' => Piece::Dot,
                    _ => Piece::Other,
                }
            }
        };
        Ok(Some((start, piece)))
    }

    fn byte(&self, ahead: usize) -> Option<u8> {
        self.sql.as_bytes().get(self.at + ahead).copied()
    }

    fn rest(&self) -> &[u8] {
        &self.sql.as_bytes()[self.at..]
    }

    /// Goes on as long as the bytes are like this.
    fn skip(&mut self, is_part: impl Fn(u8) -> bool) {
        self.at += self.rest().iter().take_while(|b| is_part(**b)).count();
    }

    /// Spaces and comments.
    fn skip_space(&mut self) -> Result<(), Failure> {
        loop {
            self.skip(is_space);
            match (self.byte(0), self.byte(1)) {
                (Some(b'-'), Some(b'-')) => self.line_comment(),
                (Some(b'/'), Some(b'*')) => self.comment()?,
                _ => return Ok(()),
            }
        }
    }

    fn line_comment(&mut self) {
        self.skip(|b| !matches!(b, b'\n' | b'\r'));
    }

    /// Can have others inside.
    fn comment(&mut self) -> Result<(), Failure> {
        let start = self.at;
        let mut depth = 0_usize;
        loop {
            match (self.byte(0), self.byte(1)) {
                (Some(b'/'), Some(b'*')) => {
                    depth += 1;
                    self.at += 2;
                }
                (Some(b'*'), Some(b'/')) => {
                    depth -= 1;
                    self.at += 2;
                    if depth == 0 {
                        return Ok(());
                    }
                }
                (Some(_), _) => self.at += 1,
                (None, _) => return Err(wrong(start, "nothing closes this comment with `*/`")),
            }
        }
    }

    /// Goes past a text or name in quotes. Two quotes in a row are one inside
    /// it.
    fn quoted(&mut self, quote: u8, backslash: bool) -> Result<(), Failure> {
        let start = self.at;
        self.at += 1;
        loop {
            match self.byte(0) {
                Some(b) if b == quote => {
                    self.at += 1;
                    if self.byte(0) != Some(quote) {
                        return Ok(());
                    }
                    self.at += 1;
                }
                Some(b'\\') if backslash => self.at += 2,
                Some(_) => self.at += 1,
                None => return Err(wrong(start, "nothing closes this quote")),
            }
        }
    }

    fn quoted_name(&mut self) -> Result<Piece, Failure> {
        let start = self.at;
        self.quoted(b'"', false)?;
        let name = self.sql[start + 1..self.at - 1].replace("\"\"", "\"");
        named(start, name, true)
    }

    /// A name, a keyword, or the letters in front of a special text.
    fn word(&mut self) -> Result<Piece, Failure> {
        let start = self.at;
        match (self.byte(0), self.byte(1), self.byte(2)) {
            (Some(b'e' | b'E'), Some(b'\''), _) => {
                self.at += 1;
                self.escaped_text()?;
                return Ok(Piece::Other);
            }
            (Some(b'u' | b'U'), Some(b'&'), Some(b'\'')) => {
                self.at += 2;
                self.quoted(b'\'', false)?;
                return Ok(Piece::Other);
            }
            (Some(b'u' | b'U'), Some(b'&'), Some(b'"')) => {
                return Err(wrong(
                    start,
                    "a name cannot begin with `U&` here; write it with its real letters",
                ));
            }
            _ => {}
        }
        self.skip(|b| begins_name(b) || b.is_ascii_digit() || b == b'$');
        let name = self.sql[start..self.at].to_ascii_lowercase();
        named(start, name, false)
    }

    /// `E'...'`, where `\'` does not end the text.
    fn escaped_text(&mut self) -> Result<(), Failure> {
        self.quoted(b'\'', true)?;
        // A second text on the next line belongs to it, and `\` is special there
        // too although nothing shows it.
        self.skip_space()?;
        match self.byte(0) {
            Some(b'\'') => Err(wrong(
                self.at,
                "join this to the text before it with `||`, because of the `E` in front of that",
            )),
            _ => Ok(()),
        }
    }

    /// `$$...$$` or `$word$...$word$`.
    fn dollar_text(&mut self) -> Result<(), Failure> {
        let start = self.at;
        self.at += 1;
        if self.byte(0).is_some_and(|b| b.is_ascii_digit()) {
            return Err(wrong(
                start,
                "Cakrawala has no value to put here; write the value itself",
            ));
        }
        self.skip(|b| b.is_ascii_alphanumeric() || b == b'_');
        // Servers can store other letters in another way, and then two different
        // words could become the same.
        if self.byte(0) != Some(b'$') {
            return Err(wrong(start, "this `$` does not start a text"));
        }
        self.at += 1;
        let mark = &self.sql[start..self.at];
        match self.sql[self.at..].find(mark) {
            Some(end) => {
                self.at += end + mark.len();
                Ok(())
            }
            None => Err(wrong(start, format!("nothing closes this `{mark}`"))),
        }
    }

    /// Older versions read `1e'` or `1a$$` differently, so what comes right after
    /// a number has to be clear.
    fn number(&mut self) -> Result<(), Failure> {
        let start = self.at;
        let digit = |b: u8| b.is_ascii_digit() || b == b'_';
        let special = matches!(self.byte(1), Some(b'x' | b'X' | b'o' | b'O' | b'b' | b'B'));
        if self.byte(0) == Some(b'0') && special {
            self.at += 2;
            self.skip(|b| b.is_ascii_hexdigit() || b == b'_');
        } else {
            self.skip(digit);
            if self.byte(0) == Some(b'.') {
                self.at += 1;
                self.skip(digit);
            }
            if matches!(self.byte(0), Some(b'e' | b'E')) {
                self.at += 1;
                self.at += usize::from(matches!(self.byte(0), Some(b'+' | b'-')));
                if !self.byte(0).is_some_and(|b| b.is_ascii_digit()) {
                    return Err(wrong(start, "this number is not complete"));
                }
                self.skip(digit);
            }
        }
        let unclear = |b: u8| begins_name(b) || matches!(b, b'$' | b'\'' | b'"' | b'.');
        match self.byte(0) {
            Some(b) if unclear(b) => Err(wrong(start, "put a space after this number")),
            _ => Ok(()),
        }
    }
}

fn named(at: usize, name: String, quoted: bool) -> Result<Piece, Failure> {
    if name.len() > LONGEST_NAME {
        return Err(wrong(
            at,
            format!("PostgreSQL cuts off names after {LONGEST_NAME} letters; use a shorter one"),
        ));
    }
    Ok(Piece::Name { name, quoted })
}

/// PostgreSQL takes every character outside ASCII for a letter.
fn begins_name(b: u8) -> bool {
    b.is_ascii_alphabetic() || b == b'_' || !b.is_ascii()
}

fn is_space(b: u8) -> bool {
    matches!(b, b' ' | b'\t' | b'\n' | b'\r' | 0x0b | 0x0c)
}

#[cfg(test)]
mod tests {
    use super::*;

    fn failure(sql: &str) -> Failure {
        match read(sql) {
            Ok(text) => panic!("{sql:?} was accepted: {text:?}"),
            Err(failure) => failure,
        }
    }

    /// The SQL from the place of the mistake on.
    fn fails_at(sql: &str) -> &str {
        &sql[failure(sql).offset.expect("a place")..]
    }

    fn has(sql: &str, name: &str) -> usize {
        read(sql)
            .expect("good SQL")
            .text
            .names
            .get(name)
            .copied()
            .unwrap_or(0)
    }

    #[test]
    fn the_query_is_the_text_without_the_end() {
        for (sql, query) in [
            ("SELECT 1", "SELECT 1"),
            ("  SELECT 1 ;\n", "SELECT 1"),
            ("SELECT 1; -- done; really\n/* ; */ ;", "SELECT 1"),
            ("\u{feff}SELECT 1;", "SELECT 1"),
            ("SELECT 1 -- one\n", "SELECT 1 -- one"),
            ("-- first\nSELECT ';'", "-- first\nSELECT ';'"),
            ("(SELECT 1) UNION (SELECT 2)", "(SELECT 1) UNION (SELECT 2)"),
            ("VALUES (1)", "VALUES (1)"),
            ("TABLE orders", "TABLE orders"),
        ] {
            assert_eq!(read(sql).expect("good SQL").text.sql, query);
            let place = read(sql).expect("good SQL").place;
            assert_eq!(&sql[place], query);
        }
    }

    #[test]
    fn more_than_one_query_is_refused() {
        assert_eq!(fails_at("SELECT 1; DROP TABLE x"), "DROP TABLE x");
        assert_eq!(fails_at("SELECT 1;;SELECT 2"), "SELECT 2");
        assert_eq!(fails_at("SELECT 1; )"), ")");
        assert_eq!(fails_at(""), "");
        assert_eq!(fails_at("-- nothing"), "-- nothing");
        assert_eq!(fails_at(" ; "), " ; ");
    }

    #[test]
    fn only_a_question_is_accepted() {
        for sql in [
            "INSERT INTO x VALUES (1)",
            "COPY x TO STDOUT",
            "(DELETE FROM x)",
            "SET ROLE boss",
            "\"select\" 1",
            "1",
            "EXPLAIN SELECT 1",
        ] {
            let message = failure(sql).message;
            assert!(message.contains("SELECT or WITH"), "{sql}: {message}");
        }
    }

    #[test]
    fn nobody_gets_out_of_the_brackets() {
        for (sql, place) in [
            ("SELECT 1) AS a; DROP TABLE x; --", "DROP TABLE x; --"),
            ("SELECT 1) TO PROGRAM 'rm' --", ") TO PROGRAM 'rm' --"),
            (
                "SELECT 1) AS a UNION SELECT * FROM (SELECT 2",
                ") AS a UNION SELECT * FROM (SELECT 2",
            ),
            ("SELECT (1", "(1"),
            ("SELECT ARRAY[1)", ")"),
            ("SELECT (1]", "]"),
            // An open comment or text would swallow our bracket.
            ("SELECT 1 /*", "/*"),
            ("SELECT 1 /* /* */", "/* /* */"),
            ("SELECT 1 /*/", "/*/"),
            ("SELECT 'a", "'a"),
            ("SELECT 'a''", "'a''"),
            ("SELECT \"a", "\"a"),
            ("SELECT $$a", "$$a"),
            ("SELECT $a$ $b$ $A$", "$a$ $b$ $A$"),
            (r"SELECT E'a\'", r"'a\'"),
            (r"SELECT E'a\", r"'a\"),
        ] {
            assert_eq!(fails_at(sql), place, "{sql}");
        }
    }

    #[test]
    fn a_bracket_after_a_tricky_text_is_seen() {
        // Each begins with something that ends before the bracket, although it
        // may not look like it.
        for start in [
            // `\` is a normal letter here.
            r"'\'",
            r"u&'\'",
            r"b'\'",
            r"x'\'",
            r"n'\'",
            r"date'\'",
            // Here it is not.
            r"E'\\'",
            r"e'\''",
            r"E'\''''",
            // Quotes inside quotes.
            "'a''b'",
            "\"a\"\"b\"",
            "$$'$$",
            "$a$ $b$ $$ $a$",
            "$a$ $$a$",
            "$a$ $a $a$",
            // A comment ends with the line, also with an old kind of line end.
            "1 -- '\r",
            "1 -- /*\n",
            "1 /* /* ' */ */",
            "1 /* -- */",
            "1 /***/",
            "1 //* */ 1",
            "1 +-- '\n 1",
            // This is a name with `$` in it, and not the start of a text.
            "a$$",
            "é$$",
            "a$b$",
        ] {
            let sql = format!("SELECT {start} ) , '$$ \" */' -- (");
            assert!(fails_at(&sql).starts_with(')'), "{sql}");
            let sql = format!("SELECT ({start} )");
            assert!(read(&sql).is_ok(), "{sql}: {:?}", read(&sql));
        }
    }

    #[test]
    fn what_versions_read_differently_is_refused() {
        for sql in [
            // The second text is escaped too, and nothing shows it.
            "SELECT E'a'\n'\\' )'",
            "SELECT E'a' -- b\n '\\' )'",
            // Older versions: a number and then a name or a text.
            r"SELECT 1e'\' )'",
            "SELECT 1a$$ ) $$",
            "SELECT 1e5$$ ) $$",
            "SELECT 1$$ ) $$",
            "SELECT 0x$$ ) $$",
            "SELECT 0b'1'",
            "SELECT 1é",
            r"SELECT 1.e'\' )'",
            r"SELECT .5e'\' )'",
            "SELECT 1FROM x",
            "SELECT U&\"\\0061\"",
            "SELECT $é$ ) $é$",
            "SELECT $1",
            "SELECT $",
            "SELECT 1 \0",
        ] {
            assert!(failure(sql).offset.is_some(), "{sql}");
        }
    }

    #[test]
    fn numbers_are_fine() {
        for number in [
            "1", "1.5", ".5", "1.", "1e5", "1.5E-7", "1_000", "0x1F", "0b101", "0o17", "1.e+3",
            "00", "-1", "1::text", "1+1",
        ] {
            let sql = format!("SELECT {number}, x[1:2]");
            assert!(read(&sql).is_ok(), "{sql}: {:?}", read(&sql));
        }
    }

    #[test]
    fn names_count_as_postgresql_reads_them() {
        let sql = "SELECT a.x, 'daily' FROM Daily AS a -- daily
            JOIN \"Daily\" AS b ON a.id = b.id /* daily */ JOIN daily c USING (id)
            WHERE $$daily$$ <> 'x' AND sum(1) > 0";
        // The end of the comment hides the second one only.
        let sql = sql.replace("-- daily\n", "-- daily\n JOIN daily d USING (id)\n");
        assert_eq!(has(&sql, "daily"), 3);
        assert_eq!(has(&sql, "Daily"), 1);
        assert_eq!(has(&sql, "sum"), 0);
        assert_eq!(has("SELECT * FROM \"a \"\" b\"", "a \" b"), 1);
        assert_eq!(has("SELECT * FROM STRASSE, Straße", "straße"), 1);
    }

    #[test]
    fn a_name_with_a_dot_is_not_a_step() {
        // The first is a schema or another name for a table, the second a table
        // in that schema.
        assert_eq!(has("SELECT daily.x FROM sales.daily", "daily"), 0);
        assert_eq!(has("SELECT daily . x FROM daily", "daily"), 1);
    }

    #[test]
    fn a_name_that_would_be_cut_is_refused() {
        let long = "a".repeat(64);
        assert_eq!(fails_at(&format!("SELECT {long}")), long);
        assert!(read(&format!("SELECT {}", &long[1..])).is_ok());
    }

    #[test]
    fn functions_that_vary_are_found() {
        let varies = |sql: &str| read(sql).expect("good SQL").text.varies;
        assert_eq!(
            varies("SELECT random(), Gen_Random_UUID (), pg_catalog.random(), clock_timestamp()"),
            ["random", "gen_random_uuid", "clock_timestamp"]
        );
        // These stay the same until the query is over.
        assert!(varies("SELECT now(), current_date, statement_timestamp()").is_empty());
        assert!(varies("SELECT random FROM t -- random()").is_empty());
        assert_eq!(
            varies("SELECT * FROM t TABLESAMPLE system (1)"),
            ["tablesample"]
        );
        assert!(varies("SELECT * FROM t TABLESAMPLE system (1) REPEATABLE (7)").is_empty());
        assert_eq!(
            varies("SELECT repeatable FROM t TABLESAMPLE system (1)"),
            ["tablesample"]
        );
        assert_eq!(
            varies("SELECT * FROM t TABLESAMPLE system (50), (SELECT 1) repeatable (x)"),
            ["tablesample"]
        );
        assert_eq!(varies("SELECT (8).gen_random_bytes"), ["gen_random_bytes"]);
        assert_eq!(varies("SELECT t.gen_salt FROM t"), ["gen_salt"]);
    }

    #[test]
    fn every_possible_function_is_known() {
        let sql = "SELECT Abs(1), t.half, (2).sqrt, pg_catalog.\"Odd\" (3), abs(4), plain FROM t";
        let calls = read(sql).expect("good SQL").calls;
        let names: Vec<_> = calls.keys().map(String::as_str).collect();
        assert_eq!(names, ["Odd", "abs", "half", "sqrt"]);
        assert_eq!(calls["abs"], 7);
    }

    #[test]
    fn functions_that_do_more_are_refused() {
        for sql in [
            "SELECT set_config('statement_timeout', '0', false)",
            "SELECT pg_catalog . \"set_config\" /* */ ('a', 'b', true)",
            "SELECT * FROM DBLINK('host=evil', 'SELECT 1') AS t (a int)",
            "SELECT dblink_exec('host=evil', 'SELECT 1')",
            "SELECT * FROM crosstab('SELECT 1') AS t (a int)",
            // PostgreSQL has a second way to write this.
            "SELECT ('host=evil'::text).dblink_connect",
            "SELECT t . \"dblink_connect\" FROM CAST('host=evil' AS text) AS t",
        ] {
            let message = failure(sql).message;
            assert!(message.contains("more than read"), "{sql}: {message}");
        }
        assert!(read("SELECT set_config FROM t").is_ok());
    }
}
