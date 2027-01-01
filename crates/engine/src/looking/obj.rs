//! OBJ, in which programs for drawing keep shapes: a line for each corner, and one for each face,
//! which names its corners by their number.

use serde_json::json;

use super::space::{self, Body, By, Gather, MOST_FACES, number, spot, words};
use super::{Is, Look, No, Reader, Shape, is_text};
use crate::things::Thing;

pub(super) const READER: Reader = Reader {
    kind: "obj",
    words: "a shape",
    shape: Shape::Space,
    is: |thing| match is_shape(thing) {
        true if thing.ending == "obj" => Is::Sure("its lines name corners and faces"),
        true => Is::Maybe,
        false => Is::No,
    },
    about: |_| Ok(json!({})),
    read: |look| space::read(look, "obj", body),
};

/// Whether most of its first lines begin with a word of this format.
fn is_shape(thing: &Thing) -> bool {
    const WORDS: &[&[u8]] = &[
        b"v", b"vt", b"vn", b"vp", b"f", b"l", b"p", b"o", b"g", b"s", b"mtllib", b"usemtl",
    ];
    if !is_text(thing) {
        return false;
    }
    let (mut all, mut own) = (0, 0);
    let mut has_corner = false;
    for line in thing.start.split(|byte| *byte == b'\n') {
        let mut line = words(line);
        let Some(first) = line.next().filter(|word| !word.starts_with(b"#")) else {
            continue;
        };
        all += 1;
        own += usize::from(WORDS.contains(&first));
        has_corner |= first == b"v" && spot(&mut line).is_some();
    }
    // Words of whoever made it can fill the start of a file, and then only its name tells.
    (has_corner || (thing.ending == "obj" && all == own)) && own * 10 >= all * 9
}

fn body(look: &Look<'_>) -> Result<Body, No> {
    let mut gather = Gather::default();
    let mut parts = By::new("part");
    let mut name = String::new();
    let mut all_faces = 0u64;
    // A face can name a corner that comes later, so they are checked at the end.
    space::lines(look, &mut |count, line| {
        let mut own = words(line);
        match own.next() {
            Some(b"v") => match spot(&mut own) {
                Some(at) => {
                    let more: Vec<f64> = own.map_while(number).take(4).collect();
                    let colour = match more[..] {
                        [red, green, blue] => Some(space::colour(
                            [red, green, blue],
                            more.iter().all(|one| *one <= 1.0),
                        )),
                        _ => None,
                    };
                    if gather.add(at, colour).is_none() {
                        gather.without_faces();
                        _ = gather.add(at, colour);
                        gather.body.trouble.is_cut = false;
                    }
                }
                None => {
                    gather.body.trouble.lose(count);
                    // The numbers of those behind it stay right.
                    gather.blank();
                }
            },
            Some(b"f") => {
                all_faces += 1;
                if gather.may_thin {
                    return Ok(true);
                }
                if !face(&mut own, &mut gather) {
                    gather.body.trouble.lose(count);
                }
                let group = parts.group(&name);
                parts.of.resize(gather.body.faces.len(), group);
                if gather.body.faces.len() > MOST_FACES {
                    gather.without_faces();
                }
            }
            Some(b"o" | b"g" | b"usemtl") => {
                let words: Vec<_> = own.map(String::from_utf8_lossy).collect();
                name = words.join(" ").chars().take(80).collect();
            }
            _ => {}
        }
        Ok(true)
    })?;
    let mut body = gather.done();
    body.all_faces = all_faces;
    let many = body.points.len() as u32;
    let is_good: Vec<bool> = body
        .faces
        .iter()
        .map(|face| {
            let is_there = |one: &u32| *one < many && !body.blank.contains(one);
            face.iter().all(is_there)
        })
        .collect();
    body.trouble.lost += is_good.iter().filter(|is_good| !**is_good).count() as u64;
    if body.trouble.has_no_faces {
        parts.of.clear();
    } else {
        let mut keep = is_good.iter();
        body.faces.retain(|_| keep.next().is_some_and(|one| *one));
        let mut keep = is_good.iter();
        parts.of.retain(|_| keep.next().is_some_and(|one| *one));
    }
    body.drop_blank();
    if body.points.is_empty() {
        return Err(look.wrong("has no corners with a place"));
    }
    body.what = if body.faces.is_empty() {
        "points"
    } else {
        "corners"
    };
    if parts.groups.len() > 1 && !body.faces.is_empty() {
        body.by = vec![parts];
    }
    Ok(body)
}

