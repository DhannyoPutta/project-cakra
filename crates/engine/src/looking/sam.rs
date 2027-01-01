//! SAM: reads that were laid on a reference. One pass gives how much was read at each place, and
//! which bytes have the reads of which part, so that a window needs only its own. The file can be
//! in any order, but it is much lighter if it is in the order of the places.

use std::collections::BTreeMap;
use std::ops::Range;
use std::sync::{Arc, Mutex, PoisonError};

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::letters::{Names, Parts, each_line, number, shown, start_of_cell, words};
use super::{Is, Look, No, Reader, Shape, is_text};
use crate::things::Thing;

pub(super) const READER: Reader = Reader {
    kind: "sam",
    words: "reads laid on a reference (SAM)",
    shape: Shape::Letters,
    is,
    about: |_| Ok(json!({ "is": "laid" })),
    read,
};

fn is(thing: &Thing) -> Is {
    let first = thing.start.split(|byte| *byte == b'\n').next();
    let first = first.unwrap_or_default();
    let tags = [&b"@HD\t"[..], b"@SQ\t", b"@RG\t", b"@PG\t", b"@CO\t"];
    if !is_text(thing) {
        return Is::No;
    }
    if tags.iter().any(|tag| first.starts_with(tag)) {
        return Is::Sure("it begins with what is said about its reads");
    }
    match (Line::of(first).is_some(), &thing.ending[..]) {
        (true, "sam") => Is::Sure("its name says so, and its first line is a read"),
        (true, _) => Is::Maybe,
        _ => Is::No,
    }
}

/// So much of one line is read.
const LONGEST: usize = 16 * 1024 * 1024;

/// So many reads after each other share an entry in the index, if they are in order.
const TOGETHER: u32 = 64;
const MOST_TOGETHER: u64 = 1024 * 1024;

/// So many entries fit into the memory.
const MOST_RUNS: usize = 6_000_000;

/// So many places of all sequences have a count of their own. If there are more places, two and two
/// share one, and so on.
const MOST_BINS: usize = 8 * 1024 * 1024;

/// Single reads are read only for parts up to so many letters.
const MOST_NEAR: u64 = 20_000;

/// Reads wait in so many bytes of memory until no other one can begin before them.
const MOST_WAITING: usize = 64 * 1024 * 1024;

/// Letters are sent only for parts up to so many.
const MOST_LETTERS: u64 = 2000;

/// So many reads are sent, in so many rows.
const MOST_READS: usize = 6000;
const MOST_ROWS: usize = 400;

/// All reads of an answer together can have so many places where something is different. A few bytes
/// of a file can claim very many of them.
const MOST_ENTRIES: usize = 300_000;

const MOST_PLACES: usize = 4000;
const MOST_NAMES: usize = 1000;

/// A place differs from the reference if so many reads say so, and this share of all of them.
const LEAST_DIFFER: u32 = 2;
const LEAST_SHARE: f64 = 0.2;

/// So many places that differ are listed.
const MOST_DIFFER: usize = 20_000;

/// A read without letters can claim any length, and any read that so many are gone. This is more
/// than any machine reads.
const LONGEST_READ: u64 = 4 * 1024 * 1024;

/// So many pieces of a sequence, each of so many places, are counted at a time.
const MOST_OPEN: usize = 400;
const PIECE: u32 = 4096;

/// After so many steps, somebody has to say whether to go on.
const MOST_STEPS: usize = 50_000_000;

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
    /// How often each place was read, and the reads themselves if it is not too much.
    Span {
        of: u32,
        from: u64,
        to: u64,
        places: usize,
        rows: usize,
    },
    /// What the reads say at one place.
    Place { of: u32, at: u64 },
    /// All that is known about the read that begins at this byte.
    Read { at: u64 },
    /// All places of a sequence where many reads differ from the reference.
    Differs { of: u32 },
    /// The first read from this byte on with these words in its name.
    Find { words: String, from: u64 },
}

fn read(look: &Look<'_>) -> Result<Value, No> {
    let ask = look.asked()?;
    if let Ask::Read { at } = ask {
        return one_read(look, at);
    }
    let all = look.kept("sam", All::size, || {
        look.may_read(look.thing.bytes)?;
        All::of(look)
    })?;
    match ask {
        Ask::Sum => Ok(all.sum()),
        Ask::Names { words, from } => Ok(all.named(&words.to_lowercase(), from)),
        Ask::Span {
            of,
            from,
            to,
            places,
            rows,
        } => {
            let long = all.one(look, of)?.long;
            let from = from.min(long);
            let to = to.clamp(from, long);
            if to - from > MOST_NEAR {
                return Ok(all.far(of, from, to, places.clamp(1, MOST_PLACES)));
            }
            match all.near(look, of, from as u32..to as u32, rows.min(MOST_ROWS)) {
                Err(No::Heavy(_)) => Ok(all.only_counted(of, from, to)),
                near => near,
            }
        }
        Ask::Place { of, at } => all.place(look, of, at),
        Ask::Differs { of } => all.differs(look, of),
        Ask::Find { words, from } => Ok(json!({ "hit": find(look, &words, from)? })),
        Ask::Read { .. } => Ok(Value::Null),
    }
}

/// What a flag says about a read.
mod flag {
    pub const NOT_LAID: u16 = 0x4;
    pub const BACK: u16 = 0x10;
    pub const SECOND_PLACE: u16 = 0x100;
    pub const FAILED: u16 = 0x200;
    pub const AGAIN: u16 = 0x400;
    pub const REST: u16 = 0x800;
    /// These do not count as something that was read there.
    pub const NOT_COUNTED: u16 = SECOND_PLACE | FAILED | AGAIN;
    /// In the words of the app.
    pub const WORDS: [(u16, &str); 4] = [
        (SECOND_PLACE, "second_place"),
        (FAILED, "failed"),
        (AGAIN, "again"),
        (REST, "rest"),
    ];
}

/// One line about a read, taken apart but not believed.
struct Line<'a> {
    name: &'a [u8],
    flag: u16,
    reference: &'a [u8],
    /// From 1 on, or 0 if it is not known.
    place: u32,
    sure: u8,
    cigar: &'a [u8],
    letters: &'a [u8],
    signs: &'a [u8],
    /// The columns after the first eleven, and the three about the other read of its pair.
    tags: &'a [u8],
    pair: [&'a [u8]; 3],
}

impl<'a> Line<'a> {
    fn of(line: &'a [u8]) -> Option<Self> {
        let mut rest = Some(line);
        let mut next = || {
            let line = rest?;
            let end = line.iter().position(|byte| *byte == b'\t');
            rest = end.map(|end| &line[end + 1..]);
            Some(&line[..end.unwrap_or(line.len())])
        };
        let name = next()?;
        let flag = u16::try_from(number(next()?)?).ok()?;
        let reference = next()?;
        let place = number(next()?)?;
        let sure = u8::try_from(number(next()?)?).ok()?;
        let cigar = next()?;
        let pair = [next()?, next()?, next()?];
        let (letters, signs) = (next()?, next()?);
        Some(Self {
            name,
            flag,
            reference,
            place,
            sure,
            cigar,
            letters,
            signs,
            tags: rest.unwrap_or_default(),
            pair,
        })
    }

    fn tag(&self, wanted: &[u8; 2]) -> Option<&'a [u8]> {
        let mut tags = self.tags.split(|byte| *byte == b'\t');
        tags.find_map(|tag| tag.strip_prefix(wanted)?.strip_prefix(b":")?.get(2..))
    }

    fn is_laid(&self) -> bool {
        self.flag & flag::NOT_LAID == 0
            && self.place > 0
            && self.reference != b"*"
            && self.cigar != b"*"
    }

    /// The steps of how it lies there: a sign and how many letters.
    fn steps(&self) -> impl Iterator<Item = Option<(u8, u32)>> + 'a {
        let mut rest = self.cigar;
        std::iter::from_fn(move || {
            if rest.is_empty() {
                return None;
            }
            let end = rest.iter().position(|byte| !byte.is_ascii_digit());
            let step = end.and_then(|end| Some((rest[end], number(&rest[..end])?)));
            let step = step.filter(|(sign, many)| b"MIDNSHP=X".contains(sign) && *many > 0);
            rest = end.map_or(&[][..], |end| &rest[end + 1..]);
            Some(step)
        })
    }

    /// On so many places it is, or says that a letter is gone. Without letters, a few bytes can claim
    /// very many, and to go through them takes as long as reading them.
    fn claims(&self) -> u64 {
        let steps = self.steps().flatten();
        let steps = steps.filter(|(sign, _)| is_read(*sign) || *sign == b'D');
        steps.map(|(_, many)| u64::from(many)).sum()
    }

    /// Which places it covers. Nothing if it does not fit to its letters or to any sequence.
    fn covers(&self) -> Option<Range<u32>> {
        let (mut there, mut own, mut gone) = (0_u64, 0_u64, 0_u64);
        for step in self.steps() {
            let (sign, many) = step?;
            if has_place(sign) {
                there += u64::from(many);
            }
            if sign == b'D' {
                gone += u64::from(many);
            }
            if has_letters(sign) {
                own += u64::from(many);
            }
        }
        let is_right = match self.letters {
            b"*" => own <= LONGEST_READ,
            letters => own == letters.len() as u64,
        };
        let from = self.place.checked_sub(1)?;
        let to = u32::try_from(u64::from(from) + there).ok()?;
        // Nothing that is read is longer than this, and a claimed length costs time.
        let is_right = is_right && there > 0 && gone <= LONGEST_READ;
        is_right.then_some(from..to)
    }
}

