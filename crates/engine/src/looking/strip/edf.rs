//! EDF and EDF+: what is measured in a hospital, such as a heart or a brain while it sleeps. All of
//! its start is words. Behind it come records of the same length, each with some numbers of every
//! channel. In EDF+, one channel has notes with their times, and there can be gaps.

use std::io::{Read, Seek, SeekFrom};

use super::number::{Kind, Number};
use super::{
    Channel, LONGEST, Look, MOST_CHANNELS, Marks, No, PIECE, Region, Run, Strip, about, read, short,
};
use crate::looking::{Is, Reader, Shape};
use crate::things::Thing;

const KIND: &str = "edf";

pub(super) const READER: Reader = Reader {
    kind: KIND,
    words: "a measurement (EDF)",
    shape: Shape::Strip,
    is: |thing| match is_edf(thing) {
        true => Is::Sure("it begins like one"),
        false => Is::No,
    },
    about: |look| about(look, KIND, make),
    read: |look| read(look, KIND, make),
};

/// So long is the start of all, and as long again for each channel.
const HEAD: usize = 256;

/// A record has a second or so. One larger than this is none.
const LARGEST: usize = 64 * 1024 * 1024;

/// The notes of so many records are read, and not more bytes of them than this.
const MOST_RECORDS: u64 = 1_000_000;
const MOST_NOTES: u64 = 256 * 1024 * 1024;

/// Nobody writes down more exactly than this when a record begins, in seconds.
const NEAR: f64 = 0.001;

fn is_edf(thing: &Thing) -> bool {
    let start = &thing.start;
    let date = start.get(168..176).unwrap_or_default();
    start.starts_with(b"0       ") && date.get(2) == Some(&b'.') && date.get(5) == Some(&b'.')
}

/// Words of a fixed length. Whoever writes `µV` there means the old letters of one byte.
fn words(bytes: &[u8]) -> String {
    short(
        &bytes
            .iter()
            .map(|byte| char::from(*byte))
            .collect::<String>(),
    )
}

fn number_in(bytes: &[u8]) -> Option<f64> {
    // Some write a comma.
    let number = words(bytes).replace(',', ".").parse::<f64>().ok();
    number.filter(|number| number.is_finite())
}

/// The columns of the start: each has the words of all channels, one after the other.
struct Table<'a> {
    bytes: &'a [u8],
    many: usize,
}

impl Table<'_> {
    /// What stands for a channel in the column that begins there, counted for one channel.
    fn cell(&self, one: usize, from: usize, wide: usize) -> &[u8] {
        let at = from * self.many + one * wide;
        self.bytes.get(at..at + wide).unwrap_or_default()
    }
}

