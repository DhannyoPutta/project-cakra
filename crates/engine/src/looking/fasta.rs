//! FASTA: names, and the letters of each sequence, in lines of any length. Going through it once
//! gives where every 1,024th letter stands, so that any window needs only its own bytes, however
//! the lines are cut. If all sequences have the same length, they can stand below each other.

use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::letters::{
    MOST_SEQUENCES, Parts, Sought, cell_of, held, line_end, opposite, rounded, shown,
    start_of_cell, words,
};
use super::{Is, Look, No, Reader, Shape, is_text};
use crate::things::Thing;

pub(super) const READER: Reader = Reader {
    kind: "fasta",
    words: "DNA, RNA or proteins (FASTA)",
    shape: Shape::Letters,
    is,
    about: |_| Ok(json!({ "is": "sequences" })),
    read,
};

/// Names begin with `>`, and between them are only letters. A quote in a mail has words there.
fn is(thing: &Thing) -> Is {
    if !is_text(thing) || !thing.start.trim_ascii_start().starts_with(b">") {
        return Is::No;
    }
    if ["fa", "fasta", "fna", "faa", "ffn", "frn", "afa"].contains(&&thing.ending[..]) {
        return Is::Sure("its name says so, and it begins with a name after `>`");
    }
    let lines = thing.start.trim_ascii_start().split(|byte| *byte == b'\n');
    let is_letter = |one: &u8| CLASS[usize::from(*one)] != Class::Odd as u8 && *one != b' ';
    let (mut has_letters, mut is_sure) = (false, true);
    for line in lines {
        match line.strip_prefix(b">") {
            // A quote goes on with a space or with one more of them.
            Some(name) => is_sure &= !name.starts_with(b" ") && !name.starts_with(b">"),
            None => {
                is_sure &= line.iter().all(is_letter);
                has_letters |= !line.trim_ascii().is_empty();
            }
        }
    }
    match is_sure && has_letters {
        true => Is::Sure("a name after `>`, and then letters"),
        false => Is::Maybe,
    }
}

/// So many letters have one entry in the index, and are counted together.
const BLOCK: u64 = 1024;

/// So many letters are sent as letters.
const MOST_LETTERS: u64 = 20_000;

/// For more letters than this, the counts of the index are used.
const MOST_COUNTED: u64 = 1024 * 1024;

/// So many places of the same size are counted at most, and so many rows sent.
const MOST_PLACES: usize = 4000;
const MOST_ROWS: usize = 400;

/// So many names are sent.
const MOST_NAMES: usize = 1000;

/// So much memory the names take together, at most.
const MOST_NAME_BYTES: usize = 64 * 1024 * 1024;
const LONGEST_NAME: usize = 200;

/// The longest letters that somebody looks for.
const LONGEST_SOUGHT: usize = 1000;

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
    /// The letters of one sequence, or what they are made of in so many places of the same size.
    Span {
        of: usize,
        from: u64,
        to: u64,
        places: usize,
    },
    /// The same part of so many sequences that stand below each other.
    Rows {
        from: u64,
        to: u64,
        places: usize,
        first: usize,
        most: usize,
    },
    /// What all rows have at one place.
    Place { at: u64 },
    /// The next letters like these that begin there or later, or the last ones that begin before
    /// it. Also in the sequences after or before this one.
    Find {
        letters: String,
        of: usize,
        from: u64,
        #[serde(default)]
        back: bool,
    },
}

fn read(look: &Look<'_>) -> Result<Value, No> {
    let ask = look.asked()?;
    let all = look.kept("fasta", All::size, || {
        look.may_read(look.thing.bytes)?;
        All::of(look)
    })?;
    match ask {
        Ask::Sum => all.sum(look),
        Ask::Names { words, from } => all.named(look, &words.to_lowercase(), from),
        Ask::Span {
            of,
            from,
            to,
            places,
        } => {
            let (from, to) = within(from, to, all.one(look, of)?.long);
            all.span(look, of, from, to, places.clamp(1, MOST_PLACES))
        }
        Ask::Rows {
            from,
            to,
            places,
            first,
            most,
        } => {
            let columns = columns(look, &all)?;
            let (from, to) = within(from, to, all.one(look, 0)?.long);
            let rows = first.min(all.all.len())
                ..first.saturating_add(most.min(MOST_ROWS)).min(all.all.len());
            all.rows(look, &columns, from, to, places.clamp(1, MOST_PLACES), rows)
        }
        Ask::Place { at } => {
            let counts = columns(look, &all)?;
            let counts = counts
                .at(at)
                .ok_or_else(|| look.wrong("ends before that place"))?;
            let letters = (0..CLASSES).filter(|class| counts[*class] > 0);
            let letters = letters.map(|class| json!([char::from(letter_of(class)), counts[class]]));
            Ok(json!({ "letters": letters.collect::<Vec<_>>() }))
        }
        Ask::Find {
            letters,
            of,
            from,
            back,
        } => {
            let hit = all.find(look, letters.trim().as_bytes(), of, from, back)?;
            Ok(json!({ "hit": hit }))
        }
    }
}

fn within(from: u64, to: u64, long: u64) -> (u64, u64) {
    let from = from.min(long);
    (from, to.clamp(from, long))
}

/// What a letter can be.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Class {
    /// Between letters, such as at the end of a line.
    Space,
    /// C and G, and S for one of the two.
    Strong,
    A,
    T,
    U,
    /// Any letter of DNA: nobody knows which one.
    Any,
    /// Two or three can be meant, such as R for A or G. Proteins have them too.
    Some,
    /// Only proteins have it.
    Protein,
    /// A place that is left out so that the others stand below each other.
    Gap,
    Odd,
}

