//! NPY, in which NumPy keeps an array: tables of numbers, weights of a model, slices of a scan.
//! One with only one direction is a signal, and not for here.

use super::plane::{self, Field, Kind, Said};
use super::{Is, Look, No, Reader, Shape};
use crate::approval::visible;
use crate::things::Thing;

pub(super) const READER: Reader = Reader {
    kind: "numbers",
    words: "numbers in rows and columns",
    shape: Shape::Plane,
    is: |thing| {
        let Some(from) = thing.start.starts_with(MAGIC).then_some(thing) else {
            return Is::No;
        };
        // Whoever cannot be understood is for here too, to say what is wrong.
        match header_of(from) {
            Ok((_, header)) if header.shape.len() < 2 => Is::No,
            _ => Is::Sure("it begins like a NumPy array"),
        }
    },
    about: |look| Ok(field(look)?.about()),
    read: |look| plane::read(look, &field(look)?),
};

const MAGIC: &[u8] = b"\x93NUMPY";

/// No honest one is longer. NumPy itself reads up to 10,000.
const LONGEST: usize = 64 * 1024;

fn field(look: &Look<'_>) -> Result<Field, No> {
    let (at, header) = header_of(look.thing).map_err(|why| look.wrong(&why))?;
    if header.shape.len() < 2 {
        return Err(look.wrong("has numbers in only one direction"));
    }
    let said = Said {
        at,
        kind: header.kind,
        is_big: header.is_big,
        shape: header.shape,
        is_first_fast: header.is_first_fast,
        scale: None,
    };
    Field::new(look, said)
}

/// Where the numbers begin, and what stands before them.
pub(super) fn header_of(thing: &Thing) -> Result<(u64, Header), String> {
    if !thing.start.starts_with(MAGIC) {
        return Err("does not begin like an NPY file".to_owned());
    }
    let (at, head) = head(thing)?;
    Ok((at, Header::of(&head)?))
}

fn head(thing: &Thing) -> Result<(u64, Vec<u8>), String> {
    let cut = || "ends before its numbers begin".to_owned();
    let start = &thing.start[..];
    let version = *start.get(6).ok_or_else(cut)?;
    let long = |from: usize, bytes: usize| {
        let long = start.get(from..from + bytes)?.iter().rev();
        Some(long.fold(0usize, |long, byte| long << 8 | usize::from(*byte)))
    };
    let (from, long) = match version {
        1 => (10, long(8, 2).ok_or_else(cut)?),
        2 | 3 => (12, long(8, 4).ok_or_else(cut)?),
        _ => {
            return Err(format!(
                "is of version {version} of NPY, which nothing here knows"
            ));
        }
    };
    if long > LONGEST {
        return Err("says that its header is very long, so it is broken".to_owned());
    }
    let head = match start.get(from..from + long) {
        Some(head) => head.to_vec(),
        None => thing.part(from as u64, long as u64)?,
    };
    match head.len() == long {
        true => Ok(((from + long) as u64, head)),
        false => Err(cut()),
    }
}

/// What stands before the numbers, such as
/// `{'descr': '<f4', 'fortran_order': False, 'shape': (3, 4), }`.
#[derive(Debug, PartialEq, Eq)]
pub(super) struct Header {
    pub kind: Kind,
    pub is_big: bool,
    pub is_first_fast: bool,
    pub shape: Vec<u64>,
}

impl Header {
    fn of(head: &[u8]) -> Result<Self, String> {
        let odd = || "has a header that nothing here understands".to_owned();
        let head = String::from_utf8_lossy(head);
        let mut rest = Rest(&head);
        rest.takes('{').ok_or_else(odd)?;
        let (mut kind, mut is_first_fast, mut shape) = (None, None, None);
        while rest.takes('}').is_none() {
            let name = rest.word().ok_or_else(odd)?;
            rest.takes(':').ok_or_else(odd)?;
            match name {
                "descr" if rest.takes('[').is_some() => {
                    return Err("has a table of records, and only plain numbers show here. \
                        A step can take one of its columns"
                        .to_owned());
                }
                "descr" => kind = Some(kind_of(rest.word().ok_or_else(odd)?)?),
                "fortran_order" => is_first_fast = Some(rest.yes_or_no().ok_or_else(odd)?),
                "shape" => shape = Some(rest.shape().ok_or_else(odd)?),
                _ => return Err(odd()),
            }
            if rest.takes(',').is_none() {
                rest.takes('}').ok_or_else(odd)?;
                break;
            }
        }
        let (Some((kind, is_big)), Some(is_first_fast), Some(shape)) = (kind, is_first_fast, shape)
        else {
            return Err(odd());
        };
        Ok(Self {
            kind,
            is_big,
            is_first_fast,
            shape,
        })
    }
}

