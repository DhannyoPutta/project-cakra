//! Which pieces of a protein are wound up or stretched out, for files that do not say it. Found as
//! Kabsch and Sander did in 1983 (doi 10.1002/bip.360221211): by which parts hold on to each other
//! through a hydrogen.

use std::collections::HashSet;
use std::ops::Range;

use super::molecule::letters;
use super::space::{Atom, Body, By, away};

/// The atoms that go through each part of a protein.
struct Part {
    atoms: Range<usize>,
    nitrogen: [f32; 3],
    middle: [f32; 3],
    carbon: [f32; 3],
    oxygen: [f32; 3],
    /// Where the hydrogen at its nitrogen has to be. The first part has none there, and neither has
    /// a proline.
    hydrogen: Option<[f32; 3]>,
    /// Counts up wherever a chain begins or has a hole.
    run: usize,
}

fn parts_of(body: &Body, model: Range<usize>, kinds: &By) -> Vec<Part> {
    let mut all: Vec<Part> = Vec::new();
    let (mut next, mut run) = (model.start, 0);
    for own in body.atoms[model].chunk_by(Atom::is_beside) {
        let atoms = next..next + own.len();
        next = atoms.end;
        if kinds.groups[usize::from(kinds.of[atoms.start])] != "protein" {
            continue;
        }
        let at = |name: &str| {
            let name = letters(name.as_bytes());
            let place = own.iter().position(|one| one.name == name)?;
            Some(body.points[atoms.start + place])
        };
        let oxygen = at("O").or(at("OT1")).or(at("O1"));
        let (Some(nitrogen), Some(middle), Some(carbon), Some(oxygen)) =
            (at("N"), at("CA"), at("C"), oxygen)
        else {
            run += 1;
            continue;
        };
        let before = all.last();
        let before = before.filter(|one| one.run == run && away(one.carbon, nitrogen) < 2.5);
        // It points away from the oxygen of the part before, and is 1 Å long.
        let hydrogen = before
            .filter(|_| own[0].residue != letters(b"PRO"))
            .map(|one| {
                let long = away(one.carbon, one.oxygen).max(1e-3) as f32;
                [0, 1, 2].map(|way| nitrogen[way] + (one.carbon[way] - one.oxygen[way]) / long)
            });
        run += usize::from(before.is_none());
        all.push(Part {
            atoms,
            nitrogen,
            middle,
            carbon,
            oxygen,
            hydrogen,
            run,
        });
    }
    all
}

/// For each part those others whose middle is near enough for a bond, each pair in both lists.
fn near(all: &[Part]) -> Vec<Vec<u32>> {
    const FAR: f64 = 9.0;
    /// In a real protein there are never more of them.
    const MOST: usize = 60;
    let box_of = |one: &Part| {
        one.middle
            .map(|at| (f64::from(at) / FAR).floor().clamp(-1e6, 1e6) as i32)
    };
    let mut boxes: Vec<([i32; 3], u32)> = all.iter().map(box_of).zip(0..).collect();
    boxes.sort_unstable();
    let mut near = vec![Vec::new(); all.len()];
    for (own, one) in &boxes {
        for step in 0..27 {
            let other = [
                own[0] + step % 3 - 1,
                own[1] + step / 3 % 3 - 1,
                own[2] + step / 9 - 1,
            ];
            let from = boxes.partition_point(|one| one.0 < other);
            let inside = boxes[from..].iter().take_while(|one| one.0 == other);
            for (_, other) in inside.take(MOST) {
                let far = away(all[*one as usize].middle, all[*other as usize].middle);
                if other != one && far < FAR && near[*one as usize].len() < 4 * MOST {
                    near[*one as usize].push(*other);
                }
            }
        }
    }
    near
}

