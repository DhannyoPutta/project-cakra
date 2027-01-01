//! Things with a place on a sequence: BED, GFF and GTF with genes and their parts, and VCF with
//! variants. BED counts places from 0 and the others from 1. Here all of them count from 0, and the
//! end is the first place after it.

use std::collections::{HashMap, HashSet};
use std::hash::{BuildHasher, RandomState};
use std::ops::Range;

use serde::Deserialize;
use serde_json::{Value, json};

use super::letters::{Names, Parts, cell_of, decimal, each_line, held, number, without_end, words};
use super::{Is, Look, No, Reader, Shape, is_text};
use crate::things::Thing;

pub(super) const BED: Reader = Reader {
    kind: "bed",
    words: "parts of a sequence (BED)",
    shape: Shape::Letters,
    is: |thing| is(thing, Format::Bed),
    about: |_| Ok(json!({ "is": "marks" })),
    read: |look| read(look, Format::Bed),
};

pub(super) const GFF: Reader = Reader {
    kind: "gff",
    words: "genes and their parts (GFF or GTF)",
    shape: Shape::Letters,
    is: |thing| is(thing, Format::Gff),
    about: |_| Ok(json!({ "is": "marks" })),
    read: |look| read(look, Format::Gff),
};

pub(super) const VCF: Reader = Reader {
    kind: "vcf",
    words: "variants (VCF)",
    shape: Shape::Letters,
    is: |thing| is(thing, Format::Vcf),
    about: |_| Ok(json!({ "is": "marks" })),
    read: |look| read(look, Format::Vcf),
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Format {
    Bed,
    Gff,
    Vcf,
}

fn is(thing: &Thing, format: Format) -> Is {
    if !is_text(thing) {
        return Is::No;
    }
    let tag = match format {
        Format::Bed => None,
        Format::Gff => Some(&b"##gff-version"[..]),
        Format::Vcf => Some(&b"##fileformat=VCF"[..]),
    };
    if tag.is_some_and(|tag| thing.start.starts_with(tag)) {
        return Is::Sure("its first line says so");
    }
    let mut lines = thing.start.split(|byte| *byte == b'\n').map(without_end);
    let first = lines.find(|line| !line.is_empty() && !format.is_about_file(line));
    let is_one = first.is_some_and(|line| Found::of(format, line).is_some());
    let has_name = match format {
        Format::Bed => thing.ending == "bed",
        Format::Gff => ["gff", "gff2", "gff3", "gtf"].contains(&&thing.ending[..]),
        Format::Vcf => thing.ending == "vcf",
    };
    match (is_one, has_name) {
        (true, true) => Is::Sure("its name says so, and its first line fits to it"),
        (true, false) => Is::Maybe,
        _ => Is::No,
    }
}

/// So much of one line is read. With many people in a VCF file, a line is much longer.
const LONGEST: usize = 1024 * 1024;

/// So many things fit into the memory.
const MOST_MARKS: usize = 5_000_000;
const MOST_KINDS: usize = 500;

/// So many are sent one by one. If more of them show, they are only counted.
const MOST_SHOWN: usize = 3000;
const MOST_PLACES: usize = 4000;
const MOST_NAMES: usize = 1000;

#[derive(Deserialize)]
#[serde(tag = "is", rename_all = "snake_case", deny_unknown_fields)]
enum Ask {
    /// About all of it.
    Sum,
    /// The sequences with these words in their name.
    Names {
        #[serde(default)]
        words: String,
        #[serde(default)]
        from: usize,
    },
    /// What lies on a part of a sequence, or how much of it in so many places of the same size.
    Span {
        of: u32,
        from: u64,
        to: u64,
        places: usize,
        #[serde(flatten)]
        only: Only,
    },
    /// The next one that begins at this place or later, or the last one that begins before it.
    Next {
        of: u32,
        from: u64,
        #[serde(default)]
        back: bool,
        #[serde(flatten)]
        only: Only,
    },
    /// The whole row that begins at this byte.
    One { at: u64 },
    /// The first one from this byte on with these words in its name or in what is said about it.
    Find { words: String, from: u64 },
}

/// Which of them count.
#[derive(Default, Deserialize)]
struct Only {
    /// Of these kinds, by their numbers.
    kinds: Option<Vec<u16>>,
    /// Variants that passed all checks, or only those that did not.
    passed: Option<bool>,
}

impl Only {
    fn has(&self, mark: &Mark) -> bool {
        let is_kind = self
            .kinds
            .as_ref()
            .is_none_or(|kinds| kinds.contains(&mark.kind));
        is_kind && self.passed.is_none_or(|wanted| mark.passed == Some(wanted))
    }
}

fn read(look: &Look<'_>, format: Format) -> Result<Value, No> {
    let ask = look.asked()?;
    if let Ask::One { at } = ask {
        return one(look, format, at);
    }
    let what = match format {
        Format::Bed => "bed",
        Format::Gff => "gff",
        Format::Vcf => "vcf",
    };
    let all = look.kept(what, All::size, || {
        look.may_read(look.thing.bytes)?;
        All::of(look, format)
    })?;
    match ask {
        Ask::Sum => Ok(all.sum()),
        Ask::Names { words, from } => Ok(all.named(&words.to_lowercase(), from)),
        Ask::Span {
            of,
            from,
            to,
            places,
            only,
        } => {
            let long = all.one(look, of)?.long;
            let from = from.min(long);
            all.span(
                look,
                of,
                from..to.clamp(from, long),
                places.clamp(1, MOST_PLACES),
                &only,
            )
        }
        Ask::Next {
            of,
            from,
            back,
            only,
        } => {
            all.one(look, of)?;
            Ok(json!({ "hit": all.next(look, of, from, back, &only)? }))
        }
        Ask::Find { words, from } => Ok(json!({ "hit": all.find(look, &words, from)? })),
        Ask::One { .. } => Ok(Value::Null),
    }
}

impl Format {
    /// Whether a line is about the file and not about a thing.
    fn is_about_file(self, line: &[u8]) -> bool {
        let is_word = |word: &[u8]| line.starts_with(word);
        line.starts_with(b"#") || self == Self::Bed && (is_word(b"track") || is_word(b"browser"))
    }

    fn columns(self, line: &[u8]) -> Vec<&[u8]> {
        // The first columns are enough for anything but the row itself.
        const MOST: usize = 13;
        match self == Self::Bed && !line.contains(&b'\t') {
            true => (line
                .split(u8::is_ascii_whitespace)
                .filter(|one| !one.is_empty()))
            .take(MOST)
            .collect(),
            false => line.split(|byte| *byte == b'\t').take(MOST).collect(),
        }
    }
}

/// What a line says about where something is.
struct Found<'a> {
    sequence: &'a [u8],
    from: u32,
    to: u32,
    kind: &'a [u8],
    strand: Option<bool>,
    passed: Option<bool>,
    /// What GFF and GTF say about its names.
    said: Option<Said>,
}

