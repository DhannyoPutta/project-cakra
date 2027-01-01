//! Numbers in two directions, and in as many others as the file has. The formats say where the
//! numbers are, and here is what all of them share: one plane out of them, what stands in it, and
//! what is unusual.
//!
//! A plane can have far more numbers than a screen has points. Then each place stands for several,
//! and has the lowest, the highest and the average of them. Places begin where a multiple of their
//! size is, so that a picture does not flicker while somebody moves over it.

use std::fs::File;
use std::io::{Read, Seek, SeekFrom};
use std::ops::Range;
use std::sync::{Arc, Mutex, PoisonError};

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use serde::{Deserialize, Serialize};
use serde_json::{Value, json};

use super::{Look, No, PIECE};

/// The type of a number in a file.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Kind {
    Bool,
    I8,
    I16,
    I32,
    I64,
    U8,
    U16,
    U32,
    U64,
    F16,
    F32,
    F64,
}

impl Kind {
    /// In bytes.
    pub fn size(self) -> u64 {
        match self {
            Self::Bool | Self::I8 | Self::U8 => 1,
            Self::I16 | Self::U16 | Self::F16 => 2,
            Self::I32 | Self::U32 | Self::F32 => 4,
            Self::I64 | Self::U64 | Self::F64 => 8,
        }
    }

    /// As Python and most others call it.
    pub fn name(self) -> &'static str {
        match self {
            Self::Bool => "bool",
            Self::I8 => "int8",
            Self::I16 => "int16",
            Self::I32 => "int32",
            Self::I64 => "int64",
            Self::U8 => "uint8",
            Self::U16 => "uint16",
            Self::U32 => "uint32",
            Self::U64 => "uint64",
            Self::F16 => "float16",
            Self::F32 => "float32",
            Self::F64 => "float64",
        }
    }
}

/// The number that these two bytes are. No type of Rust that is ready has only 16 bits.
fn half(bits: u16) -> f64 {
    let sign = if bits >> 15 == 0 { 1.0 } else { -1.0 };
    let (power, rest) = (i32::from(bits >> 10 & 31), f64::from(bits & 1023));
    sign * match power {
        0 => rest * 2f64.powi(-24),
        31 if rest == 0.0 => f64::INFINITY,
        31 => f64::NAN,
        _ => (1024.0 + rest) * 2f64.powi(power - 25),
    }
}

/// The numbers of a file, and in which order they stand there.
#[derive(Debug)]
pub(super) struct Field {
    /// Where the first one is.
    at: u64,
    kind: Kind,
    /// Whether the largest part of a number comes first.
    is_big: bool,
    /// How many there are in each direction.
    pub shape: Vec<u64>,
    /// How many numbers one goes on in the file for one step in this direction.
    far: Vec<u64>,
    /// How many there should be, and how many there are.
    pub all: u64,
    pub there: u64,
    /// What each one is multiplied with, and what comes on top of that.
    pub scale: Option<(f64, f64)>,
}

/// What a file says about its numbers.
pub(super) struct Said {
    pub at: u64,
    pub kind: Kind,
    pub is_big: bool,
    pub shape: Vec<u64>,
    /// Whether the next number is one further in the first direction, and not in the last one.
    pub is_first_fast: bool,
    pub scale: Option<(f64, f64)>,
}

impl Field {
    pub fn new(look: &Look<'_>, said: Said) -> Result<Self, No> {
        let Said { at, kind, .. } = said;
        let shape = said.shape;
        let mut far = vec![0; shape.len()];
        let mut all = Some(1u64);
        let mut order: Vec<usize> = (0..shape.len()).collect();
        if !said.is_first_fast {
            order.reverse();
        }
        // With no numbers in one direction there are none at all, whatever the others say.
        if shape.contains(&0) {
            all = Some(0);
        } else {
            for axis in order {
                far[axis] = all.unwrap_or(0);
                all = all.and_then(|all| all.checked_mul(shape[axis]));
            }
        }
        let is_possible = all.and_then(|all| all.checked_mul(kind.size()));
        let is_possible = is_possible.and_then(|bytes| bytes.checked_add(at));
        let (Some(all), Some(_)) = (all, is_possible) else {
            return Err(look.wrong("says it has more numbers than any file can have"));
        };
        let there = look.thing.bytes.saturating_sub(at) / kind.size();
        Ok(Self {
            at,
            kind,
            is_big: said.is_big,
            shape,
            far,
            all,
            there: there.min(all),
            scale: said.scale,
        })
    }

    /// What the app knows of it from the start.
    pub fn about(&self) -> Value {
        json!({
            "shape": self.shape,
            "type": self.kind.name(),
            "all": self.all,
            "there": self.there,
            "scale": self.scale,
        })
    }

    /// Reads numbers that stand `far` apart from each other.
    fn decode(&self, bytes: &[u8], far: usize, into: &mut Vec<f64>) {
        into.clear();
        macro_rules! each {
            ($type:ty, $size:literal, $number:expr) => {{
                let number = $number;
                let some = bytes
                    .chunks(far * $size)
                    .filter_map(|one| one.first_chunk());
                match self.is_big {
                    true => into.extend(some.map(|one| number(<$type>::from_be_bytes(*one)))),
                    false => into.extend(some.map(|one| number(<$type>::from_le_bytes(*one)))),
                }
            }};
        }
        match self.kind {
            Kind::Bool => each!(u8, 1, |one: u8| f64::from(u8::from(one != 0))),
            Kind::I8 => each!(i8, 1, f64::from),
            Kind::U8 => each!(u8, 1, f64::from),
            Kind::I16 => each!(i16, 2, f64::from),
            Kind::U16 => each!(u16, 2, f64::from),
            Kind::F16 => each!(u16, 2, half),
            Kind::I32 => each!(i32, 4, f64::from),
            Kind::U32 => each!(u32, 4, f64::from),
            Kind::F32 => each!(f32, 4, f64::from),
            Kind::I64 => each!(i64, 8, |one| one as f64),
            Kind::U64 => each!(u64, 8, |one| one as f64),
            Kind::F64 => each!(f64, 8, |one| one),
        }
        if let Some((by, plus)) = self.scale {
            into.iter_mut().for_each(|one| *one = *one * by + plus);
        }
    }

