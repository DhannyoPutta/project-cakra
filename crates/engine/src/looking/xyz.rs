//! XYZ: places as plain numbers, one in each line. Chemists write how many atoms there are, a line
//! with words, and then the atoms, and can do so again for the next moment. Whoever scans a room
//! writes only the places, and maybe a colour behind them.

use std::collections::VecDeque;

use serde_json::json;

use super::space::{self, Atom, Body, By, Gather, number, spot, words};
use super::{Is, Look, No, Reader, Shape, is_text, molecule};
use crate::things::Thing;

pub(super) const READER: Reader = Reader {
    kind: "xyz",
    words: "places in space",
    shape: Shape::Space,
    is: |thing| {
        let is_named = matches!(
            &thing.ending[..],
            "xyz" | "pts" | "asc" | "xyzrgb" | "xyzn" | "extxyz"
        );
        match way_of(thing) {
            Some(Way::Atoms) if is_named => {
                Is::Sure("it begins with a number of atoms, and then has their places")
            }
            // A list of anything can look like that.
            Some(Way::Atoms) if are_atoms(thing) => Is::Maybe,
            Some(Way::Atoms) => Is::No,
            Some(Way::Points { .. }) if is_named => Is::Sure("each line is a place"),
            Some(Way::Points { .. }) => Is::Maybe,
            None => Is::No,
        }
    },
    about: |_| Ok(json!({})),
    read: |look| space::read(look, "xyz", body),
};

/// What its lines are.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Way {
    Atoms,
    /// `before` lines come first, such as how many points there are.
    Points {
        before: u64,
    },
}

fn way_of(thing: &Thing) -> Option<Way> {
    if !is_text(thing) {
        return None;
    }
    let lines: VecDeque<&[u8]> = thing.start.split(|byte| *byte == b'\n').collect();
    let many = lines.len();
    let is_cut = thing.bytes > thing.start.len() as u64;
    // The last one of them can have only its start here.
    let lines = || {
        lines
            .iter()
            .take(if is_cut { many - 1 } else { many })
            .copied()
    };
    let is_count = |line: &[u8]| {
        let mut words = words(line);
        let count = words
            .next()
            .and_then(|word| std::str::from_utf8(word).ok()?.parse::<u64>().ok());
        count.is_some() && words.next().is_none()
    };
    let is_place = |line: &[u8]| spot(&mut words(line)).is_some();
    let first = lines().next()?;
    if is_count(first) {
        return match lines().nth(2) {
            Some(third) if atom(third).is_some() && !is_place(third) => Some(Way::Atoms),
            // An atom can be written as its number, and then it stands before three others.
            Some(third) if atom(third).is_some() && !is_place(lines().nth(1)?) => Some(Way::Atoms),
            _ if is_place(lines().nth(1)?) => Some(Way::Points { before: 1 }),
            _ => None,
        };
    }
    // Names of the columns can stand on top.
    let before = lines().take(3).position(is_place)? as u64;
    let rest = lines()
        .skip(before as usize)
        .filter(|line| !line.trim_ascii().is_empty());
    let (mut good, mut all) = (0, 0);
    for line in rest.take(20) {
        all += 1;
        good += usize::from(is_place(line));
    }
    (good * 10 >= all * 7).then_some(Way::Points { before })
}

/// Whether each line that one sees, up to as many as it says, is an atom of an element that there is.
fn are_atoms(thing: &Thing) -> bool {
    let is_cut = thing.bytes > thing.start.len() as u64;
    let mut lines: Vec<&[u8]> = thing.start.split(|byte| *byte == b'\n').collect();
    lines.truncate(lines.len() - usize::from(is_cut));
    let many = lines.first().and_then(|line| number(line)).unwrap_or(0.0);
    let is_real = |line: &&[u8]| {
        let element = atom(line).map(|(element, _)| element);
        element.is_some_and(|own| {
            ELEMENTS
                .iter()
                .any(|one| molecule::as_element(one.as_bytes()) == own)
        })
    };
    let seen = lines.iter().skip(2).take(many as usize);
    let all = seen.len();
    (is_cut || all as f64 == many) && all > 0 && seen.filter(|line| is_real(line)).count() == all
}

