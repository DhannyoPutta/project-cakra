//! Which colours the user gave to wires. All others are grey, and only the launcher knows how
//! that looks.
//!
//! Each coloured wire has a small file of its own beside the places of the cards, such as
//! `layout/wire-forecast-days-daily-output.toml` for the one from `daily` to the input `days` of
//! `forecast`:
//!
//! ```toml
//! from = "daily.output"
//! colour = "teal"
//! ```
//!
//! One file for each, as with the places, because Git then sees a conflict only if two people
//! coloured the same wire. None of this decides whether a step runs.

use std::collections::BTreeMap;
use std::fs;
use std::io::ErrorKind;
use std::path::Path;

use cakrawala_engine::approval::visible;
use cakrawala_engine::edit::{Change, WireStart};
use cakrawala_engine::undo::Kept;
use cakrawala_engine::wires::Wire;
use serde::{Deserialize, Serialize};
use toml_edit::DocumentMut;

use super::places::{FOLDER, folder_in, make_folder, replace, small_text};

/// So many files are looked at when a step gets another name. Nobody colours more by hand.
const MOST: usize = 5_000;

/// Without green, yellow and red, which mean something on the board.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum Colour {
    Blue,
    Teal,
    Purple,
    Pink,
    Orange,
}

impl Colour {
    const ALL: [Self; 5] = [
        Self::Blue,
        Self::Teal,
        Self::Purple,
        Self::Pink,
        Self::Orange,
    ];

    fn word(self) -> &'static str {
        match self {
            Self::Blue => "blue",
            Self::Teal => "teal",
            Self::Purple => "purple",
            Self::Pink => "pink",
            Self::Orange => "orange",
        }
    }
}

/// What the state says about one wire.
#[derive(Debug, Clone, Serialize)]
pub struct Coloured {
    #[serde(flatten)]
    wire: Wire,
    colour: Colour,
}

/// The wires with a colour, and what is wrong with the files of others.
#[derive(Debug, Default)]
pub struct Colours {
    pub known: Vec<Coloured>,
    pub problems: Vec<(String, String)>,
}

/// Where the wire came from, and its colour.
fn read_text(text: &str) -> Result<(String, Colour), String> {
    if text.lines().any(|line| line.starts_with("<<<<<<<")) {
        return Err("two versions of this colour were not merged yet".to_owned());
    }
    let file: DocumentMut = text
        .parse()
        .map_err(|_| "this is not written as TOML".to_owned())?;
    for (key, _) in file.iter() {
        if !["from", "colour"].contains(&key) {
            return Err(format!("unknown setting `{}`", visible(key)));
        }
    }
    let word = |key: &str| file.get(key).and_then(|item| item.as_str());
    let from = word("from").ok_or("`from` must be the start of a wire, such as `\"daily\"`")?;
    let colour = word("colour").and_then(|word| {
        let mut all = Colour::ALL.into_iter();
        all.find(|colour| colour.word() == word)
    });
    let colour =
        colour.ok_or("`colour` must be \"blue\", \"teal\", \"purple\", \"pink\" or \"orange\"")?;
    Ok((from.to_owned(), colour))
}

fn text_of(wire: &Wire, colour: Colour) -> String {
    let (from, colour) = (wire.start(), colour.word());
    format!("from = \"{from}\"\ncolour = \"{colour}\"\n")
}

/// The colour in the file of this wire. Nothing if it has none, or if it came from elsewhere.
fn colour_of(project: &Path, wire: &Wire, file: &str) -> Result<Option<Colour>, String> {
    let Some(text) = small_text(&project.join(file))? else {
        return Ok(None);
    };
    let (from, colour) = read_text(&text)?;
    Ok((from == wire.start()).then_some(colour))
}

/// Reads the colours of these wires. Files of wires that are not there now stay as they are, as
/// with the places. If the folder itself is wrong, those say it.
pub fn read(project: &Path, wires: Vec<Wire>) -> Colours {
    let mut colours = Colours::default();
    let Ok(Some(_)) = folder_in(project) else {
        return colours;
    };
    for wire in wires {
        let Some(file) = wire.file() else {
            continue;
        };
        match colour_of(project, &wire, &file) {
            Ok(Some(colour)) => colours.known.push(Coloured { wire, colour }),
            Ok(None) => {}
            Err(problem) => {
                let problem =
                    format!("{problem}, so the wire has no colour; pick one to write this anew");
                colours.problems.push((file, problem));
            }
        }
    }
    colours
}

