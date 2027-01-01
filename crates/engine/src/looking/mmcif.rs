//! mmCIF, in which the collection of all measured proteins keeps them today, and which programs that
//! guess them write. Tables with a name for each column, and rows of words behind them.

use std::collections::HashMap;

use serde_json::json;

use super::molecule::{Belongs, Molecule, Piece, Said, as_element, letters};
use super::space::{self, Body, Name, Residue, number};
use super::{Is, Look, No, Reader, Shape, is_text};

pub(super) const READER: Reader = Reader {
    kind: "mmcif",
    words: "a molecule",
    shape: Shape::Space,
    is: |thing| {
        let is_named = matches!(&thing.ending[..], "cif" | "mmcif" | "mcif");
        let lines = || thing.start.split(|byte| *byte == b'\n');
        let begins = |line: &[u8], with: &[u8]| {
            let start = line.get(..with.len());
            start.is_some_and(|start| start.eq_ignore_ascii_case(with))
        };
        let first = lines().find(|line| !line.trim_ascii().is_empty() && !line.starts_with(b"#"));
        if !is_text(thing) || !first.is_some_and(|line| begins(line, b"data_")) {
            return Is::No;
        }
        // Other formats begin in the same way, such as the one for crystals of small molecules.
        // Their names have no dot.
        let has = |with: &[u8]| lines().any(|line| begins(line, with));
        // What was measured to find a molecule is in a file of its own, without any atoms.
        let is_about_one = is_named && has(b"_entry.id") && !has(b"_refln.");
        match has(b"_atom_site.") || is_about_one {
            true => Is::Sure("it has the tables of an mmCIF file"),
            false if is_named => Is::Maybe,
            false => Is::No,
        }
    },
    about: |_| Ok(json!({})),
    read: |look| space::read(look, "mmcif", body),
};

/// A table that says something about a molecule.
struct Table {
    name: &'static str,
    columns: &'static [&'static str],
    /// What is done with a row and the number of its line. It has a word for each of `columns`, and
    /// an empty one if the file does not say it. Gives whether to go on.
    row: fn(&mut Reading, u64, &[Vec<u8>]) -> bool,
}