/// Gives whether all of its corners could be read. `-1` is the last corner so far, and behind a `/`
/// stand numbers for pictures and light.
fn face<'a>(words: &mut impl Iterator<Item = &'a [u8]>, gather: &mut Gather) -> bool {
    let many = gather.body.points.len() as i64;
    let corner = |word: &[u8]| {
        let own = word.split(|byte| *byte == b'/').next()?;
        let own: i64 = std::str::from_utf8(own).ok()?.parse().ok()?;
        let at = match own {
            0 => return None,
            1.. => own - 1,
            _ => many + own,
        };
        u32::try_from(at).ok().filter(|at| *at < u32::MAX)
    };
    let mut all = Vec::new();
    for word in words {
        match corner(word) {
            Some(corner) => all.push(corner),
            None => return false,
        }
    }
    let [first, rest @ ..] = &all[..] else {
        return false;
    };
    let faces = rest.windows(2).map(|two| [*first, two[0], two[1]]);
    gather.body.faces.extend(faces);
    all.len() > 2
}

#[cfg(test)]
mod tests {
    use super::super::space::tests::whole;
    use super::super::testing::{ask, seen};
    use super::*;

    const ROOF: &str = "# a tent\nmtllib tent.mtl\no left\nv 0 0 0\nv 0 5 0\nv 3 5 4\nv 3 0 4\nf 1/1/1 2/2/1 3//1 4\n\
        o right\nv 6 0 0\nv 6 5 0\nf -4 -3 -2 -1\n";

    #[test]
    fn faces_can_count_from_the_end() {
        assert_eq!(seen("a.obj", ROOF.as_bytes())["kind"], "obj");
        assert_eq!(seen("a.txt", ROOF.as_bytes())["kind"], "lines");
        let part = ask(
            "a.obj",
            ROOF.as_bytes(),
            json!({ "is": "part", "most": 10 }),
        )
        .expect("a part");
        assert_eq!(whole(&part["faces"]), [0, 1, 2, 0, 2, 3, 2, 3, 4, 2, 4, 5]);
        let sum = ask("a.obj", ROOF.as_bytes(), json!({ "is": "sum" })).expect("a sum");
        assert_eq!((&sum["points"], &sum["faces"]), (&json!(6), &json!(2)));
        assert_eq!(
            sum["by"][0]["groups"],
            json!([{ "name": "left", "many": 2 }, { "name": "right", "many": 2 }])
        );
        assert_eq!(sum["high"], json!([6.0, 5.0, 4.0]));
    }

    #[test]
    fn a_corner_can_come_later_and_must_come() {
        let file = "f 1 2 4\nf 1 2 9\nf 0 1 2\nf 1 2\nv 0 0 0\nv 1 0 0\nv oops\nv 0 1 0\n";
        let sum = ask("a.obj", file.as_bytes(), json!({ "is": "sum" })).expect("a sum");
        let trouble = &sum["trouble"];
        assert_eq!(
            (&trouble["lost"], &trouble["first"]),
            (&json!(4), &json!(3))
        );
        let part = ask(
            "a.obj",
            file.as_bytes(),
            json!({ "is": "part", "most": 10 }),
        )
        .expect("a part");
        assert_eq!(whole(&part["faces"]), [0, 1, 2]);
    }

