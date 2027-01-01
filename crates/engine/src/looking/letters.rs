//! What the formats about DNA, RNA and proteins share. In all of them, a place on a sequence counts
//! from 0 and an end is the first place after it, whatever the file itself does. The app shows
//! places from 1.

use std::collections::HashMap;
use std::fs::File;
use std::hash::{BuildHasher, RandomState};
use std::io::{BufRead, Read, Seek, SeekFrom};

use super::{Look, No};

/// So much of a name is kept.
const LONGEST_NAME: usize = 200;

/// Nobody finds anything in a list of more sequences.
pub(super) const MOST_SEQUENCES: usize = 2_000_000;

/// One line of a file.
pub(super) struct Row<'a> {
    /// Where it begins.
    pub at: u64,
    /// Without its end. Of a very long one, only the start.
    pub text: &'a [u8],
    /// How long it is with its end.
    pub bytes: u64,
    pub is_cut: bool,
}

/// Goes through the lines from there on, where one begins. No line takes more than `most` bytes of
/// memory. `tell` says whether to go on.
pub(super) fn each_line(
    look: &Look<'_>,
    from: u64,
    most: usize,
    tell: &mut dyn FnMut(Row<'_>) -> Result<bool, No>,
) -> Result<(), No> {
    // The start of a line whose end is in the next piece.
    let mut open: Vec<u8> = Vec::new();
    let (mut at, mut long) = (from, 0_u64);
    let mut goes_on = true;
    look.each(from, &mut |piece| {
        let mut rest = piece;
        while let Some(end) = line_end(rest) {
            let bytes = long + end as u64 + 1;
            let is_cut = bytes - 1 > most as u64;
            let text = match long {
                0 => &rest[..end.min(most)],
                _ => {
                    keep(&mut open, &rest[..end], most);
                    &open[..]
                }
            };
            goes_on = tell(Row {
                at,
                text: without_end(text),
                bytes,
                is_cut,
            })?;
            if !goes_on {
                return Ok(false);
            }
            open.clear();
            at += bytes;
            long = 0;
            rest = &rest[end + 1..];
        }
        keep(&mut open, rest, most);
        long += rest.len() as u64;
        Ok(true)
    })?;
    if goes_on && long > 0 {
        tell(Row {
            at,
            text: without_end(&open),
            bytes: long,
            is_cut: long > most as u64,
        })?;
    }
    Ok(())
}

/// Where the first line ends. The library looks at many bytes at once for this.
pub(super) fn line_end(bytes: &[u8]) -> Option<usize> {
    let mut rest = bytes;
    let read = rest.skip_until(b'\n').ok()?;
    let end = read.checked_sub(1)?;
    (bytes.get(end) == Some(&b'\n')).then_some(end)
}

fn keep(open: &mut Vec<u8>, more: &[u8], most: usize) {
    let room = most.saturating_sub(open.len());
    open.extend(&more[..more.len().min(room)]);
}

pub(super) fn without_end(line: &[u8]) -> &[u8] {
    let line = line.strip_suffix(b"\n").unwrap_or(line);
    line.strip_suffix(b"\r").unwrap_or(line)
}

/// Reads parts of one file, and opens it only once.
pub(super) struct Parts<'a> {
    look: &'a Look<'a>,
    file: File,
}

impl<'a> Parts<'a> {
    pub fn of(look: &'a Look<'a>) -> Result<Self, No> {
        Ok(Self {
            look,
            file: look.thing.file()?,
        })
    }

    /// How large the file is.
    pub fn bytes(&self) -> u64 {
        self.look.thing.bytes
    }

    /// Up to so many bytes from there on, in place of what `into` had.
    pub fn read(&mut self, at: u64, bytes: u64, into: &mut Vec<u8>) -> Result<(), No> {
        self.look.go_on()?;
        into.clear();
        let read = self.file.seek(SeekFrom::Start(at));
        let read = read.and_then(|_| (&mut self.file).take(bytes).read_to_end(into));
        read.map_err(|error| No::Wrong(self.look.thing.trouble(&error)))?;
        Ok(())
    }
}

/// A number from 0 on, only digits.
pub(super) fn number(text: &[u8]) -> Option<u32> {
    if text.is_empty() {
        return None;
    }
    text.iter().try_fold(0_u32, |sum, digit| {
        let digit = digit.is_ascii_digit().then(|| u32::from(digit - b'0'))?;
        sum.checked_mul(10)?.checked_add(digit)
    })
}

/// Whether it is a number with a point or a minus, as a score can be.
pub(super) fn decimal(text: &[u8]) -> Option<f64> {
    let number: f64 = std::str::from_utf8(text).ok()?.parse().ok()?;
    number.is_finite().then_some(number)
}

