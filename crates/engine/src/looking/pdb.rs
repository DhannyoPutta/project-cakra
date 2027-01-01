//! PDB, in which proteins and other large molecules are kept, measured or guessed by a program. A
//! line for each atom, and each field at a fixed place of the line.

use std::collections::{BTreeSet, HashMap, HashSet};

use serde_json::json;

use super::space::{self, Atom, Body, By, Chain, Gather, Spot, away};
use super::{Is, Look, No, Reader, Shape, is_text, xyz};

pub(super) const READER: Reader = Reader {
    kind: "pdb",
    words: "a molecule",
    shape: Shape::Space,
    is: |thing| {
        let first = thing
            .start
            .split(|byte| *byte == b'\n')
            .find(|line| !line.is_empty());
        let first = first.filter(|_| is_text(thing)).unwrap_or_default();
        let is_named = matches!(&thing.ending[..], "pdb" | "ent");
        let is_record = RECORDS.iter().any(|one| first.starts_with(one));
        // Nobody else writes a place into just these letters of a line.
        let mut lines = thing.start.split(|byte| *byte == b'\n');
        let has_atoms =
            || is_text(thing) && lines.any(|line| is_atom(line) && place(line).is_some());
        let is_sure = is_record && is_named || is_dated(first);
        match is_sure || ((is_record || is_named) && { has_atoms }()) {
            true => Is::Sure("its lines begin as in a PDB file"),
            false if is_named => Is::Maybe,
            false => Is::No,
        }
    },
    about: |_| Ok(json!({})),
    read: |look| space::read(look, "pdb", body),
};

/// What the first line of such a file can begin with.
const RECORDS: &[&[u8]] = &[
    b"HEADER", b"TITLE", b"COMPND", b"SOURCE", b"EXPDTA", b"AUTHOR", b"REMARK", b"MODEL",
    b"SEQRES", b"HELIX", b"SHEET", b"PARENT", b"HETATM", b"ATOM", b"PFRMAT", b"SPLIT", b"NUMMDL",
    b"CRYST1", b"USER", b"SSBOND", b"LINK", b"JRNL",
];

/// Whether it is the first line of a file from the collection of all of them, with the day on which
/// it came there. So many remarks can follow that one sees no atom yet.
fn is_dated(line: &[u8]) -> bool {
    let day = field(line, 51, 59);
    let is_day = day.len() == 9 && day[2] == b'-' && day[6] == b'-';
    line.starts_with(b"HEADER    ") && is_day && day[..2].iter().all(u8::is_ascii_digit)
}

fn is_atom(line: &[u8]) -> bool {
    line.starts_with(b"ATOM  ") || line.starts_with(b"HETATM")
}

/// A field, counted as in the description of the format: from 1, and with both ends.
fn field(line: &[u8], from: usize, to: usize) -> &[u8] {
    let to = to.min(line.len());
    line.get(from - 1..to).unwrap_or_default().trim_ascii()
}

fn place(line: &[u8]) -> Option<Spot> {
    let at = |from: usize| space::number(field(line, from, from + 7));
    Some([at(31)?, at(39)?, at(47)?])
}

fn whole(bytes: &[u8]) -> Option<i32> {
    std::str::from_utf8(bytes).ok()?.parse().ok()
}

/// A number in so many places. What is too large for them goes on with letters: behind `9999` comes
/// `A000`, and behind `ZZZZ` comes `a000`.
fn counted(bytes: &[u8], places: u32) -> Option<i32> {
    let first = *bytes.first()?;
    if !first.is_ascii_alphabetic() {
        return whole(bytes);
    }
    let is_small = first.is_ascii_lowercase();
    let is_one = |byte: &u8| {
        byte.is_ascii_digit() || byte.is_ascii_alphabetic() && byte.is_ascii_lowercase() == is_small
    };
    if bytes.len() != places as usize || !bytes.iter().all(is_one) {
        return None;
    }
    let own = i32::from_str_radix(std::str::from_utf8(bytes).ok()?, 36).ok()?;
    let round = 36i32.pow(places - 1);
    Some(own - 10 * round + 10i32.pow(places) + if is_small { 26 * round } else { 0 })
}

/// The first letters of a word, and nothing behind them if it is shorter.
fn letters<const N: usize>(word: &[u8]) -> [u8; N] {
    let mut own = [0; N];
    own.iter_mut().zip(word).for_each(|(to, from)| *to = *from);
    own
}

/// A piece of a chain that is wound up or stretched out, from one number to another.
struct Piece {
    from: i32,
    to: i32,
    name: &'static str,
}

/// So many of them are believed.
const MOST_PIECES: usize = 20_000;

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

