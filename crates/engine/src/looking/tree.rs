//! JSON as branches: one value, or one in each line. The first time, all of it is read once: which
//! fields there are, how many have them, and where the long lists are in the file. After that, any
//! branch is there at once, also in the middle of a very large file.

use std::collections::HashMap;

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::json::{
    Broken, FOLLOWS, Hear, Kind, LONGEST, Mode, Next, Parser, lossy, number_of, words_of,
};
use super::{Is, Look, No, Reader, Shape, is_text};
use crate::things::Thing;

pub(super) const READER: Reader = Reader {
    kind: "tree",
    words: "JSON",
    shape: Shape::Tree,
    is,
    about: |_| Ok(json!({})),
    read,
};

fn is(thing: &Thing) -> Is {
    let start = without_mark(&thing.start);
    let first = start.iter().find(|byte| !byte.is_ascii_whitespace());
    if !matches!(first, Some(b'{' | b'[')) || !is_text(thing) {
        return Is::No;
    }
    let mut parser = Parser::new(0, Mode::One);
    let fed = parser.feed(start, &mut Nobody);
    // `[1234] INFO` and `{} of them` are text.
    let is_apart = |broken: &Broken| {
        let between = &start[parser.ended as usize..broken.at as usize];
        let inside = first.and_then(|first| {
            let mut inside = start.iter().skip_while(|byte| *byte != first).skip(1);
            inside.find(|byte| !byte.is_ascii_whitespace())
        });
        between.contains(&b'\n') || first == Some(&b'{') && inside == Some(&b'"')
    };
    match fed {
        Ok(_) => Is::Sure("it begins like JSON"),
        // A value in each line.
        Err(broken) if broken.why == FOLLOWS && is_apart(&broken) => {
            Is::Sure("its first value is JSON")
        }
        Err(_) if thing.ending.starts_with("json") => Is::Maybe,
        Err(_) => Is::No,
    }
}

/// Windows puts three bytes in front of a text.
fn without_mark(start: &[u8]) -> &[u8] {
    start.strip_prefix(b"\xef\xbb\xbf").unwrap_or(start)
}

struct Nobody;

impl Hear for Nobody {
    fn key(&mut self, _: u64, _: &[u8]) {}
    fn open(&mut self, _: u64, _: bool) -> Next {
        Next::On
    }
    fn close(&mut self, _: u64) -> Next {
        Next::On
    }
    fn plain(&mut self, _: u64, _: u64, _: Kind, _: &[u8]) -> Next {
        Next::On
    }
    fn broken(&mut self, _: u64, _: u64, _: &'static str) -> Next {
        Next::On
    }
}

#[derive(Deserialize)]
#[serde(tag = "is", rename_all = "snake_case", deny_unknown_fields)]
enum Ask {
    /// All fields that there are, and how many have them.
    Sum,
    /// What is in the branch that begins at this byte, from the `from`th on. Without `at`, the
    /// value of the file itself, or one for each line.
    Children {
        at: Option<u64>,
        #[serde(default)]
        from: u64,
        most: usize,
    },
    /// All of a value, as it stands in the file.
    Value { at: u64 },
    /// The next one after this byte, or the last one before it.
    Find {
        from: Option<u64>,
        #[serde(default)]
        back: bool,
        #[serde(flatten)]
        wanted: Wanted,
    },
}

/// What somebody looks for. All of it has to fit.
#[derive(Debug, Default, Deserialize)]
#[serde(default)]
struct Wanted {
    /// In a key or in a value.
    words: String,
    /// The number of a field in the list of all of them.
    field: Option<usize>,
    kind: Option<Kind>,
    /// Those that do not have the field.
    is_missing: bool,
}

const WINDOW: u64 = 256 * 1024;
const MOST_CHILDREN: usize = 1000;
/// So much of a value is sent when all of it is asked for.
const MOST_VALUE: u64 = 64 * 1024;
/// A line of a branch has so many letters.
const SHORT: usize = 300;

fn read(look: &Look<'_>) -> Result<Value, No> {
    let ask = look.asked()?;
    let index = look.kept("tree", Index::size, || {
        look.may_read(look.thing.bytes)?;
        Index::of(look)
    })?;
    match ask {
        Ask::Sum => Ok(index.said.clone()),
        Ask::Children { at, from, most } => index.children(look, at, from, most.min(MOST_CHILDREN)),
        Ask::Value { at } => value(look, at),
        Ask::Find { from, back, wanted } => index.find(look, from, back, wanted),
    }
}