pub(super) fn words(text: &[u8], most: usize) -> String {
    let mut words = String::from_utf8_lossy(&text[..text.len().min(most)]).into_owned();
    if text.len() > most {
        while words.ends_with('\u{fffd}') {
            words.pop();
        }
        words.push('…');
    }
    words
}

/// The names of the sequences in the order in which they come, each once.
#[derive(Debug, Default)]
pub(super) struct Names {
    /// All of them after each other, and where each one ends.
    letters: Vec<u8>,
    ends: Vec<u32>,
    /// Which one it is, by a number made from its name. Two names with the same number are rare, and
    /// then the second one has the next number.
    known: HashMap<u64, u32>,
    numbers: RandomState,
    /// The last one asked for. Mostly the next line is about the same.
    last: u32,
}

impl Names {
    /// Which one it is, and a new one if there was none. Nothing if there are too many.
    pub fn of(&mut self, name: &[u8]) -> Option<u32> {
        let name = &name[..name.len().min(LONGEST_NAME)];
        if self.get(self.last as usize) == Some(name) {
            return Some(self.last);
        }
        let mut number = self.numbers.hash_one(name);
        let known = loop {
            match self.known.get(&number) {
                Some(at) if self.get(*at as usize) != Some(name) => {
                    number = number.wrapping_add(1);
                }
                known => break known.copied(),
            }
        };
        let at = match known {
            Some(at) => at,
            None if self.len() >= MOST_SEQUENCES => return None,
            None => {
                let at = u32::try_from(self.len()).ok()?;
                let end = u32::try_from(self.letters.len() + name.len()).ok()?;
                self.letters.extend(name);
                self.ends.push(end);
                self.known.insert(number, at);
                at
            }
        };
        self.last = at;
        Some(at)
    }

    pub fn len(&self) -> usize {
        self.ends.len()
    }

    fn get(&self, at: usize) -> Option<&[u8]> {
        let end = *self.ends.get(at)? as usize;
        let start = at.checked_sub(1).map_or(0, |before| self.ends[before]) as usize;
        self.letters.get(start..end)
    }

    pub fn word(&self, at: usize) -> String {
        words(self.get(at).unwrap_or_default(), LONGEST_NAME)
    }

    /// Whether the one with this number has this name.
    pub fn is(&self, at: u32, name: &[u8]) -> bool {
        self.get(at as usize) == Some(&name[..name.len().min(LONGEST_NAME)])
    }

    /// No more of them come.
    pub fn close(&mut self) {
        self.letters.shrink_to_fit();
        self.ends.shrink_to_fit();
        self.known.shrink_to_fit();
    }

    pub fn bytes(&self) -> usize {
        // A table like this is never fuller than seven of eight, and needs a byte more for each.
        let places = (self.known.capacity() * 8 / 7).next_power_of_two();
        held(&self.letters) + held(&self.ends) + places * (size_of::<(u64, u32)>() + 1)
    }
}

/// How much memory a list takes, with the room that it has for more.
pub(super) fn held<T>(all: &Vec<T>) -> usize {
    all.capacity() * size_of::<T>()
}

/// What stands across from a letter on the other strand. A letter that is no base stays.
pub(super) fn opposite(letter: u8, is_rna: bool) -> u8 {
    let other = match letter.to_ascii_uppercase() {
        b'A' if is_rna => b'U',
        b'A' => b'T',
        b'T' | b'U' => b'A',
        b'C' => b'G',
        b'G' => b'C',
        b'R' => b'Y',
        b'Y' => b'R',
        b'K' => b'M',
        b'M' => b'K',
        b'B' => b'V',
        b'V' => b'B',
        b'D' => b'H',
        b'H' => b'D',
        _ => return letter,
    };
    match letter.is_ascii_lowercase() {
        true => other.to_ascii_lowercase(),
        false => other,
    }
}

/// Letters that somebody looks for, also over the end of a line or of what is read at once.
pub(super) struct Sought {
    /// In large letters, with T for U.
    letters: Vec<u8>,
    /// How much of the start is still right after a letter that is not.
    back: Vec<usize>,
    known: usize,
}

impl Sought {
    pub fn new(letters: &[u8]) -> Self {
        let letters: Vec<u8> = letters.iter().map(|letter| same(*letter)).collect();
        let mut back = vec![0; letters.len()];
        let mut known = 0;
        for at in 1..letters.len() {
            while known > 0 && letters[at] != letters[known] {
                known = back[known - 1];
            }
            known += usize::from(letters[at] == letters[known]);
            back[at] = known;
        }
        Self {
            letters,
            back,
            known: 0,
        }
    }