const KINDS: usize = 10;

const CLASS: [u8; 256] = {
    let mut all = [Class::Odd as u8; 256];
    let mut at = 0;
    while at < 256 {
        let letter = at as u8;
        all[at] = match letter.to_ascii_uppercase() {
            b' ' | b'\t' | b'\r' | b'\n' => Class::Space,
            b'C' | b'G' | b'S' => Class::Strong,
            b'A' => Class::A,
            b'T' => Class::T,
            b'U' => Class::U,
            b'N' => Class::Any,
            b'R' | b'Y' | b'K' | b'M' | b'W' | b'B' | b'D' | b'H' | b'V' => Class::Some,
            b'E' | b'F' | b'I' | b'J' | b'L' | b'O' | b'P' | b'Q' | b'X' | b'Z' | b'*' => {
                Class::Protein
            }
            b'-' | b'.' => Class::Gap,
            _ => Class::Odd,
        } as u8;
        at += 1;
    }
    all
};

/// Letters of proteins that avoid water, which mostly are inside of it or in a membrane.
fn avoids_water(letter: u8) -> bool {
    matches!(
        letter.to_ascii_uppercase(),
        b'A' | b'F' | b'I' | b'L' | b'M' | b'V' | b'W'
    )
}

/// So many letters one after the other.
#[derive(Debug, Clone, Copy)]
struct Block {
    /// Where the first one of them is in the file.
    at: u64,
    strong: u16,
    /// Those that are A, C, G, T or U.
    known: u16,
    /// Any letter, or one of some.
    unknown: u16,
}

#[derive(Debug, Clone, Copy)]
struct One {
    /// Where the line with its name begins.
    at: u64,
    long: u64,
    first_block: usize,
    /// Where its name ends in `names`. It begins where the one before ends.
    name_end: usize,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
enum Kind {
    Dna,
    Rna,
    Protein,
}

/// All of a file.
struct All {
    all: Vec<One>,
    names: Vec<u8>,
    blocks: Vec<Block>,
    counts: [u64; KINDS],
    kind: Kind,
    /// Where the first sign is that is no letter.
    odd_at: Option<u64>,
    has_more: bool,
}

/// Where in a line the counting is.
#[derive(Clone, Copy, PartialEq, Eq)]
enum In {
    Start,
    Name,
    Letters,
}

struct Counting {
    all: Vec<One>,
    names: Vec<u8>,
    blocks: Vec<Block>,
    counts: [u64; KINDS],
    /// What is in the last block.
    now: [u16; KINDS],
    now_many: u64,
    odd_at: Option<u64>,
    is_name_over: bool,
}

impl Counting {
    /// Letters without the end of a line, which begin there in the file.
    fn letters(&mut self, at: u64, letters: &[u8]) {
        for (i, letter) in letters.iter().enumerate() {
            let class = CLASS[usize::from(*letter)];
            if class == Class::Space as u8 {
                continue;
            }
            if self.now_many == BLOCK || self.now_many == 0 {
                self.close();
                let block = Block {
                    at: at + i as u64,
                    strong: 0,
                    known: 0,
                    unknown: 0,
                };
                self.blocks.push(block);
            }
            self.now[usize::from(class)] += 1;
            self.now_many += 1;
            if class == Class::Odd as u8 {
                self.odd_at.get_or_insert(at + i as u64);
            }
        }
    }

    /// Writes down what the last block has.
    fn close(&mut self) {
        if self.now_many == 0 {
            return;
        }
        let now = |class: Class| self.now[class as usize];
        if let Some(block) = self.blocks.last_mut() {
            block.strong = now(Class::Strong);
            block.known = now(Class::Strong) + now(Class::A) + now(Class::T) + now(Class::U);
            block.unknown = now(Class::Any) + now(Class::Some);
        }
        for (all, now) in self.counts.iter_mut().zip(self.now) {
            *all += u64::from(now);
        }
        if let Some(one) = self.all.last_mut() {
            one.long += self.now_many;
        }
        self.now = [0; KINDS];
        self.now_many = 0;
    }

    fn begin(&mut self, at: u64) {
        self.close();
        self.is_name_over = false;
        self.all.push(One {
            at,
            long: 0,
            first_block: self.blocks.len(),
            name_end: self.names.len(),
        });
    }

    /// A part of the line with the name. The name ends at the first space.
    fn name(&mut self, part: &[u8]) {
        let begin = match &self.all[..] {
            [.., before, _] => before.name_end,
            _ => 0,
        };
        let Some(one) = self.all.last_mut().filter(|_| !self.is_name_over) else {
            return;
        };
        let end = part.iter().position(u8::is_ascii_whitespace);
        let room = LONGEST_NAME.saturating_sub(one.name_end - begin);
        let name = &part[..end.unwrap_or(part.len())];
        self.names.extend(&name[..name.len().min(room)]);
        one.name_end = self.names.len();
        self.is_name_over = end.is_some();
    }
}

impl All {
    fn size(&self) -> usize {
        held(&self.all) + held(&self.names) + held(&self.blocks)
    }

