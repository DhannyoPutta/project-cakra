//! PLY: points with a place, maybe a colour, and maybe the faces between them. A few lines of text
//! say what each row has, and the rows are text or plain numbers.

use std::fs::File;
use std::io::{BufReader, ErrorKind, Read, Seek, SeekFrom};

use serde_json::json;

use super::space::{self, Body, Gather, MOST_FACES, MOST_POINTS, number, words};
use super::{Is, Look, No, PIECE, Reader, Shape};

pub(super) const READER: Reader = Reader {
    kind: "ply",
    words: "points and shapes in space",
    shape: Shape::Space,
    is: |thing| match thing.start.starts_with(b"ply\n") || thing.start.starts_with(b"ply\r\n") {
        true => Is::Sure("it begins like a PLY file"),
        false => Is::No,
    },
    about: |_| Ok(json!({})),
    read: |look| space::read(look, "ply", body),
};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Kind {
    I8,
    U8,
    I16,
    U16,
    I32,
    U32,
    F32,
    F64,
}

impl Kind {
    fn of(word: &[u8]) -> Option<Self> {
        Some(match word {
            b"char" | b"int8" => Self::I8,
            b"uchar" | b"uint8" => Self::U8,
            b"short" | b"int16" => Self::I16,
            b"ushort" | b"uint16" => Self::U16,
            b"int" | b"int32" => Self::I32,
            b"uint" | b"uint32" => Self::U32,
            b"float" | b"float32" => Self::F32,
            b"double" | b"float64" => Self::F64,
            _ => return None,
        })
    }
}

/// What a number of a row is for.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum For {
    Place(usize),
    Colour(usize),
    Corners,
    Nothing,
}

#[derive(Debug)]
struct Property {
    /// How many follow, if it is a list.
    many: Option<Kind>,
    kind: Kind,
    is_for: For,
}

/// Rows of the same kind.
#[derive(Debug)]
struct Element {
    name: Vec<u8>,
    rows: u64,
    properties: Vec<Property>,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Way {
    Text,
    Small,
    Big,
}

struct Header {
    way: Way,
    elements: Vec<Element>,
    /// Where the rows begin, and how many lines come before them.
    at: u64,
    lines: u64,
}

fn header(look: &Look<'_>) -> Result<Header, No> {
    /// No honest one is longer, also not with many comments.
    const LONGEST: u64 = 64 * 1024;
    let odd = || look.wrong("has a header that nothing here understands");
    let start = look.thing.part(0, LONGEST)?;
    let (mut way, mut elements) = (None, Vec::<Element>::new());
    let (mut at, mut lines) = (0, 0);
    for line in start.split_inclusive(|byte| *byte == b'\n') {
        at += line.len() as u64;
        lines += 1;
        let words: Vec<&[u8]> = line
            .trim_ascii()
            .split(|byte| *byte == b' ')
            .filter(|word| !word.is_empty())
            .collect();
        match words[..] {
            [b"format", word, ..] => {
                way = Some(match word {
                    b"ascii" => Way::Text,
                    b"binary_little_endian" => Way::Small,
                    b"binary_big_endian" => Way::Big,
                    _ => return Err(odd()),
                });
            }
            [b"element", name, rows] if elements.len() < 100 => {
                let rows = std::str::from_utf8(rows)
                    .ok()
                    .and_then(|rows| rows.parse().ok());
                elements.push(Element {
                    name: name.to_vec(),
                    rows: rows.ok_or_else(odd)?,
                    properties: Vec::new(),
                });
            }
            [b"property", ref own @ ..] => {
                let element = elements.last_mut().ok_or_else(odd)?;
                let (many, kind, name) = match *own {
                    [b"list", many, kind, name] => {
                        (Some(Kind::of(many).ok_or_else(odd)?), kind, name)
                    }
                    [kind, name] => (None, kind, name),
                    _ => return Err(odd()),
                };
                element.properties.push(Property {
                    many,
                    kind: Kind::of(kind).ok_or_else(odd)?,
                    is_for: for_what(&element.name, name, many.is_some()),
                });
            }
            [b"end_header"] => {
                let way = way.ok_or_else(odd)?;
                return Ok(Header {
                    way,
                    elements,
                    at,
                    lines,
                });
            }
            [] | [b"ply" | b"comment" | b"obj_info", ..] => {}
            _ => return Err(odd()),
        }
    }
    Err(odd())
}

fn for_what(element: &[u8], name: &[u8], is_list: bool) -> For {
    match (element, name) {
        (b"vertex", b"x") if !is_list => For::Place(0),
        (b"vertex", b"y") if !is_list => For::Place(1),
        (b"vertex", b"z") if !is_list => For::Place(2),
        (b"vertex", b"red" | b"r" | b"diffuse_red") if !is_list => For::Colour(0),
        (b"vertex", b"green" | b"g" | b"diffuse_green") if !is_list => For::Colour(1),
        (b"vertex", b"blue" | b"b" | b"diffuse_blue") if !is_list => For::Colour(2),
        (b"face", b"vertex_indices" | b"vertex_index") if is_list => For::Corners,
        _ => For::Nothing,
    }
}

/// The numbers of a file, one after the other, until it ends.
struct Numbers<'a> {
    look: &'a Look<'a>,
    way: Way,
    file: BufReader<File>,
    count: u32,
    /// The line that is read now, and where in it the next word is.
    line: Vec<u8>,
    at: usize,
}

