//! Reads whole programs, and compares how their work grows with what it really does.

use std::collections::BTreeMap;

use super::{About, MOST_TOGETHER, Own, Takes, Told, Untold, Why};
use crate::command::{Setting, Type};

/// A program as it stands in `programs.txt`: its name, its inputs, what is expected.
struct Program<'a> {
    name: &'a str,
    inputs: Vec<(String, Takes)>,
    expected: &'a str,
    /// It really grows like that, but nobody has to find that out.
    is_hard: bool,
    code: &'a str,
}

fn programs(text: &str) -> Vec<Program<'_>> {
    let all = text.split("### ").skip(1).map(|one| {
        let (head, code) = one.split_once('\n').expect("a program");
        let parts: Vec<&str> = head.split('|').map(str::trim).collect();
        let input = |one: &str| {
            let (name, kind) = one.split_once('=').expect("an input");
            let takes = match kind {
                "table" => Takes::Table,
                "file" => Takes::File,
                "folder" => Takes::Folder,
                _ => Takes::Value,
            };
            (name.to_owned(), takes)
        };
        Program {
            name: parts[0],
            inputs: parts[1].split(", ").map(input).collect(),
            expected: parts[2],
            is_hard: parts.get(3) == Some(&"not told"),
            code,
        }
    });
    all.collect()
}

pub(super) fn about(code: &[u8], inputs: Vec<(String, Takes)>) -> About {
    let text = String::from_utf8_lossy(code);
    let writes =
        |name: &str| text.contains(&format!(", {name})")) || text.contains(&format!(", {name}:"));
    let result = ["out", "picture"].into_iter().find(|name| writes(name));
    let gives = match result.filter(|name| text.contains("def run") && text.contains(name)) {
        Some(name)
            if text.contains(&format!("open({name}"))
                || text.contains("savefig")
                || text.contains("np.save") =>
        {
            (name.to_owned(), Type::File("out.txt".to_owned()))
        }
        _ => ("result".to_owned(), Type::Table),
    };
    About {
        path: "nodes/step.py".to_owned(),
        code: code.to_vec(),
        inputs,
        settings: BTreeMap::new(),
        gives: BTreeMap::from([gives]),
        uses: BTreeMap::new(),
        own: Box::new(|_, _| Own::No),
    }
}

pub(super) fn read(about: About) -> Result<Told, Untold> {
    super::read(about, &mut MOST_TOGETHER.clone())
}

pub(super) fn growth(told: &Result<Told, Untold>) -> String {
    match told {
        Ok(told) => told.growth.to_string(),
        Err(_) => "not known".to_owned(),
    }
}

fn check(text: &str) -> Vec<String> {
    let mut wrong = Vec::new();
    for program in programs(text) {
        let told = read(about(program.code.as_bytes(), program.inputs));
        let found = growth(&told);
        if found != program.expected && !(program.is_hard && told.is_err()) {
            let why = match told {
                Ok(told) => format!("{:?}", told.heavy),
                Err(untold) => format!("{untold:?}"),
            };
            let (name, expected) = (program.name, program.expected);
            wrong.push(format!("{name}: {found}, but it is {expected}. {why}"));
        }
    }
    wrong
}

