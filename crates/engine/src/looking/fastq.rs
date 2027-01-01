//! FASTQ: the reads of a sequencing machine, each with its letters and how sure the machine was of
//! every one of them. A read is four lines: a name after `@`, the letters, a line with `+`, and one
//! sign for each letter.

use std::cmp::Reverse;
use std::collections::BinaryHeap;

use serde::Deserialize;
use serde_json::{Value, json};

use super::letters::{
    Parts, Row, Sought, cell_of, each_line, held, opposite, rounded, shown, without_end, words,
};
use super::{Is, Look, No, Reader, Shape, is_text};
use crate::things::Thing;

pub(super) const READER: Reader = Reader {
    kind: "fastq",
    words: "reads of a sequencing machine (FASTQ)",
    shape: Shape::Letters,
    is,
    about: |_| Ok(json!({ "is": "reads" })),
    read,
};

fn is(thing: &Thing) -> Is {
    let lines = thing.start.split(|byte| *byte == b'\n').map(without_end);
    let lines: Vec<&[u8]> = lines.take(4).collect();
    let is_letter = |one: &u8| one.is_ascii_alphabetic() || matches!(one, b'*' | b'-' | b'.');
    let [name, letters, rest @ ..] = &lines[..] else {
        return Is::No;
    };
    if !is_text(thing) || !name.starts_with(b"@") || !letters.iter().all(is_letter) {
        return Is::No;
    }
    let is_called_so = ["fastq", "fq"].contains(&&thing.ending[..]);
    match rest {
        [plus, _] if plus.starts_with(b"+") => match letters.is_empty() && !is_called_so {
            true => Is::Maybe,
            false => Is::Sure("a name after `@`, letters, and a sign for each of them"),
        },
        // The first read is longer than what was looked at.
        [] | [b"" | [b'+', ..]] if is_called_so => {
            Is::Sure("its name says so, and it begins like that")
        }
        _ => Is::No,
    }
}

/// So much of one line is read. No machine gives longer reads.
const LONGEST: usize = 8 * 1024 * 1024;

/// Every 64th read has its place in the index.
const STEP: u64 = 64;

/// So many reads are sent at once, and so many letters of each.
const MOST_READS: usize = 200;
const MOST_LETTERS: usize = 4000;

/// So many of the least sure reads are kept.
const MOST_UNSURE: usize = 1000;

/// The places along a read are counted in so many columns.
const COLUMNS: usize = 1024;

/// The strip with all reads has so many parts.
const ALONG: usize = 240;

/// How sure a machine can be, from 0 to 93.
const SURES: usize = 94;

#[derive(Deserialize)]
#[serde(tag = "is", rename_all = "snake_case", deny_unknown_fields)]
enum Ask {
    /// About all reads.
    Sum,
    /// So many reads from one on, and which part of their letters.
    Reads {
        from: u64,
        most: usize,
        #[serde(default)]
        left: usize,
        wide: usize,
        /// The least sure ones first. There are only so many of them.
        #[serde(default)]
        is_unsure: bool,
    },
    /// The next read from this one on with these words in its name, or with these letters in it.
    Find {
        words: String,
        from: u64,
        #[serde(default)]
        back: bool,
    },
}

fn read(look: &Look<'_>) -> Result<Value, No> {
    let ask = look.asked()?;
    let all = look.kept("fastq", All::size, || {
        look.may_read(look.thing.bytes)?;
        All::of(look)
    })?;
    match ask {
        Ask::Sum => Ok(all.sum()),
        Ask::Reads {
            from,
            most,
            left,
            wide,
            is_unsure,
        } => {
            let most = most.min(MOST_READS);
            let mut reads = Vec::new();
            let mut tell =
                |read: &Read<'_>| reads.push(all.told(read, left, wide.min(MOST_LETTERS)));
            match is_unsure {
                false => all.each(look, from, &mut |read| {
                    if read.number - from < most as u64 {
                        tell(read);
                    }
                    Ok(read.number + 1 - from < most as u64)
                })?,
                true => {
                    let start = usize::try_from(from).unwrap_or(usize::MAX);
                    let mut parts = Parts::of(look)?;
                    let mut bytes = Vec::new();
                    for (_, number, at, long) in all.unsure.iter().skip(start).take(most) {
                        parts.read(*at, (*long).min(4 * LONGEST as u64), &mut bytes)?;
                        let mut lines = bytes.split(|byte| *byte == b'\n').map(without_end);
                        let name = lines.next().unwrap_or_default();
                        let letters = lines.next().unwrap_or_default();
                        let quality = lines.nth(1).unwrap_or_default();
                        tell(&Read {
                            number: *number,
                            at: *at,
                            name: name.get(1..).unwrap_or_default(),
                            letters,
                            long: letters.len() as u64,
                            quality,
                        });
                    }
                }
            }
            let many = if is_unsure {
                all.unsure.len() as u64
            } else {
                all.many
            };
            Ok(json!({ "from": from, "many": many, "reads": reads }))
        }
        Ask::Find { words, from, back } => {
            Ok(json!({ "hit": all.find(look, &words, from, back)? }))
        }
    }
}