const TABLES: &[Table] = &[
    Table {
        name: "_atom_site",
        columns: &[
            "Cartn_x",
            "Cartn_y",
            "Cartn_z",
            "label_atom_id",
            "auth_atom_id",
            "type_symbol",
            "auth_comp_id",
            "label_comp_id",
            "auth_asym_id",
            "label_asym_id",
            "auth_seq_id",
            "label_seq_id",
            "pdbx_PDB_ins_code",
            "label_alt_id",
            "B_iso_or_equiv",
            "group_PDB",
            "pdbx_PDB_model_num",
        ],
        row: atom,
    },
    Table {
        name: "_struct_conf",
        columns: &[
            "conf_type_id",
            "beg_auth_asym_id",
            "beg_label_asym_id",
            "beg_auth_seq_id",
            "beg_label_seq_id",
            "end_auth_seq_id",
            "end_label_seq_id",
        ],
        row: |all, _, row| {
            let kind = row[0].to_ascii_uppercase();
            let kind = match &kind[..] {
                // Three in a row that are stretched, and no helix that one would draw as one.
                kind if kind.starts_with(b"HELX") && kind.ends_with(b"_PP_P") => return true,
                kind if kind.starts_with(b"HELX") => "helix",
                kind if kind.starts_with(b"STRN") => "sheet",
                _ => return true,
            };
            all.piece(kind, &row[1..])
        },
    },
    Table {
        name: "_struct_sheet_range",
        columns: &[
            "beg_auth_asym_id",
            "beg_label_asym_id",
            "beg_auth_seq_id",
            "beg_label_seq_id",
            "end_auth_seq_id",
            "end_label_seq_id",
        ],
        row: |all, _, row| all.piece("sheet", row),
    },
    Table {
        name: "_struct_conn",
        columns: &[
            "conn_type_id",
            "ptnr1_symmetry",
            "ptnr2_symmetry",
            "ptnr1_auth_asym_id",
            "ptnr1_label_asym_id",
            "ptnr1_auth_seq_id",
            "ptnr1_label_seq_id",
            "pdbx_ptnr1_PDB_ins_code",
            "ptnr1_auth_comp_id",
            "ptnr1_label_comp_id",
            "ptnr1_label_atom_id",
            "ptnr2_auth_asym_id",
            "ptnr2_label_asym_id",
            "ptnr2_auth_seq_id",
            "ptnr2_label_seq_id",
            "pdbx_ptnr2_PDB_ins_code",
            "ptnr2_auth_comp_id",
            "ptnr2_label_comp_id",
            "ptnr2_label_atom_id",
        ],
        row: |all, _, row| {
            const MOST: usize = 200_000;
            let kind = row[0].to_ascii_lowercase();
            // A hydrogen between two parts is no bond that one draws, and neither is one that goes
            // into the next copy of a crystal.
            let is_drawn = kind.starts_with(b"covale")
                || matches!(&kind[..], b"disulf" | b"metalc" | b"modres");
            if is_drawn && row[1] == row[2] && all.bound.len() < MOST {
                let ends = [all.end_of(&row[3..11]), all.end_of(&row[11..19])];
                all.bound.push(ends);
            }
            true
        },
    },
    Table {
        name: "_struct",
        columns: &["title"],
        row: |all, _, row| {
            if all.molecule.title.len() < MOST_WORDS {
                all.molecule.title += &(String::from_utf8_lossy(&row[0]) + " ");
            }
            all.words(&row[0])
        },
    },
    Table {
        name: "_entry",
        columns: &["id"],
        row: |all, _, row| {
            all.name = String::from_utf8_lossy(&row[0]).into_owned();
            true
        },
    },
    Table {
        name: "_exptl",
        columns: &["method"],
        row: |all, _, row| {
            if all.molecule.method.len() < MOST_WORDS {
                all.molecule.method += &(String::from_utf8_lossy(&row[0]) + " ");
            }
            true
        },
    },
    Table {
        name: "_software",
        columns: &["name"],
        row: |all, _, row| all.words(&row[0]),
    },
    Table {
        name: "_audit_conform",
        columns: &["dict_name"],
        row: |all, _, row| match &row[0][..] {
            // These tables are for molecules that somebody worked out.
            b"mmcif_ma.dic" => all.words(b"PREDICTED"),
            _ => true,
        },
    },
];

/// So much is kept of what says where a molecule comes from, and of any single word.
const MOST_WORDS: usize = 4000;

/// An atom as another table names it: its chain, the number of its part with the letter behind it,
/// the name of the part, and its own.
type End = (u16, i32, u8, Residue, Name);

/// What the next word belongs to.
#[derive(Default)]
enum Open {
    #[default]
    Nothing,
    /// One value behind the name of its column. Several of them in a row can be one table.
    Value,
    /// The names of the columns, and then the rows.
    Names,
    Rows,
}

#[derive(Default)]
struct Reading {
    molecule: Molecule,
    /// What the file calls itself.
    name: String,
    model: Vec<u8>,
    bound: Vec<[End; 2]>,

    open: Open,
    table: Option<&'static Table>,
    /// For each column of the file its place in `Table::columns`, if it has one.
    places: Vec<Option<usize>>,
    row: Vec<Vec<u8>>,
    /// So many words of the row that is read now are there.
    many: usize,
    /// A text over several lines, if one is open.
    text: Option<Vec<u8>>,
}

fn body(look: &Look<'_>) -> Result<Body, No> {
    let mut all = Reading::default();
    space::lines(look, &mut |count, line| {
        Ok(all.line(count, line.strip_suffix(b"\r").unwrap_or(line)))
    })?;
    all.end();
    let Reading {
        mut molecule,
        bound,
        name,
        ..
    } = all;
    if molecule.title.trim().is_empty() {
        molecule.title = name;
    }
    // Only atoms that another table names need a number there.
    let mut numbers: HashMap<End, i32> = HashMap::new();
    for ends in bound {
        let own = ends.map(|end| {
            let next = numbers.len() as i32;
            *numbers.entry(end).or_insert(next)
        });
        molecule.bound.extend([own, [own[1], own[0]]]);
    }
    if !numbers.is_empty() {
        for (atom, serial) in (molecule.gather.body.atoms.iter()).zip(&mut molecule.serials) {
            let end = (
                atom.chain,
                atom.number,
                atom.letter,
                atom.residue,
                atom.name,
            );
            *serial = numbers.get(&end).copied().unwrap_or(-1);
        }
    }
    molecule.done(look)
}