    /// One number as the file has it, with all of its digits.
    fn words(&self, bytes: &[u8]) -> Option<String> {
        macro_rules! one {
            ($type:ty) => {{
                let bytes = *bytes.first_chunk()?;
                match self.is_big {
                    true => <$type>::from_be_bytes(bytes).to_string(),
                    false => <$type>::from_le_bytes(bytes).to_string(),
                }
            }};
        }
        Some(match self.kind {
            Kind::Bool => if *bytes.first()? == 0 {
                "false"
            } else {
                "true"
            }
            .to_owned(),
            Kind::I8 => one!(i8),
            Kind::I16 => one!(i16),
            Kind::I32 => one!(i32),
            Kind::I64 => one!(i64),
            Kind::U8 => one!(u8),
            Kind::U16 => one!(u16),
            Kind::U32 => one!(u32),
            Kind::U64 => one!(u64),
            Kind::F32 => one!(f32),
            Kind::F64 => one!(f64),
            Kind::F16 => {
                let bytes = *bytes.first_chunk()?;
                let bits = match self.is_big {
                    true => u16::from_be_bytes(bytes),
                    false => u16::from_le_bytes(bytes),
                };
                (half(bits) as f32).to_string()
            }
        })
    }

    /// The plane in these two directions, at this place of all others.
    fn plane(&self, look: &Look<'_>, of: &Of) -> Result<Plane, No> {
        let many = self.shape.len();
        if of.down >= many || of.across >= many || of.down == of.across {
            return Err(look.wrong(&format!(
                "has the directions 0 to {}",
                many.saturating_sub(1)
            )));
        }
        Ok(Plane {
            base: self.place(look, &of.at, &[of.down, of.across])?,
            rows: self.shape[of.down],
            columns: self.shape[of.across],
            down: self.far[of.down],
            across: self.far[of.across],
        })
    }

    /// Which number of the file stands at this place. Some directions do not count for it.
    fn place(&self, look: &Look<'_>, at: &[u64], without: &[usize]) -> Result<u64, No> {
        if at.len() != self.shape.len() {
            return Err(look.wrong(&format!("has {} directions", self.shape.len())));
        }
        let mut place = 0;
        for (axis, at) in at.iter().enumerate() {
            if without.contains(&axis) {
                continue;
            }
            if *at >= self.shape[axis] {
                return Err(look.wrong("has no such place"));
            }
            // Smaller than `all`, which was calculated.
            place += at * self.far[axis];
        }
        Ok(place)
    }
}

/// Two directions of a field, counted in numbers of the file.
#[derive(Debug, Clone, Copy)]
struct Plane {
    base: u64,
    rows: u64,
    columns: u64,
    down: u64,
    across: u64,
}

/// Numbers beside each other, or below each other.
struct Run<'a> {
    row: u64,
    column: u64,
    is_down: bool,
    values: &'a [f64],
    /// The same ones as they are in the file, and how many bytes it is from one to the next.
    field: &'a Field,
    bytes: &'a [u8],
    step: usize,
}

impl Run<'_> {
    /// Whether two whole numbers of this size can look the same here, because they have more digits
    /// than a `f64` keeps.
    fn is_long(&self, value: f64) -> bool {
        const LONGEST: f64 = (1u64 << 53) as f64;
        matches!(self.field.kind, Kind::I64 | Kind::U64)
            && self.field.scale.is_none()
            && value.abs() >= LONGEST
    }

    /// Of a long one, all of its digits.
    fn digits(&self, at: usize) -> i128 {
        let bytes = self.bytes.get(at * self.step..).unwrap_or_default();
        let Some(bytes) = bytes.first_chunk().copied() else {
            return 0;
        };
        let bits = match self.field.is_big {
            true => u64::from_be_bytes(bytes),
            false => u64::from_le_bytes(bytes),
        };
        match self.field.kind {
            Kind::I64 => i128::from(bits as i64),
            _ => i128::from(bits),
        }
    }

    fn place(&self, at: usize) -> [u64; 2] {
        match self.is_down {
            true => [self.row + at as u64, self.column],
            false => [self.row, self.column + at as u64],
        }
    }
}

/// The highest or the lowest number so far.
#[derive(Clone, Copy)]
struct End {
    value: f64,
    at: Option<[u64; 2]>,
    /// All of its digits, if it is a long one.
    digits: i128,
    is_high: bool,
}

impl End {
    fn of(is_high: bool) -> Self {
        Self {
            value: if is_high {
                f64::NEG_INFINITY
            } else {
                f64::INFINITY
            },
            at: None,
            digits: 0,
            is_high,
        }
    }