pub(super) fn make(look: &Look<'_>) -> Result<Strip, No> {
    let start = look.thing.part(0, HEAD as u64)?;
    let cell = |from: usize, wide: usize| start.get(from..from + wide).unwrap_or_default();
    let has = number_in(cell(252, 4)).filter(|many| (1.0..=9999.0).contains(many));
    let has = has.ok_or_else(|| look.wrong("does not say how many channels it has"))? as usize;
    let table = look.thing.part(HEAD as u64, (has * HEAD) as u64)?;
    if table.len() < has * HEAD {
        return Err(look.wrong("breaks off before its channels are named"));
    }
    let table = Table {
        bytes: &table,
        many: has,
    };
    let kind = words(cell(192, 44));
    let (is_plus, is_broken_up) = (kind.starts_with("EDF+"), kind.starts_with("EDF+D"));

    let mut notes = Vec::new();
    let mut channels = Vec::new();
    // Where the notes are in a record.
    let mut said = Vec::new();
    let mut block = 0usize;
    let mut left_out = 0;
    for one in 0..has {
        let many = number_in(table.cell(one, 216, 8)).filter(|many| (0.0..=1e8).contains(many));
        let many =
            many.ok_or_else(|| look.wrong("does not say how many values its channels have"))?;
        let (many, offset) = (many as usize, block);
        block += many * 2;
        if block > LARGEST {
            return Err(look.wrong("says that its records are larger than any real one"));
        }
        let name = words(table.cell(one, 0, 16));
        if is_plus && name == "EDF Annotations" {
            said.push(offset..block);
            continue;
        }
        if channels.len() == MOST_CHANNELS {
            left_out += 1;
            continue;
        }
        let ends = |from: usize| {
            Some([
                number_in(table.cell(one, from, 8))?,
                number_in(table.cell(one, from + 8, 8))?,
            ])
        };
        let (real, stored) = (ends(104), ends(120));
        let scale = real
            .zip(stored)
            .filter(|(real, stored)| stored[0] != stored[1] && real[0] != real[1]);
        let (gain, add) = match scale {
            Some((real, stored)) => {
                let gain = (real[1] - real[0]) / (stored[1] - stored[0]);
                (gain, real[0] - stored[0] * gain)
            }
            None => {
                notes.push(format!(
                    "The channel {name} has no scale, so its numbers show as they are in the file."
                ));
                (1.0, 0.0)
            }
        };
        channels.push(Channel {
            name: if name.is_empty() {
                format!("channel {}", one + 1)
            } else {
                name
            },
            unit: words(table.cell(one, 96, 8)),
            number: Number::small(Kind::I16),
            region: 0,
            offset,
            step: 2,
            per: many as u64,
            gain,
            add,
            full: scale.map(|(real, _)| [real[0].min(real[1]), real[0].max(real[1])]),
        });
    }
    if block == 0 {
        return Err(look.wrong("has no values in any channel"));
    }
    let from = (HEAD + has * HEAD) as u64;
    let bytes = look.thing.bytes.saturating_sub(from);
    let mut blocks = bytes / block as u64;
    match number_in(cell(236, 8)).filter(|many| *many >= 0.0).map(|many| many as u64) {
        Some(claimed) if claimed > blocks => notes.push(format!(
            "This file was cut off: {blocks} of its {claimed} records are there."
        )),
        Some(claimed) if claimed < blocks => {
            notes.push(format!("Its start speaks of {claimed} records, and there are {blocks}. You see all of them."));
        }
        Some(_) => {}
        None => notes.push("This recording was not finished, so its start does not say how long it is. You see all that is there.".to_owned()),
    }
    let every = number_in(cell(244, 8)).filter(|every| *every > 0.0);
    let mut has_time = every.is_some();
    // Without a time, a place is the number of a value of the channel that has most of them.
    let most = channels.iter().map(|one| one.per).max().unwrap_or(1).max(1);
    let mut every = every.unwrap_or(most as f64);

    let mut runs = vec![Run {
        at: 0.0,
        first: 0,
        many: blocks,
    }];
    let mut marks = Marks::default();
    if !said.is_empty() && !has_time && !channels.is_empty() {
        notes.push(
            "It does not say how long its records take, so its notes do not show.".to_owned(),
        );
    } else if !said.is_empty() {
        let place = Place {
            from,
            block,
            blocks,
            every,
            near: (every / most as f64).max(NEAR),
        };
        let known = Notes::read(look, &place, &said)?;
        marks = known.marks;
        if channels.is_empty() {
            // Each note has its own time, so the last one says how long all of it is.
            let last = marks
                .all
                .iter()
                .map(|one| one.1 + one.2)
                .fold(0.0, f64::max);
            let measured = if has_time { every * blocks as f64 } else { 0.0 };
            every = last.max(measured) / blocks.max(1) as f64;
            has_time = true;
            notes.push("It has notes, and nothing that was measured.".to_owned());
        } else if is_broken_up {
            if known.is_mixed_up {
                notes.push(
                    "The times of its records do not go forward, so they show one after the other."
                        .to_owned(),
                );
            } else {
                if known.records < blocks {
                    blocks = known.records;
                    notes.push(format!(
                        "It has very many records. These are the first {blocks}."
                    ));
                }
                runs = known.runs;
            }
        }
    }
    Ok(Strip {
        kind: KIND,
        channels,
        regions: vec![Region { from, block }],
        runs,
        every,
        has_time,
        begins: begins(cell(168, 16)),
        marks: marks.done(),
        notes,
        left_out,
    })
}

/// `02.08.51` and `23.15.00` become `1951-08-02 23:15:00`. The format is from 1985.
fn begins(bytes: &[u8]) -> Option<String> {
    let mut parts = [0u32; 6];
    let all = words(bytes);
    let mut some = all.split('.').flat_map(|part| match part.len() {
        // The day and the time stand beside each other without anything between them.
        4 if part.is_ascii() => vec![&part[..2], &part[2..]],
        _ => vec![part],
    });
    for part in &mut parts {
        *part = some.next()?.trim().parse().ok()?;
    }
    let [day, month, year, hour, minute, second] = parts;
    let is_real = (1..=31).contains(&day)
        && (1..=12).contains(&month)
        && year < 100
        && hour < 24
        && minute < 60
        && second < 60;
    let year = if year >= 85 { 1900 + year } else { 2000 + year };
    is_real.then(|| format!("{year}-{month:02}-{day:02} {hour:02}:{minute:02}:{second:02}"))
}

