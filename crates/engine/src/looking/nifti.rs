//! NIfTI-1, in which scans of a head or a body are kept: numbers in three directions, how large
//! each step is, and where left, front and top are. Here is how to read the one that is a single
//! file and not compressed.

use serde_json::{Value, json};

use super::plane::{self, Field, Kind, Said};
use super::{Is, Look, No, Reader, Shape};

pub(super) const READER: Reader = Reader {
    kind: "scan",
    words: "a scan in slices",
    shape: Shape::Plane,
    is: |thing| match thing.start.get(344..348) {
        Some(b"n+1\0" | b"ni1\0") => Is::Sure("it begins like a NIfTI scan"),
        _ => Is::No,
    },
    about: |look| {
        let (field, more) = open(look)?;
        let mut about = field.about();
        if let (Some(about), Value::Object(more)) = (about.as_object_mut(), more) {
            about.extend(more);
        }
        Ok(about)
    },
    read: |look| plane::read(look, &open(look)?.0),
};

/// The numbers of a header, in the order of bytes that its first one tells.
struct Header<'a> {
    bytes: &'a [u8],
    is_big: bool,
}

/// So long is every one of them.
const LONG: usize = 348;

impl<'a> Header<'a> {
    fn of(bytes: &'a [u8]) -> Option<Self> {
        let bytes = bytes.get(..LONG)?;
        let first = *bytes.first_chunk()?;
        let is_big = i32::from_be_bytes(first) == LONG as i32;
        (is_big || i32::from_le_bytes(first) == LONG as i32).then_some(Self { bytes, is_big })
    }

    /// Every place in here is written in the code and lies within the header.
    fn raw<const N: usize>(&self, at: usize) -> [u8; N] {
        let mut own = [0; N];
        own.copy_from_slice(&self.bytes[at..at + N]);
        if self.is_big {
            own.reverse();
        }
        own
    }

    fn whole(&self, at: usize) -> i16 {
        i16::from_le_bytes(self.raw(at))
    }

    fn part(&self, at: usize) -> f64 {
        f64::from(f32::from_le_bytes(self.raw(at)))
    }
}

fn open(look: &Look<'_>) -> Result<(Field, Value), No> {
    let header = Header::of(&look.thing.start)
        .ok_or_else(|| look.wrong("has a header that nothing here understands"))?;
    if header.bytes[344..].starts_with(b"ni1") {
        return Err(look.wrong("says only what the scan is. Its numbers are in another file"));
    }
    let many = header.whole(40);
    if !(1..=7).contains(&many) {
        return Err(look.wrong("says that it has a number of directions that cannot be"));
    }
    let mut shape = Vec::new();
    for axis in 1..=many as usize {
        let long = u64::try_from(header.whole(40 + 2 * axis))
            .ok()
            .filter(|long| *long > 0);
        shape.push(long.ok_or_else(|| look.wrong("has a direction without any numbers"))?);
    }
    // Many programs write all of them, also those with only one step.
    while shape.len() > 2 && shape.last() == Some(&1) {
        shape.pop();
    }
    if shape.len() < 2 {
        return Err(look.wrong("has numbers in only one direction"));
    }
    let kind = match header.whole(70) {
        2 => Kind::U8,
        4 => Kind::I16,
        8 => Kind::I32,
        16 => Kind::F32,
        64 => Kind::F64,
        256 => Kind::I8,
        512 => Kind::U16,
        768 => Kind::U32,
        1024 => Kind::I64,
        1280 => Kind::U64,
        128 | 2304 => return Err(look.wrong("has colours and no plain numbers")),
        32 | 1792 | 2048 => return Err(look.wrong("has complex numbers, which do not show here")),
        other => {
            let why = format!("has numbers of the type {other}, which nothing here knows");
            return Err(look.wrong(&why));
        }
    };
    let at = header.part(108);
    let is_there = at >= LONG as f64 && at <= look.thing.bytes as f64;
    if !is_there {
        return Err(look.wrong("says that its numbers begin where they cannot be"));
    }
    let (by, plus) = (header.part(112), header.part(116));
    // With nothing to multiply with, the numbers are as they stand there.
    let is_scaled = by != 0.0 && by.is_finite() && plus.is_finite() && (by, plus) != (1.0, 0.0);
    let more = json!({
        "sides": sides(&header, shape.len()),
        "unit": match header.bytes[123] & 7 { 1 => Some("m"), 2 => Some("mm"), 3 => Some("µm"), _ => None },
        "time_unit": match header.bytes[123] & 56 { 8 => Some("s"), 16 => Some("ms"), 24 => Some("µs"), _ => None },
    });
    let field = Field::new(
        look,
        Said {
            at: at as u64,
            kind,
            is_big: header.is_big,
            shape,
            is_first_fast: true,
            scale: is_scaled.then_some((by, plus)),
        },
    )?;
    Ok((field, more))
}