/// Whether a step goes on along the reference.
fn has_place(sign: u8) -> bool {
    matches!(sign, b'M' | b'=' | b'X' | b'D' | b'N')
}

/// Whether a step uses letters of the read.
fn has_letters(sign: u8) -> bool {
    matches!(sign, b'M' | b'=' | b'X' | b'I' | b'S')
}

fn is_read(sign: u8) -> bool {
    matches!(sign, b'M' | b'=' | b'X')
}

/// Reads that stand after each other in the file.
#[derive(Debug, Clone, Copy)]
struct Run {
    of: u32,
    /// All of them lie between these places.
    from: u32,
    to: u32,
    many: u32,
    at: u64,
    bytes: u64,
    /// The end of the last one of these and all before them on the same sequence.
    reach: u32,
}

#[derive(Debug, Clone, Default)]
struct One {
    long: u64,
    is_long_known: bool,
    many: u64,
    /// How many letters of reads lie on each place, or on so many places together.
    bins: Vec<u32>,
    runs: Range<usize>,
}

#[derive(Debug, Default, Serialize)]
struct Counts {
    /// All lines with a read.
    reads: u64,
    laid: u64,
    back: u64,
    again: u64,
    second_place: u64,
    rest: u64,
    failed: u64,
    /// Those that say how they differ from the reference.
    known: u64,
    /// Lines that are no reads, or that say something that cannot be.
    broken: u64,
    /// Sure of its place: 0, under 10, under 30, under 60, and 60 or more.
    sure: [u64; 5],
}

struct All {
    names: Names,
    all: Vec<One>,
    runs: Vec<Run>,
    /// One bin stands for 2 to the power of this many places.
    shift: u32,
    counts: Counts,
    first_broken: Option<u64>,
    is_in_order: bool,
    has_more: bool,
}

impl All {
    fn size(&self) -> usize {
        let bins: usize = self.all.iter().map(|one| one.bins.len() * 4).sum();
        self.names.bytes()
            + self.all.len() * size_of::<One>()
            + bins
            + self.runs.len() * size_of::<Run>()
    }

    fn of(look: &Look<'_>) -> Result<Self, No> {
        let mut all = Self {
            names: Names::default(),
            all: Vec::new(),
            runs: Vec::new(),
            shift: 0,
            counts: Counts::default(),
            first_broken: None,
            is_in_order: true,
            has_more: false,
        };
        let (mut bins, mut steps, mut claimed) = (0, 0, 0);
        each_line(look, 0, LONGEST, &mut |row| {
            if row.text.starts_with(b"@") {
                all.head(row.text);
                return Ok(true);
            }
            if row.text.is_empty() {
                return Ok(true);
            }
            let line = Line::of(row.text).filter(|_| !row.is_cut);
            let Some(line) = line else {
                all.broken(row.at);
                return Ok(true);
            };
            if !line.is_laid() {
                all.count(&line);
                return Ok(true);
            }
            let Some(covers) = line.covers() else {
                all.broken(row.at);
                return Ok(true);
            };
            let Some(of) = all.sequence(line.reference) else {
                all.has_more = true;
                return Ok(true);
            };
            all.count(&line);
            all.add_run(look, of, &covers, row.at, row.bytes)?;
            if line.letters == b"*" && line.flag & flag::NOT_COUNTED == 0 {
                claimed += line.claims() >> all.shift;
                look.may_read(look.thing.bytes.saturating_add(claimed))?;
            }
            all.add_bins(&line, of, &covers, &mut bins);
            steps += (covers.len() >> all.shift) + 1;
            if steps > MOST_STEPS {
                steps = 0;
                look.go_on()?;
            }
            Ok(true)
        })?;
        if all.counts.reads == 0 {
            return Err(look.wrong("has no reads that can be understood"));
        }
        all.sort();
        Ok(all)
    }

    fn broken(&mut self, at: u64) {
        self.counts.broken += 1;
        self.first_broken.get_or_insert(at);
    }

