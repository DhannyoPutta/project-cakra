//! Reads the SQL of a step far enough to know that it can go inside brackets
//! and cannot get out of them again.
//!
//! This has to see the same words, quotes and brackets as ClickHouse does.
//! Whatever ClickHouse might read in another way is refused. Comments never
//! reach the server: they are replaced by spaces.

use crate::database::Text;
use crate::run::Failure;

/// Functions that can give something else each time, in lowercase. Taken from
/// the list `system.functions` of ClickHouse 26.8.
const VARYING: &[&str] = &[
    "aiclassify",
    "aiextract",
    "aifilter",
    "aigenerate",
    "airedact",
    "aitranslate",
    "arrayrandomsample",
    "arrayshuffle",
    "arraypartialshuffle",
    "blocknumber",
    "blockserializedsize",
    "blocksize",
    "connection_id",
    "connectionid",
    "curdate",
    "current_date",
    "current_query_id",
    "current_timestamp",
    "currentqueryid",
    "filesystemavailable",
    "filesystemcapacity",
    "filesystemunreserved",
    "fqdn",
    "fullhostname",
    "fuzzbits",
    "fuzzjson",
    "fuzzquery",
    "generaterandom",
    "generaterandomstructure",
    "generateserialid",
    "generatesnowflakeid",
    "generateulid",
    "generateuuidv4",
    "generateuuidv7",
    "hostname",
    "initial_query_id",
    "initial_query_start_time",
    "initialqueryid",
    "initialquerystarttime",
    "localtime",
    "localtimestamp",
    "neighbor",
    "now",
    "now64",
    "nowinblock",
    "nowinblock64",
    "query_id",
    "queryid",
    "rownumberinallblocks",
    "rownumberinblock",
    "runningaccumulate",
    "runningconcurrency",
    "runningdifference",
    "runningdifferencestartingwithfirstvalue",
    "today",
    "transactionid",
    "uptime",
    "utc_timestamp",
    "utctimestamp",
    "yesterday",
    // These depend on the order in which rows arrive.
    "first_value",
    "lag",
    "laginframe",
    "last_value",
    "lead",
    "leadinframe",
    "nth_value",
    "ntile",
    "row_number",
];

/// The same, for names with many endings such as `randUniform` or `anyLastIf`.
/// All from `any` on depend on the order in which rows arrive.
const VARYING_STARTS: &[&str] = &[
    "rand",
    "any",
    "argmax",
    "argmin",
    "array_agg",
    "array_concat_agg",
    "group_concat",
    "grouparray",
    "groupconcat",
    "groupuniqarray",
    "string_agg",
    "topk",
];

/// The clock can also be read without brackets, which looks like a column.
const CLOCK_WORDS: &[&str] = &[
    "current_date",
    "current_timestamp",
    "localtime",
    "localtimestamp",
];

