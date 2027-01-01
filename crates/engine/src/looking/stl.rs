//! STL, which printers take: nothing but faces with three corners, as text or as plain numbers.
//! Both can begin with `solid`, so the size of the file tells them apart. It has no unit.

use std::collections::HashMap;

use serde_json::json;

use super::space::{self, Body, By, Gather, MOST_FACES, Spot, spot, words};
use super::{Is, Look, No, Reader, Shape};
use crate::things::Thing;

pub(super) const READER: Reader = Reader {
    kind: "stl",
    words: "a shape to print",
    shape: Shape::Space,
    is: |thing| match (way_of(thing), &thing.ending[..]) {
        (Some(Way::Text), _) => Is::Sure("it begins like an STL file"),
        (Some(Way::Plain { is_exact: true, .. }), _) => {
            Is::Sure("it is as long as an STL file with so many faces")
        }
        (Some(Way::Plain { .. }), "stl") => Is::Sure("its name ends with .stl"),
        _ => Is::No,
    },
    about: |_| Ok(json!({})),
    read: |look| space::read(look, "stl", body),
};

/// Before the first face: words that mean nothing, and how many faces there are.
const HEAD: u64 = 84;

/// So long is each face: its direction, its corners, and two bytes more.
const FACE: u64 = 50;

enum Way {
    Text,
    Plain { promised: u64, is_exact: bool },
}

fn way_of(thing: &Thing) -> Option<Way> {
    let plain = thing
        .start
        .get(80..84)
        .and_then(|many| many.first_chunk())
        .map(|many| {
            let promised = u64::from(u32::from_le_bytes(*many));
            Way::Plain {
                promised,
                is_exact: promised > 0 && thing.bytes == HEAD + FACE * promised,
            }
        });
    if let Some(Way::Plain { is_exact: true, .. }) = plain {
        return plain;
    }
    let begins = |line: &[u8], with: &[&[u8]]| {
        let mut own = words(line);
        let mut is_next =
            |word: &&[u8]| own.next().is_some_and(|one| one.eq_ignore_ascii_case(word));
        with.iter().all(&mut is_next)
    };
    // Its name can have letters of any kind, but a text never has this byte.
    let is_text = !thing.start.contains(&0);
    let is_solid = begins(&thing.start, &[b"solid"]);
    let mut lines = thing.start.split(|byte| *byte == b'\n');
    let has_faces =
        lines.any(|line| begins(line, &[b"facet", b"normal"]) || begins(line, &[b"endsolid"]));
    match (is_text, is_solid && has_faces) {
        (true, true) => Some(Way::Text),
        (true, false) => None,
        (false, _) => plain,
    }
}

/// The name of a thing. Before there was UTF-8, each byte was a letter.
fn name_in(bytes: &[u8]) -> String {
    let name = match std::str::from_utf8(bytes) {
        Ok(name) => name.to_owned(),
        Err(_) => bytes.iter().map(|byte| char::from(*byte)).collect(),
    };
    name.trim().chars().take(80).collect()
}

/// Tells each face with its three corners, its row, and the name of the thing it belongs to.
type Tell<'a> = &'a mut dyn FnMut([Spot; 3], u64, &str) -> Result<bool, No>;

/// Goes through all faces, and gives the lines that make no sense.
fn faces(look: &Look<'_>, way: &Way, tell: Tell<'_>) -> Result<Lost, No> {
    match way {
        Way::Text => text(look, tell),
        Way::Plain { promised, .. } => plain(look, *promised, tell),
    }
}

/// How many were lost, and the first one.
#[derive(Default)]
struct Lost(u64, Option<u64>);