/// One read as it stands in the file.
struct Read<'a> {
    /// From 0 on.
    number: u64,
    at: u64,
    name: &'a [u8],
    letters: &'a [u8],
    /// How many letters there are, also if only the start of them is here.
    long: u64,
    quality: &'a [u8],
}

/// What stands in the next line.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Next {
    Name,
    Letters,
    Plus,
    Quality,
}

/// Goes through the reads from there on, where one begins, and gives why one is broken. `tell` hears
/// also where the next one begins.
fn each_read(
    look: &Look<'_>,
    from: u64,
    first: u64,
    tell: &mut dyn FnMut(&Read<'_>, u64) -> Result<bool, No>,
) -> Result<Option<String>, No> {
    let (mut next, mut number, mut at) = (Next::Name, first, from);
    let (mut name, mut letters, mut long) = (Vec::new(), Vec::new(), 0);
    let mut trouble = None;
    each_line(
        look,
        from,
        LONGEST,
        &mut |Row {
                  at: row,
                  text,
                  bytes,
                  is_cut,
              }| {
            let mut broken = |why: &str| {
                trouble = Some(format!(
                    "Read {} is broken, at byte {row}: {why}",
                    number + 1
                ));
                Ok(false)
            };
            match next {
                // Many files end with an empty line.
                Next::Name if text.is_empty() => return Ok(true),
                Next::Name => {
                    let Some(text) = text.strip_prefix(b"@") else {
                        return broken("its name does not begin with `@`");
                    };
                    at = row;
                    name.clear();
                    name.extend(&text[..text.len().min(1000)]);
                    next = Next::Letters;
                }
                Next::Letters => {
                    letters.clear();
                    letters.extend(text);
                    long = if is_cut { bytes - 1 } else { text.len() as u64 };
                    next = Next::Plus;
                }
                Next::Plus if text.first() == Some(&b'+') => next = Next::Quality,
                Next::Plus => return broken("no line with `+` comes after its letters"),
                Next::Quality => {
                    if text.len() != letters.len() {
                        return broken(&format!(
                            "it has {} letters, and {} signs for how sure they are",
                            letters.len(),
                            text.len()
                        ));
                    }
                    if text.iter().any(|sign| !(b'!'..=b'~').contains(sign)) {
                        return broken("a sign for how sure a letter is does not exist");
                    }
                    let read = Read {
                        number,
                        at,
                        name: &name,
                        letters: &letters,
                        long,
                        quality: text,
                    };
                    number += 1;
                    next = Next::Name;
                    return tell(&read, row + bytes);
                }
            }
            Ok(true)
        },
    )?;
    if next != Next::Name && trouble.is_none() {
        trouble = Some(format!("The file ends inside of read {}", number + 1));
    }
    Ok(trouble)
}

/// What is counted in one column of places along the reads.
#[derive(Clone, Copy)]
struct Column {
    /// A, C, G, T, and any other letter.
    letters: [u64; 5],
    signs: [u64; SURES],
}

impl Column {
    const NONE: Self = Self {
        letters: [0; 5],
        signs: [0; SURES],
    };

    fn and(&mut self, other: &Self) {
        for (one, other) in self.letters.iter_mut().zip(other.letters) {
            *one += other;
        }
        for (one, other) in self.signs.iter_mut().zip(other.signs) {
            *one += other;
        }
    }
}

/// Which of A, C, G, T it is, or 4 for another one.
const LETTER: [u8; 256] = {
    let mut all = [4; 256];
    let known = [(b'A', 0), (b'C', 1), (b'G', 2), (b'T', 3), (b'U', 3)];
    let mut at = 0;
    while at < known.len() {
        let (letter, class) = known[at];
        all[letter as usize] = class;
        all[letter.to_ascii_lowercase() as usize] = class;
        at += 1;
    }
    all
};

/// All of a file.
struct All {
    many: u64,
    letters: u64,
    shortest: u64,
    longest: u64,
    /// Where every 64th read begins.
    at: Vec<u64>,
    /// How many letters one column stands for.
    each: usize,
    columns: Vec<Column>,
    /// How many reads have which length, in steps of `long_each`.
    longs: Vec<u64>,
    long_each: u64,
    /// The least sure reads: how likely each letter is wrong, which one, where it is, and how many bytes.
    unsure: Vec<(f32, u64, u64, u64)>,
    /// The file cut into parts of the same size: how many letters each has, and how much doubt.
    along: Vec<(u64, f64)>,
    /// What stands for 0: 33, or 64 in files from before 2011.
    zero: u8,
    trouble: Option<String>,
}

/// How likely a letter is wrong.
fn doubt_of(sure: f64) -> f64 {
    10_f64.powf(-sure / 10.0)
}

/// So many different lengths are counted at most.
const LONGS: usize = 48;

impl All {
    fn size(&self) -> usize {
        held(&self.at) + held(&self.columns) + held(&self.unsure) + held(&self.along)
    }

    fn of(look: &Look<'_>) -> Result<Self, No> {
        let mut all = Self {
            many: 0,
            letters: 0,
            shortest: u64::MAX,
            longest: 0,
            at: Vec::new(),
            each: 1,
            columns: Vec::new(),
            longs: vec![0; LONGS],
            long_each: 1,
            unsure: Vec::new(),
            along: vec![(0, 0.0); ALONG],
            zero: b'!',
            trouble: None,
        };
        // The doubt of each sign, as if 33 stood for 0. Another zero changes all of them alike.
        let doubts: Vec<f32> = (0..=255_u8)
            .map(|sign| doubt_of(f64::from(sign) - 33.0) as f32)
            .collect();
        // The surest one of the least sure ones is on top, so that a less sure one takes its place.
        let mut unsure: BinaryHeap<Reverse<(Order, u64, u64, u64)>> = BinaryHeap::new();
        all.trouble = each_read(look, 0, 0, &mut |read, next| {
            if read.number % STEP == 0 {
                all.at.push(read.at);
            }
            all.many += 1;
            all.letters += read.long;
            all.shortest = all.shortest.min(read.long);
            all.longest = all.longest.max(read.long);
            all.add_long(read.long);
            let doubt = all.add_letters(read, &doubts);
            let part = &mut all.along[cell_of(read.at, 0, look.thing.bytes, ALONG)];
            part.0 += read.letters.len() as u64;
            part.1 += f64::from(doubt);
            if read.letters.is_empty() {
                return Ok(true);
            }
            let doubt = Order(doubt / read.letters.len() as f32);
            let is_among = unsure.len() < MOST_UNSURE
                || unsure
                    .peek()
                    .is_some_and(|Reverse((least, ..))| *least < doubt);
            if is_among {
                unsure.push(Reverse((doubt, read.number, read.at, next - read.at)));
                if unsure.len() > MOST_UNSURE {
                    unsure.pop();
                }
            }
            Ok(true)
        })?;
        if all.many == 0 {
            let why = all.trouble.unwrap_or_else(|| "It has no reads".to_owned());
            return Err(No::Wrong(why));
        }
        all.at.shrink_to_fit();
        all.columns.shrink_to_fit();
        all.zero = all.find_zero();
        all.unsure = (unsure.into_iter())
            .map(|Reverse((Order(doubt), number, at, bytes))| (doubt, number, at, bytes))
            .collect();
        (all.unsure)
            .sort_unstable_by(|one, other| other.0.total_cmp(&one.0).then(one.1.cmp(&other.1)));
        Ok(all)
    }

    fn add_long(&mut self, long: u64) {
        while long / self.long_each >= LONGS as u64 {
            // Two columns become one, so that all lengths fit.
            for at in 0..LONGS {
                let two = self.longs.get(2 * at..2 * at + 2);
                self.longs[at] = two.map_or(0, |two| two.iter().sum());
            }
            self.long_each *= 2;
        }
        self.longs[(long / self.long_each) as usize] += 1;
    }

    /// Counts the letters of a read, and gives how much doubt there is in all of them together.
    fn add_letters(&mut self, read: &Read<'_>, doubts: &[f32]) -> f32 {
        let long = read.letters.len();
        while long.div_ceil(self.each) > COLUMNS {
            for at in 0..self.columns.len().div_ceil(2) {
                let mut both = self.columns[2 * at];
                if let Some(second) = self.columns.get(2 * at + 1) {
                    both.and(second);
                }
                self.columns[at] = both;
            }
            self.columns.truncate(self.columns.len().div_ceil(2));
            self.each *= 2;
        }
        let columns = long.div_ceil(self.each);
        if self.columns.len() < columns {
            self.columns.resize(columns, Column::NONE);
        }
        let mut doubt = 0.0;
        let mut add = |column: &mut Column, letter: &u8, sign: &u8| {
            column.letters[usize::from(LETTER[usize::from(*letter)])] += 1;
            // Every sign was looked at before and is in this range.
            column.signs[usize::from(sign.saturating_sub(b'!')).min(SURES - 1)] += 1;
            doubt += doubts[usize::from(*sign)];
        };
        let both = read.letters.iter().zip(read.quality);
        if self.each == 1 {
            for (column, (letter, sign)) in self.columns.iter_mut().zip(both) {
                add(column, letter, sign);
            }
        } else {
            for (at, (letter, sign)) in both.enumerate() {
                add(&mut self.columns[at / self.each], letter, sign);
            }
        }
        doubt
    }

    /// Very old files count from another sign, and then no sign below that one is there.
    fn find_zero(&self) -> u8 {
        let has = |signs: std::ops::Range<usize>| {
            (self.columns.iter())
                .any(|column| column.signs[signs.clone()].iter().any(|many| *many > 0))
        };
        // 64 stands for 0 and 104 is the surest of the old ones. Newer files can have only signs up
        // to 83, which means 50 there. Such a file is a newer one, as nearly all are.
        let of = |sign: u8| usize::from(sign - b'!');
        match !has(0..of(64)) && has(of(84)..of(105)) && !has(of(105)..SURES) {
            true => 64,
            false => b'!',
        }
    }

    fn sum(&self) -> Value {
        let shift = usize::from(self.zero - b'!');
        let mut sures = [0_u64; SURES];
        let mut letters = [0_u64; 5];
        let columns = self.columns.iter().map(|column| {
            for (sum, many) in sures.iter_mut().zip(&column.signs[shift..]) {
                *sum += many;
            }
            for (sum, many) in letters.iter_mut().zip(column.letters) {
                *sum += many;
            }
            let all: u64 = column.letters.iter().sum();
            let share = |many: u64| rounded(many as f64 / all.max(1) as f64);
            let part = |part: f64| part_of(&column.signs[shift..], all, part);
            json!({
                "low": part(0.1), "from": part(0.25), "middle": part(0.5), "to": part(0.75), "high": part(0.9),
                "letters": column.letters.map(share), "many": all,
            })
        });
        let columns: Vec<Value> = columns.collect();
        let all: u64 = letters.iter().sum();
        let wrong =
            (sures.iter().enumerate()).map(|(sure, many)| doubt_of(sure as f64) * *many as f64);
        let known: u64 = letters[..4].iter().sum();
        // The doubt was counted as if 33 stood for 0.
        let times = 10_f64.powf(shift as f64 / 10.0);
        let along = self.along.iter().map(|(many, doubt)| {
            (*many > 0).then(|| (times * doubt / *many as f64 * 1e6).round() / 1e6)
        });
        let last = self.longs.iter().rposition(|many| *many > 0).unwrap_or(0);
        json!({
            "many": self.many, "all": self.letters, "shortest": self.shortest, "longest": self.longest,
            // How likely one letter is wrong.
            "doubt": wrong.sum::<f64>() / all.max(1) as f64,
            "sure30": rounded(sures[30..].iter().sum::<u64>() as f64 / all.max(1) as f64),
            "strong": rounded((letters[1] + letters[2]) as f64 / known.max(1) as f64),
            "unknown": letters[4],
            "each": self.each, "columns": columns,
            "longs": { "each": self.long_each, "many": self.longs[..=last] },
            // How likely a letter is wrong in each part of the file, from its first read to its last.
            "along": along.collect::<Vec<_>>(),
            "unsure": self.unsure.len(), "zero": self.zero,
            "trouble": self.trouble.iter().collect::<Vec<_>>(),
        })
    }

    /// Goes through the reads from this one on.
    fn each(
        &self,
        look: &Look<'_>,
        from: u64,
        tell: &mut dyn FnMut(&Read<'_>) -> Result<bool, No>,
    ) -> Result<(), No> {
        let step = usize::try_from(from / STEP).unwrap_or(usize::MAX);
        let Some(at) = self.at.get(step).filter(|_| from < self.many) else {
            return Ok(());
        };
        each_read(look, *at, from / STEP * STEP, &mut |read, _| {
            Ok(read.number < from || tell(read)?)
        })?;
        Ok(())
    }

    /// A read with a part of its letters.
    fn told(&self, read: &Read<'_>, left: usize, wide: usize) -> Value {
        let long = read.letters.len();
        let part = left.min(long)..left.saturating_add(wide).min(long);
        let sure = |sign: &u8| f64::from(sign.saturating_sub(self.zero));
        let doubt: f64 = read.quality.iter().map(|sign| doubt_of(sure(sign))).sum();
        let count = |letters: &[u8]| {
            let is = |one: &&u8| letters.contains(&one.to_ascii_uppercase());
            read.letters.iter().filter(is).count()
        };
        let known = count(b"ACGTU");
        // Counted from 0 on in any file, so that the app needs to know nothing about the signs.
        let signs = (read.quality[part.clone()].iter())
            .map(|sign| char::from(sign.saturating_sub(self.zero).min(93) + b'!'));
        json!({
            "number": read.number, "name": words(read.name, 300), "long": read.long,
            "letters": shown(&read.letters[part]), "signs": signs.collect::<String>(),
            // How likely one letter of it is wrong.
            "doubt": (long > 0).then(|| doubt / long as f64),
            "strong": (known > 0).then(|| rounded(count(b"CG") as f64 / known as f64)),
            "unknown": long - known,
        })
    }

    fn find(&self, look: &Look<'_>, wanted: &str, from: u64, back: bool) -> Result<Value, No> {
        let wanted = wanted.trim();
        if wanted.is_empty() {
            return Ok(Value::Null);
        }
        look.may_read(look.thing.bytes)?;
        let is_letters =
            wanted.len() >= 4 && wanted.bytes().all(|one| b"ACGTUNacgtun".contains(&one));
        let words = wanted.to_lowercase();
        let across: Vec<u8> = wanted
            .bytes()
            .rev()
            .map(|one| opposite(one, false))
            .collect();
        let mut both = [Sought::new(wanted.as_bytes()), Sought::new(&across)];
        let mut hit = Value::Null;
        self.each(look, if back { 0 } else { from }, &mut |read| {
            if back && read.number >= from {
                return Ok(false);
            }
            if String::from_utf8_lossy(read.name)
                .to_lowercase()
                .contains(&words)
            {
                hit = json!({ "number": read.number });
                return Ok(back);
            }
            for (sought, is_across) in both.iter_mut().zip([false, true]) {
                sought.begins_anew();
                let end =
                    is_letters.then(|| read.letters.iter().position(|one| sought.takes(*one)));
                if let Some(end) = end.flatten() {
                    let first = end + 1 - wanted.len();
                    hit = json!({
                        "number": read.number, "from": first, "to": end + 1, "is_across": is_across,
                    });
                    return Ok(back);
                }
            }
            Ok(true)
        })?;
        Ok(hit)
    }
}

/// Orders shares, of which none is missing.
#[derive(Debug, Clone, Copy, PartialEq)]
struct Order(f32);

impl Eq for Order {}

impl PartialOrd for Order {
    fn partial_cmp(&self, other: &Self) -> Option<std::cmp::Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for Order {
    fn cmp(&self, other: &Self) -> std::cmp::Ordering {
        self.0.total_cmp(&other.0)
    }
}

/// The value that this share of all is not above.
fn part_of(signs: &[u64], all: u64, part: f64) -> usize {
    let wanted = ((all as f64 * part).ceil() as u64).clamp(1, all.max(1));
    let mut sum = 0;
    let at = signs.iter().position(|many| {
        sum += many;
        sum >= wanted
    });
    at.unwrap_or(0)
}

#[cfg(test)]
mod tests {
    use super::super::letters::testing::{made, survives};
    use super::super::testing::{ask, seen};
    use super::*;

    /// `I` is 40, `5` is 20 and `!` is 0.
    const SMALL: &[u8] =
        b"@one first\nACGT\n+\nIII5\n@two\r\nGGN\r\n+two\r\n5!!\r\n@three\nTTTTTT\n+\nIIIIII\n";

    fn reads(content: &[u8], asked: Value) -> Vec<Value> {
        let got = ask("a.fastq", content, asked).expect("reads");
        got["reads"].as_array().expect("a list").clone()
    }

    #[test]
    fn it_is_known_by_its_four_lines() {
        assert_eq!(seen("a", SMALL)["kind"], "fastq");
        let long = [b"@a\n".to_vec(), vec![b'A'; 9000]].concat();
        assert_eq!(seen("a.fq", &long)["kind"], "fastq");
        assert_eq!(seen("a.txt", b"@you\nhello\nthere\n")["kind"], "lines");
        // What is looked at can end at any place of the first read.
        for many in (2030..2060).chain(4080..4100) {
            let (letters, signs) = ("A".repeat(many), "I".repeat(many));
            let content = format!("@a\n{letters}\n+a\n{signs}\n");
            assert_eq!(
                seen("a.fastq", content.as_bytes())["kind"],
                "fastq",
                "{many}"
            );
        }
        // A machine can leave out all letters of the first one.
        let empty = b"@a\n\n+\n\n@b\nACGT\n+\nIIII\n";
        assert_eq!(seen("a.fastq", empty)["kind"], "fastq");
        let sum = ask("a.fastq", empty, json!({ "is": "sum" })).expect("a sum");
        assert_eq!((&sum["many"], &sum["all"]), (&json!(2), &json!(4)));
        assert_eq!(seen("a.txt", empty)["kind"], "lines");
        assert_eq!(seen("a.fastq", b"@you\nhello there\n")["kind"], "lines");
    }

    #[test]
    fn all_reads_are_counted() {
        let sum = ask("a", SMALL, json!({ "is": "sum" })).expect("a sum");
        assert_eq!((&sum["many"], &sum["all"]), (&json!(3), &json!(13)));
        assert_eq!(
            (&sum["shortest"], &sum["longest"], &sum["unknown"]),
            (&json!(3), &json!(6), &json!(1))
        );
        let columns = sum["columns"].as_array().expect("columns");
        assert_eq!((columns.len(), &sum["each"]), (6, &json!(1)));
        // At the first place: 40, 20 and 40.
        assert_eq!(
            (
                &columns[0]["low"],
                &columns[0]["middle"],
                &columns[0]["many"]
            ),
            (&json!(20), &json!(40), &json!(3))
        );
        assert_eq!(
            columns[0]["letters"],
            json!([0.333, 0.0, 0.333, 0.333, 0.0])
        );
        assert_eq!(
            sum["longs"],
            json!({ "each": 1, "many": [0, 0, 0, 1, 1, 0, 1] })
        );
        assert_eq!(sum["trouble"], json!([]));
        assert_eq!(
            (sum["along"].as_array().map(Vec::len), &sum["along"][5]),
            (Some(240), &Value::Null)
        );
        let first = sum["along"][0].as_f64().expect("a share");
        assert!((first - 0.0103 / 4.0).abs() < 0.0001, "{first}");
    }

    #[test]
    fn reads_come_from_any_place_and_the_least_sure_ones_first() {
        let some = reads(
            SMALL,
            json!({ "is": "reads", "from": 1, "most": 9, "left": 1, "wide": 2 }),
        );
        assert_eq!(some.len(), 2);
        assert_eq!(
            (&some[0]["name"], &some[0]["number"], &some[0]["long"]),
            (&json!("two"), &json!(1), &json!(3))
        );
        assert_eq!(
            (&some[0]["letters"], &some[0]["signs"], &some[0]["unknown"]),
            (&json!("GN"), &json!("!!"), &json!(1))
        );
        let worst = reads(
            SMALL,
            json!({ "is": "reads", "from": 0, "most": 9, "wide": 9, "is_unsure": true }),
        );
        let worst: Vec<&Value> = worst.iter().map(|read| &read["number"]).collect();
        assert_eq!(worst, [&json!(1), &json!(0), &json!(2)]);
        assert_eq!(
            reads(
                SMALL,
                json!({ "is": "reads", "from": 3, "most": 9, "wide": 9 })
            )
            .len(),
            0
        );
        // Over the steps of the index.
        let many: String = (0..1000).map(|i| format!("@r{i}\nAC\n+\nII\n")).collect();
        let one = reads(
            many.as_bytes(),
            json!({ "is": "reads", "from": 777, "most": 2, "wide": 9 }),
        );
        assert_eq!(
            (&one[0]["name"], &one[1]["name"]),
            (&json!("r777"), &json!("r778"))
        );
    }

    #[test]
    fn very_long_reads_are_counted_in_wider_places() {
        let letters = made(5000, 1, b"ACGT");
        let signs = [vec![b'I'; 2500], vec![b'+'; 2500]].concat();
        let content = [
            b"@short\nAC\n+\nII\n@long\n",
            &letters[..],
            b"\n+\n",
            &signs,
            b"\n",
        ]
        .concat();
        let sum = ask("a", &content, json!({ "is": "sum" })).expect("a sum");
        let columns = sum["columns"].as_array().expect("columns");
        assert_eq!((&sum["each"], columns.len()), (&json!(8), 625));
        assert_eq!(
            (&columns[0]["many"], &columns[1]["many"]),
            (&json!(10), &json!(8))
        );
        assert_eq!(
            (&columns[100]["middle"], &columns[600]["middle"]),
            (&json!(40), &json!(10))
        );
        assert_eq!(sum["longs"]["each"], 128);
        let counted: u64 = sum["longs"]["many"]
            .as_array()
            .expect("many")
            .iter()
            .filter_map(Value::as_u64)
            .sum();
        assert_eq!(counted, 2);
    }

    #[test]
    fn old_files_count_from_another_sign() {
        let sum = |signs: &str| {
            let content = format!("@a\nACGT\n+\n{signs}\n");
            ask("a", content.as_bytes(), json!({ "is": "sum" })).expect("a sum")
        };
        assert_eq!(
            (&sum("hhhB")["zero"], &sum("hhhB")["columns"][0]["middle"]),
            (&json!(64), &json!(40))
        );
        assert_eq!(sum("IIII")["zero"], 33);
        for newer in ["KKKK", "JKLM", "SSSS"] {
            assert_eq!(
                sum(newer)["zero"],
                33,
                "{newer} is very sure in newer files"
            );
        }
        assert_eq!(sum("KKKT")["zero"], 64);
        assert_eq!(sum("~~~~")["zero"], 33, "93 is as sure as a machine can be");
    }

    #[test]
    fn a_read_is_found_by_its_name_and_its_letters() {
        let find = |words: &str, from: u64, back: bool| {
            let find = json!({ "is": "find", "words": words, "from": from, "back": back });
            ask("a", SMALL, find).expect("an answer")["hit"].clone()
        };
        assert_eq!(find("THREE", 0, false), json!({ "number": 2 }));
        assert_eq!(find("one", 1, false), Value::Null);
        assert_eq!(find("one", 2, true), json!({ "number": 0 }));
        assert_eq!(
            find("AAAA", 0, false),
            json!({ "number": 2, "from": 0, "to": 4, "is_across": true })
        );
        assert_eq!(find("ACGT", 0, false)["is_across"], false);
    }

    #[test]
    fn a_broken_file_shows_what_is_good_and_says_where_it_breaks() {
        let broken = [SMALL, b"@four\nACG\n+\nII\n@five\nA\n+\nI\n"].concat();
        let sum = ask("a", &broken, json!({ "is": "sum" })).expect("a sum");
        assert_eq!(sum["many"], 3);
        let why =
            "Read 4 is broken, at byte 80: it has 3 letters, and 2 signs for how sure they are";
        assert_eq!(sum["trouble"], json!([why]));
        let cut = ask("a", &SMALL[..60], json!({ "is": "sum" })).expect("a sum");
        assert_eq!(cut["trouble"], json!(["The file ends inside of read 3"]));
        let asks = [
            json!({ "is": "sum" }),
            json!({ "is": "reads", "from": 1, "most": u64::MAX, "left": 2, "wide": u64::MAX }),
            json!({ "is": "reads", "from": u64::MAX, "most": 1, "left": u64::MAX, "wide": 1 }),
            json!({ "is": "reads", "from": 1, "most": 5, "wide": 5, "is_unsure": true }),
            json!({ "is": "find", "words": "GGGG", "from": 0 }),
            json!({ "is": "find", "words": "t", "from": u64::MAX, "back": true }),
        ];
        survives("a.fastq", SMALL, &asks);
    }
}
