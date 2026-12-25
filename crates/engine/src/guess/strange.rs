//! Files that nobody would write by hand, but a stranger could: none of them may end the
//! program, or take much of the computer.

use super::tests::{about, growth, read};
use super::{Takes, Why};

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
        ("comma", deep("[0,", "1", "]").into()),
        ("open comma", deep("[0,", "", "").into()),
        ("lambda comma", deep("lambda a, b:", "1", "").into()),
        ("does not fit", deep("[)", "1", "").into()),
        ("semicolon", deep("[0;", "1", "").into()),
        ("line in line", deep("if 1, 1: ", "pass", "").into()),
        ("text comma", deep("f'{0,", "1", "}'").into()),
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
            let told = read(about(&code, vec![("rows".to_owned(), Takes::Table)]));
            // They are harmless, so an answer would be right as well.
            let is_harmless =
                matches!(name, "elif" | "twice" | "dots" | "plus" | "and" | "compare");
            assert!(told.is_err() || is_harmless, "{name}");
        }
    });
    reader.expect("a thread").join().expect("no crash");
}

/// Numbers that look random, and are the same in every run.
struct Dice(u64);

impl Dice {
    fn roll(&mut self, sides: usize) -> usize {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        usize::try_from(self.0 >> 33).unwrap_or(0) % sides.max(1)
    }

    fn of<'a>(&mut self, all: &[&'a str]) -> &'a str {
        all[self.roll(all.len())]
    }
}

/// What can go on inside of itself, with what ends it.
const NESTS: &[(&str, &str)] = &[
    ("(", ")"),
    ("(0, ", ")"),
    ("[", "]"),
    ("[0, ", "]"),
    ("{", "}"),
    ("{0: ", "}"),
    ("{0: 1, 2: ", "}"),
    ("{**", "}"),
    ("f(", ")"),
    ("f(0, ", ")"),
    ("f(a=", ")"),
    ("f(*", ")"),
    ("f(**", ")"),
    ("x[", "]"),
    ("x[0:", "]"),
    ("x[0, ", "]"),
    ("f'{", "}'"),
    ("f'{0}, {", "}'"),
    ("f\"{0:{", "}}\""),
    ("rows[f'''{", "}''']"),
    ("[y for y in ", "]"),
    ("{y: 0 for y in ", "}"),
    ("(y for y in x if ", ")"),
    ("not ", ""),
    ("-", ""),
    ("~", ""),
    ("+", ""),
    ("1 + ", ""),
    ("1 ** ", ""),
    ("x @ ", ""),
    ("1 < ", ""),
    ("1 in ", ""),
    ("x is not ", ""),
    ("a and ", ""),
    ("a or ", ""),
    ("lambda: ", ""),
    ("lambda a, b: ", ""),
    ("lambda a=", ": 0"),
    ("lambda *a, b=0: ", ""),
    ("1 if 1 else ", ""),
    ("1 if ", " else 0"),
    ("await ", ""),
    ("(yield ", ")"),
    ("(a := ", ")"),
    ("*", ""),
    ("", ".a"),
    ("", "[0]"),
    ("", "(0)"),
    ("", " + 1"),
    ("", ", 1"),
    ("0, ", ""),
];

/// Where something nested can stand.
const PLACES: &[(&str, &str)] = &[
    ("    x = ", "\n"),
    ("    ", "\n"),
    ("    return ", "\n"),
    ("    for x in ", ": pass\n"),
    ("    for ", " in x: pass\n"),
    ("    if ", ": pass\n"),
    ("    while ", ": pass\n"),
    ("    with ", " as x: pass\n"),
    ("    del ", "\n"),
    ("    match ", ":\n     case 1: pass\n"),
    ("    match x:\n     case ", ": pass\n"),
    ("    @", "\n    def f(): pass\n"),
    ("    def f(x=", "): pass\n"),
    ("    def f(x: ", "): pass\n"),
    ("    class A(", "): pass\n"),
    ("    x: ", " = 1\n"),
    ("    assert ", "\n"),
    ("    raise ", "\n"),
    ("    import ", "\n"),
    ("    x = 0; ", "\n"),
    ("    if 1: ", "\n"),
];

fn nested(dice: &mut Dice) -> String {
    let (before, after) = PLACES[dice.roll(PLACES.len())];
    let kinds: Vec<_> = (0..=dice.roll(3))
        .map(|_| NESTS[dice.roll(NESTS.len())])
        .collect();
    let times = [30, 250, 990, 5_000, 40_000][dice.roll(5)];
    let mut code = before.to_owned();
    let mut last = Vec::new();
    for turn in 0..times {
        let (open, close) = kinds[turn % kinds.len()];
        code += open;
        last.push(close);
        if code.len() > 400_000 {
            break;
        }
    }
    code += "x";
    // Some are never closed.
    if dice.roll(4) > 0 {
        code.extend(last.into_iter().rev());
    }
    code + after
}

