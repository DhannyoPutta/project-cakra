//! What all files of molecules have in common: atoms that belong to parts of chains, which of them are
//! bound, and which pieces of a chain are wound up or stretched out.

use std::collections::{BTreeSet, HashMap, HashSet};

use super::space::{Atom, Body, By, Gather, Name, Residue, Spot, away};
use super::{Look, No, folds};

/// The first letters of a word, and nothing behind them if it is shorter.
pub(super) fn letters<const N: usize>(word: &[u8]) -> [u8; N] {
    let mut own = [0; N];
    own.iter_mut().zip(word).for_each(|(to, from)| *to = *from);
    own
}

/// A piece of a chain that is wound up or stretched out, from one number to another.
pub(super) struct Piece {
    pub from: i32,
    pub to: i32,
    pub name: &'static str,
}

/// So many of them are believed.
pub(super) const MOST_PIECES: usize = 20_000;

/// From which number on a chain is which piece, in order. Where two of them lie over each other, the
/// first one in the file counts.
fn pieces_in_order(all: &[Piece]) -> Vec<(i64, Option<&'static str>)> {
    let mut ends: Vec<(i64, bool, usize)> = Vec::with_capacity(all.len() * 2);
    for (at, one) in all.iter().enumerate().filter(|(_, one)| one.from <= one.to) {
        ends.push((one.from.into(), true, at));
        ends.push((i64::from(one.to) + 1, false, at));
    }
    ends.sort_unstable();
    let mut open = BTreeSet::new();
    let mut order: Vec<(i64, Option<&'static str>)> = Vec::new();
    for (number, begins, at) in ends {
        match begins {
            true => open.insert(at),
            false => open.remove(&at),
        };
        let now = open.first().map(|one: &usize| all[*one].name);
        match order.last_mut() {
            Some(last) if last.0 == number => last.1 = now,
            _ => order.push((number, now)),
        }
    }
    order
}

/// Whether an atom is in a chain or lies beside it.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Belongs {
    /// It has a place in the order of the chain.
    Chain,
    Beside,
    /// Some programs write all of their lines as if they belonged to a chain.
    Maybe,
}

/// What a line of a file says about an atom.
pub(super) struct Said<'a> {
    pub at: Spot,
    pub name: &'a [u8],
    pub element: [u8; 2],
    pub residue: &'a [u8],
    pub number: i32,
    pub letter: u8,
    pub chain: &'a [u8],
    pub measure: f32,
    /// Whether it says that it is one of several places for the same atom.
    pub is_other: bool,
    pub belongs: Belongs,
    /// What the file calls it where it says what is bound. -1 if nothing there means it.
    pub serial: i32,
}

/// A molecule that is being read.
#[derive(Default)]
pub(super) struct Molecule {
    pub gather: Gather,
    /// The number of each chain. 0 is none.
    chains: HashMap<Vec<u8>, u16>,
    names: Vec<String>,
    /// The chain that came last, which mostly comes again.
    last: (Vec<u8>, u16),
    pieces: HashMap<u16, Vec<Piece>>,
    many_pieces: usize,
    belongs: Vec<Belongs>,
    /// The part that is read now, which others can share a place with, and the names of its atoms,
    /// because one can stand there twice.
    part: (u16, i32, u8),
    residue: Residue,
    of_part: HashSet<Name>,
    /// Where the model that is read now begins.
    model: usize,
    /// The words on top, as far as they say where the molecule comes from.
    pub words: String,
    pub method: String,
    pub title: String,
    /// The numbers that the file gives its atoms, and what it says is bound.
    pub serials: Vec<i32>,
    pub bound: Vec<[i32; 2]>,
}

impl Molecule {
    /// The number of a chain. There cannot be more than a short number has, so the last one takes
    /// all others.
    pub fn chain(&mut self, name: &[u8]) -> u16 {
        const MOST: usize = 60_000;
        const LONGEST: usize = 24;
        let name = name.trim_ascii();
        let name = &name[..name.len().min(LONGEST)];
        if name.is_empty() {
            return 0;
        }
        if self.last.0 == name {
            return self.last.1;
        }
        let number = match self.chains.get(name) {
            Some(number) => *number,
            None if self.names.len() == MOST => MOST as u16,
            None => {
                self.names.push(String::from_utf8_lossy(name).into_owned());
                let number = self.names.len() as u16;
                self.chains.insert(name.to_vec(), number);
                number
            }
        };
        self.last = (name.to_vec(), number);
        number
    }

    pub fn piece(&mut self, chain: &[u8], piece: Piece) {
        if self.many_pieces < MOST_PIECES {
            self.many_pieces += 1;
            let chain = self.chain(chain);
            self.pieces.entry(chain).or_default().push(piece);
        }
    }