/// Writes these colours, and deletes the files of wires that look as usual again.
fn write(project: &Path, changes: &BTreeMap<Wire, Option<Colour>>) -> Result<(), String> {
    let files = changes.iter().map(|(wire, colour)| {
        let file = wire.file();
        // The project file can have any name in it, and this one becomes the name of a file.
        let file = file.ok_or("the names at this wire are too long, or no names of steps")?;
        Ok((file, wire, *colour))
    });
    let files = files.collect::<Result<Vec<_>, &str>>()?;
    let problem = |error: std::io::Error| format!("could not write in `{FOLDER}`: {error}");
    let folder = match folder_in(project).map_err(problem)? {
        Some(folder) => folder,
        None if changes.values().all(Option::is_none) => return Ok(()),
        None => make_folder(project).map_err(problem)?,
    };
    for (file, wire, colour) in files {
        let path = project.join(file);
        match colour {
            Some(colour) => replace(&folder, &path, &text_of(wire, colour)),
            None => match fs::remove_file(&path) {
                Err(error) if error.kind() != ErrorKind::NotFound => Err(error),
                _ => Ok(()),
            },
        }
        .map_err(problem)?;
    }
    // Only if it is empty.
    let _ = fs::remove_dir(&folder);
    Ok(())
}

/// Gives one wire a colour, or takes it away.
pub fn colour(project: &Path, wire: &Wire, colour: Option<Colour>) -> Result<(), String> {
    write(project, &BTreeMap::from([(wire.clone(), colour)]))
}

/// All wires that have a file, also those that are not there now.
fn with_file(project: &Path) -> Vec<Wire> {
    let folder = folder_in(project).ok().flatten();
    let entries = folder.and_then(|folder| fs::read_dir(folder).ok());
    let names = entries.into_iter().flatten().take(MOST).flatten();
    let wires = names.filter_map(|entry| {
        let name = entry.file_name();
        Wire::of_file(&format!("{FOLDER}/{}", name.to_str()?))
    });
    wires.collect()
}

/// The files of these wires, as they are before they go. Nothing at all if nobody can read one,
/// because then it could not come back.
pub fn going(project: &Path, is_gone: impl Fn(&Wire) -> bool) -> Option<Vec<Kept>> {
    let wires = with_file(project).into_iter().filter(is_gone);
    let files = wires.filter_map(|wire| wire.file());
    let files = files.filter_map(|file| {
        // Not all of one that is far too long.
        let is_right = small_text(&project.join(&file));
        let kept = is_right.and_then(|_| {
            let kept = Kept::going(project, &file);
            kept.map_err(|error| error.to_string())
        });
        kept.transpose()
    });
    files.collect::<Result<_, _>>().ok()
}

/// Takes the colours of these wires away.
pub fn forget(project: &Path, is_gone: impl Fn(&Wire) -> bool) -> Result<(), String> {
    follow(project, |wire| is_gone(wire).then_some(None))
}

/// Lets colours go along when something at their wires gets another name. `change` gives the new
/// wire, or `None` within for one that is gone, and nothing if all is as before. A wire that has a
/// name only now does not get the colour of an earlier one.
pub fn follow(
    project: &Path,
    change: impl Fn(&Wire) -> Option<Option<Wire>>,
) -> Result<(), String> {
    let mut changes = BTreeMap::new();
    for wire in with_file(project) {
        let Some(new) = change(&wire) else {
            continue;
        };
        // One whose names are too long now has no file, and looks as usual again.
        let new = new.filter(|new| new.file().is_some());
        if let (Some(new), Some(file)) = (new, wire.file()) {
            // What nobody can read goes, as with the places.
            let colour = colour_of(project, &wire, &file).ok().flatten();
            changes.insert(new, colour);
        }
        changes.entry(wire).or_insert(None);
    }
    write(project, &changes)
}