/// The first of two that says something. What scientists call it comes before what the collection
/// calls it.
fn either<'a>(one: &'a [u8], other: &'a [u8]) -> &'a [u8] {
    if one.is_empty() { other } else { one }
}

fn whole(word: &[u8]) -> Option<i32> {
    std::str::from_utf8(word).ok()?.parse().ok()
}

fn letter(word: &[u8]) -> u8 {
    word.first().copied().unwrap_or(b' ')
}

impl Reading {
    /// Whether to go on.
    fn line(&mut self, count: u64, line: &[u8]) -> bool {
        let mut rest = line;
        if let Some(text) = &mut self.text {
            let Some(after) = line.strip_prefix(b";") else {
                let room = MOST_WORDS.saturating_sub(text.len());
                text.extend(&line[..line.len().min(room)]);
                text.push(b' ');
                return true;
            };
            let text = self.text.take().unwrap_or_default();
            if !self.value(count, &text) {
                return false;
            }
            rest = after;
        } else if let Some(text) = line.strip_prefix(b";") {
            let text = &text[..text.len().min(MOST_WORDS)];
            self.text = Some([text, b" "].concat());
            return true;
        }
        loop {
            rest = rest.trim_ascii_start();
            let goes_on = match rest.first() {
                None | Some(b'#') => return true,
                Some(quote @ (b'\'' | b'"')) => {
                    // It ends at the next one with nothing behind it, so `5'` can be inside.
                    let is_end = |at: &usize| {
                        rest[*at] == *quote && rest.get(at + 1).is_none_or(u8::is_ascii_whitespace)
                    };
                    let end = (1..rest.len()).find(is_end).unwrap_or(rest.len());
                    let word = &rest[1..end];
                    rest = rest.get(end + 1..).unwrap_or_default();
                    self.value(count, word)
                }
                Some(_) => {
                    let end = rest.iter().position(u8::is_ascii_whitespace);
                    let (word, after) = rest.split_at(end.unwrap_or(rest.len()));
                    rest = after;
                    self.word(count, word)
                }
            };
            if !goes_on {
                return false;
            }
        }
    }

    /// A word without quotes, which can also be the name of a column or the start of something.
    fn word(&mut self, count: u64, word: &[u8]) -> bool {
        let is = |name: &[u8]| {
            let start = word.get(..name.len());
            start.is_some_and(|start| start.eq_ignore_ascii_case(name))
        };
        match word[0] {
            b'_' => {
                self.column(word);
                true
            }
            b'?' | b'.' if word.len() == 1 => self.value(count, b""),
            b'l' | b'L' if is(b"loop_") && word.len() == 5 => {
                self.end();
                self.open = Open::Names;
                true
            }
            b'd' | b'D' if is(b"data_") => {
                self.end();
                // Another molecule begins. Only the first one shows.
                self.molecule.gather.body.points.is_empty()
            }
            b's' | b'S' if is(b"save_") => {
                self.end();
                true
            }
            _ => self.value(count, word),
        }
    }

    /// The name of a column, such as `_atom_site.Cartn_x`.
    fn column(&mut self, word: &[u8]) {
        let dot = word.iter().position(|byte| *byte == b'.');
        let (table, column) = word.split_at(dot.unwrap_or(word.len()));
        let column = column.get(1..).unwrap_or_default();
        let is = |name: &str, own: &[u8]| name.as_bytes().eq_ignore_ascii_case(own);
        let table = TABLES.iter().find(|one| is(one.name, table));
        let is_same = match (self.table, table) {
            (Some(one), Some(other)) => one.name == other.name,
            _ => false,
        };
        match self.open {
            // All columns of a table have its name in front.
            Open::Names if self.places.is_empty() || is_same => {}
            Open::Names => {
                self.places.push(None);
                return;
            }
            Open::Value if is_same => {}
            _ => {
                self.end();
                self.open = Open::Value;
            }
        }
        if let (Some(table), false) = (table, is_same) {
            self.row = vec![Vec::new(); table.columns.len()];
            self.table = Some(table);
        }
        let place = table.and_then(|table| table.columns.iter().position(|one| is(one, column)));
        match self.open {
            Open::Value => self.places = vec![place],
            _ => self.places.push(place),
        }
    }