/// Where the records are.
struct Place {
    from: u64,
    block: usize,
    blocks: u64,
    every: f64,
    /// Records that are nearer to each other than this have no gap between them.
    near: f64,
}

#[derive(Default)]
struct Notes {
    marks: Marks,
    runs: Vec<Run>,
    /// So many records were read.
    records: u64,
    /// When the last one begins.
    last: Option<f64>,
    is_mixed_up: bool,
}

impl Notes {
    /// The first note of each record says when it begins. Of a long file, only the notes are read
    /// and not what is between them.
    fn read(look: &Look<'_>, place: &Place, said: &[std::ops::Range<usize>]) -> Result<Self, No> {
        let trouble = |error: std::io::Error| No::Wrong(look.thing.trouble(&error));
        let mut notes = Self::default();
        let mut file = look.thing.file()?;
        let mut start = None;
        let mut bytes = Vec::new();
        let each: u64 = said.iter().map(|own| own.len() as u64).sum();
        let most = (MOST_NOTES / each.max(1)).clamp(1, MOST_RECORDS);
        // Looking whether somebody still waits takes no time beside so many bytes.
        let rest = (PIECE as u64 / each.max(1)).clamp(1, 1024);
        for record in 0..place.blocks.min(most) {
            if record % rest == 0 {
                look.go_on()?;
            }
            let mut when = None;
            for (at, own) in said.iter().enumerate() {
                let from = place.from + record * place.block as u64 + own.start as u64;
                file.seek(SeekFrom::Start(from)).map_err(trouble)?;
                bytes.clear();
                Read::by_ref(&mut file)
                    .take(own.len() as u64)
                    .read_to_end(&mut bytes)
                    .map_err(trouble)?;
                let first = notes_in(&bytes, &mut |first, says, time, long| {
                    // All times count from the first record, which can begin a little later.
                    let own = Some(first).filter(|_| at == 0);
                    let start = start.or(when).or(own).unwrap_or(0.0);
                    notes.marks.add(says, (time - start).max(0.0), long);
                });
                if at == 0 {
                    when = first;
                }
            }
            let zero = *start.get_or_insert(when.unwrap_or(0.0));
            notes.add(record, when.map(|when| when - zero), place);
            notes.records = record + 1;
        }
        notes.marks.has_more |= notes.records < place.blocks;
        Ok(notes)
    }

    fn add(&mut self, record: u64, when: Option<f64>, place: &Place) {
        let end = self
            .runs
            .last()
            .map_or(0.0, |run| run.at + run.many as f64 * place.every);
        let when = when.unwrap_or(end);
        // Times are rounded, so a record can begin a little before the one before it ended.
        self.is_mixed_up |= self.last.is_some_and(|last| when <= last) || end - when > place.every;
        self.last = Some(when);
        match self.runs.last_mut() {
            Some(run) if when - end < place.near => run.many += 1,
            _ => {
                self.runs.push(Run {
                    at: when.max(end),
                    first: record,
                    many: 1,
                });
            }
        }
    }
}

/// Tells all notes that say something, such as `+12.5␕3␔spike␔␀`: the time of the first note of
/// all, the words, when, and how long. Gives the time of the first one. A record can be all notes,
/// so none of them is kept here.
fn notes_in(bytes: &[u8], tell: &mut dyn FnMut(f64, &str, f64, f64)) -> Option<f64> {
    /// Longer than any life. A time after it is none.
    const LAST: f64 = 1e10;
    /// Nobody reads more of one, in bytes.
    const MOST_SAID: usize = 16 * LONGEST;
    let mut first = None;
    for note in bytes
        .split(|byte| *byte == 0)
        .filter(|note| !note.is_empty())
    {
        let mut parts = note.split(|byte| *byte == 0x14);
        let mut times = parts.next().unwrap_or_default().split(|byte| *byte == 0x15);
        let mut time = || number_in(times.next()?).filter(|time| time.abs() < LAST);
        let Some(at) = time() else { continue };
        let long = time().unwrap_or(0.0).max(0.0);
        let first = *first.get_or_insert(at);
        for says in parts.filter(|says| !says.is_empty()) {
            let says = String::from_utf8_lossy(&says[..says.len().min(MOST_SAID)]);
            tell(first, &says, at, long);
        }
    }
    first
}