#[derive(Default)]
struct Reading {
    gather: Gather,
    pieces: HashMap<u8, Vec<Piece>>,
    many_pieces: usize,
    /// Of each atom, whether the file says that it belongs to no chain.
    loose: Vec<bool>,
    /// The part that is read now, which others can share a place with, and the names of its atoms,
    /// because one can stand there twice.
    part: (u8, i32, u8),
    residue: [u8; 3],
    names: HashSet<[u8; 4]>,
    /// Where the model that is read now begins.
    model: usize,
    /// The words on top, as far as they say where the molecule comes from.
    words: String,
    method: String,
    title: String,
    /// The numbers that the file gives its atoms, and what it says is bound.
    serials: Vec<i32>,
    bound: Vec<[i32; 2]>,
}

fn body(look: &Look<'_>) -> Result<Body, No> {
    let mut all = Reading::default();
    space::lines(look, &mut |count, line| Ok(all.line(count, line)))?;
    all.done(look)
}

impl Reading {
    /// Whether to go on.
    fn line(&mut self, count: u64, line: &[u8]) -> bool {
        if is_atom(line) {
            return self.atom(count, line);
        }
        let say = |to: &mut String, from: usize| {
            const MOST: usize = 4000;
            if to.len() < MOST {
                *to += &String::from_utf8_lossy(field(line, from, 80));
                to.push(' ');
            }
        };
        match field(line, 1, 6) {
            // Some programs write only where one begins.
            b"MODEL" | b"ENDMDL" => self.end_model(),
            b"HELIX" => self.piece("helix", line, 20, [22, 25], [34, 37]),
            b"SHEET" => self.piece("sheet", line, 22, [23, 26], [34, 37]),
            b"TITLE" => {
                say(&mut self.title, 11);
                say(&mut self.words, 11);
            }
            b"EXPDTA" => say(&mut self.method, 11),
            b"HEADER" | b"COMPND" | b"SOURCE" | b"REMARK" | b"PARENT" | b"AUTHOR" => {
                say(&mut self.words, 7);
            }
            b"CONECT" => {
                let number = |at: usize| counted(field(line, at, at + 4), 5);
                if let Some(one) = number(7) {
                    let others = [12, 17, 22, 27].into_iter().filter_map(number);
                    self.bound.extend(others.map(|other| [one, other]));
                }
            }
            _ => {}
        }
        true
    }

    fn piece(
        &mut self,
        name: &'static str,
        line: &[u8],
        chain: usize,
        from: [usize; 2],
        to: [usize; 2],
    ) {
        let number = |at: [usize; 2]| counted(field(line, at[0], at[1]), 4);
        let (Some(from), Some(to), Some(chain)) = (number(from), number(to), line.get(chain - 1))
        else {
            return;
        };
        if self.many_pieces < MOST_PIECES {
            self.many_pieces += 1;
            self.pieces
                .entry(*chain)
                .or_default()
                .push(Piece { from, to, name });
        }
    }

    fn end_model(&mut self) {
        let many = self.gather.body.points.len();
        if many > self.model {
            self.gather.body.models.push(self.model..many);
        }
        self.model = many;
        (self.part, self.residue) = Default::default();
        self.names.clear();
    }

    fn atom(&mut self, count: u64, line: &[u8]) -> bool {
        let Some(at) = place(line) else {
            self.gather.body.trouble.lose(count);
            return true;
        };
        let name = letters(field(line, 13, 16));
        let residue = letters(field(line, 18, 20));
        let chain = line[21];
        let number = counted(field(line, 23, 26), 4).unwrap_or(0);
        let (letter, other) = (line[26], line[16]);
        let part = (chain, number, letter);
        if part != self.part || (residue != self.residue && other == b' ') {
            (self.part, self.residue) = (part, residue);
            self.names.clear();
        }
        // Another part can stand in the same place, and its lines can lie between those of this one.
        if residue != self.residue {
            self.gather.body.trouble.again += 1;
            return true;
        }
        // The same atom in another place.
        if !self.names.insert(name) && other != b' ' {
            self.gather.body.trouble.again += 1;
            return true;
        }
        if self.gather.add(at, None).is_none() {
            return false;
        }
        let measure = space::number(field(line, 61, 66)).unwrap_or(0.0) as f32;
        let element = element_of(field(line, 77, 78), line, &residue);
        let atom = Atom {
            name,
            element,
            residue,
            number,
            letter,
            chain,
            measure,
        };
        self.loose.push(line.starts_with(b"HETATM"));
        let serial = counted(field(line, 7, 11), 5).unwrap_or(-1);
        self.serials.push(serial);
        self.gather.body.atoms.push(atom);
        true
    }