    /// What stands in a field. An empty one is one that the file does not know.
    fn value(&mut self, count: u64, word: &[u8]) -> bool {
        match self.open {
            Open::Nothing => return true,
            Open::Names => self.open = Open::Rows,
            Open::Value | Open::Rows => {}
        }
        let Some(place) = self.places.get(self.many) else {
            return true;
        };
        if let (Some(_), Some(place)) = (self.table, *place) {
            let own = &mut self.row[place];
            own.clear();
            own.extend(&word[..word.len().min(MOST_WORDS)]);
        }
        if let Open::Value = self.open {
            return true;
        }
        self.many += 1;
        if self.many < self.places.len() {
            return true;
        }
        self.many = 0;
        self.say_row(count)
    }

    fn say_row(&mut self, count: u64) -> bool {
        let Some(table) = self.table else {
            return true;
        };
        let row = std::mem::take(&mut self.row);
        let goes_on = (table.row)(self, count, &row);
        self.row = row;
        goes_on
    }

    /// Nothing more comes into the table that is open.
    fn end(&mut self) {
        if let Open::Value = self.open {
            self.say_row(0);
        }
        if self.many > 0 && self.table.is_some_and(|one| one.name == "_atom_site") {
            self.molecule.gather.body.trouble.lost += 1;
        }
        self.open = Open::Nothing;
        self.table = None;
        self.many = 0;
        self.places.clear();
    }

    fn words(&mut self, words: &[u8]) -> bool {
        if self.molecule.words.len() < MOST_WORDS {
            self.molecule.words += &(String::from_utf8_lossy(words) + " ");
        }
        true
    }

    /// From the chain on, each thing twice: as scientists call it and as the collection does.
    fn piece(&mut self, name: &'static str, row: &[Vec<u8>]) -> bool {
        let number = |at: usize| whole(either(&row[at], &row[at + 1]));
        if let (Some(from), Some(to)) = (number(2), number(4)) {
            let chain = either(&row[0], &row[1]);
            self.molecule.piece(chain, Piece { from, to, name });
        }
        true
    }

    fn end_of(&mut self, row: &[Vec<u8>]) -> End {
        (
            self.molecule.chain(either(&row[0], &row[1])),
            whole(either(&row[2], &row[3])).unwrap_or(0),
            letter(&row[4]),
            letters(either(&row[5], &row[6])),
            letters(&row[7]),
        )
    }
}

fn atom(all: &mut Reading, count: u64, row: &[Vec<u8>]) -> bool {
    let [
        x,
        y,
        z,
        name,
        own_name,
        element,
        residue,
        own_residue,
        chain,
        own_chain,
        seq,
        own_seq,
        letter_,
        other,
        measure,
        group,
        model,
    ] = row
    else {
        return true;
    };
    let molecule = &mut all.molecule;
    if *model != all.model {
        molecule.end_model();
        all.model.clone_from(model);
    }
    let (Some(x), Some(y), Some(z)) = (number(x), number(y), number(z)) else {
        molecule.gather.body.trouble.lose(count);
        return true;
    };
    let (name, residue) = (either(name, own_name), either(residue, own_residue));
    let element = match element.is_empty() {
        false => as_element(element),
        // One atom alone, such as calcium, has the same name as its part.
        true if name == residue => as_element(name),
        true => {
            let first = name.iter().position(u8::is_ascii_alphabetic);
            as_element(first.map_or(b"", |at| &name[at..=at]))
        }
    };
    let belongs = match (own_seq.is_empty(), &group[..]) {
        (false, _) => Belongs::Chain,
        (true, b"HETATM") => Belongs::Beside,
        (true, _) => Belongs::Maybe,
    };
    molecule.atom(&Said {
        at: [x, y, z],
        name,
        element,
        residue,
        number: whole(either(seq, own_seq)).unwrap_or(0),
        letter: letter(letter_),
        chain: either(chain, own_chain),
        measure: number(measure).unwrap_or(0.0) as f32,
        is_other: !other.is_empty(),
        belongs,
        serial: -1,
    })
}