    /// A line about the file itself. Only the names of the sequences and their lengths count here.
    fn head(&mut self, line: &[u8]) {
        let Some(rest) = line.strip_prefix(b"@SQ\t") else {
            return;
        };
        let part = |name: &[u8]| {
            rest.split(|byte| *byte == b'\t')
                .find_map(|part| part.strip_prefix(name))
        };
        let Some(of) = part(b"SN:").and_then(|name| self.sequence(name)) else {
            return;
        };
        if let Some(long) = part(b"LN:").and_then(number) {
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

    fn count(&mut self, line: &Line<'_>) {
        let counts = &mut self.counts;
        let has = |flag: u16| u64::from(line.flag & flag != 0);
        counts.reads += 1;
        counts.again += has(flag::AGAIN);
        counts.failed += has(flag::FAILED);
        if !line.is_laid() {
            return;
        }
        counts.laid += 1;
        counts.back += has(flag::BACK);
        counts.second_place += has(flag::SECOND_PLACE);
        counts.rest += has(flag::REST);
        counts.known += u64::from(knows_differences(line));
        let step = [1, 10, 30, 60]
            .iter()
            .filter(|least| line.sure >= **least)
            .count();
        counts.sure[step] += 1;
    }

    fn add_run(
        &mut self,
        look: &Look<'_>,
        of: u32,
        covers: &Range<u32>,
        at: u64,
        bytes: u64,
    ) -> Result<(), No> {
        let one = &mut self.all[of as usize];
        one.many += 1;
        one.long = one.long.max(covers.end.into());
        if let Some(last) = self.runs.last_mut()
            && last.of == of
        {
            let is_near = covers.start >= last.from && covers.start - last.from < 100_000;
            self.is_in_order &= covers.start >= last.reach;
            if is_near && last.many < TOGETHER && at + bytes - last.at < MOST_TOGETHER {
                last.many += 1;
                last.to = last.to.max(covers.end);
                // Until all runs are there, this is where the last read begins.
                last.reach = covers.start;
                last.bytes = at + bytes - last.at;
                return Ok(());
            }
        } else {
            // It went on to another sequence before.
            self.is_in_order &= one.many == 1;
        }
        if self.runs.len() >= MOST_RUNS {
            return Err(look.wrong(
                "has too many reads that are not in the order of their places. Sort it first, for example with `samtools sort`",
            ));
        }
        self.runs.push(Run {
            of,
            from: covers.start,
            to: covers.end,
            many: 1,
            at,
            bytes,
            reach: covers.start,
        });
        Ok(())
    }

    /// Counts what a read has on each place. A place that it leaves out was not read.
    fn add_bins(&mut self, line: &Line<'_>, of: u32, covers: &Range<u32>, all_bins: &mut usize) {
        if line.flag & flag::NOT_COUNTED != 0 {
            return;
        }
        loop {
            let wanted = ((covers.end - 1) >> self.shift) as usize + 1;
            let bins = &mut self.all[of as usize].bins;
            let more = wanted.saturating_sub(bins.len());
            if *all_bins + more <= MOST_BINS || self.shift >= 31 {
                if more > 0 {
                    bins.resize(wanted, 0);
                    *all_bins += more;
                }
                break;
            }
            // Two and two become one, on all sequences.
            self.shift += 1;
            *all_bins = 0;
            for one in &mut self.all {
                let halved = one
                    .bins
                    .chunks(2)
                    .map(|two| two.iter().fold(0, |sum: u32, one| sum.saturating_add(*one)));
                one.bins = halved.collect();
                *all_bins += one.bins.len();
            }
        }
        let bins = &mut self.all[of as usize].bins;
        let mut at = u64::from(covers.start);
        for (sign, many) in line.steps().flatten() {
            if !has_place(sign) {
                continue;
            }
            let end = at + u64::from(many);
            if is_read(sign) {
                let (first, last) = (
                    (at >> self.shift) as usize,
                    ((end - 1) >> self.shift) as usize,
                );
                for (i, bin) in bins.iter_mut().enumerate().take(last + 1).skip(first) {
                    let start = (i as u64) << self.shift;
                    let own = end.min(start + (1 << self.shift)) - at.max(start);
                    *bin = bin.saturating_add(u32::try_from(own).unwrap_or(u32::MAX));
                }
            }
            at = end;
        }
    }

    /// Puts the runs in the order of their places, and says how far they reach.
    fn sort(&mut self) {
        let is_sorted = self.runs.is_sorted_by_key(|run| (run.of, run.from));
        if !is_sorted {
            self.runs
                .sort_unstable_by_key(|run| (run.of, run.from, run.at));
        }
        let (mut of, mut reach, mut start) = (0, 0, 0);
        for (i, run) in self.runs.iter_mut().enumerate() {
            if i == 0 || run.of != of {
                (of, reach, start) = (run.of, 0, i);
            }
            reach = reach.max(run.to);
            run.reach = reach;
            self.all[of as usize].runs = start..i + 1;
        }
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
                "is_long_known": one.is_long_known, "many": one.many,
            })
        });
        told.collect()
    }

    fn sum(&self) -> Value {
        let mut trouble = Vec::new();
        if let Some(at) = self.first_broken {
            trouble.push(format!(
                "{} lines in it cannot be understood. The first one is at byte {at}",
                self.counts.broken
            ));
        }
        if self.has_more {
            trouble.push("It has reads on more sequences than can be shown".to_owned());
        }
        json!({
            "many": self.all.len(),
            "sequences": self.told(0..self.all.len().min(MOST_NAMES)),
            "counts": self.counts,
            "is_in_order": self.is_in_order,
            "least_differ": LEAST_DIFFER,
            "least_share": LEAST_SHARE,
            "near": MOST_NEAR,
            "trouble": trouble,
        })
    }

    fn named(&self, wanted: &str, from: usize) -> Value {
        let has = |of: &usize| self.names.word(*of).to_lowercase().contains(wanted);
        let hits: Vec<usize> = (0..self.all.len()).filter(has).collect();
        let shown = hits.iter().copied().skip(from).take(MOST_NAMES);
        json!({ "many": hits.len(), "sequences": self.told(shown) })
    }

    /// How often each place was read, from the bins: the lowest and the highest of each place.
    fn far(&self, of: u32, from: u64, to: u64, places: usize) -> Value {
        let bins = &self.all[of as usize].bins;
        let each = 1_u64 << self.shift;
        let (mut low, mut high) = (Vec::with_capacity(places), Vec::with_capacity(places));
        for cell in 0..places {
            let start = start_of_cell(cell, from, to - from, places) >> self.shift;
            let end = start_of_cell(cell + 1, from, to - from, places)
                .div_ceil(each)
                .max(start + 1);
            let depth = |bin: u64| {
                let bin = usize::try_from(bin).ok().and_then(|bin| bins.get(bin));
                f64::from(bin.copied().unwrap_or(0)) / each as f64
            };
            let (least, most) = (start..end)
                .map(depth)
                .fold((f64::MAX, 0.0_f64), |(least, most), one| {
                    (least.min(one), most.max(one))
                });
            low.push(tenths(least));
            high.push(tenths(most));
        }
        json!({ "from": from, "to": to, "places": places, "each": each, "low": low, "high": high })
    }

    /// The runs with reads on this part, in the order of their places.
    fn runs_on(&self, of: u32, part: &Range<u32>) -> impl Iterator<Item = &Run> {
        let runs = &self.runs[self.all[of as usize].runs.clone()];
        let first = runs.partition_point(|run| run.reach <= part.start);
        let end = runs.partition_point(|run| run.from < part.end);
        let from = part.start;
        let runs = &runs[first.min(end)..end];
        runs.iter().filter(move |run| run.to > from)
    }

    /// Tells each read of a run that lies on this part. Only the reads of one run are in the
    /// memory, so that it does not matter how many there are.
    fn each_laid(
        &self,
        reading: &mut Reading<'_>,
        run: &Run,
        part: &Range<u32>,
        tell: &mut dyn FnMut(Laid),
    ) -> Result<(), No> {
        reading.read += run.bytes;
        reading.look.may_read(reading.read)?;
        reading.parts.read(run.at, run.bytes, &mut reading.bytes)?;
        let mut at = run.at;
        for row in reading.bytes.split_inclusive(|byte| *byte == b'\n') {
            let begins = at;
            at += row.len() as u64;
            let line = Line::of(super::letters::without_end(row)).filter(Line::is_laid);
            let Some(line) = line.filter(|line| self.names.is(run.of, line.reference)) else {
                continue;
            };
            let covers = line
                .covers()
                .filter(|covers| covers.start < part.end && covers.end > part.start);
            if let Some(covers) = covers {
                let claims = line.claims().min(part.len() as u64);
                reading.read += claims.saturating_sub(line.letters.len() as u64);
                reading.look.may_read(reading.read)?;
                reading.look.go_on()?;
                tell(Laid::of(&line, covers, begins));
            }
        }
        Ok(())
    }

    /// What all reads on this part say together, and as many of the reads as fit.
    fn near(&self, look: &Look<'_>, of: u32, part: Range<u32>, rows: usize) -> Result<Value, No> {
        let mut reading = Reading::of(look)?;
        let mut pile = vec![Spot::default(); part.len()];
        let mut sheet = Sheet {
            has_letters: part.len() as u64 <= MOST_LETTERS,
            part: part.clone(),
            most_rows: rows,
            ends: Vec::new(),
            shown: Vec::new(),
            hidden: 0,
            room: MOST_ENTRIES,
            is_full: false,
        };
        // In the order of their places, if the file is in any order.
        let mut waiting: BTreeMap<(u32, u64), Laid> = BTreeMap::new();
        let mut waits = 0;
        for run in self.runs_on(of, &part) {
            while let Some(first) = waiting.first_entry() {
                // This run and all after it begin here or later.
                if first.key().0 >= run.from && waits <= MOST_WAITING {
                    break;
                }
                let read = first.remove();
                waits -= read.bytes();
                sheet.add(&read);
            }
            self.each_laid(&mut reading, run, &part, &mut |read| {
                read.count(&part, &mut |place, what| {
                    pile[(place - part.start) as usize].add(what);
                });
                waits += read.bytes();
                waiting.insert((read.covers.start, read.at), read);
            })?;
        }
        waiting.values().for_each(|read| sheet.add(read));
        let differs = (part.clone().zip(&pile))
            .filter(|(_, spot)| spot.others.iter().any(|many| *many > 0))
            .map(|(place, spot)| json!([place, spot.others]));
        let reference = || {
            let letters = pile.iter().map(|spot| spot.was.map_or('?', char::from));
            letters.collect::<String>()
        };
        Ok(json!({
            "from": part.start, "to": part.end,
            "depth": pile.iter().map(|spot| spot.depth).collect::<Vec<_>>(),
            "reads": sheet.shown, "rows": sheet.ends.len(), "hidden": sheet.hidden,
            "differs": differs.collect::<Vec<_>>(), "is_part": false,
            "reference": sheet.has_letters.then(reference),
        }))
    }

    /// The same for a part with so many reads that somebody has to agree to read them: only how
    /// often each place was read.
    fn only_counted(&self, of: u32, from: u64, to: u64) -> Value {
        let bins = &self.all[of as usize].bins;
        let depth = (from..to).map(|place| {
            let many = bins.get((place >> self.shift) as usize);
            f64::from(many.copied().unwrap_or(0)) / (1_u64 << self.shift) as f64
        });
        json!({
            "from": from, "to": to, "depth": depth.map(f64::round).collect::<Vec<_>>(), "reads": [],
            "rows": 0, "hidden": 0, "differs": [], "is_part": true, "reference": null,
        })
    }

    fn place(&self, look: &Look<'_>, of: u32, at: u64) -> Result<Value, No> {
        let one = self.one(look, of)?;
        if at >= one.long {
            return Err(look.wrong("ends before that place"));
        }
        let from = u32::try_from(at).map_err(|_| look.wrong("ends before that place"))?;
        let (mut reading, part) = (Reading::of(look)?, from..from + 1);
        // For each letter: how many reads say it, how many of them on the other strand, and how
        // sure the machine was of all of them together.
        let mut says: Vec<(u8, u64, u64, u64)> = Vec::new();
        let (mut not_counted, mut put_in, mut skipped, mut reference) = (0_u64, 0_u64, 0_u64, None);
        let mut count = |read: Laid| {
            if read.flag & flag::NOT_COUNTED != 0 {
                not_counted += 1;
                return;
            }
            let mut own = None;
            read.walk(part.clone(), &mut |step| match step {
                Step::Letter {
                    letter, sure, was, ..
                } => {
                    own = Some((letter, sure));
                    reference = reference.or(was);
                }
                Step::Gone { from: start, to } if (start..to).contains(&from) => {
                    own = Some((b'-', None))
                }
                Step::Skip { from: start, to } if (start..to).contains(&from) => skipped += 1,
                Step::In { place, .. } if place == from => put_in += 1,
                _ => {}
            });
            let Some((letter, sure)) = own else {
                return;
            };
            let at = says
                .iter()
                .position(|one| one.0 == letter)
                .unwrap_or_else(|| {
                    says.push((letter, 0, 0, 0));
                    says.len() - 1
                });
            says[at].1 += 1;
            says[at].2 += u64::from(read.flag & flag::BACK != 0);
            says[at].3 += u64::from(sure.unwrap_or(0));
        };
        for run in self.runs_on(of, &part) {
            self.each_laid(&mut reading, run, &part, &mut count)?;
        }
        says.sort_unstable_by_key(|one| std::cmp::Reverse(one.1));
        let said = says.iter().map(|(letter, many, back, sure)| {
            json!({
                "letter": char::from(*letter), "many": many, "back": back,
                "sure": (*letter != b'-').then(|| tenths(*sure as f64 / *many as f64)),
            })
        });
        Ok(json!({
            "at": at, "says": said.collect::<Vec<_>>(), "reads": says.iter().map(|one| one.1).sum::<u64>(),
            "put_in": put_in, "skipped": skipped, "not_counted": not_counted,
            "reference": reference.map(char::from),
        }))
    }

    fn differs(&self, look: &Look<'_>, of: u32) -> Result<Value, No> {
        let one = self.one(look, of)?;
        let runs = &self.runs[one.runs.clone()];
        look.may_read(runs.iter().map(|run| run.bytes).sum())?;
        let known = look.kept("sam differs", |_| MOST_KNOWN, || Ok(Known::default()))?;
        let known = known.of(of, || self.find_differs(look, of))?;
        Ok(json!({ "places": known.places, "has_more": known.has_more }))
    }

    fn find_differs(&self, look: &Look<'_>, of: u32) -> Result<Differs, No> {
        let one = &self.all[of as usize];
        let runs = &self.runs[one.runs.clone()];
        let mut reading = Reading::of(look)?;
        let long = u32::try_from(one.long).unwrap_or(u32::MAX);
        let mut open = Open::new(long);
        let mut found = Differs {
            of,
            places: Vec::new(),
            has_more: false,
        };
        // Mostly each read is read once. Only if they reach to very many places far away, those wait
        // until everything before them is known.
        let mut from = 0;
        while from < long {
            look.go_on()?;
            let first = runs.partition_point(|run| run.reach <= from);
            let Some(next) = runs.get(first) else {
                break;
            };
            open.begin(from.max(next.from));
            for run in &runs[first..] {
                if run.from >= open.end() {
                    break;
                }
                if run.to <= from {
                    continue;
                }
                // This run and all after it begin here or later.
                open.tell_before(run.from, &mut found);
                if found.has_more {
                    return Ok(found);
                }
                let part = from..open.end();
                self.each_laid(&mut reading, run, &part, &mut |read| {
                    let part = from..open.end();
                    read.count(&part, &mut |place, what| open.add(place, what));
                })?;
            }
            from = open.end();
            open.tell_before(from, &mut found);
        }
        found.places.shrink_to_fit();
        Ok(found)
    }
}