    pub fn end_model(&mut self) {
        let many = self.gather.body.points.len();
        if many > self.model {
            self.gather.body.models.push(self.model..many);
        }
        self.model = many;
        (self.part, self.residue) = Default::default();
        self.of_part.clear();
    }

    /// Gives whether there is room for more.
    pub fn atom(&mut self, said: &Said<'_>) -> bool {
        let (name, residue) = (letters(said.name), letters(said.residue));
        let part = (self.chain(said.chain), said.number, said.letter);
        if part != self.part || (residue != self.residue && !said.is_other) {
            (self.part, self.residue) = (part, residue);
            self.of_part.clear();
        }
        // Another part can stand in the same place, and its lines can lie between those of this one.
        // Or it is the same atom in another place.
        if residue != self.residue || !self.of_part.insert(name) && said.is_other {
            self.gather.body.trouble.again += 1;
            return true;
        }
        if self.gather.add(said.at, None).is_none() {
            return false;
        }
        self.belongs.push(said.belongs);
        self.serials.push(said.serial);
        self.gather.body.atoms.push(Atom {
            name,
            element: said.element,
            residue,
            number: said.number,
            letter: said.letter,
            chain: part.0,
            measure: said.measure,
        });
        true
    }

    /// What each atom is a part of, and its chain and its element.
    fn groups(&self, body: &Body) -> [By; 3] {
        let pieces: HashMap<u16, _> = self
            .pieces
            .iter()
            .map(|(chain, all)| (*chain, pieces_in_order(all)))
            .collect();
        let [mut parts, mut chains, mut elements] = ["part", "chain", "element"].map(By::new);
        let put = |by: &mut By, name: &str, many: usize| {
            let group = by.group(name);
            by.of.resize(by.of.len() + many, group);
        };
        for own in body.atoms.chunk_by(Atom::is_beside) {
            let first = &own[0];
            let piece = pieces.get(&first.chain).and_then(|all| {
                let after = all.partition_point(|one| one.0 <= first.number.into());
                all.get(after.checked_sub(1)?)?.1
            });
            let kind = match kind_of(own, self.belongs[parts.of.len()]) {
                Some(kind) => kind,
                None if pieces.is_empty() => "protein",
                None => piece.unwrap_or("loop"),
            };
            put(&mut parts, kind, own.len());
            put(&mut chains, body.chain_of(first), own.len());
            own.iter()
                .for_each(|atom| put(&mut elements, &word(&atom.element), 1));
        }
        [parts, chains, elements]
    }

    pub fn done(mut self, look: &Look<'_>) -> Result<Body, No> {
        self.end_model();
        let mut body = std::mem::take(&mut self.gather).done();
        if body.points.is_empty() {
            return Err(look.wrong("has no atoms with a place"));
        }
        body.what = "atoms";
        body.unit = Some("Å");
        body.chain_names = std::mem::take(&mut self.names);
        // One alone is all of it.
        if body.models.len() < 2 {
            body.models.clear();
        }
        body.is_guessed = is_guessed(&self.method, &self.words, &body.atoms);
        let title = self.title.split_whitespace().collect::<Vec<_>>().join(" ");
        body.title = Some(title).filter(|title| !title.is_empty());
        let [mut parts, chains, elements] = self.groups(&body);
        for model in body.all_models() {
            look.go_on()?;
            bonds(&mut body, model.clone());
            if self.pieces.is_empty() {
                folds::find(&body, model, &mut parts);
            }
        }
        parts.tidy();
        let has = |name: &str| parts.groups.iter().any(|one| one == name);
        body.folds = match has("helix") || has("sheet") {
            true if self.pieces.is_empty() => Some("worked out"),
            true => Some("file"),
            false => None,
        };
        bound(look, &mut body, &self.serials, self.bound)?;
        body.by = vec![parts, chains, elements];
        body.chains = body.chains_in(body.all_models()[0].clone());
        body.trouble.has_short_chains = body.has_more_parts();
        Ok(body)
    }
}

/// A name as it stands there, without the nothing behind it.
fn short(name: &[u8]) -> &[u8] {
    let end = name.iter().position(|one| *one == 0);
    &name[..end.unwrap_or(name.len())]
}

pub(super) fn word(letters: &[u8]) -> String {
    let letters = letters.iter().take_while(|one| **one != 0);
    letters.map(|one| char::from(*one)).collect()
}