#[cfg(test)]
pub(super) mod tests {
    use super::super::space::tests::{unpack, whole as numbers};
    use super::super::testing::{ask, seen};
    use super::*;
    use serde_json::Value;

    const COLUMNS: &str = "loop_\n_atom_site.group_PDB\n_atom_site.id\n_atom_site.type_symbol\n_atom_site.label_atom_id\n_atom_site.label_alt_id\n_atom_site.label_comp_id\n_atom_site.label_asym_id\n_atom_site.label_seq_id\n_atom_site.pdbx_PDB_ins_code\n_atom_site.Cartn_x\n_atom_site.Cartn_y\n_atom_site.Cartn_z\n_atom_site.B_iso_or_equiv\n_atom_site.auth_seq_id\n_atom_site.auth_asym_id\n_atom_site.pdbx_PDB_model_num\n";

    /// Three parts of a chain, a water, a metal and a guest with a long name.
    pub(crate) fn small() -> String {
        format!(
            "data_SMALL\n#\n_entry.id SMALL\n_struct.entry_id SMALL\n_struct.title 'A SMALL ONE'\n#\n{COLUMNS}\
ATOM 1 N N . HIS A 1 ? 0 0 0 90 10 HA 1\n\
ATOM 2 C CA . HIS A 1 ? 1.46 0 0 60 10 HA 1\n\
ATOM 3 C C . HIS A 1 ? 2.5 1.1 0 30 10 HA 1\n\
ATOM 4 N N . GLY A 2 ? 3.8 0 0 90 11 HA 1\n\
ATOM 5 C CA . GLY A 2 ? 5.26 0 0 60 11 HA 1\n\
ATOM 6 C C . GLY A 2 ? 6.3 1.1 0 30 11 HA 1\n\
HETATM 7 N N . KCX A 3 ? 7.6 0 0 90 11 HA 1\n\
HETATM 8 C CA . KCX A 3 ? 9.06 0 0 60 11 HA 1\n\
HETATM 9 ZN ZN . ZN B . ? -20 0 0 20 1 HA 1\n\
HETATM 10 C \"C1'\" . A1ABC C . ? -40 0 0 20 2 HA 1\n\
HETATM 11 O O . HOH D . ? 30 40 0 20 201 HA 1\n#\n"
        )
    }

    fn sum(file: &str) -> Value {
        ask("a.cif", file.as_bytes(), json!({ "is": "sum" })).expect("a sum")
    }

    fn groups(sum: &Value, by: usize) -> Vec<(&str, u64)> {
        let groups = sum["by"][by]["groups"].as_array().expect("groups").iter();
        groups
            .map(|one| {
                (
                    one["name"].as_str().unwrap_or_default(),
                    one["many"].as_u64().unwrap_or(0),
                )
            })
            .collect()
    }

    fn words(file: &str, at: usize) -> Value {
        let one = json!({ "is": "one", "at": at, "near": 1 });
        ask("a.cif", file.as_bytes(), one).expect("one")["words"].clone()
    }

    fn bonds(file: &str) -> Vec<[u32; 2]> {
        let part = json!({ "is": "part", "most": 100 });
        let part = ask("a.cif", file.as_bytes(), part).expect("a part");
        numbers(&part["bonds"]).as_chunks::<2>().0.to_vec()
    }