/// Such as `<f4`: the order of the bytes, the type, and its size.
fn kind_of(words: &str) -> Result<(Kind, bool), String> {
    let plain = words.trim_start_matches(['<', '>', '=', '|']);
    let kind = match plain {
        "b1" | "?" => Kind::Bool,
        "i1" => Kind::I8,
        "i2" => Kind::I16,
        "i4" => Kind::I32,
        "i8" => Kind::I64,
        "u1" => Kind::U8,
        "u2" => Kind::U16,
        "u4" => Kind::U32,
        "u8" => Kind::U64,
        "f2" => Kind::F16,
        "f4" => Kind::F32,
        "f8" => Kind::F64,
        _ => {
            return Err(match plain.chars().next() {
                Some('O') => "has Python objects in it. Reading them would run what they say, so \
                    nothing here does that"
                    .to_owned(),
                Some('c') => "has complex numbers. A step can save their size or their angle, \
                    which show here"
                    .to_owned(),
                Some('S' | 'U' | 'a') => "has words in it and no numbers".to_owned(),
                Some('M' | 'm') => "has dates in it, and only plain numbers show here".to_owned(),
                _ => format!(
                    "has numbers of the type `{}`, which nothing here knows",
                    visible(words)
                ),
            });
        }
    };
    Ok((kind, words.starts_with('>')))
}

/// What is left of the words. Everything takes the spaces before it too.
struct Rest<'a>(&'a str);

impl<'a> Rest<'a> {
    fn takes(&mut self, sign: char) -> Option<()> {
        self.0 = self.0.trim_start().strip_prefix(sign)?;
        Some(())
    }

    /// In quotes. None of the words that are allowed has a quote or `\` in it.
    fn word(&mut self) -> Option<&'a str> {
        let rest = self.0.trim_start();
        let quote = rest
            .chars()
            .next()
            .filter(|one| ['\'', '"'].contains(one))?;
        let (word, rest) = rest[1..].split_once(quote)?;
        self.0 = rest;
        Some(word)
    }

    fn yes_or_no(&mut self) -> Option<bool> {
        let rest = self.0.trim_start();
        for (word, is) in [("True", true), ("False", false)] {
            if let Some(rest) = rest.strip_prefix(word) {
                self.0 = rest;
                return Some(is);
            }
        }
        None
    }

    fn shape(&mut self) -> Option<Vec<u64>> {
        /// NumPy itself has at most 64 directions.
        const MOST: usize = 64;
        self.takes('(')?;
        let mut shape = Vec::new();
        while self.takes(')').is_none() {
            let rest = self.0.trim_start();
            let digits = rest.find(|one: char| !one.is_ascii_digit())?;
            shape.push(rest[..digits].parse().ok().filter(|_| shape.len() < MOST)?);
            // Python 2 wrote `3L`.
            self.0 = rest[digits..].trim_start_matches('L');
            if self.takes(',').is_none() {
                self.takes(')')?;
                break;
            }
        }
        Some(shape)
    }
}

#[cfg(test)]
pub(super) mod tests {
    use std::sync::atomic::AtomicBool;

    use base64::Engine;
    use base64::engine::general_purpose::STANDARD;
    use serde_json::{Value, json};

    use super::super::testing::{ask, seen};
    use super::*;
    use crate::things::Place;
    use crate::things::tests::folder;

    fn npy(descr: &str, is_first_fast: bool, shape: &str, numbers: &[u8]) -> Vec<u8> {
        let is_first_fast = if is_first_fast { "True" } else { "False" };
        let head =
            format!("{{'descr': '{descr}', 'fortran_order': {is_first_fast}, 'shape': {shape}, }}");
        with_head(&head, numbers)
    }

    fn with_head(head: &str, numbers: &[u8]) -> Vec<u8> {
        let head = format!("{head:<117}\n");
        let long = (head.len() as u16).to_le_bytes();
        [MAGIC, &[1, 0], &long, head.as_bytes(), numbers].concat()
    }