/// Its element, and where it is.
fn atom(line: &[u8]) -> Option<([u8; 2], [f64; 3])> {
    // A line with commas is one of a table.
    let mut words = words(line).filter(|_| !line.contains(&b','));
    let name = words.next()?;
    let element = match name.first()?.is_ascii_digit() {
        true => molecule::as_element(element_of(number(name)?)?.as_bytes()),
        // `C1` is a C with a number of its own.
        false => {
            let end = name.iter().position(|byte| !byte.is_ascii_alphabetic());
            let word = &name[..end.unwrap_or(name.len())];
            match word.len() {
                1 | 2 => molecule::as_element(word),
                _ => return None,
            }
        }
    };
    Some((element, spot(&mut words)?))
}

/// In the order of their numbers.
pub(super) const ELEMENTS: &[&str] = &[
    "H", "He", "Li", "Be", "B", "C", "N", "O", "F", "Ne", "Na", "Mg", "Al", "Si", "P", "S", "Cl",
    "Ar", "K", "Ca", "Sc", "Ti", "V", "Cr", "Mn", "Fe", "Co", "Ni", "Cu", "Zn", "Ga", "Ge", "As",
    "Se", "Br", "Kr", "Rb", "Sr", "Y", "Zr", "Nb", "Mo", "Tc", "Ru", "Rh", "Pd", "Ag", "Cd", "In",
    "Sn", "Sb", "Te", "I", "Xe", "Cs", "Ba", "La", "Ce", "Pr", "Nd", "Pm", "Sm", "Eu", "Gd", "Tb",
    "Dy", "Ho", "Er", "Tm", "Yb", "Lu", "Hf", "Ta", "W", "Re", "Os", "Ir", "Pt", "Au", "Hg", "Tl",
    "Pb", "Bi", "Po", "At", "Rn", "Fr", "Ra", "Ac", "Th", "Pa", "U", "Np", "Pu", "Am", "Cm", "Bk",
    "Cf", "Es", "Fm", "Md", "No", "Lr", "Rf", "Db", "Sg", "Bh", "Hs", "Mt", "Ds", "Rg", "Cn", "Nh",
    "Fl", "Mc", "Lv", "Ts", "Og",
];

fn element_of(number: f64) -> Option<&'static str> {
    (number.fract() == 0.0 && number >= 1.0)
        .then(|| ELEMENTS.get(number as usize - 1).copied())
        .flatten()
}

fn body(look: &Look<'_>) -> Result<Body, No> {
    match way_of(look.thing) {
        Some(Way::Atoms) => atoms(look),
        Some(Way::Points { before }) => points(look, before),
        None => Err(look.wrong("has no places in its first lines")),
    }
}