/// Goes on from where the parser is until somebody has enough. Says where the file stops being
/// JSON. In a file with a value in each line, the next line is JSON again.
fn walk(
    look: &Look<'_>,
    parser: &mut Parser,
    is_lines: bool,
    hear: &mut dyn Hear,
) -> Result<Option<Broken>, No> {
    let (mut from, mut part) = (parser.at, Vec::new());
    loop {
        look.go_on()?;
        let known = parser.at.checked_sub(from);
        if known.is_none_or(|known| known >= part.len() as u64) {
            from = parser.at;
            part = look.thing.part(from, WINDOW)?;
        }
        let done = match part.is_empty() {
            true => parser.finish(hear).map(|()| Next::Stop),
            false => parser.feed(&part[(parser.at - from) as usize..], hear),
        };
        match done {
            Ok(Next::Stop) => {
                // One line is over, and somebody wants the next one.
                return Ok(None);
            }
            Ok(_) => {}
            Err(broken) if !is_lines => return Ok(Some(broken)),
            Err(broken) => {
                // What broke can begin in the part before this one, but it is all on one line.
                let after = broken.at.saturating_sub(from).min(part.len() as u64);
                let end = part[after as usize..]
                    .iter()
                    .position(|byte| *byte == b'\n');
                let end = match end {
                    Some(end) => from + after + end as u64,
                    None => end_of_line(look, from + part.len() as u64)?,
                };
                let next = hear.broken(parser.began.min(broken.at), end, broken.why);
                if next == Next::Stop || end >= look.thing.bytes {
                    return Ok(None);
                }
                parser.again(end + 1);
            }
        }
    }
}

/// Where the line ends that has this byte.
fn end_of_line(look: &Look<'_>, from: u64) -> Result<u64, No> {
    let mut at = from;
    look.each(from, &mut |piece| {
        let end = piece.iter().position(|byte| *byte == b'\n');
        at += end.unwrap_or(piece.len()) as u64;
        Ok(end.is_none())
    })?;
    Ok(at)
}

/// One field, the same in all branches of the same kind, such as `drink` in all `items` of all
/// orders.
#[derive(Default)]
struct Field {
    parent: usize,
    /// Nothing for those that stand in a list.
    name: Option<Vec<u8>>,
    /// The fields in it, by their names, and those in its lists.
    fields: HashMap<Vec<u8>, usize>,
    items: Option<usize>,
    kinds: Kinds,
    bytes: u64,
    values: HashMap<Vec<u8>, u64>,
    has_more_values: bool,
    low: Option<f64>,
    high: Option<f64>,
    sum: f64,
    counted: u64,
}

#[derive(Debug, Default, Clone, Copy, Serialize)]
struct Kinds {
    object: u64,
    list: u64,
    text: u64,
    number: u64,
    yes_no: u64,
    null: u64,
}

impl Kinds {
    fn add(&mut self, kind: Kind) {
        *match kind {
            Kind::Object => &mut self.object,
            Kind::List => &mut self.list,
            Kind::Text => &mut self.text,
            Kind::Number => &mut self.number,
            Kind::YesNo => &mut self.yes_no,
            Kind::Null => &mut self.null,
            Kind::Broken => return,
        } += 1;
    }

    fn all(self) -> u64 {
        self.object + self.list + self.text + self.number + self.yes_no + self.null
    }
}

/// More fields than that are not told apart. Then the names of the fields are data themselves.
const MOST_FIELDS: usize = 3000;
/// So many different values of one field are counted, and of all fields together.
const MOST_VALUES: usize = 1000;
const MOST_VALUES_IN_ALL: usize = 100_000;
const MOST_SHOWN: usize = 12;
/// Values are told apart by so many bytes.
const LONGEST_VALUE: usize = 80;

const LONGEST_NAME: usize = 100;
/// Fields that are deeper are not said, and neither are those after so many bytes.
const DEEPEST_SAID: usize = 50;
const MOST_SAID: usize = 2_000_000;

/// Words are looked for in so much of a text.
const LONGEST_SEARCHED: usize = 256 * 1024;