    fn bytes<T: Copy, const N: usize>(all: &[T], bytes: fn(T) -> [u8; N]) -> Vec<u8> {
        all.iter().flat_map(|one| bytes(*one)).collect()
    }

    /// 0, 1, 2, … as short ones.
    fn counted(many: i16) -> Vec<u8> {
        let all: Vec<i16> = (0..many).collect();
        bytes(&all, i16::to_le_bytes)
    }

    /// All of the plane of the last two directions.
    pub(crate) fn of(at: &[u64]) -> Value {
        json!({ "down": at.len() - 2, "across": at.len() - 1, "at": at })
    }

    fn window(of: Value, rows: [u64; 2], columns: [u64; 2], most: u64) -> Value {
        json!({ "is": "window", "of": of, "rows": rows, "columns": columns, "most": [most, most], "mean": true })
    }

    pub(crate) fn numbers(said: &Value, name: &str) -> Vec<f64> {
        let raw = STANDARD.decode(said[name].as_str().expect("numbers"));
        let raw = raw.expect("base64");
        match name {
            "values" => raw
                .as_chunks()
                .0
                .iter()
                .map(|one| f64::from_le_bytes(*one))
                .collect(),
            "odd" => raw.iter().map(|one| f64::from(*one)).collect(),
            _ => raw
                .as_chunks()
                .0
                .iter()
                .map(|one| f32::from_le_bytes(*one).into())
                .collect(),
        }
    }

    #[test]
    fn a_plane_is_two_directions_of_an_array() {
        let file = npy("<i2", false, "(2, 3, 4)", &counted(24));
        let about = seen("a.npy", &file);
        assert_eq!(
            (&about["kind"], &about["shape"]),
            (&json!("numbers"), &json!("plane"))
        );
        assert_eq!(about["about"]["shape"], json!([2, 3, 4]));
        assert_eq!(about["about"]["type"], "int16");
        let got = |ask: Value| {
            numbers(
                &super::super::testing::ask("a", &file, ask).expect("a part"),
                "values",
            )
        };
        assert_eq!(
            got(window(of(&[1, 0, 0]), [1, 3], [1, 3], 9)),
            [17., 18., 21., 22.]
        );
        // Any two of them, in any order, and the one that is not there counts.
        let turned = json!({ "down": 2, "across": 0, "at": [9, 1, 9] });
        assert_eq!(
            got(window(turned, [0, 4], [0, 2], 9)),
            [4., 16., 5., 17., 6., 18., 7., 19.]
        );
    }

    #[test]
    fn the_first_direction_can_be_the_fast_one() {
        let file = npy(
            ">i4",
            true,
            "(2, 3)",
            &bytes(&[1, 2, 3, 4, 5, 6], i32::to_be_bytes),
        );
        let got = ask("a", &file, window(of(&[0, 0]), [0, 2], [0, 3], 9)).expect("all of it");
        assert_eq!(numbers(&got, "values"), [1., 3., 5., 2., 4., 6.]);
        assert_eq!(numbers(&got, "low"), [1., 3., 5., 2., 4., 6.]);
    }

    #[test]
    fn every_type_of_number_is_read_in_both_orders_of_its_bytes() {
        let one = |descr: &str, raw: Vec<u8>, value: f64, words: &str| {
            for (order, raw) in [("<", raw.clone()), (">", raw.into_iter().rev().collect())] {
                let file = npy(&format!("{order}{descr}"), false, "(1, 1)", &raw);
                let got = ask("a", &file, json!({ "is": "place", "at": [0, 0] })).expect(descr);
                assert_eq!(
                    got,
                    json!({ "value": value, "words": words, "odd": null }),
                    "{descr}"
                );
            }
        };
        one("b1", vec![1], 1., "true");
        one("i1", vec![0xfe], -2., "-2");
        one("u1", vec![0xfe], 254., "254");
        one("i2", (-300i16).to_le_bytes().into(), -300., "-300");
        one("u2", 65535u16.to_le_bytes().into(), 65535., "65535");
        one(
            "i4",
            i32::MIN.to_le_bytes().into(),
            f64::from(i32::MIN),
            "-2147483648",
        );
        one(
            "u4",
            u32::MAX.to_le_bytes().into(),
            f64::from(u32::MAX),
            "4294967295",
        );
        // More digits than a number on the screen could have.
        one(
            "i8",
            i64::MIN.to_le_bytes().into(),
            i64::MIN as f64,
            "-9223372036854775808",
        );
        one(
            "u8",
            (u64::MAX - 1).to_le_bytes().into(),
            u64::MAX as f64,
            "18446744073709551614",
        );
        one("f2", vec![0x55, 0x35], 0.333251953125, "0.33325195");
        one(
            "f2",
            vec![0x01, 0x80],
            -(2f64.powi(-24)),
            "-0.000000059604645",
        );
        one("f4", 0.1f32.to_le_bytes().into(), f64::from(0.1f32), "0.1");
        one("f8", 0.1f64.to_le_bytes().into(), 0.1, "0.1");
    }

