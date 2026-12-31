//! Anything that was measured one after the other: sound, a heart, a brain, a machine that shakes.
//! Each format says where its numbers lie (`Strip`), and all of them answer the same questions.
//!
//! From far away, each place on the screen gets the lowest and the highest of all its numbers, so
//! that no short peak is lost. Up close, the numbers themselves come. A summary of the whole file
//! is worked out once, and then every window of it is there at once.

use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::sync::Arc;

use serde::Deserialize;
use serde_json::{Value, json};

use super::{Look, No, PIECE, Reader};

mod edf;
mod number;
mod pitches;
mod signal_numbers;
mod stretch;
mod summary;
mod wav;
mod window;

use number::Number;

pub(super) const WAV: Reader = wav::READER;
pub(super) const EDF: Reader = edf::READER;
pub(super) const SIGNAL_NUMBERS: Reader = signal_numbers::READER;

/// Nobody looks at more of them. The others are counted.
const MOST_CHANNELS: usize = 512;

/// So many marks are read.
const MOST_MARKS: usize = 20_000;

/// The longest name of a channel, a unit or a mark, in characters.
const LONGEST: usize = 120;

/// A window with so many bytes is read without a summary, which takes no time that one feels.
const QUICK: u64 = 32 * 1024 * 1024;

/// Where the numbers of a file lie, and what they mean.
///
/// The file is cut into blocks of the same length. Each has the numbers of all channels for the
/// same moment: a WAV one for each channel, an EDF those of a second or so. A `Region` is a part of
/// the file with such blocks. There is more than one only if whole channels lie behind each other.
struct Strip {
    kind: &'static str,
    channels: Vec<Channel>,
    regions: Vec<Region>,
    /// Which blocks follow each other without a gap, in the order of time.
    runs: Vec<Run>,
    /// How long a block takes, in seconds. It is 1 where nobody knows the time, and then a place is
    /// the number of a block.
    every: f64,
    has_time: bool,
    /// When it was made, as the file says it.
    begins: Option<String>,
    marks: Marks,
    /// What one has to know about the file, as whole sentences: that it was cut off, and so on.
    notes: Vec<String>,
    /// How many channels are not in the list.
    left_out: usize,
}

struct Channel {
    name: String,
    unit: String,
    number: Number,
    region: usize,
    /// Where its first number is in a block, and how far it is to the next one.
    offset: usize,
    step: usize,
    /// How many numbers of it a block has.
    per: u64,
    /// A number of the file times `gain` plus `add` is the value in its unit.
    gain: f64,
    add: f64,
    /// The lowest and highest value that the file can hold. What reaches them was probably cut off.
    full: Option<[f64; 2]>,
}

struct Region {
    from: u64,
    block: usize,
}

#[derive(Debug, Clone, Copy, PartialEq)]
struct Run {
    /// When it begins.
    at: f64,
    first: u64,
    many: u64,
}

#[derive(Debug, Default, PartialEq)]
struct Marks {
    /// What they say, each once.
    kinds: Vec<String>,
    /// Which of these, when, and how long. A moment has the length 0.
    all: Vec<(usize, f64, f64)>,
    has_more: bool,
}

impl Marks {
    fn add(&mut self, says: &str, at: f64, long: f64) {
        if self.all.len() >= MOST_MARKS {
            self.has_more = true;
            return;
        }
        let says = short(says);
        let kind = self.kinds.iter().position(|kind| *kind == says);
        let kind = kind.unwrap_or_else(|| {
            self.kinds.push(says);
            self.kinds.len() - 1
        });
        self.all.push((kind, at, long));
    }

    fn done(mut self) -> Self {
        self.all.sort_by(|one, other| one.1.total_cmp(&other.1));
        self
    }
}

/// Words from a file: without what cannot be printed, and not longer than anybody reads.
fn short(words: &str) -> String {
    let words = words.trim().chars().filter(|one| !one.is_control());
    words.take(LONGEST).collect()
}

/// Without the digits that only come from the way in which a computer counts.
fn tidy(value: f64) -> Value {
    match value.is_finite() {
        true => json!(format!("{value:.11e}").parse::<f64>().unwrap_or(value)),
        false => Value::Null,
    }
}

impl Channel {
    fn value(&self, number: f64) -> f64 {
        number * self.gain + self.add
    }

    /// Both ends of what two numbers of the file mean. With a gain below 0, they change places.
    fn ends(&self, (low, high): (f64, f64)) -> (f64, f64) {
        let (low, high) = (self.value(low), self.value(high));
        if low > high { (high, low) } else { (low, high) }
    }
}

impl Strip {
    fn blocks(&self) -> u64 {
        self.runs.iter().map(|run| run.many).sum()
    }

    fn long(&self) -> f64 {
        self.runs.last().map_or(0.0, |run| self.end_of(run))
    }