/// Pieces of Python in any order.
fn soup(dice: &mut Dice) -> String {
    const PIECES: &[&str] = &[
        "(",
        ")",
        "[",
        "]",
        "{",
        "}",
        ",",
        ":",
        ";",
        ".",
        "=",
        "+",
        "-",
        "*",
        "**",
        "/",
        "//",
        "@",
        "->",
        ":=",
        "==",
        "<",
        "f'",
        "'",
        "\"",
        "f'''{",
        "}'''",
        "\"\"\"",
        "\\\n",
        "\n",
        "\n    ",
        "\n        ",
        "\n\t",
        "#",
        "lambda",
        "lambda x:",
        "if ",
        " else ",
        "elif ",
        "for ",
        " in ",
        "while ",
        "with ",
        " as ",
        "try:",
        "except ",
        "finally:",
        "match ",
        "case ",
        "class A",
        "def f",
        "async ",
        "await ",
        "yield ",
        "return ",
        "not ",
        " and ",
        " or ",
        "is ",
        "rows",
        "x",
        "run",
        "1",
        "1e999",
        "0x",
        "_",
        "print",
        "import os",
        "from . import *",
        "\u{202e}",
        "\0",
        "é",
        "\x0c",
        "$",
        "?",
        "!",
    ];
    (0..dice.roll(3_000)).map(|_| dice.of(PIECES)).collect()
}

/// Lines that are Python, and that make things larger and larger.
fn growing(dice: &mut Dice) -> String {
    const LINES: &[&str] = &[
        "x = (x, x)",
        "x = (x,)",
        "x = [x, x]",
        "x = {'a': x, 'b': x}",
        "x = zip(x, x)",
        "x = [y for y in x]",
        "x = [(y, z) for y in x for z in x]",
        "x = {y: x for y in x}",
        "x = x + x",
        "x = x * 3",
        "x = x[1:]",
        "x = x[0]",
        "x = str(x)",
        "x = 'a b ' * 9",
        "x = 'a b c d'.split()",
        "x = lambda y=x: x",
        "x = partial(x, x)",
        "x = x.a",
        "x = x.split()",
        "x = np.array(x)",
        "x = pd.concat([x, x])",
        "x = rows.merge(rows, on='a')",
        "x = rows['a'].to_list()",
        "x.append(x)",
        "x[x] = x",
        "x['k'] = x",
        "x.f = x",
        "x = set(x)",
        "x = f(x)",
        "x = A(x)",
        "x = Pipeline([('a', x)])",
        "n = n * n + len(x)",
        "n = min(n, len(x)) - max(n, 3)",
        "n += len(x)",
        "x = range(n)",
        "x = np.zeros((n, n))",
        "x = x @ x",
        "def f(y): return (y, x)",
        "def f(y): return f(y[1:]) + f(y[:1])",
        "for x in x:",
        "for y in x:",
        "for n in range(n):",
        "for n in range(len(x)):",
        "while n < len(x):",
        "if n:",
        "if x in y:",
        "with open(x) as x:",
        "try:",
        "else:",
        "except ValueError:",
        "class A:",
        "match x:",
        "case (x, y):",
    ];
    let mut code = "import numpy as np, pandas as pd\nfrom functools import partial\n\
        from sklearn.pipeline import Pipeline\ndef f(y): return y\nclass A:\n    pass\n\
        def run(rows):\n    x = y = rows['a'].to_list()\n    n = len(x)\n"
        .to_owned();
    let mut depth = 1;
    let few: Vec<&str> = (0..=dice.roll(8)).map(|_| dice.of(LINES)).collect();
    for _ in 0..[20, 200, 2_000, 20_000][dice.roll(4)] {
        let line = dice.of(&few);
        code += &"    ".repeat(depth);
        code += line;
        code.push('\n');
        if line.ends_with(':') {
            depth += 1;
            if depth > 90 || dice.roll(3) > 0 {
                code += &"    ".repeat(depth);
                code += "n = n\n";
                depth = 1 + dice.roll(depth);
            }
        } else if dice.roll(9) == 0 {
            depth = 1 + dice.roll(depth);
        }
        if code.len() > 500_000 {
            break;
        }
    }
    code + "    return x\n"
}

/// A real program with some of it cut out, doubled or moved.
fn broken(dice: &mut Dice, programs: &str) -> String {
    let all: Vec<&str> = programs.split("### ").skip(1).collect();
    let one = all[dice.roll(all.len())];
    let mut code = one.split_once('\n').map_or("", |(_, code)| code).to_owned();
    for _ in 0..=dice.roll(4) {
        let mut places = [dice.roll(code.len() + 1), dice.roll(code.len() + 1)];
        places.sort_unstable();
        let [from, to] = places;
        let part = match (code.get(..from), code.get(from..to), code.get(to..)) {
            (Some(before), Some(part), Some(after)) => match dice.roll(3) {
                0 => format!("{before}{after}"),
                1 => format!("{before}{part}{part}{after}"),
                _ => format!("{after}{part}{before}"),
            },
            _ => continue,
        };
        code = part;
    }
    code
}

