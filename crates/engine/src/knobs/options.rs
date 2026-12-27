//! The options in a command line: those that a script with `argparse` has, and of any other
//! program those that are written there already.

use super::python::{Choice, Script};
use super::{At, Declared, Knob, Takes, Words, plain, typed};
use crate::command::{Command, Part, parts};
use crate::files;

/// `read` reads a script of the project.
pub(super) fn find(command: &Command, read: impl FnOnce(&str) -> Option<Script>) -> Vec<Knob> {
    let script = script_in(&command.run);
    let known = script.and_then(|at| {
        let name = plain(&command.run[at])?;
        // Before anything looks at it, because it can be on another computer.
        files::inside(&name).ok()?;
        let known = read(&name)?;
        (!known.options.is_empty()).then_some((at, known))
    });
    let mut wired = Vec::new();
    let mut knobs = match known {
        Some((at, script)) => of_script(command, at + 1, script, &mut wired),
        None => {
            let after = script.unwrap_or(0) + 1;
            of_line(command, after)
        }
    };
    let settings = command.settings.iter();
    knobs.extend(settings.map(|(name, setting)| {
        let declared = wired.iter().find(|(wired, _)| wired == name);
        typed(name, setting, declared.map(|(_, declared)| declared))
    }));
    knobs
}

/// Which word is the script that Python runs, if it is one.
fn script_in(run: &[String]) -> Option<usize> {
    let program = run.first()?;
    let name = program.rsplit(['/', '\\']).next().unwrap_or(program);
    let name = name.strip_suffix(".exe").unwrap_or(name);
    let is_python = |name: &str| name == "py" || name == "uv" || name.starts_with("python");
    let is_script = |word: &String| word.ends_with(".py");
    match is_python(name) {
        true => run.iter().position(is_script),
        false => is_script(program).then_some(0),
    }
}

/// `--days` of `--days`, `--days=7` and `-d`, but not of `-7`.
fn option_in(word: &str) -> Option<&str> {
    let name = word.split_once('=').map_or(word, |(name, _)| name);
    let letters = name.strip_prefix("--").or_else(|| name.strip_prefix('-'))?;
    let is_name = |c: char| c.is_ascii_alphanumeric() || matches!(c, '-' | '_' | '.');
    let starts = letters.starts_with(|c: char| c.is_ascii_alphabetic());
    (starts && letters.chars().all(is_name)).then_some(name)
}

/// The value of the option at this place, and where it is. Nothing if no value is there.
fn value_at(run: &[String], at: usize) -> Option<(&str, Words)> {
    if let Some((_, value)) = run[at].split_once('=') {
        return Some((value, Words::Whole(at)));
    }
    let next = run.get(at + 1)?;
    option_in(next)
        .is_none()
        .then_some((next, Words::Next(at + 1)))
}

/// The setting that is all of a word, such as `{days}`.
fn setting_in<'a>(word: &'a str, command: &Command) -> Option<&'a str> {
    match parts(word)[..] {
        [Part::Mention(mention)] if command.settings.contains_key(mention.name) => {
            Some(mention.name)
        }
        _ => None,
    }
}

/// Where the options end. Everything behind a `--` is something else.
fn end_in(run: &[String], from: usize) -> usize {
    let end = run.iter().skip(from).position(|word| word == "--");
    end.map_or(run.len(), |end| from + end)
}

/// The name in a word that looks like an option and is none of these.
fn odd_in<'a>(word: &'a str, known: &[String]) -> Option<&'a str> {
    let name = word.split_once('=').map_or(word, |(name, _)| name);
    let is_option = name.len() > 1 && name.starts_with('-') && name.parse::<f64>().is_err();
    (is_option && !known.iter().any(|known| known == name)).then_some(name)
}

/// Whether `argparse` can take this for the option: the beginning of its name, or a short one
/// with its value or with others in the same word, such as `-d9` and `-xd`.
fn may_mean(word: &str, option: &str) -> bool {
    let is_short = option.len() == 2 && !word.starts_with("--");
    option.starts_with(word) || is_short && word[1..].contains(&option[1..])
}

/// `wired` gets those whose value is a setting, with the name of that.
fn of_script(
    command: &Command,
    from: usize,
    script: Script,
    wired: &mut Vec<(String, Declared)>,
) -> Vec<Knob> {
    let run = &command.run;
    let end = end_in(run, from);
    let is_open = end == run.len() && !script.has_parts;
    let known: Vec<String> = script
        .options
        .iter()
        .flat_map(|one| one.words.clone())
        .collect();
    // Those that no one-by-one look would find.
    let odd: Vec<&str> = run[from..end]
        .iter()
        .filter_map(|word| odd_in(word, &known))
        .collect();
    let mut knobs = Vec::new();
    for Choice {
        words,
        flag,
        declared,
    } in script.options
    {
        if words
            .iter()
            .any(|own| odd.iter().any(|odd| may_mean(odd, own)))
        {
            continue;
        }
        let is_this =
            |word: &String| option_in(word).is_some_and(|name| words.iter().any(|own| own == name));
        let mut places = (from..end).filter(|at| is_this(&run[*at]));
        let (at, is_twice) = (places.next(), places.next().is_some());
        if is_twice || at.is_none() && !is_open {
            continue;
        }
        let (value, words) = match (flag, at) {
            (Some((on, off)), at) => {
                let is_off = at.is_some_and(|at| Some(&run[at]) == off.as_ref());
                let value = at.map(|_| (!is_off).to_string());
                let words = Words::Flag { on, off, is_at: at };
                (value, words)
            }
            (None, None) => (None, Words::New),
            (None, Some(at)) => {
                let Some((value, words)) = value_at(&run[..end], at) else {
                    continue;
                };
                if let Some(setting) = setting_in(value, command) {
                    wired.push((setting.to_owned(), declared));
                    continue;
                }
                let Some(value) = plain(value) else { continue };
                (Some(value), words)
            }
        };
        knobs.push(Knob {
            is_set: value.is_some(),
            value: value.or_else(|| declared.usual.clone()),
            name: declared.name,
            takes: declared.takes,
            usual: declared.usual,
            can_go_back: declared.can_go_back,
            is_extra: false,
            at: At::Words {
                words,
                is_script: true,
            },
        });
    }
    knobs
}

/// Without its code, nobody knows which options a program has, and whether the word behind one
/// is its value. So only what can hardly be something else: numbers, and what stands in the
/// same word.
fn of_line(command: &Command, from: usize) -> Vec<Knob> {
    let run = &command.run[..end_in(&command.run, from)];
    let names: Vec<Option<&str>> = run.iter().map(|word| option_in(word)).collect();
    let mut knobs = Vec::new();
    for at in from..run.len() {
        let Some(name) = names[at] else { continue };
        if names
            .iter()
            .skip(from)
            .filter(|other| **other == Some(name))
            .count()
            > 1
        {
            continue;
        }
        let Some((value, words)) = value_at(run, at) else {
            continue;
        };
        let Some(value) = plain(value) else { continue };
        let is_number = value.parse::<f64>().is_ok_and(f64::is_finite);
        if !is_number && !matches!(words, Words::Whole(_)) {
            continue;
        }
        knobs.push(Knob {
            name: name.to_owned(),
            takes: if is_number {
                Takes::Number
            } else {
                Takes::Text
            },
            value: Some(value),
            usual: None,
            is_set: true,
            can_go_back: false,
            is_extra: false,
            at: At::Words {
                words,
                is_script: false,
            },
        });
    }
    knobs
}