    fn end_of(&self, run: &Run) -> f64 {
        run.at + run.many as f64 * self.every
    }

    /// From one number of a channel to the next.
    fn between(&self, channel: &Channel) -> f64 {
        self.every / channel.per.max(1) as f64
    }

    /// The bytes of so many blocks of these channels.
    fn bytes(&self, channels: &[usize], blocks: u64) -> u64 {
        let of = |region: usize| {
            channels
                .iter()
                .any(|one| self.channels[*one].region == region)
        };
        let regions = (0..self.regions.len()).filter(|region| of(*region));
        let bytes: u64 = regions.map(|one| self.regions[one].block as u64).sum();
        bytes.saturating_mul(blocks)
    }

    /// The runs of which something shows between two moments.
    fn runs_between(&self, from: f64, to: f64) -> Vec<&Run> {
        let first = self.runs.partition_point(|run| self.end_of(run) <= from);
        let rest = self.runs[first..].iter();
        rest.take_while(|run| run.at < to).collect()
    }

    /// The run in which a moment is, or nothing in a gap.
    fn run_at(&self, at: f64) -> Option<&Run> {
        let after = self.runs.partition_point(|run| run.at <= at);
        let run = self.runs.get(after.checked_sub(1)?)?;
        (at < self.end_of(run)).then_some(run)
    }

    /// Which blocks of a run show between two moments, counted from its first one. One before and
    /// one after them come too, so that a line goes on to the edge.
    fn blocks_between(&self, run: &Run, from: f64, to: f64) -> (u64, u64) {
        let block = |at: f64| ((at - run.at) / self.every) as u64;
        let from = block(from).saturating_sub(1).min(run.many);
        (from, block(to).saturating_add(2).clamp(from, run.many))
    }

    /// The parts of time in which nothing was measured.
    fn gaps(&self) -> impl Iterator<Item = [f64; 2]> {
        let pairs = self.runs.windows(2);
        pairs.map(|pair| [self.end_of(&pair[0]), pair[1].at])
    }

    fn size(&self) -> usize {
        const EACH: usize = 200;
        size_of::<Self>()
            + (self.channels.len() + self.marks.kinds.len()) * EACH
            + self.runs.len() * size_of::<Run>()
            + self.marks.all.len() * 24
    }

    /// The numbers of a channel between these two, counted through the whole file, in the blocks
    /// that begin with `first`: pieces of bytes with the first number that is in each of them.
    fn pieces<'a>(
        &self,
        channel: &Channel,
        first: u64,
        bytes: &'a [u8],
        from: u64,
        to: u64,
        tell: &mut dyn FnMut(u64, &'a [u8]),
    ) {
        let block = self.regions[channel.region].block;
        let per = channel.per;
        if per == 0 {
            return;
        }
        let wide = channel.number.wide();
        // All of a channel with one number in each block lies in one piece with the same steps.
        let together = if per == 1 { u64::MAX } else { per };
        let to = to.min((first + (bytes.len() / block) as u64) * per);
        let mut at = from.max(first * per);
        while at < to {
            let end = (at / together + 1).saturating_mul(together).min(to);
            let place = |number: u64| {
                (number / per - first) as usize * block
                    + channel.offset
                    + (number % per) as usize * channel.step
            };
            let Some(piece) = bytes.get(place(at)..place(end - 1) + wide) else {
                return;
            };
            tell(at, piece);
            at = end;
        }
    }

    /// How far it is from one number of a piece to the next, in bytes.
    fn step(&self, channel: &Channel) -> usize {
        match channel.per {
            0 | 1 => self.regions[channel.region].block,
            _ => channel.step,
        }
    }
}

/// Gets the first of some blocks, and all of their bytes.
type Tell<'a> = &'a mut dyn FnMut(u64, &[u8]) -> Result<(), No>;

/// Reads blocks of a file, one part after the other or here and there.
struct Tape<'a> {
    look: &'a Look<'a>,
    file: File,
    room: Vec<u8>,
}

impl<'a> Tape<'a> {
    fn of(look: &'a Look<'a>) -> Result<Self, No> {
        Ok(Self {
            look,
            file: look.thing.file()?,
            room: Vec::new(),
        })
    }

    /// Bytes from there on. Fewer if the file ends before.
    fn part(&mut self, from: u64, many: usize) -> Result<&[u8], No> {
        let trouble = |error| No::Wrong(self.look.thing.trouble(&error));
        self.file.seek(SeekFrom::Start(from)).map_err(trouble)?;
        self.room.clear();
        let mut part = Read::by_ref(&mut self.file).take(many as u64);
        part.read_to_end(&mut self.room).map_err(trouble)?;
        Ok(&self.room)
    }