    /// `value` is the highest or the lowest one of this run.
    fn add(&mut self, run: &Run<'_>, value: f64) {
        let is_same = self.value == value;
        let is_further = match self.is_high {
            true => value > self.value,
            false => value < self.value,
        };
        if !is_further && !(is_same && run.is_long(value)) {
            return;
        }
        let same = run.values.iter().enumerate();
        let mut same = same.filter(|(_, one)| **one == value).map(|(at, _)| at);
        if !run.is_long(value) {
            let at = same.next().map(|at| run.place(at));
            (self.value, self.at) = (value, at);
            return;
        }
        for at in same {
            let digits = run.digits(at);
            let is_further = match self.is_high {
                true => digits > self.digits,
                false => digits < self.digits,
            };
            if self.value != value || is_further {
                (self.value, self.digits, self.at) = (value, digits, Some(run.place(at)));
            }
        }
    }
}

/// If numbers are farther apart than that, in bytes, each is read by itself.
const APART: u64 = 32 * 1024;

/// What that costs, because no disk gives less.
const PAGE: u64 = 4096;

/// How to go through a part of a plane: along the direction in which the file goes on faster.
struct Way {
    is_down: bool,
    /// Which lines, and which numbers of each.
    lines: Range<u64>,
    along: Range<u64>,
    /// From one line to the next, and from one number to the next.
    next: u64,
    step: u64,
}

impl Plane {
    fn way(&self, rows: Range<u64>, columns: Range<u64>) -> Way {
        let is_down = self.down < self.across || (self.down == self.across && self.columns == 1);
        match is_down {
            true => Way {
                is_down,
                lines: columns,
                along: rows,
                next: self.across,
                step: self.down,
            },
            false => Way {
                is_down,
                lines: rows,
                along: columns,
                next: self.down,
                step: self.across,
            },
        }
    }
}

impl Way {
    /// So many bytes are read at once at least, if what comes behind is of use too.
    fn ahead(&self, size: u64) -> u64 {
        let step = self.step.max(1).saturating_mul(size);
        if step > APART {
            return 0;
        }
        let line = (self.along.end.saturating_sub(self.along.start)).saturating_mul(step);
        let between = self.next.saturating_mul(size).saturating_sub(line);
        if between <= APART { PIECE as u64 } else { 0 }
    }
}

impl Field {
    /// How many bytes one has to read for that part.
    fn work(&self, plane: &Plane, rows: Range<u64>, columns: Range<u64>) -> u64 {
        let way = plane.way(rows, columns);
        let size = self.kind.size();
        // No more than the file has, whatever it says about itself.
        let many = |range: &Range<u64>, far: u64| {
            let there = u128::from(self.there / far.max(1)) + 1;
            u128::from(range.end.saturating_sub(range.start)).min(there)
        };
        let (lines, along) = (many(&way.lines, way.next), many(&way.along, way.step));
        let step = u128::from(way.step) * u128::from(size);
        if step > u128::from(APART) {
            return u64::try_from(lines * along * u128::from(PAGE)).unwrap_or(u64::MAX);
        }
        let next = u128::from(way.next) * u128::from(size);
        // What lies between two lines is read too, if it is little. Else each line is read by itself.
        let each = match next.saturating_sub(along * step) <= u128::from(APART) {
            true => next.max(along * step),
            false => (along * step).max(u128::from(PAGE)),
        };
        let all = u64::try_from(lines * each).unwrap_or(u64::MAX);
        all.min(self.there * size)
    }

    /// Goes through a part of a plane. What is not in the file any more is left out.
    fn each(
        &self,
        look: &Look<'_>,
        plane: &Plane,
        rows: Range<u64>,
        columns: Range<u64>,
        tell: &mut dyn FnMut(Run<'_>),
    ) -> Result<(), No> {
        let way = plane.way(rows, columns);
        let size = self.kind.size();
        let step = way.step.max(1).saturating_mul(size);
        // So many at once.
        let most = match step > APART {
            true => 1,
            false => (PIECE as u64 / step).max(1),
        };
        let mut near = Near {
            look,
            file: look.thing.file()?,
            from: 0,
            held: Vec::new(),
            ahead: way.ahead(size),
        };
        let mut values = Vec::new();
        for (count, line) in way.lines.clone().enumerate() {
            if count % 1024 == 0 {
                look.go_on()?;
            }
            // Both are smaller than `all`, so this cannot be too much.
            let start = plane.base + line * way.next;
            if start >= self.there {
                break;
            }
            let ends = way
                .along
                .end
                .min((self.there - start).div_ceil(way.step.max(1)));
            let mut from = way.along.start;
            while from < ends {
                let to = ends.min(from + most);
                let at = self.at + (start + from * way.step) * size;
                let bytes = near.bytes(at, (to - from - 1) * step + size)?;
                self.decode(bytes, way.step.max(1) as usize, &mut values);
                let (row, column) = if way.is_down {
                    (from, line)
                } else {
                    (line, from)
                };
                tell(Run {
                    row,
                    column,
                    is_down: way.is_down,
                    values: &values,
                    field: self,
                    bytes,
                    step: step as usize,
                });
                from = to;
            }
        }
        Ok(())
    }
}

/// The part of the file that is in the memory now.
struct Near<'a> {
    look: &'a Look<'a>,
    file: File,
    from: u64,
    held: Vec<u8>,
    /// So much is read at least, if the rest of it is of use too.
    ahead: u64,
}

impl Near<'_> {
    fn bytes(&mut self, from: u64, long: u64) -> Result<&[u8], No> {
        let isin =
            |near: &Self| from >= near.from && from + long <= near.from + near.held.len() as u64;
        if !isin(self) {
            self.look.go_on()?;
            self.held.clear();
            self.from = from;
            let file = &mut self.file;
            let read = file.seek(SeekFrom::Start(from));
            let read = read.and_then(|_| {
                let most = long.max(self.ahead);
                file.take(most).read_to_end(&mut self.held)
            });
            read.map_err(|error| No::Wrong(self.look.thing.trouble(&error)))?;
            if !isin(self) {
                return Err(self.look.wrong("got shorter while it was read"));
            }
        }
        let start = (from - self.from) as usize;
        Ok(&self.held[start..start + long as usize])
    }
}