/// How the kinds of variants are called. The app has words for them.
const LETTER: &[u8] = b"letter";
const PUT_IN: &[u8] = b"put_in";
const GONE: &[u8] = b"gone";
const OTHER: &[u8] = b"other";
/// A place that was looked at and has no variant.
const SAME: &[u8] = b"same";

impl<'a> Found<'a> {
    /// Nothing if the line is not one of this format, or if it ends before it begins.
    fn of(format: Format, line: &'a [u8]) -> Option<Self> {
        let columns = format.columns(line);
        let column = |at: usize| columns.get(at).copied();
        let strand = |at| match column(at) {
            Some(b"+") => Some(true),
            Some(b"-") => Some(false),
            _ => None,
        };
        let sequence = column(0).filter(|name| !name.is_empty())?;
        let found = match format {
            Format::Bed => Self {
                sequence,
                from: number(column(1)?)?,
                to: number(column(2)?)?,
                kind: b"mark",
                strand: strand(5),
                passed: None,
                said: None,
            },
            Format::Gff if columns.len() < 8 => return None,
            Format::Gff => Self {
                sequence,
                from: number(column(3)?)?.checked_sub(1)?,
                to: number(column(4)?)?,
                kind: column(2)?,
                strand: strand(6),
                passed: None,
                said: Some(Said::of(column(8).unwrap_or_default())),
            },
            Format::Vcf => {
                let (reference, other) = (column(3)?, column(4)?);
                // Place 0 is the end of a chromosome before its first letter.
                let from = number(column(1)?)?.saturating_sub(1);
                let long = u32::try_from(reference.len()).ok()?;
                let end = end_in(column(7).unwrap_or_default(), sequence, from, other);
                Self {
                    sequence,
                    from,
                    to: from.checked_add(long)?.max(end.unwrap_or(0)),
                    kind: kind_of(reference, other),
                    strand: None,
                    passed: match column(6)? {
                        b"." => None,
                        filter => Some(filter == b"PASS"),
                    },
                    said: None,
                }
            }
        };
        (found.from <= found.to && !(format == Format::Gff && found.from == found.to))
            .then_some(found)
    }
}

/// What one of the values in `NAME=value;NAME=value` is.
fn in_info<'a>(info: &'a [u8], wanted: &[u8]) -> Option<&'a [u8]> {
    let mut all = info.split(|byte| *byte == b';');
    all.find_map(|one| one.strip_prefix(wanted)?.strip_prefix(b"="))
}

/// Where a large variant ends, if the row says so without all of its letters.
fn end_in(info: &[u8], sequence: &[u8], from: u32, other: &[u8]) -> Option<u32> {
    // The other end can be on another sequence.
    if in_info(info, b"CHR2").is_some_and(|other| other != sequence) {
        return None;
    }
    if let Some(end) = in_info(info, b"END").and_then(number) {
        return Some(end);
    }
    let goes_on = [&b"<DEL"[..], b"<DUP", b"<INV", b"<CNV"];
    if !goes_on.iter().any(|kind| other.starts_with(kind)) {
        return None;
    }
    let long = in_info(info, b"SVLEN")?
        .split(|byte| *byte == b',')
        .next()?;
    // The place is the one before the variant.
    from.checked_add(1)?
        .checked_add(number(long.strip_prefix(b"-").unwrap_or(long))?)
}

fn kind_of(reference: &[u8], other: &[u8]) -> &'static [u8] {
    // Nothing of its own: nobody looked for another one, or a variant before it took it away.
    let is_nothing = |one: &[u8]| matches!(one, b"." | b"<NON_REF>" | b"<*>" | b"*");
    let is_taken = other.split(|byte| *byte == b',').any(|one| one == b"*");
    let mut kind = SAME;
    for one in other
        .split(|byte| *byte == b',')
        .filter(|one| !is_nothing(one))
    {
        let own = match one.iter().all(u8::is_ascii_alphabetic) {
            false => OTHER,
            true => match one.len().cmp(&reference.len()) {
                std::cmp::Ordering::Equal => LETTER,
                std::cmp::Ordering::Greater => PUT_IN,
                std::cmp::Ordering::Less => GONE,
            },
        };
        kind = if kind == SAME || kind == own {
            own
        } else {
            OTHER
        };
    }
    if kind == SAME && is_taken { GONE } else { kind }
}

/// The values in the last column of GFF and GTF, each with its name. In GTF, a value in quotes can
/// have the sign in it that is between them.
fn values_in(column: &[u8]) -> impl Iterator<Item = &[u8]> {
    let mut rest = Some(column);
    std::iter::from_fn(move || {
        let now = rest?;
        let ends = |from: usize, sign: u8| {
            let at = now[from..].iter().position(|byte| *byte == sign);
            at.map(|at| from + at)
        };
        let mut end = ends(0, b';');
        let first = &now[..end.unwrap_or(0)];
        let quote = first.iter().position(|byte| *byte == b'"');
        if let Some(quote) = quote
            && now[..quote].ends_with(b" ")
            && !now[..quote].contains(&b'=')
            && let Some(closed) = ends(quote + 1, b'"')
            && now[closed + 1..]
                .trim_ascii_start()
                .first()
                .is_none_or(|next| *next == b';')
        {
            end = ends(closed, b';');
        }
        rest = end.map(|end| &now[end + 1..]);
        Some(now[..end.unwrap_or(now.len())].trim_ascii())
    })
}

/// What the last column of GFF and GTF says about names.
#[derive(Default)]
struct Said {
    id: Option<String>,
    parent: Option<String>,
    name: Option<String>,
    /// All that it belongs to.
    parents: Vec<String>,
    /// In GTF, every line has the names of its gene and of its transcript, also if it is a part of
    /// them. Here it has only the name of its gene.
    is_gtf: bool,
}

/// Nothing belongs to more than a few others.
const MOST_PARENTS: usize = 4;

impl Said {
    /// GFF has `ID=a;Parent=b`, and GTF has `gene_id "a"; transcript_id "b";`.
    fn of(column: &[u8]) -> Self {
        let (mut said, mut gene, mut transcript) = (Self::default(), None, None);
        for one in values_in(column) {
            let cut = one.iter().position(|byte| matches!(byte, b'=' | b' '));
            let Some(cut) = cut else {
                continue;
            };
            let (name, value) = (&one[..cut], one[cut + 1..].trim_ascii());
            said.is_gtf |= one[cut] == b' ' && value.starts_with(b"\"");
            let value = value.strip_prefix(b"\"").unwrap_or(value);
            let value = value.strip_suffix(b"\"").unwrap_or(value);
            match name {
                b"ID" => said.id = Some(decoded(value)),
                b"Parent" => {
                    let all = value.split(|byte| *byte == b',').take(MOST_PARENTS);
                    said.parents = all.map(decoded).collect();
                }
                b"Name" | b"gene_name" => said.name = Some(decoded(value)),
                b"gene" | b"gene_symbol" if said.name.is_none() => said.name = Some(decoded(value)),
                b"gene_id" => gene = Some(decoded(value)),
                b"transcript_id" if !value.is_empty() => transcript = Some(decoded(value)),
                _ => {}
            }
        }
        if said.is_gtf {
            // There, a gene names only itself, and a part names its transcript and its gene.
            said.id = transcript.clone().or(gene.clone());
            said.parents = transcript.and(gene).into_iter().collect();
        }
        // The first one is enough to know where it is.
        said.parent = said.parents.first().cloned();
        said
    }