    /// The next letter of what is looked through. Says whether it is the last one of a hit.
    pub fn takes(&mut self, letter: u8) -> bool {
        let letter = same(letter);
        while self.known > 0 && self.letters.get(self.known) != Some(&letter) {
            self.known = self.back[self.known - 1];
        }
        self.known += usize::from(self.letters.get(self.known) == Some(&letter));
        self.known == self.letters.len() && !self.letters.is_empty()
    }

    /// Whether the two find the same.
    pub fn is_like(&self, other: &Self) -> bool {
        self.letters == other.letters
    }

    pub fn begins_anew(&mut self) {
        self.known = 0;
    }
}

fn same(letter: u8) -> u8 {
    match letter.to_ascii_uppercase() {
        b'U' => b'T',
        letter => letter,
    }
}

/// Only letters that can be sent and shown. Anything else is a `?`.
pub(super) fn shown(letters: &[u8]) -> String {
    let shown = |letter: &u8| match letter.is_ascii_graphic() {
        true => char::from(*letter),
        false => '?',
    };
    letters.iter().map(shown).collect()
}

/// With three digits after the point, which is enough for any picture.
pub(super) fn rounded(share: f64) -> f64 {
    (share * 1000.0).round() / 1000.0
}

/// The first of so many places of the same size in which something is, for a part of a sequence.
pub(super) fn cell_of(place: u64, from: u64, long: u64, cells: usize) -> usize {
    let cell = u128::from(place.saturating_sub(from)) * cells as u128 / u128::from(long.max(1));
    usize::try_from(cell)
        .map_or(cells, |cell| cell.min(cells))
        .min(cells.saturating_sub(1))
}

/// Where a cell begins. The one after the last one begins at the end.
pub(super) fn start_of_cell(cell: usize, from: u64, long: u64, cells: usize) -> u64 {
    let into = cell as u128 * u128::from(long) / cells.max(1) as u128;
    from + u64::try_from(into).unwrap_or(long).min(long)
}

#[cfg(test)]
pub(super) mod testing {
    use std::sync::atomic::AtomicBool;

    use serde_json::Value;

    use super::super::{Look, READERS, read};
    use crate::things::tests::folder;
    use crate::things::{Place, Thing};

    /// Letters by chance, the same ones each time.
    pub(crate) fn made(many: usize, seed: u64, letters: &[u8]) -> Vec<u8> {
        let mut state = seed.wrapping_mul(0x9e37_79b9_7f4a_7c15) | 1;
        let mut next = || {
            state ^= state << 13;
            state ^= state >> 7;
            state ^= state << 17;
            state
        };
        (0..many)
            .map(|_| letters[(next() >> 33) as usize % letters.len()])
            .collect()
    }