/// Whether a change of the project is about this wire. `from` can leave out the result.
pub fn is_this(wire: &Wire, step: &str, input: Option<&str>, from: &WireStart) -> bool {
    let end = wire.result.as_ref().or(wire.answer.as_ref());
    // Without an input, the answer says which one it is, or that there is none.
    let is_same = from.result.as_ref() == end || (input.is_some() && from.result.is_none());
    wire.to == step && wire.input.as_deref() == input && wire.from == from.step && is_same
}

/// Lets the colours follow what somebody changed in the project.
pub fn follow_change(project: &Path, change: &Change) -> Result<(), String> {
    match change {
        Change::AddStep { name, .. } | Change::AddData { name, .. } => {
            forget(project, |wire| wire.is_at(name))
        }
        Change::Delete { step } => forget(project, |wire| wire.is_at(step)),
        Change::Disconnect { step, input, from } => {
            forget(project, |wire| is_this(wire, step, input.as_deref(), from))
        }
        Change::Rename { step, name } if step != name => follow(project, |wire| {
            let is_old = wire.is_at(step);
            let new = is_old.then(|| wire.clone().renamed(step, name));
            (is_old || wire.is_at(name)).then_some(new)
        }),
        // The input has only this one now. With another start, it is another wire.
        Change::Connect {
            step,
            from,
            input: Some(name),
        } => of_input(project, step, [name, name], from),
        Change::Input {
            step,
            input,
            name,
            from,
        } => of_input(project, step, [input, name], from),
        Change::Give {
            step,
            result: Some(old),
            name,
            ..
        } if old != name => follow(project, |wire| {
            let result = wire.result.as_ref().filter(|_| wire.from == *step)?;
            let is_old = result == old;
            let new = is_old.then(|| Wire {
                result: Some(name.clone()),
                ..wire.clone()
            });
            (is_old || result == name).then_some(new)
        }),
        _ => Ok(()),
    }
}

/// An input of `step` got another name or another start.
fn of_input(project: &Path, step: &str, names: [&str; 2], from: &WireStart) -> Result<(), String> {
    let [old, new] = names;
    follow(project, |wire| {
        let input = wire.input.as_deref().filter(|_| wire.to == step)?;
        let new_wire = is_this(wire, step, Some(old), from).then(|| Wire {
            input: Some(new.to_owned()),
            ..wire.clone()
        });
        [old, new].contains(&input).then_some(new_wire)
    })
}

/// The file of a wire with the new name of a step, for one that is gone and can come back.
pub fn renamed(file: &str, text: &str, old: &str, new: &str) -> Option<(String, String)> {
    let wire = Wire::of_file(file).filter(|wire| wire.is_at(old))?;
    let (from, colour) = read_text(text).ok()?;
    if from != wire.start() {
        return None;
    }
    let wire = wire.renamed(old, new);
    Some((wire.file()?, text_of(&wire, colour)))
}

#[cfg(test)]
mod tests {
    use super::*;

    const ONE: &str = "layout/wire-b-a-a-output.toml";

    fn wire(file: &str) -> Wire {
        Wire::of_file(file).expect(file)
    }

    #[test]
    fn a_colour_is_the_same_after_writing_and_reading() {
        for one in Colour::ALL {
            let text = text_of(&wire(ONE), one);
            assert_eq!(read_text(&text), Ok(("a.output".to_owned(), one)));
            assert_eq!(serde_json::json!(one), one.word());
        }
        let text = "from = \"a.output\"\ncolour = \"teal\"\n";
        assert_eq!(text_of(&wire(ONE), Colour::Teal), text);
    }

    #[test]
    fn what_is_no_colour_is_said() {
        for (text, problem) in [
            (
                "<<<<<<< a\nfrom = \"a\"\ncolour = \"teal\"\n=======\n",
                "not merged",
            ),
            ("colour = ", "TOML"),
            ("colour = \"teal\"", "`from` must be"),
            ("from = 1\ncolour = \"teal\"", "`from` must be"),
            ("from = \"a\"", "`colour` must be"),
            ("from = \"a\"\ncolour = \"red\"", "`colour` must be"),
            (
                "from = \"a\"\ncolour = \"teal\"\nby = [1, 2]",
                "unknown setting `by`",
            ),
        ] {
            let said = read_text(text).expect_err(text);
            assert!(said.contains(problem), "{text}: {said}");
        }
    }

