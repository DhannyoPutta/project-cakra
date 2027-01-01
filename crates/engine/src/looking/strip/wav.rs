//! WAV: sound as plain numbers. The file is a row of chunks, each with a name and a length, in
//! any order. A program that was stopped while it recorded never wrote the real lengths.

use std::collections::HashMap;

use super::number::{Kind, Number};
use super::{Channel, Look, MOST_CHANNELS, Marks, No, Region, Run, Strip, about, read, short};
use crate::looking::{Is, Reader, Shape};

const KIND: &str = "wav";

pub(super) const READER: Reader = Reader {
    kind: KIND,
    words: "a sound (WAV)",
    shape: Shape::Strip,
    is: |thing| match (thing.start.get(..4), thing.start.get(8..12)) {
        (Some(b"RIFF" | b"RF64" | b"BW64"), Some(b"WAVE")) => Is::Sure("it begins like one"),
        _ => Is::No,
    },
    about: |look| about(look, KIND, make),
    read: |look| read(look, KIND, make),
};

/// No sound has more chunks.
const MOST_CHUNKS: usize = 10_000;

/// Marks and what they say take not more than this.
const MOST_WORDS: u64 = 4 * 1024 * 1024;

/// What can stand behind the sound. If one of them does, a sound with the length 0 has no length,
/// and it was not cut off.
const BEHIND: &[&[u8; 4]] = &[
    b"LIST", b"cue ", b"smpl", b"bext", b"id3 ", b"ID3 ", b"fact", b"iXML", b"JUNK",
];

/// A place in the file and how many bytes there are.
#[derive(Debug, Clone, Copy)]
struct Part {
    from: u64,
    bytes: u64,
}

#[derive(Default)]
struct Chunks {
    format: Option<Part>,
    /// And how long its start says that it is.
    data: Option<(Part, u64)>,
    cues: Option<Part>,
    lists: Vec<Part>,
}

fn chunks(look: &Look<'_>) -> Result<Chunks, No> {
    let all = look.thing.bytes;
    let mut found = Chunks::default();
    // Of a file with more than 4 GB, the real length of the sound stands in a chunk of its own.
    let mut long = None;
    let mut at = 12;
    for _ in 0..MOST_CHUNKS {
        look.go_on()?;
        let head = look.thing.part(at, 8)?;
        let (Some(name), Some(claimed)) = (head.first_chunk::<4>(), number(&head, 4)) else {
            break;
        };
        let from = at + 8;
        let rest = all.saturating_sub(from);
        let mut claimed = u64::from(claimed);
        if name == b"data" {
            let is_open = claimed == u64::from(u32::MAX) && long.is_none();
            if claimed == u64::from(u32::MAX) {
                claimed = long.unwrap_or(claimed);
            }
            let is_told = match claimed {
                _ if is_open => false,
                0 => {
                    rest == 0
                        || look
                            .thing
                            .part(from, 4)?
                            .first_chunk()
                            .is_some_and(|next| BEHIND.contains(&next))
                }
                _ => claimed <= rest,
            };
            let bytes = if is_told { claimed } else { rest };
            found.data = found.data.or(Some((Part { from, bytes }, claimed)));
            if !is_told {
                break;
            }
        }
        let part = Part {
            from,
            bytes: claimed.min(rest),
        };
        match name {
            b"fmt " => found.format = found.format.or(Some(part)),
            b"cue " => found.cues = found.cues.or(Some(part)),
            b"LIST" => found.lists.push(part),
            b"ds64" => {
                let sizes = look.thing.part(from, 16)?;
                long = sizes
                    .last_chunk::<8>()
                    .filter(|_| sizes.len() == 16)
                    .map(|long| u64::from_le_bytes(*long));
            }
            _ => {}
        }
        // A chunk with an odd length has one more byte behind it.
        let Some(next) = from
            .checked_add(claimed)
            .and_then(|end| end.checked_add(claimed % 2))
        else {
            break;
        };
        at = next;
        if at >= all {
            break;
        }
    }
    Ok(found)
}