/// What the app can ask. All places are counted from 0.
#[derive(Deserialize)]
#[serde(tag = "is", rename_all = "snake_case", deny_unknown_fields)]
enum Ask {
    /// The part of a plane from row to row and from column to column, in at most so many places
    /// down and across.
    Window {
        of: Of,
        rows: [u64; 2],
        columns: [u64; 2],
        most: [u64; 2],
        /// Whether the average of each place is of use.
        #[serde(default)]
        mean: bool,
    },
    /// What stands in all of a plane.
    Sum { of: Of },
    /// The same for all planes together.
    All,
    /// One number, with all of its digits.
    Place { at: Vec<u64> },
}

/// Which plane: its two directions, and the place in each of the others.
#[derive(Debug, Clone, PartialEq, Eq, Deserialize)]
#[serde(deny_unknown_fields)]
struct Of {
    down: usize,
    across: usize,
    /// One for each direction. Those of the plane itself do not count.
    at: Vec<u64>,
}

impl Of {
    /// The same plane is the same question, whatever stands where it does not count.
    fn plain(mut self) -> Self {
        for axis in [self.down, self.across] {
            if let Some(at) = self.at.get_mut(axis) {
                *at = 0;
            }
        }
        self
    }
}

/// No window has more places in one direction. A summary of a whole plane has as many, so no
/// window that shows all of it has to read it again.
const MOST: u64 = 1024;

/// Up to so many numbers come as they are, and not only as exactly as a colour needs.
const FEW: u64 = 4096;

pub(super) fn read(look: &Look<'_>, field: &Field) -> Result<Value, No> {
    match look.asked()? {
        Ask::Window {
            of,
            rows,
            columns,
            most,
            mean,
        } => window(look, field, of.plain(), rows, columns, most, mean),
        Ask::Sum { of } => {
            let of = of.plain();
            let plane = field.plane(look, &of)?;
            let all = whole(look, field)?;
            if let Some(known) = all.of(&of) {
                return Ok(json!(known.sum));
            }
            look.may_read(field.work(&plane, 0..plane.rows, 0..plane.columns))?;
            let made = Arc::new(Whole::of(look, field, &plane)?);
            all.add(of, made.clone());
            Ok(json!(made.sum))
        }
        Ask::All => {
            let sum = look.kept(
                "all planes",
                |sum: &Sum| size_of_val(sum) + 4096,
                || {
                    look.may_read(field.there * field.kind.size())?;
                    let line = Plane {
                        base: 0,
                        rows: 1,
                        columns: field.all,
                        down: field.all,
                        across: 1,
                    };
                    Ok(Whole::of(look, field, &line)?.sum)
                },
            )?;
            Ok(json!(*sum))
        }
        Ask::Place { at } => {
            let place = field.place(look, &at, &[])?;
            if place >= field.there {
                return Ok(json!({ "value": null, "words": null, "odd": "missing" }));
            }
            let size = field.kind.size();
            let bytes = look.thing.part(field.at + place * size, size)?;
            let mut value = Vec::new();
            field.decode(&bytes, 1, &mut value);
            let value = value.first().copied().unwrap_or(f64::NAN);
            let odd = match value {
                _ if value.is_nan() => Some("nan"),
                _ if value == f64::INFINITY => Some("above"),
                _ if value == f64::NEG_INFINITY => Some("below"),
                _ => None,
            };
            let finite = value.is_finite().then_some(value);
            Ok(json!({ "value": finite, "words": field.words(&bytes), "odd": odd }))
        }
    }
}

fn window(
    look: &Look<'_>,
    field: &Field,
    of: Of,
    rows: [u64; 2],
    columns: [u64; 2],
    most: [u64; 2],
    has_mean: bool,
) -> Result<Value, No> {
    let plane = field.plane(look, &of)?;
    let (step_down, rows) = steps(rows, plane.rows, most[0]);
    let (step_across, columns) = steps(columns, plane.columns, most[1]);
    let step = [step_down, step_across];
    let known = whole(look, field)?.of(&of);
    let known = known.filter(|one| (0..2).all(|way| one.grid.step[way] <= step[way]));
    let grid = match (&known, step) {
        (Some(known), step) if step != [1, 1] => known.grid.coarser(rows, columns, step),
        _ => {
            look.may_read(field.work(&plane, rows.clone(), columns.clone()))?;
            let few = (rows.end - rows.start).saturating_mul(columns.end - columns.start);
            let mut grid = Counting::new(rows.clone(), columns.clone(), step);
            let mut exact = (step == [1, 1] && few <= FEW).then(|| vec![f64::NAN; few as usize]);
            field.each(look, &plane, rows, columns, &mut |run| {
                grid.add(&run);
                if let Some(exact) = &mut exact {
                    for (i, value) in run.values.iter().enumerate() {
                        exact[grid.place(&run, i)] = *value;
                    }
                }
            })?;
            let mut said = grid.done().said(has_mean);
            if let Some(exact) = exact {
                said["values"] = json!(pack(&exact, |one| one.to_le_bytes()));
            }
            return Ok(said);
        }
    };
    Ok(grid.said(has_mean))
}