    #[test]
    fn the_highest_one_is_there_from_far_away_too() {
        // 3,000 x 2,100 zeros, with one that stands out and one that is no number.
        let (high, wide) = (3000, 2100);
        let mut all = vec![0f32; high * wide];
        all[1234 * wide + 567] = 9.5;
        all[2999 * wide + 2099] = f32::NAN;
        all[5] = f32::NEG_INFINITY;
        let file = npy("<f4", false, "(3000, 2100)", &bytes(&all, f32::to_le_bytes));
        let folder = folder(&[("a", &file)]);
        let place = Place::Folder(folder.path().to_owned());
        let thing = Thing::open(&place, Some("a"), "all").expect("a file");
        let ask = |ask: Value| {
            super::super::read(&thing, None, ask, false, &AtomicBool::new(false)).expect("a part")
        };
        let far = window(of(&[0, 0]), [0, 3000], [0, 2100], 200);
        let before = ask(far.clone());
        let sum = ask(json!({ "is": "sum", "of": of(&[0, 0]) }));
        // Now it comes from the summary, and has to be the same.
        for said in [before, ask(far)] {
            assert_eq!(
                (&said["step"], &said["high"], &said["wide"]),
                (&json!([16, 16]), &json!(188), &json!(132))
            );
            let (top, odd) = (numbers(&said, "top"), numbers(&said, "odd"));
            assert_eq!(top.iter().filter(|one| **one == 9.5).count(), 1);
            assert_eq!(top[1234 / 16 * 132 + 567 / 16], 9.5);
            assert_eq!(
                numbers(&said, "low")
                    .iter()
                    .filter(|one| **one != 0.)
                    .count(),
                0
            );
            assert!(numbers(&said, "mean")[77 * 132 + 35] > 0.);
            assert_eq!((odd[0], odd[188 * 132 - 1], odd[1]), (2., 1., 0.));
        }
        assert_eq!((&sum["low"], &sum["high"]), (&json!(0.), &json!(9.5)));
        assert_eq!(sum["high_at"], json!([1234, 567]));
        assert_eq!(sum["odd_at"], json!([0, 5]));
        assert_eq!(
            (&sum["nan"], &sum["below"], &sum["above"]),
            (&json!(1), &json!(1), &json!(0))
        );
        assert_eq!(sum["numbers"], 3000 * 2100 - 2);
        assert_eq!(sum["middle"], json!([0., 0.]));
    }

    #[test]
    fn places_begin_where_a_multiple_of_their_size_is() {
        let all: Vec<u8> = (0..200u8).collect();
        let file = npy("|u1", false, "(2, 100)", &all);
        let got = ask("a", &file, window(of(&[0, 0]), [1, 2], [7, 50], 12)).expect("a part");
        assert_eq!(
            (&got["from"], &got["step"]),
            (&json!([1, 4]), &json!([1, 4]))
        );
        assert_eq!(got["wide"], 12);
        assert_eq!(numbers(&got, "low")[..2], [104., 108.]);
        assert_eq!(numbers(&got, "top")[..2], [107., 111.]);
        assert_eq!(numbers(&got, "mean")[..2], [105.5, 109.5]);
    }