/// What the reads say on the part of a sequence that is looked at, in pieces. A piece in which
/// nothing lies takes no memory and no time.
struct Open {
    long: u32,
    pieces: Vec<Option<Box<[Spot]>>>,
    /// These are open now. What lies after them has to wait.
    now: Range<usize>,
    many: usize,
}

impl Open {
    fn new(long: u32) -> Self {
        let pieces = vec![None; long.div_ceil(PIECE) as usize];
        Self {
            long,
            now: 0..pieces.len(),
            pieces,
            many: 0,
        }
    }

    fn begin(&mut self, from: u32) {
        self.now = (from / PIECE) as usize..self.pieces.len();
    }

    /// The first place that is not open any more.
    fn end(&self) -> u32 {
        let end = self.now.end as u64 * u64::from(PIECE);
        u32::try_from(end).map_or(self.long, |end| end.min(self.long))
    }

    fn add(&mut self, place: u32, what: Count) {
        let at = (place / PIECE) as usize;
        if at < self.now.end && self.pieces[at].is_none() {
            if self.many >= MOST_OPEN {
                self.close_last();
            }
            if at < self.now.end {
                self.pieces[at] = Some(vec![Spot::default(); PIECE as usize].into());
                self.many += 1;
            }
        }
        if at < self.now.end
            && let Some(piece) = &mut self.pieces[at]
        {
            piece[(place % PIECE) as usize].add(what);
        }
    }

    /// Makes room for one that comes before it.
    fn close_last(&mut self) {
        while self.now.end > self.now.start {
            self.now.end -= 1;
            if self.pieces[self.now.end].take().is_some() {
                self.many -= 1;
                break;
            }
        }
    }

    /// The places where many reads differ, in all pieces that end before this one.
    fn tell_before(&mut self, place: u32, found: &mut Differs) {
        let end = match place >= self.end() {
            true => self.now.end,
            false => (place / PIECE) as usize,
        };
        while self.now.start < end {
            let at = self.now.start;
            self.now.start += 1;
            let Some(piece) = self.pieces[at].take() else {
                continue;
            };
            self.many -= 1;
            for (i, spot) in piece.iter().enumerate() {
                let Some((most, all)) = spot.differs() else {
                    continue;
                };
                let place = at as u32 * PIECE + i as u32;
                if found.places.len() >= MOST_DIFFER {
                    found.has_more = true;
                    return;
                }
                found.places.push((place, most, all));
            }
        }
    }
}

/// Where many reads differ from the reference: the place, how many differ, and how many there are.
struct Differs {
    of: u32,
    places: Vec<(u32, u32, u32)>,
    has_more: bool,
}

/// Reads runs of the file, and counts how much that was.
struct Reading<'a> {
    look: &'a Look<'a>,
    parts: Parts<'a>,
    bytes: Vec<u8>,
    read: u64,
}

impl<'a> Reading<'a> {
    fn of(look: &'a Look<'a>) -> Result<Self, No> {
        Ok(Self {
            look,
            parts: Parts::of(look)?,
            bytes: Vec::new(),
            read: 0,
        })
    }
}

/// The reads that are sent, in rows in which none lies on another one.
struct Sheet {
    part: Range<u32>,
    has_letters: bool,
    most_rows: usize,
    /// Where the last read of each row ends.
    ends: Vec<u32>,
    shown: Vec<Value>,
    hidden: u64,
    /// For so many places where something is different.
    room: usize,
    is_full: bool,
}

impl Sheet {
    fn add(&mut self, read: &Laid) {
        let row = self.ends.iter().position(|end| *end < read.covers.start);
        let row = row.unwrap_or(self.ends.len());
        let has_room = row < self.most_rows && self.shown.len() < MOST_READS && !self.is_full;
        let told = has_room.then(|| read.told(row, &self.part, self.has_letters, self.room));
        let Some((told, entries)) = told.flatten() else {
            // If only those with less to say came after it, all reads would look better than they are.
            self.is_full |= has_room;
            self.hidden += 1;
            return;
        };
        if row == self.ends.len() {
            self.ends.push(0);
        }
        self.ends[row] = read.covers.end;
        self.room -= entries;
        self.shown.push(told);
    }
}

impl Differs {
    fn bytes(&self) -> usize {
        self.places.capacity() * size_of::<(u32, u32, u32)>() + 64
    }
}

/// The ones of the sequences that somebody asked for. The one that was asked for last is the last.
#[derive(Default)]
struct Known(Mutex<Vec<Arc<Differs>>>);

/// All of them together take so much memory.
const MOST_KNOWN: usize = 8 * 1024 * 1024;

impl Known {
    fn of(&self, of: u32, make: impl FnOnce() -> Result<Differs, No>) -> Result<Arc<Differs>, No> {
        let all = || self.0.lock().unwrap_or_else(PoisonError::into_inner);
        let known = {
            let mut all = all();
            let at = all.iter().position(|one| one.of == of);
            at.map(|at| all.remove(at))
        };
        // Nobody has to wait for it who asks for another one.
        let one = known.map_or_else(|| make().map(Arc::new), Ok)?;
        let mut all = all();
        all.retain(|other| other.of != of);
        all.push(one.clone());
        let mut bytes: usize = all.iter().map(|one| one.bytes()).sum();
        while bytes > MOST_KNOWN {
            bytes -= all.remove(0).bytes();
        }
        Ok(one)
    }
}

fn tenths(number: f64) -> f64 {
    (number * 10.0).round() / 10.0
}

/// Whether a read says where it differs from the reference.
fn knows_differences(line: &Line<'_>) -> bool {
    line.tag(b"MD").is_some()
        || !line
            .steps()
            .any(|step| step.is_none_or(|(sign, _)| sign == b'M'))
}