    fn of(look: &Look<'_>) -> Result<Self, No> {
        let mut counting = Counting {
            all: Vec::new(),
            names: Vec::new(),
            blocks: Vec::new(),
            counts: [0; KINDS],
            now: [0; KINDS],
            now_many: 0,
            odd_at: None,
            is_name_over: false,
        };
        let (mut at, mut now, mut has_more) = (0, In::Start, false);
        look.each(0, &mut |piece| {
            let mut i = 0;
            while i < piece.len() {
                if now == In::Start {
                    if piece[i] == b'>' {
                        has_more = counting.all.len() >= MOST_SEQUENCES
                            || counting.names.len() >= MOST_NAME_BYTES;
                        if has_more {
                            return Ok(false);
                        }
                        counting.begin(at + i as u64);
                        now = In::Name;
                        i += 1;
                        continue;
                    }
                    now = In::Letters;
                }
                let end = line_end(&piece[i..]);
                let stop = end.map_or(piece.len(), |end| i + end);
                let part = &piece[i..stop];
                match now {
                    In::Name => counting.name(part),
                    _ if counting.all.is_empty() && !part.trim_ascii().is_empty() => {
                        return Err(look.wrong(
                            "has letters before the first name. A name stands in a line that begins with `>`",
                        ));
                    }
                    _ => counting.letters(at + i as u64, part),
                }
                if end.is_some() {
                    now = In::Start;
                }
                i = stop + 1;
            }
            at += piece.len() as u64;
            Ok(true)
        })?;
        counting.close();
        counting.all.shrink_to_fit();
        counting.names.shrink_to_fit();
        counting.blocks.shrink_to_fit();
        if counting.all.is_empty() {
            return Err(look
                .wrong("has no sequence. The name of one stands in a line that begins with `>`"));
        }
        Ok(Self {
            kind: kind_of(&counting.counts),
            all: counting.all,
            names: counting.names,
            blocks: counting.blocks,
            counts: counting.counts,
            odd_at: counting.odd_at,
            has_more,
        })
    }

    fn one(&self, look: &Look<'_>, of: usize) -> Result<One, No> {
        let one = self.all.get(of).copied();
        one.ok_or_else(|| look.wrong("has fewer sequences than that"))
    }

    fn name(&self, of: usize) -> &[u8] {
        let begin = of
            .checked_sub(1)
            .map_or(0, |before| self.all[before].name_end);
        &self.names[begin..self.all[of].name_end]
    }

    fn is_aligned(&self) -> bool {
        let long = self.all.first().map_or(0, |one| one.long);
        let is_same = self.all.iter().all(|one| one.long == long);
        is_same && long > 0 && long <= MOST_COLUMNS && self.all.len() > 1 && !self.has_more
    }

    fn sum(&self, look: &Look<'_>) -> Result<Value, No> {
        let count = |class: Class| self.counts[class as usize];
        let known = [Class::Strong, Class::A, Class::T, Class::U]
            .map(count)
            .iter()
            .sum::<u64>();
        let letters: u64 = self.all.iter().map(|one| one.long).sum();
        let mut trouble = Vec::new();
        if let Some(at) = self.odd_at {
            trouble.push(format!(
                "{} signs in it are no letters. The first one is byte {at}",
                count(Class::Odd)
            ));
        }
        if self.has_more {
            trouble.push(format!(
                "It has more sequences than can be shown. These are the first {}",
                self.all.len()
            ));
        }
        Ok(json!({
            "letters": self.kind,
            "many": self.all.len(),
            "all": letters,
            "longest": self.all.iter().map(|one| one.long).max(),
            "strong": (known > 0).then(|| rounded(count(Class::Strong) as f64 / known as f64)),
            "unknown": count(Class::Any) + count(Class::Some),
            "gaps": count(Class::Gap),
            "is_aligned": self.is_aligned(),
            "sequences": self.told(look, 0..self.all.len().min(MOST_NAMES))?,
            "trouble": trouble,
        }))
    }

    /// The name, the length, and what stands behind the name.
    fn told(&self, look: &Look<'_>, which: impl Iterator<Item = usize>) -> Result<Vec<Value>, No> {
        let (mut parts, mut line) = (Parts::of(look)?, Vec::new());
        let told = which.map(|of| {
            parts.read(self.all[of].at, 512, &mut line)?;
            let end = line.iter().position(|byte| *byte == b'\n');
            let line = &line[..end.unwrap_or(line.len())];
            let space = line.iter().position(u8::is_ascii_whitespace);
            let about = space.map_or(&[][..], |space| line[space..].trim_ascii());
            Ok(json!({
                "of": of, "name": words(self.name(of), LONGEST_NAME), "long": self.all[of].long,
                "about": words(about, 300),
            }))
        });
        told.collect()
    }

    fn named(&self, look: &Look<'_>, wanted: &str, from: usize) -> Result<Value, No> {
        let has = |of: &usize| {
            words(self.name(*of), LONGEST_NAME)
                .to_lowercase()
                .contains(wanted)
        };
        let hits: Vec<usize> = (0..self.all.len()).filter(has).collect();
        let shown = hits.iter().copied().skip(from).take(MOST_NAMES);
        Ok(json!({ "many": hits.len(), "sequences": self.told(look, shown)? }))
    }

