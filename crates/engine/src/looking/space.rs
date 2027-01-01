//! Points in space: atoms, points of a scan, and the corners of a shape with the faces between
//! them. The formats read them, and here is what all of them share: a part that is small enough to
//! draw, what is in it, and one point with what lies near it.
//!
//! Of very many points, only some are drawn. Space is cut into boxes until few enough have a point
//! in them, and each of those boxes keeps one. So a point far away from all others is never lost,
//! and every point has one that shows close to it. Faces go the same way: all corners in one box
//! become one corner, and a face stays as long as its corners lie in three boxes.

use std::collections::{HashMap, HashSet};
use std::ops::Range;
use std::sync::Arc;

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::{Look, No};

/// So many points are kept in the memory. Of a larger cloud, some stand for the others.
pub(super) const MOST_POINTS: usize = 4_000_000;

/// So many faces.
pub(super) const MOST_FACES: usize = 4_000_000;

/// No answer has more points or faces to draw.
const MOST_DRAWN: usize = 200_000;

pub(super) type Spot = [f64; 3];

/// Everything in a file that shows in space.
#[derive(Debug, Default)]
pub(super) struct Body {
    /// `atoms`, `points` or `corners`.
    pub what: &'static str,
    /// Of the places. Most formats do not say it.
    pub unit: Option<&'static str>,
    pub title: Option<String>,
    /// Places are counted from here, because short numbers are only exact near to nothing.
    pub origin: Spot,
    pub points: Vec<[f32; 3]>,
    /// None, or one for each point: red, green and blue.
    pub colours: Vec<[u8; 3]>,
    pub faces: Vec<[u32; 3]>,
    pub bonds: Vec<[u32; 2]>,
    /// In which ways its points, or its faces if there are some, can be put into groups.
    pub by: Vec<By>,
    /// The same thing several times, such as each moment of a movement. None if it is there once.
    pub models: Vec<Range<usize>>,
    /// None, or one for each point.
    pub atoms: Vec<Atom>,
    pub chains: Vec<Chain>,
    pub chain_names: Vec<String>,
    /// Who says which pieces are wound up or stretched out: the `file`, or they were `worked out`.
    pub folds: Option<&'static str>,
    /// Whether a program guessed where the atoms are, and nobody measured it.
    pub is_guessed: bool,
    /// How many points and faces the file has. It can be more than are kept.
    pub all: u64,
    pub all_faces: u64,
    pub trouble: Trouble,
    /// The numbers of points without a place. Faces name points by their number, so each of these
    /// still takes one, but no face may have it.
    pub blank: HashSet<u32>,
    /// Whether corners that lie close together were made one, because there are so many.
    pub is_coarse: bool,
}

/// What could not be read.
#[derive(Debug, Default, Serialize)]
pub(super) struct Trouble {
    /// So many lines or rows make no sense, and the first of them, counted from 1.
    pub lost: u64,
    pub first: Option<u64>,
    /// How many the file says it has, if it ends before them.
    pub promised: Option<u64>,
    /// Whether what comes after the last one that is kept was not read.
    pub is_cut: bool,
    /// Whether there were too many faces, so that only the corners show.
    pub has_no_faces: bool,
    /// So many atoms stand in a second place too, and only the first one shows.
    pub again: u64,
    /// Whether the chains have more parts than are told.
    pub has_short_chains: bool,
    /// So many bytes come behind the last thing that the file says it has, and belong to nothing.
    pub behind: u64,
}

impl Trouble {
    pub fn lose(&mut self, line: u64) {
        self.lost += 1;
        self.first.get_or_insert(line);
    }
}

/// One way to put them into groups.
#[derive(Debug)]
pub(super) struct By {
    pub name: &'static str,
    pub groups: Vec<String>,
    /// The group of each.
    pub of: Vec<u16>,
}

impl By {
    pub fn new(name: &'static str) -> Self {
        Self {
            name,
            groups: Vec::new(),
            of: Vec::new(),
        }
    }

    /// The number of a group. There cannot be more than a short number has, so the last one takes
    /// all others.
    pub fn group(&mut self, name: &str) -> u16 {
        const MOST: usize = 2000;
        // The same one mostly comes again and again.
        let last = self.of.last().map(|last| usize::from(*last));
        if let Some(last) = last.filter(|last| self.groups[*last] == name) {
            return last as u16;
        }
        let found = self.groups.iter().position(|one| one == name);
        let found = found.unwrap_or_else(|| {
            if self.groups.len() < MOST {
                let is_last = self.groups.len() == MOST - 1;
                self.groups
                    .push(if is_last { "all others" } else { name }.to_owned());
            }
            self.groups.len() - 1
        });
        found as u16
    }

    /// Takes the groups away that nothing is in any more.
    pub fn tidy(&mut self) {
        let mut many = vec![0u64; self.groups.len()];
        self.of.iter().for_each(|of| many[usize::from(*of)] += 1);
        let mut next = 0;
        let to: Vec<u16> = many
            .iter()
            .map(|many| {
                next += u16::from(*many > 0);
                next.saturating_sub(1)
            })
            .collect();
        self.of.iter_mut().for_each(|of| *of = to[usize::from(*of)]);
        let mut many = many.iter();
        self.groups
            .retain(|_| many.next().is_some_and(|many| *many > 0));
    }
}

/// Longer names are in no file of this kind.
pub(super) type Name = [u8; 6];
pub(super) type Residue = [u8; 5];

/// What a file says about an atom.
#[derive(Debug, Clone, Copy, Default, PartialEq)]
pub(super) struct Atom {
    pub name: Name,
    pub element: [u8; 2],
    /// Of which part of a chain, such as `HIS`, and its number there.
    pub residue: Residue,
    pub number: i32,
    /// A letter behind the number, if a part was put between two others. Else it is a space or 0.
    pub letter: u8,
    /// Counted from 1, as in `Body::chain_names`. 0 is none.
    pub chain: u16,
    /// The number of 0 to 100 that says how sure a guess is, or how much an atom moves.
    pub measure: f32,
}

/// The parts of a chain in their order.
#[derive(Debug, Default)]
pub(super) struct Chain {
    pub name: String,
    /// One letter for each part, its number, the average measure, and the atom in its middle.
    pub letters: String,
    pub numbers: Vec<i32>,
    pub measures: Vec<f32>,
    pub first: Vec<u32>,
    /// To which side each part points, and for DNA how far it goes.
    pub sides: Vec<[f32; 3]>,
}

impl Atom {
    /// Whether two atoms, one behind the other, are in the same part of a chain.
    pub fn is_beside(&self, other: &Self) -> bool {
        let part = |one: &Self| (one.chain, one.number, one.letter, one.residue);
        part(self) == part(other)
    }

    /// What the file calls its part of the chain, such as `HIS 82A`.
    fn part(&self) -> String {
        let (residue, letter) = (short(&self.residue), short(&[self.letter]));
        format!("{residue} {}{letter}", self.number)
    }
}

/// Takes points in, one after the other.
#[derive(Default)]
pub(super) struct Gather {
    pub body: Body,
    pub(super) has_origin: bool,
    /// Whether some may stand for others once there are too many. Not if something counts on
    /// their numbers.
    pub may_thin: bool,
    pub hues: Hues,
}