    /// Looks at a file with this content.
    pub(crate) fn with_look<T>(content: &[u8], tell: impl FnOnce(&Look<'_>) -> T) -> T {
        let folder = folder(&[("a", content)]);
        let thing = Thing::open(&Place::Folder(folder.path().to_owned()), Some("a"), "all");
        tell(&Look {
            thing: &thing.expect("a file"),
            ask: Value::Null,
            knows: false,
            stop: &AtomicBool::new(false),
        })
    }

    /// Asks all of this about the file, cut at every place, with bytes that are wrong, and about
    /// nothing but chance. Any answer is good, and only a panic is not.
    pub(crate) fn survives(name: &str, good: &[u8], asks: &[Value]) {
        let any: Vec<u8> = (0..=255).collect();
        let mut all: Vec<Vec<u8>> = (0..good.len()).map(|end| good[..end].to_vec()).collect();
        for seed in 1..150 {
            let mut wrong = good.to_vec();
            let (at, with) = (made(4, seed, &any), made(4, seed + 1000, &any));
            for (at, with) in at.chunks(2).zip(with) {
                let at = usize::from(at[0]) * 256 + usize::from(at[1]);
                wrong[at % good.len()] = with;
            }
            all.push(wrong);
            // Numbers that are far too large.
            let digits = |byte: &u8| {
                if seed % 3 == 0 && byte.is_ascii_digit() {
                    b'9'
                } else {
                    *byte
                }
            };
            all.push(
                good.iter()
                    .map(digits)
                    .chain(b"99999999".iter().copied())
                    .collect(),
            );
            all.push(made(400, seed, &any));
            all.push(made(400, seed, b"@>+ACGT\t\n\n09*="));
        }
        let kind = READERS
            .iter()
            .find(|one| name.ends_with(one.kind))
            .map(|one| one.kind);
        let kind = kind.unwrap_or("fasta");
        for content in all {
            let folder = folder(&[(name, &content)]);
            let place = Place::Folder(folder.path().to_owned());
            let thing = Thing::open(&place, Some(name), "all").expect("a file");
            for ask in asks {
                read(
                    &thing,
                    Some(kind),
                    ask.clone(),
                    false,
                    &AtomicBool::new(false),
                )
                .ok();
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn lines_of(content: &[u8], most: usize) -> Vec<(u64, String, u64, bool)> {
        let mut all = Vec::new();
        testing::with_look(content, |look| {
            each_line(look, 0, most, &mut |row| {
                all.push((row.at, words(row.text, 99), row.bytes, row.is_cut));
                Ok(true)
            })
        })
        .expect("lines");
        all
    }

    #[test]
    fn lines_come_with_their_places_and_a_long_one_is_cut() {
        let got = lines_of(b"one\r\n\ntwo and more\nend", 5);
        let of = |at, text: &str, bytes, is_cut| (at, text.to_owned(), bytes, is_cut);
        let right = [
            of(0, "one", 5, false),
            of(5, "", 1, false),
            of(6, "two a", 13, true),
            of(19, "end", 3, false),
        ];
        assert_eq!(got, right);
        // Longer than what is read at once.
        let mut long = vec![b'x'; 3 * 1024 * 1024];
        long.extend(b"\nend\n");
        let got = lines_of(&long, 50);
        assert_eq!(got.len(), 2);
        assert_eq!((got[0].2, got[0].3), (3 * 1024 * 1024 + 1, true));
        assert_eq!((got[1].0, &got[1].1[..]), (3 * 1024 * 1024 + 1, "end"));
    }

    #[test]
    fn a_number_is_only_digits_and_never_too_large() {
        assert_eq!(number(b"120"), Some(120));
        assert_eq!(number(b"4294967295"), Some(u32::MAX));
        for text in [
            &b""[..],
            b"+1",
            b"-1",
            b"1.0",
            b"4294967296",
            b"9999999999999999999999",
        ] {
            assert_eq!(number(text), None);
        }
        assert_eq!(decimal(b"1.5"), Some(1.5));
        assert_eq!(
            (decimal(b"nan"), decimal(b"inf"), decimal(b".")),
            (None, None, None)
        );
    }

    #[test]
    fn letters_are_found_also_where_they_overlap() {
        let mut sought = Sought::new(b"aata");
        let hits: Vec<usize> = (b"AAATAATAUAAUA".iter().enumerate())
            .filter(|(_, letter)| sought.takes(**letter))
            .map(|(at, _)| at)
            .collect();
        assert_eq!(hits, [4, 7, 12], "with U as T");
        assert!(!Sought::new(b"").takes(b'A'));
    }

    #[test]
    fn each_letter_has_another_one_across() {
        let across = |letters: &[u8], is_rna| -> Vec<u8> {
            (letters.iter().rev())
                .map(|one| opposite(*one, is_rna))
                .collect()
        };
        assert_eq!(across(b"GAATTC", false), b"GAATTC");
        assert_eq!(across(b"acgN-R", false), b"Y-Ncgt");
        assert_eq!(across(b"ACGU", true), b"ACGU");
    }

    #[test]
    fn names_are_kept_once() {
        let mut names = Names::default();
        let at: Vec<Option<u32>> = ["1", "1", "2", "1"]
            .iter()
            .map(|one| names.of(one.as_bytes()))
            .collect();
        assert_eq!(at, [Some(0), Some(0), Some(1), Some(0)]);
        assert_eq!(
            (names.len(), names.word(1), names.word(7)),
            (2, "2".into(), "".into())
        );
        assert!(names.is(1, b"2") && !names.is(0, b"2") && !names.is(2, b"2"));
        let long = [b'x'; LONGEST_NAME + 5];
        assert_eq!(names.of(&long), names.of(&long[..LONGEST_NAME]));
    }

    #[test]
    fn a_million_names_fit_into_the_memory() {
        let mut names = Names::default();
        let name = |i: u32| format!("contig_{i:07}");
        for i in 0..100_000 {
            assert_eq!(names.of(name(i).as_bytes()), Some(i));
        }
        let each = names.bytes() / 100_000;
        assert!((14..64).contains(&each), "{each} bytes for 14 letters");
        assert_eq!(names.of(name(77).as_bytes()), Some(77));
        assert_eq!(names.word(99_999), name(99_999));
    }

    #[test]
    fn cells_cover_all_of_a_part_without_a_gap() {
        for (from, long, cells) in [(0, 10, 3), (7, 100, 100), (5, 3, 10), (0, u64::MAX, 7)] {
            assert_eq!(start_of_cell(0, from, long, cells), from);
            for cell in 0..cells {
                let start = start_of_cell(cell, from, long.min(1 << 62), cells);
                let end = start_of_cell(cell + 1, from, long.min(1 << 62), cells);
                assert!(start <= end);
            }
        }
        assert_eq!((cell_of(9, 0, 10, 5), cell_of(99, 0, 10, 5)), (4, 4));
    }
}