/// Why there is no number.
enum Gone {
    /// The file is over.
    End,
    /// Something else stands there.
    Odd,
    No(No),
}

impl Numbers<'_> {
    fn take<const N: usize>(&mut self) -> Result<[u8; N], Gone> {
        let mut own = [0; N];
        self.file
            .read_exact(&mut own)
            .map_err(|error| match error.kind() {
                ErrorKind::UnexpectedEof => Gone::End,
                _ => Gone::No(No::Wrong(self.look.thing.trouble(&error))),
            })?;
        if self.way == Way::Big {
            own.reverse();
        }
        Ok(own)
    }

    /// Somebody can be gone by now, and the file can be very long.
    fn go_on(&mut self) -> Result<(), Gone> {
        self.count = self.count.wrapping_add(1);
        match self.count % 65536 {
            0 => self.look.go_on().map_err(Gone::No),
            _ => Ok(()),
        }
    }

    /// Each row is a line of its own, if it is text.
    fn begin(&mut self) -> Result<(), Gone> {
        use std::io::BufRead;
        /// No row is longer. What stands behind that is another row, which makes no sense.
        const LONGEST: u64 = 1024 * 1024;
        if self.way != Way::Text {
            return Ok(());
        }
        self.at = 0;
        loop {
            self.go_on()?;
            self.line.clear();
            let read = (&mut self.file)
                .take(LONGEST)
                .read_until(b'\n', &mut self.line);
            let read =
                read.map_err(|error| Gone::No(No::Wrong(self.look.thing.trouble(&error))))?;
            if read == 0 {
                return Err(Gone::End);
            }
            if !self.line.trim_ascii().is_empty() {
                return Ok(());
            }
        }
    }

    fn next(&mut self, kind: Kind) -> Result<f64, Gone> {
        if self.way == Way::Text {
            let rest = &self.line[self.at..];
            let from = rest
                .iter()
                .position(|byte| !byte.is_ascii_whitespace())
                .ok_or(Gone::Odd)?;
            let long = words(&rest[from..]).next().map_or(0, <[u8]>::len);
            self.at += from + long.max(1);
            return number(&rest[from..from + long]).ok_or(Gone::Odd);
        }
        self.go_on()?;
        Ok(match kind {
            Kind::I8 => i8::from_le_bytes(self.take()?).into(),
            Kind::U8 => u8::from_le_bytes(self.take()?).into(),
            Kind::I16 => i16::from_le_bytes(self.take()?).into(),
            Kind::U16 => u16::from_le_bytes(self.take()?).into(),
            Kind::I32 => i32::from_le_bytes(self.take()?).into(),
            Kind::U32 => u32::from_le_bytes(self.take()?).into(),
            Kind::F32 => f32::from_le_bytes(self.take()?).into(),
            Kind::F64 => f64::from_le_bytes(self.take()?),
        })
    }
}