/// The number with 4 bytes at this place.
fn number(bytes: &[u8], at: usize) -> Option<u32> {
    let bytes = bytes.get(at..)?.first_chunk()?;
    Some(u32::from_le_bytes(*bytes))
}

pub(super) fn make(look: &Look<'_>) -> Result<Strip, No> {
    let Chunks {
        format,
        data,
        cues,
        lists,
    } = chunks(look)?;
    let format = format.ok_or_else(|| {
        look.wrong("does not say how its sound is written, so nobody can read it")
    })?;
    let (data, claimed) = data.ok_or_else(|| look.wrong("has no sound in it"))?;
    let format = look.thing.part(format.from, format.bytes.min(64))?;
    let format = Format::of(look, &format)?;

    let blocks = data.bytes / format.block as u64;
    let is_unknown = claimed == 0 || claimed == u64::from(u32::MAX);
    let mut notes = Vec::new();
    if claimed != data.bytes {
        notes.push(match is_unknown {
            true => "This recording was not finished, so its start does not say how long it is. You see all that is there.".to_owned(),
            false => {
                let share = data.bytes as f64 / claimed as f64 * 100.0;
                format!("This recording was cut off: only {} of what its start promises is there.", share_words(share))
            }
        });
    }
    let has = usize::from(format.channels);
    let channels = (0..has.min(MOST_CHANNELS)).map(|one| Channel {
        name: format.name(one),
        unit: String::new(),
        number: format.number,
        region: 0,
        offset: one * format.number.wide(),
        step: format.block,
        per: 1,
        gain: format.gain,
        add: format.add,
        full: Some(format.full),
    });
    let has_time = format.rate > 0;
    let every = if has_time {
        1.0 / f64::from(format.rate)
    } else {
        1.0
    };
    let marks = match cues {
        Some(cues) => marks(look, cues, &lists, blocks, every)?,
        None => Marks::default(),
    };
    Ok(Strip {
        kind: KIND,
        channels: channels.collect(),
        regions: vec![Region {
            from: data.from,
            block: format.block,
        }],
        runs: vec![Run {
            at: 0.0,
            first: 0,
            many: blocks,
        }],
        every,
        has_time,
        begins: None,
        marks,
        notes,
        left_out: has.saturating_sub(MOST_CHANNELS),
    })
}

fn share_words(share: f64) -> String {
    match share {
        ..1.0 => "less than 1%".to_owned(),
        99.5.. => "more than 99%".to_owned(),
        _ => format!("{share:.0}%"),
    }
}

struct Format {
    number: Number,
    channels: u16,
    rate: u32,
    /// So many bytes have the numbers of all channels for one moment.
    block: usize,
    gain: f64,
    add: f64,
    full: [f64; 2],
    /// Which loudspeakers the channels are for, one bit for each.
    places: u32,
}

impl Format {
    fn of(look: &Look<'_>, bytes: &[u8]) -> Result<Self, No> {
        let short = |at: usize| Some(u16::from_le_bytes(*bytes.get(at..)?.first_chunk()?));
        let start = (short(0), short(2), number(bytes, 4), short(12), short(14));
        let (Some(mut kind), Some(channels), Some(rate), Some(block), Some(bits)) = start else {
            return Err(look.wrong("breaks off where it says how its sound is written"));
        };
        let mut places = 0;
        // A longer way to say the same, with the kind further behind.
        if kind == 0xfffe {
            kind = short(24).unwrap_or_default();
            places = number(bytes, 20).unwrap_or_default();
        }
        if channels == 0 {
            return Err(look.wrong("says that it has no channels"));
        }
        // How much room a number takes. A number with 24 bits can have the room of 32.
        let own = usize::from(bits.div_ceil(8));
        let wide = usize::from(block / channels);
        let wide = if wide * usize::from(channels) == usize::from(block) && wide >= own {
            wide
        } else {
            own
        };
        let number = match (kind, wide) {
            (1, 1) => Kind::U8,
            (1, 2) => Kind::I16,
            (1, 3) => Kind::I24,
            (1, 4) => Kind::I32,
            (3, 4) => Kind::F32,
            (3, 8) => Kind::F64,
            (1 | 3, _) => {
                return Err(look.wrong(&format!(
                    "has numbers with {bits} bits, and nothing here reads such a sound"
                )));
            }
            _ => {
                let name = match kind {
                    2 | 17 => "ADPCM",
                    6 => "A-law",
                    7 => "µ-law",
                    0x55 => "MP3",
                    _ => "an unknown way",
                };
                return Err(look.wrong(&format!(
                    "is packed ({name}), and only plain sound can be read here"
                )));
            }
        };
        let number = Number::small(number);
        // A sound goes from -1 to 1, whatever numbers it is written in.
        let (gain, add) = match number.kind {
            Kind::U8 => (1.0 / 128.0, -1.0),
            Kind::I16 => (2f64.powi(-15), 0.0),
            Kind::I24 => (2f64.powi(-23), 0.0),
            Kind::I32 => (2f64.powi(-31), 0.0),
            _ => (1.0, 0.0),
        };
        let highest = if matches!(number.kind, Kind::F32 | Kind::F64) {
            1.0
        } else {
            1.0 - gain
        };
        Ok(Self {
            number,
            channels,
            rate,
            block: number.wide() * usize::from(channels),
            gain,
            add,
            full: [-1.0, highest],
            places,
        })
    }