    /// What each atom is a part of, and its chain and its element.
    fn groups(&self, atoms: &[Atom]) -> [By; 3] {
        let pieces: HashMap<u8, _> = self
            .pieces
            .iter()
            .map(|(chain, all)| (*chain, pieces_in_order(all)))
            .collect();
        let [mut parts, mut chains, mut elements] = ["part", "chain", "element"].map(By::new);
        let put = |by: &mut By, name: &str, many: usize| {
            let group = by.group(name);
            by.of.resize(by.of.len() + many, group);
        };
        for own in atoms.chunk_by(Atom::is_beside) {
            let first = &own[0];
            let piece = pieces.get(&first.chain).and_then(|all| {
                let after = all.partition_point(|one| one.0 <= first.number.into());
                all.get(after.checked_sub(1)?)?.1
            });
            let kind = match kind_of(own, self.loose[parts.of.len()]) {
                Some(kind) => kind,
                None if pieces.is_empty() => "protein",
                None => piece.unwrap_or("loop"),
            };
            put(&mut parts, kind, own.len());
            let chain = String::from_utf8_lossy(&[first.chain]).trim().to_owned();
            put(&mut chains, &chain, own.len());
            own.iter()
                .for_each(|atom| put(&mut elements, &word(&atom.element), 1));
        }
        [parts, chains, elements]
    }

    fn done(mut self, look: &Look<'_>) -> Result<Body, No> {
        self.end_model();
        let mut body = std::mem::take(&mut self.gather).done();
        if body.points.is_empty() {
            return Err(look.wrong("has no atoms with a place"));
        }
        body.what = "atoms";
        body.unit = Some("Å");
        // One alone is all of it.
        if body.models.len() < 2 {
            body.models.clear();
        }
        let first = body.models.first().cloned().unwrap_or(0..body.points.len());
        body.is_guessed = is_guessed(&self.method, &self.words, &body.atoms);
        let title = self.title.split_whitespace().collect::<Vec<_>>().join(" ");
        body.title = Some(title).filter(|title| !title.is_empty());
        let [parts, chains, elements] = self.groups(&body.atoms);
        body.chains = chains_of(&body.atoms[first.clone()], &parts.of, &parts.groups);
        let models = match body.models.is_empty() {
            true => vec![first],
            false => body.models.clone(),
        };
        for model in models {
            look.go_on()?;
            bonds(&mut body, model);
        }
        bound(look, &mut body, &self.serials, self.bound)?;
        body.by = vec![parts, chains, elements];
        Ok(body)
    }
}

fn word(letters: &[u8]) -> String {
    let letters = letters.iter().take_while(|one| **one != 0);
    letters.map(|one| char::from(*one)).collect()
}

/// What a part is if it is no protein. Some programs write all of their lines as if they belonged
/// to a chain, so what stands in them counts too.
fn kind_of(atoms: &[Atom], is_loose: bool) -> Option<&'static str> {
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
    if is_loose && !is_one(CHANGED) {
        return Some("ligand");
    }
    if is_one(DNA) {
        return Some("DNA or RNA");
    }
    // The carbon that each part of a protein has, and not calcium.
    let is_middle = |one: &Atom| one.name == *b"CA\0\0" && one.element == *b"C\0";
    let is_protein = letter_of(&atoms[0].residue).is_some() || atoms.iter().any(is_middle);
    (!is_protein).then_some("ligand")
}

