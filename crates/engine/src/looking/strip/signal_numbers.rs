//! NPY, as Python writes a row of numbers. With two directions, the short one can be the channels.

use super::number::{Kind, Number};
use super::{Channel, Look, Marks, No, Region, Run, Strip, about, read};
use crate::looking::{Is, Reader, Shape};
use crate::things::Thing;

const KIND: &str = "signal_numbers";

pub(super) const READER: Reader = Reader {
    kind: KIND,
    words: "numbers in a row (NPY)",
    shape: Shape::Strip,
    is: |thing| match Head::of(thing).map(|head| head.shape) {
        Ok(Lies::Row(_)) => Is::Sure("it has numbers in one direction"),
        Ok(_) => Is::Maybe,
        Err(_) => Is::No,
    },
    about: |look| about(look, KIND, make),
    read: |look| read(look, KIND, make),
};

/// More rows than this are a picture or a table and no channels.
const MOST: u64 = 64;

#[derive(Debug, Clone, Copy, PartialEq)]
enum Lies {
    Row(u64),
    /// So many channels, and so many numbers in each. The numbers for one moment lie beside each
    /// other.
    Beside(u64, u64),
    /// Each channel lies behind the one before.
    Behind(u64, u64),
}

struct Head {
    number: Number,
    shape: Lies,
    /// Where the numbers begin.
    from: u64,
}

impl Head {
    fn of(thing: &Thing) -> Result<Self, &'static str> {
        let start = &thing.start;
        if !start.starts_with(b"\x93NUMPY") {
            return Err("does not begin like an NPY file");
        }
        let short = |at: usize| Some(u16::from_le_bytes(*start.get(at..)?.first_chunk()?));
        let (long, from) = match start.get(6) {
            Some(1) => (short(8).map(usize::from), 10),
            Some(2 | 3) => (
                short(8).filter(|_| short(10) == Some(0)).map(usize::from),
                12,
            ),
            _ => (None, 0),
        };
        let words = long.and_then(|long| start.get(from..from + long));
        let words = words.ok_or("says too little about its numbers")?;
        let words = String::from_utf8_lossy(words);
        let after = |name: &str| {
            let at = ["'", "\""]
                .iter()
                .find_map(|sign| words.split_once(&format!("{sign}{name}{sign}")));
            at.map(|(_, rest)| rest.trim_start_matches([' ', ':']))
        };
        let kind = after("descr").and_then(|rest| {
            let sign = rest
                .chars()
                .next()
                .filter(|sign| matches!(sign, '\'' | '"'))?;
            rest[1..].split(sign).next()
        });
        let number = kind
            .and_then(number_of)
            .ok_or("has numbers that nothing here reads")?;
        let is_turned = after("fortran_order").is_some_and(|rest| rest.starts_with("True"));
        let sides = after("shape").and_then(|rest| rest.strip_prefix('(')?.split(')').next());
        let sides = sides.ok_or("does not say how many numbers it has")?;
        let sides = sides
            .split(',')
            .map(str::trim)
            .filter(|side| !side.is_empty());
        let sides: Result<Vec<u64>, _> = sides
            .map(|side| side.trim_end_matches('L').parse::<u64>())
            .collect();
        let shape = match sides.as_deref() {
            Ok([many]) => Lies::Row(*many),
            Ok([rows, columns]) if *rows.min(columns) <= MOST && *rows.min(columns) > 0 => {
                // The numbers of a row lie beside each other, unless it was turned.
                let is_beside = (columns <= rows) != is_turned;
                let (channels, many) = (*rows.min(columns), *rows.max(columns));
                if is_beside {
                    Lies::Beside(channels, many)
                } else {
                    Lies::Behind(channels, many)
                }
            }
            Ok(_) => return Err("has numbers in more directions than channels can have"),
            Err(_) => return Err("does not say how many numbers it has"),
        };
        Ok(Self {
            number,
            shape,
            from: (from + long.unwrap_or_default()) as u64,
        })
    }
}

/// `<f4` is a number with a point and 4 bytes, the smallest part first.
fn number_of(words: &str) -> Option<Number> {
    let mut letters = words.chars();
    let is_big = match letters.next()? {
        '>' => true,
        '<' | '|' | '=' => false,
        _ => return None,
    };
    let kind = match letters.as_str() {
        "i1" => Kind::I8,
        "i2" => Kind::I16,
        "i4" => Kind::I32,
        "i8" => Kind::I64,
        "u1" | "b1" => Kind::U8,
        "u2" => Kind::U16,
        "u4" => Kind::U32,
        "u8" => Kind::U64,
        "f2" => Kind::F16,
        "f4" => Kind::F32,
        "f8" => Kind::F64,
        _ => return None,
    };
    Some(Number { kind, is_big })
}

pub(super) fn make(look: &Look<'_>) -> Result<Strip, No> {
    let Head {
        number,
        shape,
        from,
    } = Head::of(look.thing).map_err(|why| look.wrong(why))?;
    let wide = number.wide();
    let there = look.thing.bytes.saturating_sub(from) / wide as u64;
    // How many channels, how many numbers each, and how many of them are there.
    let (channels, many, blocks) = match shape {
        Lies::Row(many) => (1, many, many.min(there)),
        Lies::Beside(channels, many) => (channels, many, many.min(there / channels)),
        // Of a file that was cut, the last channels are gone.
        Lies::Behind(channels, many) if there < many => (channels, many, there),
        Lies::Behind(channels, many) => (channels, many, many),
    };
    let is_behind = matches!(shape, Lies::Behind(..));
    let is_there = if is_behind {
        (there / many.max(1)).clamp(1, channels)
    } else {
        channels
    };
    let mut notes = Vec::new();
    if blocks < many {
        notes.push(format!(
            "This file was cut off: {blocks} of its {many} numbers are there."
        ));
    } else if is_there < channels {
        notes.push(format!(
            "This file was cut off: {is_there} of its {channels} channels are there."
        ));
    }
    let all = (0..is_there as usize).map(|one| Channel {
        name: if channels == 1 {
            "numbers".to_owned()
        } else {
            format!("channel {}", one + 1)
        },
        unit: String::new(),
        number,
        region: if is_behind { one } else { 0 },
        offset: if is_behind { 0 } else { one * wide },
        step: wide,
        per: 1,
        gain: 1.0,
        add: 0.0,
        full: None,
    });
    let regions = match is_behind {
        true => (0..is_there)
            .map(|one| Region {
                from: from + one * many * wide as u64,
                block: wide,
            })
            .collect(),
        false => vec![Region {
            from,
            block: channels as usize * wide,
        }],
    };
    Ok(Strip {
        kind: KIND,
        channels: all.collect(),
        regions,
        runs: vec![Run {
            at: 0.0,
            first: 0,
            many: blocks,
        }],
        every: 1.0,
        has_time: false,
        begins: None,
        marks: Marks::default(),
        notes,
        left_out: 0,
    })
}