    #[test]
    fn a_molecule_has_parts_chains_and_elements() {
        let file = small();
        let about = seen("a.txt", file.as_bytes());
        assert_eq!(
            (&about["kind"], &about["shape"]),
            (&json!("mmcif"), &json!("space"))
        );
        let sum = sum(&file);
        assert_eq!(
            (&sum["points"], &sum["unit"], &sum["title"]),
            (&json!(11), &json!("Å"), &json!("A SMALL ONE"))
        );
        assert_eq!(
            groups(&sum, 0),
            [("protein", 8), ("ligand", 2), ("water", 1)]
        );
        assert_eq!(groups(&sum, 1), [("HA", 11)], "as scientists call it");
        assert_eq!(groups(&sum, 2), [("N", 3), ("C", 6), ("Zn", 1), ("O", 1)]);
        // A part that was changed is still in the chain, and two can have the same number.
        let chain = &sum["chains"][0];
        assert_eq!(
            (&chain["name"], &chain["letters"]),
            (&json!("HA"), &json!("HGX"))
        );
        assert_eq!(numbers(&chain["numbers"]), [10, 11, 11]);
        assert_eq!(unpack(&chain["measures"]), [60.0, 60.0, 75.0]);
        assert_eq!(words(&file, 1), "CA of HIS 10 in HA");
        assert_eq!(words(&file, 9), "C1' of A1ABC 2 in HA");
        assert_eq!(bonds(&file).len(), 7);
    }

    #[test]
    fn words_can_be_written_in_every_way_of_the_format() {
        let file = "# made by hand\nDATA_x\n_struct.title\n;A title\nthat's long\n; _entry.id 'a b'\nLOOP_\n_Atom_Site.cartn_X _atom_site.Cartn_y # the last one\n_atom_site.Cartn_z _atom_site.of_others\n_atom_site.label_atom_id\n1 2\n3 'it''s; # no' \"O5'\"\n4 5 6\n;a\n;  CA 7 8 9 . 'C 1' #7 8\n";
        let sum = sum(file);
        assert_eq!(
            (&sum["title"], &sum["points"]),
            (&json!("A title that's long"), &json!(3))
        );
        assert_eq!(sum["high"], json!([7.0, 8.0, 9.0]));
        assert_eq!(words(file, 0), "O5'");
        let windows = small().replace('\n', "\r\n");
        assert_eq!(
            groups(&self::sum(&windows), 0),
            groups(&self::sum(&small()), 0)
        );
    }

    #[test]
    fn pieces_of_a_chain_are_in_two_tables() {
        // One alone has its values behind the names.
        let helix = "_struct_conf.conf_type_id HELX_P\n_struct_conf.beg_auth_asym_id HA\n_struct_conf.beg_auth_seq_id 10\n_struct_conf.end_auth_seq_id 10\n#\n";
        let sheet = "loop_\n_struct_sheet_range.beg_label_asym_id\n_struct_sheet_range.beg_auth_asym_id\n_struct_sheet_range.beg_label_seq_id\n_struct_sheet_range.beg_auth_seq_id\n_struct_sheet_range.end_auth_seq_id\nA HA 2 11 11\n";
        let sum = sum(&(small() + helix + sheet));
        assert_eq!(sum["folds"], "file");
        assert_eq!(
            groups(&sum, 0),
            [("helix", 3), ("sheet", 5), ("ligand", 2), ("water", 1)]
        );
        // As the program AlphaFold writes them, all kinds in one table.
        let all = "loop_\n_struct_conf.beg_auth_asym_id\n_struct_conf.beg_auth_seq_id\n_struct_conf.conf_type_id\n_struct_conf.end_auth_seq_id\nHA 10 TURN_TY1_P 10\nHA 10 HELX_LH_PP_P 10\nHA 11 STRN 11\n";
        let sum = self::sum(&(small() + all));
        assert_eq!(
            groups(&sum, 0),
            [("loop", 3), ("sheet", 5), ("ligand", 2), ("water", 1)]
        );
    }