/// For each direction: how large a step is, and from which side of the body it goes to which one,
/// if the file says that.
fn sides(header: &Header<'_>, many: usize) -> Vec<Value> {
    /// The first direction of a body goes to its right, the second to the front, the third up.
    const BODY: [[&str; 2]; 3] = [["left", "right"], ["back", "front"], ["bottom", "top"]];
    let ways = ways(header);
    let side = |axis: usize| {
        let step = header.part(76 + 4 * (axis + 1)).abs();
        let step = Some(step).filter(|step| step.is_finite() && *step > 0.0);
        let way = ways.and_then(|ways| ways.get(axis).copied());
        let (from, to) = way.map_or((None, None), |(body, is_back)| {
            let [from, to] = BODY[body];
            match is_back {
                true => (Some(to), Some(from)),
                false => (Some(from), Some(to)),
            }
        });
        json!({ "step": step, "from": from, "to": to })
    };
    (0..many).map(side).collect()
}

/// To which direction of the body each of the three belongs, and whether it goes the other way.
/// A head can be tilted in the scanner, so it is the one that fits best.
fn ways(header: &Header<'_>) -> Option<[(usize, bool); 3]> {
    let turned = turned(header)?;
    let strong = |axis: usize, body: usize| {
        let long = (0..3)
            .map(|one| turned[one][axis].powi(2))
            .sum::<f64>()
            .sqrt();
        turned[body][axis].abs() / long
    };
    const ORDERS: [[usize; 3]; 6] = [
        [0, 1, 2],
        [0, 2, 1],
        [1, 0, 2],
        [1, 2, 0],
        [2, 0, 1],
        [2, 1, 0],
    ];
    let fits = |order: &[usize; 3]| (0..3).map(|axis| strong(axis, order[axis])).sum::<f64>();
    let best = ORDERS
        .iter()
        .max_by(|one, other| fits(one).total_cmp(&fits(other)))?;
    // Also if a direction has no length at all.
    let is_clear = fits(best).is_finite() && fits(best) > 1.5;
    let way = |axis: usize| (best[axis], turned[best[axis]][axis] < 0.0);
    is_clear.then(|| [way(0), way(1), way(2)])
}

/// For each direction of the body, how far each direction of the file goes there. A file can say
/// it in two ways, or not at all.
fn turned(header: &Header<'_>) -> Option<[[f64; 3]; 3]> {
    if header.whole(254) > 0 {
        let row = |at: usize| [header.part(at), header.part(at + 4), header.part(at + 8)];
        return Some([row(280), row(296), row(312)]);
    }
    if header.whole(252) <= 0 {
        return None;
    }
    let (b, c, d) = (header.part(256), header.part(260), header.part(264));
    let a = (1.0 - b * b - c * c - d * d).max(0.0).sqrt();
    let last = if header.part(76) < 0.0 { -1.0 } else { 1.0 };
    Some([
        [
            a * a + b * b - c * c - d * d,
            2.0 * (b * c - a * d),
            last * 2.0 * (b * d + a * c),
        ],
        [
            2.0 * (b * c + a * d),
            a * a + c * c - b * b - d * d,
            last * 2.0 * (c * d - a * b),
        ],
        [
            2.0 * (b * d - a * c),
            2.0 * (c * d + a * b),
            last * (a * a + d * d - c * c - b * b),
        ],
    ])
}

#[cfg(test)]
mod tests {
    use super::super::npy::tests::numbers;
    use super::super::testing::{ask, seen};
    use super::*;

    /// A header with the numbers that somebody wants in it, then the numbers of the scan.
    fn scan(shape: &[i16], kind: i16, numbers: &[u8], more: &[(usize, &[u8])]) -> Vec<u8> {
        let mut file = vec![0; 352];
        let mut put = |at: usize, bytes: &[u8]| file[at..at + bytes.len()].copy_from_slice(bytes);
        put(0, &348i32.to_le_bytes());
        put(40, &(shape.len() as i16).to_le_bytes());
        for (axis, long) in shape.iter().enumerate() {
            put(42 + 2 * axis, &long.to_le_bytes());
        }
        put(70, &kind.to_le_bytes());
        for (axis, step) in [1f32, 0.5, 0.5, 3.0].iter().enumerate() {
            put(76 + 4 * axis, &step.to_le_bytes());
        }
        put(108, &352f32.to_le_bytes());
        put(123, &[2 | 8]);
        put(344, b"n+1\0");
        for (at, bytes) in more {
            put(*at, bytes);
        }
        file.extend(numbers);
        file
    }

    fn floats(all: &[f32]) -> Vec<u8> {
        all.iter().flat_map(|one| one.to_le_bytes()).collect()
    }

    /// From above: the first direction across and the second one down.
    fn above(depth: u64) -> Value {
        json!({ "is": "window", "of": { "down": 1, "across": 0, "at": [0, 0, depth] },
            "rows": [0, 9], "columns": [0, 9], "most": [9, 9] })
    }