/// A branch that is long enough to need marks inside.
struct Long {
    at: u64,
    end: u64,
    is_list: bool,
    /// Without an end, whatever comes after it is in it.
    has_end: bool,
    count: u64,
    marks: Vec<Mark>,
}

/// The child with this number begins there. In an object, with its key.
#[derive(Clone, Copy)]
struct Mark {
    number: u64,
    at: u64,
}

const LONG: u64 = 64 * 1024;

struct Index {
    mode: Mode,
    /// Where the file is no JSON any more.
    broken: Option<Broken>,
    /// The values of the lines, or the one of the file.
    top: Long,
    /// In the order of the file.
    long: Vec<Long>,
    fields: Vec<Field>,
    said: Value,
    /// So much memory it takes, without the marks.
    bytes: usize,
}

impl Index {
    fn size(&self) -> usize {
        let marks = self.long.iter().map(|one| one.marks.len()).sum::<usize>();
        size_of::<Self>()
            + (marks + self.top.marks.len()) * size_of::<Mark>()
            + self.long.len() * size_of::<Long>()
            + self.bytes
    }

    fn of(look: &Look<'_>) -> Result<Self, No> {
        let start = (look.thing.start.len() - without_mark(&look.thing.start).len()) as u64;
        let as_one = |mode| {
            let (mut parser, mut counting) = (Parser::new(start, mode), Counting::new(start));
            let broken = walk(look, &mut parser, mode == Mode::Lines, &mut counting)?;
            Ok::<_, No>((mode, broken, counting, parser.has_breaks))
        };
        let mut found = as_one(Mode::One)?;
        if found.1.is_some_and(|broken| broken.why == FOLLOWS) {
            found = match found.3 {
                true => as_one(Mode::Many)?,
                false => as_one(Mode::Lines)?,
            };
            // Only the first value fits in one line, such as an empty one.
            if found.0 == Mode::Lines && found.2.broken > 0 {
                let many = as_one(Mode::Many)?;
                if many.1.is_none() {
                    found = many;
                }
            }
        }
        let (mode, broken, mut counting, _) = found;
        let end = broken.map_or(look.thing.bytes, |broken| broken.at);
        // What never ended is there up to where the file breaks.
        while counting.open.len() > 1 {
            counting.end(end, false);
        }
        let top = counting.open.pop().expect("the file itself");
        let mut long = counting.long;
        long.sort_unstable_by_key(|one| one.at);
        let (fields, has_all) = said_of(&counting.fields);
        let said = json!({
            "is_lines": mode == Mode::Lines,
            "count": top.count,
            "fields": fields,
            "has_more_fields": counting.has_more_fields || !has_all,
            "broken": broken,
            "broken_lines": counting.broken,
            "first_broken": counting.first_broken,
        });
        let mut bytes = 4 * said.to_string().len();
        for field in &mut counting.fields {
            field.values = HashMap::new();
            // It is there twice, also as the key in the field around it.
            bytes += 400 + 2 * field.name.as_ref().map_or(0, Vec::len);
        }
        Ok(Self {
            mode,
            broken,
            top: Long {
                at: start,
                end,
                is_list: true,
                has_end: broken.is_none(),
                count: top.count,
                marks: top.marks,
            },
            long,
            fields: counting.fields,
            said,
            bytes,
        })
    }

    fn long_at(&self, at: u64) -> Option<&Long> {
        let found = self.long.binary_search_by_key(&at, |one| one.at);
        found.ok().map(|found| &self.long[found])
    }

    fn children(
        &self,
        look: &Look<'_>,
        at: Option<u64>,
        from: u64,
        most: usize,
    ) -> Result<Value, No> {
        let long = match at {
            None => Some(&self.top),
            Some(at) => self.long_at(at),
        };
        let mark = long.and_then(|long| {
            let after = long.marks.partition_point(|mark| mark.number <= from);
            after.checked_sub(1).map(|mark| long.marks[mark])
        });
        let (mut parser, is_list) = match at {
            None => (
                Parser::new(mark.map_or(self.top.at, |mark| mark.at), self.mode),
                true,
            ),
            Some(at) => {
                let is_list = match &look.thing.part(at, 1)?[..] {
                    b"[" => true,
                    b"{" => false,
                    _ => return Err(look.wrong("has no branch there")),
                };
                let parser = match mark {
                    Some(mark) => Parser::inside(mark.at, is_list, false),
                    None => Parser::inside(at + 1, is_list, true),
                };
                (parser, is_list)
            }
        };
        let mut listing = Listing {
            index: self,
            number: mark.map_or(0, |mark| mark.number),
            from,
            most,
            key: None,
            inner: None,
            depth: 0,
            children: Vec::new(),
            is_list,
            has_end: true,
        };
        let is_lines = at.is_none() && self.mode == Mode::Lines;
        let mut broken = walk(look, &mut parser, is_lines, &mut listing)?;
        if !listing.has_end {
            broken = self.broken;
        }
        // One that never ended.
        if let (Some(broken), Some(last)) = (broken, listing.children.last_mut()) {
            last.end = last.end.max(broken.at);
        }
        Ok(json!({ "children": listing.children, "broken": broken }))
    }