fn plain(look: &Look<'_>, promised: u64, tell: Tell<'_>) -> Result<Lost, No> {
    // Some programs never write how many there are. Then all of the file is faces.
    let most = if promised == 0 { u64::MAX } else { promised };
    let mut lost = Lost::default();
    let mut open: Vec<u8> = Vec::new();
    let mut row = 0;
    look.each(HEAD, &mut |piece| {
        open.extend(piece);
        let all = open.len() / FACE as usize * FACE as usize;
        for face in open[..all].as_chunks::<{ FACE as usize }>().0 {
            if row == most {
                return Ok(false);
            }
            row += 1;
            let numbers = face[12..48].as_chunks::<4>().0;
            let corner = |at: usize| {
                [0, 1, 2].map(|way| f64::from(f32::from_le_bytes(numbers[at * 3 + way])))
            };
            let own = [corner(0), corner(1), corner(2)];
            if own.iter().flatten().any(|one| !one.is_finite()) {
                lost.0 += 1;
                lost.1.get_or_insert(row);
            } else if !tell(own, row, "")? {
                return Ok(false);
            }
        }
        open.drain(..all);
        Ok(true)
    })?;
    Ok(lost)
}

fn text(look: &Look<'_>, tell: Tell<'_>) -> Result<Lost, No> {
    let mut lost = Lost::default();
    let (mut corners, mut name, mut is_odd) = (Vec::new(), String::new(), false);
    space::lines(look, &mut |count, line| {
        let line = line.trim_ascii();
        let mut own = words(line);
        let first = own.next().map(<[u8]>::to_ascii_lowercase);
        match first.as_deref() {
            Some(b"vertex") => match spot(&mut own) {
                Some(at) => corners.push(at),
                None => is_odd = true,
            },
            Some(b"solid") => {
                name = name_in(line.get(5..).unwrap_or_default());
            }
            Some(b"endfacet") => {
                let is_lost = is_odd || corners.len() != 3;
                is_odd = false;
                let own = std::mem::take(&mut corners);
                if let (false, [a, b, c]) = (is_lost, &own[..]) {
                    return tell([*a, *b, *c], count, &name);
                }
                lost.0 += 1;
                lost.1.get_or_insert(count);
            }
            _ => {}
        }
        // Someone forgot to end a face, or never meant to.
        corners.truncate(64);
        Ok(true)
    })?;
    Ok(lost)
}

fn body(look: &Look<'_>) -> Result<Body, No> {
    let way = way_of(look.thing).ok_or_else(|| look.wrong("is no STL file"))?;
    // As many as there can be, whatever the file says. As text, a face needs more bytes.
    let least = if matches!(way, Way::Text) { 120 } else { FACE };
    let is_many = look.thing.bytes / least > MOST_FACES as u64;
    // Of very many, corners close to each other become one. For that one has to know how large it is.
    let fine = match is_many {
        true => Some(Fine::of(look, &way)?),
        false => None,
    };
    let mut gather = Gather::default();
    let mut known: HashMap<[i64; 3], u32> = HashMap::new();
    let mut parts = By::new("part");
    let mut all = 0;
    let Lost(lost, first) = faces(look, &way, &mut |corners, _, name| {
        all += 1;
        let mut own = [0; 3];
        for (own, at) in own.iter_mut().zip(corners) {
            let key = match &fine {
                Some(fine) => fine.box_of(at),
                // Adding nothing makes -0 and 0 the same.
                None => at.map(|one| (one + 0.0).to_bits() as i64),
            };
            *own = match known.get(&key) {
                Some(own) => *own,
                None => {
                    let Some(next) = gather.add(at, None) else {
                        return Ok(false);
                    };
                    known.insert(key, next);
                    next
                }
            };
        }
        let [a, b, c] = own;
        if a == b || b == c || a == c {
            return Ok(true);
        }
        if gather.body.faces.len() >= MOST_FACES {
            gather.body.trouble.is_cut = true;
            return Ok(false);
        }
        gather.body.faces.push(own);
        let group = parts.group(name);
        parts.of.push(group);
        Ok(true)
    })?;
    let mut body = gather.done();
    if !is_many {
        look.go_on()?;
        body.join_corners(&mut parts.of);
    }
    if body.faces.is_empty() {
        return Err(look.wrong("has no faces in it"));
    }
    body.what = "corners";
    body.is_coarse = is_many;
    body.all_faces = all;
    (body.trouble.lost, body.trouble.first) = (lost, first);
    if let Way::Plain { promised, .. } = way
        && !body.trouble.is_cut
    {
        body.trouble.promised = Some(promised).filter(|promised| *promised > all + lost);
        let read = HEAD + FACE * (all + lost);
        if promised > 0 && body.trouble.promised.is_none() {
            body.trouble.behind = look.thing.bytes.saturating_sub(read);
        }
    }
    let name = parts.groups.first().filter(|_| parts.groups.len() == 1);
    body.title = name.filter(|name| !name.is_empty()).cloned();
    if parts.groups.len() > 1 {
        body.by = vec![parts];
    }
    Ok(body)
}

