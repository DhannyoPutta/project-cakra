//! The question before the first run, in parts, so that the page can give each its place and
//! its colour. The page shows every text as it is.

use cakrawala_engine::approval::{Question, Want, Way, quoted, visible};
use cakrawala_engine::permission::Permission;
use cakrawala_engine::project::Project;
use serde_json::{Value, json};

use crate::ask::{self, Is, Piece};

pub fn shape(project: &Project, question: &Question) -> Value {
    let rows = question.wants.iter();
    json!({
        "id": question.id(),
        "name": visible(&project.name),
        "folder": visible(&project.folder.to_string_lossy()),
        "rows": rows.map(|want| row(want, question.has_sandbox)).collect::<Vec<_>>(),
        "rest": rest(question).iter().map(|line| pieces(line)).collect::<Vec<_>>(),
    })
}

/// What a project would do newly, as the rows of a question, and what is true of all of it.
pub fn rights(wants: &[Want], has_sandbox: bool) -> Value {
    let rows = wants.iter().map(|want| row(want, has_sandbox));
    let mut rest: Vec<Vec<Piece>> = Vec::new();
    rest.extend(
        ask::users(wants)
            .into_iter()
            .map(|user| ask::can_read(user).into()),
    );
    if !has_sandbox && wants.iter().any(|want| want.kind == Way::Program) {
        rest.push(ask::without_sandbox().into());
    }
    json!({
        "rows": rows.collect::<Vec<_>>(),
        "rest": rest.iter().map(|line| pieces(line)).collect::<Vec<_>>(),
    })
}

/// One thing that the project wants to do.
fn row(want: &Want, has_sandbox: bool) -> Value {
    let line = line_of_program(want);
    let settings = want.settings.iter();
    let settings = settings.map(|(name, value)| format!("{{{name}}} is {}", word(value)));
    let below = want
        .each
        .as_deref()
        .map(visible)
        .into_iter()
        .chain(settings);
    let notes = notes(want, has_sandbox);
    json!({
        "step": want.node,
        // Whether these are the words of a command, and not ours.
        "is_command": line.is_some(),
        "words": pieces(&line.unwrap_or_else(|| ask::what(want))),
        "below": below.collect::<Vec<_>>(),
        "notes": notes.iter().map(|note| pieces(std::slice::from_ref(note))).collect::<Vec<_>>(),
    })
}

pub fn pieces(pieces: &[Piece]) -> Vec<Value> {
    let piece = |piece: &Piece| {
        let is = match piece.is {
            Is::Plain => "plain",
            Is::Command => "command",
            Is::Option => "option",
            Is::Notice => "notice",
            Is::Soft => "soft",
            Is::Name => "name",
        };
        json!({ "text": piece.text, "is": is })
    };
    pieces.iter().map(piece).collect()
}

/// What a program is started with. Nothing for what is no program.
fn line_of_program(want: &Want) -> Option<Vec<Piece>> {
    if want.kind != Way::Program {
        return None;
    }
    if want.arguments.is_empty() {
        let code = want.what.strip_prefix("run ").unwrap_or(&want.what);
        return Some(vec![
            Piece::new("python", Is::Command),
            Piece::plain(word(code)),
        ]);
    }
    let words = ask::words(&want.arguments).into_iter().zip(&want.arguments);
    Some(words.map(|(is, text)| Piece::new(word(text), is)).collect())
}

/// One word of a line. If it has spaces, one could not see where it ends.
fn word(text: &str) -> String {
    let is_clear = |c: char| !c.is_whitespace() && c != '`';
    match !text.is_empty() && text.chars().all(is_clear) {
        true => visible(text),
        false => quoted(text),
    }
}

/// Whether a program sees no more than its own files, and hidden ones that the step names.
fn is_own(want: &Want) -> bool {
    let is_hidden = |asked: &Permission| matches!(asked, Permission::Hidden { .. });
    want.asks.iter().all(is_hidden)
}

/// What to know about it before saying yes.
fn notes(want: &Want, has_sandbox: bool) -> Vec<Piece> {
    let notice = |text: String| Piece::new(text, Is::Notice);
    match want.kind {
        Way::Program => {
            let deeds = ask::deeds(&want.asks).into_iter();
            let is_own = has_sandbox && is_own(want);
            let deed = |(verb, what): (&str, String)| match (verb, is_own) {
                ("do", _) => notice(format!("can do {what}")),
                (verb, true) => notice(format!("and {verb}s {what}")),
                (verb, false) => notice(format!("{verb}s {what}")),
            };
            let own = is_own.then(|| Piece::new(ask::OWN, Is::Soft));
            own.into_iter().chain(deeds.map(deed)).collect()
        }
        Way::File if !want.asks.is_empty() && is_own(want) => vec![notice(ask::HIDDEN.to_owned())],
        Way::File | Way::Database | Way::Web | Way::Packages => Vec::new(),
    }
}

/// What is true of all of it.
fn rest(question: &Question) -> Vec<Vec<Piece>> {
    let mut rest = Vec::new();
    for user in ask::users(&question.wants) {
        rest.push(ask::can_read(user).into());
    }
    if let Some(lines) = ask::its_own(question, is_own) {
        rest.push(vec![Piece::new(lines.join(" "), Is::Soft)]);
    }
    if question.runs_programs() && question.has_sandbox {
        rest.push(vec![Piece::new(ask::COUNTS, Is::Soft)]);
    }
    rest.push(vec![Piece::new(ask::AGAIN, Is::Soft)]);
    if question.runs_programs() && !question.has_sandbox {
        rest.push(ask::without_sandbox().into());
    }
    rest
}

