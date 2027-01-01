//! The chains of a molecule as lines through space: where each part of them is, and to which side it
//! points. With that, an app can draw them as ribbons.

use std::collections::HashMap;
use std::ops::Range;

use serde_json::{Value, json};

use super::molecule::{letter_of, letters};
use super::space::{Atom, Body, Chain, away, pack};

/// More parts than that have no place in a strip, and nobody sees them as ribbons.
const MOST_PARTS: usize = 200_000;

/// Further apart than this, in Å, something between two parts of a chain is missing.
const APART: f64 = 8.5;

impl Body {
    /// Whether an atom belongs to a part of a chain, and does not only lie beside it.
    pub fn is_in_chain(&self, atom: usize) -> bool {
        let Some(parts) = self.by.first().filter(|by| by.name == "part") else {
            return false;
        };
        let group = &parts.groups[usize::from(parts.of[atom])];
        !matches!(&group[..], "water" | "ligand")
    }

    /// Whether there are more parts of chains than are told.
    pub fn has_more_parts(&self) -> bool {
        self.chains.iter().map(|one| one.first.len()).sum::<usize>() == MOST_PARTS
    }

    /// The chains of one model, part by part, without what only lies beside them.
    pub fn chains_in(&self, model: Range<usize>) -> Vec<Chain> {
        let mut all: Vec<Chain> = Vec::new();
        let mut places: HashMap<u16, usize> = HashMap::new();
        let (mut count, mut next) = (0, model.start);
        for own in self.atoms[model].chunk_by(Atom::is_beside) {
            let first = next;
            next += own.len();
            if !self.is_in_chain(first) {
                continue;
            }
            if count == MOST_PARTS {
                break;
            }
            count += 1;
            let place = *places.entry(own[0].chain).or_insert(all.len());
            if place == all.len() {
                all.push(Chain {
                    name: self.chain_of(&own[0]).to_owned(),
                    ..Chain::default()
                });
            }
            let chain = &mut all[place];
            let letter = letter_of(&own[0].residue).unwrap_or('X');
            chain.letters.push(letter);
            chain.numbers.push(own[0].number);
            let sum: f64 = own.iter().map(|one| f64::from(one.measure)).sum();
            chain.measures.push((sum / own.len() as f64) as f32);
            let at = |name: &str| {
                let name = letters(name.as_bytes());
                own.iter().position(|one| one.name == name)
            };
            // The carbon in the middle of a part of a protein, and of DNA the one in its sugar.
            let middle = ["CA", "C4'", "C4*", "P"].into_iter().find_map(at);
            let middle = middle.unwrap_or(0);
            chain.first.push((first + middle) as u32);
            let kind = &self.by[0].groups[usize::from(self.by[0].of[first])];
            let side = match &kind[..] {
                // To where it holds on to the other half of a pair.
                "DNA or RNA" => {
                    at(if at("N9").is_some() { "N1" } else { "N3" }).map(|to| (middle, to))
                }
                _ => at("C").zip(at("O").or(at("OT1")).or(at("O1"))),
            };
            let side = side.map(|(from, to)| {
                let (from, to) = (self.points[first + from], self.points[first + to]);
                [to[0] - from[0], to[1] - from[1], to[2] - from[2]]
            });
            chain.sides.push(side.unwrap_or_default());
        }
        all.iter_mut().for_each(|chain| self.guess_sides(chain));
        all
    }

    /// With only one atom for each part, the way the line bends says to which side it points. A
    /// part at an end points as the one beside it does.
    fn guess_sides(&self, chain: &mut Chain) {
        let at = |one: usize| self.points[chain.first[one] as usize];
        let many = chain.first.len();
        let inner = chain.sides.iter_mut().enumerate().skip(1);
        for (one, side) in inner.take(many.saturating_sub(2)) {
            let (before, own, after) = (at(one - 1), at(one), at(one + 1));
            let is_whole = away(before, own) < APART && away(own, after) < APART;
            if *side == [0.0; 3] && is_whole {
                let a = [0, 1, 2].map(|way| own[way] - before[way]);
                let b = [0, 1, 2].map(|way| after[way] - own[way]);
                *side = [
                    a[1] * b[2] - a[2] * b[1],
                    a[2] * b[0] - a[0] * b[2],
                    a[0] * b[1] - a[1] * b[0],
                ];
            }
        }
        for one in 1..many {
            if chain.sides[one] == [0.0; 3] {
                chain.sides[one] = chain.sides[one - 1];
            }
        }
        for one in (1..many).rev() {
            if chain.sides[one - 1] == [0.0; 3] {
                chain.sides[one - 1] = chain.sides[one];
            }
        }
    }

