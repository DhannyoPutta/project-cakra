//! The lowest and highest of each few numbers of a file, for all of its channels. It is worked out
//! once. Then any long window is there at once, and the file is not read again.

use std::sync::Arc;

use super::{Channel, Look, No, Strip, Tape};

/// So many numbers are put together at least.
const FEW: u64 = 64;

/// No summary has more pairs than this. Of a longer file, each stands for more numbers.
const MOST_PAIRS: u64 = 8_000_000;

pub(super) struct Summary {
    /// For each channel.
    pub cells: Vec<Cells>,
}

pub(super) struct Cells {
    how: How,
    /// The lowest and highest value of each cell, and NaN if it has none.
    pub ends: Vec<[f32; 2]>,
}

/// How the numbers of a channel become cells. None has numbers from before and after a gap in it,
/// because a block never has. Only if there are very many short blocks, several share a cell.
#[derive(Debug, Clone, Copy, PartialEq)]
pub(super) struct How {
    /// So many numbers of the channel are in a block.
    per: u64,
    /// So many numbers are in a cell.
    pub long: u64,
}

impl How {
    fn new(channel: &Channel, few: u64, has_gaps: bool) -> Self {
        let per = channel.per.max(1);
        let long = match per >= few {
            true => few,
            false if has_gaps => (few / FEW).max(1).saturating_mul(per),
            false => few / per * per,
        };
        Self { per, long }
    }

    /// How many cells a block has.
    fn each(self) -> u64 {
        self.per.div_ceil(self.long)
    }

    fn cell(self, number: u64) -> u64 {
        match self.long <= self.per {
            true => number / self.per * self.each() + number % self.per / self.long,
            false => number / self.long,
        }
    }

    /// The first number after the cell with this number.
    fn end(self, number: u64) -> u64 {
        match self.long <= self.per {
            true => {
                let block = number / self.per * self.per;
                let end = (number % self.per / self.long + 1) * self.long;
                block + end.min(self.per)
            }
            false => (number / self.long + 1) * self.long,
        }
    }

    fn many(self, blocks: u64) -> u64 {
        match self.long <= self.per {
            true => blocks.saturating_mul(self.each()),
            false => blocks.saturating_mul(self.per).div_ceil(self.long),
        }
    }
}

impl Cells {
    /// The lowest and highest value of the numbers between these two, each moved to where the
    /// nearest cell begins. `whole` is the first and the last of all that follow each other, and
    /// there nothing is left out.
    pub fn between(&self, from: u64, to: u64, whole: (u64, u64)) -> Option<(f32, f32)> {
        let mut ends = None;
        for cell in self.some(from, to, whole) {
            add(&mut ends, cell);
        }
        ends
    }

    /// The number in the middle of the cell that is loudest there, and how loud it is.
    pub fn loudest(&self, from: u64, to: u64, whole: (u64, u64)) -> Option<(u64, f32)> {
        let size = |cell: &[f32; 2]| cell[0].abs().max(cell[1].abs());
        let cells = self.some(from, to, whole).iter().enumerate();
        let cells = cells.filter(|(_, cell)| !cell[0].is_nan());
        let (at, loudest) = cells.max_by(|one, other| size(one.1).total_cmp(&size(other.1)))?;
        let cell = self.round(from, whole) + at as u64;
        let first = match self.how.long <= self.how.per {
            true => {
                let each = self.how.each();
                cell / each * self.how.per + cell % each * self.how.long
            }
            false => cell * self.how.long,
        };
        Some((first + self.how.long / 2, size(loudest)))
    }

    /// The cell that begins nearest to a number.
    fn round(&self, number: u64, (first, last): (u64, u64)) -> u64 {
        if number >= last {
            return self.how.cell(last.saturating_sub(1)) + 1;
        }
        let rest = self.how.end(number) - number;
        self.how.cell(number) + u64::from(number > first && rest * 2 < self.how.long)
    }

    fn some(&self, from: u64, to: u64, whole: (u64, u64)) -> &[[f32; 2]] {
        let all = self.ends.len();
        let from = (self.round(from, whole) as usize).min(all);
        let to = (self.round(to, whole) as usize).clamp(from, all);
        &self.ends[from..to]
    }
}

fn add(ends: &mut Option<(f32, f32)>, [low, high]: &[f32; 2]) {
    if low.is_nan() {
        return;
    }
    *ends = Some(match *ends {
        Some(ends) => (ends.0.min(*low), ends.1.max(*high)),
        None => (*low, *high),
    });
}

