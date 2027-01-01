//! NPY, as Python writes a row of numbers. With two directions, the short one can be the channels.

use super::number::{Kind, Number};
use super::{Channel, Look, Marks, No, Region, Run, Strip, about, read};
use crate::looking::{Is, Reader, Shape, npy, plane};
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
    fn of(thing: &Thing) -> Result<Self, String> {
        let (from, header) = npy::header_of(thing)?;
        let kind = match header.kind {
            plane::Kind::Bool | plane::Kind::U8 => Kind::U8,
            plane::Kind::I8 => Kind::I8,
            plane::Kind::I16 => Kind::I16,
            plane::Kind::I32 => Kind::I32,
            plane::Kind::I64 => Kind::I64,
            plane::Kind::U16 => Kind::U16,
            plane::Kind::U32 => Kind::U32,
            plane::Kind::U64 => Kind::U64,
            plane::Kind::F16 => Kind::F16,
            plane::Kind::F32 => Kind::F32,
            plane::Kind::F64 => Kind::F64,
        };
        let shape = match header.shape[..] {
            [many] => Lies::Row(many),
            [rows, columns] if (1..=MOST).contains(&rows.min(columns)) => {
                // The numbers of a row lie beside each other, unless it was turned.
                let is_beside = (columns <= rows) != header.is_first_fast;
                let (channels, many) = (rows.min(columns), rows.max(columns));
                match is_beside {
                    true => Lies::Beside(channels, many),
                    false => Lies::Behind(channels, many),
                }
            }
            _ => {
                return Err("has numbers in more directions than channels can have".to_owned());
            }
        };
        Ok(Self {
            number: Number {
                kind,
                is_big: header.is_big,
            },
            shape,
            from,
        })
    }
}

pub(super) fn make(look: &Look<'_>) -> Result<Strip, No> {
    let Head {
        number,
        shape,
        from,
    } = Head::of(look.thing).map_err(|why| look.wrong(&why))?;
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