/// In the development build each level of a tree takes the most room, so this is where a
/// stack would be full first.
#[test]
fn files_made_at_random_do_no_harm() {
    let times = std::env::var("TIMES").map_or(300, |times| times.parse().expect("a number"));
    let mut dice = Dice(0x9E37_79B9_7F4A_7C15);
    let mut read_well = 0;
    for turn in 0..times {
        let code = match turn % 4 {
            0 => format!("def run(rows):\n    x = rows\n{}", nested(&mut dice)),
            1 => soup(&mut dice),
            2 => growing(&mut dice),
            _ => broken(&mut dice, include_str!("programs.txt")),
        };
        if std::env::var_os("TIMES").is_some() {
            std::fs::write(std::env::temp_dir().join("strange.py"), &code).expect("written");
        }
        let about = || about(code.as_bytes(), vec![("rows".to_owned(), Takes::Table)]);
        let told = read(about());
        read_well += usize::from(told.is_ok());
        if turn % 10 == 0 {
            assert_eq!(growth(&told), growth(&read(about())));
        }
    }
    // Otherwise this only tests what is refused at once.
    assert!(read_well > times / 20, "{read_well} of {times}");
}

/// A project can have a thousand steps, and `preflight` still has to end soon.
#[test]
fn all_steps_together_have_a_limit() {
    let code = "def run(rows):\n    x = rows\n".to_owned() + &"    y = 1\n".repeat(20_000);
    let read = |left: &mut usize| {
        let inputs = vec![("rows".to_owned(), Takes::Table)];
        super::read(about(code.as_bytes(), inputs), left)
    };
    let mut left = 100_000;
    assert!(read(&mut left).is_ok());
    let first = 100_000 - left;
    assert!(first > 40_000, "{first}");
    assert_eq!(
        read(&mut left).err().map(|untold| untold.why),
        Some(Why::TooMuch)
    );
    assert_eq!(left, 0);
    assert_eq!(
        read(&mut left).err().map(|untold| untold.why),
        Some(Why::TooMuch)
    );
}

/// Each of these makes a list twice as long, or keeps a longer one, with every line. So a
/// short file could fill the memory.
#[test]
fn lists_that_grow_with_each_line_have_a_limit() {
    let lazy = "import polars as pl\ndef run(rows: pl.LazyFrame):\n    x = rows.sort('a')\n";
    let texts = "import pandas as pd\ndef run(rows: pd.DataFrame):\n    \
                 x = rows.assign(w=rows['a'].str.split(' '))\n";
    let more = |line: &dyn Fn(usize) -> String, times: usize| -> String {
        (0..times)
            .map(|turn| format!("    {}\n", line(turn)))
            .collect()
    };
    let twice = |line: &str| more(&|_| line.to_owned(), 19);
    let cases = [
        (
            "namedtuple",
            "from collections import namedtuple\nP = namedtuple('P', 'a b')\n\
             def run(rows):\n    x = (1, 2)\n"
                .to_owned()
                + &twice("x = P(*x, *x)"),
        ),
        (
            "own function",
            "def two(*all):\n    return all\ndef run(rows):\n    x = (1, 2)\n".to_owned()
                + &twice("x = two(*x, *x)"),
        ),
        ("concat", lazy.to_owned() + &twice("x = pl.concat((x, x))")),
        (
            "merge",
            texts.to_owned() + &twice("x = pd.merge_asof(x, x, on='n')"),
        ),
        (
            "kept tables",
            lazy.to_owned() + &more(&|turn| format!("x{turn} = x = x.sort('a')"), 1_000),
        ),
        (
            "kept columns",
            texts.to_owned()
                + &more(
                    &|turn| format!("x{turn} = x = x.assign(c{turn}=x['a'].str.split(' '))"),
                    1_000,
                ),
        ),
    ];
    for (name, code) in cases {
        let code = code + "    return x\n";
        let told = read(about(
            code.as_bytes(),
            vec![("rows".to_owned(), Takes::Table)],
        ));
        let why = told.err().map(|untold| untold.why);
        assert_eq!(why, Some(Why::TooMuch), "{name}");
    }
    // Both ways of an `if` keep the same lists once.
    let branches = texts.to_owned()
        + &twice("if rows['n'].sum() > 5:\n        x = x.sort_values('a')")
        + "    return x\n";
    let told = read(about(
        branches.as_bytes(),
        vec![("rows".to_owned(), Takes::Table)],
    ));
    assert!(told.is_ok(), "{:?}", told.err());
}
