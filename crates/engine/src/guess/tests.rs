//! Reads whole programs, and compares how their work grows with what it really does.

use std::collections::BTreeMap;

use super::{About, Own, Takes, Told, Untold, Why, read};
use crate::command::Type;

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

fn about(code: &[u8], inputs: Vec<(String, Takes)>) -> About {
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

fn growth(told: &Result<Told, Untold>) -> String {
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
    let heavy = told.ok().and_then(|told| told.heavy).expect("the lines");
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

/// Such files come from strangers. Each has to end soon, and without a crash.
#[test]
fn strange_files_are_not_known() {
    let deep = |open: &str, inside: &str, close: &str| {
        let times = 100_000;
        let (open, close) = (open.repeat(times), close.repeat(times));
        format!("def run(rows):\n    x = {open}{inside}{close}\n    return rows\n")
    };
    let nested = |line: &str, times: usize| {
        let lines = (0..times).map(|depth| format!("{}{line}\n", " ".repeat(depth)));
        let last = format!("{}pass\n", " ".repeat(times));
        lines.collect::<String>() + &last
    };
    let twice = "    x = (x, x)\n".repeat(300);
    let functions: String = (1..60)
        .map(|n| format!("def f{n}(x):\n    f{}(x)\n    f{}(x)\n", n - 1, n - 1))
        .collect();
    let all: Vec<(&str, Vec<u8>)> = vec![
        ("round", deep("(", "1", ")").into()),
        ("square", deep("[", "1", "]").into()),
        ("curly", deep("{", "1", "}").into()),
        ("mixed", deep("([{", "1", "}])").into()),
        ("open", deep("(", "", "").into()),
        ("open square", deep("[", "", "").into()),
        ("minus", deep("-", "1", "").into()),
        ("not", deep("not ", "1", "").into()),
        ("tilde", deep("~", "1", "").into()),
        ("plus", deep("1+", "1", "").into()),
        ("power", deep("2**", "1", "").into()),
        ("and", deep("a and ", "1", "").into()),
        ("lambda", deep("lambda:", "1", "").into()),
        ("if", deep("1 if 1 else ", "1", "").into()),
        ("calls", deep("f(", "1", ")").into()),
        ("dots", deep("", "a", ".a").into()),
        ("texts", deep("f'{", "1", "}'").into()),
        ("await", deep("await ", "1", "").into()),
        ("star", deep("*", "1", "").into()),
        ("compare", deep("1<", "1", "").into()),
        (
            "annotated",
            format!(
                "def run(rows: {}int{}): pass",
                "list[".repeat(100_000),
                "]".repeat(100_000)
            )
            .into(),
        ),
        ("blocks", nested("if 1:", 700).into()),
        ("functions", nested("def f():", 700).into()),
        ("classes", nested("class A:", 700).into()),
        (
            "elif",
            format!("if 1: pass\n{}", "elif 1: pass\n".repeat(30_000)).into(),
        ),
        (
            "match",
            format!(
                "match x:\n case {}1{}: pass",
                "[".repeat(50_000),
                "]".repeat(50_000)
            )
            .into(),
        ),
        ("huge", " ".repeat(50_000_000).into()),
        ("no text", b"def run(rows):\n    x = '\xff\xfe'\n".to_vec()),
        (
            "wide text",
            "def run(rows): pass"
                .encode_utf16()
                .flat_map(u16::to_le_bytes)
                .collect(),
        ),
        ("zeros", vec![0; 100_000]),
        ("no python", b"SELECT * FROM rows".to_vec()),
        ("old python", b"def run(rows):\n    print 'x'\n".to_vec()),
        ("empty", Vec::new()),
        ("no run", b"def ran(rows): pass".to_vec()),
        ("not a function", b"run = 5".to_vec()),
        ("too few", b"def run(): return 1".to_vec()),
        (
            "twice",
            format!("def run(rows):\n    x = rows\n{twice}    return x\n").into(),
        ),
        (
            "tree of calls",
            format!("def f0(x): pass\n{functions}def run(rows):\n    f59(rows)\n").into(),
        ),
        (
            "endless",
            b"def run(rows):\n    while True:\n        rows = rows\n".to_vec(),
        ),
    ];
    // Whoever asks can have a small stack.
    let small = std::thread::Builder::new().stack_size(256 * 1024);
    let reader = small.spawn(move || {
        for (name, code) in all {
            let since = std::time::Instant::now();
            let told = read(about(&code, vec![("rows".to_owned(), Takes::Table)]));
            let took = since.elapsed();
            // They are harmless, so an answer would be right as well.
            let is_harmless =
                matches!(name, "elif" | "twice" | "dots" | "plus" | "and" | "compare");
            assert!(told.is_err() || is_harmless, "{name}");
            assert!(took.as_secs() < 5, "{name} took {took:?}");
        }
    });
    reader.expect("a thread").join().expect("no crash");
}