    /// Goes through these blocks of a region, some at a time.
    fn blocks(&mut self, region: &Region, from: u64, to: u64, tell: Tell<'_>) -> Result<(), No> {
        let at_once = (PIECE / region.block).max(1) as u64;
        let mut at = from;
        while at < to {
            self.look.go_on()?;
            let many = at_once.min(to - at);
            let bytes = many as usize * region.block;
            let part = self.part(region.from + at * region.block as u64, bytes)?;
            if part.len() < bytes {
                return Err(self.look.wrong("became shorter while it was read"));
            }
            tell(at, part)?;
            at += many;
        }
        Ok(())
    }
}

#[derive(Deserialize)]
#[serde(tag = "is", rename_all = "snake_case", deny_unknown_fields)]
enum Ask {
    /// For each of so many places between two moments: the lowest and highest value of each channel
    /// as numbers of 32 bits, and nothing (NaN) in a gap. Or the values themselves where there are
    /// not more of them than places.
    Window {
        channels: Vec<usize>,
        from: f64,
        to: f64,
        places: usize,
    },
    /// The value of each channel that is nearest to a moment.
    At { channels: Vec<usize>, at: f64 },
    /// About all values between two moments.
    Stretch {
        channels: Vec<usize>,
        from: f64,
        to: f64,
    },
    /// How strong each pitch is, for each of so many places. The highest pitch comes first.
    Pitches {
        channel: usize,
        from: f64,
        to: f64,
        places: usize,
        rows: usize,
    },
}

/// What a format has to say about a file.
type Make = fn(&Look<'_>) -> Result<Strip, No>;

fn strip_of(look: &Look<'_>, kind: &'static str, make: Make) -> Result<Arc<Strip>, No> {
    look.kept(kind, Strip::size, || make(look))
}

fn about(look: &Look<'_>, kind: &'static str, make: Make) -> Result<Value, No> {
    /// More of them do not show.
    const MOST_GAPS: usize = 10_000;
    let strip = strip_of(look, kind, make)?;
    let all: Vec<usize> = (0..strip.channels.len()).collect();
    let block = strip.bytes(&all, 1).max(1);
    let channels = strip.channels.iter().map(|one| {
        json!({
            "name": one.name,
            "unit": one.unit,
            "rate": strip.has_time.then(|| tidy(1.0 / strip.between(one))),
            "many": strip.blocks().saturating_mul(one.per),
            "full": one.full.map(|full| full.map(tidy)),
        })
    });
    let Marks {
        kinds,
        all,
        has_more,
    } = &strip.marks;
    Ok(json!({
        "long": tidy(strip.long()),
        "has_time": strip.has_time,
        "begins": strip.begins,
        "notes": strip.notes,
        "channels": channels.collect::<Vec<_>>(),
        "left_out": strip.left_out,
        "gaps": strip.gaps().take(MOST_GAPS).map(|gap| gap.map(tidy)).collect::<Vec<_>>(),
        "marks": {
            "kinds": kinds,
            "kind": all.iter().map(|one| one.0).collect::<Vec<_>>(),
            "at": all.iter().map(|one| tidy(one.1)).collect::<Vec<_>>(),
            "long": all.iter().map(|one| tidy(one.2)).collect::<Vec<_>>(),
            "has_more": has_more,
        },
        // So much of it shows without reading all of it. Some blocks come from beside a window.
        "quick": tidy(((QUICK / block).saturating_sub(4).max(1) as f64 * strip.every).min(strip.long())),
    }))
}

fn read(look: &Look<'_>, kind: &'static str, make: Make) -> Result<Value, No> {
    let strip = strip_of(look, kind, make)?;
    let known = |channels: &[usize]| match channels.iter().find(|one| **one >= strip.channels.len())
    {
        Some(one) => Err(look.wrong(&format!("has no channel {one}"))),
        None if channels.len() > MOST_CHANNELS => Err(look.wrong("has fewer channels than that")),
        None => Ok(()),
    };
    let between = |from: f64, to: f64| match from.is_finite() && to.is_finite() && from < to {
        true => Ok(()),
        false => Err(look.wrong("has nothing between these two places")),
    };
    match look.asked()? {
        Ask::Window {
            channels,
            from,
            to,
            places,
        } => {
            known(&channels)?;
            between(from, to)?;
            window::read(look, &strip, &channels, from, to, places)
        }
        Ask::At { channels, at } => {
            known(&channels)?;
            window::at(look, &strip, &channels, at)
        }
        Ask::Stretch { channels, from, to } => {
            known(&channels)?;
            between(from, to)?;
            stretch::read(look, &strip, &channels, from, to)
        }
        Ask::Pitches {
            channel,
            from,
            to,
            places,
            rows,
        } => {
            known(&[channel])?;
            between(from, to)?;
            pitches::read(look, &strip, channel, from, to, places, rows)
        }
    }
}

#[cfg(test)]
mod tests;