/// A read that lies on the reference, with letters of its own.
struct Laid {
    at: u64,
    covers: Range<u32>,
    flag: u16,
    sure: u8,
    steps: Vec<(u8, u32)>,
    letters: Vec<u8>,
    signs: Vec<u8>,
    /// Where it differs, by how many letters lie on the reference before it, and what stands there
    /// on the reference. Nothing if the file does not say it.
    differs: Option<Vec<(u64, u8)>>,
}

/// What a read has at a place, one after the other.
enum Step {
    Letter {
        place: u32,
        letter: u8,
        sure: Option<u8>,
        /// The letter of the reference, if the read says it.
        was: Option<u8>,
        /// Whether it differs, if that is known.
        differs: Option<bool>,
    },
    /// The reference has letters here that the read does not have.
    Gone { from: u32, to: u32 },
    /// A part that was never meant to be in the read, such as between two exons.
    Skip { from: u32, to: u32 },
    /// The read has letters before this place that the reference does not have.
    In { place: u32, letters: Range<usize> },
}

impl Laid {
    fn of(line: &Line<'_>, covers: Range<u32>, at: u64) -> Self {
        let steps: Vec<(u8, u32)> = line.steps().flatten().collect();
        let laid = steps.iter().filter(|(sign, _)| is_read(*sign));
        let laid: u64 = laid.map(|(_, many)| u64::from(*many)).sum();
        let letters = if line.letters == b"*" {
            &[][..]
        } else {
            line.letters
        };
        let has_signs = line.signs != b"*" && line.signs.len() == letters.len();
        Self {
            at,
            covers,
            flag: line.flag,
            sure: line.sure,
            steps,
            letters: letters.to_ascii_uppercase(),
            signs: if has_signs {
                line.signs.to_vec()
            } else {
                Vec::new()
            },
            differs: line.tag(b"MD").and_then(|said| differences(said, laid)),
        }
    }

    /// Goes through all that it has, from left to right. Of its letters, only those on these places
    /// are told.
    fn walk(&self, within: Range<u32>, tell: &mut dyn FnMut(Step)) {
        let (mut place, mut own, mut laid) = (self.covers.start, 0_usize, 0_u64);
        let mut differs = self.differs.iter().flatten().peekable();
        for (sign, many) in &self.steps {
            match sign {
                b'M' | b'=' | b'X' => {
                    let skip = within.start.saturating_sub(place).min(*many);
                    let stop = within.end.saturating_sub(place).clamp(skip, *many);
                    let after = (place + many, own + *many as usize, laid + u64::from(*many));
                    (place, own, laid) =
                        (place + skip, own + skip as usize, laid + u64::from(skip));
                    while differs.next_if(|(at, _)| *at < laid).is_some() {}
                    for _ in skip..stop {
                        let letter = self.letters.get(own).copied().unwrap_or(b'?');
                        let sure = self.signs.get(own).map(|sign| sign.saturating_sub(b'!'));
                        let said = differs.next_if(|(at, _)| *at == laid).map(|(_, was)| *was);
                        let (is_other, was) = match (sign, said, &self.differs) {
                            (b'X', was, _) => (Some(true), was),
                            (b'=', ..) => (Some(false), Some(letter)),
                            (_, Some(was), _) => (Some(true), Some(was)),
                            (_, None, Some(_)) => (Some(false), Some(letter)),
                            (_, None, None) => (None, None),
                        };
                        // `=` in place of a letter means the one of the reference, which nobody says.
                        let was = was.filter(|was| was.is_ascii_alphabetic());
                        tell(Step::Letter {
                            place,
                            letter,
                            sure,
                            was,
                            differs: if letter == b'=' {
                                Some(false)
                            } else {
                                is_other
                            },
                        });
                        (place, own, laid) = (place + 1, own + 1, laid + 1);
                    }
                    (place, own, laid) = after;
                }
                b'D' | b'N' => {
                    let to = place + many;
                    tell(match sign {
                        b'D' => Step::Gone { from: place, to },
                        _ => Step::Skip { from: place, to },
                    });
                    place = to;
                }
                b'I' => {
                    let end = own + *many as usize;
                    tell(Step::In {
                        place,
                        letters: own..end,
                    });
                    own = end;
                }
                b'S' => own += *many as usize,
                _ => {}
            }
        }
    }

    /// How much memory it takes.
    fn bytes(&self) -> usize {
        let differs = self.differs.as_ref().map_or(0, Vec::capacity);
        size_of::<Self>()
            + self.letters.capacity()
            + self.signs.capacity()
            + self.steps.capacity() * size_of::<(u8, u32)>()
            + differs * size_of::<(u64, u8)>()
    }

    /// What it adds to each place of this part.
    fn count(&self, part: &Range<u32>, tell: &mut impl FnMut(u32, Count)) {
        let is_counted = self.flag & flag::NOT_COUNTED == 0;
        self.walk(part.clone(), &mut |step| match step {
            Step::Letter {
                place,
                letter,
                was,
                differs,
                ..
            } => {
                if let Some(was) = was {
                    tell(place, Count::Was(was));
                }
                if !is_counted {
                    return;
                }
                tell(place, Count::Read);
                if differs == Some(true) {
                    let which = b"ACGT".iter().position(|one| *one == letter);
                    tell(place, Count::Other(which.unwrap_or(ANOTHER)));
                }
            }
            Step::Gone { from, to } if is_counted => {
                for place in from.max(part.start)..to.min(part.end) {
                    tell(place, Count::Other(GONE));
                }
            }
            Step::In { place, .. } if is_counted && part.contains(&place) => {
                tell(place, Count::Other(PUT_IN));
            }
            _ => {}
        });
    }

    /// What is sent about it, and at how many places something is different. Nothing if that is
    /// more than there is room for.
    fn told(
        &self,
        row: usize,
        part: &Range<u32>,
        has_letters: bool,
        room: usize,
    ) -> Option<(Value, usize)> {
        let mut entries = 0;
        let mut has_room = || {
            entries += 1;
            entries <= room
        };
        let (mut parts, mut put_in, mut differs) = (Vec::new(), Vec::new(), Vec::new());
        let (mut letters, mut signs) = (Vec::new(), Vec::new());
        let seen = self.covers.start.max(part.start)..self.covers.end.min(part.end);
        self.walk(seen.clone(), &mut |step| match step {
            Step::Letter {
                place,
                letter,
                sure,
                differs: is_other,
                ..
            } => {
                if is_other == Some(true) && has_room() {
                    differs.push(json!([place, char::from(ascii(letter))]));
                }
                if has_letters {
                    letters.push(ascii(letter));
                    signs.push(sure.map_or(b' ', |sure| sure.min(93) + b'!'));
                }
            }
            Step::Gone { from, to } | Step::Skip { from, to }
                if from < seen.end && to > seen.start =>
            {
                let is_gone = matches!(step, Step::Gone { .. });
                if has_room() {
                    parts.push(json!([if is_gone { "gone" } else { "skip" }, from, to]));
                }
                if has_letters {
                    let many = (to.min(seen.end) - from.max(seen.start)) as usize;
                    letters.extend(std::iter::repeat_n(if is_gone { b'-' } else { b' ' }, many));
                    signs.extend(std::iter::repeat_n(b' ', many));
                }
            }
            Step::In { place, letters } if seen.contains(&place) && has_room() => {
                put_in.push(json!([place, letters.len()]))
            }
            _ => {}
        });
        if entries > room {
            return None;
        }
        let marks = flag::WORDS.iter().filter(|(flag, _)| self.flag & flag != 0);
        let mut told = json!({
            "at": self.at, "row": row, "from": self.covers.start, "to": self.covers.end,
            "back": self.flag & flag::BACK != 0, "sure": self.sure,
        });
        let is_known = self.differs.is_some() || !self.steps.iter().any(|(sign, _)| *sign == b'M');
        // Most reads have none of these, and there can be thousands of reads.
        let mut add = |name: &str, value: Value, is_there: bool| {
            if is_there {
                told[name] = value;
            }
        };
        let marks: Vec<&str> = marks.map(|(_, word)| *word).collect();
        add("marks", json!(marks), !marks.is_empty());
        add("parts", json!(parts), !parts.is_empty());
        add("in", json!(put_in), !put_in.is_empty());
        add("differs", json!(differs), !differs.is_empty());
        add("unknown", json!(true), !is_known);
        let cut = [cut_off(self.steps.iter()), cut_off(self.steps.iter().rev())];
        add("cut", json!(cut), cut != [0, 0]);
        if has_letters {
            told["letters"] = json!(shown_with_spaces(&letters));
            told["signs"] = json!(shown_with_spaces(&signs));
        }
        Some((told, entries))
    }
}

/// How many letters at an end of a read do not lie there. Beside them can be some that are not even
/// in the file.
fn cut_off<'a>(mut steps: impl Iterator<Item = &'a (u8, u32)>) -> u32 {
    let step = steps.find(|(sign, _)| *sign != b'H');
    step.map_or(0, |(sign, many)| if *sign == b'S' { *many } else { 0 })
}