    fn find(
        &self,
        look: &Look<'_>,
        from: Option<u64>,
        back: bool,
        wanted: Wanted,
    ) -> Result<Value, No> {
        let field = wanted.field;
        if wanted.words.is_empty() && field.is_none() && wanted.kind.is_none()
            || field.is_some_and(|field| field >= self.fields.len())
        {
            return Ok(json!({ "at": null }));
        }
        let mut finding = Finding {
            index: self,
            wanted,
            from,
            back,
            key: None,
            open: vec![Way::default()],
            found: None,
        };
        let parser = Parser::new(self.top.at, self.mode);
        let mut parser = parser.with_longest(LONGEST_SEARCHED);
        walk(look, &mut parser, self.mode == Mode::Lines, &mut finding)?;
        Ok(match finding.found {
            Some((at, way)) => json!({ "at": at, "way": way }),
            None => json!({ "at": null }),
        })
    }
}

/// What one field is called, short enough to be said for each field in it.
fn name_of(field: &Field) -> Option<String> {
    let raw = field.name.as_ref()?;
    let words = words_of(raw, raw.len() >= LONGEST);
    Some(match words.char_indices().nth(LONGEST_NAME) {
        Some((end, _)) => format!("{}…", &words[..end]),
        None => words,
    })
}

/// All fields, and whether these are all of them. The names come from the file, and each field has
/// those around it in its way, so there is an end to how much is said.
fn said_of(fields: &[Field]) -> (Vec<Value>, bool) {
    let names: Vec<Option<String>> = fields.iter().map(name_of).collect();
    let (mut said, mut bytes, mut has_all) = (Vec::new(), 0, true);
    // Each field comes before those in it, in the order in which they were met.
    let mut open = vec![0];
    while let Some(at) = open.pop() {
        let Some(field) = fields.get(at) else { break };
        let mut inside: Vec<usize> = field.fields.values().copied().collect();
        inside.extend(field.items);
        inside.sort_unstable_by_key(|at| std::cmp::Reverse(*at));
        open.extend(inside);
        let mut way = Vec::new();
        let mut up = at;
        while up != 0 {
            way.push(&names[up]);
            up = fields[up].parent;
        }
        way.reverse();
        if way.len() > DEEPEST_SAID || bytes > MOST_SAID {
            has_all = false;
            continue;
        }
        // How many could have it: the objects around it, or the lists.
        let around = fields[field.parent].kinds;
        let of = match (at, &field.name) {
            (0, _) => field.kinds.all(),
            (_, Some(_)) => around.object,
            (_, None) => around.list,
        };
        let mut values: Vec<(&Vec<u8>, &u64)> = field.values.iter().collect();
        values.sort_unstable_by_key(|(words, count)| (std::cmp::Reverse(**count), *words));
        let shown = values.iter().take(MOST_SHOWN);
        let shown = shown.map(|(words, count)| {
            let text = words_of(words, words.len() >= LONGEST_VALUE);
            json!({ "text": text, "count": count })
        });
        let one = json!({
            "field": at,
            "way": way,
            "kinds": field.kinds,
            "times": field.kinds.all(),
            "of": of,
            "bytes": field.bytes,
            "values": shown.collect::<Vec<_>>(),
            "different": values.len(),
            "has_more_values": field.has_more_values,
            "low": field.low,
            "high": field.high,
            "mean": (field.counted > 0).then(|| field.sum / field.counted as f64),
        });
        bytes += one.to_string().len();
        said.push(one);
    }
    (said, has_all)
}