/// So fine that no eye sees it.
struct Fine {
    low: Spot,
    each: f64,
}

impl Fine {
    fn of(look: &Look<'_>, way: &Way) -> Result<Self, No> {
        const PARTS: f64 = 800.0;
        let (mut low, mut high) = ([f64::INFINITY; 3], [f64::NEG_INFINITY; 3]);
        faces(look, way, &mut |corners, _, _| {
            for at in corners {
                for way in 0..3 {
                    low[way] = low[way].min(at[way]);
                    high[way] = high[way].max(at[way]);
                }
            }
            Ok(true)
        })?;
        let long = (0..3).map(|way| high[way] - low[way]).fold(0.0, f64::max);
        let each = if long > 0.0 { long / PARTS } else { 1.0 };
        Ok(Self { low, each })
    }

    fn box_of(&self, at: Spot) -> [i64; 3] {
        [0, 1, 2].map(|way| ((at[way] - self.low[way]) / self.each) as i64)
    }
}

#[cfg(test)]
pub(super) mod tests {
    use super::super::testing::{ask, seen};
    use super::*;
    use serde_json::Value;

    /// The twelve faces of a box with these sides.
    pub(crate) fn block(sides: [f32; 3]) -> Vec<[[f32; 3]; 3]> {
        let at =
            |one: usize| [0, 1, 2].map(|way| if one >> way & 1 == 1 { sides[way] } else { 0.0 });
        let squares = [
            [0, 2, 3, 1],
            [4, 5, 7, 6],
            [0, 1, 5, 4],
            [2, 6, 7, 3],
            [0, 4, 6, 2],
            [1, 3, 7, 5],
        ];
        let two = squares
            .iter()
            .flat_map(|[a, b, c, d]| [[*a, *b, *c], [*a, *c, *d]]);
        two.map(|face| face.map(at)).collect()
    }

    pub(crate) fn plain(faces: &[[[f32; 3]; 3]], head: &str) -> Vec<u8> {
        let mut file = format!("{head:<80}").into_bytes();
        file.extend((faces.len() as u32).to_le_bytes());
        for face in faces {
            file.extend([0; 12]);
            file.extend(face.iter().flatten().flat_map(|one| one.to_le_bytes()));
            file.extend([0; 2]);
        }
        file
    }

    fn text(name: &str, faces: &[[[f32; 3]; 3]]) -> String {
        let face = |face: &[[f32; 3]; 3]| {
            let corners = face
                .iter()
                .map(|[x, y, z]| format!("      vertex {x:e} {y:e} {z:e}\n"));
            format!(
                "  facet normal 0 0 0\n    outer loop\n{}    endloop\n  endfacet\n",
                corners.collect::<String>()
            )
        };
        format!(
            "solid {name}\n{}endsolid {name}\n",
            faces.iter().map(face).collect::<String>()
        )
    }

    fn sum(file: &[u8]) -> Value {
        ask("a.stl", file, json!({ "is": "sum" })).expect("a sum")
    }