#[cfg(test)]
mod tests {
    use std::path::Path;

    use cakrawala_engine::approval::Approvals;
    use cakrawala_engine::project;

    use super::*;

    /// The question of a project, and each of its rows as one text with marks around what
    /// has a colour.
    fn asked(folder: &Path, has_sandbox: bool) -> (Value, Vec<String>) {
        let project = project::load(folder).expect("valid");
        let question = Approvals::new(Path::new("nowhere")).question(&project, has_sandbox);
        let question = question.expect("readable").expect("a question");
        let shown = shape(&project, &question);
        let line = |pieces: &Value, between: &str| {
            let pieces = pieces.as_array().expect("pieces").iter();
            let piece = |piece: &Value| {
                let text = piece["text"].as_str().expect("text");
                match piece["is"].as_str().expect("a word") {
                    "plain" => text.to_owned(),
                    is => format!("{is}<{text}>"),
                }
            };
            pieces.map(piece).collect::<Vec<_>>().join(between)
        };
        let row = |row: &Value| {
            let between = if row["is_command"] == true { " " } else { "" };
            let mut parts = vec![
                row["step"].as_str().expect("a step").to_owned(),
                line(&row["words"], between),
            ];
            let below = row["below"].as_array().expect("lines").iter();
            parts.extend(below.map(|text| text.as_str().expect("text").to_owned()));
            let notes = row["notes"].as_array().expect("notes").iter();
            parts.extend(notes.map(|note| line(note, "")));
            parts.join(" | ")
        };
        let rows = shown["rows"].as_array().expect("rows").iter().map(row);
        let rest = shown["rest"].as_array().expect("lines").iter();
        let rest = rest.map(|text| line(text, ""));
        let all = rows.chain(rest).collect();
        (shown, all)
    }

    fn example(name: &str, has_sandbox: bool) -> (Value, Vec<String>) {
        let examples = Path::new(env!("CARGO_MANIFEST_DIR")).join("../../examples");
        asked(&examples.join(name), has_sandbox)
    }

    fn own(more: &str) -> String {
        format!(
            "soft<Its own files: the inputs, code and results of the step, and what it names in {more}. Not your other files, and not the network.>"
        )
    }

    #[test]
    fn a_step_in_python_and_the_sentences_below() {
        let (shown, lines) = example("cafe", true);
        assert_eq!(shown["name"], "cafe");
        assert!(
            shown["folder"]
                .as_str()
                .is_some_and(|it| it.ends_with("cafe"))
        );
        assert_eq!(
            lines,
            [
                "forecast | command<python> nodes/forecast.py | soft<sees only its own files>",
                "chart | command<python> nodes/chart.py | soft<sees only its own files>",
                &own("`uses`"),
                "soft<A yes counts from now on, also when this code changes.>",
                "soft<You are asked again if it wants something new.>",
            ]
        );
        // Without a sandbox, neither is true.
        let (_, lines) = example("cafe", false);
        assert_eq!(
            lines[1..],
            [
                "chart | command<python> nodes/chart.py",
                "soft<You are asked again if it wants something new.>",
                "notice<This computer has no sandbox.> These programs can do everything you can.",
            ]
        );
    }

    #[test]
    fn how_often_a_program_runs_and_its_settings() {
        let (_, lines) = example("stores", true);
        assert_eq!(
            lines[..2],
            [
                "clean | command<python3> nodes/clean.py {sales} {least} {rows} {report} | once for each file in data/sales/ | {least} is 25000 | soft<sees only its own files>",
                &own("`run` or `uses`"),
            ]
        );
    }

    #[test]
    fn what_a_program_may_do_and_what_a_project_tries_to_hide() {
        let folder = tempfile::tempdir().expect("folder");
        let write = |name: &str, text: &str| {
            std::fs::write(folder.path().join(name), text).expect("write");
        };
        write(".env", "x");
        write(".s.csv", "a\n1\n");
        let node = |name: &str, run: &str, more: &str| {
            format!("[nodes.{name}]\nrun = [{run}]\ngives = \"txt\"\n{more}\n")
        };
        let nodes = node("get", "'curl', '-s', 'a b'", "allow = ['network']")
            + &node("key", "'sh', '', 'a`b'", "uses = ['.env']")
            + &node(
                "free",
                r#""a\u001B[2Kb", "--x\u202Ey""#,
                "allow = ['everything']",
            )
            + "[nodes.s]\ndata = '.s.csv'\n";
        write(
            "cakrawala.toml",
            &format!("[project]\nname = \"demo\"\nformat = 1\n{nodes}"),
        );
        let (_, lines) = asked(folder.path(), true);
        let mut lines = lines;
        lines.truncate(4);
        lines.sort();
        assert_eq!(
            lines,
            [
                r"free | command<a\u{1b}[2Kb> option<--x\u{202e}y> | notice<can do everything you can, without the sandbox>",
                "get | command<curl> option<-s> `a b` | notice<uses the network, also other programs here>",
                r"key | command<sh> `` `a\`b` | soft<sees only its own files> | notice<and reads .env, a hidden file, which can hold passwords>",
                "s | read notice<.s.csv> | notice<a hidden file, which can hold passwords>",
            ]
        );
        let (_, lines) = asked(folder.path(), false);
        let key = lines.iter().find(|line| line.starts_with("key"));
        let key = key.expect("a line");
        assert!(key.ends_with("| notice<reads .env, a hidden file, which can hold passwords>"));
        assert!(!key.contains("own files"), "{key}");
    }
}