/// What a part is if it is no protein. What stands in it counts too, because not each file says
/// whether it belongs to a chain.
fn kind_of(atoms: &[Atom], belongs: Belongs) -> Option<&'static str> {
    const WATER: &[&str] = &[
        "HOH", "WAT", "DOD", "H2O", "SOL", "TIP", "TP3", "TP4", "TP5", "T3P", "T4P", "SPC", "OH2",
    ];
    const DNA: &[&str] = &["A", "C", "G", "U", "I", "DA", "DC", "DG", "DT", "DU", "DI"];
    // Changed a bit, but still in the chain.
    const CHANGED: &[&str] = &["MSE", "SEP", "TPO", "PTR", "CSO", "HYP", "MLY"];
    let name = word(&atoms[0].residue);
    let is_one = |all: &[&str]| all.contains(&&name[..]);
    if is_one(WATER) {
        return Some("water");
    }
    if belongs == Belongs::Beside && !is_one(CHANGED) {
        return Some("ligand");
    }
    // Also if it was changed a bit, it still has its sugar.
    let has = |name: &[u8]| atoms.iter().any(|one| short(&one.name) == name);
    let is_sugar = belongs == Belongs::Chain && (has(b"C4'") || has(b"C4*"));
    if is_one(DNA) || is_sugar {
        return Some("DNA or RNA");
    }
    // The carbon that each part of a protein has, and not calcium.
    let is_middle = |one: &Atom| one.name == letters(b"CA") && one.element == *b"C\0";
    let is_protein = letter_of(&atoms[0].residue).is_some() || atoms.iter().any(is_middle);
    (!is_protein).then_some("ligand")
}

/// With a large letter and a small one.
pub(super) fn as_element(word: &[u8]) -> [u8; 2] {
    let mut own: [u8; 2] = letters(word);
    own[0] = own[0].to_ascii_uppercase();
    own[1] = own[1].to_ascii_lowercase();
    own
}

/// Programs that guess write their name on top, and how sure they are where others write how much
/// an atom moves. Whoever measured it says how.
fn is_guessed(method: &str, words: &str, atoms: &[Atom]) -> bool {
    const PROGRAMS: &[&str] = &[
        "ALPHAFOLD",
        "COLABFOLD",
        "ESMFOLD",
        "ROSETTAFOLD",
        "OPENFOLD",
        "OMEGAFOLD",
        "BOLTZ",
        "MODELARCHIVE",
        "PREDICTION",
        "PREDICTED",
    ];
    let method = method.to_uppercase();
    let is_measured = !method.trim().is_empty() && !method.contains("THEORETICAL");
    let words = words.to_uppercase();
    let words: Vec<&str> = words
        .split(|one: char| !one.is_alphanumeric())
        .filter(|word| !word.is_empty())
        .collect();
    // The number of a version can stand right behind the name.
    let is_program = |word: &&str| {
        let mut behind = PROGRAMS.iter().filter_map(|one| word.strip_prefix(one));
        behind.any(|rest| rest.bytes().all(|byte| byte.is_ascii_digit()))
    };
    // Its first word alone is a tea.
    let is_chai = words.contains(&"CHAI1") || words.windows(2).any(|two| two == ["CHAI", "1"]);
    let is_named = method.contains("THEORETICAL") || is_chai || words.iter().any(is_program);
    let is_share = atoms.iter().all(|one| (0.0..=100.0).contains(&one.measure));
    !is_measured && is_named && is_share
}

/// One letter for each part of a protein, of DNA and of RNA, if it is one of those.
pub(super) fn letter_of(residue: &Residue) -> Option<char> {
    const ALL: &[(&str, char)] = &[
        ("ALA", 'A'),
        ("ARG", 'R'),
        ("ASN", 'N'),
        ("ASP", 'D'),
        ("CYS", 'C'),
        ("GLN", 'Q'),
        ("GLU", 'E'),
        ("GLY", 'G'),
        ("HIS", 'H'),
        ("ILE", 'I'),
        ("LEU", 'L'),
        ("LYS", 'K'),
        ("MET", 'M'),
        ("PHE", 'F'),
        ("PRO", 'P'),
        ("SER", 'S'),
        ("THR", 'T'),
        ("TRP", 'W'),
        ("TYR", 'Y'),
        ("VAL", 'V'),
        ("MSE", 'M'),
        ("SEP", 'S'),
        ("TPO", 'T'),
        ("PTR", 'Y'),
        ("CSO", 'C'),
        ("HYP", 'P'),
        ("MLY", 'K'),
        ("SEC", 'U'),
        ("PYL", 'O'),
        ("ASX", 'B'),
        ("GLX", 'Z'),
        ("UNK", 'X'),
        // As programs that let molecules move call them.
        ("HID", 'H'),
        ("HIE", 'H'),
        ("HIP", 'H'),
        ("HSD", 'H'),
        ("HSE", 'H'),
        ("HSP", 'H'),
        ("CYX", 'C'),
        ("CYM", 'C'),
        ("ASH", 'D'),
        ("GLH", 'E'),
        ("LYN", 'K'),
        ("A", 'A'),
        ("C", 'C'),
        ("G", 'G'),
        ("U", 'U'),
        ("DA", 'A'),
        ("DC", 'C'),
        ("DG", 'G'),
        ("DT", 'T'),
    ];
    let name = word(residue);
    let found = ALL.iter().find(|(long, _)| *long == name);
    found.map(|(_, letter)| *letter)
}