/// One that is open while all of it is counted.
struct Open {
    at: u64,
    is_list: bool,
    count: u64,
    marks: Vec<Mark>,
    /// Its place in the list of fields, if there was room for it.
    field: Option<usize>,
}

struct Counting {
    open: Vec<Open>,
    key: Option<(u64, Option<usize>)>,
    fields: Vec<Field>,
    has_more_fields: bool,
    values: usize,
    long: Vec<Long>,
    broken: u64,
    first_broken: Option<Value>,
}

impl Counting {
    fn new(at: u64) -> Self {
        Self {
            open: vec![Open {
                at,
                is_list: true,
                count: 0,
                marks: Vec::new(),
                field: None,
            }],
            key: None,
            fields: vec![Field::default()],
            has_more_fields: false,
            values: 0,
            long: Vec::new(),
            broken: 0,
            first_broken: None,
        }
    }

    fn inside(&mut self, parent: usize, name: Option<&[u8]>) -> Option<usize> {
        let field = &self.fields[parent];
        let known = match name {
            Some(name) => field.fields.get(name),
            None => field.items.as_ref(),
        };
        if known.is_some() {
            return known.copied();
        }
        if self.fields.len() >= MOST_FIELDS {
            self.has_more_fields = true;
            return None;
        }
        let new = self.fields.len();
        match name {
            Some(name) => _ = self.fields[parent].fields.insert(name.to_owned(), new),
            None => self.fields[parent].items = Some(new),
        }
        self.fields.push(Field {
            parent,
            name: name.map(<[u8]>::to_owned),
            ..Field::default()
        });
        Some(new)
    }

    /// The one that is open is over, or the file is.
    fn end(&mut self, end: u64, has_end: bool) {
        let one = self.open.pop().expect("it was opened");
        if let Some(field) = one.field {
            self.fields[field].bytes += end - one.at;
        }
        if end - one.at >= LONG {
            self.long.push(Long {
                at: one.at,
                end,
                is_list: one.is_list,
                has_end,
                count: one.count,
                marks: one.marks,
            });
        }
    }

    /// One more in what is open. Gives its field.
    fn child(&mut self, at: u64, kind: Kind) -> Option<usize> {
        let key = self.key.take();
        let is_top = self.open.len() == 1;
        let around = self.open.last_mut().expect("the file itself");
        let at = key.map_or(at, |(at, _)| at);
        let last = around.marks.last().map_or(around.at, |mark| mark.at);
        if at - last >= LONG {
            around.marks.push(Mark {
                number: around.count,
                at,
            });
        }
        around.count += 1;
        let field = match (is_top, key, around.field) {
            (true, ..) => Some(0),
            (_, Some((_, field)), _) => field,
            (_, None, Some(parent)) => self.inside(parent, None),
            (_, None, None) => None,
        }?;
        self.fields[field].kinds.add(kind);
        Some(field)
    }
}

impl Hear for Counting {
    fn key(&mut self, at: u64, raw: &[u8]) {
        let around = self.open.last().expect("an object").field;
        let field = around.and_then(|parent| self.inside(parent, Some(raw)));
        self.key = Some((at, field));
    }

    fn open(&mut self, at: u64, is_list: bool) -> Next {
        let kind = if is_list { Kind::List } else { Kind::Object };
        let field = self.child(at, kind);
        self.open.push(Open {
            at,
            is_list,
            count: 0,
            marks: Vec::new(),
            field,
        });
        Next::On
    }

    fn close(&mut self, end: u64) -> Next {
        self.end(end, true);
        Next::On
    }

    fn plain(&mut self, at: u64, end: u64, kind: Kind, raw: &[u8]) -> Next {
        let Some(field) = self.child(at, kind) else {
            return Next::On;
        };
        let field = &mut self.fields[field];
        field.bytes += end - at;
        if kind == Kind::Null {
            return Next::On;
        }
        if kind == Kind::Number
            && let Some(number) = number_of(raw).filter(|number| number.is_finite())
        {
            field.low = Some(field.low.map_or(number, |low| low.min(number)));
            field.high = Some(field.high.map_or(number, |high| high.max(number)));
            field.sum += number;
            field.counted += 1;
        }
        let value = &raw[..raw.len().min(LONGEST_VALUE)];
        let is_full = field.values.len() >= MOST_VALUES || self.values >= MOST_VALUES_IN_ALL;
        match field.values.get_mut(value) {
            Some(count) => *count += 1,
            None if is_full => field.has_more_values = true,
            None => {
                field.values.insert(value.to_owned(), 1);
                self.values += 1;
            }
        }
        Next::On
    }