fn ascii(letter: u8) -> u8 {
    if letter.is_ascii_graphic() {
        letter
    } else {
        b'?'
    }
}

fn shown_with_spaces(letters: &[u8]) -> String {
    letters.iter().map(|one| char::from(*one)).collect()
}

/// What the `MD` tag says, such as `10A5^AC6`: ten letters are the same, then the reference has an A,
/// five are the same, the read has no AC, and six are the same. Nothing if it does not fit to how
/// many letters of the read lie there.
fn differences(said: &[u8], laid: u64) -> Option<Vec<(u64, u8)>> {
    let (mut differs, mut at, mut rest) = (Vec::new(), 0_u64, said);
    while let Some(first) = rest.first() {
        if first.is_ascii_digit() {
            let end = rest
                .iter()
                .position(|byte| !byte.is_ascii_digit())
                .unwrap_or(rest.len());
            at += u64::from(number(&rest[..end])?);
            rest = &rest[end..];
        } else if *first == b'^' {
            let gone = rest[1..]
                .iter()
                .position(|byte| !byte.is_ascii_alphabetic());
            rest = &rest[1 + gone.unwrap_or(rest.len() - 1)..];
        } else if first.is_ascii_alphabetic() {
            differs.push((at, first.to_ascii_uppercase()));
            at += 1;
            rest = &rest[1..];
        } else {
            return None;
        }
    }
    (at == laid).then_some(differs)
}

/// What all reads say together about one place.
#[derive(Debug, Clone, Default)]
struct Spot {
    depth: u32,
    /// How many differ: A, C, G, T, another letter, a letter that is gone, and letters that are put
    /// in before it.
    others: [u32; 7],
    /// The letter of the reference, if a read says it.
    was: Option<u8>,
}

/// What one read adds to a place.
enum Count {
    Was(u8),
    Read,
    Other(usize),
}

const ANOTHER: usize = 4;
const GONE: usize = 5;
const PUT_IN: usize = 6;

impl Spot {
    fn add(&mut self, what: Count) {
        match what {
            Count::Was(letter) => self.was = Some(letter),
            Count::Read => self.depth += 1,
            Count::Other(which) => self.others[which] += 1,
        }
    }

    /// How many reads differ in the same way, and how many there are, if that is much.
    fn differs(&self) -> Option<(u32, u32)> {
        let most = *self.others.iter().max()?;
        // A read that has no letter here was not counted as one that was read here.
        let all = self.depth + self.others[GONE];
        let is_much = most >= LEAST_DIFFER && f64::from(most) >= LEAST_SHARE * f64::from(all);
        is_much.then_some((most, all))
    }
}

/// So many tags of a read are sent, and so much of each value.
const MOST_TAGS: usize = 40;

fn one_read(look: &Look<'_>, at: u64) -> Result<Value, No> {
    let mut told = None;
    each_line(look, at, LONGEST, &mut |row| {
        told = Line::of(row.text).map(|line| {
            let place = |word: &[u8]| number(word).and_then(|place| place.checked_sub(1));
            let covers = line.covers().filter(|_| line.is_laid());
            let tags = line.tags.split(|byte| *byte == b'\t').filter(|tag| tag.len() > 5);
            let tags = tags.take(MOST_TAGS).map(|tag| json!([words(&tag[..2], 2), words(&tag[5..], 120)]));
            let signs = if line.signs == b"*" { &[][..] } else { line.signs };
            let doubt = signs.iter().map(|sign| 10_f64.powf(-f64::from(sign.saturating_sub(b'!')) / 10.0));
            let differs = line.tag(b"MD").and_then(|_| {
                let covers = covers.clone()?;
                Some(Laid::of(&line, covers, at).differs?.len())
            });
            json!({
                "at": at, "name": words(line.name, 300), "flag": line.flag, "sure": line.sure,
                "reference": words(line.reference, 200), "from": covers.as_ref().map(|covers| covers.start),
                "to": covers.map(|covers| covers.end), "back": line.flag & flag::BACK != 0,
                "cigar": words(line.cigar, 200),
                "long": if line.letters == b"*" { 0 } else { line.letters.len() },
                "letters": shown(&line.letters[..line.letters.len().min(2000)]),
                "doubt": (!signs.is_empty()).then(|| doubt.sum::<f64>() / signs.len() as f64),
                "differs": differs,
                "marks": flag::WORDS.iter().filter(|(flag, _)| line.flag & flag != 0).map(|(_, word)| word).collect::<Vec<_>>(),
                "pair": (line.pair[0] != b"*").then(|| json!({
                    "reference": match line.pair[0] {
                        b"=" => words(line.reference, 200),
                        other => words(other, 200),
                    },
                    "at": place(line.pair[1]),
                })),
                "tags": tags.collect::<Vec<_>>(),
            })
        });
        Ok(false)
    })?;
    told.ok_or_else(|| look.wrong("has no read there"))
}

fn find(look: &Look<'_>, wanted: &str, from: u64) -> Result<Value, No> {
    let wanted = wanted.trim().to_lowercase();
    if wanted.is_empty() {
        return Ok(Value::Null);
    }
    look.may_read(look.thing.bytes.saturating_sub(from))?;
    let mut hit = Value::Null;
    each_line(look, from, LONGEST, &mut |row| {
        let name = row
            .text
            .split(|byte| *byte == b'\t')
            .next()
            .unwrap_or_default();
        if row.text.starts_with(b"@")
            || !String::from_utf8_lossy(name)
                .to_lowercase()
                .contains(&wanted)
        {
            return Ok(true);
        }
        let Some(line) = Line::of(row.text).filter(Line::is_laid) else {
            return Ok(true);
        };
        if let Some(covers) = line.covers() {
            hit = json!({
                "at": row.at, "next": row.at + row.bytes, "reference": words(line.reference, 200),
                "from": covers.start, "to": covers.end,
            });
        }
        Ok(hit.is_null())
    })?;
    Ok(hit)
}

#[cfg(test)]
mod tests {
    use std::sync::atomic::AtomicBool;

    use super::super::letters::testing::survives;
    use super::super::testing::{ask, seen};
    use super::*;
    use crate::things::Place;
    use crate::things::tests::folder;

    /// The reference is `ACGTACGTACGTACGTACGT`. Places in the file count from 1.
    /// `b` has a C where the reference has a G at place 7, and `c` has no 8 and 9, and one more
    /// letter after 11. `d` lies on the other strand and does not say how it differs.
    const SMALL: &str = "@HD\tVN:1.6\tSO:coordinate\n@SQ\tSN:chr1\tLN:20\n@SQ\tSN:chr2\tLN:50\n\
        a\t0\tchr1\t3\t60\t6M\t*\t0\t0\tGTACGT\tIIIIII\tMD:Z:6\n\
        b\t0\tchr1\t4\t60\t5M\t*\t0\t0\tTACCT\tII5!I\tNM:i:1\tMD:Z:3G1\n\
        c\t0\tchr1\t6\t60\t2M2D2M1I2M\t=\t30\t0\tCGGTTTA\tIIIIIII\tMD:Z:2^TA0C0G2\n\
        d\t16\tchr1\t7\t20\t2S4M\t*\t0\t0\tAAGTAC\t*\n\
        e\t1024\tchr1\t7\t0\t4M\t*\t0\t0\tGTAC\tIIII\tMD:Z:4\n\
        f\t4\t*\t0\t0\t*\t*\t0\t0\tACGT\tIIII\n\
        g\t0\tchr2\t10\t60\t3=1X10N2=\t*\t0\t0\tACGTAC\tIIIIII\n";

    fn near(content: &str, of: u32, from: u64, to: u64, rows: usize) -> Value {
        let near =
            json!({ "is": "span", "of": of, "from": from, "to": to, "places": 9, "rows": rows });
        ask("a.sam", content.as_bytes(), near).expect("reads")
    }

    #[test]
    fn it_is_known_by_its_first_line() {
        assert_eq!(seen("a", SMALL.as_bytes())["kind"], "sam");
        let one = b"a\t0\tchr1\t3\t60\t6M\t*\t0\t0\tGTACGT\tIIIIII\n";
        assert_eq!(seen("a.sam", one)["kind"], "sam");
        let table = seen("a.tsv", one);
        assert_eq!(table["kind"], "lines");
        assert!(
            table["can"].to_string().contains("sam"),
            "somebody can still say so"
        );
        assert_eq!(seen("a.sam", b"@one\nAC\n+\nII\n")["kind"], "fastq");
    }