/// How many numbers are one place, so that at most so many places are needed, and the part made
/// wider until it begins and ends with a place.
fn steps(part: [u64; 2], all: u64, most: u64) -> (u64, Range<u64>) {
    let to = part[1].min(all);
    let from = part[0].min(to);
    let most = most.clamp(1, MOST);
    let mut step = 1u64;
    while (to - from).div_ceil(step) > most {
        // So large that the next one would be too large for a number is one place for all of it.
        step = step.saturating_mul(2);
    }
    let from = from / step * step;
    (step, from..to.div_ceil(step).saturating_mul(step).min(all))
}

fn pack<T: Copy, const N: usize>(all: &[T], bytes: fn(T) -> [u8; N]) -> String {
    let all: Vec<u8> = all.iter().flat_map(|one| bytes(*one)).collect();
    STANDARD.encode(all)
}

/// What can be in a place besides numbers.
const NAN: u8 = 1;
const ENDLESS: u8 = 2;
const MISSING: u8 = 4;
/// There is no number at all.
const EMPTY: u8 = 8;

/// Places beside and below each other, and what is in each of them.
struct Grid {
    /// The first row and column, and how many of them are one place.
    from: [u64; 2],
    step: [u64; 2],
    high: usize,
    wide: usize,
    low: Vec<f32>,
    top: Vec<f32>,
    mean: Vec<f32>,
    /// How many numbers each average is of.
    known: Vec<u32>,
    odd: Vec<u8>,
}

/// As exact as a colour needs. A number that is too large for it is as large as it can be.
fn short(value: f64) -> f32 {
    value.clamp(f64::from(f32::MIN), f64::from(f32::MAX)) as f32
}

impl Grid {
    fn said(&self, has_mean: bool) -> Value {
        let numbers = |all: &[f32]| pack(all, f32::to_le_bytes);
        let mut said = json!({
            "from": self.from,
            "step": self.step,
            "high": self.high,
            "wide": self.wide,
            "low": numbers(&self.low),
            "odd": STANDARD.encode(&self.odd),
        });
        // With one number in each place, the others are the same.
        if self.step != [1, 1] {
            said["top"] = json!(numbers(&self.top));
            if has_mean {
                said["mean"] = json!(numbers(&self.mean));
            }
        }
        said
    }

    /// A part of it with larger places. `step` is never finer than its own.
    fn coarser(&self, rows: Range<u64>, columns: Range<u64>, step: [u64; 2]) -> Self {
        let size =
            |range: &Range<u64>, step: u64| (range.end - range.start).div_ceil(step) as usize;
        let (high, wide) = (size(&rows, step[0]), size(&columns, step[1]));
        let (by_down, by_across) = (
            (step[0] / self.step[0]) as usize,
            (step[1] / self.step[1]) as usize,
        );
        let (first_row, first_column) = (
            (rows.start / self.step[0]) as usize,
            (columns.start / self.step[1]) as usize,
        );
        let mut all = Self {
            from: [rows.start, columns.start],
            step,
            high,
            wide,
            low: Vec::with_capacity(high * wide),
            top: Vec::with_capacity(high * wide),
            mean: Vec::with_capacity(high * wide),
            known: Vec::with_capacity(high * wide),
            odd: Vec::with_capacity(high * wide),
        };
        for row in 0..high {
            let down = first_row + row * by_down;
            let down = down..(down + by_down).min(self.high);
            for column in 0..wide {
                let across = first_column + column * by_across;
                let across = across..(across + by_across).min(self.wide);
                let (mut low, mut top) = (f32::INFINITY, f32::NEG_INFINITY);
                let (mut sum, mut known, mut odd) = (0.0, 0u64, 0);
                for line in down.clone() {
                    for place in line * self.wide + across.start..line * self.wide + across.end {
                        odd |= self.odd[place] & !EMPTY;
                        if self.odd[place] & EMPTY != 0 {
                            continue;
                        }
                        low = low.min(self.low[place]);
                        top = top.max(self.top[place]);
                        sum += f64::from(self.mean[place]) * f64::from(self.known[place]);
                        known += u64::from(self.known[place]);
                    }
                }
                let is_empty = known == 0;
                all.low.push(if is_empty { 0.0 } else { low });
                all.top.push(if is_empty { 0.0 } else { top });
                all.mean.push(if is_empty {
                    0.0
                } else {
                    (sum / known as f64) as f32
                });
                all.known.push(known.min(u64::from(u32::MAX)) as u32);
                all.odd.push(if is_empty { odd | EMPTY } else { odd });
            }
        }
        all
    }
}

/// A grid while its numbers come in.
struct Counting {
    rows: Range<u64>,
    columns: Range<u64>,
    step: [u64; 2],
    high: usize,
    wide: usize,
    low: Vec<f32>,
    top: Vec<f32>,
    sum: Vec<f64>,
    known: Vec<u32>,
    /// How many came, also those that are no number.
    came: Vec<u32>,
    odd: Vec<u8>,
}

impl Counting {
    fn new(rows: Range<u64>, columns: Range<u64>, step: [u64; 2]) -> Self {
        let size =
            |range: &Range<u64>, step: u64| (range.end - range.start).div_ceil(step) as usize;
        let (high, wide) = (size(&rows, step[0]), size(&columns, step[1]));
        let many = high * wide;
        Self {
            rows,
            columns,
            step,
            high,
            wide,
            low: vec![f32::INFINITY; many],
            top: vec![f32::NEG_INFINITY; many],
            sum: vec![0.0; many],
            known: vec![0; many],
            came: vec![0; many],
            odd: vec![0; many],
        }
    }

