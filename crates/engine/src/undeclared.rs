//! Finds out from the last words of a program whether it missed a file of the
//! project that the step does not declare, and says what to add.

use std::cmp::Reverse;
use std::path::{Component, Path, PathBuf};

use crate::approval::visible;
use crate::arguments::may_not_look;
use crate::command::Command;
use crate::files;
use crate::recipe;
use crate::store::ROOT;

/// What programs say when they cannot open something, in lowercase.
const COMPLAINTS: &[&str] = &[
    "no such file",
    "permission denied",
    "not found",
    "does not exist",
    "doesn't exist",
    "not exist",
    "cannot open",
    "can't open",
    "could not open",
    "couldn't open",
    "unable to open",
    "failed to open",
    "cannot find",
    "could not find",
    "cannot read",
    "could not read",
];
/// What Python says about a file that it cannot import.
const NO_MODULE: &str = "No module named ";

pub(crate) struct Advice {
    pub text: String,
    /// Whether nothing came after the complaint, so that it is why the program ended.
    pub is_reason: bool,
}

/// `project` is without links. `may_read` says whether the step may read a file.
pub(crate) fn advice(
    project: &Path,
    command: &Command,
    may_read: &dyn Fn(&Path) -> bool,
    printed: &str,
) -> Option<Advice> {
    let is_missing = |path: &String| {
        let real = project.join(path).canonicalize();
        real.is_ok_and(|real| real.starts_with(project) && !may_read(&real))
    };
    // The last complaint is about what ended the step.
    let lines = printed.lines().rev().filter(|line| !line.trim().is_empty());
    let (place, path) = lines.enumerate().find_map(|(place, line)| {
        let mut found = named(project, command, line).into_iter();
        Some((place, found.find(is_missing)?))
    })?;
    // They often have passwords. Whoever wants a step to have those adds it unasked.
    let real = project.join(&path).canonicalize().ok()?;
    if files::is_hidden(Path::new(&path)) || real.strip_prefix(project).is_ok_and(files::is_hidden)
    {
        return None;
    }
    let shown = visible(&path);
    let uses = command.uses.iter().chain([&path]);
    let uses: Vec<String> = uses
        .map(|path| toml_edit::Value::from(path).to_string())
        .collect();
    let uses = uses.join(", ");
    let text = match path.ends_with(".py") {
        true => format!("it imports `{shown}`, so the step needs `uses = [{uses}]`"),
        false => format!(
            "it could not open {shown}, because it is not in `inputs` or `uses`.\nTo allow it: uses = [{uses}]"
        ),
    };
    Some(Advice {
        text,
        is_reason: place == 0,
    })
}

/// What a program printed, with the paths in this folder as if they began there. A program
/// of a branch starts in a copy, and the user knows its files only from the project.
pub(crate) fn without(folder: &Path, printed: &str) -> String {
    let mut printed = printed.to_owned();
    let real = folder.canonicalize().unwrap_or_default();
    let mut names = [folder, &real].map(|folder| folder.display().to_string());
    // One can be the end of the other, and then a part of that would stay.
    names.sort_by_key(|name| Reverse(name.len()));
    for folder in names {
        // Windows itself can write this in front, and programs do not.
        let folder = folder.strip_prefix(r"\\?\").unwrap_or(&folder);
        if folder.is_empty() {
            continue;
        }
        printed = printed.replace(&format!("{folder}/"), "");
        if cfg!(windows) {
            // As Windows writes it, as many programs do, and as text in code.
            for slash in ["\\", "/", r"\\"] {
                printed = printed.replace(&(folder.replace('\\', slash) + slash), "");
            }
        }
    }
    printed
}

/// Every path in the project that a line could be about.
fn named(project: &Path, command: &Command, line: &str) -> Vec<String> {
    if let Some((_, rest)) = line.split_once(NO_MODULE) {
        let module = rest.trim_matches(|c: char| !c.is_alphanumeric() && c != '_');
        return modules(project, command, &module.replace('.', "/"));
    }
    let small = line.to_lowercase();
    if !COMPLAINTS.iter().any(|complaint| small.contains(complaint)) {
        return Vec::new();
    }
    let quotes = ['\'', '"', '`', '\u{2018}', '\u{2019}'];
    let quoted = line.split(quotes);
    let between = line.split(": ").chain(line.split(", "));
    let words = line.split_whitespace();
    let words = words.map(|word| word.trim_matches(|c| ":,;()[]".contains(c)));
    let all = quoted.chain(between).chain(words);
    all.filter_map(|text| inside(project, text.trim().trim_matches(quotes)))
        .collect()
}

/// The files that Python would look for next to its script.
fn modules(project: &Path, command: &Command, module: &str) -> Vec<String> {
    let scripts = recipe::named_files(project, command).filter(|file| file.ends_with(".py"));
    let mut found = Vec::new();
    for script in scripts {
        let folder = script.rsplit_once('/').map_or("", |(folder, _)| folder);
        for name in [format!("{module}.py"), format!("{module}/")] {
            found.extend(inside(
                project,
                format!("{folder}/{name}").trim_start_matches('/'),
            ));
        }
    }
    found
}

/// The path from the project on, written with `/`, if there is something. Nothing
/// of our own counts, because `uses` would not help there.
fn inside(project: &Path, text: &str) -> Option<String> {
    if may_not_look(text.as_ref()) {
        return None;
    }
    // The shell could not fill these in, because it did not see the folder.
    let text = match text.find(['*', '?', '[']) {
        Some(at) if !project.join(text).exists() => &text[..=text[..at].rfind('/')?],
        _ => text,
    };
    if text.is_empty() || text.contains('\0') {
        return None;
    }
    let full = project.join(text);
    let mut parts: Vec<&str> = Vec::new();
    for part in full.strip_prefix(project).ok()?.components() {
        match part {
            Component::Normal(part) => parts.push(part.to_str()?),
            Component::CurDir => {}
            Component::ParentDir => {
                parts.pop()?;
            }
            _ => return None,
        }
    }
    let path: PathBuf = parts.iter().collect();
    if parts.first().is_none_or(|first| *first == ROOT) || !project.join(&path).exists() {
        return None;
    }
    let is_folder = project.join(&path).is_dir();
    Some(parts.join("/") + if is_folder { "/" } else { "" })
}

#[cfg(all(test, unix))]
mod tests {
    use super::*;

    /// On macOS, `/var` is a link to `/private/var`, so the short name is a part of the
    /// complete one.
    #[test]
    fn both_names_of_a_folder_are_left_out() {
        let around = tempfile::tempdir().expect("folder");
        let around = around.path().canonicalize().expect("a folder");
        let link = around.join("copy");
        let inside = link.strip_prefix("/").expect("a complete path");
        let real = around.join("private").join(inside);
        std::fs::create_dir_all(&real).expect("create");
        std::os::unix::fs::symlink(&real, &link).expect("link");
        for folder in [&link, &real] {
            let printed = format!("cat: {}/a.txt: No such file", folder.display());
            assert_eq!(without(&link, &printed), "cat: a.txt: No such file");
        }
    }
}