    /// A project with files in its folder `layout`.
    fn with(files: &[(&str, &str)]) -> tempfile::TempDir {
        let project = tempfile::tempdir().expect("folder");
        fs::create_dir(project.path().join(FOLDER)).expect("folder");
        for (file, text) in files {
            fs::write(project.path().join(file), text).expect("write");
        }
        project
    }

    fn text(project: &tempfile::TempDir, file: &str) -> Option<String> {
        fs::read_to_string(project.path().join(file)).ok()
    }

    #[test]
    fn a_colour_counts_only_for_the_wire_that_got_it() {
        let teal = "from = \"a.output\"\ncolour = \"teal\"\n";
        let other = "layout/wire-c-a-a-output.toml";
        let project = with(&[(ONE, teal), (other, "from = \"z\"\ncolour = \"pink\"\n")]);
        let colours = read(project.path(), vec![wire(ONE), wire(other)]);
        assert_eq!(colours.known.len(), 1);
        assert_eq!(colours.known[0].wire, wire(ONE));
        assert!(colours.problems.is_empty(), "{:?}", colours.problems);
        // One that is not there now keeps its file.
        assert!(read(project.path(), Vec::new()).known.is_empty());
        assert_eq!(text(&project, ONE).as_deref(), Some(teal));
    }

    #[test]
    fn colours_go_along_with_a_new_name() {
        let away = "layout/wire-c--a-yes.toml";
        let chart = "layout/wire-chart-x--a-output.toml";
        let broken = "layout/wire-d-a-a-output.toml";
        let project = with(&[
            (ONE, "from = \"a.output\"\ncolour = \"teal\"\n"),
            (away, "from = \"a.yes\"\ncolour = \"pink\"\n"),
            (chart, "from = \"a.output\"\ncolour = \"blue\"\n"),
            (broken, "?"),
            // Of an earlier step with the new name, and of others.
            ("layout/wire-e-new-new-output.toml", "from = \"new\"\n"),
            ("layout/wire-f-b-b-output.toml", "from = \"b\"\n"),
            ("layout/a.toml", "by = [1, 1]\n"),
        ]);
        let rename = |wire: &Wire| match wire.is_at("new") {
            true => Some(None),
            false => wire
                .is_at("a")
                .then(|| Some(wire.clone().renamed("a", "new"))),
        };
        follow(project.path(), rename).expect("renamed");
        let mut files: Vec<String> = fs::read_dir(project.path().join(FOLDER))
            .expect("read")
            .map(|file| {
                file.expect("a file")
                    .file_name()
                    .into_string()
                    .expect("a name")
            })
            .collect();
        files.sort();
        assert_eq!(
            files,
            [
                "a.toml",
                "wire-b-a-new-output.toml",
                "wire-c--new-yes.toml",
                "wire-chart-x--new-output.toml",
                "wire-f-b-b-output.toml",
            ]
        );
        assert_eq!(
            text(&project, "layout/wire-c--new-yes.toml").as_deref(),
            Some("from = \"new.yes\"\ncolour = \"pink\"\n")
        );
    }