    /// In which place a number of a run is.
    fn place(&self, run: &Run<'_>, at: usize) -> usize {
        let (row, column) = match run.is_down {
            true => (run.row + at as u64, run.column),
            false => (run.row, run.column + at as u64),
        };
        let down = ((row - self.rows.start) / self.step[0]) as usize;
        down * self.wide + ((column - self.columns.start) / self.step[1]) as usize
    }

    fn add(&mut self, run: &Run<'_>) {
        let (step, on) = match run.is_down {
            true => (self.step[0], self.wide),
            false => (self.step[1], 1),
        };
        let first = match run.is_down {
            true => run.row - self.rows.start,
            false => run.column - self.columns.start,
        };
        let mut place = self.place(run, 0);
        let mut rest = run.values;
        // The first place can have begun with the run before.
        let mut room = (step - first % step) as usize;
        while !rest.is_empty() {
            let (own, next) = rest.split_at(room.min(rest.len()));
            let mut line = Line::EMPTY;
            for value in own {
                line.add(*value);
            }
            if line.known > 0 {
                self.low[place] = self.low[place].min(short(line.low));
                self.top[place] = self.top[place].max(short(line.high));
                self.sum[place] += line.sum;
                self.known[place] = self.known[place].saturating_add(line.known as u32);
            }
            if line.known < own.len() as u64 {
                for value in own.iter().filter(|one| !one.is_finite()) {
                    self.odd[place] |= if value.is_nan() { NAN } else { ENDLESS };
                }
            }
            self.came[place] = self.came[place].saturating_add(own.len() as u32);
            place += on;
            room = step as usize;
            rest = next;
        }
    }

    fn done(mut self) -> Grid {
        for row in 0..self.high {
            let left = self.rows.end - self.rows.start - row as u64 * self.step[0];
            for column in 0..self.wide {
                let place = row * self.wide + column;
                let beside = self.columns.end - self.columns.start - column as u64 * self.step[1];
                let should = left
                    .min(self.step[0])
                    .saturating_mul(beside.min(self.step[1]));
                if u64::from(self.came[place]) < should.min(u64::from(u32::MAX)) {
                    self.odd[place] |= MISSING;
                }
                if self.known[place] == 0 {
                    self.odd[place] |= EMPTY;
                    (self.low[place], self.top[place]) = (0.0, 0.0);
                }
            }
        }
        let mean = self.sum.iter().zip(&self.known);
        let mean = mean.map(|(sum, known)| short(sum / f64::from((*known).max(1))));
        Grid {
            from: [self.rows.start, self.columns.start],
            step: self.step,
            high: self.high,
            wide: self.wide,
            mean: mean.collect(),
            known: self.known,
            low: self.low,
            top: self.top,
            odd: self.odd,
        }
    }
}

/// The planes that somebody looked at last, for going back and forth between them.
struct Wholes {
    all: Mutex<Vec<(Of, Arc<Whole>)>>,
    /// So much memory they may take together.
    room: usize,
}

const MOST_WHOLES: usize = 64 * 1024 * 1024;

/// So many places has the summary of a plane at most, if the file has so many numbers. Whatever it
/// says it has, nobody takes memory for more.
fn enough(there: u64) -> u64 {
    there.max(4096)
}

fn whole(look: &Look<'_>, field: &Field) -> Result<Arc<Wholes>, No> {
    let room = enough(field.there).saturating_mul(20) + 8192;
    let room = room.min(MOST_WHOLES as u64) as usize;
    let make = || {
        Ok(Wholes {
            all: Mutex::new(Vec::new()),
            room,
        })
    };
    look.kept("planes", |all: &Wholes| all.room, make)
}

impl Wholes {
    fn of(&self, of: &Of) -> Option<Arc<Whole>> {
        let all = self.all.lock().unwrap_or_else(PoisonError::into_inner);
        let found = all.iter().find(|(one, _)| one == of);
        found.map(|(_, whole)| Arc::clone(whole))
    }

    /// The oldest ones go when there is no more room, but never the new one.
    fn add(&self, of: Of, whole: Arc<Whole>) {
        let mut all = self.all.lock().unwrap_or_else(PoisonError::into_inner);
        all.retain(|(one, _)| *one != of);
        all.push((of, whole));
        let mut size: usize = all.iter().map(|(_, one)| one.size()).sum();
        while size > self.room && all.len() > 1 {
            size -= all.remove(0).1.size();
        }
    }
}

/// All of a plane: small, and what stands in it.
struct Whole {
    grid: Grid,
    sum: Sum,
}

/// Up to so many numbers are put in order to find the middle ones. Of more, some of each part of
/// the plane stand for the others, and the app says so.
const MOST_SORTED: u64 = 4_000_000;

/// The picture of the spread has so many places.
const BARS: usize = 120;

#[derive(Debug, Serialize)]
struct Sum {
    /// The lowest, the highest and the average, and where the first two stand.
    low: Option<f64>,
    high: Option<f64>,
    mean: Option<f64>,
    low_at: Option<[u64; 2]>,
    high_at: Option<[u64; 2]>,
    /// Between these two are 98 of 100.
    middle: Option<[f64; 2]>,
    /// How many are in each of these parts, from the lowest to the highest and in the middle.
    spread: Vec<u64>,
    spread_middle: Vec<u64>,
    /// So many of them were put in order for the last three.
    sorted: u64,
    /// How many there are of each.
    numbers: u64,
    nan: u64,
    above: u64,
    below: u64,
    missing: u64,
    /// The first place without a number.
    odd_at: Option<[u64; 2]>,
    /// The rows and columns that are not like the others, the most unusual ones first.
    rows: Vec<Unusual>,
    columns: Vec<Unusual>,
}

impl Whole {
    fn size(&self) -> usize {
        size_of::<Self>() + self.grid.odd.len() * 17 + 4096
    }