/// As it stands in its own field, or else from the name of the atom, which begins with it.
fn element_of(own: &[u8], line: &[u8], residue: &[u8; 3]) -> [u8; 2] {
    let is_real = |word: &[u8]| {
        let own = as_element(word);
        let is_it = |one: &&str| as_element(one.as_bytes()) == own;
        word.len() == 2 && xyz::ELEMENTS.iter().any(is_it)
    };
    let name = field(line, 13, 16);
    // With two letters, an element begins one place earlier, and so does an `H` with a number.
    let early = line.get(12..14).unwrap_or_default();
    let found = match own {
        _ if !own.is_empty() && own.iter().all(u8::is_ascii_alphabetic) => own,
        // One atom alone, such as calcium, has the same name as its part.
        _ if name == word(residue).as_bytes() && is_real(name) => name,
        _ if matches!(residue, b"MSE" | b"SEC") && name.starts_with(b"SE") => b"SE",
        // In a protein, `NE2` and `CD1` say where in the part an atom is.
        _ if letter_of(residue).is_none() && is_real(early) && !early.starts_with(b"H") => early,
        _ => {
            let letter = name.iter().position(u8::is_ascii_alphabetic);
            letter.map_or(&name[..0], |at| &name[at..=at])
        }
    };
    as_element(found)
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
fn letter_of(residue: &[u8; 3]) -> Option<char> {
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

/// The chains part by part, without what only lies beside them.
fn chains_of(atoms: &[Atom], parts: &[u16], names: &[String]) -> Vec<Chain> {
    /// More parts than that have no place in a strip, and more chains none in a list.
    const MOST_PARTS: usize = 200_000;
    const MOST_CHAINS: usize = 200;
    let mut all: Vec<Chain> = Vec::new();
    let mut count = 0;
    let mut at = 0;
    for own in atoms.chunk_by(Atom::is_beside) {
        let first = at;
        at += own.len();
        let is_beside = matches!(&names[usize::from(parts[first])][..], "water" | "ligand");
        if is_beside || count == MOST_PARTS {
            continue;
        }
        count += 1;
        let name = char::from(own[0].chain).to_string().trim().to_owned();
        let chain = match all.iter().position(|one| one.name == name) {
            Some(chain) => &mut all[chain],
            None if all.len() == MOST_CHAINS => continue,
            None => {
                all.push(Chain {
                    name,
                    ..Chain::default()
                });
                let last = all.len() - 1;
                &mut all[last]
            }
        };
        chain
            .letters
            .push(letter_of(&own[0].residue).unwrap_or('X'));
        chain.numbers.push(own[0].number);
        let sum: f64 = own.iter().map(|one| f64::from(one.measure)).sum();
        chain.measures.push((sum / own.len() as f64) as f32);
        // The one in the middle of a protein, if there is one.
        let middle = own
            .iter()
            .position(|one| &one.name == b"CA\0\0")
            .unwrap_or(0);
        chain.first.push((first + middle) as u32);
    }
    all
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
    let all = 0..body.points.len();
    let models = match body.models.is_empty() {
        true => vec![all],
        false => body.models.clone(),
    };
    let mut more = Vec::new();
    for model in models.into_iter().filter(|one| one.len() <= MOST_BOUND) {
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

#[cfg(test)]
pub(super) mod tests {
    use super::super::space::tests::{unpack, whole as numbers};
    use super::super::testing::{ask, seen};
    use super::*;
    use serde_json::Value;

    /// A line for an atom, with each field where it belongs.
    pub(crate) fn line(
        serial: usize,
        name: &str,
        part: &str,
        chain: char,
        number: i32,
        at: Spot,
        measure: f64,
    ) -> String {
        let loose = if matches!(part, "HOH" | "HEM" | "ZN") {
            "HETATM"
        } else {
            "ATOM"
        };
        let element = if name == "ZN" { "ZN" } else { &name[..1] };
        let name = if element.len() == 2 {
            name.to_owned()
        } else {
            format!(" {name}")
        };
        let [x, y, z] = at;
        format!(
            "{loose:<6}{serial:>5} {name:<4} {part:>3} {chain}{number:>4}    {x:>8.3}{y:>8.3}{z:>8.3}  1.00{measure:>6.2}          {element:>2}\n"
        )
    }

    /// Three parts of a chain, a water and a metal.
    fn small() -> String {
        let mut all = String::new();
        let mut serial = 0;
        let mut add = |name: &str, part: &str, chain, number, at, measure| {
            serial += 1;
            all.push_str(&line(serial, name, part, chain, number, at, measure));
        };
        for (number, part) in [(10, "HIS"), (11, "GLY"), (12, "SER")] {
            let from = f64::from(number - 10) * 3.8;
            add("N", part, 'A', number, [from, 0.0, 0.0], 90.0);
            add("CA", part, 'A', number, [from + 1.46, 0.0, 0.0], 60.0);
            add("C", part, 'A', number, [from + 2.5, 1.1, 0.0], 30.0);
        }
        add("O", "HOH", 'A', 201, [30.0, 40.0, 0.0], 20.0);
        add("ZN", "ZN", 'B', 1, [-20.0, 0.0, 0.0], 20.0);
        all
    }

    fn groups(sum: &Value, by: usize) -> Vec<(String, u64)> {
        let groups = sum["by"][by]["groups"].as_array().expect("groups");
        let one = |one: &Value| {
            (
                one["name"].as_str().unwrap_or_default().to_owned(),
                one["many"].as_u64().unwrap_or(0),
            )
        };
        groups.iter().map(one).collect()
    }

    #[test]
    fn a_molecule_has_parts_chains_and_elements() {
        let helix =
            "HELIX    1   1 HIS A   10  GLY A   11  1                                   2\n";
        let file = format!(
            "HEADER    OXYGEN TRANSPORT\nTITLE     A SMALL ONE\nEXPDTA    X-RAY DIFFRACTION\n{helix}{}END\n",
            small()
        );
        assert_eq!(seen("a.txt", file.as_bytes())["kind"], "pdb");
        let sum = ask("a.pdb", file.as_bytes(), json!({ "is": "sum" })).expect("a sum");
        assert_eq!(
            (&sum["points"], &sum["unit"], &sum["title"]),
            (&json!(11), &json!("Å"), &json!("A SMALL ONE"))
        );
        let own = |all: &[(&str, u64)]| {
            all.iter()
                .map(|(name, many)| ((*name).to_owned(), *many))
                .collect::<Vec<_>>()
        };
        assert_eq!(
            groups(&sum, 0),
            own(&[("helix", 6), ("loop", 3), ("water", 1), ("ligand", 1)])
        );
        assert_eq!(groups(&sum, 1), own(&[("A", 10), ("B", 1)]));
        assert_eq!(
            groups(&sum, 2),
            own(&[("N", 3), ("C", 6), ("O", 1), ("Zn", 1)])
        );
        let chain = &sum["chains"][0];
        assert_eq!(
            (&chain["name"], &chain["letters"]),
            (&json!("A"), &json!("HGS"))
        );
        assert_eq!(numbers(&chain["numbers"]), [10, 11, 12]);
        assert_eq!(unpack(&chain["measures"]), [60.0, 60.0, 60.0]);
        assert_eq!(
            numbers(&chain["first"]),
            [1, 4, 7],
            "the one in the middle of each"
        );
        assert_eq!(sum["chains"].as_array().map(Vec::len), Some(1));
        assert_eq!(sum["low"], json!([-20.0, 0.0, 0.0]));
        assert_eq!(sum["high"], json!([30.0, 40.0, 0.0]));
    }

    #[test]
    fn distances_are_those_of_the_places_in_the_file() {
        let file = small();
        let one = ask(
            "a.pdb",
            file.as_bytes(),
            json!({ "is": "one", "at": 0, "near": 3.9 }),
        )
        .expect("one");
        assert_eq!(one["words"], "N of HIS 10 in A");
        assert_eq!(one["place"], json!([0.0, 0.0, 0.0]));
        let near: Vec<(&str, f64)> = one["near"]
            .as_array()
            .expect("some")
            .iter()
            .map(|one| {
                (
                    one["words"].as_str().expect("words"),
                    one["away"].as_f64().expect("away"),
                )
            })
            .collect();
        assert_eq!(
            near,
            [
                ("CA of HIS 10 in A", 1.46),
                ("C of HIS 10 in A", 2.7313),
                ("N of GLY 11 in A", 3.8)
            ]
        );
        // 3, 4 and 5.
        let water = ask(
            "a.pdb",
            file.as_bytes(),
            json!({ "is": "one", "at": 9, "near": 50.01 }),
        )
        .expect("one");
        let first = water["near"]
            .as_array()
            .expect("some")
            .iter()
            .find(|one| one["at"] == 0);
        assert_eq!(first.expect("the first")["away"], 50.0);
        ask(
            "a.pdb",
            file.as_bytes(),
            json!({ "is": "one", "at": 11, "near": 1.0 }),
        )
        .expect_err("not there");
    }

    #[test]
    fn atoms_as_close_as_a_bond_are_bound_and_a_metal_only_if_the_file_says_so() {
        let bonds = |file: &str| {
            let part = ask(
                "a.pdb",
                file.as_bytes(),
                json!({ "is": "part", "most": 100 }),
            )
            .expect("a part");
            let all = numbers(&part["bonds"]);
            all.as_chunks::<2>().0.to_vec()
        };
        // From C to the next N are 1.70 Å, which is as much as there can be.
        assert_eq!(
            bonds(&small()),
            [
                [0, 1],
                [1, 2],
                [2, 3],
                [3, 4],
                [4, 5],
                [5, 6],
                [6, 7],
                [7, 8]
            ]
        );
        let more = format!(
            "{}CONECT   11    1\nCONECT    1   11    2\nCONECT 9999    1\n",
            small()
        );
        let bonds = bonds(&more);
        assert_eq!((bonds.len(), bonds.contains(&[0, 10])), (9, true));
    }

    #[test]
    fn only_a_guess_says_how_sure_it_is() {
        let of = |words: &str| {
            let file = format!("{words}{}", small());
            let sum = ask("a.pdb", file.as_bytes(), json!({ "is": "sum" })).expect("a sum");
            let one = ask(
                "a.pdb",
                file.as_bytes(),
                json!({ "is": "one", "at": 0, "near": 1.0 }),
            )
            .expect("one");
            let name = one["facts"]
                .as_array()
                .and_then(|all| all.last())
                .map(|one| one[0].clone());
            (sum["is_guessed"] == true, name.expect("a name"))
        };
        let guess = (true, json!("how sure"));
        let measured = (false, json!("moves"));
        assert_eq!(
            of("TITLE     ALPHAFOLD MONOMER V2.0 PREDICTION FOR P69905\n"),
            guess
        );
        assert_eq!(of("HEADER    X\nEXPDTA    THEORETICAL MODEL\n"), guess);
        assert_eq!(of("HEADER    X\nEXPDTA    X-RAY DIFFRACTION\n"), measured);
        // Someone measured it, and began with a guess.
        assert_eq!(
            of("EXPDTA    X-RAY DIFFRACTION\nREMARK 200 STARTING MODEL: ALPHAFOLD\n"),
            measured
        );
        assert_eq!(of(""), measured, "nobody knows");
    }

    #[test]
    fn broken_lines_are_counted_and_second_places_too() {
        let mut file = small();
        file.insert_str(
            0,
            "ATOM      1  N   HIS A  10      here    0.000   0.000  1.00 90.00           N\n",
        );
        let second = line(90, "N", "SER", 'A', 12, [7.0, 0.5, 0.0], 9.0);
        let (left, right) = second.split_at(16);
        file.push_str(&line(89, "CB", "SER", 'A', 12, [7.0, 2.5, 0.0], 9.0));
        // The `B` at its place says that it is the other of two.
        file.push_str(&format!("{left}B{}", &right[1..]));
        file.push_str(&format!("{left}B{}", &right[1..]));
        file.push_str("ATOM     91  N   SER A  12       7.000");
        let sum = ask("a.pdb", file.as_bytes(), json!({ "is": "sum" })).expect("a sum");
        let trouble = &sum["trouble"];
        assert_eq!(
            (&trouble["lost"], &trouble["first"]),
            (&json!(2), &json!(1))
        );
        assert_eq!(trouble["again"], 1);
    }

    #[test]
    fn a_molecule_can_have_several_models() {
        let file = format!(
            "MODEL        1\n{0}ENDMDL\nMODEL        2\n{0}ENDMDL\n",
            small()
        );
        let sum = ask("a.pdb", file.as_bytes(), json!({ "is": "sum" })).expect("a sum");
        assert_eq!((&sum["models"], &sum["points"]), (&json!(2), &json!(22)));
        assert_eq!(groups(&sum, 1)[0].1, 10, "of the first one");
        let open = ask(
            "a.pdb",
            file.replace("ENDMDL\n", "").as_bytes(),
            json!({ "is": "sum" }),
        );
        assert_eq!(open.expect("a sum")["models"], 2, "without an end");
        let part = ask(
            "a.pdb",
            file.as_bytes(),
            json!({ "is": "part", "most": 100, "model": 1 }),
        )
        .expect("a part");
        assert_eq!(numbers(&part["ids"])[0], 11);
        ask(
            "a.pdb",
            file.as_bytes(),
            json!({ "is": "part", "most": 100, "model": 2 }),
        )
        .expect_err("only two");
    }

    #[test]
    fn a_group_can_be_hidden() {
        let file = small();
        let hide = json!({ "is": "part", "most": 100, "hide": { "by": 2, "groups": [1] } });
        let part = ask("a.pdb", file.as_bytes(), hide).expect("a part");
        assert_eq!((&part["shown"], &part["all"]), (&json!(5), &json!(5)));
        assert_eq!(numbers(&part["ids"]), [0, 3, 6, 9, 10]);
        assert_eq!(unpack(&part["measures"]), [90.0, 90.0, 90.0, 20.0, 20.0]);
    }

    #[test]
    fn parts_with_the_same_number_and_another_letter_are_two() {
        let with = |letter: &str, serial, x| {
            let own = line(serial, "CA", "GLY", 'A', 82, [x, 0.0, 0.0], 50.0);
            format!("{}{letter}{}", &own[..26], &own[27..])
        };
        let file = format!("{}{}", with("A", 1, 0.0), with("B", 2, 3.8));
        let sum = ask("a.pdb", file.as_bytes(), json!({ "is": "sum" })).expect("a sum");
        assert_eq!(sum["chains"][0]["letters"], "GG");
        let one = json!({ "is": "one", "at": 1, "near": 9 });
        let one = ask("a.pdb", file.as_bytes(), one).expect("one");
        assert_eq!(
            (&one["words"], &one["near"][0]["words"]),
            (&json!("CA of GLY 82B in A"), &json!("CA of GLY 82A in A"))
        );
        assert_eq!(one["facts"][2], json!(["part", "GLY 82B"]));
    }

    #[test]
    fn a_long_movement_of_a_small_molecule_has_bonds() {
        let model = (0..100)
            .map(|one| {
                let at = [f64::from(one) * 1.5, 0.0, 0.0];
                line(one as usize, "C", "GLY", 'A', one, at, 50.0)
            })
            .collect::<String>();
        let file = format!("{model}ENDMDL\n").repeat(5001);
        let ask = |model| {
            let part = json!({ "is": "part", "most": 100, "model": model });
            ask("a.pdb", file.as_bytes(), part).expect("a part")
        };
        assert_eq!(numbers(&ask(0)["bonds"]).len(), 2 * 99);
    }

    /// Each field as somebody else wrote it. `name` has its four letters.
    fn raw(name: &str, other: char, part: &str, number: &str, at: Spot, element: &str) -> String {
        let [x, y, z] = at;
        format!(
            "ATOM      1 {name:<4}{other}{part:>3} A{number:>4}    {x:>8.3}{y:>8.3}{z:>8.3}  1.00 50.00          {element:>2}\n"
        )
    }

    fn sum(file: &str) -> Value {
        ask("a.pdb", file.as_bytes(), json!({ "is": "sum" })).expect("a sum")
    }

    fn bonds_of(file: &str, model: usize) -> Vec<u32> {
        let part = json!({ "is": "part", "most": 100, "model": model });
        numbers(&ask("a.pdb", file.as_bytes(), part).expect("a part")["bonds"])
    }

    #[test]
    fn any_line_of_the_format_can_be_the_first() {
        let atom = raw(" N", ' ', "GLY", "1", [0.0; 3], "N");
        for first in [
            "USER  MOD reduce.3.24.130724 H: found=0, std=0, add=10, rem=0, adj=1",
            "SSBOND   1 CYS A    3    CYS A   40",
            "JRNL        AUTH   X",
            "LINK         O   HOH A   1",
            "made by a program of ours",
        ] {
            let file = format!("{first}\n{atom}");
            assert_eq!(seen("a.pdb", file.as_bytes())["kind"], "pdb", "{first}");
        }
        let report = "HEADER    Quarterly report\nThis is a text about sales.\nNothing more.\n";
        assert_eq!(seen("notes.txt", report.as_bytes())["kind"], "lines");
        // So many remarks can come first that one sees no atom yet.
        let head = "HEADER    OXYGEN STORAGE                          05-APR-73   1MBN\n";
        let long = head.to_owned() + &"REMARK   1\n".repeat(40_000) + &atom;
        assert_eq!(seen("1mbn", long.as_bytes())["kind"], "pdb");
    }

    #[test]
    fn of_two_parts_in_one_place_only_the_first_shows() {
        let mut file = raw(" CA", ' ', "ALA", "21", [-3.0, 0.0, 0.0], "C");
        for (at, name) in [" N", " CA", " C"].iter().enumerate() {
            for (other, part, y) in [('A', "PRO", 0.0), ('B', "SER", 0.5)] {
                let element = &name[1..2];
                file += &raw(name, other, part, "22", [at as f64 * 1.4, y, 0.0], element);
            }
        }
        // The next one has the same number by chance, and no letter for another place.
        file += &raw(" CA", ' ', "GLY", "22", [9.0, 0.0, 0.0], "C");
        let said = sum(&file);
        assert_eq!(
            (&said["chains"][0]["letters"], &said["points"]),
            (&json!("APG"), &json!(5))
        );
        assert_eq!(said["trouble"]["again"], 3);
        assert_eq!(bonds_of(&file, 0), [1, 2, 2, 3]);
    }

    #[test]
    fn numbers_above_9999_are_written_with_letters() {
        let all = ["9999", "A000", "A001", "ZZZZ", "a000"];
        let file: String = (0..5)
            .map(|one| {
                raw(
                    " CA",
                    ' ',
                    "GLY",
                    all[one],
                    [one as f64 * 3.8, 0.0, 0.0],
                    "C",
                )
            })
            .collect();
        let said = sum(&file);
        assert_eq!(said["chains"][0]["letters"], "GGGGG");
        assert_eq!(
            numbers(&said["chains"][0]["numbers"]),
            [9999, 10_000, 10_001, 1_223_055, 1_223_056]
        );
    }

    #[test]
    fn water_and_what_lies_beside_it_are_no_protein_whatever_the_line_says() {
        let mut file = raw(" CA", ' ', "GLY", "1", [0.0; 3], "C");
        for (at, (name, part)) in [
            (" OW", "SOL"),
            (" OH2", "TIP"),
            ("CL", "CL"),
            ("NA", "NA"),
            ("CA", "CA"),
            (" C1", "POP"),
        ]
        .iter()
        .enumerate()
        {
            file += &raw(
                name,
                ' ',
                part,
                &(at + 2).to_string(),
                [9.0 * at as f64 + 9.0, 0.0, 0.0],
                "",
            );
        }
        let said = sum(&file);
        let wanted = [("protein", 1), ("water", 2), ("ligand", 4)];
        assert_eq!(
            groups(&said, 0),
            wanted.map(|(name, many)| (name.to_owned(), many))
        );
        assert_eq!(said["chains"][0]["letters"], "G");
    }

    #[test]
    fn many_pieces_take_no_time_for_each_atom() {
        // Small ones in large ones, and the first one in the file counts.
        let piece = |kind: &str, from: i32, to: i32| match kind {
            "HELIX" => format!("HELIX    1   1 GLY A {from:>4}  GLY A {to:>4}  1\n"),
            _ => format!("SHEET    1   A 1 GLY A{from:>4}  GLY A{to:>4}  0\n"),
        };
        let atoms: String = [1, 5, 7, 10, 11]
            .iter()
            .map(|one| {
                raw(
                    " CA",
                    ' ',
                    "GLY",
                    &one.to_string(),
                    [f64::from(*one), 0.0, 0.0],
                    "C",
                )
            })
            .collect();
        let few = piece("SHEET", 5, 6) + &piece("HELIX", 2, 10) + &piece("SHEET", 9, 11) + &atoms;
        let wanted = [("loop", 1), ("sheet", 2), ("helix", 2)];
        assert_eq!(
            groups(&sum(&few), 0),
            wanted.map(|(name, many)| (name.to_owned(), many))
        );
        let many: String = (0..MOST_PIECES as i32)
            .map(|one| piece("HELIX", 9000, 9000 + one % 2))
            .collect();
        let atoms: String = (0..40_000)
            .map(|one| {
                raw(
                    " CA",
                    ' ',
                    "GLY",
                    &(one % 8000).to_string(),
                    [f64::from(one % 1000), 0.0, 0.0],
                    "C",
                )
            })
            .collect();
        let time = |file: &str| {
            let begin = std::time::Instant::now();
            sum(file);
            begin.elapsed()
        };
        let (alone, with_pieces) = (time(&atoms), time(&(many + &atoms)));
        assert!(
            with_pieces.as_secs_f64() < alone.as_secs_f64() * 2.0 + 0.5,
            "{with_pieces:?}, and {alone:?} without them"
        );
    }

    #[test]
    fn a_part_of_a_protein_has_no_neon_in_it() {
        let of = |name: &str, part: &str| {
            let said = sum(raw(name, ' ', part, "1", [0.0; 3], "").trim_end());
            said["by"][2]["groups"][0]["name"].clone()
        };
        for (name, part, element) in [
            ("NE2", "HIS", "N"),
            ("CD1", "TRP", "C"),
            ("CA", "GLY", "C"),
            ("SE", "MSE", "Se"),
            ("HG11", "VAL", "H"),
            ("CA", "CA", "Ca"),
            ("FE", "HEM", "Fe"),
            ("OXT", "LIG", "O"),
            (" CD1", "LIG", "C"),
        ] {
            assert_eq!(of(name, part), element, "{name} of {part}");
        }
    }

    #[test]
    fn what_the_file_says_is_bound_counts_in_all_models() {
        let model = raw("ZN", ' ', " ZN", "1", [0.0; 3], "ZN")
            + &raw(" NE2", ' ', "HIS", "2", [2.1, 0.0, 0.0], "N").replace("     1 ", "     2 ")
            // Programs begin again with 1 if they have no more numbers.
            + &raw(" O", ' ', "HOH", "3", [90.0, 0.0, 0.0], "O");
        let file = format!(
            "MODEL        1\n{model}ENDMDL\nMODEL        2\n{model}ENDMDL\nCONECT    1    2\n"
        );
        assert_eq!(bonds_of(&file, 0), [0, 1]);
        assert_eq!(bonds_of(&file, 1), [0, 1]);
    }

    #[test]
    fn a_guess_is_named_by_a_whole_word() {
        let atom = raw(" CA", ' ', "GLY", "1", [0.0; 3], "C");
        for (words, is_guessed) in [
            ("VELOCITIES FROM A BOLTZMANN DISTRIBUTION", false),
            ("MADE BY BOLTZ-2", true),
            ("MADE BY BOLTZ2", true),
            ("ALPHAFOLD2 MODEL", true),
            ("CHAI-1", true),
            ("A CUP OF CHAI", false),
        ] {
            let said = sum(&format!("REMARK  {words}\n{atom}"));
            assert_eq!(said["is_guessed"], is_guessed, "{words}");
        }
    }
}