/// Names the pieces of one model. What is no protein, and what has too few atoms, stays as it is.
pub(super) fn find(body: &Body, model: Range<usize>, kinds: &mut By) {
    let all = parts_of(body, model, kinds);
    let near = near(&all);
    // The oxygens that the hydrogen of each part holds on to.
    let holds: Vec<Vec<u32>> = (0..all.len())
        .map(|one| {
            let own = &all[one];
            let Some(hydrogen) = own.hydrogen else {
                return Vec::new();
            };
            let is_held = |other: &&u32| {
                let to = &all[**other as usize];
                let share = |a, b| 1.0 / away(a, b).max(0.5);
                let energy = share(to.oxygen, own.nitrogen) + share(to.carbon, hydrogen)
                    - share(to.oxygen, hydrogen)
                    - share(to.carbon, own.nitrogen);
                // In kcal/mol, with the charges that the two of them chose.
                **other as usize + 1 != one && 27.9 * energy < -0.5
            };
            near[one].iter().filter(is_held).copied().collect()
        })
        .collect();
    let many = all.len();
    let is_one = |from: usize, to: usize| from < many && to < many && all[from].run == all[to].run;
    // Whether the oxygen of one holds the hydrogen of the other.
    let bond = |oxygen: usize, hydrogen: usize| {
        oxygen < many && hydrogen < many && holds[hydrogen].contains(&(oxygen as u32))
    };

    #[derive(Clone, Copy, PartialEq)]
    enum Fold {
        None,
        /// From each part to the one that holds on to it are so many steps.
        Helix(usize),
        Sheet,
    }
    let mut folds = vec![Fold::None; many];
    // Two turns beside each other are the start of a helix.
    let turn = |one: usize, long: usize| is_one(one, one + long) && bond(one, one + long);
    let helix = |folds: &mut Vec<Fold>, long: usize| {
        for one in 1..many {
            let is_free = |folds: &[Fold]| {
                (one..one + long).all(|at| {
                    // One that goes on is the same one.
                    let is_own =
                        |fold: &Fold| matches!(fold, Fold::None) || *fold == Fold::Helix(long);
                    folds.get(at).is_some_and(is_own)
                })
            };
            let is_helix = is_one(one - 1, one) && turn(one - 1, long) && turn(one, long);
            // The usual kind comes first, and the other two take only what is left.
            if is_helix && (long == 4 || is_free(folds)) {
                folds[one..one + long].fill(Fold::Helix(long));
            }
        }
    };
    helix(&mut folds, 4);

    // Two parts side by side, and whether both of their chains go the same way.
    let mut bridges: HashSet<(usize, usize, bool)> = HashSet::new();
    for (one, others) in near.iter().enumerate() {
        for other in others.iter().map(|other| *other as usize) {
            let is_whole = |at: usize| at > 0 && is_one(at - 1, at) && is_one(at, at + 1);
            let is_close = is_one(one, other) && other < one + 3;
            if other <= one || is_close || !is_whole(one) || !is_whole(other) {
                continue;
            }
            let same = bond(one - 1, other) && bond(other, one + 1)
                || bond(other - 1, one) && bond(one, other + 1);
            let against = bond(one, other) && bond(other, one)
                || bond(one - 1, other + 1) && bond(other - 1, one + 1);
            if same || against {
                bridges.insert((one, other, same));
            }
        }
    }
    for &(one, other, same) in &bridges {
        // The next one is right beside it, or one of the two chains bulges out a bit.
        for (long, wide) in (1..=5).flat_map(|wide| [(1, wide), (2, wide), (wide, 1), (wide, 2)]) {
            let next = match same {
                true => (one + long, other + wide),
                // There is none before the first one.
                false => (one + long, other.wrapping_sub(wide)),
            };
            if !bridges.contains(&(next.0, next.1, same)) {
                continue;
            }
            let ends = [(one, next.0), (other.min(next.1), other.max(next.1))];
            for (from, to) in ends.into_iter().filter(|(from, to)| is_one(*from, *to)) {
                let free = folds[from..=to].iter_mut();
                free.filter(|fold| **fold == Fold::None)
                    .for_each(|fold| *fold = Fold::Sheet);
            }
        }
    }
    helix(&mut folds, 3);
    helix(&mut folds, 5);

    // If none of them holds on to another one, all of it is only a protein.
    if folds.iter().all(|one| *one == Fold::None) {
        return;
    }
    for (part, fold) in all.iter().zip(folds) {
        let name = match fold {
            Fold::Helix(_) => "helix",
            Fold::Sheet => "sheet",
            Fold::None => "loop",
        };
        let group = kinds.group(name);
        kinds.of[part.atoms.clone()].fill(group);
    }
}

#[cfg(test)]
mod tests {
    use super::super::space::tests::whole;
    use super::super::testing::ask;
    use serde_json::{Value, json};

    fn said(file: &str, ask_: Value) -> Value {
        ask("a.pdb", file.as_bytes(), ask_).expect("an answer")
    }

    /// One letter for each part: helix, sheet or neither.
    fn folds(file: &str) -> String {
        let (sum, paths) = (
            said(file, json!({ "is": "sum" })),
            said(file, json!({ "is": "part", "most": 10_000 })),
        );
        let first = whole(&sum["chains"][0]["first"]);
        let of = super::super::space::tests::short(&paths["by"][0]);
        let name = |at: &u32| {
            let group = usize::from(of[*at as usize]);
            match sum["by"][0]["groups"][group]["name"].as_str() {
                Some("helix") => 'H',
                Some("sheet") => 'S',
                Some("loop") => '-',
                _ => '?',
            }
        };
        first.iter().map(name).collect()
    }

    const UBIQUITIN: &str = include_str!("ubiquitin.pdb");

    #[test]
    fn a_protein_has_the_pieces_that_others_find_in_it() {
        // As the program of Kabsch and Sander has them for this one.
        let wanted = "-SSSSSS----SSSSS------HHHHHHHHHHHH---HHHSSSSS--SS-------HHH------SSSSSS-----";
        assert_eq!(folds(UBIQUITIN), wanted);
        let sum = said(UBIQUITIN, json!({ "is": "sum" }));
        assert_eq!(sum["folds"], "worked out");
        // No group is left that nothing is in.
        assert_eq!(sum["by"][0]["groups"].as_array().map(Vec::len), Some(3));
    }