    /// The names of what it is part of, if that is in the file, and its own name, if others can be
    /// part of it.
    fn family(mut self, kind: &[u8]) -> (Vec<String>, Option<String>) {
        let has_parts = !self.is_gtf
            || self.parent.is_none()
            || kind.ends_with(b"transcript")
            || kind.ends_with(b"RNA");
        if !has_parts {
            self.parents.extend(self.id.take());
        }
        self.parents.retain(|one| Some(one) != self.id.as_ref());
        (self.parents, self.id)
    }
}

fn decoded(value: &[u8]) -> String {
    words(&plain(value), 200)
}

/// In GFF, `%20` stands for a space.
fn plain(value: &[u8]) -> Vec<u8> {
    let mut plain = Vec::with_capacity(value.len());
    let mut at = 0;
    while at < value.len() {
        let hex = (value[at] == b'%')
            .then(|| value.get(at + 1..at + 3))
            .flatten();
        let hex = hex.and_then(|hex| u8::from_str_radix(std::str::from_utf8(hex).ok()?, 16).ok());
        plain.push(hex.unwrap_or(value[at]));
        at += if hex.is_some() { 3 } else { 1 };
    }
    plain
}

#[derive(Debug, Clone, Copy)]
struct Mark {
    /// Where its line is.
    at: u64,
    bytes: u32,
    of: u32,
    from: u32,
    to: u32,
    kind: u16,
    strand: Option<bool>,
    passed: Option<bool>,
    /// It belongs to another one, such as an exon to its gene.
    is_part: bool,
}

impl Mark {
    /// One without a length lies between two places, and shows at the second one.
    fn end(&self) -> u32 {
        self.to.max(self.from.saturating_add(1))
    }
}

#[derive(Debug, Clone, Default)]
struct One {
    long: u64,
    is_long_known: bool,
    failed: u64,
    marks: Range<usize>,
}

struct All {
    format: Format,
    names: Names,
    all: Vec<One>,
    /// In the order of their places.
    marks: Vec<Mark>,
    /// The end of each one or of one before it on the same sequence, whichever is further.
    reach: Vec<u32>,
    kinds: Vec<(String, u64)>,
    /// How many passed all checks, did not, and were not checked.
    passed: [u64; 3],
    broken: u64,
    first_broken: Option<u64>,
    /// How many there are after those that fit into the memory.
    left_out: u64,
}

impl All {
    fn size(&self) -> usize {
        self.names.bytes()
            + held(&self.all)
            + held(&self.marks)
            + held(&self.reach)
            + self.kinds.capacity() * 40
    }

    fn of(look: &Look<'_>, format: Format) -> Result<Self, No> {
        let mut all = Self {
            format,
            names: Names::default(),
            all: Vec::new(),
            marks: Vec::new(),
            reach: Vec::new(),
            kinds: Vec::new(),
            passed: [0; 3],
            broken: 0,
            first_broken: None,
            left_out: 0,
        };
        let mut kinds: HashMap<Vec<u8>, u16> = HashMap::new();
        // The names that are in the file, and which mark belongs to which name. Only a number that
        // stands for a name is kept.
        let (names, mut has, mut belongs) = (RandomState::new(), HashSet::new(), Vec::new());
        each_line(look, 0, LONGEST, &mut |row| {
            if row.text.is_empty() {
                return Ok(true);
            }
            if format.is_about_file(row.text) {
                all.head(row.text);
                // After this, only letters follow.
                return Ok(!(format == Format::Gff && row.text == b"##FASTA"));
            }
            let found = Found::of(format, row.text);
            let of = found
                .as_ref()
                .and_then(|found| all.sequence(found.sequence));
            let (Some(found), Some(of)) = (found, of) else {
                all.broken += 1;
                all.first_broken.get_or_insert(row.at);
                return Ok(true);
            };
            if all.marks.len() >= MOST_MARKS {
                all.left_out += 1;
                return Ok(true);
            }
            let kind = match kinds.get(found.kind) {
                Some(kind) => *kind,
                None if kinds.len() >= MOST_KINDS => MOST_KINDS as u16,
                None => {
                    kinds.insert(found.kind.to_vec(), kinds.len() as u16);
                    kinds.len() as u16 - 1
                }
            };
            if all.kinds.len() <= usize::from(kind) {
                let name = if kind == MOST_KINDS as u16 {
                    b"any other"
                } else {
                    found.kind
                };
                all.kinds.push((words(name, 100), 0));
            }
            all.kinds[usize::from(kind)].1 += 1;
            all.passed[match found.passed {
                Some(true) => 0,
                Some(false) => 1,
                None => 2,
            }] += 1;
            let mark = Mark {
                at: row.at,
                bytes: u32::try_from(row.bytes).unwrap_or(u32::MAX),
                of,
                from: found.from,
                to: found.to,
                kind,
                strand: found.strand,
                passed: found.passed,
                is_part: false,
            };
            if let Some(said) = found.said {
                let (parents, own) = said.family(found.kind);
                has.extend(own.map(|own| names.hash_one(own)));
                let parents = parents.iter().map(|one| names.hash_one(one));
                belongs.extend(parents.map(|parent| (all.marks.len(), parent)));
            }
            let one = &mut all.all[of as usize];
            one.long = one.long.max(mark.end().into());
            one.failed += u64::from(found.passed == Some(false));
            all.marks.push(mark);
            Ok(true)
        })?;
        if all.marks.is_empty() && all.broken > 0 {
            return Err(look.wrong("has no line that says where something is"));
        }
        for (at, _) in belongs.iter().filter(|(_, parent)| has.contains(parent)) {
            all.marks[*at].is_part = true;
        }
        if !all.marks.is_sorted_by_key(|mark| (mark.of, mark.from)) {
            all.marks.sort_by_key(|mark| (mark.of, mark.from));
        }
        all.names.close();
        all.all.shrink_to_fit();
        all.marks.shrink_to_fit();
        all.reach.reserve_exact(all.marks.len());
        let mut reach = 0;
        for (i, mark) in all.marks.iter().enumerate() {
            if i == 0 || all.marks[i - 1].of != mark.of {
                reach = 0;
                all.all[mark.of as usize].marks.start = i;
            }
            reach = reach.max(mark.end());
            all.reach.push(reach);
            all.all[mark.of as usize].marks.end = i + 1;
        }
        Ok(all)
    }