    #[test]
    fn corners_without_faces_are_a_cloud_and_can_have_colours() {
        let file = "v 0 0 0 1 0 0\nv 1 0 0 0 1 0\n";
        let part = ask(
            "a.obj",
            file.as_bytes(),
            json!({ "is": "part", "most": 10 }),
        )
        .expect("a part");
        assert_eq!(
            (&part["colours"], &part["shown"]),
            (&json!("/wAAAP8A"), &json!(2))
        );
        ask("a.obj", b"vt 0 0\nvn 0 0 1\n", json!({ "is": "sum" })).expect_err("nothing to see");
    }

    #[test]
    fn a_corner_without_a_place_belongs_to_no_face() {
        let file = b"v oops\nv 5 0 0\nv 6 0 0\nv 5 1 0\nf 2 3 4\nf 1 2 3\n";
        let sum = ask("a.obj", file, json!({ "is": "sum" })).expect("a sum");
        assert_eq!(sum["low"], json!([5.0, 0.0, 0.0]));
        assert_eq!(sum["trouble"]["lost"], 2);
        let part = ask("a.obj", file, json!({ "is": "part", "most": 9 })).expect("a part");
        assert_eq!(part["shown"], 1);
    }

    #[test]
    fn a_seam_with_its_corners_twice_is_no_hole() {
        // Four faces, and the last one has corners of its own.
        let file = "v 0 0 0\nv 1 0 0\nv 0 1 0\nv 0 0 1\nv 1 0 -1e-9\nv 0 1 0\nv -1e-12 0 1\n\
            f 1 3 2\nf 1 2 4\nf 1 4 3\nf 5 6 7\n";
        let sum = ask("a.obj", file.as_bytes(), json!({ "is": "sum" })).expect("a sum");
        assert_eq!(
            (&sum["shape"]["open"], &sum["points"]),
            (&json!(0), &json!(7))
        );
        let hole = ask(
            "a.obj",
            file.replace("f 5 6 7\n", "").as_bytes(),
            json!({ "is": "sum" }),
        );
        assert_eq!(hole.expect("a sum")["shape"]["open"], 3);
    }

    /// The corners of a cube, and its faces as they go around it from outside.
    fn cube() -> String {
        let corners =
            (0..8).map(|one| format!("v {} {} {}\n", one & 1, one >> 1 & 1, one >> 2 & 1));
        let faces = "f 1 3 4\nf 1 4 2\nf 5 6 8\nf 5 8 7\nf 1 2 6\nf 1 6 5\nf 3 7 8\nf 3 8 4\nf 1 5 7\nf 1 7 3\n\
            f 2 4 8\nf 2 8 6\n";
        corners.collect::<String>() + faces
    }

    #[test]
    fn what_fits_inside_is_only_said_if_all_faces_look_outside() {
        let shape = |file: &str| {
            let sum = ask("a.obj", file.as_bytes(), json!({ "is": "sum" })).expect("a sum");
            let inside = sum["shape"]["inside"].as_f64();
            (sum["shape"]["open"].clone(), inside.map(|one| one as f32))
        };
        assert_eq!(shape(&cube()), (json!(0), Some(1.0)));
        let turned = cube().replace("f 2 4 8\nf 2 8 6\n", "f 2 8 4\nf 2 6 8\n");
        assert_eq!(shape(&turned), (json!(0), None));
        // All of them the other way is the same shape.
        let inside_out = |line: &str| match line.split(' ').collect::<Vec<_>>()[..] {
            ["f", a, b, c] => format!("f {a} {c} {b}\n"),
            _ => format!("{line}\n"),
        };
        let all: String = cube().lines().map(inside_out).collect();
        assert_eq!(shape(&all), (json!(0), Some(1.0)));
        // A face without any width is no face.
        assert_eq!(
            shape(&(cube() + "f 1 1 2\nf 3 4 3\n")),
            (json!(0), Some(1.0))
        );
    }
}