    /// Whole parts with an atom that is so near to this one, for an app that shows ribbons and no
    /// atoms. Nothing, if there is no such atom.
    pub fn around(&self, at: usize, near: f32) -> Option<Value> {
        /// More of them would hide what one looks at.
        const MOST: usize = 5000;
        let (own, _) = (*self.points.get(at)?, self.atoms.get(at)?);
        let mut models = self.all_models().into_iter();
        let model = models.find(|model| model.contains(&at))?;
        let is_near = |one: usize| away(own, self.points[one]) <= f64::from(near);
        let (mut kept, mut next) = (Vec::new(), model.start);
        for part in self.atoms[model].chunk_by(Atom::is_beside) {
            let atoms = next..next + part.len();
            next = atoms.end;
            if kept.len() + part.len() <= MOST && atoms.clone().any(is_near) {
                kept.extend(atoms.map(|one| one as u32));
            }
        }
        Some(self.said_points(&kept, kept.len()))
    }

    /// The chains of one model, ready to be drawn. Nothing, if there is no such model.
    pub fn paths(&self, model: usize) -> Option<Value> {
        let models = self.all_models();
        let own = models.get(model)?.clone();
        let other;
        let chains = match model {
            0 => &self.chains,
            // There, a part can have other atoms.
            _ if self.chains.is_empty() => &self.chains,
            _ => {
                other = self.chains_in(own);
                &other
            }
        };
        let chains = chains.iter().map(|one| {
            let first = || one.first.iter().map(|at| *at as usize);
            let of = |by: &super::space::By| pack(first().map(|at| [by.of[at]]), u16::to_le_bytes);
            json!({
                "name": one.name,
                "ids": pack(one.first.iter().map(|at| [*at]), u32::to_le_bytes),
                "places": pack(first().map(|at| self.points[at]), f32::to_le_bytes),
                "sides": pack(one.sides.iter().copied(), f32::to_le_bytes),
                "measures": pack(one.measures.iter().map(|one| [*one]), f32::to_le_bytes),
                "by": self.by.iter().map(of).collect::<Vec<_>>(),
            })
        });
        Some(json!({ "apart": APART, "chains": chains.collect::<Vec<_>>() }))
    }
}

#[cfg(test)]
mod tests {
    use super::super::pdb::tests::line;
    use super::super::space::tests::{short, unpack, whole};
    use super::super::testing::ask;
    use super::*;

    fn paths(file: &str, model: usize) -> Value {
        let ask_ = json!({ "is": "chains", "model": model });
        ask("a.pdb", file.as_bytes(), ask_).expect("chains")
    }

    fn near(said: &Value, wanted: &[f64]) {
        let said = unpack(said);
        let is_near = said.iter().zip(wanted).all(|(a, b)| (a - b).abs() < 1e-4);
        assert!(is_near && said.len() == wanted.len(), "{said:?}");
    }

    #[test]
    fn each_part_has_its_middle_and_points_to_a_side() {
        let mut file = String::new();
        for (number, x) in [(7, 0.0), (8, 3.8)] {
            for (name, at) in [
                ("N", [x, 0.0, 0.0]),
                ("CA", [x + 1.0, 0.0, 0.0]),
                ("C", [x + 2.0, 1.0, 0.0]),
                ("O", [x + 2.0, 1.0, 1.2]),
            ] {
                file += &line(1, name, "GLY", 'B', number, at, 40.0);
            }
        }
        file += &line(1, "O", "HOH", 'B', 90, [9.0; 3], 40.0);
        let said = paths(&file, 0);
        let chain = &said["chains"][0];
        assert_eq!((&chain["name"], &said["apart"]), (&json!("B"), &json!(8.5)));
        assert_eq!(whole(&chain["ids"]), [1, 5]);
        near(&chain["places"], &[1.0, 0.0, 0.0, 4.8, 0.0, 0.0]);
        near(&chain["sides"], &[0.0, 0.0, 1.2, 0.0, 0.0, 1.2]);
        near(&chain["measures"], &[40.0, 40.0]);
        // The group of each part in each of the ways, as `sum` names them.
        let by: Vec<_> = (0..3).map(|way| short(&chain["by"][way])).collect();
        assert_eq!(by, [[0, 0], [0, 0], [1, 1]]);
    }

    #[test]
    fn a_part_of_dna_goes_to_the_end_of_its_base() {
        let mut file = String::new();
        for (part, end, other) in [("DA", "N1", "N3"), ("DC", "N3", "N1")] {
            let number = i32::from(part == "DC");
            let x = f64::from(number) * 6.0;
            file += &line(1, "P", part, 'A', number, [x, -2.0, 0.0], 1.0);
            file += &line(1, "C4'", part, 'A', number, [x, 0.0, 0.0], 1.0);
            if part == "DA" {
                file += &line(1, "N9", part, 'A', number, [x, 2.0, 0.0], 1.0);
            }
            file += &line(1, other, part, 'A', number, [x, 3.0, 3.0], 1.0);
            file += &line(1, end, part, 'A', number, [x, 5.0, 0.0], 1.0);
        }
        let chain = &paths(&file, 0)["chains"][0];
        assert_eq!(whole(&chain["ids"]), [1, 6]);
        near(&chain["sides"], &[0.0, 5.0, 0.0, 0.0, 5.0, 0.0]);
    }