    /// Two of the formats can say how long a sequence is.
    fn head(&mut self, line: &[u8]) {
        let said = match self.format {
            Format::Bed => None,
            Format::Gff => line.strip_prefix(b"##sequence-region").and_then(|rest| {
                let mut rest = rest
                    .split(u8::is_ascii_whitespace)
                    .filter(|one| !one.is_empty());
                Some((rest.next()?, number(rest.nth(1)?)?))
            }),
            Format::Vcf => line.strip_prefix(b"##contig=<").and_then(|rest| {
                let rest = rest.strip_suffix(b">").unwrap_or(rest);
                let part = |name: &[u8]| {
                    rest.split(|byte| *byte == b',')
                        .find_map(|one| one.strip_prefix(name))
                };
                Some((part(b"ID=")?, number(part(b"length=")?)?))
            }),
        };
        if let Some((name, long)) = said
            && let Some(of) = self.sequence(name)
        {
            let one = &mut self.all[of as usize];
            one.long = one.long.max(long.into());
            one.is_long_known = true;
        }
    }

    fn sequence(&mut self, name: &[u8]) -> Option<u32> {
        let of = self.names.of(name)?;
        if self.all.len() < self.names.len() {
            self.all.push(One::default());
        }
        Some(of)
    }

    fn one(&self, look: &Look<'_>, of: u32) -> Result<&One, No> {
        let one = self.all.get(of as usize);
        one.ok_or_else(|| look.wrong("has fewer sequences than that"))
    }

    fn told(&self, which: impl Iterator<Item = usize>) -> Vec<Value> {
        let told = which.map(|of| {
            let one = &self.all[of];
            json!({
                "of": of, "name": self.names.word(of), "long": one.long,
                "is_long_known": one.is_long_known, "many": one.marks.len(), "failed": one.failed,
            })
        });
        told.collect()
    }

    fn sum(&self) -> Value {
        let mut trouble = Vec::new();
        if let Some(at) = self.first_broken {
            trouble.push(format!(
                "{} lines in it cannot be understood. The first one is at byte {at}",
                self.broken
            ));
        }
        if self.left_out > 0 {
            trouble.push(format!(
                "It has more than fits into the memory. These are the first {}, and {} are not shown",
                self.marks.len(),
                self.left_out
            ));
        }
        let kinds = self
            .kinds
            .iter()
            .map(|(name, many)| json!({ "name": name, "many": many }));
        json!({
            "all": self.marks.len(), "many": self.all.len(),
            "sequences": self.told(0..self.all.len().min(MOST_NAMES)),
            "kinds": kinds.collect::<Vec<_>>(),
            "passed": self.passed[0], "failed": self.passed[1], "unchecked": self.passed[2],
            "trouble": trouble,
        })
    }

    fn named(&self, wanted: &str, from: usize) -> Value {
        let has = |of: &usize| self.names.word(*of).to_lowercase().contains(wanted);
        let hits: Vec<usize> = (0..self.all.len()).filter(has).collect();
        let shown = hits.iter().copied().skip(from).take(MOST_NAMES);
        json!({ "many": hits.len(), "sequences": self.told(shown) })
    }

    /// Those that lie on this part, the first one first.
    fn on(&self, of: u32, part: &Range<u64>, only: &Only) -> Vec<&Mark> {
        let own = self.all[of as usize].marks.clone();
        let marks = &self.marks[own.clone()];
        let end = marks.partition_point(|mark| u64::from(mark.from) < part.end);
        let reach = &self.reach[own][..end];
        let start = reach.partition_point(|reach| u64::from(*reach) <= part.start);
        let on = marks[start..end].iter();
        on.filter(|mark| u64::from(mark.end()) > part.start && only.has(mark))
            .collect()
    }

    fn span(
        &self,
        look: &Look<'_>,
        of: u32,
        part: Range<u64>,
        places: usize,
        only: &Only,
    ) -> Result<Value, No> {
        let mut on = self.on(of, &part, only);
        let many = on.len();
        let mut told = json!({ "from": part.start, "to": part.end, "many": many });
        let has_wholes = on.iter().any(|mark| !mark.is_part);
        if many > MOST_SHOWN && has_wholes {
            // Genes without their parts still fit where all of it does not.
            let wholes: Vec<&Mark> = on.iter().copied().filter(|mark| !mark.is_part).collect();
            if wholes.len() <= MOST_SHOWN && wholes.len() < many {
                told["is_without_parts"] = json!(true);
                on = wholes;
            }
        }
        if on.len() <= MOST_SHOWN {
            let mut parts = Parts::of(look)?;
            let mut line = Vec::new();
            let marks = on.iter().map(|mark| {
                parts.read(
                    mark.at,
                    u64::from(mark.bytes).min(LONGEST as u64),
                    &mut line,
                )?;
                Ok(self.format.told(mark, without_end(&line)))
            });
            told["marks"] = json!(marks.collect::<Result<Vec<_>, No>>()?);
            return Ok(told);
        }
        // How many begin less than how many ended is how many lie on a place.
        let (long, mut all, mut failed) = (
            part.end - part.start,
            vec![0_i64; places + 1],
            vec![0_i64; places + 1],
        );
        for mark in on {
            let first = cell_of(mark.from.into(), part.start, long, places);
            let last = cell_of(u64::from(mark.end()) - 1, part.start, long, places);
            for list in [
                Some(&mut all),
                (mark.passed == Some(false)).then_some(&mut failed),
            ]
            .into_iter()
            .flatten()
            {
                list[first] += 1;
                list[last + 1] -= 1;
            }
        }
        let summed = |list: &[i64]| {
            let sums = list[..places].iter().scan(0, |sum, one| {
                *sum += one;
                Some(*sum)
            });
            sums.collect::<Vec<_>>()
        };
        told["places"] = json!(places);
        told["counts"] = json!(summed(&all));
        told["failed"] = json!(summed(&failed));
        Ok(told)
    }

    fn next(
        &self,
        look: &Look<'_>,
        of: u32,
        from: u64,
        back: bool,
        only: &Only,
    ) -> Result<Value, No> {
        let marks = &self.marks[self.all[of as usize].marks.clone()];
        let at = marks.partition_point(|mark| u64::from(mark.from) < from);
        let same = self
            .kinds
            .iter()
            .position(|(name, _)| name.as_bytes() == SAME);
        let counts = |mark: &&Mark| {
            let is_same = self.format == Format::Vcf && Some(usize::from(mark.kind)) == same;
            // From gene to gene, unless somebody chose what counts.
            only.has(mark) && !is_same && (only.kinds.is_some() || !mark.is_part)
        };
        let next = match back {
            true => marks[..at].iter().rev().find(counts),
            false => marks[at..].iter().find(counts),
        };
        next.map_or(Ok(Value::Null), |mark| self.whole(look, mark))
    }