/// Colours as numbers of which a file does not say how far they go. Only all of them together tell
/// that, so they wait here until the last one is read.
#[derive(Default)]
pub(super) struct Hues {
    /// None, or one for each point. A point without a colour has no numbers.
    all: Vec<[f32; 3]>,
    high: f32,
    /// Whether the file writes them with digits behind the point, so that 1 can be all of a colour.
    pub may_be_shares: bool,
    /// Whether one of them is less than nothing, or more than any colour can be.
    pub is_beyond: bool,
    /// Whether one of those above 1 is no whole number.
    pub is_measured: bool,
    /// Whether one of them is not about as long as 1. What says where a surface looks always is.
    pub is_no_look: bool,
}

impl Hues {
    fn add(&mut self, points: usize, colour: Option<[f64; 3]>) {
        let colour = colour.filter(|own| own.iter().all(|one| one.is_finite()));
        if self.all.is_empty() && colour.is_none() {
            return;
        }
        // Those before it had none.
        self.all.resize(points, [f32::NAN; 3]);
        let Some(colour) = colour else {
            return;
        };
        for one in colour {
            self.high = self.high.max(one as f32);
            self.is_beyond |= !(0.0..=65535.0).contains(&one);
            self.is_measured |= one > 1.0 && one.fract() != 0.0;
        }
        let long: f64 = colour.iter().map(|one| one * one).sum();
        self.is_no_look |= (long.sqrt() - 1.0).abs() > 0.02;
        if let Some(last) = self.all.last_mut() {
            *last = colour.map(|one| one as f32);
        }
    }

    pub fn goes_beyond(&self, most: f32) -> bool {
        self.is_beyond || self.high > most
    }

    /// As bytes, in the one scale that fits all of them: up to 1, to 255, or to all that two bytes
    /// can say. White stands for none.
    fn done(self) -> Vec<[u8; 3]> {
        let most = match self.high {
            ..=1.0 if self.may_be_shares => 1.0,
            ..=255.0 => 255.0,
            _ => 65535.0,
        };
        let one = |own: &f32| match own.is_nan() {
            true => 255,
            false => (own / most * 255.0).round().clamp(0.0, 255.0) as u8,
        };
        let all = self.all.iter();
        all.map(|own| [one(&own[0]), one(&own[1]), one(&own[2])])
            .collect()
    }
}

impl Gather {
    /// Gives the number of the point, or nothing if there is no more room.
    pub fn add(&mut self, at: Spot, colour: Option<[u8; 3]>) -> Option<u32> {
        let body = &mut self.body;
        if !self.has_origin {
            self.has_origin = true;
            body.origin = at;
        }
        if body.points.len() >= MOST_POINTS * if self.may_thin { 2 } else { 1 } {
            if !self.may_thin {
                body.trouble.is_cut = true;
                return None;
            }
            self.thin();
        }
        let body = &mut self.body;
        // Nobody means a number that is longer than that, and no sum of these is without end.
        let near = |way: usize| (at[way] - body.origin[way]).clamp(-1e30, 1e30) as f32;
        body.points.push([near(0), near(1), near(2)]);
        if let Some(colour) = colour {
            // Those before it had none.
            body.colours.resize(body.points.len() - 1, [255; 3]);
            body.colours.push(colour);
        } else if !body.colours.is_empty() {
            body.colours.push([255; 3]);
        }
        body.all += 1;
        Some(body.points.len() as u32 - 1)
    }

    /// The same for a colour of which the file does not say how far it goes.
    pub fn add_hue(&mut self, at: Spot, colour: Option<[f64; 3]>) -> Option<u32> {
        let own = self.add(at, None)?;
        self.hues.add(self.body.points.len(), colour);
        Some(own)
    }

    fn thin(&mut self) {
        let body = &mut self.body;
        let hues = &mut self.hues.all;
        // The last point can still have to get its own.
        if !hues.is_empty() {
            hues.resize(body.points.len(), [f32::NAN; 3]);
        }
        let all: Vec<u32> = (0..body.points.len() as u32).collect();
        let kept = thinned(&body.points, &all, MOST_POINTS);
        // Each one goes to a place at or before its own.
        for (to, from) in kept.iter().enumerate() {
            body.points[to] = body.points[*from as usize];
            if let Some(colour) = body.colours.get(*from as usize).copied() {
                body.colours[to] = colour;
            }
            if let Some(hue) = hues.get(*from as usize).copied() {
                hues[to] = hue;
            }
        }
        hues.truncate(kept.len());
        body.points.truncate(kept.len());
        body.colours.truncate(kept.len());
    }

    pub fn done(mut self) -> Body {
        if self.body.points.len() > MOST_POINTS {
            self.thin();
        }
        if !self.hues.all.is_empty() {
            // Blank points at the end have none yet.
            self.hues.all.resize(self.body.points.len(), [f32::NAN; 3]);
            self.body.colours = self.hues.done();
        }
        self.body.points.shrink_to_fit();
        self.body
    }

    /// A point whose place nobody can read, and that only keeps the numbers of the others right.
    pub fn blank(&mut self) {
        let body = &mut self.body;
        if self.may_thin || body.points.len() >= MOST_POINTS {
            return;
        }
        body.blank.insert(body.points.len() as u32);
        // That is the first good one.
        body.points.push([0.0; 3]);
        if !body.colours.is_empty() {
            body.colours.push([255; 3]);
        }
    }

    /// There are too many faces to keep, so only the points stay.
    pub fn without_faces(&mut self) {
        self.body.faces = Vec::new();
        self.body.drop_blank();
        self.may_thin = true;
        self.body.trouble.has_no_faces = true;
    }
}

/// What is done with a line and its number. Gives whether to go on.
type Tell<'a> = &'a mut dyn FnMut(u64, &[u8]) -> Result<bool, No>;

/// Goes through the lines of a file, with the number of each, counted from 1. `tell` says whether
/// to go on. Of a very long line, only the start comes.
pub(super) fn lines(look: &Look<'_>, tell: Tell<'_>) -> Result<(), No> {
    const LONGEST: usize = 64 * 1024;
    let mut open: Vec<u8> = Vec::new();
    let (mut count, mut goes_on) = (0, true);
    look.each(0, &mut |piece| {
        let mut rest = piece;
        while let Some(end) = rest.iter().position(|byte| *byte == b'\n') {
            count += 1;
            goes_on = match open.is_empty() {
                true => tell(count, &rest[..end])?,
                false => {
                    let room = LONGEST.saturating_sub(open.len());
                    open.extend(&rest[..end.min(room)]);
                    let goes_on = tell(count, &open)?;
                    open.clear();
                    goes_on
                }
            };
            if !goes_on {
                return Ok(false);
            }
            rest = &rest[end + 1..];
        }
        let room = LONGEST.saturating_sub(open.len());
        open.extend(&rest[..rest.len().min(room)]);
        Ok(true)
    })?;
    if goes_on && !open.is_empty() {
        tell(count + 1, &open)?;
    }
    Ok(())
}

/// A number as people write it, if it is one.
pub(super) fn number(word: &[u8]) -> Option<f64> {
    let word = std::str::from_utf8(word).ok()?.trim();
    word.parse().ok().filter(|one: &f64| one.is_finite())
}

/// The first three of some words, as a place.
pub(super) fn spot<'a>(words: &mut impl Iterator<Item = &'a [u8]>) -> Option<Spot> {
    let mut next = || number(words.next()?);
    Some([next()?, next()?, next()?])
}

pub(super) fn words(line: &[u8]) -> impl Iterator<Item = &[u8]> {
    let is_between = |byte: &u8| byte.is_ascii_whitespace() || matches!(byte, b',' | b';');
    line.split(is_between).filter(|word| !word.is_empty())
}

/// Space cut into boxes, two million in each direction. The number of a box has the boxes of the
/// next larger size in front, so neighbours have numbers close to each other.
struct Boxes {
    low: [f32; 3],
    each: f64,
}