    fn broken(&mut self, at: u64, _: u64, why: &'static str) -> Next {
        // What was read of it stays counted, but it is one thing in the list.
        if self.open.len() == 1 {
            let top = &mut self.open[0];
            top.count += 1;
        }
        self.open.truncate(1);
        self.key = None;
        self.broken += 1;
        let line = self.open[0].count;
        self.first_broken
            .get_or_insert_with(|| json!({ "at": at, "number": line - 1, "why": why }));
        Next::On
    }
}

#[derive(Debug, Serialize)]
struct Child {
    /// Which one it is, from 0 on.
    number: u64,
    key: Option<String>,
    at: u64,
    end: u64,
    kind: Kind,
    /// Its value. Nothing for a branch.
    words: String,
    is_cut: bool,
    /// How many are in it, and the first of them, so that a closed branch says more than its size.
    count: u64,
    first: Vec<First>,
}

#[derive(Debug, Serialize)]
struct First {
    key: Option<String>,
    kind: Kind,
    words: String,
    is_cut: bool,
    count: u64,
}

/// The value of a text or a number, and whether that is not all of it.
fn short(at: u64, end: u64, kind: Kind, raw: &[u8], most: usize) -> (String, bool) {
    let is_cut = raw.len() as u64 + 2 < end - at;
    let words = match kind {
        Kind::Text => words_of(raw, is_cut),
        _ => String::from_utf8_lossy(raw).into_owned(),
    };
    let short: String = words.chars().take(most).collect();
    let is_cut = is_cut || short.len() < words.len();
    (short, is_cut)
}

fn key_of(raw: &[u8]) -> String {
    words_of(raw, raw.len() >= LONGEST)
}

/// Lists what is in one branch.
struct Listing<'a> {
    index: &'a Index,
    number: u64,
    from: u64,
    most: usize,
    key: Option<String>,
    /// The key of the next one in a child.
    inner: Option<String>,
    /// How many are open inside of the branch.
    depth: usize,
    children: Vec<Child>,
    is_list: bool,
    /// Whether the last one has an end.
    has_end: bool,
}

impl Listing<'_> {
    fn add(&mut self, at: u64, end: u64, kind: Kind, words: String, is_cut: bool) {
        let number = self.number;
        self.number += 1;
        let key = self.key.take();
        if number >= self.from {
            self.children.push(Child {
                number,
                key: key.filter(|_| !self.is_list),
                at,
                end,
                kind,
                words,
                is_cut,
                count: 0,
                first: Vec::new(),
            });
        }
    }

    /// One more in the one that is open.
    fn add_inside(&mut self, kind: Kind, value: impl FnOnce() -> (String, bool)) {
        let key = self.inner.take();
        let Some(last) = self.last() else { return };
        last.count += 1;
        if last.first.len() < SHOWN_FIRST {
            let (words, is_cut) = value();
            last.first.push(First {
                key,
                kind,
                words,
                is_cut,
                count: 0,
            });
        }
    }

    /// One more in a branch of that one.
    fn count_inside(&mut self) {
        if let Some(last) = self.last()
            && last.count == last.first.len() as u64
            && let Some(first) = last.first.last_mut()
        {
            first.count += 1;
        }
    }

    /// The one that is open.
    fn last(&mut self) -> Option<&mut Child> {
        let is_shown = self.number > self.from;
        self.children.last_mut().filter(|_| is_shown)
    }

    fn next(&self) -> Next {
        match self.children.len() >= self.most {
            true => Next::Stop,
            false => Next::On,
        }
    }
}

/// A closed branch shows so many of what is in it, each with so many letters.
const SHOWN_FIRST: usize = 8;
const SHORTEST: usize = 40;