    /// A mark with what its line says.
    fn whole(&self, look: &Look<'_>, mark: &Mark) -> Result<Value, No> {
        let (mut parts, mut line) = (Parts::of(look)?, Vec::new());
        parts.read(
            mark.at,
            u64::from(mark.bytes).min(LONGEST as u64),
            &mut line,
        )?;
        Ok(self.format.told(mark, without_end(&line)))
    }

    fn find(&self, look: &Look<'_>, wanted: &str, from: u64) -> Result<Value, No> {
        let wanted = wanted.trim().to_lowercase();
        if wanted.is_empty() {
            return Ok(Value::Null);
        }
        look.may_read(look.thing.bytes.saturating_sub(from))?;
        let mut hit = None;
        each_line(look, from, LONGEST, &mut |row| {
            if row.text.is_empty() || self.format.is_about_file(row.text) {
                return Ok(row.text != b"##FASTA");
            }
            let columns = self.format.columns(row.text);
            let said: &[usize] = match self.format {
                Format::Bed => &[3],
                Format::Gff => &[8],
                Format::Vcf => &[2, 7],
            };
            let has = |at: &usize| {
                let column = columns.get(*at).copied().unwrap_or_default();
                let has = |text: &[u8]| {
                    let text = String::from_utf8_lossy(text);
                    text.to_lowercase().contains(&wanted)
                };
                let is_plain = self.format != Format::Gff || !column.contains(&b'%');
                has(column) || !is_plain && has(&plain(column))
            };
            if said.iter().any(has)
                && let Some(found) = Found::of(self.format, row.text)
            {
                hit = Some((row.at, row.at + row.bytes, words(found.sequence, 200)));
            }
            Ok(hit.is_none())
        })?;
        let Some((at, next, name)) = hit else {
            return Ok(Value::Null);
        };
        let mut told = match self.marks.iter().find(|mark| mark.at == at) {
            Some(mark) => self.whole(look, mark)?,
            None => return Ok(Value::Null),
        };
        told["next"] = json!(next);
        told["reference"] = json!(name);
        Ok(told)
    }
}

impl Format {
    /// What the app needs to draw one, with its names.
    fn told(self, mark: &Mark, line: &[u8]) -> Value {
        let columns = self.columns(line);
        let column = |at: usize| columns.get(at).copied().unwrap_or_default();
        let mut told = json!({
            "at": mark.at, "from": mark.from, "to": mark.to, "kind": mark.kind,
        });
        let mut add = |name: &str, value: Value| {
            if !value.is_null() && value != "" {
                told[name] = value;
            }
        };
        add(
            "strand",
            json!(
                mark.strand
                    .map(|is_forward| if is_forward { "+" } else { "-" })
            ),
        );
        match self {
            Self::Bed => {
                add("name", json!(words(column(3), 100)));
                add("score", json!(decimal(column(4))));
                add("blocks", json!(blocks(mark, &columns)));
            }
            Self::Gff => {
                let said = Said::of(column(8));
                add("name", json!(said.name));
                add("id", json!(said.id));
                add("parent", json!(said.parent));
                add(
                    "is_part",
                    if mark.is_part {
                        json!(true)
                    } else {
                        Value::Null
                    },
                );
            }
            Self::Vcf => {
                add(
                    "name",
                    if column(2) == b"." {
                        Value::Null
                    } else {
                        json!(words(column(2), 100))
                    },
                );
                add("was", json!(words(column(3), 60)));
                add("is", json!(words(column(4), 60)));
                add("score", json!(decimal(column(5))));
                add("passed", json!(mark.passed));
                add("filter", json!(words(column(6), 100)));
            }
        }
        told
    }
}

/// The parts of one line of BED, such as the exons of a gene. Nothing if one of them is not inside.
fn blocks(mark: &Mark, columns: &[&[u8]]) -> Option<Vec<(u32, u32)>> {
    const MOST: u32 = 10_000;
    let many = number(columns.get(9)?).filter(|many| (2..=MOST).contains(many))?;
    let list = |at: usize| {
        let all = columns
            .get(at)?
            .split(|byte| *byte == b',')
            .take(many as usize);
        all.map(number).collect::<Option<Vec<u32>>>()
    };
    let (sizes, starts) = (list(10)?, list(11)?);
    if sizes.len() != many as usize || starts.len() != many as usize {
        return None;
    }
    let all = starts.iter().zip(&sizes).map(|(start, size)| {
        let from = mark.from.checked_add(*start)?;
        let to = from.checked_add(*size)?;
        (to <= mark.to).then_some((from, to))
    });
    all.collect()
}

/// So many values of one row are sent, and so much of each.
const MOST_VALUES: usize = 80;
const LONGEST_VALUE: usize = 300;

/// The whole row, with the names that the format has for its columns.
fn one(look: &Look<'_>, format: Format, at: u64) -> Result<Value, No> {
    let mut line = None;
    each_line(look, at, LONGEST, &mut |row| {
        line = Some(row.text.to_vec());
        Ok(false)
    })?;
    let line = line.filter(|line| Found::of(format, line).is_some());
    let line = line.ok_or_else(|| look.wrong("has nothing there"))?;
    let tabs = line.split(|byte| *byte == b'\t');
    let columns: Vec<&[u8]> = match format {
        Format::Bed => format.columns(&line),
        _ => tabs.collect(),
    };
    let mut values: Vec<(String, String)> = Vec::new();
    let mut add = |name: String, value: &[u8]| {
        if values.len() < MOST_VALUES && !value.is_empty() && value != b"." {
            values.push((name, words(value, LONGEST_VALUE)));
        }
    };
    let names: &[&str] = match format {
        Format::Bed => &[
            "chrom",
            "chromStart",
            "chromEnd",
            "name",
            "score",
            "strand",
            "thickStart",
            "thickEnd",
            "itemRgb",
            "blockCount",
            "blockSizes",
            "blockStarts",
        ],
        Format::Gff => &[
            "seqid", "source", "type", "start", "end", "score", "strand", "phase",
        ],
        Format::Vcf => &["CHROM", "POS", "ID", "REF", "ALT", "QUAL", "FILTER"],
    };
    for (i, column) in columns.iter().enumerate() {
        match names.get(i) {
            Some(name) => add((*name).to_owned(), column),
            None if format == Format::Bed => add(format!("column {}", i + 1), column),
            None => break,
        }
    }
    let rest = columns.get(names.len()).copied().unwrap_or_default();
    let rest: Vec<&[u8]> = match format {
        Format::Bed => Vec::new(),
        Format::Gff => values_in(rest).collect(),
        Format::Vcf => rest
            .split(|byte| *byte == b';')
            .map(<[u8]>::trim_ascii)
            .collect(),
    };
    for said in rest {
        if said.is_empty() || said == b"." {
            continue;
        }
        let cut = said
            .iter()
            .position(|byte| *byte == b'=' || format == Format::Gff && *byte == b' ');
        let cut = cut.unwrap_or(said.len());
        let value = said.get(cut + 1..).unwrap_or(b"yes").trim_ascii();
        let value = value.strip_prefix(b"\"").unwrap_or(value);
        let value = value.strip_suffix(b"\"").unwrap_or(value);
        match format {
            Format::Gff => add(words(&said[..cut], 60), decoded(value).as_bytes()),
            _ => add(words(&said[..cut], 60), value),
        }
    }
    let samples = match format {
        Format::Vcf => samples(look, &columns)?,
        _ => Vec::new(),
    };
    let many = columns.len().saturating_sub(9);
    Ok(
        json!({ "at": at, "values": values, "samples": samples, "many_samples": if format == Format::Vcf { many } else { 0 } }),
    )
}