fn body(look: &Look<'_>) -> Result<Body, No> {
    let Header {
        way,
        elements,
        at,
        lines,
    } = header(look)?;
    let named = |name: &[u8]| elements.iter().find(|one| one.name == name);
    let has_places = named(b"vertex").is_some_and(|one| {
        (0..3).all(|way| {
            one.properties
                .iter()
                .any(|own| own.is_for == For::Place(way))
        })
    });
    if !has_places {
        return Err(look.wrong("has no points with a place in it"));
    }
    let mut file = look.thing.file()?;
    file.seek(SeekFrom::Start(at))
        .map_err(|error| No::Wrong(look.thing.trouble(&error)))?;
    let mut numbers = Numbers {
        look,
        way,
        file: BufReader::with_capacity(PIECE, file),
        count: 0,
        line: Vec::new(),
        at: 0,
    };
    let mut gather = Gather::default();
    gather.body.all_faces = named(b"face").map_or(0, |one| one.rows);
    let points = named(b"vertex").map_or(0, |one| one.rows);
    // Faces count on the numbers of the points, so all of them have to stay, or no face.
    if points > MOST_POINTS as u64 || gather.body.all_faces > MOST_FACES as u64 {
        gather.without_faces();
        gather.body.trouble.has_no_faces = gather.body.all_faces > 0;
    }
    let mut row = lines;
    for (at, element) in elements.iter().enumerate() {
        // Then each row has to be read, also if nobody needs it.
        let has_points_behind = elements[at + 1..].iter().any(|one| one.name == b"vertex");
        let to_come = if has_points_behind { points } else { 0 };
        let wanted = element.name == b"vertex" || (element.name == b"face" && !gather.may_thin);
        // What comes behind the last one that somebody wants to see is not read.
        let is_last = gather.body.all > 0 && !wanted;
        if is_last
            && (gather.may_thin || gather.body.all_faces == 0 || !gather.body.faces.is_empty())
        {
            break;
        }
        // Rows without anything in them are not in the file, and there could be any number of them.
        let rows_there = if element.properties.is_empty() {
            0
        } else {
            element.rows
        };
        for done in 0..rows_there {
            row += 1;
            match rows(&mut numbers, element, &mut gather, to_come, row) {
                Ok(true) => {}
                Ok(false) if !has_points_behind => break,
                Ok(false) => {}
                // Of text, only this line is lost. Of plain numbers, nobody knows where the next begins.
                Err(Gone::Odd) => {
                    gather.body.trouble.lose(row);
                    if element.name == b"vertex" && gather.body.all_faces > 0 {
                        gather.blank();
                    }
                }
                Err(Gone::No(no)) => return Err(no),
                Err(Gone::End) => {
                    let trouble = &mut gather.body.trouble;
                    // For the points it is how many there should be. Without some faces, it is enough to say it.
                    trouble.promised.get_or_insert(element.rows.max(done));
                    if element.name == b"face" {
                        gather.body.all_faces = done;
                    }
                    return finish(look, gather);
                }
            }
        }
    }
    finish(look, gather)
}