    /// Goes through the letters of a part of one sequence.
    fn each_run(
        &self,
        parts: &mut Parts<'_>,
        of: usize,
        from: u64,
        to: u64,
        tell: &mut dyn FnMut(&[u8]) -> bool,
    ) -> Result<(), No> {
        const PIECE: u64 = 256 * 1024;
        let one = self.all[of];
        let (from, to) = within(from, to, one.long);
        if from == to {
            return Ok(());
        }
        let block = |index: u64| usize::try_from(index).map(|index| one.first_block + index);
        let next = self.all.get(of + 1).map(|next| (next.at, next.first_block));
        let (end, blocks) = next.unwrap_or((parts.bytes(), self.blocks.len()));
        // Lines can be cut anywhere, so where a letter is stands only in the index.
        let start = block(from / BLOCK).ok().and_then(|at| self.blocks.get(at));
        let stop = block(to.div_ceil(BLOCK)).ok().filter(|at| *at < blocks);
        let stop = stop
            .and_then(|at| self.blocks.get(at))
            .map_or(end, |block| block.at);
        let Some(mut at) = start.map(|block| block.at) else {
            return Ok(());
        };
        let (mut skip, mut left) = (from % BLOCK, to - from);
        let mut piece = Vec::new();
        while at < stop && left > 0 {
            parts.read(at, PIECE.min(stop - at), &mut piece)?;
            if piece.is_empty() {
                break;
            }
            at += piece.len() as u64;
            piece.retain(|byte| CLASS[usize::from(*byte)] != Class::Space as u8);
            let first = (piece.len() as u64).min(skip);
            skip -= first;
            let run = &piece[first as usize..];
            let run = &run[..(run.len() as u64).min(left) as usize];
            left -= run.len() as u64;
            if !run.is_empty() && !tell(run) {
                break;
            }
        }
        Ok(())
    }

    fn span(
        &self,
        look: &Look<'_>,
        of: usize,
        from: u64,
        to: u64,
        places: usize,
    ) -> Result<Value, No> {
        let (long, mut parts) = (to - from, Parts::of(look)?);
        if long <= MOST_LETTERS {
            let mut letters = Vec::new();
            self.each_run(&mut parts, of, from, to, &mut |run| {
                letters.extend(run);
                true
            })?;
            return Ok(json!({ "from": from, "to": to, "letters": shown(&letters) }));
        }
        let is_protein = self.kind == Kind::Protein;
        let mut cells = vec![Cell::default(); places];
        if long <= MOST_COUNTED || is_protein {
            look.may_read(long)?;
            let mut at = from;
            self.each_run(&mut parts, of, from, to, &mut |run| {
                for letter in run {
                    let class = CLASS[usize::from(*letter)];
                    let is_of = |all: &[Class]| all.iter().any(|one| *one as u8 == class);
                    let (part, known) = match is_protein {
                        true => (avoids_water(*letter), !is_of(&[Class::Gap, Class::Odd])),
                        false => (
                            is_of(&[Class::Strong]),
                            is_of(&[Class::Strong, Class::A, Class::T, Class::U]),
                        ),
                    };
                    let unknown = !is_protein && is_of(&[Class::Any, Class::Some]);
                    let cell = &mut cells[cell_of(at, from, long, places)];
                    cell.add(part.into(), known.into(), unknown.into(), 1);
                    at += 1;
                }
                true
            })?;
            cells.iter_mut().for_each(Cell::close);
        } else {
            let one = self.all[of];
            for (cell, counted) in cells.iter_mut().enumerate() {
                // The blocks that begin before the end of the cell and end after its start.
                let start = start_of_cell(cell, from, long, places) / BLOCK;
                let end = start_of_cell(cell + 1, from, long, places).div_ceil(BLOCK);
                for index in start..end.max(start + 1) {
                    let known = usize::try_from(index)
                        .ok()
                        .filter(|_| index * BLOCK < one.long);
                    let block = known.and_then(|index| self.blocks.get(one.first_block + index));
                    if let Some(block) = block {
                        let many = BLOCK.min(one.long - index * BLOCK);
                        counted.add(block.strong, block.known, block.unknown, many);
                        counted.close();
                    }
                }
            }
        }
        let list = |of: fn(&Cell) -> Option<f64>| -> Vec<Option<f64>> {
            cells.iter().map(|cell| of(cell).map(rounded)).collect()
        };
        Ok(json!({
            "from": from, "to": to, "places": places, "what": if is_protein { "water" } else { "strong" },
            // So many letters are counted together to find the lowest and the highest.
            "each": (long > MOST_COUNTED && !is_protein).then_some(BLOCK),
            "share": list(|cell| (cell.known > 0).then(|| cell.part as f64 / cell.known as f64)),
            "low": list(|cell| cell.lowest),
            "high": list(|cell| cell.highest),
            // One unknown letter in a place that stands for many still shows.
            "unknown": list(|cell| match cell.unknown {
                0 => Some(0.0),
                unknown => Some((unknown as f64 / cell.many as f64).max(0.001)),
            }),
        }))
    }