    #[test]
    fn all_reads_are_counted() {
        let sum = ask("a", SMALL.as_bytes(), json!({ "is": "sum" })).expect("a sum");
        let counts = &sum["counts"];
        let right = [
            ("reads", 7),
            ("laid", 6),
            ("back", 1),
            ("again", 1),
            ("known", 5),
            ("broken", 0),
        ];
        for (name, many) in right {
            assert_eq!(counts[name], many, "{name}");
        }
        assert_eq!(counts["sure"], json!([1, 0, 1, 0, 4]));
        let first = &sum["sequences"][0];
        assert_eq!(
            (&first["name"], &first["long"], &first["many"]),
            (&json!("chr1"), &json!(20), &json!(5))
        );
        assert_eq!(
            (&sum["is_in_order"], &sum["trouble"]),
            (&json!(true), &json!([]))
        );
    }

    #[test]
    fn a_read_begins_at_the_place_that_the_file_says() {
        // Place 3 in the file is 2 when counting from 0.
        let got = near(SMALL, 0, 0, 20, 9);
        let reads = got["reads"].as_array().expect("reads");
        assert_eq!((&reads[0]["from"], &reads[0]["to"]), (&json!(2), &json!(8)));
        assert_eq!(reads[0]["letters"], "GTACGT");
        // a, b, c and d count. e was copied, and shows without counting.
        let depth = json!([0, 0, 1, 2, 2, 3, 4, 3, 1, 2, 1, 1, 1, 0, 0, 0, 0, 0, 0, 0]);
        assert_eq!(got["depth"], depth);
        assert_eq!(reads.len(), 5);
        assert_eq!(reads[4]["marks"], json!(["again"]));
        assert_eq!(got["reference"], "??GTACGTACGTA???????");
    }

    #[test]
    fn what_differs_is_known_from_the_file_or_not_at_all() {
        let got = near(SMALL, 0, 0, 20, 9);
        let read = |at: usize| &got["reads"][at];
        assert_eq!(read(1)["differs"], json!([[6, "C"]]));
        assert_eq!(
            (&read(2)["parts"], &read(2)["in"]),
            (&json!([["gone", 7, 9]]), &json!([[11, 1]]))
        );
        assert_eq!(read(2)["letters"], "CG--GTTA");
        assert_eq!(
            (&read(3)["unknown"], &read(3)["back"], &read(3)["cut"]),
            (&json!(true), &json!(true), &json!([2, 0]))
        );
        assert_eq!(read(0)["unknown"], Value::Null);
        let place = |at: usize| got["differs"].as_array().expect("places")[at].clone();
        assert_eq!(place(0), json!([6, [0, 1, 0, 0, 0, 0, 0]]));
        assert_eq!(place(1), json!([7, [0, 0, 0, 0, 0, 1, 0]]));
        let other = near(SMALL, 1, 0, 50, 9);
        assert_eq!(other["reads"][0]["differs"], json!([[12, "T"]]));
        assert_eq!(other["reads"][0]["parts"], json!([["skip", 13, 23]]));
        assert_eq!(
            (&other["depth"][12], &other["depth"][15]),
            (&json!(1), &json!(0))
        );
    }

    #[test]
    fn letters_that_were_cut_off_are_told_also_beside_ones_that_the_file_left_out() {
        let read = |steps: &str| {
            format!("@SQ\tSN:c\tLN:100\na\t0\tc\t3\t60\t{steps}\t*\t0\t0\tGTACGTA\t*\tMD:Z:4\n")
        };
        for (steps, cut) in [
            ("5H2S4M1S2H", json!([2, 1])),
            ("2S4M1S", json!([2, 1])),
            ("3H4M3S", json!([0, 3])),
            ("3S4M", json!([3, 0])),
        ] {
            assert_eq!(
                near(&read(steps), 0, 0, 20, 9)["reads"][0]["cut"],
                cut,
                "{steps}"
            );
        }
        let small = near(SMALL, 0, 0, 20, 9);
        assert_eq!(small["reads"][0]["cut"], Value::Null);
    }

    #[test]
    fn a_place_says_what_all_reads_have_there() {
        let place = |at: u64| {
            ask(
                "a",
                SMALL.as_bytes(),
                json!({ "is": "place", "of": 0, "at": at }),
            )
            .expect("a place")
        };
        let got = place(6);
        assert_eq!(
            (&got["reads"], &got["reference"], &got["not_counted"]),
            (&json!(4), &json!("G"), &json!(1))
        );
        let right = json!([
            { "letter": "G", "many": 3, "back": 1, "sure": 26.7 },
            { "letter": "C", "many": 1, "back": 0, "sure": 0.0 },
        ]);
        assert_eq!(got["says"], right);
        assert_eq!(place(7)["says"][1]["letter"], "-");
        ask(
            "a",
            SMALL.as_bytes(),
            json!({ "is": "place", "of": 0, "at": 20 }),
        )
        .expect_err("it has only 20");
    }

    #[test]
    fn more_reads_than_rows_are_counted_and_not_lost() {
        let got = near(SMALL, 0, 0, 20, 2);
        assert_eq!((&got["rows"], &got["hidden"]), (&json!(2), &json!(3)));
        assert_eq!(got["depth"][6], 4);
    }

    #[test]
    fn a_file_in_no_order_gives_the_same() {
        let (head, reads): (Vec<&str>, Vec<&str>) =
            SMALL.lines().partition(|line| line.starts_with('@'));
        let other: Vec<&str> = head.into_iter().chain(reads.into_iter().rev()).collect();
        let other = other.join("\n");
        let sum = ask("a", other.as_bytes(), json!({ "is": "sum" })).expect("a sum");
        assert_eq!(sum["is_in_order"], false);
        let (one, two) = (near(SMALL, 0, 3, 18, 9), near(&other, 0, 3, 18, 9));
        for name in ["depth", "differs", "reference", "rows", "hidden"] {
            assert_eq!(one[name], two[name], "{name}");
        }
        let places = |got: &Value| -> Vec<Value> {
            let reads = got["reads"].as_array().expect("reads").iter();
            reads.map(|read| read["from"].clone()).collect()
        };
        assert_eq!(places(&one), places(&two));
    }

    /// Many reads of 100 letters, with one place where half of them differ.
    fn many(reads: u32, step: u32) -> String {
        let mut all = format!("@SQ\tSN:c\tLN:{}\n", reads * step + 100);
        for i in 0..reads {
            let from = i * step;
            let at = 50_000_u32
                .checked_sub(from)
                .filter(|at| *at < 100 && i % 2 == 0);
            let said = at.map_or("100".to_owned(), |at| format!("{at}T{}", 99 - at));
            let letters = "A".repeat(100);
            all += &format!(
                "r{i}\t0\tc\t{}\t60\t100M\t*\t0\t0\t{letters}\t*\tMD:Z:{said}\n",
                from + 1
            );
        }
        all
    }

    #[test]
    fn from_far_away_the_lowest_and_highest_of_each_place_stay() {
        let mut content = many(4000, 25);
        // A pile on one place, and nothing on the second half.
        for i in 0..50 {
            content += &format!("x{i}\t0\tc\t60001\t60\t100M\t*\t0\t0\t*\t*\n");
        }
        let far =
            json!({ "is": "span", "of": 0, "from": 0, "to": 100_100, "places": 10, "rows": 9 });
        let far = ask("a", content.as_bytes(), far).expect("far");
        assert_eq!((&far["each"], &far["places"]), (&json!(1), &json!(10)));
        assert_eq!(
            (&far["low"][3], &far["high"][3], &far["high"][5]),
            (&json!(4.0), &json!(4.0), &json!(54.0))
        );
        assert_eq!(far["low"][9], 0.0, "no read covers the last places");
    }

    #[test]
    fn places_where_many_reads_differ_are_found() {
        let differs = ask(
            "a",
            many(4000, 25).as_bytes(),
            json!({ "is": "differs", "of": 0 }),
        )
        .expect("places");
        assert_eq!(
            differs,
            json!({ "places": [[50_000, 2, 4]], "has_more": false })
        );
    }

    #[test]
    fn a_place_with_many_bytes_of_reads_before_it_is_counted_too() {
        let note = "x".repeat(1_000_000);
        let mut content = "@SQ\tSN:c\tLN:20000\n".to_owned();
        for i in 0..75 {
            let (place, said) = if i < 70 { (1, "4") } else { (18_001, "1T2") };
            content += &format!(
                "r{i}\t0\tc\t{place}\t60\t4M\t*\t0\t0\tACGT\t*\tMD:Z:{said}\tCO:Z:{note}\n"
            );
        }
        let got = near(&content, 0, 0, 20_000, 400);
        assert_eq!(
            (&got["depth"][0], &got["depth"][18_001]),
            (&json!(70), &json!(5))
        );
        assert_eq!(got["differs"], json!([[18_001, [0, 5, 0, 0, 0, 0, 0]]]));
        assert_eq!(got["reads"].as_array().expect("reads").len(), 75);
        let differs = json!({ "is": "differs", "of": 0 });
        let differs = ask("a", content.as_bytes(), differs).expect("places");
        assert_eq!(differs["places"], json!([[18_001, 5, 5]]));
    }