fn finish(look: &Look<'_>, gather: Gather) -> Result<Body, No> {
    let mut body = gather.done();
    // Faces can come before the points, and then nobody could check them.
    let many = body.points.len() as u32;
    let is_there = |one: &u32| *one < many && !body.blank.contains(one);
    let all = body.faces.len();
    body.faces.retain(|face| face.iter().all(is_there));
    body.trouble.lost += (all - body.faces.len()) as u64;
    body.drop_blank();
    if body.points.is_empty() {
        return Err(look.wrong("has no points with a place in it"));
    }
    body.what = if body.faces.is_empty() {
        "points"
    } else {
        "corners"
    };
    if body.faces.is_empty() && !body.trouble.has_no_faces {
        body.all_faces = 0;
    }
    Ok(body)
}

/// Reads one row. Gives whether there is room for the next one.
fn rows(
    numbers: &mut Numbers<'_>,
    element: &Element,
    gather: &mut Gather,
    to_come: u64,
    row: u64,
) -> Result<bool, Gone> {
    let (mut place, mut colour) = ([f64::NAN; 3], [f64::NAN; 3]);
    let mut is_byte = false;
    numbers.begin()?;
    for own in &element.properties {
        if let Some(many) = own.many {
            let many = numbers.next(many)?;
            corners(numbers, own, many, gather, to_come, row)?;
            continue;
        }
        let value = numbers.next(own.kind)?;
        match own.is_for {
            For::Place(way) => place[way] = value,
            For::Colour(way) => {
                colour[way] = value;
                is_byte = own.kind == Kind::U8;
                gather.hues.may_be_shares = matches!(own.kind, Kind::F32 | Kind::F64);
            }
            For::Corners | For::Nothing => {}
        }
    }
    if element.name != b"vertex" {
        return Ok(element.name != b"face" || !gather.may_thin);
    }
    if place.iter().any(|one| !one.is_finite()) {
        gather.body.trouble.lose(row);
        // Without it, the numbers of all others would be wrong.
        if gather.body.all_faces > 0 {
            gather.blank();
        }
        return Ok(true);
    }
    let has_colour = colour.iter().all(|one| one.is_finite());
    let own = match is_byte {
        true => gather.add(place, has_colour.then(|| colour.map(|one| one as u8))),
        false => gather.add_hue(place, has_colour.then_some(colour)),
    };
    Ok(own.is_some())
}