    fn of(look: &Look<'_>, field: &Field, plane: &Plane) -> Result<Self, No> {
        let mut most = MOST;
        while plane.rows.min(most) * plane.columns.min(most) > enough(field.there) {
            most /= 2;
        }
        let (step_down, rows) = steps([0, plane.rows], plane.rows, most);
        let (step_across, columns) = steps([0, plane.columns], plane.columns, most);
        let mut grid = Counting::new(rows.clone(), columns.clone(), [step_down, step_across]);
        let mut sum = Summing::new(plane, field.there);
        field.each(look, plane, rows, columns, &mut |run| {
            grid.add(&run);
            sum.add(&run);
        })?;
        Ok(Self {
            grid: grid.done(),
            sum: sum.done(plane),
        })
    }
}

/// What is known of one row or one column.
#[derive(Debug, Clone, Copy)]
struct Line {
    sum: f64,
    known: u64,
    low: f64,
    high: f64,
}

impl Line {
    const EMPTY: Self = Self {
        sum: 0.0,
        known: 0,
        low: f64::INFINITY,
        high: f64::NEG_INFINITY,
    };

    /// A number, or nothing if it is none.
    fn add(&mut self, value: f64) {
        if value.is_finite() {
            self.sum += value;
            self.known += 1;
            self.low = self.low.min(value);
            self.high = self.high.max(value);
        }
    }
}

/// A row or a column that is not like the others.
#[derive(Debug, Serialize, PartialEq)]
struct Unusual {
    at: u64,
    /// `high` and `low` are about its average, `same` has only one value, and `none` no number.
    why: &'static str,
    mean: Option<f64>,
}

/// Of more rows or columns than that, nobody asks which ones are unusual.
const MOST_LINES: u64 = 1_000_000;

struct Summing {
    low: End,
    high: End,
    sum: f64,
    numbers: u64,
    nan: u64,
    above: u64,
    below: u64,
    odd_at: Option<[u64; 2]>,
    rows: Vec<Line>,
    columns: Vec<Line>,
    some: Vec<f64>,
    /// One of so many is put in order, and how many come before the next one of them.
    every: u64,
    until: u64,
    dice: u64,
}

impl Summing {
    fn new(plane: &Plane, there: u64) -> Self {
        // Nobody takes memory for rows that the file only says it has.
        let most = MOST_LINES.min(there);
        let lines = |many: u64, others: u64| match many <= most && many > 2 && others > 1 {
            true => vec![Line::EMPTY; many as usize],
            false => Vec::new(),
        };
        Self {
            low: End::of(false),
            high: End::of(true),
            sum: 0.0,
            numbers: 0,
            nan: 0,
            above: 0,
            below: 0,
            odd_at: None,
            rows: lines(plane.rows, plane.columns),
            columns: lines(plane.columns, plane.rows),
            some: Vec::new(),
            // Of a file that ends early, only what is there can be one of them.
            every: (plane.rows.saturating_mul(plane.columns))
                .min(there)
                .div_ceil(MOST_SORTED)
                .max(1),
            until: 0,
            dice: 0x9e37_79b9_7f4a_7c15,
        }
    }

    fn add(&mut self, run: &Run<'_>) {
        let mut own = Line::EMPTY;
        for value in run.values {
            own.add(*value);
        }
        if own.known > 0 {
            self.low.add(run, own.low);
            self.high.add(run, own.high);
        }
        self.sum += own.sum;
        self.numbers += own.known;
        if own.known < run.values.len() as u64 {
            self.add_odd(run);
        }
        let long = run.values.len() as u64;
        while self.until < long {
            let value = run.values[self.until as usize];
            if value.is_finite() {
                self.some.push(value);
            }
            self.until += 1 + self.wait();
        }
        self.until -= long;
        self.add_lines(run, own);
    }

    fn add_odd(&mut self, run: &Run<'_>) {
        for (i, value) in run.values.iter().enumerate() {
            *match value {
                _ if value.is_finite() => continue,
                _ if value.is_nan() => &mut self.nan,
                _ if *value > 0.0 => &mut self.above,
                _ => &mut self.below,
            } += 1;
            self.odd_at.get_or_insert_with(|| run.place(i));
        }
    }

    /// Not always the same number of them, because a plane can have a pattern that repeats.
    fn wait(&mut self) -> u64 {
        if self.every == 1 {
            return 0;
        }
        self.dice ^= self.dice << 13;
        self.dice ^= self.dice >> 7;
        self.dice ^= self.dice << 17;
        self.dice % (2 * self.every - 1)
    }

    fn add_lines(&mut self, run: &Run<'_>, all: Line) {
        let (own, others, line, first) = match run.is_down {
            true => (&mut self.columns, &mut self.rows, run.column, run.row),
            false => (&mut self.rows, &mut self.columns, run.row, run.column),
        };
        if let Some(own) = own.get_mut(line as usize) {
            own.sum += all.sum;
            own.known += all.known;
            own.low = own.low.min(all.low);
            own.high = own.high.max(all.high);
        }
        if let Some(others) = others.get_mut(first as usize..) {
            let both = others.iter_mut().zip(run.values);
            both.for_each(|(other, value)| other.add(*value));
        }
    }