    fn rows(
        &self,
        look: &Look<'_>,
        columns: &Columns,
        from: u64,
        to: u64,
        places: usize,
        which: std::ops::Range<usize>,
    ) -> Result<Value, No> {
        let (long, mut parts, many) = (to - from, Parts::of(look)?, self.all.len());
        let mut rows = Vec::new();
        let is_near = long <= MOST_PLACES as u64;
        look.may_read(long.saturating_mul(which.len() as u64))?;
        for of in which {
            let mut at = from;
            if is_near {
                let mut letters = Vec::new();
                self.each_run(&mut parts, of, from, to, &mut |run| {
                    letters.extend(run);
                    true
                })?;
                rows.push(json!({ "of": of, "letters": shown(&letters) }));
                continue;
            }
            // How many letters each cell has, how many of them differ, and how many are left out.
            let mut cells = vec![(0_u32, 0_u32, 0_u32); places];
            self.each_run(&mut parts, of, from, to, &mut |run| {
                for letter in run {
                    let class = class_of(*letter);
                    let cell = &mut cells[cell_of(at, from, long, places)];
                    cell.0 += 1;
                    cell.1 += u32::from(columns.most(at) != Some(class));
                    cell.2 += u32::from(class == GAP);
                    at += 1;
                }
                true
            })?;
            let sign = |(all, differs, gaps): &(u32, u32, u32)| match *all > 0 && all == gaps {
                true => '-',
                // From 0 for none to 9 for all. One that differs is never lost.
                false => char::from(b'0' + (differs * 9).div_ceil((*all).max(1)).min(9) as u8),
            };
            rows.push(json!({ "of": of, "differs": cells.iter().map(sign).collect::<String>() }));
        }
        let share = |at: u64| {
            let counts = columns.at(at)?;
            let class = columns.most(at)?;
            Some(match class {
                GAP => 0.0,
                class => f64::from(counts[class]) / many as f64,
            })
        };
        if is_near {
            let most = |at| {
                columns
                    .most(at)
                    .map_or('?', |class| char::from(letter_of(class)))
            };
            return Ok(json!({
                "from": from, "to": to, "many": many, "rows": rows,
                "most": (from..to).map(most).collect::<String>(),
                "same": (from..to).map(|at| share(at).map(rounded)).collect::<Vec<_>>(),
            }));
        }
        let (mut same, mut low) = (Vec::new(), Vec::new());
        for cell in 0..places {
            let start = start_of_cell(cell, from, long, places);
            let end = start_of_cell(cell + 1, from, long, places).max(start + 1);
            let shares: Vec<f64> = (start..end).filter_map(share).collect();
            same.push(rounded(
                shares.iter().sum::<f64>() / shares.len().max(1) as f64,
            ));
            low.push(rounded(shares.iter().copied().fold(1.0, f64::min)));
        }
        Ok(json!({
            "from": from, "to": to, "many": many, "rows": rows, "places": places, "same": same, "low": low,
        }))
    }

    /// So much of the file a search reads at most, from a place on or back from there.
    fn reads(&self, look: &Look<'_>, of: usize, from: u64, back: bool) -> u64 {
        let one = self.all[of];
        let next = self.all.get(of + 1);
        let end = next.map_or(look.thing.bytes, |next| next.at);
        let at = match from < one.long {
            true => usize::try_from(from / BLOCK)
                .ok()
                .and_then(|block| self.blocks.get(one.first_block + block))
                .map_or(end, |block| block.at),
            false => end,
        };
        match back {
            true => at,
            false => look.thing.bytes.saturating_sub(at),
        }
    }

    fn find(
        &self,
        look: &Look<'_>,
        letters: &[u8],
        of: usize,
        from: u64,
        back: bool,
    ) -> Result<Value, No> {
        self.one(look, of)?;
        let letters = &letters[..letters.len().min(LONGEST_SOUGHT)];
        if letters.is_empty() {
            return Ok(Value::Null);
        }
        look.may_read(self.reads(look, of, from, back))?;
        let across: Vec<u8> = letters
            .iter()
            .rev()
            .map(|one| opposite(*one, false))
            .collect();
        // The same letters on both strands are one hit, and proteins have only one.
        let mut both = vec![(Sought::new(letters), false)];
        let across = Sought::new(&across);
        if self.kind != Kind::Protein && !across.is_like(&both[0].0) {
            both.push((across, true));
        }
        let mut parts = Parts::of(look)?;
        let which: Box<dyn Iterator<Item = usize>> = match back {
            true => Box::new((0..=of).rev()),
            false => Box::new(of..self.all.len()),
        };
        // Where the last letters are. Places that are left out can be between them.
        let mut last = vec![0_u64; letters.len()];
        for one in which {
            let begin = if one == of && !back { from } else { 0 };
            // A hit that begins before this place can end so many letters after it.
            let mut after = letters.len();
            both.iter_mut().for_each(|(sought, _)| sought.begins_anew());
            let (mut at, mut many, mut hit) = (begin, 0_usize, None);
            self.each_run(&mut parts, one, begin, u64::MAX, &mut |run| {
                for letter in run {
                    let place = at;
                    at += 1;
                    if CLASS[usize::from(*letter)] == Class::Gap as u8 {
                        continue;
                    }
                    if back && one == of && place >= from {
                        after -= 1;
                        if after == 0 {
                            return false;
                        }
                    }
                    last[many % letters.len()] = place;
                    many += 1;
                    for (sought, is_across) in &mut both {
                        if !sought.takes(*letter) {
                            continue;
                        }
                        let first = last[many % letters.len()];
                        if back && one == of && first >= from {
                            continue;
                        }
                        hit = Some((first, place + 1, *is_across));
                        if !back {
                            return false;
                        }
                    }
                }
                true
            })?;
            if let Some((from, to, is_across)) = hit {
                return Ok(json!({ "of": one, "from": from, "to": to, "is_across": is_across }));
            }
        }
        Ok(Value::Null)
    }
}

/// What is counted in one place from far away.
#[derive(Debug, Clone, Default)]
struct Cell {
    part: u64,
    known: u64,
    unknown: u64,
    many: u64,
    lowest: Option<f64>,
    highest: Option<f64>,
    /// What was added since the last `close`.
    open: (u64, u64),
}

impl Cell {
    fn add(&mut self, part: u16, known: u16, unknown: u16, many: u64) {
        let (part, known) = (u64::from(part), u64::from(known));
        self.part += part;
        self.known += known;
        self.unknown += u64::from(unknown);
        self.many += many;
        self.open.0 += part;
        self.open.1 += known;
    }