fn atoms(look: &Look<'_>) -> Result<Body, No> {
    /// More moments than that are not told apart.
    const MOST_MODELS: usize = 10_000;
    let mut gather = Gather::default();
    let mut elements = By::new("element");
    let mut title = None;
    // How many lines of the molecule are still to come, and the words before the first of them.
    let (mut left, mut has_words, mut from) = (0u64, false, 0);
    space::lines(look, &mut |count, line| {
        let many = gather.body.points.len();
        if left == 0 && !has_words {
            if many > from {
                gather.body.models.push(from..many);
                from = many;
            }
            if line.trim_ascii().is_empty() {
                return Ok(true);
            }
            let Some(next) = number(line).filter(|one| *one >= 1.0) else {
                // Behind the last atom, anything can stand there.
                gather.body.trouble.lose(count);
                return Ok(false);
            };
            left = next as u64;
            has_words = true;
            gather.body.trouble.is_cut = gather.body.models.len() == MOST_MODELS;
            return Ok(!gather.body.trouble.is_cut);
        }
        if has_words {
            has_words = false;
            let words = String::from_utf8_lossy(line.trim_ascii()).into_owned();
            title = title
                .take()
                .or(Some(words.chars().take(200).collect::<String>()));
            return Ok(true);
        }
        left -= 1;
        let Some((element, at)) = atom(line) else {
            gather.body.trouble.lose(count);
            return Ok(true);
        };
        if gather.add(at, None).is_none() {
            return Ok(false);
        }
        let name = String::from_utf8_lossy(&element)
            .trim_end_matches('\0')
            .to_owned();
        let group = elements.group(&name);
        elements.of.push(group);
        gather.body.atoms.push(Atom {
            name: molecule::letters(&element),
            element,
            ..Atom::default()
        });
        Ok(true)
    })?;
    let mut body = gather.done();
    let many = body.points.len();
    if many == 0 {
        return Err(look.wrong("has no atoms with a place"));
    }
    if left > 0 && !body.trouble.is_cut {
        body.trouble.promised = Some((many as u64).saturating_add(left));
    }
    if many > from {
        body.models.push(from..many);
    }
    if body.models.len() < 2 {
        body.models.clear();
        molecule::bonds(&mut body, 0..many);
    } else {
        for model in body.models.clone() {
            look.go_on()?;
            molecule::bonds(&mut body, model);
        }
    }
    body.what = "atoms";
    body.unit = Some("Å");
    body.title = title.filter(|title| !title.is_empty());
    body.by = vec![elements];
    Ok(body)
}

fn points(look: &Look<'_>, before: u64) -> Result<Body, No> {
    let mut gather = Gather {
        may_thin: true,
        ..Gather::default()
    };
    gather.hues.may_be_shares = true;
    space::lines(look, &mut |count, line| {
        if count <= before || line.trim_ascii().is_empty() {
            return Ok(true);
        }
        let mut own = words(line);
        match spot(&mut own) {
            Some(at) => _ = gather.add_hue(at, colour_in(own)),
            None => gather.body.trouble.lose(count),
        }
        Ok(true)
    })?;
    // The same three numbers can be a colour, where the surface looks, or anything measured.
    let hues = &gather.hues;
    let is_look = match &look.thing.ending[..] {
        "xyzrgb" => false,
        "xyzn" => true,
        _ => !hues.is_no_look,
    };
    if is_look || hues.is_measured || hues.goes_beyond(255.0) {
        gather.hues = space::Hues::default();
    }
    let mut body = gather.done();
    if body.points.is_empty() {
        return Err(look.wrong("has no places in it"));
    }
    body.what = "points";
    Ok(body)
}

/// Three numbers at the end, with how bright the point is before them or not.
fn colour_in<'a>(words: impl Iterator<Item = &'a [u8]>) -> Option<[f64; 3]> {
    let (mut all, mut many) = ([0.0; 4], 0);
    for word in words {
        *all.get_mut(many)? = number(word)?;
        many += 1;
    }
    match many {
        3 => Some([all[0], all[1], all[2]]),
        4 => Some([all[1], all[2], all[3]]),
        _ => None,
    }
}

#[cfg(test)]
mod tests {
    use super::super::space::tests::{unpack, whole};
    use super::super::testing::{ask, seen};
    use super::*;

    const WATER: &str = "3\nwater\nO 0 0 0.117\nH 0 0.757 -0.469\nH 0 -0.757 -0.469\n";