#[test]
fn programs_grow_as_they_really_do() {
    let wrong = check(include_str!("programs.txt"));
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

#[test]
#[ignore = "reads the programs in the file that PROGRAMS names"]
fn other_programs() {
    let path = std::env::var("PROGRAMS").expect("PROGRAMS");
    let text = std::fs::read_to_string(path).expect("readable");
    let all = programs(&text).len();
    let wrong = check(&text);
    println!("{} of {all} differ\n{}", wrong.len(), wrong.join("\n"));
}

/// A step that uses other files of the project.
fn with_files(code: &str, files: &'static [(&'static str, &'static str)]) -> Result<Told, Untold> {
    let mut about = about(code.as_bytes(), vec![("rows".to_owned(), Takes::Table)]);
    about.own = Box::new(|_, module| {
        let path = module.replace('.', "/") + ".py";
        match files.iter().find(|(name, _)| *name == path) {
            Some((_, code)) => Own::File(path, Some(code.as_bytes().to_vec())),
            None => Own::No,
        }
    });
    read(about)
}

/// With the reason of the parser, and the line as it was typed.
#[test]
fn a_file_that_is_no_python_says_why_and_where() {
    let many = format!("def run(rows):\n    return {}'a\n", "[1], ".repeat(100));
    for (code, reason, line, shown) in [
        (
            "\n\ndef run(rows: pl.DataFrame)\n    return rows\n",
            "expected `:`, found newline",
            3,
            "def run(rows: pl.DataFrame)",
        ),
        // Where the bracket should end, and not where the file does.
        (
            "def run(rows):\n    x = rows.sort('a'\n    return x\n",
            "expected `)`, found newline",
            2,
            "x = rows.sort('a'",
        ),
        (
            "def run(rows):\n    x = rows.sort('a'\n\n\n",
            "unexpected EOF while parsing",
            2,
            "x = rows.sort('a'",
        ),
        (
            "def run(rows):\n    return rows)\n",
            "expected a statement",
            2,
            "return rows)",
        ),
        (
            "def run(rows):\n    return 'rows\n",
            "missing closing quote in string literal",
            2,
            "return 'rows",
        ),
        (
            "def run(rows):\n        x = 1\n    return rows\n",
            "unindent does not match any outer indentation level",
            3,
            "return rows",
        ),
        (
            &many,
            "missing closing quote in string literal",
            2,
            &format!("return {}[1]…", "[1], ".repeat(14)),
        ),
    ] {
        let inputs = vec![("rows".to_owned(), Takes::Table)];
        let untold = read(about(code.as_bytes(), inputs));
        let untold = untold.err().expect("no Python");
        let place = untold.place.expect("a line");
        assert_eq!(untold.why, Why::NotPython(reason.to_owned()), "{code}");
        assert_eq!((place.line, &place.code[..]), (line, shown));
    }
}

/// What `step.py` refuses when the step starts is known before.
#[test]
fn a_function_run_that_does_not_fit_says_what_is_wrong() {
    let mistake = |code: &str| {
        let inputs = ["daily", "zones"].map(|name| (name.to_owned(), Takes::Table));
        let mut about = about(code.as_bytes(), inputs.into());
        about.settings = BTreeMap::from([(
            "days".to_owned(),
            Setting {
                kind: "integer",
                text: "7".to_owned(),
            },
        )]);
        let untold = read(about).err()?;
        let line = untold.place.map(|place| (place.line, place.code));
        Some((untold.why, line))
    };
    let takes =
        |name: &str, meant: Option<&str>| Why::Takes(name.to_owned(), meant.map(str::to_owned));
    let at = |line, code: &str| Some((line, code.to_owned()));
    for (code, why, place) in [
        (
            "\ndef run(dayly, zones, days):\n    return zones\n",
            takes("dayly", Some("daily")),
            at(2, "def run(dayly, zones, days):"),
        ),
        (
            "def run(\n    daily,\n    zones,\n    dais: int,\n):\n    return daily\n",
            takes("dais", Some("days")),
            at(4, "dais: int,"),
        ),
        // It has that one already.
        (
            "def run(dayly, daily, zones):\n    return daily\n",
            takes("dayly", None),
            at(1, "def run(dayly, daily, zones):"),
        ),
        (
            "import os\ndef run(daily, days, places=None):\n    return daily\n",
            Why::Leaves("zones".to_owned()),
            at(2, "def run(daily, days, places=None):"),
        ),
        // Cakrawala names each of them, so these get nothing.
        (
            "def run(daily, days, **rest):\n    return daily\n",
            Why::Leaves("zones".to_owned()),
            at(1, "def run(daily, days, **rest):"),
        ),
        (
            "def rum(daily, zones):\n    return daily\n",
            Why::NoRun,
            at(0, ""),
        ),
    ] {
        assert_eq!(mistake(code), Some((why, place)), "{code}");
    }
    assert_eq!(
        mistake("def run(daily, zones, days):\n    return daily\n"),
        None
    );
    // Something that can be called, only not by us.
    for code in [
        "from functools import partial\nfrom mystery import run\n",
        "from mystery import thing\nrun = thing(1)\n",
        "if __name__ == 'x':\n    def run(a): pass\nelse:\n    run = 1\n",
    ] {
        let why = mistake(code).expect("not told").0;
        assert_eq!(why, Why::Holds("run".to_owned()), "{code}");
    }
}

#[test]
fn files_of_the_project_are_read_too() {
    let pairs = "def pairs(all):\n    return [(a, b) for a in all for b in all]\n";
    let call = "def run(rows):\n    return pairs(rows['x'].to_list())\n";
    let files: &'static [_] = Box::leak(Box::new([
        (
            "helpers.py",
            Box::leak(pairs.to_owned().into_boxed_str()) as &str,
        ),
        ("polars.py", "def read_csv(x): return x\n"),
        ("math.py", "def sqrt(x): return [y for y in x]\n"),
        ("one.py", "import two\n"),
        ("two.py", "import one\ndef f(x): return x\n"),
    ]));
    let growth_of = |code: &str| growth(&with_files(code, files));
    assert_eq!(
        growth_of(&format!("from helpers import pairs\n{call}")),
        "O(n²)"
    );
    assert_eq!(
        growth_of(&format!("from helpers import *\n{call}")),
        "O(n²)"
    );
    let told = with_files(&format!("from helpers import pairs\n{call}"), files);
    let heavy = told.ok().and_then(|told| told.heavy(&[]));
    let heavy = heavy.expect("the lines");
    assert_eq!(
        (&heavy.places[0].file[..], heavy.places[0].line),
        ("helpers.py", 2)
    );

    // Which of the two it is depends on what is installed.
    let why = |code: &str| with_files(code, files).err().map(|untold| untold.why);
    let simple = "def run(rows):\n    return rows\n";
    let import = |name: &str| Some(Why::Import(name.to_owned()));
    assert_eq!(why(&format!("import polars\n{simple}")), import("polars"));
    // A file cannot stand in the way of Python's own.
    let sqrt = "import math\ndef run(rows):\n    return math.sqrt(4)\n";
    assert_eq!(growth_of(sqrt), "O(1)");
    assert_eq!(why(&format!("import one\n{simple}")), import("one"));
    assert_eq!(
        why(&format!("from gone import *\n{simple}")),
        import("gone.*")
    );

    // Each of them is short enough, but not all together.
    let long: &'static str = Box::leak("# a comment\n".repeat(40_000).into_boxed_str());
    let names = ["a.py", "b.py", "c.py", "d.py", "e.py"].map(|name| (name, long));
    let long: &'static [_] = Box::leak(Box::new(names));
    let why = |code: &str| with_files(code, long).err().map(|untold| untold.why);
    assert_eq!(why(&format!("import a, b, c, d\n{simple}")), None);
    assert_eq!(why(&format!("import a, b, c, d, e\n{simple}")), import("e"));
}