const DEEP: u32 = 21;

impl Boxes {
    fn around(points: impl Iterator<Item = [f32; 3]>) -> Self {
        let (low, high) = ends(points);
        let long = (0..3).map(|way| f64::from(high[way]) - f64::from(low[way]));
        let long = long.fold(0.0, f64::max);
        Self {
            low,
            each: long / f64::from((1u32 << DEEP) - 1),
        }
    }

    fn of(&self, point: [f32; 3]) -> u64 {
        let mut all = 0;
        for way in 0..3 {
            let far = f64::from(point[way]) - f64::from(self.low[way]);
            let at = if self.each > 0.0 {
                (far / self.each) as u64
            } else {
                0
            };
            all |= apart(at.min((1 << DEEP) - 1)) << way;
        }
        all
    }
}

/// Puts two empty places between the digits of a number, for those of the other two directions.
fn apart(mut one: u64) -> u64 {
    for (by, keep) in [
        (32, 0x001f_0000_0000_ffff),
        (16, 0x001f_0000_ff00_00ff),
        (8, 0x100f_00f0_0f00_f00f),
        (4, 0x10c3_0c30_c30c_30c3),
        (2, 0x1249_2492_4924_9249),
    ] {
        one = (one | one << by) & keep;
    }
    one
}

/// The largest size at which two boxes are still not the same one. 0 is the smallest.
fn parted(one: u64, other: u64) -> Option<u32> {
    let both = one ^ other;
    (both != 0).then(|| both.ilog2() / 3)
}

/// Not too small a box: up to `most` of them are left. `parted` has for each one the size up to
/// which it stands by itself, and `always` stands at any size.
fn size_for(parted: impl Iterator<Item = u32>, always: usize, most: usize) -> u32 {
    let mut many = [0usize; DEEP as usize + 1];
    parted.for_each(|size| many[size as usize] += 1);
    let mut left = always;
    let mut size = DEEP + 1;
    while size > 0 && left + many[size as usize - 1] <= most {
        size -= 1;
        left += many[size as usize];
    }
    size
}

pub(super) fn ends(points: impl Iterator<Item = [f32; 3]>) -> ([f32; 3], [f32; 3]) {
    let (mut low, mut high) = ([f32::INFINITY; 3], [f32::NEG_INFINITY; 3]);
    for point in points {
        for way in 0..3 {
            low[way] = low[way].min(point[way]);
            high[way] = high[way].max(point[way]);
        }
    }
    match low[0] <= high[0] {
        true => (low, high),
        false => ([0.0; 3], [0.0; 3]),
    }
}

/// For each of some corners, the first of them that is the same one.
///
/// Two corners are the same if they differ by less than a millionth of how large all of it is, in
/// each direction. Programs calculate the end of a circle as `sin(2π)`, which is not quite the 0 that
/// it began with, and nobody can print or see such a gap. Any larger gap is a real hole.
fn same_corners(points: &[[f32; 3]], some: &[u32]) -> Vec<u32> {
    const SHARE: f64 = 1e-6;
    let (low, high) = ends(points.iter().copied());
    let long = (0..3).map(|way| f64::from(high[way]) - f64::from(low[way]));
    let near = long.fold(0.0, f64::max) * SHARE;
    if near <= 0.0 {
        return some.to_vec();
    }
    // Space is cut into boxes, and a corner at the side of one is looked for in the next one too.
    let each = near * 8.0;
    let mut boxes: HashMap<[u32; 3], usize> = HashMap::new();
    // Of two corners in one box, the later one knows the earlier one.
    let mut before: Vec<Option<usize>> = Vec::with_capacity(some.len());
    let mut same = Vec::with_capacity(some.len());
    for (count, one) in some.iter().enumerate() {
        let at = points[*one as usize];
        let box_at = |way: usize, more: f64| {
            ((f64::from(at[way]) - f64::from(low[way]) + near + more) / each) as u32
        };
        let is_same = |other: &usize| {
            let other = points[some[*other] as usize];
            (0..3).all(|way| (f64::from(at[way]) - f64::from(other[way])).abs() < near)
        };
        let next = |way: usize| box_at(way, -near)..=box_at(way, near);
        let found = next(0)
            .flat_map(|x| next(1).flat_map(move |y| next(2).map(move |z| [x, y, z])))
            .find_map(|own| {
                let first = boxes.get(&own).copied();
                std::iter::successors(first, |one| before[*one]).find(is_same)
            });
        same.push(found.map_or(*one, |found| some[found]));
        before.push(match found {
            Some(_) => None,
            None => boxes.insert([0, 1, 2].map(|way| box_at(way, 0.0)), count),
        });
    }
    same
}

/// For each point the one that it is the same as, if it is a corner of one of these edges. Any other
/// point stays itself.
fn same_ends(points: &[[f32; 3]], edges: &[[u32; 2]]) -> Vec<u32> {
    let mut is_end = vec![false; points.len()];
    for end in edges.iter().flatten() {
        is_end[*end as usize] = true;
    }
    let mut same: Vec<u32> = (0..points.len() as u32).collect();
    let ends: Vec<u32> = same
        .iter()
        .copied()
        .filter(|one| is_end[*one as usize])
        .collect();
    for (end, first) in ends.iter().zip(same_corners(points, &ends)) {
        same[*end as usize] = first;
    }
    same
}

/// An edge as one number, in which the last digit says which way it goes. No point has a number
/// with more than 31 digits, because `MOST_POINTS` has fewer.
fn as_edge(one: u32, other: u32) -> u64 {
    u64::from(one.min(other)) << 32 | u64::from(one.max(other)) << 1 | u64::from(one > other)
}

/// Those that are there only once, as they go. In the middle of a closed shape, each belongs to two
/// faces. Also says whether all others go one way as often as the other way.
fn alone(mut edges: Vec<u64>) -> (Vec<[u32; 2]>, bool) {
    edges.sort_unstable();
    let (mut alone, mut is_well) = (Vec::new(), true);
    for same in edges.chunk_by(|one, other| one >> 1 == other >> 1) {
        let back = same.iter().filter(|one| *one & 1 == 1).count();
        if let [one] = same {
            let (first, second) = ((one >> 32) as u32, (*one as u32) >> 1);
            alone.push(if back == 1 {
                [second, first]
            } else {
                [first, second]
            });
        } else {
            is_well &= back * 2 == same.len();
        }
    }
    (alone, is_well)
}

/// At most so many of these points, so that each of the others has one of them near, and those at
/// the ends in each direction are there. In the order in which they stand in the file.
fn thinned(points: &[[f32; 3]], some: &[u32], most: usize) -> Vec<u32> {
    if some.len() <= most {
        return some.to_vec();
    }
    let at = |one: u32| points[one as usize];
    let boxes = Boxes::around(some.iter().map(|one| at(*one)));
    let mut order: Vec<(u64, u32)> = some.iter().map(|one| (boxes.of(at(*one)), *one)).collect();
    order.sort_unstable();
    let mut kept: Vec<u32> = Vec::with_capacity(most);
    for way in 0..3 {
        let by = |one: &&u32, other: &&u32| at(**one)[way].total_cmp(&at(**other)[way]);
        kept.extend(some.iter().min_by(by));
        kept.extend(some.iter().max_by(by));
    }
    let parts = || order.windows(2).map(|two| parted(two[0].0, two[1].0));
    let room = most.saturating_sub(kept.len());
    let size = size_for(parts().flatten(), 1, room);
    // The first of each box, and of the next smaller ones as many as there is still room for.
    let first = |part: &Option<u32>| part.is_some_and(|part| part >= size);
    let left = room.saturating_sub(1 + parts().filter(first).count());
    let is_next = |part: &Option<u32>| match size {
        0 => part.is_none(),
        size => *part == Some(size - 1),
    };
    let next = parts().filter(is_next).count().max(1);
    kept.extend(order.first().map(|(_, one)| *one));
    let mut count = 0;
    for (part, (_, one)) in parts().zip(&order[1..]) {
        if first(&part) {
            kept.push(*one);
        } else if is_next(&part) {
            // Evenly spread over all of them.
            if (count + 1) * left / next > count * left / next {
                kept.push(*one);
            }
            count += 1;
        }
    }
    kept.sort_unstable();
    kept.dedup();
    kept
}