impl Hear for Listing<'_> {
    fn key(&mut self, _: u64, raw: &[u8]) {
        match self.depth {
            0 => self.key = Some(key_of(raw)),
            1 => self.inner = Some(key_of(raw).chars().take(SHORTEST).collect()),
            _ => {}
        }
    }

    fn open(&mut self, at: u64, is_list: bool) -> Next {
        let kind = if is_list { Kind::List } else { Kind::Object };
        if self.depth == 0 {
            self.add(at, at, kind, String::new(), false);
            if let Some(long) = self.index.long_at(at).filter(|one| one.is_list == is_list) {
                if let Some(last) = self.last() {
                    (last.end, last.count) = (long.end, long.count);
                }
                if !long.has_end {
                    self.has_end = false;
                    return Next::Stop;
                }
                return match self.next() {
                    Next::On => Next::To(long.end),
                    next => next,
                };
            }
        }
        match self.depth {
            1 => self.add_inside(kind, Default::default),
            2 => self.count_inside(),
            _ => {}
        }
        self.depth += 1;
        Next::On
    }

    fn close(&mut self, end: u64) -> Next {
        let Some(depth) = self.depth.checked_sub(1) else {
            // The branch itself is over.
            return Next::Stop;
        };
        self.depth = depth;
        if depth > 0 {
            return Next::On;
        }
        if let Some(last) = self.last() {
            last.end = end;
        }
        self.next()
    }

    fn plain(&mut self, at: u64, end: u64, kind: Kind, raw: &[u8]) -> Next {
        match self.depth {
            0 => {
                let (words, is_cut) = short(at, end, kind, raw, SHORT);
                self.add(at, end, kind, words, is_cut);
                self.next()
            }
            1 => {
                self.add_inside(kind, || short(at, end, kind, raw, SHORTEST));
                Next::On
            }
            2 => {
                self.count_inside();
                Next::On
            }
            _ => Next::On,
        }
    }

    fn broken(&mut self, at: u64, end: u64, why: &'static str) -> Next {
        if self.depth > 0 {
            // What was open of it shows as broken.
            self.depth = 0;
            self.number -= 1;
            if self.number >= self.from {
                self.children.pop();
            }
        }
        self.key = None;
        self.add(at, end, Kind::Broken, why.to_owned(), false);
        self.next()
    }
}

/// One that is open while somebody looks for something.
#[derive(Default)]
struct Way {
    at: u64,
    count: u64,
    field: Option<usize>,
    is_list: bool,
    /// Whether it had the field that somebody looks for.
    has: bool,
}

struct Finding<'a> {
    index: &'a Index,
    wanted: Wanted,
    from: Option<u64>,
    back: bool,
    key: Option<(Option<usize>, bool)>,
    open: Vec<Way>,
    /// Where it is, and the number of each branch on the way to it.
    found: Option<(u64, Vec<u64>)>,
}

impl Finding<'_> {
    fn has_words(&self, raw: &[u8]) -> bool {
        super::lines::has_words(raw, &self.wanted.words)
            || raw.contains(&b'\\')
                && super::lines::has_words(
                    words_of(raw, raw.len() >= LONGEST_SEARCHED).as_bytes(),
                    &self.wanted.words,
                )
    }

    /// One more in what is open: its field, and whether its key has the words.
    fn child(&mut self) -> (Option<usize>, bool) {
        let is_top = self.open.len() == 1;
        let key = self.key.take();
        let around = self.open.last_mut().expect("the file itself");
        around.count += 1;
        let field = match (is_top, key, around.field) {
            (true, ..) => Some(0),
            (_, Some((field, _)), _) => field,
            (_, None, Some(parent)) => self.index.fields[parent].items,
            (_, None, None) => None,
        };
        if field.is_some() && field == self.wanted.field {
            around.has = true;
        }
        (field, key.is_some_and(|(_, has)| has))
    }

    fn hit(&mut self, at: u64, levels: usize) -> Next {
        let is_before = self.from.is_some_and(|from| at < from);
        let is_it = match (self.back, self.from) {
            (true, Some(_)) => is_before,
            (true, None) => true,
            (false, Some(from)) => at > from,
            (false, None) => true,
        };
        if is_it {
            let way = self.open[..levels].iter().map(|one| one.count - 1);
            self.found = Some((at, way.collect()));
        }
        match is_it && !self.back {
            true => Next::Stop,
            false => Next::On,
        }
    }

    fn fits(&self, field: Option<usize>, kind: Kind, has: bool) -> bool {
        !self.wanted.is_missing
            && self.wanted.field.is_none_or(|wanted| field == Some(wanted))
            && self.wanted.kind.is_none_or(|wanted| kind == wanted)
            && has
    }

    /// What comes after that is of no use to somebody who goes back.
    fn is_past(&self, at: u64) -> bool {
        self.back && self.from.is_some_and(|from| at >= from)
    }
}