    #[test]
    fn a_plain_file_can_begin_with_the_word_of_a_text_file() {
        let block = block([2.0, 3.0, 4.0]);
        let plain = plain(&block, "solid facet of somebody");
        assert_eq!(seen("a", &plain)["kind"], "stl");
        let said = sum(&plain);
        assert_eq!(
            (&said["faces"], &said["points"], &said["unit"]),
            (&json!(12), &json!(8), &json!(null))
        );
        assert_eq!(
            (&said["low"], &said["high"]),
            (&json!([0.0, 0.0, 0.0]), &json!([2.0, 3.0, 4.0]))
        );
        assert_eq!(
            said["shape"],
            json!({ "area": 52.0, "open": 0, "inside": 24.0 })
        );
        let text = text("a block", &block);
        assert_eq!(seen("a", text.as_bytes())["kind"], "stl");
        let same = sum(text.as_bytes());
        assert_eq!(
            (&same["shape"], &same["title"]),
            (&said["shape"], &json!("a block"))
        );
    }

    #[test]
    fn a_shape_with_a_hole_is_not_closed() {
        let said = sum(&plain(&block([1.0, 1.0, 1.0])[1..], ""));
        assert_eq!(
            (&said["shape"]["open"], &said["shape"]["inside"]),
            (&json!(3), &json!(null))
        );
    }

    #[test]
    fn each_shape_in_a_file_is_a_part() {
        let two = text("one", &block([1.0, 1.0, 1.0])) + &text("two", &block([2.0, 2.0, 2.0])[..3]);
        let groups = json!([{ "name": "one", "many": 12 }, { "name": "two", "many": 3 }]);
        assert_eq!(
            sum(two.as_bytes())["by"],
            json!([{ "name": "part", "groups": groups }])
        );
    }

    #[test]
    fn cut_files_and_odd_numbers_are_said() {
        let whole = plain(&block([1.0, 1.0, 1.0]), "");
        let said = sum(&whole[..84 + 50 * 7 + 20]);
        assert_eq!(
            (&said["faces"], &said["trouble"]["promised"]),
            (&json!(7), &json!(12))
        );
        let mut odd = whole.clone();
        odd[84 + 50 + 12..84 + 50 + 16].copy_from_slice(&f32::NAN.to_le_bytes());
        let said = sum(&odd);
        assert_eq!(
            (&said["trouble"]["lost"], &said["trouble"]["first"]),
            (&json!(1), &json!(2))
        );
        let mut huge = whole;
        huge[80..84].copy_from_slice(&u32::MAX.to_le_bytes());
        assert_eq!(sum(&huge)["faces"], 12);
        let text =
            text("a", &block([1.0, 1.0, 1.0])).replacen("vertex 0e0 0e0 0e0", "vertex 0e0 nan", 1);
        assert_eq!(sum(text.as_bytes())["trouble"]["lost"], 1);
        ask("a.stl", &[0; 90], json!({ "is": "sum" })).expect_err("nothing in it");
    }

    /// A ring, whose last corners are where the first ones are, as far as a computer can tell.
    fn ring() -> Vec<[[f32; 3]; 3]> {
        let at = |one: u32, other: u32| {
            let turn = |one: u32, all: u32| f64::from(one) * std::f64::consts::TAU / f64::from(all);
            let (round, over) = (turn(one, 24), turn(other, 12));
            let wide = 20.0 + 6.0 * over.cos();
            [wide * round.cos(), wide * round.sin(), 6.0 * over.sin()].map(|one| one as f32)
        };
        let squares = (0..24).flat_map(|one| (0..12).map(move |other| (one, other)));
        let two = squares.flat_map(|(one, other)| {
            let [a, b] = [at(one, other), at(one + 1, other)];
            let [c, d] = [at(one + 1, other + 1), at(one, other + 1)];
            [[a, b, c], [a, c, d]]
        });
        two.collect()
    }