/// A face with more than three corners becomes several with three, around its first one.
fn corners(
    numbers: &mut Numbers<'_>,
    own: &Property,
    many: f64,
    gather: &mut Gather,
    points: u64,
    row: u64,
) -> Result<(), Gone> {
    if many < 0.0 {
        return Err(Gone::Odd);
    }
    let points = points.max(gather.body.points.len() as u64) as f64;
    let (mut first, mut last, mut is_lost) = (None, None, false);
    for _ in 0..many as u64 {
        let corner = numbers.next(own.kind)?;
        if own.is_for != For::Corners {
            continue;
        }
        let is_there = corner >= 0.0 && corner < points && corner.fract() == 0.0;
        let corner = corner as u32;
        if !is_there || gather.body.blank.contains(&corner) {
            is_lost = true;
            continue;
        }
        if let (Some(first), Some(last)) = (first, last)
            && !is_lost
            && !gather.may_thin
        {
            // One face in the file can be many here.
            match gather.body.faces.len() == MOST_FACES {
                true => gather.without_faces(),
                false => gather.body.faces.push([first, last, corner]),
            }
        }
        first = first.or(Some(corner));
        last = first.filter(|one| *one != corner).map(|_| corner).or(last);
    }
    if is_lost {
        gather.body.trouble.lose(row);
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::super::space::tests::{unpack, whole};
    use super::super::testing::{ask, seen};
    use super::*;
    use serde_json::Value;

    const HEAD: &str = "comment made by a test\nelement vertex 4\nproperty float x\nproperty double y\nproperty short z\n\
        property uchar red\nproperty uchar green\nproperty uchar blue\nelement odd 2\nproperty list uchar int more\n\
        element face 2\nproperty list uchar int vertex_indices\nend_header\n";

    fn points() -> [([f64; 3], [u8; 3]); 4] {
        [
            ([0.0, 0.0, 0.0], [255, 0, 0]),
            ([3.0, 0.0, 0.0], [0, 255, 0]),
            ([3.0, 4.0, 0.0], [0, 0, 255]),
            ([0.0, 4.0, 2.0], [9, 9, 9]),
        ]
    }

    fn text() -> Vec<u8> {
        let mut file = format!("ply\nformat ascii 1.0\n{HEAD}");
        for ([x, y, z], [red, green, blue]) in points() {
            file += &format!("{x} {y} {z} {red} {green} {blue}\n");
        }
        file += "0\n2 7 7\n4 0 1 2 3\n3 0 1 2\n";
        file.into_bytes()
    }

    fn plain(is_big: bool) -> Vec<u8> {
        let way = if is_big { "big" } else { "little" };
        let mut file = format!("ply\nformat binary_{way}_endian 1.0\n{HEAD}").into_bytes();
        let mut add = |mut bytes: Vec<u8>| {
            if is_big {
                bytes.reverse();
            }
            file.extend(bytes);
        };
        for ([x, y, z], colour) in points() {
            add((x as f32).to_le_bytes().to_vec());
            add(y.to_le_bytes().to_vec());
            add((z as i16).to_le_bytes().to_vec());
            colour.into_iter().for_each(|one| add(vec![one]));
        }
        for list in [&[][..], &[7, 7], &[0, 1, 2, 3], &[0, 1, 2]] {
            add(vec![list.len() as u8]);
            list.iter()
                .for_each(|one: &i32| add(one.to_le_bytes().to_vec()));
        }
        file
    }

    fn part(file: &[u8]) -> Value {
        ask("a", file, json!({ "is": "part", "most": 100 })).expect("a part")
    }

    #[test]
    fn text_and_both_orders_of_bytes_say_the_same() {
        let text = text();
        assert_eq!(seen("a.ply", &text)["kind"], "ply");
        let said = part(&text);
        assert_eq!(whole(&said["faces"]), [0, 1, 2, 0, 2, 3, 0, 1, 2]);
        assert_eq!(unpack(&said["points"])[6..], [3.0, 4.0, 0.0, 0.0, 4.0, 2.0]);
        assert_eq!(said, part(&plain(false)));
        assert_eq!(said, part(&plain(true)));
        let sum = ask("a", &text, json!({ "is": "sum" })).expect("a sum");
        assert_eq!(
            (&sum["points"], &sum["faces"], &sum["what"]),
            (&json!(4), &json!(2), &json!("corners"))
        );
        assert_eq!(
            (&sum["has_colours"], &sum["unit"]),
            (&json!(true), &json!(null))
        );
    }

    #[test]
    fn a_cut_file_shows_what_is_there_and_says_how_many_there_should_be() {
        let whole = plain(false);
        let start = whole.len() - 4 * 17 - 1 - 9 - 17 - 13;
        let sum = |file: &[u8]| ask("a", file, json!({ "is": "sum" }));
        let two = sum(&whole[..start + 2 * 17 + 3]).expect("two points");
        assert_eq!(
            (&two["points"], &two["what"]),
            (&json!(2), &json!("points"))
        );
        assert_eq!(two["trouble"]["promised"], 4);
        let no = sum(&whole[..start + 3]).expect_err("no point");
        assert!(matches!(no, No::Wrong(words) if words.contains("no points")));
        for end in 0..whole.len() {
            _ = sum(&whole[..end]);
        }
    }

    #[test]
    fn what_a_header_claims_does_no_harm() {
        let huge = HEAD
            .replace("vertex 4", "vertex 18446744073709551615")
            .replace("face 2", "face 99999999999");
        let file = format!("ply\nformat ascii 1.0\n{huge}1 2 3 0 0 0\n");
        let sum = ask("a", file.as_bytes(), json!({ "is": "sum" })).expect("a sum");
        assert_eq!(sum["points"], 1);
        let sum = |head: &str, rows: &[u8]| {
            let file = [
                format!("ply\nformat binary_little_endian 1.0\n{head}end_header\n").as_bytes(),
                rows,
            ]
            .concat();
            ask("a", &file, json!({ "is": "sum" }))
        };
        let point = "element vertex 1\nproperty char x\nproperty char y\nproperty char z\n";
        let list = format!("{point}element face 1\nproperty list uint int vertex_indices\n");
        let said = sum(&list, b"\x01\x02\x03\xff\xff\xff\xff\0\0\0\0").expect("a point");
        assert_eq!(
            (&said["points"], &said["what"]),
            (&json!(1), &json!("points"))
        );
        // Rows with nothing in them take no time.
        let nothing = format!("element odd 18446744073709551615\n{point}");
        _ = sum(&nothing, b"\x01\x02\x03");
        sum("element vertex 1\nproperty char x\n", b"\x01").expect_err("no place");
        sum("element vertex lots\n", b"").expect_err("no number");
        sum("property char x\n", b"").expect_err("of nothing");
        ask(
            "a",
            b"ply\nformat ascii 1.0\nelement vertex 3\n",
            json!({ "is": "sum" }),
        )
        .expect_err("no end");
    }

    #[test]
    fn faces_that_name_points_that_are_not_there_are_counted() {
        let file = String::from_utf8(text())
            .expect("text")
            .replace("3 0 1 2\n", "3 0 1 9\n");
        let sum = ask("a", file.as_bytes(), json!({ "is": "sum" })).expect("a sum");
        assert_eq!(
            (&sum["trouble"]["lost"], &sum["faces"]),
            (&json!(1), &json!(2))
        );
        assert_eq!(whole(&part(file.as_bytes())["faces"]), [0, 1, 2, 0, 2, 3]);
    }

    #[test]
    fn a_broken_line_of_a_point_does_not_move_the_faces() {
        let head = "element vertex 5\nproperty float x\nproperty float y\nproperty float z\nelement face 2\nproperty list uchar int vertex_indices\nend_header\n";
        for odd in ["oops 0 0", "nan 0 0"] {
            let file = format!(
                "ply\nformat ascii 1.0\n{head}{odd}\n5 0 0\n6 0 0\n5 1 0\n6 1 0\n3 1 2 3\n3 0 1 2\n"
            );
            let said = part(file.as_bytes());
            assert_eq!(
                unpack(&said["points"]),
                [0.0, 0.0, 0.0, 1.0, 0.0, 0.0, 0.0, 1.0, 0.0],
                "{odd}"
            );
            assert_eq!(whole(&said["faces"]), [0, 1, 2], "{odd}");
            let sum = ask("a", file.as_bytes(), json!({ "is": "sum" })).expect("a sum");
            assert_eq!(sum["low"], json!([5.0, 0.0, 0.0]), "{odd}");
            // The point, and the face that counts on it.
            assert_eq!(sum["trouble"]["lost"], 2, "{odd}");
        }
    }

    #[test]
    fn faces_with_so_many_corners_that_they_do_not_fit_are_said() {
        let corners = MOST_FACES + 3;
        let mut file = b"ply\nformat binary_little_endian 1.0\nelement vertex 3\nproperty char x\nproperty char y\nproperty char z\n\
            element face 1\nproperty list uint uchar vertex_indices\nend_header\n"
            .to_vec();
        file.extend([0, 0, 0, 1, 0, 0, 0, 1, 0]);
        file.extend((corners as u32).to_le_bytes());
        file.extend((0..corners).map(|one| if one == 0 { 0 } else { 1 + (one % 2) as u8 }));
        let sum = ask("a", &file, json!({ "is": "sum" })).expect("a sum");
        assert_eq!(
            (&sum["trouble"]["has_no_faces"], &sum["what"]),
            (&json!(true), &json!("points"))
        );
    }

    #[test]
    fn what_comes_before_the_points_does_not_move_them() {
        let place = "property float x\nproperty float y\nproperty float z\n";
        let triangle: Vec<u8> = [0f32, 0., 0., 1., 0., 0., 0., 1., 0.]
            .iter()
            .flat_map(|one| one.to_le_bytes())
            .collect();
        let face = [3, 0, 0, 0, 0, 1, 0, 0, 0, 2, 0, 0, 0];
        let list = "property list uchar int vertex_indices\n";
        let camera = [7f32, 8.].map(f32::to_le_bytes).concat();
        // With too many faces to keep, only the points show.
        for faces in [1, 5_000_000] {
            let head = format!(
                "ply\nformat binary_little_endian 1.0\nelement camera 2\nproperty float a\nelement vertex 3\n{place}element face {faces}\n{list}end_header\n"
            );
            let said = part(&[head.as_bytes(), &camera, &triangle, &face].concat());
            assert_eq!(
                unpack(&said["points"]),
                [0., 0., 0., 1., 0., 0., 0., 1., 0.]
            );
        }
        let head = format!(
            "ply\nformat binary_little_endian 1.0\nelement face 2\n{list}element vertex 3\n{place}end_header\n"
        );
        let mut bad = face;
        bad[9] = 3;
        let file = [head.as_bytes(), &face, &bad, &triangle].concat();
        let said = part(&file);
        assert_eq!(whole(&said["faces"]), [0, 1, 2], "faces can come first");
        let sum = ask("a", &file, json!({ "is": "sum" })).expect("a sum");
        assert_eq!(
            (&sum["points"], &sum["trouble"]["lost"]),
            (&json!(3), &json!(1))
        );
    }

    #[test]
    fn so_many_corners_in_one_face_do_not_move_the_points_behind_it() {
        let corners = MOST_FACES + 3;
        let mut file = b"ply\nformat binary_little_endian 1.0\nelement face 1\nproperty list uint uchar vertex_indices\nelement vertex 3\n\
            property char x\nproperty char y\nproperty char z\nend_header\n"
            .to_vec();
        file.extend((corners as u32).to_le_bytes());
        file.extend((0..corners).map(|one| if one == 0 { 0 } else { 1 + (one % 2) as u8 }));
        file.extend([0, 0, 0, 9, 0, 0, 0, 9, 0]);
        let sum = ask("a", &file, json!({ "is": "sum" })).expect("a sum");
        assert_eq!(
            (&sum["trouble"]["has_no_faces"], &sum["high"]),
            (&json!(true), &json!([9.0, 9.0, 0.0]))
        );
    }

    #[test]
    fn colours_go_as_far_as_the_file_lets_them() {
        let colours = |kind: &str, rows: [&str; 2]| {
            let [one, two] = rows;
            let file = format!(
                "ply\nformat ascii 1.0\nelement vertex 2\nproperty float x\nproperty float y\nproperty float z\n\
                property {kind} red\nproperty {kind} green\nproperty {kind} blue\nend_header\n0 0 0 {one}\n1 0 0 {two}\n"
            );
            space::tests::colours(&part(file.as_bytes()))
        };
        let wanted = [[255, 128, 0], [0, 0, 1]];
        assert_eq!(colours("uchar", ["255 128 0", "0 0 1"]), wanted);
        assert_eq!(colours("float", ["255 128 0", "0 0 1"]), wanted);
        assert_eq!(colours("ushort", ["65535 32896 0", "0 0 257"]), wanted);
        assert_eq!(colours("ushort", ["255 128 0", "0 0 1"]), wanted);
        assert_eq!(
            colours("float", ["1 0.5 0", "0 0 1"]),
            [[255, 128, 0], [0, 0, 255]]
        );
    }
}