/// How each channel is put together, so that all of it takes not too much memory.
pub(super) fn plan(strip: &Strip) -> Vec<How> {
    let blocks = strip.blocks();
    let has_gaps = strip.runs.len() > 1;
    let mut few = FEW;
    loop {
        let all = strip
            .channels
            .iter()
            .map(|one| How::new(one, few, has_gaps));
        let all: Vec<How> = all.collect();
        let pairs = all.iter().map(|one| one.many(blocks));
        let pairs = pairs.fold(0, u64::saturating_add);
        // With one cell for each channel, it cannot get shorter.
        if pairs <= MOST_PAIRS || few >= 1 << 62 {
            return all;
        }
        few *= 2;
    }
}

/// Under which name it is kept. The same file read as something else has other channels.
fn name(strip: &Strip) -> &'static str {
    match strip.kind {
        "wav" => "summary of a sound",
        "edf" => "summary of a measurement",
        _ => "summary of a row of numbers",
    }
}

/// The summary if it was worked out before.
pub(super) fn known(look: &Look<'_>, strip: &Strip) -> Option<Arc<Summary>> {
    let known = look.kept(name(strip), Summary::size, || Err(No::Heavy(0)));
    known.ok()
}

/// The summary. For a large file, somebody has to say yes first.
pub(super) fn of(look: &Look<'_>, strip: &Strip) -> Result<Arc<Summary>, No> {
    look.kept(name(strip), Summary::size, || {
        let all: Vec<usize> = (0..strip.channels.len()).collect();
        look.may_read(strip.bytes(&all, strip.blocks()))?;
        Summary::make(look, strip)
    })
}

impl Summary {
    fn size(&self) -> usize {
        let pairs = self.cells.iter().map(|one| one.ends.len());
        pairs.sum::<usize>() * size_of::<[f32; 2]>()
    }

    fn make(look: &Look<'_>, strip: &Strip) -> Result<Self, No> {
        let blocks = strip.blocks();
        let cells = plan(strip).into_iter().map(|how| Cells {
            how,
            ends: vec![[f32::NAN; 2]; how.many(blocks) as usize],
        });
        let mut cells: Vec<Cells> = cells.collect();
        let mut tape = Tape::of(look)?;
        for (at, region) in strip.regions.iter().enumerate() {
            let own = |one: &(&Channel, &mut Cells)| one.0.region == at;
            let pairs = strip.channels.iter().zip(&mut cells).filter(own);
            let mut own: Vec<(&Channel, &mut Cells)> = pairs.collect();
            tape.blocks(region, 0, blocks, &mut |first, bytes| {
                for (channel, cells) in &mut own {
                    cells.read(strip, channel, first, bytes);
                }
                Ok(())
            })?;
        }
        Ok(Self { cells })
    }
}

impl Cells {
    fn read(&mut self, strip: &Strip, channel: &Channel, first: u64, bytes: &[u8]) {
        let blocks = (bytes.len() / strip.regions[channel.region].block) as u64;
        let step = strip.step(channel);
        let (mut at, to) = (first * channel.per, (first + blocks) * channel.per);
        while at < to {
            let end = self.how.end(at).min(to);
            let cell = self.how.cell(at) as usize;
            strip.pieces(channel, first, bytes, at, end, &mut |_, piece| {
                let (Some(cell), Some(ends)) =
                    (self.ends.get_mut(cell), channel.number.ends(piece, step))
                else {
                    return;
                };
                let (low, high) = channel.ends(ends);
                // A cell can get its numbers in several parts.
                cell[0] = cell[0].min(low as f32);
                cell[1] = cell[1].max(high as f32);
            });
            at = end;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_cell_never_goes_over_the_end_of_a_block() {
        // 100 numbers in a block become a cell with 64 and one with 36.
        let how = How { per: 100, long: 64 };
        assert_eq!((how.each(), how.many(3)), (2, 6));
        let cells: Vec<u64> = [0, 63, 64, 99, 100, 164]
            .map(|number| how.cell(number))
            .to_vec();
        assert_eq!(cells, [0, 0, 1, 1, 2, 3]);
        assert_eq!((how.end(0), how.end(64), how.end(100)), (64, 100, 164));
        // Short blocks share one.
        let how = How { per: 3, long: 63 };
        assert_eq!((how.cell(62), how.cell(63), how.end(5)), (0, 1, 63));
        assert_eq!(how.many(22), 2);
    }
}