    #[test]
    fn corners_that_nearly_meet_are_one_and_a_hole_is_still_found() {
        let ring = ring();
        let said = sum(&plain(&ring, ""));
        assert_eq!(
            (&said["shape"]["open"], &said["points"]),
            (&json!(0), &json!(24 * 12))
        );
        let inside = said["shape"]["inside"].as_f64().expect("closed");
        assert!((inside - 13_200.0).abs() < 1000.0, "{inside}");
        assert_eq!(sum(&plain(&ring[1..], ""))["shape"]["open"], 3);
        // A slit that is a ten-thousandth of it wide.
        let mut slit = ring.clone();
        slit[0][0][2] += 0.005;
        assert_eq!(sum(&plain(&slit, ""))["shape"]["open"], 4);
        let below = block([1.0, 1.0, 1.0]);
        let below = below.iter().enumerate().map(|(at, face)| {
            let is_odd = at % 2 == 1;
            face.map(|one| one.map(|one| if one == 0.0 && is_odd { -0.0 } else { one }))
        });
        let said = sum(&plain(&below.collect::<Vec<_>>(), ""));
        assert_eq!(
            (&said["shape"]["open"], &said["points"]),
            (&json!(0), &json!(8))
        );
    }

    #[test]
    fn the_surface_of_a_face_counts_wherever_it_is() {
        let said = sum(&plain(&block([2.0, 3.0, 4.0]), ""));
        let heights = said["heights"][2].as_array().expect("along z");
        let heights: Vec<f64> = heights.iter().filter_map(Value::as_f64).collect();
        assert!((heights.iter().sum::<f64>() - 52.0).abs() < 1e-3);
        // The four sides, which are 10 around, and at both ends the bottom and the top.
        for (at, much) in heights.iter().enumerate() {
            let end = if matches!(at, 0 | 119) { 6.0 } else { 0.0 };
            let wanted = 10.0 * 4.0 / 120.0 + end;
            assert!((much - wanted).abs() < 1e-3, "{at}: {much}");
        }
    }

    #[test]
    fn a_text_file_can_be_in_capitals_and_its_name_in_any_letters() {
        let block = text("a block", &block([2.0, 3.0, 4.0]));
        let said = sum(block.as_bytes());
        let capitals = block
            .to_uppercase()
            .replace("SOLID A BLOCK", "SOLID a block");
        assert_eq!(seen("a", capitals.as_bytes())["kind"], "stl");
        assert_eq!(sum(capitals.as_bytes()), said);
        // `Grüße`, as Windows wrote it before there was UTF-8.
        let (before, behind) = block.split_at("solid ".len());
        let old = [before.as_bytes(), b"Gr\xfc\xdfe of ", behind.as_bytes()].concat();
        assert_eq!(seen("a", &old)["kind"], "stl");
        let old = sum(&old);
        assert_eq!(
            (&old["title"], &old["shape"]),
            (&json!("Grüße of a block"), &said["shape"])
        );
    }

    #[test]
    fn a_text_about_something_solid_is_no_shape() {
        let advice = "solid advice for a better life\nLook at every facet of a problem, and once more, and then again.\n";
        for name in ["advice.txt", "advice.stl"] {
            assert_eq!(seen(name, advice.as_bytes())["kind"], "lines", "{name}");
        }
    }

    #[test]
    fn what_comes_behind_the_last_face_is_no_face() {
        let mut file = plain(&block([1.0, 1.0, 1.0]), "");
        let whole = sum(&file);
        file.extend((0..30u8).flat_map(|one| (100.0 + f32::from(one)).to_le_bytes()));
        let said = sum(&file);
        assert_eq!(
            (&said["faces"], &said["high"], &said["shape"]),
            (&whole["faces"], &whole["high"], &whole["shape"])
        );
        assert_eq!(
            (&said["trouble"]["behind"], &whole["trouble"]["behind"]),
            (&json!(120), &json!(0))
        );
        // Some programs never write how many there are.
        file[80..84].copy_from_slice(&[0; 4]);
        file.truncate(84 + 12 * 50);
        assert_eq!(sum(&file)["faces"], 12);
    }
}