/// What a VCF file says about the first samples: the name of each, and which letters it has.
fn samples(look: &Look<'_>, columns: &[&[u8]]) -> Result<Vec<(String, String)>, No> {
    const MOST: usize = 20;
    let has_genotype = columns
        .get(8)
        .is_some_and(|format| format.split(|byte| *byte == b':').next() == Some(b"GT"));
    if !has_genotype || columns.len() < 10 {
        return Ok(Vec::new());
    }
    let mut names = Vec::new();
    each_line(look, 0, LONGEST, &mut |row| {
        if row.text.starts_with(b"#CHROM") {
            let all = row.text.split(|byte| *byte == b'\t').skip(9).take(MOST);
            names = all.map(|name| words(name, 60)).collect();
        }
        Ok(row.text.starts_with(b"##"))
    })?;
    let said = columns[9..].iter().take(MOST).enumerate().map(|(i, said)| {
        let genotype = said.split(|byte| *byte == b':').next().unwrap_or_default();
        let name = names
            .get(i)
            .cloned()
            .unwrap_or_else(|| format!("sample {}", i + 1));
        (name, words(genotype, 40))
    });
    Ok(said.collect())
}

#[cfg(test)]
mod tests {
    use super::super::letters::testing::{survives, with_look};
    use super::super::testing::{ask, seen};
    use super::*;

    /// All three say the same: the tenth to the twelfth letter of `chr2`.
    const BED_FILE: &[u8] =
        b"track name=x\nchr1\t0\t5\nchr2\t9\t12\texon one\t7\t-\nchr2 30 30 cut\n";
    const GFF_FILE: &[u8] = b"##gff-version 3\n##sequence-region chr2 1 500\n\
        chr2\t.\tgene\t5\t40\t.\t+\t.\tID=g1;Name=my%20gene\n\
        chr2\t.\tmRNA\t5\t40\t.\t+\t.\tID=t1;Parent=g1\n\
        chr2\t.\texon\t10\t12\t.\t+\t.\tParent=t1,t2\n\
        chr1\t.\tgene\t100\t200\t.\t-\t.\tID=g2;Name=other\n##FASTA\n>chr2\nACGT\n";
    const VCF_FILE: &[u8] = b"##fileformat=VCFv4.3\n##contig=<ID=chr2,length=500>\n\
        #CHROM\tPOS\tID\tREF\tALT\tQUAL\tFILTER\tINFO\tFORMAT\tmum\tdad\n\
        chr2\t10\trs1\tACG\tA\t50\tPASS\tDP=20;DB\tGT:DP\t0/1:9\t1/1:7\n\
        chr2\t20\t.\tA\tC,G\t3.5\tq10;low\tDP=2;GENE=ABC1\tGT\t0/1\t0/0\n\
        chr2\t30\t.\tA\t<DEL>\t.\t.\tEND=60\n\
        chr2\t70\t.\tA\t<NON_REF>\t.\t.\t.\n\
        chr2\t80\t.\tA\tACC\t9\tPASS\t.\n";

    fn all_on(name: &str, content: &[u8], of: u32, from: u64, to: u64) -> Vec<Value> {
        let span = json!({ "is": "span", "of": of, "from": from, "to": to, "places": 9 });
        let got = ask(name, content, span).expect("marks");
        got["marks"].as_array().expect("a list").clone()
    }

    #[test]
    fn the_same_place_is_the_same_in_every_format() {
        for (name, content, of) in [
            ("a.bed", BED_FILE, 1),
            ("a.gff", GFF_FILE, 0),
            ("a.vcf", VCF_FILE, 0),
        ] {
            let has = |from, to| {
                let marks = all_on(name, content, of, from, to);
                let mut marks = marks.iter();
                marks.any(|mark| (&mark["from"], &mark["to"]) == (&json!(9), &json!(12)))
            };
            // The first and the last letter of it, and those beside them, counting from 0.
            assert_eq!(
                [has(8, 9), has(9, 10), has(11, 12), has(12, 13)],
                [false, true, true, false],
                "{name}"
            );
        }
    }

    #[test]
    fn each_is_known_by_its_first_lines() {
        for (name, content, kind) in [
            ("a.bed", BED_FILE, "bed"),
            ("a", GFF_FILE, "gff"),
            ("a", VCF_FILE, "vcf"),
            (
                "a.gtf",
                b"c\tx\texon\t1\t2\t.\t+\t.\tgene_id \"a\";\n",
                "gff",
            ),
            ("a.tsv", b"chr1\t0\t5\n", "lines"),
            ("a.bed", b"day\tcups\tprice\n", "lines"),
        ] {
            assert_eq!(seen(name, content)["kind"], kind, "{name}");
        }
        let table = seen("a.tsv", b"chr1\t0\t5\n");
        assert_eq!(table["can"][0]["kind"], "bed", "somebody can still say so");
    }

    #[test]
    fn sequences_and_kinds_are_counted() {
        let sum = ask("a", GFF_FILE, json!({ "is": "sum" })).expect("a sum");
        let one = &sum["sequences"][0];
        assert_eq!(
            (
                &one["name"],
                &one["long"],
                &one["is_long_known"],
                &one["many"]
            ),
            (&json!("chr2"), &json!(500), &json!(true), &json!(3))
        );
        assert_eq!(
            (&sum["sequences"][1]["long"], &sum["all"]),
            (&json!(200), &json!(4))
        );
        assert_eq!(sum["kinds"][0], json!({ "name": "gene", "many": 2 }));
        let sum = ask("a", VCF_FILE, json!({ "is": "sum" })).expect("a sum");
        assert_eq!(
            (&sum["passed"], &sum["failed"], &sum["unchecked"]),
            (&json!(2), &json!(1), &json!(2))
        );
        let kinds: Vec<&Value> = sum["kinds"]
            .as_array()
            .expect("kinds")
            .iter()
            .map(|kind| &kind["name"])
            .collect();
        assert_eq!(kinds, ["gone", "letter", "other", "same", "put_in"]);
    }