    fn differs_of(content: &str, of: u32) -> Result<Value, No> {
        let differs = json!({ "is": "differs", "of": of });
        ask("a", content.as_bytes(), differs).map(|got| got["places"].clone())
    }

    #[test]
    fn what_differs_is_kept_for_each_sequence() {
        let known = Known::default();
        let made = |of: u32, many: usize| {
            known.of(of, || {
                Ok(Differs {
                    of,
                    places: vec![(of, 2, 2); many],
                    has_more: false,
                })
            })
        };
        let not_again = |of: u32| known.of(of, || Err(No::Wrong("asked again".to_owned())));
        for of in 0..3 {
            made(of, 5).expect("places");
        }
        for of in [0, 2, 1, 0] {
            assert_eq!(not_again(of).expect("it is known").places[0].0, of);
        }
        // The ones that were asked for longest ago go first.
        for of in 3..=3 + (MOST_KNOWN / (MOST_DIFFER * 12)) as u32 {
            made(of, MOST_DIFFER).expect("places");
        }
        assert!(not_again(2).is_err());
        assert!(not_again(4).is_ok());
    }

    #[test]
    fn places_where_nothing_lies_take_no_time() {
        let read = "r\t0\tc\t1\t60\t1M4294967293N1M\t*\t0\t0\tAC\t*\tMD:Z:0T0G\n";
        let content = format!("@SQ\tSN:c\tLN:4294967295\n{read}{read}");
        let begins = std::time::Instant::now();
        let places = json!([[0, 2, 2], [4_294_967_294_u32, 2, 2]]);
        assert_eq!(differs_of(&content, 0).expect("places"), places);
        // It needs some milliseconds, and minutes if it looks everywhere.
        assert!(begins.elapsed().as_secs() < 5);
    }

    #[test]
    fn places_far_from_each_other_are_found_in_their_order() {
        // Each two of them begin together and end at a place of their own, the last one first.
        let many = 2 * MOST_OPEN as u32;
        let mut content = "@SQ\tSN:c\tLN:400000000\n".to_owned();
        for i in 0..many {
            let far = (many - i) * 100_000;
            let read = format!("r\t0\tc\t1\t60\t1M{far}N1M\t*\t0\t0\tAC\t*\tMD:Z:1G0\n");
            content += &read.repeat(2);
        }
        let right: Vec<Value> = (1..=many).map(|i| json!([i * 100_000 + 1, 2, 2])).collect();
        assert_eq!(differs_of(&content, 0).expect("places"), json!(right));
    }

    #[test]
    fn what_is_read_again_or_only_claimed_counts_as_read() {
        let read = "r\t0\tc\t1\t60\t20000X\t*\t0\t0\t*\t*\n";
        let folder = folder(&[("a", read.as_bytes())]);
        let thing = Thing::open(&Place::Folder(folder.path().to_owned()), Some("a"), "all");
        let (thing, stop) = (thing.expect("a file"), AtomicBool::new(false));
        let look = Look {
            thing: &thing,
            ask: Value::Null,
            knows: false,
            stop: &stop,
        };
        let all = All::of(&look).expect("reads");
        let read = |before: u64| {
            let mut reading = Reading::of(&look).expect("a file");
            reading.read = before;
            all.each_laid(&mut reading, &all.runs[0], &(0..20_000), &mut |_| {})
        };
        let most = (1..).map(|i| i * 100_000_000);
        let most = { most }.find(|bytes| look.may_read(*bytes).is_err());
        let most = most.expect("something is too much");
        assert!(read(most - 100_000_000).is_ok());
        assert!(matches!(read(most - 10_000), Err(No::Heavy(_))));
    }

    #[test]
    fn a_read_cannot_say_that_millions_of_letters_are_gone() {
        let line = "r\t0\tc\t1\t60\t1M3999999998D1M\t*\t0\t0\tAC\t*\n";
        let content = format!("{SMALL}{line}");
        let sum = ask("a", content.as_bytes(), json!({ "is": "sum" })).expect("a sum");
        assert_eq!(sum["counts"]["broken"], 1);
    }

    #[test]
    fn a_small_file_does_not_give_a_huge_answer() {
        // Each read says in a few bytes that it differs at 20,000 places.
        let read = "r\t0\tc\t1\t60\t20000X\t*\t0\t0\t*\t*\n";
        let content = format!("@SQ\tSN:c\tLN:20000\n{}", read.repeat(100));
        let got = near(&content, 0, 0, 20_000, 400);
        let reads = got["reads"].as_array().expect("reads");
        let many = |read: &Value| read["differs"].as_array().expect("places").len();
        assert!(reads.iter().all(|read| many(read) == 20_000), "none is cut");
        assert_eq!(reads.len(), MOST_ENTRIES / 20_000);
        assert_eq!(got["hidden"], 100 - reads.len());
        assert_eq!(
            (&got["rows"], &got["depth"][0]),
            (&json!(reads.len()), &json!(100)),
            "all of them are counted"
        );
    }

    #[test]
    fn one_read_tells_all_about_itself() {
        let find = |words: &str, from: u64| {
            ask(
                "a",
                SMALL.as_bytes(),
                json!({ "is": "find", "words": words, "from": from }),
            )
            .map(|got| got["hit"].clone())
        };
        let hit = find("C", 0).expect("a read");
        assert_eq!(
            (&hit["from"], &hit["reference"]),
            (&json!(5), &json!("chr1"))
        );
        assert_eq!(
            find("c", hit["next"].as_u64().expect("a byte")).expect("an answer"),
            Value::Null
        );
        let read = ask(
            "a",
            SMALL.as_bytes(),
            json!({ "is": "read", "at": hit["at"] }),
        )
        .expect("a read");
        assert_eq!(
            (&read["name"], &read["cigar"], &read["differs"]),
            (&json!("c"), &json!("2M2D2M1I2M"), &json!(2))
        );
        assert_eq!(read["pair"], json!({ "reference": "chr1", "at": 29 }));
        assert_eq!(read["tags"], json!([["MD", "2^TA0C0G2"]]));
        ask("a", SMALL.as_bytes(), json!({ "is": "read", "at": 3 }))
            .expect_err("no read begins there");
    }

    #[test]
    fn what_a_read_says_about_differences_has_to_fit() {
        assert_eq!(differences(b"6", 6), Some(vec![]));
        assert_eq!(differences(b"3G1", 5), Some(vec![(3, b'G')]));
        assert_eq!(
            differences(b"0A0c2^GG0", 4),
            Some(vec![(0, b'A'), (1, b'C')])
        );
        for (said, laid) in [
            (&b"7"[..], 6),
            (b"99999999999", 6),
            (b"3?2", 6),
            (b"", 1),
            (b"^", 1),
        ] {
            assert_eq!(differences(said, laid), None);
        }
    }

    #[test]
    fn broken_reads_are_counted_and_huge_claims_take_nothing() {
        let line = |place: &str, steps: &str, letters: &str| {
            format!("x\t0\tchr1\t{place}\t60\t{steps}\t*\t0\t0\t{letters}\t*\n")
        };
        let wrong = [
            line("1", "9M", "ACGT"),
            line("1", "999999999M", "*"),
            line("4294967295", "4M", "ACGT"),
            line("1", "4294967295N4294967295N4M", "ACGT"),
            line("1", "4Q", "ACGT"),
            line("1", "M", "ACGT"),
            "only\ttwo\n".to_owned(),
        ];
        let content = format!(
            "{SMALL}{}{}",
            wrong.concat(),
            line("4000000000", "4M", "ACGT")
        );
        let sum = ask("a", content.as_bytes(), json!({ "is": "sum" })).expect("a sum");
        assert_eq!(
            (&sum["counts"]["broken"], &sum["counts"]["laid"]),
            (&json!(7), &json!(7))
        );
        let why = sum["trouble"][0].as_str().expect("words");
        assert!(
            why.starts_with("7 lines in it cannot be understood"),
            "{why}"
        );
        assert_eq!(sum["sequences"][0]["long"], 4_000_000_003_u64);
        let asks = [
            json!({ "is": "sum" }),
            json!({ "is": "names", "words": "chr" }),
            json!({ "is": "span", "of": 0, "from": 1, "to": u64::MAX, "places": 5, "rows": 3 }),
            json!({ "is": "span", "of": 0, "from": 1, "to": 19, "places": 5, "rows": u64::MAX }),
            json!({ "is": "span", "of": 1, "from": 1, "to": 3000, "places": 5, "rows": 0 }),
            json!({ "is": "place", "of": 0, "at": 6 }),
            json!({ "is": "read", "at": 60 }),
            json!({ "is": "read", "at": u64::MAX }),
            json!({ "is": "differs", "of": 0 }),
            json!({ "is": "find", "words": "e", "from": 70 }),
        ];
        survives("a.sam", SMALL.as_bytes(), &asks);
    }
}