    #[test]
    fn a_scan_has_slices_with_a_size_and_sides() {
        // To the left, to the front, up.
        let way = floats(&[-0.5, 0., 0., 0., 0., 0.5, 0., 0., 0., 0., 3., 0.]);
        let own: Vec<u8> = (0..24).collect();
        let more: [(usize, &[u8]); 4] = [
            (254, &[1]),
            (280, &way),
            (112, &2f32.to_le_bytes()),
            (116, &(-10f32).to_le_bytes()),
        ];
        let file = scan(&[2, 3, 4, 1], 2, &own, &more);
        let about = seen("a.nii", &file);
        assert_eq!(
            (&about["kind"], &about["shape"]),
            (&json!("scan"), &json!("plane"))
        );
        let about = &about["about"];
        assert_eq!(about["shape"], json!([2, 3, 4]));
        assert_eq!(about["scale"], json!([2., -10.]));
        assert_eq!(
            (&about["unit"], &about["time_unit"]),
            (&json!("mm"), &json!("s"))
        );
        assert_eq!(
            about["sides"],
            json!([
                { "step": 0.5, "from": "right", "to": "left" },
                { "step": 0.5, "from": "back", "to": "front" },
                { "step": 3.0, "from": "bottom", "to": "top" },
            ])
        );
        let got = ask("a", &file, above(1)).expect("a slice");
        assert_eq!(numbers(&got, "values"), [2., 4., 6., 8., 10., 12.]);
        // As it is measured, and as it stands in the file.
        let one = ask("a", &file, json!({ "is": "place", "at": [1, 0, 1] })).expect("one");
        assert_eq!(one, json!({ "value": 4., "words": "7", "odd": null }));
    }

    #[test]
    fn the_sides_can_come_from_a_turn() {
        // Half a turn around the way up: left and right, front and back change their places.
        let file = scan(
            &[2, 2, 2],
            2,
            &[0; 8],
            &[(252, &[1]), (264, &1f32.to_le_bytes())],
        );
        let sides = &seen("a", &file)["about"]["sides"];
        assert_eq!(
            (&sides[0]["from"], &sides[1]["from"]),
            (&json!("right"), &json!("front"))
        );
        assert_eq!(sides[2]["from"], "bottom");
        let unknown = scan(&[2, 2, 2], 2, &[0; 8], &[]);
        assert_eq!(
            seen("a", &unknown)["about"]["sides"][0],
            json!({ "step": 0.5, "from": null, "to": null })
        );
        let broken = scan(
            &[2, 2, 2],
            2,
            &[0; 8],
            &[(254, &[1]), (280, &floats(&[f32::NAN; 12]))],
        );
        assert_eq!(seen("a", &broken)["about"]["sides"][0]["from"], Value::Null);
    }

    #[test]
    fn a_scan_can_have_the_other_order_of_bytes() {
        let mut file = scan(&[2, 2], 4, &[], &[]);
        for (at, long) in [
            (0, 4),
            (40, 2),
            (42, 2),
            (44, 2),
            (70, 2),
            (80, 4),
            (84, 4),
            (108, 4),
        ] {
            file[at..at + long].reverse();
        }
        file.extend([1i16, -2, 3, 4].iter().flat_map(|one| one.to_be_bytes()));
        let ask = json!({ "is": "window", "of": { "down": 1, "across": 0, "at": [0, 0] },
            "rows": [0, 2], "columns": [0, 2], "most": [9, 9] });
        let got = super::super::testing::ask("a", &file, ask).expect("a slice");
        assert_eq!(numbers(&got, "values"), [1., -2., 3., 4.]);
    }

    #[test]
    fn a_broken_scan_says_what_is_wrong() {
        let wrong = |shape: &[i16], kind: i16, more: &[(usize, &[u8])]| match ask(
            "a",
            &scan(shape, kind, &[0; 64], more),
            above(0),
        ) {
            Err(No::Wrong(why)) => why,
            other => panic!("{other:?}"),
        };
        assert!(wrong(&[2, -2, 2], 2, &[]).contains("a direction without any numbers"));
        assert!(wrong(&[2, 2, 2], 128, &[]).contains("has colours"));
        assert!(wrong(&[2, 2, 2], 77, &[]).contains("of the type 77"));
        assert!(wrong(&[2, 2, 2], 2, &[(40, &[99])]).contains("a number of directions"));
        assert!(wrong(&[9], 2, &[]).contains("only one direction"));
        assert!(wrong(&[2, 2, 2], 2, &[(344, b"ni1\0")]).contains("in another file"));
        assert!(wrong(&[2, 2, 2], 2, &[(0, &[9])]).contains("nothing here understands"));
        for at in [f32::NAN, -1., 0., 1e30, 5000.] {
            assert!(wrong(&[2, 2, 2], 2, &[(108, &at.to_le_bytes())]).contains("cannot be"));
        }
        // As many as a file can claim, with only a few of them there.
        let huge = scan(&[i16::MAX; 7], 64, &[0; 64], &[]);
        let ask =
            json!({ "is": "sum", "of": { "down": 1, "across": 0, "at": [0, 0, 0, 0, 0, 0, 0] } });
        super::super::testing::ask("a", &huge, ask).expect_err("more than a file can have");
    }
}