    #[test]
    fn a_molecule_has_elements_and_bonds() {
        assert_eq!(seen("water.xyz", WATER.as_bytes())["kind"], "xyz");
        let sum = ask("a.xyz", WATER.as_bytes(), json!({ "is": "sum" })).expect("a sum");
        assert_eq!(
            (&sum["what"], &sum["unit"], &sum["title"]),
            (&json!("atoms"), &json!("Å"), &json!("water"))
        );
        assert_eq!(
            sum["by"][0]["groups"],
            json!([{ "name": "O", "many": 1 }, { "name": "H", "many": 2 }])
        );
        let part = ask(
            "a.xyz",
            WATER.as_bytes(),
            json!({ "is": "part", "most": 10 }),
        )
        .expect("a part");
        assert_eq!(whole(&part["bonds"]), [0, 1, 0, 2], "and not from H to H");
        let one = ask(
            "a.xyz",
            WATER.as_bytes(),
            json!({ "is": "one", "at": 1, "near": 2 }),
        )
        .expect("one");
        assert_eq!(
            (&one["near"][0]["words"], &one["near"][0]["away"]),
            (&json!("O"), &json!(0.9573))
        );
        assert_eq!(one["near"][1]["away"], 1.514);
        // Numbers in place of names.
        let same = WATER.replace("O ", "8 ").replace("H ", "1 ");
        let same = ask("a.xyz", same.as_bytes(), json!({ "is": "sum" })).expect("a sum");
        assert_eq!(same["by"], sum["by"]);
    }

    #[test]
    fn a_movement_has_a_model_for_each_moment() {
        let all = WATER.repeat(3);
        let sum = ask("a.xyz", all.as_bytes(), json!({ "is": "sum" })).expect("a sum");
        assert_eq!((&sum["models"], &sum["points"]), (&json!(3), &json!(9)));
        let part = ask(
            "a.xyz",
            all.as_bytes(),
            json!({ "is": "part", "most": 10, "model": 2 }),
        )
        .expect("a part");
        assert_eq!(whole(&part["ids"]), [6, 7, 8]);
    }

    #[test]
    fn fewer_atoms_than_it_says_is_said() {
        let file = WATER.replacen('3', "4000000000", 1);
        let sum = ask("a.xyz", file.as_bytes(), json!({ "is": "sum" })).expect("a sum");
        assert_eq!(
            (&sum["points"], &sum["trouble"]["promised"]),
            (&json!(3), &json!(4_000_000_000u64))
        );
    }

    #[test]
    fn a_cloud_is_only_places_and_maybe_colours() {
        let file = "x y z r g b\n1000000.25 2 3 255 0 0\n1000001.25 2 3 0 255 0\noops\n1000000.25 5 7 0 0 255\n";
        assert_eq!(seen("a.xyz", file.as_bytes())["kind"], "xyz");
        assert_eq!(
            seen("a.csv", file.as_bytes())["kind"],
            "lines",
            "as a table, unless someone says so"
        );
        let sum = ask("a.xyz", file.as_bytes(), json!({ "is": "sum" })).expect("a sum");
        assert_eq!(
            (&sum["what"], &sum["unit"], &sum["points"]),
            (&json!("points"), &json!(null), &json!(3))
        );
        assert_eq!(
            (&sum["low"], &sum["high"]),
            (
                &json!([1_000_000.25, 2.0, 3.0]),
                &json!([1_000_001.25, 5.0, 7.0])
            )
        );
        assert_eq!(
            (&sum["trouble"]["lost"], &sum["trouble"]["first"]),
            (&json!(1), &json!(4))
        );
        let part = ask(
            "a.xyz",
            file.as_bytes(),
            json!({ "is": "part", "most": 10 }),
        )
        .expect("a part");
        // Far away from nothing, short numbers would not be exact any more.
        assert_eq!(unpack(&part["points"])[3..6], [1.0, 0.0, 0.0]);
        assert_eq!(part["colours"], "/wAAAP8AAAD/");
        let one = ask(
            "a.xyz",
            file.as_bytes(),
            json!({ "is": "one", "at": 0, "near": 5.0 }),
        )
        .expect("one");
        assert_eq!(one["near"][1]["away"], 5.0);
        // How many there are can stand on top, and how bright each one is behind its place.
        let scan = "2\n0 0 0 -1204 10 20 30\n1 1 1 -900 40 50 60\n";
        let part = ask(
            "a.pts",
            scan.as_bytes(),
            json!({ "is": "part", "most": 10 }),
        )
        .expect("a part");
        assert_eq!(
            (&part["all"], &part["colours"]),
            (&json!(2), &json!("ChQeKDI8"))
        );
    }