    /// The place of an atom by the three before it: how long the bond is, and both of its angles.
    fn next(before: [[f64; 3]; 3], long: f64, bend: f64, turn: f64) -> [f64; 3] {
        let minus = |a: [f64; 3], b: [f64; 3]| [0, 1, 2].map(|way| a[way] - b[way]);
        let across = |a: [f64; 3], b: [f64; 3]| {
            [
                a[1] * b[2] - a[2] * b[1],
                a[2] * b[0] - a[0] * b[2],
                a[0] * b[1] - a[1] * b[0],
            ]
        };
        let unit =
            |a: [f64; 3]| a.map(|one| one / a.iter().map(|one| one * one).sum::<f64>().sqrt());
        let (bend, turn) = (bend.to_radians(), turn.to_radians());
        let along = unit(minus(before[2], before[1]));
        let up = unit(across(minus(before[1], before[0]), along));
        let side = across(up, along);
        [0, 1, 2].map(|way| {
            let round = side[way] * turn.cos() + up[way] * turn.sin();
            before[2][way] + long * (round * bend.sin() - along[way] * bend.cos())
        })
    }

    /// A chain in which each part is turned in the same way, as in a book.
    fn wound(many: i32, phi: f64, psi: f64) -> String {
        let mut file = String::new();
        let mut last = [[0.0, 1.0, 0.0], [0.0, 0.0, 0.0], [1.3, 0.0, 0.0]];
        for number in 1..=many {
            // The places of CA, C and N, one behind the other.
            let nitrogen = last[2];
            let middle = next(last, 1.46, 122.0, 180.0);
            let carbon = next([last[1], nitrogen, middle], 1.52, 111.0, phi);
            let oxygen = next([nitrogen, middle, carbon], 1.23, 120.5, psi + 180.0);
            for (name, at) in [
                ("N", nitrogen),
                ("CA", middle),
                ("C", carbon),
                ("O", oxygen),
            ] {
                file += &super::super::pdb::tests::line(1, name, "ALA", 'A', number, at, 1.0);
            }
            let after = next([nitrogen, middle, carbon], 1.33, 116.5, psi);
            last = [middle, carbon, after];
        }
        file
    }

    #[test]
    fn all_three_kinds_of_helix_are_as_long_as_they_are() {
        // The first and the last part hold on to nobody.
        assert_eq!(folds(&wound(12, -57.0, -47.0)), "-HHHHHHHHHH-");
        assert_eq!(
            folds(&wound(12, -49.0, -26.0)),
            "-HHHHHHHHHH-",
            "with three parts in each turn"
        );
        assert_eq!(
            folds(&wound(12, -57.0, -70.0)),
            "-HHHHHHHHHH-",
            "with more than four"
        );
        assert!(!folds(&wound(12, -120.0, 130.0)).contains('H'));
    }

    #[test]
    fn what_the_file_says_counts() {
        let helix =
            "HELIX    1   1 MET A    1  ILE A    3  1                                   3\n";
        let file = helix.to_owned() + UBIQUITIN;
        assert_eq!(&folds(&file)[..8], "HHH-----");
        assert_eq!(said(&file, json!({ "is": "sum" }))["folds"], "file");
    }

    #[test]
    fn without_all_four_atoms_nobody_can_know() {
        let only = |names: &[&str]| -> String {
            let is_one = |line: &&str| names.contains(&line.get(12..16).unwrap_or("").trim());
            let lines = UBIQUITIN.lines().filter(is_one);
            lines.map(|line| format!("{line}\n")).collect()
        };
        let middles = only(&["CA"]);
        assert_eq!(folds(&middles), "?".repeat(76));
        assert_eq!(said(&middles, json!({ "is": "sum" }))["folds"], Value::Null);
        assert_eq!(folds(&only(&["N", "CA", "C"])), "?".repeat(76));
    }

    #[test]
    fn a_hole_in_a_chain_ends_a_piece() {
        // The helix goes from 23 to 34, and here the part in its middle is missing.
        let lines = UBIQUITIN.lines();
        let left = lines.filter(|line| line.get(22..26) != Some("  28"));
        let file: String = left.map(|line| format!("{line}\n")).collect();
        let folds = folds(&file);
        assert!(!folds[20..36].contains("HHHHHHH"), "{folds}");
    }

    #[test]
    fn many_parts_in_one_place_take_no_time() {
        let mut file = String::new();
        for one in 0..20_000 {
            for (name, x) in [("N", 0.0), ("CA", 1.4), ("C", 2.5), ("O", 3.0)] {
                file += &super::super::pdb::tests::line(
                    1,
                    name,
                    "GLY",
                    'A',
                    one % 9999,
                    [x, 0.0, 0.0],
                    1.0,
                );
            }
        }
        let begin = std::time::Instant::now();
        said(&file, json!({ "is": "sum" }));
        assert!(begin.elapsed().as_secs() < 20, "{:?}", begin.elapsed());
    }
}