    #[test]
    fn colours_follow_the_names_of_results_and_inputs() {
        let sums = "layout/wire-b-rows-a-sums.toml";
        let chart = "layout/wire-chart-x--a-sums.toml";
        let other = "layout/wire-b-rows-z-output.toml";
        let project = with(&[
            (sums, "from = \"a.sums\"\ncolour = \"teal\"\n"),
            (chart, "from = \"a.sums\"\ncolour = \"blue\"\n"),
            (other, "from = \"z.output\"\ncolour = \"pink\"\n"),
        ]);
        let change = |change: serde_json::Value| {
            let change = serde_json::from_value(change).expect("a change");
            follow_change(project.path(), &change).expect("followed");
            let mut files: Vec<_> = with_file(project.path())
                .iter()
                .filter_map(Wire::file)
                .collect();
            files.sort();
            files
        };
        let json = |text: &str| serde_json::from_str(text).expect("JSON");
        let give = r#"{"do": "give", "step": "a", "result": "sums", "name": "all", "kind": "csv"}"#;
        let sums = "layout/wire-b-rows-a-all.toml";
        let chart = "layout/wire-chart-x--a-all.toml";
        assert_eq!(change(json(give)), [sums, other, chart]);
        let all = "from = \"a.all\"\ncolour = \"teal\"\n";
        assert_eq!(text(&project, sums).as_deref(), Some(all));

        // Another name for the input, which has only this one after that.
        let input = r#"{"do": "input", "step": "b", "input": "rows", "name": "those", "from": {"step": "a", "result": "all"}}"#;
        let sums = "layout/wire-b-those-a-all.toml";
        assert_eq!(change(json(input)), [sums, chart]);
        // The same name and another start: that is another wire.
        let start = r#"{"do": "connect", "step": "b", "input": "those", "from": {"step": "z"}}"#;
        assert_eq!(change(json(start)), [chart]);
        let code = r#"{"do": "rename", "step": "a", "name": "a"}"#;
        assert_eq!(change(json(code)), [chart]);
    }

    #[test]
    fn a_name_that_is_too_long_takes_only_its_own_colour() {
        let long = "x".repeat(200);
        let file = format!("layout/wire-{long}-a-a-output.toml");
        let teal = "from = \"a.output\"\ncolour = \"teal\"\n";
        let project = with(&[(ONE, teal), (&file, teal)]);
        let new = "y".repeat(40);
        let rename = format!(r#"{{"do": "rename", "step": "a", "name": "{new}"}}"#);
        let change = serde_json::from_str(&rename).expect("a change");
        follow_change(project.path(), &change).expect("followed");
        assert_eq!(
            with_file(project.path()),
            [wire(&format!("layout/wire-b-a-{new}-output.toml"))]
        );
    }

    /// A project of somebody else can have thousands of large files with such names.
    #[test]
    fn a_large_file_is_not_kept_for_later() {
        let project = with(&[(ONE, &"#".repeat(5000))]);
        assert!(going(project.path(), |_| true).is_none());
        let project = with(&[(ONE, "colour = \"teal\"\n")]);
        assert_eq!(
            going(project.path(), |_| true).map(|all| all.len()),
            Some(1)
        );
    }

    #[test]
    fn what_counts_for_no_wire_does_not_count_after_a_new_name() {
        let odd = "from = \"z\"\ncolour = \"teal\"\n";
        assert_eq!(renamed(ONE, odd, "a", "new"), None);
        let good = "from = \"a.output\"\ncolour = \"teal\"\n";
        assert!(renamed(ONE, good, "a", "new").is_some());
    }

    #[test]
    fn a_name_that_is_a_path_writes_nothing() {
        let project = with(&[]);
        let outside = Wire {
            from: "../../x".to_owned(),
            ..wire(ONE)
        };
        colour(project.path(), &outside, Some(Colour::Blue)).expect_err("no name");
        colour(project.path(), &outside, None).expect_err("no name");
        let files = fs::read_dir(project.path().join(FOLDER)).expect("read");
        assert_eq!(files.count(), 0);
    }

    /// A link could lead anywhere, so nothing is read or written through one.
    #[cfg(unix)]
    #[test]
    fn a_link_is_no_file_of_a_wire() {
        let project = with(&[]);
        let outside = tempfile::tempdir().expect("folder");
        let secret = outside.path().join("secret");
        fs::write(&secret, "from = \"a.output\"\ncolour = \"teal\"\n").expect("write");
        std::os::unix::fs::symlink(&secret, project.path().join(ONE)).expect("link");
        let colours = read(project.path(), vec![wire(ONE)]);
        assert!(colours.known.is_empty());
        assert_eq!(colours.problems[0].0, ONE);
        // The new file takes the place of the link.
        colour(project.path(), &wire(ONE), Some(Colour::Pink)).expect("written");
        assert!(fs::read_to_string(&secret).expect("read").contains("teal"));
        assert_eq!(read(project.path(), vec![wire(ONE)]).known.len(), 1);
    }
}