    #[test]
    fn elements_as_numbers_can_have_many_words_on_top() {
        let file = WATER
            .replace("O ", "8 ")
            .replace("H ", "1 ")
            .replace("water", "energy -76.4 after 12 steps");
        assert_eq!(seen("a.xyz", file.as_bytes())["kind"], "xyz");
        let sum = ask("a.xyz", file.as_bytes(), json!({ "is": "sum" })).expect("a sum");
        assert_eq!((&sum["what"], &sum["points"]), (&json!("atoms"), &json!(3)));
    }

    #[test]
    fn colours_have_one_scale_in_all_of_the_file() {
        let of = |name: &str, file: &str| {
            let part = json!({ "is": "part", "most": 10 });
            space::tests::colours(&ask(name, file.as_bytes(), part).expect("a part"))
        };
        let shares = "0 0 0 1 1 1\n1 0 0 1.0 0.0 0.0\n2 0 0 0.5 0.25 0.75\n";
        assert_eq!(
            of("a.xyzrgb", shares),
            [[255, 255, 255], [255, 0, 0], [128, 64, 191]]
        );
        let bytes = "0 0 0 1 1 1\n1 0 0 1 0 0\n2 0 0 128 64 191\n";
        assert_eq!(of("a.xyz", bytes), [[1, 1, 1], [1, 0, 0], [128, 64, 191]]);
        // The same numbers can say where a surface looks, and then each is as long as 1.
        let looks = "0 0 0 0 0 1\n1 0 0 0.6 0 0.8\n";
        assert_eq!(of("a.xyz", looks), [[0; 3]; 0]);
        assert_eq!(
            of("a.xyzrgb", looks),
            [[0, 0, 255], [153, 0, 204]],
            "its name says it"
        );
        assert_eq!(
            of("a.xyz", "0 0 0 0.5 0.5 0.1\n1 0 0 -0.6 0 0.8\n"),
            [[0; 3]; 0]
        );
        assert_eq!(
            of("a.xyz", "0 0 0 120.5 99.1 7\n1 0 0 3 4 5\n"),
            [[0; 3]; 0],
            "measures"
        );
    }

    #[test]
    fn a_table_or_a_list_is_no_molecule() {
        for (name, file) in [
            (
                "sales.csv",
                "2024\nquarter,jan,feb,mar\nQ1,10,20,30\nQ2,11,21,31\n",
            ),
            ("graph.txt", "3\nfriends of\nAl 1 2 3\nBo 2 3 1\nCy 3 1 2\n"),
            ("teams.txt", "2\nwins\nC 1 2 3\nthe end of it\n"),
        ] {
            assert_eq!(seen(name, file.as_bytes())["kind"], "lines", "{name}");
        }
        // Somebody can still say that it is one.
        let can = seen("water.txt", WATER.as_bytes())["can"].clone();
        let can: Vec<_> = can
            .as_array()
            .expect("a list")
            .iter()
            .map(|one| one["kind"].clone())
            .collect();
        assert!(can.contains(&json!("xyz")), "{can:?}");
        assert_eq!(seen("water.xyz", WATER.as_bytes())["kind"], "xyz");
        // A broken line in a file with the right name is said, and does not hide the rest.
        let broken = WATER.replace("H 0 0.757", "H 0 oops");
        let sum = ask("a.xyz", broken.as_bytes(), json!({ "is": "sum" })).expect("a sum");
        assert_eq!(
            (&sum["points"], &sum["trouble"]["lost"]),
            (&json!(2), &json!(1))
        );
    }

    #[test]
    fn more_moments_than_fit_are_said() {
        let file = "1\nt\nH 0 0 0\n".repeat(10_050);
        let sum = ask("a.xyz", file.as_bytes(), json!({ "is": "sum" })).expect("a sum");
        assert_eq!(
            (&sum["models"], &sum["points"], &sum["trouble"]["is_cut"]),
            (&json!(10_000), &json!(10_000), &json!(true))
        );
    }
}