    #[test]
    fn with_one_atom_for_each_part_the_line_itself_says_the_side() {
        let places = [
            [0.0, 0.0, 0.0],
            [3.0, 1.0, 0.0],
            [6.0, 0.0, 0.0],
            [9.0, 1.0, 0.0],
        ];
        let file: String = (0..4)
            .map(|one| line(1, "CA", "GLY", 'A', one, places[one as usize], 1.0))
            .collect();
        let chain = &paths(&file, 0)["chains"][0];
        let wanted = [0.0, 0.0, -6.0, 0.0, 0.0, -6.0, 0.0, 0.0, 6.0, 0.0, 0.0, 6.0];
        near(&chain["sides"], &wanted);
    }

    #[test]
    fn each_model_has_its_own_path() {
        let atom = |name: &str, x: f64| line(1, name, "GLY", 'A', 1, [x, 0.0, 0.0], 1.0);
        let file = format!(
            "MODEL        1\n{}ENDMDL\nMODEL        2\n{}{}ENDMDL\n",
            atom("CA", 1.0),
            atom("N", 2.0),
            atom("CA", 3.0)
        );
        // Places are counted from the first atom.
        near(&paths(&file, 0)["chains"][0]["places"], &[0.0, 0.0, 0.0]);
        let second = paths(&file, 1);
        near(&second["chains"][0]["places"], &[2.0, 0.0, 0.0]);
        assert_eq!(whole(&second["chains"][0]["ids"]), [2]);
        let third = json!({ "is": "chains", "model": 2 });
        ask("a.pdb", file.as_bytes(), third).expect_err("only two");
    }

    #[test]
    fn what_lies_beside_the_chains_can_come_alone() {
        let mut file = line(1, "CA", "GLY", 'A', 1, [0.0; 3], 1.0);
        file += &line(1, "ZN", "ZN", 'A', 2, [9.0; 3], 1.0);
        file += &line(1, "CA", "GLY", 'B', 1, [0.0; 3], 1.0);
        file += &line(1, "O", "HOH", 'B', 2, [9.0; 3], 1.0);
        let part = json!({ "is": "part", "most": 100, "beside": true });
        let part = ask("a.pdb", file.as_bytes(), part).expect("a part");
        assert_eq!((whole(&part["ids"]), &part["all"]), (vec![1, 3], &json!(2)));
    }

    #[test]
    fn parts_around_an_atom_come_whole() {
        let mut file = String::new();
        for (number, x) in [(1, 0.0), (2, 3.0), (3, 20.0)] {
            file += &line(1, "CA", "GLY", 'A', number, [x, 0.0, 0.0], 1.0);
            file += &line(1, "CB", "GLY", 'A', number, [x + 1.5, 0.0, 0.0], 1.0);
        }
        let around = |at, near| {
            let ask_ = json!({ "is": "around", "at": at, "near": near });
            ask("a.pdb", file.as_bytes(), ask_)
        };
        let some = around(0, 3.1).expect("atoms");
        assert_eq!(whole(&some["ids"]), [0, 1, 2, 3]);
        assert_eq!(whole(&some["bonds"]), [0, 1, 1, 2, 2, 3]);
        assert_eq!(whole(&around(5, 0.0).expect("atoms")["ids"]), [4, 5]);
        around(6, 3.0).expect_err("not there");
    }

    #[test]
    fn very_many_chains_all_have_a_path() {
        use std::fmt::Write;
        // A shell of a virus has hundreds of them.
        let mut file = "data_x\nloop_\n_atom_site.label_atom_id\n_atom_site.auth_comp_id\n_atom_site.auth_asym_id\n_atom_site.Cartn_x\n_atom_site.Cartn_y\n_atom_site.Cartn_z\n".to_owned();
        for one in 0..900 {
            writeln!(file, "CA GLY C-{one} {one} 0 0").expect("room");
        }
        let said = ask("a.cif", file.as_bytes(), json!({ "is": "chains" })).expect("chains");
        assert_eq!(said["chains"].as_array().map(Vec::len), Some(900));
        assert_eq!(said["chains"][899]["name"], "C-899");
    }

    #[test]
    fn what_has_no_chains_has_no_path() {
        let water = b"3\nwater\nO 0 0 0.117\nH 0 0.757 -0.469\nH 0 -0.757 -0.469\n";
        let said = ask("a.xyz", water, json!({ "is": "chains" })).expect("none");
        assert_eq!(said["chains"], json!([]));
    }
}