impl Hear for Finding<'_> {
    fn key(&mut self, _: u64, raw: &[u8]) {
        let around = self.open.last().and_then(|one| one.field);
        let field = around.and_then(|at| self.index.fields[at].fields.get(raw).copied());
        let has = !self.wanted.words.is_empty() && self.has_words(raw);
        self.key = Some((field, has));
    }

    fn open(&mut self, at: u64, is_list: bool) -> Next {
        if self.is_past(at) {
            return Next::Stop;
        }
        let kind = if is_list { Kind::List } else { Kind::Object };
        let (field, has) = self.child();
        let has = has || self.wanted.words.is_empty();
        let next = match self.fits(field, kind, has) {
            true => self.hit(at, self.open.len()),
            false => Next::On,
        };
        self.open.push(Way {
            at,
            field,
            is_list,
            ..Way::default()
        });
        next
    }

    fn close(&mut self, _: u64) -> Next {
        let one = self.open.pop().expect("it was opened");
        let Some(wanted) = self.wanted.field.filter(|_| self.wanted.is_missing) else {
            return Next::On;
        };
        // A list cannot have a field with a name, and an object has nothing else.
        let wanted_field = &self.index.fields[wanted];
        let is_around = wanted != 0
            && one.field == Some(wanted_field.parent)
            && one.is_list == wanted_field.name.is_none();
        match is_around && !one.has {
            true => self.hit(one.at, self.open.len()),
            false => Next::On,
        }
    }

    fn plain(&mut self, at: u64, _: u64, kind: Kind, raw: &[u8]) -> Next {
        if self.is_past(at) {
            return Next::Stop;
        }
        let (field, has) = self.child();
        let has = has || self.has_words(raw);
        match self.fits(field, kind, has) {
            true => self.hit(at, self.open.len()),
            false => Next::On,
        }
    }

    fn broken(&mut self, at: u64, _: u64, _: &'static str) -> Next {
        if self.open.len() == 1 {
            self.open[0].count += 1;
        }
        self.open.truncate(1);
        self.key = None;
        match self.wanted.kind == Some(Kind::Broken) {
            true => self.hit(at, 1),
            false => Next::On,
        }
    }
}

/// All of a value, up to so many bytes.
fn value(look: &Look<'_>, at: u64) -> Result<Value, No> {
    struct End(usize, Option<u64>);
    impl End {
        fn over(&mut self, end: u64) -> Next {
            if self.0 == 0 {
                self.1 = Some(end);
                return Next::Stop;
            }
            Next::On
        }
    }
    impl Hear for End {
        fn key(&mut self, _: u64, _: &[u8]) {}
        fn open(&mut self, _: u64, _: bool) -> Next {
            self.0 += 1;
            Next::On
        }
        fn close(&mut self, end: u64) -> Next {
            self.0 = self.0.saturating_sub(1);
            self.over(end)
        }
        fn plain(&mut self, _: u64, end: u64, _: Kind, _: &[u8]) -> Next {
            self.over(end)
        }
        fn broken(&mut self, _: u64, _: u64, _: &'static str) -> Next {
            Next::Stop
        }
    }
    let mut end = End(0, None);
    let part = look.thing.part(at, MOST_VALUE)?;
    let mut parser = Parser::new(at, Mode::One);
    let fed = parser.feed(&part, &mut end);
    if at + part.len() as u64 >= look.thing.bytes && fed.is_ok() && end.1.is_none() {
        _ = parser.finish(&mut end);
    }
    let long = end.1.map_or(part.len(), |end| (end - at) as usize);
    let raw = &part[..long.min(part.len())];
    let words = match raw {
        [b'"', inside @ .., b'"'] if end.1.is_some() => words_of(inside, false),
        [b'"', inside @ ..] => words_of(inside, true),
        _ => lossy(raw, end.1.is_none()),
    };
    Ok(json!({ "text": words, "is_cut": end.1.is_none() }))
}

#[cfg(test)]
#[path = "tree_tests.rs"]
mod tests;