    /// What was added is one of those among which the lowest and the highest are.
    fn close(&mut self) {
        let (part, known) = std::mem::take(&mut self.open);
        if known > 0 {
            let share = part as f64 / known as f64;
            self.lowest = Some(self.lowest.map_or(share, |low| low.min(share)));
            self.highest = Some(self.highest.map_or(share, |high| high.max(share)));
        }
    }
}

fn kind_of(counts: &[u64; KINDS]) -> Kind {
    let count = |class: Class| counts[class as usize];
    let all: u64 = counts.iter().sum::<u64>() - count(Class::Gap) - count(Class::Odd);
    // A few strange letters in DNA are a mistake. In a protein, a third of them are its own.
    if count(Class::Protein) * 50 > all {
        return Kind::Protein;
    }
    match count(Class::U) > count(Class::T) {
        true => Kind::Rna,
        false => Kind::Dna,
    }
}

/// More places than this are not compared, because each one needs memory.
const MOST_COLUMNS: u64 = 500_000;

/// A to Z, a place that is left out, and anything else.
const CLASSES: usize = 28;
const GAP: usize = 26;

fn class_of(letter: u8) -> usize {
    match letter {
        b'a'..=b'z' => usize::from(letter - b'a'),
        b'A'..=b'Z' => usize::from(letter - b'A'),
        b'-' | b'.' => GAP,
        _ => GAP + 1,
    }
}

fn letter_of(class: usize) -> u8 {
    match class {
        GAP => b'-',
        0..GAP => b'A' + class as u8,
        _ => b'?',
    }
}

/// How often each letter stands at each place of sequences that stand below each other.
struct Columns(Vec<[u32; CLASSES]>);

fn columns(look: &Look<'_>, all: &All) -> Result<std::sync::Arc<Columns>, No> {
    if !all.is_aligned() {
        return Err(look.wrong(match all.all.first() {
            Some(one) if one.long > MOST_COLUMNS => "is too long to compare all of its sequences",
            _ => "has sequences of different lengths, so they cannot stand below each other",
        }));
    }
    let size = |columns: &Columns| held(&columns.0);
    look.kept("fasta columns", size, || {
        look.may_read(look.thing.bytes)?;
        let long = usize::try_from(all.all[0].long).unwrap_or(0);
        let mut counts = vec![[0; CLASSES]; long];
        let mut parts = Parts::of(look)?;
        for of in 0..all.all.len() {
            let mut at = 0;
            all.each_run(&mut parts, of, 0, u64::MAX, &mut |run| {
                for (counts, letter) in counts[at..].iter_mut().zip(run) {
                    counts[class_of(*letter)] += 1;
                }
                at = (at + run.len()).min(long);
                true
            })?;
        }
        Ok(Columns(counts))
    })
}

impl Columns {
    fn at(&self, place: u64) -> Option<&[u32; CLASSES]> {
        self.0.get(usize::try_from(place).ok()?)
    }

    /// What stands there most often.
    fn most(&self, place: u64) -> Option<usize> {
        let counts = self.at(place)?;
        (0..CLASSES).rev().max_by_key(|class| counts[*class])
    }
}

#[cfg(test)]
mod tests {
    use super::super::letters::testing::{made, survives, with_look};
    use super::super::testing::{ask, seen};
    use super::*;

    const SMALL: &[u8] =
        b">chr1 the first one\nACGTN\nacg\n\nTT\n>chr2\r\nGGGG\r\nCC\r\n>empty\n>last\nA";

    /// Sequences below each other. The third place differs in one, and one has no fourth.
    const ALIGNED: &[u8] = b">human\nMKVL\n>mouse\nMKIL\n>yeast\nMKV-\n>fly\nMKVL\n";

    fn letters(content: &[u8], of: usize, from: u64, to: u64) -> String {
        let got = json!({ "is": "span", "of": of, "from": from, "to": to, "places": 10 });
        let got = ask("a.fa", content, got).expect("letters");
        got["letters"].as_str().expect("letters").to_owned()
    }

    #[test]
    fn it_is_known_by_names_and_letters() {
        let is = |name: &str, content: &[u8]| seen(name, content)["kind"].clone();
        assert_eq!(seen("a.fa", SMALL)["shape"], "letters");
        assert_eq!(is("reads", b">a\nACGT"), "fasta");
        assert_eq!(is("mail.txt", b"> you said:\nGood morning, all\n"), "lines");
        for quote in [
            "> you said:\n> Good morning, all\n> 1 + 1 = 2\n",
            "> Yes\nNo\n",
            ">>> x = 1\n>>> print(x)\n",
            ">>> x\nx\n",
            "> only one quoted line, really.\n",
            ">one line",
            ">\n\n",
        ] {
            assert_eq!(is("mail.txt", quote.as_bytes()), "lines", "{quote}");
            let can = seen("mail.txt", quote.as_bytes())["can"].to_string();
            assert!(can.contains("fasta"), "somebody can still say so");
        }
        assert_eq!(is("a.fa", b"> chr1\nACGT\n"), "fasta", "its name says so");
        assert_eq!(is("a.fa", b">a\nAC\0GT"), "bytes");
        let long = [b">a\n".to_vec(), vec![b'A'; 9000]].concat();
        assert_eq!(is("long", &long), "fasta");
    }

