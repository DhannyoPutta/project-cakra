//! Views and stories in a branch and in a proposal. They explain the results and belong to no
//! step, so each of them is taken or left out for itself. Its name there is its file, such as
//! `views/week.toml`, and no step has a name like that.

use std::collections::BTreeSet;
use std::fs;
use std::io::{self, Read};
use std::path::Path;

use crate::approval::visible;
use crate::manifest::FILE;
use crate::project::Project;
use crate::scout::Scout;
use crate::stories;
use crate::views::{self, View};

/// As much as somebody writes by hand, in bytes. The board shows no longer ones either.
const LONGEST: u64 = 256 * 1024;

/// Whether this is a view or a story, by its file.
pub fn is_file_of_one(file: &str) -> bool {
    stories::step_of(file).is_some() || views::name_of(file).is_some()
}

/// Whether this is a view or a story, and not a step. For the names in a proposal.
pub fn is_page(name: &str) -> bool {
    name.contains('/')
}

/// Those of a project that a proposal can change. A story without a step is left out, and so is
/// everything that `odd` names.
pub(crate) fn of(project: &Project) -> Vec<String> {
    let folder = &project.folder;
    let is_fine = |file: &String| why_not(folder, &project.scout, file).is_none();
    let stories = stories::files(folder).into_iter();
    let stories = stories.filter(|file| stories::step_of(file).is_some_and(|it| has(project, it)));
    let pages = views::files(folder).into_iter().chain(stories);
    pages.filter(is_fine).collect()
}

fn has(project: &Project, step: &str) -> bool {
    project.nodes.iter().any(|node| node.name == step)
}

/// The views and stories in this folder that nobody could take, with the reason.
pub(crate) fn odd(folder: &Path, scout: &Scout) -> Vec<(String, String)> {
    let all = views::files(folder).into_iter();
    let all = all.chain(stories::files(folder));
    let odd = all.filter_map(|file| why_not(folder, scout, &file).map(|why| (file, why)));
    odd.collect()
}

/// Why nobody can take this one, which was found in this folder.
fn why_not(folder: &Path, scout: &Scout, file: &str) -> Option<String> {
    // The board has commas between the names. What nobody can see would make it look like
    // another one.
    let is_odd = |c: char| c.is_whitespace() || matches!(c, ',' | '\\');
    if file.contains(is_odd) || visible(file) != file {
        let why = "nobody can take a file with this name: use another name with letters, digits, `-` and `_`";
        return Some(why.to_owned());
    }
    let path = folder.join(file);
    match fs::symlink_metadata(&path) {
        Ok(found) if found.is_file() && found.len() <= LONGEST => {}
        Ok(found) if found.is_file() => {
            let most = LONGEST / 1024;
            return Some(format!(
                "nobody can take it, because it has more than {most} KB"
            ));
        }
        _ => return Some("nobody can take it, because it is no plain file".to_owned()),
    }
    let is_open = fs::File::open(path).is_ok();
    let is_hidden = scout.is_hidden_place(folder, file).unwrap_or(true);
    (!is_open || is_hidden).then(|| "nobody can take it, because it cannot be read".to_owned())
}

/// One view of a project, by its file. Nothing for a story, or if it is not there.
pub fn view(project: &Project, file: &str) -> Option<View> {
    let name = views::name_of(file)?;
    let mut all = views::all(&project.folder, Some(&project.outputs)).into_iter();
    all.find(|view| view.name == name)
}

/// What is wrong in a file that somebody wrote, if it is a view or a story: with the line, if
/// there is one.
pub fn mistakes(project: &Project, file: &str) -> Vec<String> {
    if let Some(step) = stories::step_of(file)
        && !has(project, step)
    {
        return vec![format!(
            "there is no step `{step}` in {FILE}, so nobody sees this story"
        )];
    }
    if let Some(why) = why_not(&project.folder, &project.scout, file) {
        return vec![why];
    }
    if views::name_of(file).is_some() && !views::files(&project.folder).iter().any(|it| it == file)
    {
        return vec!["nobody sees it, because the project has too many views".to_owned()];
    }
    let Some(view) = view(project, file) else {
        return Vec::new();
    };
    let cards = view.cards.iter().filter_map(|card| card.mistake.as_ref());
    let all = view.mistake.iter().chain(cards);
    let said = all.map(|mistake| match mistake.line {
        Some(line) => format!("line {line}: {}", mistake.message),
        None => mistake.message.clone(),
    });
    said.collect()
}

/// The results that a view shows, or the step that a story is about, as in a wire.
pub(crate) fn shows(project: &Project, file: &str) -> BTreeSet<String> {
    if let Some(step) = stories::step_of(file) {
        return BTreeSet::from([step.to_owned()]);
    }
    let cards = view(project, file).map(|view| view.cards);
    let cards = cards.into_iter().flatten().map(|card| card.shows);
    let names = cards.flat_map(|card| {
        let layers = card.draw.into_iter().map(|layer| layer.from);
        let others = [card.value, card.picture, card.table];
        layers
            .chain(others.into_iter().flatten())
            .collect::<Vec<_>>()
    });
    names.collect()
}

/// Whether the project gives what is named like this.
pub(crate) fn gives(project: &Project, name: &str) -> bool {
    let (step, result) = match name.split_once('.') {
        Some((step, result)) => (step, Some(result)),
        None => (name, None),
    };
    let outputs = project.outputs.get(step);
    match result {
        Some(result) => outputs.is_some_and(|outputs| outputs.contains_key(result)),
        None => project.nodes.iter().any(|node| node.name == step),
    }
}

/// Copies those of a project that are not at the other place yet. One that cannot be copied is
/// left out, because no step needs it.
pub(crate) fn copy(project: &Project, to: &Path) {
    for file in &of(project) {
        let to = to.join(file);
        if fs::symlink_metadata(&to).is_ok() {
            continue;
        }
        let folder = to.parent().map_or(Ok(()), fs::create_dir_all);
        let _ = folder.and_then(|()| read(project, file)).and_then(|text| {
            // Without the rights of the first one, because nobody starts a text.
            text.map_or(Ok(()), |text| fs::write(&to, text))
        });
    }
}

/// Nothing if it is no plain file any more.
fn read(project: &Project, file: &str) -> io::Result<Option<Vec<u8>>> {
    let mut text = Vec::new();
    let path = project.folder.join(file);
    fs::File::open(path)?
        .take(LONGEST + 1)
        .read_to_end(&mut text)?;
    // A link can have come in the meantime.
    let is_plain = of(project).iter().any(|one| one == file);
    Ok((is_plain && text.len() as u64 <= LONGEST).then_some(text))
}