    fn done(mut self, plane: &Plane) -> Sum {
        let has = self.numbers > 0;
        let (low, high) = (self.low.value, self.high.value);
        let some = &mut self.some;
        some.sort_unstable_by(f64::total_cmp);
        let at = |share: f64| {
            let last = some.len().saturating_sub(1);
            some.get((last as f64 * share).round() as usize).copied()
        };
        let middle = at(0.01).zip(at(0.99));
        let middle = middle.map(|(from, to)| [from, to]);
        let all = plane.rows.saturating_mul(plane.columns);
        let came = self.numbers + self.nan + self.above + self.below;
        Sum {
            low: has.then_some(low),
            high: has.then_some(high),
            mean: has
                .then_some(self.sum / self.numbers as f64)
                .filter(|one| one.is_finite()),
            low_at: self.low.at,
            high_at: self.high.at,
            middle,
            spread: spread(some, low, high),
            spread_middle: middle.map_or(Vec::new(), |[from, to]| spread(some, from, to)),
            sorted: some.len() as u64,
            numbers: self.numbers,
            nan: self.nan,
            above: self.above,
            below: self.below,
            missing: all - came,
            odd_at: self.odd_at,
            rows: unusual(&self.rows, plane.columns),
            columns: unusual(&self.columns, plane.rows),
        }
    }
}

fn spread(some: &[f64], from: f64, to: f64) -> Vec<u64> {
    let mut bars = vec![0; BARS];
    // Halves, because the whole way can be longer than any number.
    let long = to / 2.0 - from / 2.0;
    for value in some.iter().filter(|one| (from..=to).contains(*one)) {
        let share = match long > 0.0 {
            true => (value / 2.0 - from / 2.0) / long,
            false => 0.5,
        };
        bars[((share * BARS as f64) as usize).min(BARS - 1)] += 1;
    }
    bars
}

/// If nearly all lines have the same average, each other one is unusual. That is how far the nearest
/// of those is away from `middle`.
fn least_of_few(away: &[f64], middle: f64) -> Option<f64> {
    // A sum of the same numbers in another order can have another last digit.
    let others = away
        .iter()
        .copied()
        .filter(|one| *one > middle.abs() * 1e-9);
    let is_few = others.clone().count() * 20 <= away.len();
    others.min_by(f64::total_cmp).filter(|_| is_few)
}

/// Those whose average is far from that of the others, counted in how far an average usually is
/// from the middle one, and those with only one value or none while others have more.
fn unusual(lines: &[Line], each: u64) -> Vec<Unusual> {
    const FAR: f64 = 6.0;
    const MOST_SHOWN: usize = 6;
    if lines.len() < 5 || each < 2 {
        return Vec::new();
    }
    let mean = |line: &Line| (line.known > 0).then(|| line.sum / line.known as f64);
    let mut means: Vec<f64> = lines.iter().filter_map(mean).collect();
    if means.is_empty() {
        return Vec::new();
    }
    let middle_of = |all: &mut Vec<f64>| {
        let half = all.len() / 2;
        *all.select_nth_unstable_by(half, f64::total_cmp).1
    };
    let middle = middle_of(&mut means);
    let mut away: Vec<f64> = means.iter().map(|one| (one - middle).abs()).collect();
    let usual = match middle_of(&mut away) {
        0.0 => least_of_few(&away, middle).unwrap_or(0.0) / (2.0 * FAR),
        usual => usual,
    };
    let is_flat = |line: &Line| line.known > 1 && line.low == line.high;
    // Where many are flat, such as at the edge of a scan, one more of them is not unusual.
    let flat_is_rare = lines.iter().filter(|line| is_flat(line)).count() * 20 <= lines.len();
    let none_is_rare = (lines.len() - means.len()) * 20 <= lines.len();
    let mut found = Vec::new();
    for (at, line) in lines.iter().enumerate() {
        let at = at as u64;
        let mean = mean(line);
        let far = mean.map_or(0.0, |mean| (mean - middle) / usual);
        let one = match mean {
            None if none_is_rare => Some(("none", f64::INFINITY)),
            Some(_) if is_flat(line) && flat_is_rare => Some(("same", f64::MAX)),
            Some(_) if usual > 0.0 && far > FAR => Some(("high", far)),
            Some(_) if usual > 0.0 && far < -FAR => Some(("low", -far)),
            _ => None,
        };
        if let Some((why, far)) = one {
            found.push((far, Unusual { at, why, mean }));
        }
    }
    found.sort_by(|(one, a), (other, b)| other.total_cmp(one).then(a.at.cmp(&b.at)));
    found.truncate(MOST_SHOWN);
    found.into_iter().map(|(_, one)| one).collect()
}

#[cfg(test)]
pub(super) mod tests {
    use super::super::kept_now;
    use super::*;
    use crate::things::Thing;

    /// How much memory the planes of a file are said to take, and how much they take.
    pub(crate) fn kept(thing: &Thing) -> (usize, usize) {
        let all = kept_now();
        let own = all.0.iter().filter(|one| one.of.path == thing.path);
        own.fold((0, 0), |(counted, real), one| {
            let wholes = one.made.downcast_ref::<Wholes>().expect("planes");
            let own = wholes.all.lock().unwrap_or_else(PoisonError::into_inner);
            let size: usize = own.iter().map(|(_, one)| one.size()).sum();
            (counted + one.bytes, real + size)
        })
    }

    #[test]
    fn nothing_is_read_ahead_between_numbers_that_lie_far_apart() {
        let way = |step, next, along| Way {
            is_down: false,
            lines: 0..100,
            along: 0..along,
            next,
            step,
        };
        assert_eq!(way(1, 1000, 1000).ahead(4), PIECE as u64);
        assert_eq!(way(1, 1_000_000, 40).ahead(4), 0, "only a part of each row");
        // Every page of these is counted alone, so no more than that may be read.
        assert_eq!(way(10_000, 1_000_000, 100).ahead(4), 0);
    }
}