    #[test]
    fn the_middle_and_what_is_unusual_are_found() {
        // Each row counts from 0 to 99, and row 7 is far higher, 9 is flat, column 3 has none.
        let mut all = Vec::new();
        for row in 0..60 {
            for column in 0..100 {
                all.push(match (row, column) {
                    (_, 3) => f64::NAN,
                    (7, _) => 5000. + f64::from(column),
                    (9, _) => 1.,
                    _ => f64::from(column) + f64::from(row % 5) / 10.,
                });
            }
        }
        let file = npy("<f8", false, "(60, 100)", &bytes(&all, f64::to_le_bytes));
        let sum = ask("a", &file, json!({ "is": "sum", "of": of(&[0, 0]) })).expect("a sum");
        let rows: Vec<(u64, &str)> = sum["rows"]
            .as_array()
            .expect("rows")
            .iter()
            .map(|one| {
                (
                    one["at"].as_u64().expect("a row"),
                    one["why"].as_str().expect("why"),
                )
            })
            .collect();
        assert_eq!(rows, [(9, "same"), (7, "high")]);
        assert_eq!(
            sum["columns"],
            json!([{ "at": 3, "why": "none", "mean": null }])
        );
        assert_eq!(sum["nan"], 60);
        let spread = sum["spread"].as_array().expect("bars");
        assert_eq!(spread.iter().filter_map(Value::as_u64).sum::<u64>(), 5940);
        assert_eq!(sum["high"], 5099.);
        assert!(sum["middle"][1].as_f64().expect("high") > 99.);
        let all = ask("a", &file, json!({ "is": "all" })).expect("all planes");
        assert_eq!(
            (&all["high"], &all["numbers"]),
            (&json!(5099.), &json!(5940))
        );
    }

    #[test]
    fn a_file_that_ends_early_shows_what_is_there() {
        let mut file = npy("<i2", false, "(4, 3)", &counted(12));
        file.truncate(file.len() - 11);
        let about = seen("a", &file);
        assert_eq!(
            (&about["about"]["all"], &about["about"]["there"]),
            (&json!(12), &json!(6))
        );
        let got = ask("a", &file, window(of(&[0, 0]), [1, 3], [0, 3], 9)).expect("a part");
        assert_eq!(numbers(&got, "odd"), [0., 0., 0., 12., 12., 12.]);
        assert_eq!(numbers(&got, "values")[..3], [3., 4., 5.]);
        let sum = ask("a", &file, json!({ "is": "sum", "of": of(&[0, 0]) })).expect("a sum");
        assert_eq!((&sum["missing"], &sum["high"]), (&json!(6), &json!(5.)));
        let gone = ask("a", &file, json!({ "is": "place", "at": [3, 2] })).expect("an answer");
        assert_eq!(gone["odd"], "missing");
    }

    #[test]
    fn sizes_that_a_file_only_claims_do_no_harm() {
        let huge = u64::MAX.to_string();
        for (shape, is_ok) in [
            (format!("({huge}, {huge})"), false),
            (format!("({huge}, 2, 0)"), true),
            (format!("({}, 2)", 1u64 << 62), false),
            (format!("({}, 2)", 1u64 << 60), true),
            (format!("(2, {})", 1u64 << 60), true),
            (format!("({}, {})", 1u64 << 30, 1u64 << 30), true),
        ] {
            for is_first_fast in [false, true] {
                let file = npy("<i2", is_first_fast, &shape, &counted(6));
                let many = shape.split(',').count();
                let of = of(&vec![0; many]);
                let all = window(of.clone(), [0, u64::MAX], [0, u64::MAX], 100);
                let sum = json!({ "is": "sum", "of": of });
                let got = [
                    ask("a", &file, all),
                    ask("a", &file, sum),
                    ask("a", &file, json!({ "is": "all" })),
                ];
                if is_ok {
                    for got in got {
                        got.unwrap_or_else(|why| panic!("{shape}: {why:?}"));
                    }
                } else {
                    let why = "`a` says it has more numbers than any file can have";
                    assert_eq!(got[0], Err(No::Wrong(why.to_owned())), "{shape}");
                }
            }
        }
    }

    #[test]
    fn a_lot_to_read_asks_first_and_a_small_part_of_it_does_not() {
        let folder = folder(&[("a", &npy("<f8", false, "(40000, 40000)", b""))]);
        let path = folder.path().join("a");
        let file = std::fs::OpenOptions::new()
            .append(true)
            .open(&path)
            .expect("a file");
        // A file with a hole, which takes no room on the disk.
        if file.set_len(128 + 8 * 40000 * 40000).is_err() {
            return;
        }
        let thing = Thing::open(&Place::Folder(folder.path().to_owned()), Some("a"), "all");
        let thing = thing.expect("a file");
        let ask = |ask| super::super::read(&thing, None, ask, false, &AtomicBool::new(false));
        let sum = ask(json!({ "is": "sum", "of": of(&[0, 0]) }));
        assert_eq!(sum, Err(No::Heavy(8 * 40000 * 40000)));
        let near = window(of(&[0, 0]), [30000, 30050], [20000, 20040], 100);
        assert_eq!(ask(near).expect("a part")["wide"], 40);
        // Only some numbers of each row, so not all of the row counts.
        let narrow = window(of(&[0, 0]), [0, 40000], [7, 9], 1000);
        assert_eq!(ask(narrow).expect("a part")["high"], 625);
    }