    fn name(&self, one: usize) -> String {
        const NAMES: &[&str] = &[
            "front left",
            "front right",
            "front middle",
            "low",
            "back left",
            "back right",
            "left of the middle",
            "right of the middle",
            "back middle",
            "left side",
            "right side",
            "top",
            "top front left",
            "top front middle",
            "top front right",
            "top back left",
            "top back middle",
            "top back right",
        ];
        match (self.channels, one) {
            (1, _) => return "sound".to_owned(),
            (2, 0) => return "left".to_owned(),
            (2, _) => return "right".to_owned(),
            _ => {}
        }
        let mut places = NAMES
            .iter()
            .enumerate()
            .filter(|(bit, _)| self.places >> bit & 1 == 1);
        places.nth(one).map_or_else(
            || format!("channel {}", one + 1),
            |(_, name)| (*name).to_owned(),
        )
    }
}

/// Marks have a place in one chunk, and what they say and how long they are in another one.
fn marks(
    look: &Look<'_>,
    cues: Part,
    lists: &[Part],
    blocks: u64,
    every: f64,
) -> Result<Marks, No> {
    let mut says: HashMap<u32, String> = HashMap::new();
    let mut long: HashMap<u32, u32> = HashMap::new();
    let mut room = MOST_WORDS;
    for list in lists {
        let bytes = look.thing.part(list.from, list.bytes.min(room))?;
        room -= bytes.len() as u64;
        let Some(mut rest) = bytes.strip_prefix(b"adtl") else {
            continue;
        };
        while let (Some(name), Some(size), Some(id)) =
            (rest.first_chunk::<4>(), number(rest, 4), number(rest, 8))
        {
            let size = size as usize;
            let own = rest
                .get(12..size.saturating_add(8).min(rest.len()))
                .unwrap_or_default();
            match name {
                b"labl" => {
                    let words = own.split(|byte| *byte == 0).next().unwrap_or_default();
                    says.insert(id, short(&String::from_utf8_lossy(words)));
                }
                b"ltxt" => _ = number(own, 0).map(|own| long.insert(id, own)),
                _ => {}
            }
            let next = size.saturating_add(8 + size % 2);
            rest = rest.get(next..).unwrap_or_default();
        }
    }
    let bytes = look.thing.part(cues.from, cues.bytes.min(MOST_WORDS))?;
    let mut marks = Marks::default();
    for cue in bytes.get(4..).unwrap_or_default().as_chunks::<24>().0 {
        let (Some(id), Some(at)) = (number(cue, 0), number(cue, 20)) else {
            continue;
        };
        if u64::from(at) > blocks {
            continue;
        }
        let words = says.get(&id).filter(|words| !words.is_empty());
        let long =
            u64::from(long.get(&id).copied().unwrap_or_default()).min(blocks - u64::from(at));
        marks.add(
            words.map_or("mark", |words| words),
            f64::from(at) * every,
            long as f64 * every,
        );
    }
    Ok(marks.done())
}