/// Faces with fewer corners, and which corners have no face any more because all of it was smaller
/// than a box.
struct Fewer {
    /// Each with the place of the face that it comes from.
    faces: Vec<([u32; 3], u32)>,
    alone: Vec<u32>,
}

fn central(points: &[[f32; 3]], some: &[(u64, u32)]) -> u32 {
    let at = |one: &(u64, u32)| points[one.1 as usize];
    let sum = some.iter().map(at).fold([0f64; 3], |sum, one| {
        [0, 1, 2].map(|way| sum[way] + f64::from(one[way]))
    });
    let middle = sum.map(|one| (one / some.len() as f64) as f32);
    let far = |one: &(u64, u32)| away(at(one), middle);
    let nearest = some
        .iter()
        .min_by(|one, other| far(one).total_cmp(&far(other)));
    nearest.map_or(0, |one| one.1)
}

fn fewer(points: &[[f32; 3]], faces: &[[u32; 3]], some: &[u32], most: usize) -> Fewer {
    let face = |one: &u32| faces[*one as usize];
    if some.len() <= most {
        return Fewer {
            faces: some.iter().map(|one| (face(one), *one)).collect(),
            alone: Vec::new(),
        };
    }
    let mut corners: Vec<u32> = some.iter().flat_map(face).collect();
    corners.sort_unstable();
    corners.dedup();
    let boxes = Boxes::around(corners.iter().map(|one| points[*one as usize]));
    let of = |corner: u32| boxes.of(points[corner as usize]);
    // Up to which size the three corners lie in three boxes.
    let stands = |face: [u32; 3]| {
        let [a, b, c] = face.map(of);
        Some(parted(a, b)?.min(parted(b, c)?).min(parted(a, c)?))
    };
    let size = size_for(some.iter().filter_map(|one| stands(face(one))), 0, most);
    let mut order: Vec<(u64, u32)> = corners
        .iter()
        .map(|one| (of(*one).checked_shr(3 * size).unwrap_or(0), *one))
        .collect();
    order.sort_unstable();
    // The one nearest to the middle of its box, so that the edge of a shape stays as straight as
    // it can be.
    let order: Vec<(u64, u32)> = order
        .chunk_by(|one, other| one.0 == other.0)
        .map(|own| (own[0].0, central(points, own)))
        .collect();
    let place = |corner: u32| {
        let own = of(corner).checked_shr(3 * size).unwrap_or(0);
        order.binary_search_by_key(&own, |one| one.0).unwrap_or(0)
    };
    let mut has_face = vec![false; order.len()];
    let mut known = HashSet::new();
    let mut left = Vec::new();
    for one in some {
        let corners = face(one).map(place);
        let [a, b, c] = corners;
        if a == b || b == c || a == c {
            continue;
        }
        let mut sorted = corners;
        sorted.sort_unstable();
        if known.insert(sorted) {
            corners.iter().for_each(|one| has_face[*one] = true);
            left.push((corners.map(|one| order[one].1), *one));
        }
    }
    let alone = order.iter().zip(&has_face).filter(|(_, has)| !**has);
    Fewer {
        faces: left,
        alone: alone.map(|((_, one), _)| *one).collect(),
    }
}