    #[test]
    fn what_is_wrong_is_said_in_plain_words() {
        let wrong = |file: &[u8]| {
            let folder = folder(&[("a", file)]);
            let place = Place::Folder(folder.path().to_owned());
            let thing = Thing::open(&place, Some("a"), "all").expect("a file");
            match super::super::about(&thing, None, false, &AtomicBool::new(false)) {
                Err(No::Wrong(why)) => why,
                other => panic!("{other:?}"),
            }
        };
        let good = npy("<i2", false, "(4, 3)", &counted(12));
        for (file, said) in [
            (npy("|O", false, "(2, 2)", b""), "has Python objects in it"),
            (npy("<c8", false, "(2, 2)", b""), "has complex numbers"),
            (npy("<U5", false, "(2, 2)", b""), "has words in it"),
            (npy("<x9", false, "(2, 2)", b""), "of the type `<x9`"),
            (
                with_head(
                    "{'descr': [('a', '<f4')], 'fortran_order': False, 'shape': (3,), }",
                    b"",
                ),
                "a table of records",
            ),
            (
                with_head("hello", b""),
                "has a header that nothing here understands",
            ),
            (
                with_head("{'shape': (3, 4), }", b""),
                "has a header that nothing here understands",
            ),
            (
                npy("<i2", false, "(4, -3)", b""),
                "has a header that nothing here understands",
            ),
            (good[..60].to_vec(), "ends before its numbers begin"),
            (good[..7].to_vec(), "ends before its numbers begin"),
            (
                [MAGIC, &[2, 0, 255, 255, 255, 255]].concat(),
                "says that its header is very long",
            ),
            ([MAGIC, &[9, 0, 1, 0]].concat(), "is of version 9 of NPY"),
        ] {
            let why = wrong(&file);
            assert!(why.contains(said), "{why}\n{said}");
        }
        let bad = json!({ "down": 1, "across": 1, "at": [0, 0] });
        ask("a", &good, json!({ "is": "sum", "of": bad })).expect_err("two different ones");
        let far = json!({ "down": 2, "across": 1, "at": [0, 0] });
        ask("a", &good, json!({ "is": "sum", "of": far })).expect_err("no such direction");
        ask("a", &good, json!({ "is": "place", "at": [4, 0] })).expect_err("no such place");
    }

    #[test]
    fn other_versions_and_ways_to_write_the_header_are_read() {
        let head = "{\"shape\": (2L, 2L), \"fortran_order\":False,\"descr\":\"<i2\"}\n";
        for version in [2, 3] {
            let long = (head.len() as u32).to_le_bytes();
            let file = [MAGIC, &[version, 0], &long, head.as_bytes(), &counted(4)].concat();
            let got = ask("a", &file, window(of(&[0, 0]), [0, 2], [0, 2], 9)).expect("all of it");
            assert_eq!(numbers(&got, "values"), [0., 1., 2., 3.]);
        }
    }

    #[test]
    fn one_direction_is_not_for_here() {
        assert_ne!(
            seen("a", &npy("<i2", false, "(12,)", &counted(12)))["kind"],
            "numbers"
        );
        assert_ne!(
            seen("a", &npy("<i2", false, "()", &counted(1)))["kind"],
            "numbers"
        );
    }