    #[test]
    fn genes_know_their_parts() {
        let marks = all_on("a", GFF_FILE, 0, 0, 100);
        assert_eq!(
            (&marks[0]["name"], &marks[0]["id"], &marks[0]["strand"]),
            (&json!("my gene"), &json!("g1"), &json!("+"))
        );
        assert_eq!(
            (&marks[1]["parent"], &marks[2]["parent"]),
            (&json!("g1"), &json!("t1"))
        );
        let gtf = b"c\tx\tgene\t1\t90\t.\t+\t.\tgene_id \"a b\"; gene_name \"B\";\n\
            c\tx\texon\t1\t20\t.\t+\t.\tgene_id \"a b\"; transcript_id \"t\";\n";
        let marks = all_on("a.gtf", gtf, 0, 0, 100);
        assert_eq!(
            (&marks[0]["id"], &marks[0]["name"], &marks[0]["parent"]),
            (&json!("a b"), &json!("B"), &Value::Null)
        );
        assert_eq!(
            (&marks[1]["id"], &marks[1]["parent"]),
            (&json!("t"), &json!("a b"))
        );
        let bed = b"c\t10\t50\tg\t0\t+\t10\t50\t0\t2\t5,10,\t0,30,\n";
        assert_eq!(
            all_on("a.bed", bed, 0, 0, 100)[0]["blocks"],
            json!([[10, 15], [40, 50]])
        );
        let outside = b"c\t10\t50\tg\t0\t+\t10\t50\t0\t2\t5,4000000000,\t0,4000000000,\n";
        assert_eq!(
            all_on("a.bed", outside, 0, 0, 100)[0]["blocks"],
            Value::Null
        );
    }

    #[test]
    fn a_row_of_gff_can_end_before_the_names() {
        let gff = b"##gff-version 2\nc\tx\texon\t1\t2\t.\t+\t.\nc\tx\texon\t4\t8\t.\t-\n";
        let sum = ask("a.gff", gff, json!({ "is": "sum" })).expect("a sum");
        assert_eq!(
            (&sum["all"], &sum["trouble"][0].is_string()),
            (&json!(1), &true)
        );
        assert_eq!(all_on("a.gff", gff, 0, 0, 9)[0]["to"], 2);
    }

    #[test]
    fn a_quoted_value_of_gtf_can_have_any_signs() {
        let gtf = b"c\tx\tCDS\t1\t90\t.\t+\t0\tgene_id \"G\"; transcript_id \"T\"; note \"like; gene_id X\"; end \"open; level 2;\n";
        let mark = &all_on("a.gtf", gtf, 0, 0, 90)[0];
        assert_eq!((&mark["id"], &mark["parent"]), (&json!("T"), &json!("G")));
        let one = ask("a.gtf", gtf, json!({ "is": "one", "at": 0 })).expect("a row");
        let values = one["values"].as_array().expect("values");
        assert_eq!(
            values[7..],
            [
                json!(["gene_id", "G"]),
                json!(["transcript_id", "T"]),
                json!(["note", "like; gene_id X"]),
                json!(["end", "open"]),
                json!(["level", "2"]),
            ]
        );
        // In GFF, a quote is a sign like any other one.
        let gff = b"##gff-version 3\nc\t.\tgene\t5\t40\t.\t+\t.\tNote=6\" long;ID=g;Name=\"n\n";
        assert_eq!(all_on("a.gff", gff, 0, 0, 90)[0]["id"], "g");
    }

    #[test]
    fn a_gene_is_found_by_the_name_that_shows() {
        for words in ["my gene", "MY%20gene", "id=g1"] {
            let find = json!({ "is": "find", "words": words, "from": 0 });
            let found = ask("a", GFF_FILE, find).expect("an answer");
            assert_eq!(found["hit"]["name"], "my gene", "{words}");
        }
    }

    #[test]
    fn a_part_is_one_only_if_what_it_belongs_to_is_there() {
        let wholes = |name: &str, content: &str| -> Vec<bool> {
            let marks = all_on(name, content.as_bytes(), 0, 0, 1000);
            marks.iter().map(|mark| mark["is_part"].is_null()).collect()
        };
        let row = |what: &str, said: &str| format!("c\tS\t{what}\t1\t90\t.\t+\t.\t{said}\n");
        let gene = row("gene", "gene_id \"G\";");
        let transcript = row("transcript", "gene_id \"G\"; transcript_id \"T\";");
        let exon = row("exon", "gene_id \"G\"; transcript_id \"T\";");
        assert_eq!(
            wholes("a.gtf", &format!("{gene}{transcript}{exon}")),
            [true, false, false]
        );
        assert_eq!(
            wholes("a.gtf", &format!("{transcript}{exon}")),
            [true, false]
        );
        assert_eq!(wholes("a.gtf", &exon), [true]);
        let (one, two) = (row("mRNA", "ID=t;Parent=g"), row("exon", "Parent=s,t"));
        assert_eq!(wholes("a.gff", &format!("{two}{one}")), [false, true]);
        assert_eq!(wholes("a.gff", &two), [true]);
        assert_eq!(wholes("a.gff", &row("gene", "ID=g;Parent=g")), [true]);
        let next = json!({ "is": "next", "of": 0, "from": 0 });
        let next = ask("a.gtf", format!("{exon}{transcript}").as_bytes(), next).expect("an answer");
        assert_eq!(
            next["hit"]["at"],
            exon.len(),
            "from transcript to transcript"
        );
    }

    #[test]
    fn a_letter_that_another_variant_took_away_is_no_letter() {
        let kind = |was: &str, is: &str| {
            let row = format!("##fileformat=VCFv4.3\nc\t10\t.\t{was}\t{is}\t.\t.\t.\n");
            let sum = ask("a.vcf", row.as_bytes(), json!({ "is": "sum" })).expect("a sum");
            sum["kinds"][0]["name"].clone()
        };
        for (was, is, right) in [
            ("A", "*", "gone"),
            ("A", "ACC,*", "put_in"),
            ("ACG", "*,A", "gone"),
            ("ACG", "TCG,*", "letter"),
            ("A", "*,<NON_REF>", "gone"),
            ("A", "<NON_REF>", "same"),
            ("A", "C", "letter"),
        ] {
            assert_eq!(kind(was, is), right, "{was} {is}");
        }
    }

    #[test]
    fn a_large_variant_ends_where_it_says_on_its_own_sequence() {
        let to = |is: &str, info: &str| {
            let row = format!("##fileformat=VCFv4.3\nc\t100\t.\tN\t{is}\t.\tPASS\t{info}\n");
            all_on("a.vcf", row.as_bytes(), 0, 0, u64::MAX)[0]["to"].clone()
        };
        for (is, info, right) in [
            ("<DEL>", "SVTYPE=DEL;SVLEN=-500", 600),
            ("<DUP:TANDEM>", "SVLEN=500,20", 600),
            ("<DEL>", "SVLEN=-500;END=700", 700),
            ("<INS>", "SVLEN=500", 100),
            ("A", "SVLEN=500", 100),
            ("<DEL>", "SVLEN=-4294967295", 100),
            ("<DEL>", "SVLEN=long", 100),
            ("<TRA>", "SVTYPE=TRA;CHR2=d;END=90000", 100),
            ("<INV>", "CHR2=c;END=90000", 90_000),
        ] {
            assert_eq!(to(is, info), right, "{is} {info}");
        }
    }