/// What can follow a `*` that stands for all columns.
const AFTER_STAR: &[&str] = &[
    "apply",
    "as",
    "array",
    "except",
    "exclude",
    "fetch",
    "format",
    "from",
    "group",
    "having",
    "ilike",
    "intersect",
    "into",
    "like",
    "limit",
    "not",
    "offset",
    "order",
    "prewhere",
    "qualify",
    "rename",
    "replace",
    "settings",
    "union",
    "where",
    "window",
];

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) enum Kind {
    /// A word without quotes, or something that begins with a digit.
    Word(String),
    /// A name in `"` or backticks, as ClickHouse understands it.
    Name(String),
    /// Text in single quotes or between two `$tag$`.
    Text,
    Sign(u8),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub(super) struct Token {
    pub kind: Kind,
    pub start: usize,
}

impl Token {
    fn is_sign(&self, sign: u8) -> bool {
        self.kind == Kind::Sign(sign)
    }

    fn is_word(&self, word: &str) -> bool {
        matches!(&self.kind, Kind::Word(found) if found.eq_ignore_ascii_case(word))
    }

    fn is_any_word(&self, words: &[&str]) -> bool {
        words.iter().any(|word| self.is_word(word))
    }

    /// The name of a table, a column or a function, and also every keyword. A
    /// name such as `2026_orders` needs no quotes in ClickHouse.
    pub fn name(&self) -> Option<&str> {
        match &self.kind {
            Kind::Word(word) if word.bytes().any(|byte| !byte.is_ascii_digit()) => Some(word),
            Kind::Name(name) => Some(name),
            _ => None,
        }
    }
}

fn refuse(message: impl Into<String>, offset: usize) -> Failure {
    let mut failure = Failure::new(message);
    failure.offset = Some(offset);
    failure
}

pub(super) fn read(sql: &str) -> Result<Text, Failure> {
    let (mut clean, tokens) = split(sql)?;
    let end = tokens.iter().position(|token| token.is_sign(b';'));
    let (tokens, rest) = tokens.split_at(end.unwrap_or(tokens.len()));
    if let Some(second) = rest.iter().find(|token| !token.is_sign(b';')) {
        return Err(refuse(
            "a step can have only one query, and here a second one begins",
            second.start,
        ));
    }
    if let Some(end) = rest.first() {
        clean.truncate(end.start);
    }
    clean.truncate(clean.trim_end().len());
    check_brackets(tokens)?;
    check_beginning(tokens)?;
    check_clauses(tokens)?;

    let mut text = Text {
        sql: clean,
        ..Text::default()
    };
    for name in names(tokens) {
        *text.names.entry(name).or_default() += 1;
    }
    for (at, token) in tokens.iter().enumerate() {
        let Some(name) = token.name() else { continue };
        let next = |ahead: usize| tokens.get(at + ahead);
        let before = at.checked_sub(1).map(|at| &tokens[at]);
        if before.is_some_and(can_be_before_a_table)
            && !next(1).is_some_and(|next| next.is_sign(b'.') || next.is_sign(b'('))
        {
            text.tables.insert(name.to_owned());
        }
        if next(1).is_some_and(|next| next.is_word("as"))
            && next(2).is_some_and(|next| next.is_sign(b'('))
        {
            text.made.insert(name.to_owned());
        }
        let lower = name.to_ascii_lowercase();
        let is_called = tokens.get(at + 1).is_some_and(|next| next.is_sign(b'('));
        let varies = match is_called {
            true => {
                VARYING.contains(&lower.as_str())
                    || VARYING_STARTS.iter().any(|start| lower.starts_with(start))
            }
            false => CLOCK_WORDS.contains(&lower.as_str()) && matches!(token.kind, Kind::Word(_)),
        };
        if varies && !text.varies.iter().any(|known| known == name) {
            text.varies.push(name.to_owned());
        }
    }
    Ok(text)
}

/// Takes the SQL apart. Also gives it back with spaces instead of comments, so
/// that every byte keeps its place.
pub(super) fn split(sql: &str) -> Result<(String, Vec<Token>), Failure> {
    let bytes = sql.as_bytes();
    let mut clean = String::with_capacity(sql.len());
    let mut tokens = Vec::new();
    let mut at = 0;
    while let Some(letter) = sql[at..].chars().next() {
        let start = at;
        let next = bytes.get(at + 1).copied();
        // Set if this part is left out of what the server gets.
        let mut is_blank = false;
        match letter {
            ' ' | '\t' | '\n' | '\r' | '\x0b' | '\x0c' => at += 1,
            '-' if next == Some(b'-') => {
                at = end_of_line(bytes, at);
                is_blank = true;
            }
            '#' if matches!(next, Some(b' ' | b'!')) => {
                at = end_of_line(bytes, at);
                is_blank = true;
            }
            '/' if next == Some(b'*') => {
                at = end_of_comment(bytes, at)
                    .ok_or_else(|| refuse("this comment has no `*/` at its end", start))?;
                is_blank = true;
            }
            '\'' | '"' | '`' => {
                let (end, value) = quoted(sql, at)?;
                at = end;
                let kind = match letter {
                    '\'' => Kind::Text,
                    _ => Kind::Name(value),
                };
                tokens.push(Token { kind, start });
            }
            '$' => {
                at = end_of_dollars(sql, at)?;
                tokens.push(Token {
                    kind: Kind::Text,
                    start,
                });
            }
            'a'..='z' | 'A'..='Z' | '0'..='9' | '_' => {
                at += bytes[at..]
                    .iter()
                    .take_while(|b| b.is_ascii_alphanumeric() || **b == b'_')
                    .count();
                let word = &sql[start..at];
                let mut kind = Kind::Word(word.to_owned());
                match bytes.get(at) {
                    Some(b'\'') if matches!(word, "x" | "X" | "b" | "B") => {
                        at = end_of_bytes(word, bytes, at)?;
                        kind = Kind::Text;
                    }
                    Some(b'\'' | b'"' | b'`' | b'$') => {
                        return Err(refuse(
                            format!("put a space after `{word}`, or quotes around the whole name"),
                            at,
                        ));
                    }
                    _ => {}
                }
                tokens.push(Token { kind, start });
            }
            '(' | ')' | '[' | ']' | '{' | '}' | ',' | ';' | '.' | '*' | '+' | '-' | '/' | '%'
            | '=' | '!' | '<' | '>' | '?' | ':' | '|' | '@' => {
                at += 1;
                tokens.push(Token {
                    kind: Kind::Sign(bytes[start]),
                    start,
                });
            }
            // Spaces that come along when copying from a web page, and the mark
            // that some editors on Windows put at the start of a file.
            _ if letter.is_whitespace() || (letter == '\u{feff}' && at == 0) => {
                at += letter.len_utf8();
                is_blank = true;
            }
            _ => return Err(refuse(strange(letter), at)),
        }
        match is_blank {
            true => clean.extend(sql[start..at].bytes().map(|byte| match byte {
                b'\n' => '\n',
                _ => ' ',
            })),
            false => clean.push_str(&sql[start..at]),
        }
    }
    Ok((clean, tokens))
}

fn strange(letter: char) -> String {
    match letter {
        '‘' | '’' | '‚' => "ClickHouse needs a straight quote `'` here".to_owned(),
        '“' | '”' | '„' => "ClickHouse needs a straight quote `\"` here".to_owned(),
        '\u{2212}' | '\u{2013}' | '\u{2014}' => "this is a dash and not a minus `-`".to_owned(),
        '#' => "a comment with `#` needs a space after it".to_owned(),
        _ if letter.is_alphabetic() => {
            format!("a name with `{letter}` has to be in backticks, such as `` `{letter}` ``")
        }
        _ if letter.is_ascii_graphic() => format!("`{letter}` has no meaning here in ClickHouse"),
        _ => format!(
            "there is a character here that cannot be in SQL (U+{:04X})",
            u32::from(letter)
        ),
    }
}

/// Only `\n` ends a line for ClickHouse, and not `\r`.
fn end_of_line(bytes: &[u8], at: usize) -> usize {
    let length = bytes[at..].iter().position(|byte| *byte == b'\n');
    length.map_or(bytes.len(), |length| at + length)
}

/// One comment can be inside another.
fn end_of_comment(bytes: &[u8], mut at: usize) -> Option<usize> {
    let mut depth = 0;
    loop {
        match bytes.get(at..at + 2)? {
            b"/*" => {
                depth += 1;
                at += 2;
            }
            b"*/" => {
                depth -= 1;
                at += 2;
                if depth == 0 {
                    return Some(at);
                }
            }
            _ => at += 1,
        }
    }
}

/// Where the quotes that open at `at` end, and what is in them.
fn quoted(sql: &str, at: usize) -> Result<(usize, String), Failure> {
    let quote = char::from(sql.as_bytes()[at]);
    let mut value = String::new();
    let mut letters = sql[at + 1..].char_indices().peekable();
    while let Some((place, letter)) = letters.next() {
        let place = at + 1 + place;
        match letter {
            '\0' => return Err(refuse(strange(letter), place)),
            '\\' => match letters.next() {
                Some((_, '\0')) => return Err(refuse(strange('\0'), place + 1)),
                Some((_, letter)) => value.push(match letter {
                    'n' => '\n',
                    't' => '\t',
                    'r' => '\r',
                    other => other,
                }),
                None => break,
            },
            _ if letter == quote => match letters.peek() {
                Some((_, next)) if *next == quote => {
                    letters.next();
                    value.push(quote);
                }
                _ => return Ok((place + 1, value)),
            },
            _ => value.push(letter),
        }
    }
    Err(refuse(format!("this `{quote}` is never closed"), at))
}

/// `x'41'` and `b'0101'`. A backslash means nothing in there, so only digits are
/// let through.
fn end_of_bytes(word: &str, bytes: &[u8], quote: usize) -> Result<usize, Failure> {
    let digits = bytes[quote + 1..]
        .iter()
        .take_while(|byte| match word {
            "b" | "B" => matches!(byte, b'0' | b'1'),
            _ => byte.is_ascii_hexdigit(),
        })
        .count();
    let end = quote + 1 + digits;
    match (bytes.get(end), bytes.get(end + 1)) {
        (Some(b'\''), next) if next != Some(&b'\'') => Ok(end + 1),
        _ => Err(refuse("only digits can be in these quotes", quote)),
    }
}

/// Text such as `$tag$ it's $tag$`.
fn end_of_dollars(sql: &str, at: usize) -> Result<usize, Failure> {
    let problem = || refuse("this `$` does not belong to a text such as `$$text$$`", at);
    let tag = sql[at + 1..]
        .bytes()
        .take_while(|byte| byte.is_ascii_alphanumeric() || *byte == b'_')
        .count();
    let inside = at + 1 + tag + 1;
    if sql.as_bytes().get(inside - 1) != Some(&b'$') {
        return Err(problem());
    }
    let length = sql[inside..].find(&sql[at..inside]).ok_or_else(problem)?;
    if let Some(place) = sql[inside..inside + length].find('\0') {
        return Err(refuse(strange('\0'), inside + place));
    }
    let end = inside + length + (inside - at);
    match sql.as_bytes().get(end) {
        Some(b'$') => Err(problem()),
        _ => Ok(end),
    }
}

fn check_brackets(tokens: &[Token]) -> Result<(), Failure> {
    let mut open: Vec<(u8, usize)> = Vec::new();
    for token in tokens {
        let Kind::Sign(sign) = token.kind else {
            continue;
        };
        let opener = match sign {
            b'(' | b'[' | b'{' => {
                open.push((sign, token.start));
                continue;
            }
            b')' => b'(',
            b']' => b'[',
            b'}' => b'{',
            _ => continue,
        };
        let sign = char::from(sign);
        match open.pop() {
            Some((found, _)) if found == opener => {}
            Some((found, _)) => {
                return Err(refuse(
                    format!("this `{sign}` closes a `{}`", char::from(found)),
                    token.start,
                ));
            }
            None => {
                return Err(refuse(format!("this `{sign}` closes nothing"), token.start));
            }
        }
    }
    match open.pop() {
        Some((sign, start)) => Err(refuse(
            format!("this `{}` is never closed", char::from(sign)),
            start,
        )),
        None => Ok(()),
    }
}

fn check_beginning(tokens: &[Token]) -> Result<(), Failure> {
    let first = tokens.iter().find(|token| !token.is_sign(b'('));
    match first {
        Some(first) if first.is_any_word(&["select", "with", "from"]) => Ok(()),
        Some(first) => Err(refuse(
            "a step in ClickHouse can only read, so it has to be a single SELECT",
            first.start,
        )),
        None => Err(Failure::new("there is no SQL in this step")),
    }
}

/// Parts that ClickHouse allows at the end of a query, but not in a step.
fn check_clauses(tokens: &[Token]) -> Result<(), Failure> {
    let mut depth = 0;
    for (at, token) in tokens.iter().enumerate() {
        match token.kind {
            Kind::Sign(b'(' | b'[' | b'{') => depth += 1,
            Kind::Sign(b')' | b']' | b'}') => depth -= 1,
            _ => {}
        }
        let next = tokens.get(at + 1);
        let after = tokens.get(at + 2);
        // `FROM format AS f` is a table with that name.
        let is_clause = at > 0
            && match &tokens[at - 1] {
                before if before.is_any_word(&["as", "from", "join", "select"]) => false,
                before => !matches!(before.kind, Kind::Sign(sign) if !b")]}*".contains(&sign)),
            };
        // A setting can also be without a value, as in `SETTINGS final`.
        let sets = after.is_some_and(|after| after.is_sign(b'='))
            || is_clause && after.is_none_or(|after| after.is_sign(b',') || after.is_sign(b')'));
        if token.is_word("settings") && next.is_some_and(|next| next.name().is_some()) && sets {
            return Err(refuse(
                "leave out `SETTINGS`: only the limits of your own login count here",
                token.start,
            ));
        }
        if token.is_word("into") && next.is_some_and(|next| next.is_word("outfile")) {
            return Err(refuse(
                "leave out `INTO OUTFILE`: the result of a step is saved anyway",
                token.start,
            ));
        }
        if depth == 0
            && token.is_word("format")
            && is_clause
            && next.is_some_and(|next| next.name().is_some())
            && after.is_none()
        {
            return Err(refuse(
                "leave out `FORMAT`: the result of a step is saved as a table",
                token.start,
            ));
        }
    }
    Ok(())
}

/// Commas are also between columns, so this says yes too often.
fn can_be_before_a_table(token: &Token) -> bool {
    token.is_any_word(&["from", "global", "in", "join", "table"])
        || token.is_sign(b',')
        || token.is_sign(b'(')
}

/// Every name that is not the name of a function. `shop.orders` is one name.
fn names(tokens: &[Token]) -> Vec<String> {
    let mut names = Vec::new();
    let mut at = 0;
    while let Some(token) = tokens.get(at) {
        at += 1;
        let Some(name) = token.name() else { continue };
        let mut whole = name.to_owned();
        while tokens.get(at).is_some_and(|dot| dot.is_sign(b'.'))
            && let Some(part) = tokens.get(at + 1).and_then(Token::name)
        {
            whole.push('.');
            whole.push_str(part);
            at += 2;
        }
        if !tokens.get(at).is_some_and(|next| next.is_sign(b'(')) {
            names.push(whole);
        }
    }
    names
}

/// Whether some `*` could mean all columns, or `COLUMNS('...')` picks them.
pub(super) fn has_star(tokens: &[Token]) -> bool {
    tokens.iter().enumerate().any(|(at, token)| {
        if token.is_word("columns") {
            return true;
        }
        if !token.is_sign(b'*') {
            return false;
        }
        let before = at.checked_sub(1).map(|at| &tokens[at]);
        let next = tokens.get(at + 1);
        // `count(*)` reads no column.
        if at >= 2
            && tokens[at - 1].is_sign(b'(')
            && tokens[at - 2].is_word("count")
            && next.is_some_and(|next| next.is_sign(b')'))
        {
            return false;
        }
        let ends_a_value = before.is_some_and(|before| match &before.kind {
            Kind::Word(_) => !before.is_any_word(&["all", "distinct", "select"]),
            Kind::Name(_) | Kind::Text => true,
            Kind::Sign(sign) => b")]}".contains(sign),
        });
        let begins_a_value = next.is_some_and(|next| match &next.kind {
            Kind::Word(_) => !next.is_any_word(AFTER_STAR),
            Kind::Name(_) | Kind::Text => true,
            Kind::Sign(sign) => b"([{-".contains(sign),
        });
        !(ends_a_value && begins_a_value) && !passes_on(tokens, at)
    })
}

/// Whether the `*` at this place only takes what a query inside this one has
/// picked: `SELECT * FROM (SELECT ...)`, or a name from `WITH`. No if in doubt.
fn passes_on(tokens: &[Token], star: usize) -> bool {
    let is_whole = |at: usize| tokens[at].is_any_word(&["select", "distinct"]);
    if !star.checked_sub(1).is_some_and(is_whole)
        || !tokens.get(star + 1).is_some_and(|t| t.is_word("from"))
    {
        return false;
    }
    let source = star + 2;
    let mut at = match tokens.get(source) {
        Some(token) if token.is_sign(b'(') => match closing(tokens, source) {
            Some(end) => end + 1,
            None => return false,
        },
        Some(token) if token.name().is_some_and(|name| is_made(tokens, star, name)) => source + 1,
        _ => return false,
    };
    // Its own name can follow. After a comma, there would be a second source.
    let is_word = |at: usize| tokens.get(at).is_some_and(|token| token.name().is_some());
    if tokens.get(at).is_some_and(|token| token.is_word("as")) {
        at += 1;
    }
    if is_word(at) {
        at += 1;
    }
    if !is_word(at) && tokens.get(at).is_some_and(|token| !token.is_sign(b')')) {
        return false;
    }
    // The same for a join, wherever it is. The word before could be one too.
    let end = tokens.len();
    let mut at = at - 1;
    while at < end && !tokens[at].is_sign(b')') {
        if tokens[at].is_word("join") {
            return false;
        }
        at = match tokens[at].is_sign(b'(') {
            true => closing(tokens, at).unwrap_or(end),
            false => at,
        } + 1;
    }
    true
}

/// Whether `WITH name AS (...)` ended before this place. Inside of it, the same
/// name means a table of the database.
fn is_made(tokens: &[Token], place: usize, name: &str) -> bool {
    (0..place).any(|at| {
        tokens[at].name() == Some(name)
            && tokens[at + 1].is_word("as")
            && tokens[at + 2].is_sign(b'(')
            && closing(tokens, at + 2).is_some_and(|end| end < place)
    })
}

/// The bracket that closes the one at this place.
fn closing(tokens: &[Token], open: usize) -> Option<usize> {
    let mut depth = 0;
    (open..tokens.len()).find(|at| {
        match tokens[*at].kind {
            Kind::Sign(b'(') => depth += 1,
            Kind::Sign(b')') => depth -= 1,
            _ => {}
        }
        depth == 0
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn clean(sql: &str) -> String {
        read(sql).expect(sql).sql
    }

    fn problem(sql: &str) -> Failure {
        read(sql).expect_err(sql)
    }

    #[test]
    fn a_query_stays_the_same() {
        for sql in [
            "SELECT 1",
            "WITH 1 AS x SELECT x",
            "FROM orders SELECT count()",
            "(SELECT 1) UNION ALL (SELECT 2)",
            "SELECT 'it''s \\' (', \"a\\\"(\", `b``(` FROM t",
            "SELECT $$it's ($$, $a_1$ $b$ ) $a_1$",
            "SELECT x'41', b'01', 1e-5, 0x1F, 1_000, .5",
            "SELECT [1, 2][1], {'a': 1}, t.1, a -> b, a::Int8 FROM t",
            "SELECT 'é ( ‘' AS `é`",
            "SELECT format, settings FROM format AS f WHERE settings = 1",
            "SELECT settings a, 1 FROM format",
            "SELECT format('{}', a) FROM t",
        ] {
            assert_eq!(clean(sql), sql);
        }
    }

    #[test]
    fn comments_and_the_last_semicolon_go_and_places_stay() {
        assert_eq!(clean("SELECT 1; -- done"), "SELECT 1");
        assert_eq!(clean("SELECT 1 ; ; /* end */\n"), "SELECT 1");
        assert_eq!(clean("SELECT 1 -- )\n, 2"), "SELECT 1     \n, 2");
        assert_eq!(clean("SELECT 1 # )\n, 2"), "SELECT 1    \n, 2");
        assert_eq!(
            clean("SELECT/* a /* ( */ é */1"),
            format!("SELECT{}1", " ".repeat(18))
        );
        // `\r` does not end a comment.
        assert_eq!(clean("SELECT 1 -- a\r) b"), "SELECT 1");
        assert_eq!(clean("\u{feff}SELECT\u{a0}1"), "   SELECT  1");
    }

    #[test]
    fn nothing_gets_out_of_the_brackets() {
        for (sql, offset) in [
            ("SELECT 1) UNION ALL (SELECT 2", 8),
            ("SELECT 1)", 8),
            ("SELECT (1", 7),
            ("SELECT (1]", 9),
            ("SELECT 1; DROP TABLE t", 10),
            ("SELECT 1;) x", 9),
            // A quote or comment that ClickHouse sees and we do not, or the
            // other way round.
            ("SELECT 'a\\'", 7),
            ("SELECT 'a", 7),
            ("SELECT \"a\\\"", 7),
            ("SELECT `a", 7),
            ("SELECT 1 /* a", 9),
            ("SELECT 1 /* /* */ ) x", 9),
            ("SELECT 1 /*/", 9),
            ("SELECT ‘) x’", 7),
            ("SELECT “) x”", 7),
            ("SELECT 1 #)", 9),
            ("SELECT x'\\') , '1'", 8),
            ("SELECT x'41''42'", 8),
            ("SELECT b'12'", 8),
            ("SELECT a'\\'", 8),
            ("SELECT $a$ ) $b$", 7),
            ("SELECT $a b$ ) $a b$", 7),
            ("SELECT $é$ ) $é$", 7),
            ("SELECT a$b$ ) $b$", 8),
            ("SELECT $$a$$$", 7),
            ("SELECT 1 \\G", 9),
            ("SELECT 1 \0) x", 9),
            ("SELECT 'a\0'", 9),
            ("SELECT 'a\\\0'", 10),
            ("SELECT $$\0$$", 9),
            ("SELECT 1 \u{200b}", 9),
            ("SELECT 1 −− 2", 9),
        ] {
            assert_eq!(problem(sql).offset, Some(offset), "{sql:?}");
        }
    }

    #[test]
    fn only_queries_that_read() {
        for sql in [
            "INSERT INTO t SELECT 1",
            "BACKUP TABLE t TO Disk('a', 'b')",
            "EXPLAIN SELECT 1",
            "((KILL QUERY WHERE 1))",
            "SET readonly = 0",
        ] {
            assert!(problem(sql).message.contains("only read"), "{sql}");
        }
        for sql in ["", "  -- nothing\n", ";"] {
            assert!(problem(sql).message.contains("no SQL"), "{sql}");
        }
    }

    #[test]
    fn the_end_of_a_query_belongs_to_cakrawala() {
        for (sql, word) in [
            ("SELECT 1 SETTINGS max_threads = 1", "SETTINGS"),
            ("SELECT 1 SETTINGS final, readonly = 0", "SETTINGS"),
            ("SELECT * FROM (SELECT 1 SETTINGS final)", "SETTINGS"),
            (
                "SELECT * FROM (SELECT 1 settings/**/readonly=0)",
                "SETTINGS",
            ),
            ("SELECT 1 FORMAT JSON", "FORMAT"),
            ("SELECT * FROM t FORMAT CSV;", "FORMAT"),
            ("SELECT 1 INTO OUTFILE 'a'", "INTO OUTFILE"),
        ] {
            let failure = problem(sql);
            assert!(failure.message.contains(word), "{sql}");
            assert!(failure.offset.is_some());
        }
    }

    #[test]
    fn names_are_counted() {
        let text = read(
            "SELECT d.day, sum(\"a b\") FROM daily AS d JOIN shop.`daily` ON 'daily' = 1 -- daily\n
             WHERE 1 IN daily AND daily(1) = 2 AND 2026_orders.x = 1.5 AND `a``\\`b`",
        )
        .expect("read");
        let count = |name: &str| text.names.get(name).copied().unwrap_or(0);
        assert_eq!(count("daily"), 2);
        assert_eq!(count("shop.daily"), 1);
        assert_eq!(count("a b"), 1);
        assert_eq!(count("a``b"), 1);
        assert_eq!(count("d.day"), 1);
        assert_eq!(count("2026_orders.x"), 1);
        assert_eq!(count("sum"), 0);
        assert_eq!(count("Daily"), 0);
    }

    #[test]
    fn functions_that_vary_are_named_once() {
        let varies = |sql| read(sql).expect("read").varies;
        assert_eq!(
            varies("SELECT rand(), rand(), NOW(), randUniform(1, 2), generateUUIDv4()"),
            ["rand", "NOW", "randUniform", "generateUUIDv4"]
        );
        assert_eq!(
            varies("SELECT rowNumberInAllBlocks(), groupArrayIf(a, b), current_date"),
            ["rowNumberInAllBlocks", "groupArrayIf", "current_date"]
        );
        assert!(varies("SELECT now, 'rand()', sum(rand) FROM t").is_empty());
    }

    #[test]
    fn tables_and_names_from_with_are_found() {
        let text = read(
            "WITH a AS (SELECT 1), 2 AS two SELECT x.y FROM a JOIN \"b\" ON n = o, c, shop.d \
             WHERE n IN e AND m IN (f) AND count(g) > h AND numbers(3)",
        )
        .expect("good");
        let tables: Vec<&str> = text.tables.iter().map(|name| &name[..]).collect();
        // `g` is not one, but cannot be told apart. No step can be called `SELECT`.
        assert_eq!(tables, ["SELECT", "a", "b", "c", "e", "f", "g"]);
        assert_eq!(Vec::from_iter(text.made), ["a"]);
    }

    #[test]
    fn a_star_is_not_always_a_star() {
        let star = |sql| has_star(&split(sql).expect("split").1);
        for sql in [
            "SELECT * FROM t",
            "SELECT t.* FROM t",
            "SELECT a, * EXCEPT (b) FROM t",
            "SELECT DISTINCT ON (a) * FROM t",
            "SELECT COLUMNS('a') FROM t",
            "FROM t SELECT *",
            "SELECT * FROM (SELECT * FROM t)",
            "SELECT * FROM (SELECT a FROM t) AS x JOIN u USING (a)",
            "SELECT * FROM (SELECT a FROM t) JOIN u USING (a)",
            "SELECT * FROM (SELECT a FROM t) AS x LEFT JOIN (SELECT b FROM t) AS y ON a = b",
            "SELECT * FROM (SELECT a FROM t) AS x, u",
            "SELECT * FROM (SELECT a FROM t), u",
            "SELECT u.*, x.a FROM (SELECT a FROM t) AS x, u",
            "WITH x AS (SELECT a FROM t) SELECT * FROM x, u",
            "WITH x AS (SELECT a FROM t) SELECT * FROM x.t",
            "WITH x AS (SELECT * FROM x) SELECT a FROM x",
            "SELECT * FROM x",
        ] {
            assert!(star(sql), "{sql}");
        }
        for sql in [
            "SELECT count(*) FROM t",
            "SELECT a * b, 2 * (a), (a) * -1, `a` * `b` FROM t",
            // What is inside has picked the columns.
            "SELECT * FROM (SELECT a FROM t) AS result",
            "SELECT DISTINCT * FROM (SELECT a FROM t) WHERE a IN (1, 2) ORDER BY a, b",
            "(SELECT * FROM (SELECT a FROM t))",
            "WITH \"x\" AS (SELECT a FROM t) SELECT * FROM x WHERE a = 1 LIMIT 5",
            "WITH x AS (SELECT a FROM x) SELECT * FROM (SELECT * FROM x AS y) AS result",
        ] {
            assert!(!star(sql), "{sql}");
        }
    }
}