    #[test]
    fn nothing_that_a_stranger_sends_ends_the_program() {
        let good = npy(
            "<f4",
            false,
            "(3, 2, 2)",
            &bytes(&[1f32; 12], f32::to_le_bytes),
        );
        let mut dice = 7u32;
        let mut roll = || {
            dice ^= dice << 13;
            dice ^= dice >> 17;
            dice ^= dice << 5;
            dice as usize
        };
        for _ in 0..600 {
            let mut file = good.clone();
            for _ in 0..1 + roll() % 4 {
                let at = roll() % file.len();
                file[at] = b"()',0987<>|{}:\xff\x00"[roll() % 15];
            }
            file.truncate(roll() % (file.len() + 1));
            let of = of(&[0, 0, 0]);
            for ask in [
                window(of.clone(), [0, 9], [0, u64::MAX], 9),
                json!({ "is": "sum", "of": of }),
                json!({ "is": "all" }),
                json!({ "is": "place", "at": [1, 1, 1] }),
            ] {
                _ = super::super::testing::ask("a", &file, ask);
            }
        }
    }

    /// A file with a hole, which takes no room on the disk. Not every disk can do that.
    fn hollow(shape: &str, bytes: u64) -> Option<tempfile::TempDir> {
        let folder = folder(&[("a", &npy("|u1", false, shape, b""))]);
        let file = std::fs::OpenOptions::new()
            .append(true)
            .open(folder.path().join("a"))
            .expect("a file");
        file.set_len(128 + bytes).ok().map(|()| folder)
    }

    #[test]
    fn a_narrow_part_counts_a_page_of_the_disk_for_each_row() {
        let Some(folder) = hollow("(2000000, 50000)", 2_000_000 * 50_000) else {
            return;
        };
        let thing = Thing::open(&Place::Folder(folder.path().to_owned()), Some("a"), "all");
        let column = window(of(&[0, 0]), [0, 2_000_000], [7, 8], 500);
        let stop = AtomicBool::new(false);
        let said = super::super::read(&thing.expect("a file"), None, column, false, &stop);
        assert_eq!(said, Err(No::Heavy(2_000_000 * 4096)));
    }

    #[test]
    fn a_small_file_that_claims_a_lot_takes_little_memory_and_says_how_much() {
        let file = npy("|u1", false, "(1000000, 1000000)", &[1, 2, 3]);
        let folder = folder(&[("a", &file)]);
        let thing = Thing::open(&Place::Folder(folder.path().to_owned()), Some("a"), "all");
        let thing = thing.expect("a file");
        for ask in [
            window(of(&[0, 0]), [0, u64::MAX], [0, u64::MAX], 99),
            json!({ "is": "sum", "of": of(&[0, 0]) }),
        ] {
            super::super::read(&thing, None, ask, false, &AtomicBool::new(false))
                .expect("an answer");
        }
        let (counted, real) = plane::tests::kept(&thing);
        assert!(real <= counted && real > 0, "{real} and not {counted}");
        assert!(counted < 200_000, "{counted}");
    }

    #[test]
    fn steps_of_the_largest_size_are_no_trouble() {
        let file = npy("|u1", false, "(9300000000000000000, 1)", &[1, 2, 3]);
        let all =
            ask("a", &file, window(of(&[0, 0]), [0, u64::MAX], [0, 1], 1)).expect("one place");
        assert_eq!((&all["high"], numbers(&all, "top")), (&json!(1), vec![3.]));
    }

    #[test]
    fn a_row_stands_out_where_all_others_are_the_same() {
        let rows = |is_odd: fn(usize) -> bool| {
            let value = |i: usize| match is_odd(i / 100) {
                true => 1000. + (i % 100) as f32,
                // What a sum of short numbers does to one that is the same.
                false => 0.1,
            };
            let all: Vec<f32> = (0..100 * 100).map(value).collect();
            let file = npy("<f4", false, "(100, 100)", &bytes(&all, f32::to_le_bytes));
            let sum = ask("a", &file, json!({ "is": "sum", "of": of(&[0, 0]) })).expect("a sum");
            let rows = sum["rows"].as_array().expect("rows").clone();
            rows.iter()
                .map(|one| (one["at"].clone(), one["why"].clone()))
                .collect::<Vec<_>>()
        };
        assert_eq!(rows(|row| row == 50), [(json!(50), json!("high"))]);
        assert_eq!(rows(|_| false), []);
        assert_eq!(rows(|row| row % 3 == 0), [], "that many are not unusual");
    }