/// Half as long as a bond of this element with itself, in Å. 0 for metals, which are bound to
/// whatever is near.
fn reach(element: [u8; 2]) -> f64 {
    match &element {
        b"H\0" | b"D\0" => 0.31,
        b"C\0" => 0.76,
        b"N\0" => 0.71,
        b"O\0" => 0.66,
        b"F\0" => 0.57,
        b"P\0" => 1.07,
        b"S\0" => 1.05,
        b"B\0" => 0.84,
        b"Cl" => 1.02,
        b"Br" | b"Se" => 1.2,
        b"I\0" => 1.39,
        b"Si" => 1.11,
        _ => 0.0,
    }
}

/// Of more atoms at once, nobody sees a single bond.
const MOST_BOUND: usize = 500_000;

/// Atoms that are as close as a bond is long. Most files do not say what is bound.
pub(super) fn bonds(body: &mut Body, model: std::ops::Range<usize>) {
    /// No atom has more near to it, unless the file is broken.
    const NEAR: usize = 40;
    /// No bond is longer, and so large is a box in which one looks for the others.
    const LONGEST: f64 = 3.2;
    if model.len() > MOST_BOUND || body.atoms.len() != body.points.len() {
        return;
    }
    let box_of =
        |point: [f32; 3]| point.map(|at| (f64::from(at) / LONGEST).floor().clamp(-1e6, 1e6) as i32);
    let mut boxes: Vec<([i32; 3], u32)> = model
        .map(|one| (box_of(body.points[one]), one as u32))
        .collect();
    boxes.sort_unstable();
    let inside = |own: [i32; 3]| {
        let from = boxes.partition_point(|one| one.0 < own);
        boxes[from..]
            .iter()
            .take_while(move |one| one.0 == own)
            .take(NEAR * 4)
    };
    let mut found = Vec::new();
    for (own, one) in &boxes {
        let (at, atom) = (body.points[*one as usize], body.atoms[*one as usize]);
        let long = reach(atom.element);
        if long == 0.0 {
            continue;
        }
        let mut many = 0;
        for near in 0..27 {
            let other = [
                own[0] + near % 3 - 1,
                own[1] + near / 3 % 3 - 1,
                own[2] + near / 9 - 1,
            ];
            for (_, other) in inside(other) {
                let next = reach(body.atoms[*other as usize].element);
                let is_twice = other <= one || next == 0.0 || (long < 0.4 && next < 0.4);
                if is_twice || many == NEAR {
                    continue;
                }
                let away = away(at, body.points[*other as usize]);
                if away > 0.4 && away < long + next + 0.4 {
                    found.push([*one, *other]);
                    many += 1;
                }
            }
        }
    }
    found.sort_unstable();
    body.bonds.extend(found);
}

/// What the file itself says is bound, such as a metal. That counts in each model.
fn bound(
    look: &Look<'_>,
    body: &mut Body,
    serials: &[i32],
    mut bound: Vec<[i32; 2]>,
) -> Result<(), No> {
    /// No atom is bound to more others.
    const MOST: usize = 24;
    if bound.is_empty() {
        return Ok(());
    }
    bound.sort_unstable();
    bound.dedup();
    let mut more = Vec::new();
    for model in body
        .all_models()
        .into_iter()
        .filter(|one| one.len() <= MOST_BOUND)
    {
        look.go_on()?;
        // Some programs begin again with 1 when they have no more numbers. Then the first one counts.
        let mut places: HashMap<i32, u32> = HashMap::with_capacity(model.len());
        for at in model.clone() {
            places.entry(serials[at]).or_insert(at as u32);
        }
        for at in model {
            let (at, serial) = (at as u32, serials[at]);
            if places.get(&serial) != Some(&at) {
                continue;
            }
            let from = bound.partition_point(|one| one[0] < serial);
            let own = bound[from..].iter().take_while(|one| one[0] == serial);
            let others = own
                .take(MOST)
                .filter_map(|one| places.get(&one[1]).copied());
            more.extend(
                others
                    .filter(|other| *other != at)
                    .map(|other| [at.min(other), at.max(other)]),
            );
        }
    }
    body.bonds.extend(more);
    body.bonds.sort_unstable();
    body.bonds.dedup();
    Ok(())
}