/// What the app can ask. Points are named by their number, counted from 0.
#[derive(Deserialize)]
#[serde(tag = "is", rename_all = "snake_case", deny_unknown_fields)]
enum Ask {
    /// How many there are, how large it is, and which groups it has.
    Sum,
    /// What has to be drawn, at most so much of it.
    Part {
        most: usize,
        /// If there are several.
        #[serde(default)]
        model: usize,
        /// Only what is between these two corners, counted from the origin.
        #[serde(default)]
        within: Option<[[f32; 3]; 2]>,
        /// Not these groups of one of the ways.
        #[serde(default)]
        hide: Option<Hide>,
        /// Only what belongs to no chain, for an app that draws the chains as `Chains` has them.
        #[serde(default)]
        beside: bool,
    },
    /// The path of each chain. All of it, however many atoms there are.
    Chains {
        #[serde(default)]
        model: usize,
    },
    /// All atoms of each part that has one so near to this atom.
    Around { at: usize, near: f32 },
    /// One point, and what lies up to so far away from it.
    One { at: usize, near: f32 },
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Hide {
    by: usize,
    groups: Vec<u16>,
}

/// `kind` is what the file is read as, because one file can be read as several things.
pub(super) fn read(
    look: &Look<'_>,
    kind: &'static str,
    make: fn(&Look<'_>) -> Result<Body, No>,
) -> Result<Value, No> {
    let ask = look.asked()?;
    let body: Arc<Body> = look.kept(kind, Body::size, || {
        look.may_read(look.thing.bytes)?;
        make(look)
    })?;
    match ask {
        Ask::Sum => Ok(body.sum()),
        Ask::Part {
            most,
            model,
            within,
            hide,
            beside,
        } => body
            .part(most.min(MOST_DRAWN), model, within, hide, beside)
            .ok_or_else(|| look.wrong("has no such part")),
        Ask::Chains { model } => body
            .paths(model)
            .ok_or_else(|| look.wrong("has no such model")),
        Ask::Around { at, near } => body
            .around(at, near)
            .ok_or_else(|| look.wrong("has no such atom")),
        Ask::One { at, near } => body
            .one(at, near)
            .ok_or_else(|| look.wrong("has no such point")),
    }
}

pub(super) fn pack<const N: usize, const M: usize, T: Copy>(
    all: impl Iterator<Item = [T; N]>,
    bytes: fn(T) -> [u8; M],
) -> String {
    let all: Vec<u8> = all
        .flat_map(|one| one.into_iter().flat_map(bytes))
        .collect();
    STANDARD.encode(all)
}

impl Body {
    /// Where each of them is, also if there is only one.
    pub fn all_models(&self) -> Vec<Range<usize>> {
        match self.models.is_empty() {
            true => std::iter::once(0..self.points.len()).collect(),
            false => self.models.clone(),
        }
    }

    pub fn chain_of(&self, atom: &Atom) -> &str {
        let name = usize::from(atom.chain).checked_sub(1);
        name.and_then(|at| self.chain_names.get(at))
            .map_or("", |name| name)
    }

    /// Without faces, nothing needs the points that have no place.
    pub fn drop_blank(&mut self) {
        if self.blank.is_empty() || !self.faces.is_empty() {
            return;
        }
        let blank = std::mem::take(&mut self.blank);
        let mut numbers = 0u32..;
        self.points
            .retain(|_| numbers.next().is_some_and(|one| !blank.contains(&one)));
        let mut numbers = 0u32..;
        self.colours
            .retain(|_| numbers.next().is_some_and(|one| !blank.contains(&one)));
    }

    /// Makes corners one that are the same one, for a format that does not say which of them are. `of`
    /// has the group of each face.
    pub fn join_corners(&mut self, of: &mut Vec<u16>) {
        // Wherever two corners should be one, the edges between them and the next ones are open.
        let same = same_ends(&self.points, &self.open_edges().0);
        // Each one goes to a place at or before its own.
        let (mut to, mut many) = (same, 0);
        for one in 0..to.len() {
            let first = to[one] as usize;
            if first == one {
                self.points[many as usize] = self.points[one];
                to[one] = many;
                many += 1;
            } else {
                to[one] = to[first];
            }
        }
        self.points.truncate(many as usize);
        self.all = u64::from(many);
        let is_face = |[a, b, c]: [u32; 3]| a != b && b != c && a != c;
        for face in &mut self.faces {
            *face = face.map(|one| to[one as usize]);
        }
        let mut faces = self.faces.iter();
        of.retain(|_| faces.next().is_some_and(|face| is_face(*face)));
        self.faces.retain(|face| is_face(*face));
    }

    fn size(&self) -> usize {
        let of: usize = self.by.iter().map(|one| one.of.len() * 2).sum();
        let chains = self.chains.iter().map(|one| one.numbers.len() * 25 + 150);
        size_of::<Self>()
            + size_of_val(&self.points[..])
            + size_of_val(&self.colours[..])
            + size_of_val(&self.faces[..])
            + size_of_val(&self.bonds[..])
            + size_of_val(&self.atoms[..])
            + self.blank.len() * 8
            + of
            + chains.sum::<usize>()
            + self.chain_names.len() * 48
    }

    /// What a place is multiplied with before it is rounded, so that it has as many digits as it
    /// can have.
    fn digits(&self) -> f64 {
        let (low, high) = ends(self.points.iter().copied());
        let long = (0..3).map(|way| f64::from(high[way] - low[way]));
        let long = long.fold(f64::from(f32::MIN_POSITIVE), f64::max);
        // Of a short number, six or seven digits are right.
        10f64.powf((6.0 - long.log10()).floor().clamp(0.0, 12.0))
    }

    fn place(&self, point: [f32; 3], digits: f64) -> Spot {
        let near = |way: usize| {
            let at = self.origin[way] + f64::from(point[way]);
            let round = (at * digits).round() / digits;
            if round.is_finite() { round } else { at }
        };
        [near(0), near(1), near(2)]
    }

    fn sum(&self) -> Value {
        let (low, high) = ends(self.points.iter().copied());
        let digits = self.digits();
        let by = self.by.iter().map(|one| {
            let mut many = vec![0u64; one.groups.len()];
            let of = match self.models.first() {
                Some(first) => &one.of[first.clone()],
                None => &one.of[..],
            };
            of.iter().for_each(|group| many[usize::from(*group)] += 1);
            let groups = one.groups.iter().zip(many);
            let groups = groups.map(|(name, many)| json!({ "name": name, "many": many }));
            json!({ "name": one.name, "groups": groups.collect::<Vec<_>>() })
        });
        let chains = self.chains.iter().map(|one| {
            json!({
                "name": one.name,
                "letters": one.letters,
                "numbers": pack(one.numbers.iter().map(|one| [*one]), i32::to_le_bytes),
                "measures": pack(one.measures.iter().map(|one| [*one]), f32::to_le_bytes),
                "first": pack(one.first.iter().map(|one| [*one]), u32::to_le_bytes),
            })
        });
        json!({
            "what": self.what,
            "unit": self.unit,
            "title": self.title,
            "points": self.all,
            "faces": self.all_faces,
            "kept": self.points.len() - self.blank.len(),
            "origin": self.origin,
            "low": self.place(low, digits),
            "high": self.place(high, digits),
            "middle": self.middle(),
            "models": self.models.len(),
            "has_colours": !self.colours.is_empty(),
            "by": by.collect::<Vec<_>>(),
            "chains": chains.collect::<Vec<_>>(),
            "folds": self.folds,
            "is_guessed": self.is_guessed,
            "heights": self.heights(low, high),
            "shape": self.shape(),
            "trouble": self.trouble,
        })
    }

    /// Between these two corners, counted from the origin, are 98 of 100 in each direction. If all
    /// of it is far larger, a few points lie far outside.
    fn middle(&self) -> [[f32; 3]; 2] {
        const ENOUGH: usize = 100_000;
        let every = self.points.len().div_ceil(ENOUGH).max(1);
        let mut middle = [[0.0; 3]; 2];
        for way in 0..3 {
            let mut some: Vec<f32> = self
                .points
                .iter()
                .step_by(every)
                .map(|one| one[way])
                .collect();
            some.sort_unstable_by(f32::total_cmp);
            let last = some.len().saturating_sub(1);
            let at = |share: f64| some.get((last as f64 * share).round() as usize).copied();
            middle[0][way] = at(0.01).unwrap_or(0.0);
            middle[1][way] = at(0.99).unwrap_or(0.0);
        }
        middle
    }

    /// How much there is at each height, for each of the three directions: points, or for faces
    /// how large they are together.
    fn heights(&self, low: [f32; 3], high: [f32; 3]) -> Vec<Vec<f32>> {
        const BARS: usize = 120;
        let mut all = vec![vec![0f64; BARS]; 3];
        let mut add = |at: [f32; 3], much: f64| {
            for way in 0..3 {
                let long = high[way] - low[way];
                let share = if long > 0.0 {
                    (at[way] - low[way]) / long
                } else {
                    0.5
                };
                all[way][((share * BARS as f32) as usize).min(BARS - 1)] += much;
            }
        };
        if self.faces.is_empty() {
            let points = self.models.first().cloned().unwrap_or(0..self.points.len());
            self.points[points]
                .iter()
                .for_each(|point| add(*point, 1.0));
        }
        for face in &self.faces {
            let corners = face.map(|one| self.points[one as usize]);
            let much = area(corners[0], corners[1], corners[2]);
            for way in 0..3 {
                let long = f64::from(high[way]) - f64::from(low[way]);
                let bars = BARS as f64 / if long > 0.0 { long } else { 1.0 };
                let at = corners.map(|one| (f64::from(one[way]) - f64::from(low[way])) * bars);
                spread(at, much, &mut all[way]);
            }
        }
        all.iter()
            .map(|one| one.iter().map(|much| *much as f32).collect())
            .collect()
    }

    /// Of faces: how large they are together, how much they hold inside, and whether they are
    /// closed all around, which a printer needs.
    fn shape(&self) -> Option<Value> {
        if self.faces.is_empty() {
            return None;
        }
        let corners = |face: &[u32; 3]| face.map(|one| self.points[one as usize]);
        let faces = || self.faces.iter().map(corners);
        let all: f64 = faces().map(|[a, b, c]| area(a, b, c)).sum();
        if self.is_coarse {
            return Some(json!({ "area": all, "open": null, "inside": null }));
        }
        let (open, is_turned_well) = self.holes();
        let inside: f64 = faces().map(|[a, b, c]| hold(a, b, c)).sum();
        let inside = (open == 0 && is_turned_well).then_some(inside.abs());
        Some(json!({ "area": all, "open": open, "inside": inside }))
    }

    /// The edges that have a face at only one side, as `alone` gives them.
    fn open_edges(&self) -> (Vec<[u32; 2]>, bool) {
        let mut edges: Vec<u64> = Vec::with_capacity(self.faces.len() * 3);
        for [a, b, c] in &self.faces {
            // Without any width, it is no face.
            if a != b && b != c && c != a {
                edges.extend([as_edge(*a, *b), as_edge(*b, *c), as_edge(*c, *a)]);
            }
        }
        alone(edges)
    }

    /// How many edges have a face at only one side, and whether all others have as many faces that
    /// go along them one way as the other way. Only then all faces look outside, or all inside, and
    /// one can count how much is between them.
    ///
    /// Two corners in the same place are one here. Many programs write the corners of a seam twice,
    /// with a number for each side of it.
    fn holes(&self) -> (usize, bool) {
        let (edges, is_well) = self.open_edges();
        let same = same_ends(&self.points, &edges);
        let edges = edges.iter().map(|edge| edge.map(|one| same[one as usize]));
        let edges = edges.filter(|[one, other]| one != other);
        let (open, is_rest_well) = alone(edges.map(|[one, other]| as_edge(one, other)).collect());
        (open.len(), is_well && is_rest_well)
    }

    fn part(
        &self,
        most: usize,
        model: usize,
        within: Option<[[f32; 3]; 2]>,
        hide: Option<Hide>,
        beside: bool,
    ) -> Option<Value> {
        let hidden = match &hide {
            Some(hide) => Some((&self.by.get(hide.by)?.of, &hide.groups)),
            None => None,
        };
        let is_seen = |one: usize| match hidden {
            Some((of, groups)) => of.get(one).is_none_or(|of| !groups.contains(of)),
            None => true,
        };
        let is_within = |point: [f32; 3]| match within {
            Some([low, high]) => {
                (0..3).all(|way| point[way] >= low[way] && point[way] <= high[way])
            }
            None => true,
        };
        let range = match self.models.is_empty() {
            true => 0..self.points.len(),
            false => self.models.get(model)?.clone(),
        };
        let at = |one: u32| self.points[one as usize];
        if self.faces.is_empty() {
            let is_asked = |one: usize| !beside || !self.is_in_chain(one);
            let some =
                range.filter(|one| is_asked(*one) && is_seen(*one) && is_within(self.points[*one]));
            let some: Vec<u32> = some.map(|one| one as u32).collect();
            let kept = thinned(&self.points, &some, most);
            return Some(self.said_points(&kept, some.len()));
        }
        // A large face can go through the box with all three corners outside. Some that only pass
        // close to it are taken too, which does no harm.
        let reaches = |face: [u32; 3]| match within {
            Some([low, high]) => {
                let (from, to) = ends(face.into_iter().map(at));
                (0..3).all(|way| to[way] >= low[way] && from[way] <= high[way])
            }
            None => true,
        };
        let some = (0..self.faces.len()).filter(|one| is_seen(*one) && reaches(self.faces[*one]));
        let some: Vec<u32> = some.map(|one| one as u32).collect();
        let Fewer { faces, alone } = fewer(&self.points, &self.faces, &some, most);
        let mut kept: Vec<u32> = faces.iter().flat_map(|(face, _)| *face).collect();
        kept.sort_unstable();
        kept.dedup();
        let place = |one: u32| kept.binary_search(&one).unwrap_or(0) as u32;
        let own: Vec<[u32; 3]> = faces.iter().map(|(face, _)| face.map(place)).collect();
        let from: Vec<u32> = faces.iter().map(|(_, from)| *from).collect();
        kept.extend(thinned(&self.points, &alone, most / 4));
        Some(self.said(&kept, &from, &own, some.len(), None))
    }

    /// Points without faces, in their order, and how many there would be in all.
    pub fn said_points(&self, kept: &[u32], all: usize) -> Value {
        let known = |one: u32| kept.binary_search(&one).ok().map(|one| one as u32);
        let bonds = self.bonds.iter();
        let bonds = bonds.filter_map(|[a, b]| Some([known(*a)?, known(*b)?]));
        // With many points left out, a bond between two others means nothing.
        let most = if kept.len() == all { usize::MAX } else { 0 };
        let bonds = pack(bonds.take(most), u32::to_le_bytes);
        self.said(kept, kept, &[], all, Some(bonds))
    }

    /// `of` says which points or faces have the groups that are sent.
    fn said(
        &self,
        points: &[u32],
        of: &[u32],
        faces: &[[u32; 3]],
        all: usize,
        bonds: Option<String>,
    ) -> Value {
        let by = self
            .by
            .iter()
            .map(|one| pack(of.iter().map(|at| [one.of[*at as usize]]), u16::to_le_bytes));
        let measures = points
            .iter()
            .filter_map(|one| self.atoms.get(*one as usize));
        let measures = measures.map(|atom| [atom.measure]);
        let colours = points
            .iter()
            .filter_map(|one| self.colours.get(*one as usize));
        json!({
            "ids": pack(points.iter().map(|one| [*one]), u32::to_le_bytes),
            "points": pack(points.iter().map(|one| self.points[*one as usize]), f32::to_le_bytes),
            "colours": pack(colours.copied(), u8::to_le_bytes),
            "faces": pack(faces.iter().copied(), u32::to_le_bytes),
            "bonds": bonds,
            "measures": pack(measures, f32::to_le_bytes),
            "by": by.collect::<Vec<_>>(),
            // How many of them are drawn, and of how many.
            "shown": of.len(),
            "all": all,
        })
    }

    fn one(&self, at: usize, near: f32) -> Option<Value> {
        /// More neighbours help nobody.
        const MOST: usize = 12;
        let own = *self.points.get(at)?;
        let model = self
            .models
            .iter()
            .find(|model| model.contains(&at))
            .cloned();
        let model = model.unwrap_or(0..self.points.len());
        let mut found: Vec<(f64, usize)> = Vec::new();
        let mut many = 0u64;
        for other in model {
            let away = away(own, self.points[other]);
            if other == at || away > f64::from(near) {
                continue;
            }
            many += 1;
            found.push((away, other));
            if found.len() > 64 * MOST {
                nearest(&mut found, MOST);
            }
        }
        nearest(&mut found, MOST);
        let digits = self.digits();
        let near = found.iter().map(|(away, other)| {
            json!({
                "at": other,
                "away": (away * 1e4).round() / 1e4,
                "words": self.words(*other),
                "place": self.place(self.points[*other], digits),
            })
        });
        Some(json!({
            "at": at,
            "words": self.words(at),
            "place": self.place(own, digits),
            "facts": self.facts(at),
            "colour": self.colours.get(at),
            "near": near.collect::<Vec<_>>(),
            "near_all": many,
        }))
    }

    /// What one calls it, such as `CA of HIS 57 in A`.
    fn words(&self, at: usize) -> Option<String> {
        let atom = self.atoms.get(at)?;
        let name = short(&atom.name);
        if atom.residue == Residue::default() {
            return Some(name);
        }
        let mut words = format!("{name} of {}", atom.part());
        if atom.chain != 0 {
            words += &format!(" in {}", self.chain_of(atom));
        }
        Some(words)
    }

    fn facts(&self, at: usize) -> Vec<[String; 2]> {
        let mut facts = Vec::new();
        let mut say = |name: &str, words: String| facts.push([name.to_owned(), words]);
        if let Some(atom) = self.atoms.get(at) {
            say("element", short(&atom.element));
            if atom.residue != Residue::default() {
                say("atom", short(&atom.name));
                say("part", atom.part());
                say("chain", self.chain_of(atom).to_owned());
                let name = match self.is_guessed {
                    true => "how sure",
                    false => "moves",
                };
                say(name, format!("{}", atom.measure));
            }
        } else if self.faces.is_empty() {
            for one in &self.by {
                if let Some(group) = one.of.get(at) {
                    say(one.name, one.groups[usize::from(*group)].clone());
                }
            }
        } else {
            let own = self.faces.iter().filter(|face| face.contains(&(at as u32)));
            say("faces", own.count().to_string());
        }
        facts
    }
}

/// Adds the surface of a face to each of the bars that it goes through, as much as lies in it. `at`
/// says where its corners are, counted in bars.
fn spread(mut at: [f64; 3], much: f64, bars: &mut [f64]) {
    at.sort_unstable_by(f64::total_cmp);
    let [low, middle, high] = at;
    let last = bars.len() - 1;
    let (from, to) = ((low as usize).min(last), (high as usize).min(last));
    // How much of it lies below: it grows with the square from both ends to the corner in between.
    let below = |at: f64| match at {
        _ if at >= high => 1.0,
        _ if at <= low => 0.0,
        _ if at < middle => (at - low).powi(2) / ((high - low) * (middle - low)),
        _ => 1.0 - (high - at).powi(2) / ((high - low) * (high - middle)),
    };
    if from == to {
        bars[from] += much;
        return;
    }
    let mut before = 0.0;
    for (bar, sum) in bars.iter_mut().enumerate().take(to + 1).skip(from) {
        let next = if bar == to {
            1.0
        } else {
            below(bar as f64 + 1.0)
        };
        *sum += much * (next - before);
        before = next;
    }
}

/// Letters from a file, which can be anything.
fn short(bytes: &[u8]) -> String {
    let bytes = bytes.iter().filter(|byte| byte.is_ascii_graphic());
    bytes.map(|byte| char::from(*byte)).collect()
}

fn nearest(found: &mut Vec<(f64, usize)>, most: usize) {
    found.sort_unstable_by(|one, other| one.0.total_cmp(&other.0).then(one.1.cmp(&other.1)));
    found.truncate(most);
}

pub(super) fn away(one: [f32; 3], other: [f32; 3]) -> f64 {
    let far = |way: usize| (f64::from(one[way]) - f64::from(other[way])).powi(2);
    (far(0) + far(1) + far(2)).sqrt()
}

/// The two sides of a face that begin at its first corner, multiplied across.
fn across(a: [f32; 3], b: [f32; 3], c: [f32; 3]) -> [f64; 3] {
    let from = |to: [f32; 3], way: usize| f64::from(to[way]) - f64::from(a[way]);
    let part =
        |one: usize, other: usize| from(b, one) * from(c, other) - from(b, other) * from(c, one);
    [part(1, 2), part(2, 0), part(0, 1)]
}

fn area(a: [f32; 3], b: [f32; 3], c: [f32; 3]) -> f64 {
    across(a, b, c)
        .iter()
        .map(|part| part * part)
        .sum::<f64>()
        .sqrt()
        / 2.0
}

/// How much is between a face and the origin. Over a closed shape, what lies outside of it cancels.
fn hold(a: [f32; 3], b: [f32; 3], c: [f32; 3]) -> f64 {
    let across = across(a, b, c);
    (0..3)
        .map(|way| across[way] * f64::from(a[way]))
        .sum::<f64>()
        / 6.0
}

#[cfg(test)]
pub(super) mod tests {
    use super::super::{mmcif, pdb, stl, testing};
    use super::*;

    #[test]
    fn a_few_points_stand_for_all_and_the_one_far_away_is_there() {
        let mut points: Vec<[f32; 3]> = Vec::new();
        for i in 0..100_000u32 {
            // Over a ball.
            let (turn, up) = (i as f32 * 2.399_963, i as f32 / 50_000.0 - 1.0);
            let wide = (1.0 - up * up).sqrt();
            points.push([turn.cos() * wide, turn.sin() * wide, up]);
        }
        points.push([900.0, 0.0, 0.0]);
        let all: Vec<u32> = (0..points.len() as u32).collect();
        for most in [100, 5000, 60_000] {
            let kept = thinned(&points, &all, most);
            assert!(
                kept.len() <= most && kept.len() > most * 9 / 10,
                "{} of {most}",
                kept.len()
            );
            assert!(kept.contains(&100_000));
            assert!(kept.contains(&0), "the lowest one");
            assert!(kept.is_sorted());
        }
        // None of the others is far from one that shows.
        let kept = thinned(&points, &all, 5000);
        let far = |one: &[f32; 3]| {
            let all = kept.iter().map(|other| away(*one, points[*other as usize]));
            all.fold(f64::INFINITY, f64::min)
        };
        let farthest = points.iter().step_by(97).map(far).fold(0.0, f64::max);
        assert!(farthest < 0.15, "{farthest}");
        assert_eq!(thinned(&points, &all[..70], 100), all[..70]);
        // All in the same place.
        assert!(thinned(&vec![[1.0; 3]; 5000], &all[..5000], 100).len() <= 100);
    }

    #[test]
    fn fewer_faces_keep_the_form() {
        // A sheet of 100 x 100 squares, each of two faces, and one tiny face far away from it.
        let mut points = Vec::new();
        let mut faces = Vec::new();
        for y in 0..=100u32 {
            for x in 0..=100u32 {
                points.push([x as f32, y as f32, 0.0]);
                if x < 100 && y < 100 {
                    let at = y * 101 + x;
                    faces.push([at, at + 1, at + 101]);
                    faces.push([at + 1, at + 102, at + 101]);
                }
            }
        }
        let far = points.len() as u32;
        points.extend([[300.0, 0.0, 0.0], [300.001, 0.0, 0.0], [300.0, 0.001, 0.0]]);
        faces.push([far, far + 1, far + 2]);
        let some: Vec<u32> = (0..faces.len() as u32).collect();
        let Fewer { faces: left, alone } = fewer(&points, &faces, &some, 3000);
        assert!(left.len() <= 3000 && left.len() > 300, "{}", left.len());
        assert_eq!(
            alone,
            [far],
            "a face that is too small is still there as a point"
        );
        let whole: f64 = left
            .iter()
            .map(|(face, _)| face.map(|one| points[one as usize]))
            .map(|[a, b, c]| area(a, b, c))
            .sum();
        assert!(whole > 9000.0 && whole < 11000.0, "{whole}");
        assert_eq!(
            fewer(&points, &faces, &some, 99_999).faces.len(),
            faces.len()
        );
    }

    /// Run with `--release --run-ignored only --no-capture`.
    #[test]
    #[ignore = "measures"]
    fn large_ones_are_quick() {
        use std::io::Write;
        use std::sync::atomic::AtomicBool;
        use std::time::Instant;

        use crate::things::tests::folder;
        use crate::things::{Place, Thing};

        let wave = |one: u32| {
            let (x, y) = ((one % 3000) as f32, (one / 3000) as f32);
            [x, y, (x / 90.0).sin() * 50.0 + (y / 70.0).cos() * 30.0]
        };
        let mut cloud =
            b"ply\nformat binary_little_endian 1.0\nelement vertex 9000000\nproperty float x\n\
            property float y\nproperty float z\nend_header\n"
                .to_vec();
        for one in 0..9_000_000 {
            cloud.extend(wave(one).iter().flat_map(|one| one.to_le_bytes()));
        }
        let faces: Vec<[[f32; 3]; 3]> = (0..2_000_000)
            .filter(|one| one % 3000 < 2999)
            .map(|one| [wave(one), wave(one + 1), wave(one + 3000)])
            .collect();
        let print = stl::tests::plain(&faces, "");
        let mut atoms = String::new();
        for one in 0..100_000usize {
            let at = [
                (one % 50) as f64 * 1.5,
                (one / 50 % 50) as f64 * 1.5,
                (one / 2500) as f64 * 1.5,
            ];
            atoms += &pdb::tests::line(
                one % 99_999,
                "CA",
                "GLY",
                'A',
                (one / 10) as i32 % 9999,
                at,
                50.0,
            );
        }
        let folder = folder(&[
            ("cloud.ply", &cloud),
            ("print.stl", &print),
            ("large.pdb", atoms.as_bytes()),
        ]);
        for name in ["cloud.ply", "print.stl", "large.pdb"] {
            let place = Place::Folder(folder.path().to_owned());
            let thing = Thing::open(&place, Some(name), "all").expect("a file");
            for ask in [
                json!({ "is": "sum" }),
                json!({ "is": "sum" }),
                json!({ "is": "part", "most": 100_000 }),
                json!({ "is": "part", "most": 100_000, "within": [[0, 0, -99], [300, 300, 99]] }),
                json!({ "is": "one", "at": 5, "near": 5 }),
            ] {
                let words = ask.to_string();
                let begin = Instant::now();
                let said = super::super::read(&thing, None, ask, true, &AtomicBool::new(false))
                    .expect("an answer");
                let line = format!(
                    "{name} {words}: {:?}, {} bytes, shown {}\n",
                    begin.elapsed(),
                    said.to_string().len(),
                    said["shown"]
                );
                std::io::stderr()
                    .write_all(line.as_bytes())
                    .expect("say it");
            }
        }
    }

    #[test]
    fn what_was_read_as_one_thing_is_not_shown_as_another() {
        use std::sync::atomic::AtomicBool;

        use crate::things::tests::folder;
        use crate::things::{Place, Thing};

        let atom = pdb::tests::line(1, "CA", "GLY", 'A', 1, [1.0, 2.0, 3.0], 50.0);
        let folder = folder(&[("a.pdb", atom.as_bytes())]);
        let place = Place::Folder(folder.path().to_owned());
        let thing = Thing::open(&place, Some("a.pdb"), "all").expect("a file");
        let read = |kind| {
            let sum = json!({ "is": "sum" });
            super::super::read(&thing, Some(kind), sum, false, &AtomicBool::new(false))
        };
        assert_eq!(read("pdb").expect("an atom")["what"], "atoms");
        read("obj").expect_err("no corners in it");
    }

    #[test]
    fn a_face_that_crosses_the_box_is_in_it_also_if_its_corners_are_not() {
        let file =
            b"v -10 0 0\nv 10 0 0\nv 0 0 10\nv 50 0 0\nv 60 0 0\nv 50 0 9\nf 1 2 3\nf 4 5 6\n";
        // Counted from the first corner.
        let within = json!([[9, -1, 1], [11, 1, 2]]);
        let ask = json!({ "is": "part", "most": 100, "within": within });
        let part = testing::ask("a.obj", file, ask).expect("a part");
        assert_eq!(whole(&part["ids"]), [0, 1, 2]);
    }

    /// The next of numbers that look like chance, but are the same each time.
    fn next(chance: &mut u64) -> u64 {
        *chance ^= *chance << 13;
        *chance ^= *chance >> 7;
        *chance ^= *chance << 17;
        *chance
    }

    #[test]
    fn no_file_from_a_stranger_does_harm() {
        let block = stl::tests::block([1.0, 2.0, 3.0]);
        let plain = stl::tests::plain(&block, "a block");
        let atoms: String = (0..20)
            .map(|one| {
                pdb::tests::line(
                    one,
                    "CA",
                    "GLY",
                    'A',
                    one as i32,
                    [one as f64, 0.0, 0.0],
                    50.0,
                )
            })
            .collect();
        let head = "element vertex 3\nproperty float x\nproperty float y\nproperty float z\nelement face 1\nproperty list uchar int vertex_indices\nend_header\n";
        let ply = format!("ply\nformat ascii 1.0\n{head}0 0 0\n1 0 0\n0 1 0\n3 0 1 2\n");
        let mut small = format!("ply\nformat binary_little_endian 1.0\n{head}").into_bytes();
        small.extend([0; 36]);
        small.extend([3, 0, 0, 0, 0, 1, 0, 0, 0, 2, 0, 0, 0]);
        let table = mmcif::tests::small();
        let files: [(&str, &[u8]); 8] = [
            ("a.cif", table.as_bytes()),
            ("a.stl", &plain),
            ("a.stl", b"solid a\nfacet normal 0 0 1\nouter loop\nvertex 0 0 0\nvertex 1 0 0\nvertex 0 1 0\nendloop\nendfacet\nendsolid\n"),
            ("a.pdb", atoms.as_bytes()),
            ("a.ply", ply.as_bytes()),
            ("a.ply", &small),
            ("a.obj", b"v 0 0 0\nv 1 0 0\nv 0 1 0\nf 1 2 3\nf -1 -2 -3\n"),
            ("a.xyz", b"3\nwater\nO 0 0 0.117\nH 0 0.757 -0.469\nH 0 -0.757 -0.469\n"),
        ];
        let asks = [
            json!({ "is": "sum" }),
            json!({ "is": "part", "most": 2 }),
            json!({ "is": "part", "most": usize::MAX, "within": [[0, 0, 0], [1, 1, 1]] }),
            json!({ "is": "one", "at": 1, "near": 1e30 }),
            json!({ "is": "chains" }),
            json!({ "is": "around", "at": 1, "near": 1e30 }),
        ];
        let mut chance = 0x2545_f491_4f6c_dd1d;
        for (name, good) in files {
            for ask in &asks {
                let said = testing::ask(name, good, ask.clone());
                // Only atoms have parts around them.
                assert!(said.is_ok() || ask["is"] == "around", "{name}: {said:?}");
            }
            for turn in 0..250 {
                let mut bad = good.to_vec();
                for _ in 0..=next(&mut chance) % 6 {
                    let at = (next(&mut chance) % bad.len() as u64) as usize;
                    // Some are any byte at all, and some are those that numbers are made of.
                    let any = next(&mut chance);
                    bad[at] = if any.is_multiple_of(2) {
                        (any >> 8) as u8
                    } else {
                        b"0123456789e-+. \n"[(any >> 8) as usize % 16]
                    };
                }
                if turn % 3 == 0 {
                    bad.truncate((next(&mut chance) % bad.len() as u64) as usize);
                }
                for ask in &asks {
                    // A sentence or an answer, and no panic.
                    _ = testing::ask(name, &bad, ask.clone());
                }
            }
        }
    }

    pub(crate) fn unpack(said: &Value) -> Vec<f64> {
        let raw = STANDARD
            .decode(said.as_str().expect("numbers"))
            .expect("base64");
        raw.as_chunks()
            .0
            .iter()
            .map(|one| f32::from_le_bytes(*one).into())
            .collect()
    }

    pub(crate) fn colours(part: &Value) -> Vec<[u8; 3]> {
        let raw = STANDARD
            .decode(part["colours"].as_str().expect("colours"))
            .expect("base64");
        raw.as_chunks().0.to_vec()
    }

    pub(crate) fn short(said: &Value) -> Vec<u16> {
        let raw = STANDARD.decode(said.as_str().expect("numbers"));
        let raw = raw.expect("base64");
        let all = raw.as_chunks().0.iter();
        all.map(|one| u16::from_le_bytes(*one)).collect()
    }

    pub(crate) fn whole(said: &Value) -> Vec<u32> {
        let raw = STANDARD
            .decode(said.as_str().expect("numbers"))
            .expect("base64");
        raw.as_chunks()
            .0
            .iter()
            .map(|one| u32::from_le_bytes(*one))
            .collect()
    }
}