    #[test]
    fn all_sequences_have_a_name_and_a_length() {
        let sum = ask("a.fa", SMALL, json!({ "is": "sum" })).expect("a sum");
        let list = sum["sequences"].as_array().expect("sequences");
        let list: Vec<(&str, u64, &str)> = (list.iter())
            .map(|one| {
                let word = |name: &str| one[name].as_str().expect("words");
                (
                    word("name"),
                    one["long"].as_u64().expect("long"),
                    word("about"),
                )
            })
            .collect();
        let right = [
            ("chr1", 10, "the first one"),
            ("chr2", 6, ""),
            ("empty", 0, ""),
            ("last", 1, ""),
        ];
        assert_eq!(list, right);
        assert_eq!(
            (&sum["letters"], &sum["unknown"], &sum["all"]),
            (&json!("dna"), &json!(1), &json!(17))
        );
        // 8 of 16 known letters are C or G.
        assert_eq!(sum["strong"], 0.625);
        assert_eq!(sum["is_aligned"], false);
        let named = ask("a.fa", SMALL, json!({ "is": "names", "words": "CHR" })).expect("names");
        assert_eq!(
            (&named["many"], &named["sequences"][1]["of"]),
            (&json!(2), &json!(1))
        );
    }

    #[test]
    fn dna_rna_and_proteins_are_told_apart() {
        let is = |letters: &str| {
            let content = format!(">a\n{letters}\n");
            ask("a", content.as_bytes(), json!({ "is": "sum" })).expect("a sum")["letters"].clone()
        };
        assert_eq!(is("ACGTTGCANNRY"), "dna");
        assert_eq!(is("ACGUUGCA"), "rna");
        assert_eq!(is("MKTAYIAKQRQISFVKSHFSRQ"), "protein");
    }

    #[test]
    fn a_window_has_the_right_letters_however_the_lines_are_cut() {
        assert_eq!(letters(SMALL, 0, 0, 99), "ACGTNacgTT");
        assert_eq!(letters(SMALL, 0, 4, 9), "NacgT");
        assert_eq!(letters(SMALL, 1, 3, 5), "GC");
        assert_eq!(letters(SMALL, 2, 0, 5), "");
        assert_eq!(letters(SMALL, 3, 0, 5), "A");
        // Lines of any length, longer than a block and longer than what is read at once.
        let all = made(700_000, 1, b"ACGT");
        for step in [1, 7, 60, 1023, 1024, 1025, 5000, 700_000] {
            let mut content = b">first\nACGT\n>a\n".to_vec();
            for (i, line) in all.chunks(step).enumerate() {
                content.extend(line);
                content.extend(if i % 3 == 0 { &b"\r\n"[..] } else { b"\n" });
            }
            content.extend(b">after\nTTTT\n");
            for (from, to) in [
                (0, 10),
                (1000, 1050),
                (1024, 2048),
                (699_990, 700_000),
                (300_001, 320_001),
            ] {
                let right = std::str::from_utf8(&all[from..to]).expect("text");
                assert_eq!(
                    letters(&content, 1, from as u64, to as u64),
                    right,
                    "{step} {from}"
                );
            }
            assert_eq!(letters(&content, 2, 0, 9), "TTTT");
        }
    }

    #[test]
    fn from_far_away_the_lowest_and_highest_share_of_g_and_c_stay() {
        // 2 million letters with one part of only G, and one of unknown letters.
        let mut all = made(2_000_000, 2, b"ACGT");
        all[1_024_000..1_026_048].fill(b'G');
        all[500_000..500_003].fill(b'N');
        let content = [b">a\n".to_vec(), all].concat();
        let far = json!({ "is": "span", "of": 0, "from": 0, "to": 2_000_000, "places": 100 });
        let far = ask("a", &content, far).expect("far");
        assert_eq!(
            (&far["each"], &far["what"]),
            (&json!(1024), &json!("strong"))
        );
        assert_eq!(far["high"][51], 1.0);
        let share = |name: &str, at: usize| far[name][at].as_f64().expect("a share");
        assert!((share("share", 10) - 0.5).abs() < 0.03 && share("low", 10) < share("high", 10));
        assert!(
            share("unknown", 25) > 0.0,
            "three letters among 20,000 still show"
        );
        assert_eq!(share("unknown", 26), 0.0);
        // Closer, each place has only its own letters.
        let near =
            json!({ "is": "span", "of": 0, "from": 1_024_000, "to": 1_054_000, "places": 30 });
        let near = ask("a", &content, near).expect("near");
        assert_eq!(
            (&near["share"][0], &near["each"]),
            (&json!(1.0), &Value::Null)
        );
    }

    #[test]
    fn sequences_of_the_same_length_stand_below_each_other() {
        let sum = ask("a", ALIGNED, json!({ "is": "sum" })).expect("a sum");
        assert_eq!(
            (&sum["is_aligned"], &sum["letters"]),
            (&json!(true), &json!("protein"))
        );
        let rows = json!({ "is": "rows", "from": 1, "to": 4, "places": 9, "first": 1, "most": 2 });
        let rows = ask("a", ALIGNED, rows).expect("rows");
        assert_eq!(
            rows["rows"],
            json!([{ "of": 1, "letters": "KIL" }, { "of": 2, "letters": "KV-" }])
        );
        assert_eq!(
            (&rows["most"], &rows["same"]),
            (&json!("KVL"), &json!([1.0, 0.75, 0.75]))
        );
        let place = ask("a", ALIGNED, json!({ "is": "place", "at": 2 })).expect("a place");
        assert_eq!(place["letters"], json!([["I", 1], ["V", 3]]));
        ask("a", ALIGNED, json!({ "is": "place", "at": 4 })).expect_err("there is no such place");
        let rows = json!({ "is": "rows", "from": 0, "to": 4, "places": 9, "first": 0, "most": 2 });
        let why = ask("a", SMALL, rows).expect_err("they are not the same");
        assert!(format!("{why:?}").contains("different lengths"), "{why:?}");
    }