    #[test]
    fn what_is_kept_has_no_empty_room() {
        let content: String = (0..40_000).map(|i| format!("c{i}\t0\t5\n")).collect();
        with_look(content.as_bytes(), |look| {
            let all = All::of(look, Format::Bed).expect("marks");
            assert_eq!(all.marks.capacity(), all.marks.len());
            assert_eq!(all.all.capacity(), all.all.len());
            let least = 40_000 * (size_of::<Mark>() + 4 + size_of::<One>());
            assert_eq!(
                all.size() - all.names.bytes() - all.kinds.capacity() * 40,
                least
            );
        });
    }

    #[test]
    fn variants_say_what_differs_and_whether_they_passed() {
        let marks = all_on("a", VCF_FILE, 0, 0, 500);
        let first = &marks[0];
        assert_eq!(
            (
                &first["name"],
                &first["was"],
                &first["is"],
                &first["passed"]
            ),
            (&json!("rs1"), &json!("ACG"), &json!("A"), &json!(true))
        );
        assert_eq!(
            (
                &marks[1]["passed"],
                &marks[1]["filter"],
                &marks[2]["passed"]
            ),
            (&json!(false), &json!("q10;low"), &Value::Null)
        );
        assert_eq!(marks[2]["to"], 60);
        let only =
            json!({ "is": "span", "of": 0, "from": 0, "to": 500, "places": 9, "passed": false });
        assert_eq!(ask("a", VCF_FILE, only).expect("marks")["many"], 1);
        let one = ask("a", VCF_FILE, json!({ "is": "one", "at": first["at"] })).expect("a row");
        assert_eq!(one["values"][1], json!(["POS", "10"]));
        assert_eq!(one["values"][8], json!(["DB", "yes"]));
        assert_eq!(
            (&one["samples"], &one["many_samples"]),
            (&json!([["mum", "0/1"], ["dad", "1/1"]]), &json!(2))
        );
        ask("a", VCF_FILE, json!({ "is": "one", "at": 5 })).expect_err("nothing is there");
    }

    #[test]
    fn the_next_one_is_found_by_place_and_by_name() {
        let next = |from: u64, back: bool, kinds: Value| {
            let next = json!({ "is": "next", "of": 0, "from": from, "back": back, "kinds": kinds });
            ask("a", VCF_FILE, next).expect("an answer")["hit"]["from"].clone()
        };
        assert_eq!(
            (next(0, false, Value::Null), next(10, false, Value::Null)),
            (json!(9), json!(19))
        );
        assert_eq!(
            next(30, false, Value::Null),
            79,
            "a place without a variant is passed over"
        );
        assert_eq!(
            (next(19, true, Value::Null), next(9, true, Value::Null)),
            (json!(9), Value::Null)
        );
        assert_eq!(next(0, false, json!([2])), 29);
        let gene =
            ask("a", GFF_FILE, json!({ "is": "next", "of": 0, "from": 5 })).expect("an answer");
        assert_eq!(gene["hit"], Value::Null, "an exon is no gene of its own");
        let find = |words: &str| {
            ask(
                "a",
                VCF_FILE,
                json!({ "is": "find", "words": words, "from": 0 }),
            )
            .expect("an answer")["hit"]
                .clone()
        };
        assert_eq!(
            (&find("abc1")["from"], &find("RS1")["from"], find("gone")),
            (&json!(19), &json!(9), Value::Null)
        );
        let first = ask("a", VCF_FILE, json!({ "is": "next", "of": 0, "from": 0 })).expect("one");
        assert_eq!(first["hit"]["was"], find("RS1")["was"]);
        assert!(
            first["hit"]["kind"].is_u64(),
            "a hit says all that a mark says"
        );
    }

    #[test]
    fn many_marks_are_counted_by_place() {
        let mut content = String::from("c\t0\t1000000\twhole\n");
        for i in 0..5000 {
            content += &format!("c\t{}\t{}\n", i * 10, i * 10 + 5);
        }
        let far = json!({ "is": "span", "of": 0, "from": 0, "to": 100_000, "places": 10 });
        let far = ask("a.bed", content.as_bytes(), far).expect("counts");
        assert_eq!((&far["many"], &far["marks"]), (&json!(5001), &Value::Null));
        assert_eq!(
            far["counts"],
            json!([1001, 1001, 1001, 1001, 1001, 1, 1, 1, 1, 1])
        );
        // One that begins far before still shows.
        assert_eq!(
            all_on("a.bed", content.as_bytes(), 0, 900_000, 900_001).len(),
            1
        );
    }

    #[test]
    fn genes_show_without_their_parts_where_all_would_be_too_much() {
        let mut content = String::from("##gff-version 3\n");
        for i in 0..400 {
            content += &format!(
                "c\t.\tgene\t{}\t{}\t.\t+\t.\tID=g{i}\n",
                i * 100 + 1,
                i * 100 + 90
            );
            for j in 0..9 {
                let from = i * 100 + 1 + j * 10;
                content += &format!("c\t.\texon\t{from}\t{}\t.\t+\t.\tParent=g{i}\n", from + 5);
            }
        }
        let far = json!({ "is": "span", "of": 0, "from": 0, "to": 40_000, "places": 10 });
        let far = ask("a", content.as_bytes(), far).expect("genes");
        assert_eq!(
            (&far["many"], &far["is_without_parts"]),
            (&json!(4000), &json!(true))
        );
        assert_eq!(far["marks"].as_array().expect("marks").len(), 400);
    }

    #[test]
    fn broken_lines_are_counted_and_nothing_panics() {
        let content = b"c\t1\t5\nc\t9\t5\nc\t-1\t5\nc\t99999999999\t999999999999\nc\n";
        let sum = ask("a.bed", content, json!({ "is": "sum" })).expect("a sum");
        assert_eq!(
            sum["trouble"],
            json!(["4 lines in it cannot be understood. The first one is at byte 6"])
        );
        let asks = [
            json!({ "is": "sum" }),
            json!({ "is": "names", "words": "2" }),
            json!({ "is": "span", "of": 0, "from": 1, "to": u64::MAX, "places": 0 }),
            json!({ "is": "span", "of": 1, "from": 5, "to": 1, "places": 7, "passed": true, "kinds": [0, 9] }),
            json!({ "is": "next", "of": 0, "from": u64::MAX, "back": true }),
            json!({ "is": "one", "at": 40 }),
            json!({ "is": "one", "at": 142 }),
            json!({ "is": "find", "words": "e", "from": 3 }),
        ];
        survives("a.bed", BED_FILE, &asks);
        survives("a.gff", GFF_FILE, &asks);
        survives("a.vcf", VCF_FILE, &asks);
    }
}