    #[test]
    fn what_is_bound_is_as_the_file_says_it() {
        let with = |kind: &str, copy: &str| {
            let names = "loop_\n_struct_conn.conn_type_id\n_struct_conn.ptnr1_auth_asym_id\n_struct_conn.ptnr1_auth_seq_id\n_struct_conn.ptnr1_label_comp_id\n_struct_conn.ptnr1_label_atom_id\n_struct_conn.ptnr1_symmetry\n_struct_conn.ptnr2_auth_asym_id\n_struct_conn.ptnr2_auth_seq_id\n_struct_conn.ptnr2_label_comp_id\n_struct_conn.ptnr2_label_atom_id\n_struct_conn.ptnr2_symmetry\n";
            let row = format!("{kind} HA 1 ZN ZN 1_555 HA 10 HIS N {copy}\n");
            // It mostly comes before the atoms.
            bonds(&small().replace("data_SMALL\n", &format!("data_SMALL\n{names}{row}")))
        };
        assert!(with("metalc", "1_555").contains(&[0, 8]));
        assert_eq!(with("hydrog", "1_555").len(), 7, "that is no bond");
        assert_eq!(with("metalc", "2_655").len(), 7, "that is in the next copy");
    }

    #[test]
    fn models_and_second_places_are_told_apart() {
        let rows = |model: u32| {
            format!(
                "ATOM 1 C CA A SER A 1 ? 1 0 0 1 1 A {model}\nATOM 2 C CA B SER A 1 ? 2 0 0 1 1 A {model}\nATOM 3 C CA . GLY A 2 B 3 0 0 1 1 A {model}\n"
            )
        };
        let file = format!("data_x\n{COLUMNS}{}{}", rows(1), rows(7));
        let sum = sum(&file);
        assert_eq!((&sum["models"], &sum["points"]), (&json!(2), &json!(4)));
        assert_eq!(sum["trouble"]["again"], 2);
        assert_eq!(sum["chains"][0]["letters"], "SG");
        assert_eq!(words(&file, 1), "CA of GLY 1B in A");
    }

    #[test]
    fn a_guess_is_known_by_its_tables() {
        let guessed = |words: &str| sum(&format!("{}{words}", small()))["is_guessed"] == true;
        assert!(guessed("_audit_conform.dict_name mmcif_ma.dic\n"));
        assert!(guessed("_software.name AlphaFold\n"));
        assert!(!guessed(""));
        assert!(!guessed(
            "_software.name AlphaFold\n_exptl.method 'X-RAY DIFFRACTION'\n"
        ));
    }

    #[test]
    fn broken_rows_are_counted_and_only_the_first_molecule_shows() {
        let row = "ATOM 3 C CA . GLY A 2 ? 3 0 0 1 1 A 1\n";
        let file = format!(
            "data_x\n{COLUMNS}{row}{}{row}ATOM 4 C\ndata_y\n{COLUMNS}{row}",
            row.replace("3 0 0", "here ? 0")
        );
        let sum = sum(&file);
        assert_eq!(sum["points"], 2);
        let trouble = &sum["trouble"];
        assert_eq!(
            (&trouble["lost"], &trouble["first"]),
            (&json!(2), &json!(20))
        );
        let nothing = "data_x\n_entry.id x\n";
        let no = ask("a.cif", nothing.as_bytes(), json!({ "is": "sum" }));
        assert_eq!(
            no,
            Err(No::Wrong("`a.cif` has no atoms with a place".to_owned()))
        );
    }

    #[test]
    fn a_title_without_end_is_cut() {
        let titles = "_struct.title\n".to_owned() + &"'a long title'\n".repeat(5000);
        let sum = sum(&format!("{}loop_\n{titles}", small()));
        let long = sum["title"].as_str().map(str::len);
        assert!(long.is_some_and(|long| long < 9000), "{long:?}");
    }

    #[test]
    fn other_files_that_begin_like_one_stay_text() {
        let crystal =
            "data_salt\n_cell_length_a 5.64\nloop_\n_atom_site_label\n_atom_site_fract_x\nNa 0\n";
        assert_eq!(seen("salt.cif", crystal.as_bytes())["kind"], "lines");
        let measured = "data_r1abcsf\n_entry.id 1abc\nloop_\n_refln.index_h\n_refln.index_k\n1 2\n";
        assert_eq!(seen("1abc-sf.cif", measured.as_bytes())["kind"], "lines");
        assert_eq!(seen("a.txt", b"data_of_2026\n1 2 3\n")["kind"], "lines");
    }
}