    #[test]
    fn one_letter_that_differs_shows_from_far_away() {
        let same = made(30_000, 3, b"ACGT");
        let mut other = same.clone();
        other[12_345] = if other[12_345] == b'A' { b'C' } else { b'A' };
        other[20_000..21_000].fill(b'-');
        let content = [b">a\n", &same[..], b"\n>b\n", &same, b"\n>c\n", &other].concat();
        let rows =
            json!({ "is": "rows", "from": 0, "to": 30_000, "places": 100, "first": 0, "most": 9 });
        let rows = ask("a", &content, rows).expect("rows");
        assert_eq!(rows["rows"][0]["differs"], "0".repeat(100));
        let differs = rows["rows"][2]["differs"].as_str().expect("signs");
        assert_eq!((&differs[40..43], &differs[66..70]), ("010", "3---"));
        assert_eq!(
            (&rows["low"][41], &rows["low"][42]),
            (&json!(0.667), &json!(1.0))
        );
    }

    #[test]
    fn letters_are_found_on_both_strands_and_over_the_end_of_a_line() {
        let find = |letters: &str, of: usize, from: u64, back: bool| {
            let content = b">a\nAAGA\nTTTT\n>b\nCCAAA\nTCCC\n";
            let find =
                json!({ "is": "find", "letters": letters, "of": of, "from": from, "back": back });
            ask("a", content, find).expect("an answer")["hit"].clone()
        };
        let hit = |of: usize, from: u64, to: u64, is_across: bool| json!({ "of": of, "from": from, "to": to, "is_across": is_across });
        assert_eq!(find("gatt", 0, 0, false), hit(0, 2, 6, false));
        assert_eq!(find("GGGGG", 0, 3, false), Value::Null);
        assert_eq!(
            find("GATTT", 0, 3, false),
            hit(1, 2, 7, true),
            "AAATC on the other strand"
        );
        assert_eq!(find("GATTT", 1, 9, true), hit(1, 2, 7, true));
        assert_eq!(find("GATTT", 1, 2, true), hit(0, 2, 7, false));
        assert_eq!(find("", 0, 0, false), Value::Null);
        // The same letters on both strands are one hit, on this one.
        for (letters, from, back) in [("ACGU", 0, false), ("ACGU", 8, true), ("acgt", 8, true)] {
            let find =
                json!({ "is": "find", "letters": letters, "of": 0, "from": from, "back": back });
            let found = ask("a", b">a\nGGACGUGG\n", find).expect("an answer");
            assert_eq!(found["hit"], hit(0, 2, 6, false), "{letters} {back}");
        }
        // Places that are left out are not in the way.
        let gaps = json!({ "is": "find", "letters": "MKL", "of": 0, "from": 0 });
        let found = ask("a", b">a\nWWWWWW\n>b\nWM-KLF\n", gaps).expect("an answer")["hit"].clone();
        assert_eq!(found, hit(1, 1, 5, false));
        for (from, right) in [(2, hit(1, 1, 5, false)), (1, Value::Null)] {
            let back =
                json!({ "is": "find", "letters": "MKL", "of": 1, "from": from, "back": true });
            let found = ask("a", b">a\nWWWWWW\n>b\nWM-KLF\n", back).expect("an answer");
            assert_eq!(found["hit"], right, "before {from}");
        }
    }

    #[test]
    fn what_has_to_be_read_for_a_search_is_what_lies_in_its_way() {
        let long = "A".repeat(100_000);
        let content = format!(">a\n{long}\n>b\n{long}\n");
        with_look(content.as_bytes(), |look| {
            let all = All::of(look).expect("letters");
            let close = |many: u64, right: u64| many.abs_diff(right) <= 2 * BLOCK;
            let reads = |of, from, back| all.reads(look, of, from, back);
            assert!(close(reads(0, 0, false), 200_000));
            assert!(close(reads(0, 60_000, false), 140_000));
            assert!(close(reads(1, 90_000, false), 10_000));
            assert!(close(reads(0, 60_000, true), 60_000));
            assert!(close(reads(1, 90_000, true), 190_000));
            assert!(close(reads(1, u64::MAX, true), 200_000));
            assert!(close(reads(1, u64::MAX, false), 0));
        });
    }

    #[test]
    fn a_broken_file_says_what_is_wrong_or_shows_what_is_good() {
        let sum = ask("a.fa", b">a\nAC1GT\n", json!({ "is": "sum" })).expect("a sum");
        let trouble = sum["trouble"][0].as_str().expect("words");
        assert_eq!(
            trouble,
            "1 signs in it are no letters. The first one is byte 5"
        );
        let asks = [
            json!({ "is": "sum" }),
            json!({ "is": "names", "words": "c", "from": 1 }),
            json!({ "is": "span", "of": 1, "from": 2, "to": u64::MAX, "places": 5 }),
            json!({ "is": "span", "of": u64::MAX, "from": 2, "to": 1, "places": 0 }),
            json!({ "is": "rows", "from": 1, "to": u64::MAX, "places": 0, "first": 1, "most": u64::MAX }),
            json!({ "is": "place", "at": u64::MAX }),
            json!({ "is": "find", "letters": "GG", "of": 0, "from": 1 }),
            json!({ "is": "find", "letters": "GG", "of": 1, "from": u64::MAX, "back": true }),
        ];
        survives("a.fa", SMALL, &asks);
        survives("a.fa", ALIGNED, &asks);
    }
}