    #[test]
    fn an_average_stays_the_same_after_a_sum() {
        let mut all = vec![0f32; 2048 * 2048];
        for at in [1, 2048, 2049] {
            all[at] = f32::NAN;
        }
        all[0] = 1000.;
        let file = npy("<f4", false, "(2048, 2048)", &bytes(&all, f32::to_le_bytes));
        let folder = folder(&[("a", &file)]);
        let thing = Thing::open(&Place::Folder(folder.path().to_owned()), Some("a"), "all");
        let thing = thing.expect("a file");
        let ask = |ask| {
            super::super::read(&thing, None, ask, false, &AtomicBool::new(false))
                .expect("an answer")
        };
        let mean = || numbers(&ask(window(of(&[0, 0]), [0, 2048], [0, 2048], 512)), "mean")[0];
        let before = mean();
        ask(json!({ "is": "sum", "of": of(&[0, 0]) }));
        assert!((before - 1000. / 13.).abs() < 1e-3, "{before}");
        assert!((mean() - before).abs() < 1e-3, "{}", mean());
    }

    #[test]
    fn of_a_cut_file_all_that_is_there_says_what_the_middle_is() {
        let all: Vec<f32> = (0..100_000u32).map(|one| one as f32).collect();
        let file = npy(
            "<f4",
            false,
            "(2000000, 2000000)",
            &bytes(&all, f32::to_le_bytes),
        );
        let sum = ask("a", &file, json!({ "is": "sum", "of": of(&[0, 0]) })).expect("a sum");
        assert_eq!(sum["sorted"], 100_000);
        assert_eq!(sum["middle"], json!([1000., 98_999.]));
    }

    #[test]
    fn the_place_of_a_very_long_number_is_the_right_one() {
        let large = 1i64 << 53;
        let all = [large, large + 1, -large, -large - 1, 0, 1];
        let file = npy("<i8", false, "(2, 3)", &bytes(&all, i64::to_le_bytes));
        let sum = ask("a", &file, json!({ "is": "sum", "of": of(&[0, 0]) })).expect("a sum");
        assert_eq!(
            (&sum["high_at"], &sum["low_at"]),
            (&json!([0, 1]), &json!([1, 0]))
        );
        let down = json!({ "down": 1, "across": 0, "at": [0, 0] });
        let sum = ask("a", &file, json!({ "is": "sum", "of": down })).expect("a sum");
        assert_eq!(
            (&sum["high_at"], &sum["low_at"]),
            (&json!([1, 0]), &json!([0, 1]))
        );
        let all = [u64::MAX - 1, u64::MAX, 0, 1];
        let file = npy(">u8", false, "(2, 2)", &bytes(&all, u64::to_be_bytes));
        let sum = ask("a", &file, json!({ "is": "sum", "of": of(&[0, 0]) })).expect("a sum");
        assert_eq!(sum["high_at"], json!([0, 1]));
    }

    /// Measures it: `cargo nextest run --release --run-ignored all -E 'test(a_large_plane_is_quick)' --no-capture`.
    #[test]
    #[ignore = "it writes 900 MB and measures"]
    fn a_large_plane_is_quick() {
        use std::io::Write;
        let folder = folder(&[("a", &npy("<f4", false, "(15000, 15000)", b""))]);
        let file = std::fs::OpenOptions::new()
            .append(true)
            .open(folder.path().join("a"));
        let mut file = std::io::BufWriter::new(file.expect("a file"));
        for i in 0..15000u32 * 15000 {
            let one = (i.wrapping_mul(2_654_435_761) >> 12) as f32;
            file.write_all(&one.to_le_bytes()).expect("written");
        }
        file.flush().expect("written");
        let thing = Thing::open(&Place::Folder(folder.path().to_owned()), Some("a"), "all");
        let thing = thing.expect("a file");
        let time = |what: &str, ask: Value| {
            let start = std::time::Instant::now();
            let said = super::super::read(&thing, None, ask, true, &AtomicBool::new(false));
            let size = said.expect("a part").to_string().len();
            eprintln!("{what}: {:?}, {size} bytes", start.elapsed());
        };
        let of = || of(&[0, 0]);
        time("near", window(of(), [7000, 7040], [7000, 7060], 100));
        time(
            "800 x 600, one number each",
            window(of(), [7000, 7600], [7000, 7800], 1000),
        );
        time(
            "a sixteenth of it, not summed yet",
            window(of(), [7000, 10750], [7000, 10750], 600),
        );
        time("the summary", json!({ "is": "sum", "of": of() }));
        time(
            "all of it after that",
            window(of(), [0, 15000], [0, 15000], 600),
        );
        time("one column", window(of(), [0, 15000], [70, 71], 240));
    }
}
