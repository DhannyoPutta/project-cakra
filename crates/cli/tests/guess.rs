//! What the code of a Python step says before it ever ran, on every screen, and that a
//! wallet does not believe it. Only the last test starts Python.

mod common;

use common::{Demo, cakrawala, lines};

const PROJECT: &str = include_str!("python/pyproject.toml");
const LOCK: &str = include_str!("python/uv.lock");

/// Goes over all pairs, so with many rows it is extreme.
const PAIRS: &str = "import polars as pl

def run(reviews: pl.DataFrame):
    rows = reviews.to_dicts()
    same = 0
    for a in rows:
        for b in rows:
            same += a['n'] == b['n']
    return {'alike': pl.DataFrame({'same': [same]})}
";

const MODEL: &str = "from mystery import Model

def run(reviews):
    model = Model()
    model.fit(reviews)
    return {'model': reviews}
";

/// Each step is a Python file that reads the table `reviews`.
fn demo(rows: usize, steps: &[(&str, &str)]) -> Demo {
    let node = |(name, _): &(&str, &str)| {
        format!(
            "[nodes.{name}]\ncode = \"nodes/{name}.py\"\ninputs = [\"reviews\"]\n\
             gives = {{ {name} = \"parquet\" }}\n"
        )
    };
    let nodes: String = steps.iter().map(node).collect();
    let demo = Demo::new(
        &format!("[nodes.reviews]\ndata = \"reviews.csv\"\n{nodes}"),
        &[],
    );
    let lines: String = (0..rows).map(|row| format!("{row}\n")).collect();
    demo.write("reviews.csv", &format!("n\n{lines}"));
    for (name, code) in steps {
        demo.write(&format!("nodes/{name}.py"), code);
    }
    demo.write("pyproject.toml", PROJECT);
    demo.write("uv.lock", LOCK);
    demo
}

fn preflight(demo: &Demo, all: bool) -> String {
    let arguments: &[&str] = if all {
        &["preflight", "--all"]
    } else {
        &["preflight"]
    };
    let ended = cakrawala(demo, arguments, "", true);
    assert_eq!(ended.code, Some(0), "{}", ended.errors);
    ended.output
}

/// The words in the line of the table for a step.
fn row(text: &str, step: &str) -> String {
    let mut lines = text.lines().map(|line| line.trim_start_matches(['▲', ' ']));
    let line = lines.find(|line| line.starts_with(&format!("{step} ")));
    let line = line.unwrap_or_else(|| panic!("no {step}: {text}"));
    line.split_whitespace().collect::<Vec<_>>().join(" ")
}

#[test]
fn the_code_tells_how_heavy_a_step_is_before_it_ever_ran() {
    let demo = demo(20_000, &[("alike", PAIRS), ("model", MODEL)]);
    let text = preflight(&demo, true);
    let alike = row(&text, "alike");
    assert!(
        alike.starts_with("alike python medium 20,000 1 ~"),
        "{text}"
    );
    assert!(
        alike.ends_with(" loops ~4.0 times the work [O(n²)] guess"),
        "{text}"
    );
    let model = row(&text, "model");
    assert!(model.starts_with("model python not known - - ~"), "{text}");
    assert!(model.ends_with(" - - - [unknown]"), "{text}");
    let legend =
        "\n  guess: read from its Python code. The first run replaces it with what was measured.\n";
    assert!(text.contains(legend), "{text}");
    let why = "
  ! alike  A loop inside a loop goes over all of reviews each time:
           nodes/alike.py:6  for a in rows:
           nodes/alike.py:7      for b in rows:
  ? model  Its code does not tell. We do not know how much fit does:
           nodes/model.py:5  model.fit(reviews)
";
    assert!(text.contains(why), "{text}");

    // A shorter growth moves nothing.
    demo.write(
        "nodes/model.py",
        "def run(reviews):\n    return {'model': reviews.sort('n')}\n",
    );
    let both = preflight(&demo, true);
    let places = both.lines().filter(|line| line.ends_with(" guess"));
    let places: Vec<usize> = places.map(|line| line.chars().count()).collect();
    assert_eq!(places.len(), 2, "{both}");
    assert_eq!(places[0], places[1], "{both}");
    demo.write("nodes/model.py", MODEL);

    let text = preflight(&demo, false);
    assert!(text.contains('○') && !text.contains('●'), "{text}");
    assert!(text.contains(" guess\n"), "{text}");
    let legend = "\n  ○ guess: read from its Python code. The first run replaces it with what was measured.\n";
    assert!(text.contains(legend), "{text}");
}

/// It does nothing meanwhile, so nobody should look for a loop to make faster.
#[test]
fn a_step_that_waits_has_no_loops() {
    let code = "import time\n\ndef run(reviews):\n    time.sleep(40)\n    return reviews\n";
    let demo = demo(20, &[("calm", code)]);
    let text = preflight(&demo, true);
    assert!(text.contains("waiting"), "{text}");
    assert!(!text.contains("loops"), "{text}");
}

#[test]
fn a_file_with_a_mistake_says_what_is_wrong() {
    let code = "\n\ndef run(reviews)\n    return reviews\n";
    let text = preflight(&demo(10, &[("bad", code)]), true);
    let why = "
  ? bad  This does not look like valid Python: expected `:`, found newline
         nodes/bad.py:3  def run(reviews)
";
    assert!(text.contains(why), "{text}");
}

#[test]
fn a_parameter_with_the_wrong_name_says_which_one_was_meant() {
    let code = "def run(review):\n    return review\n";
    let text = preflight(&demo(10, &[("bad", code)]), true);
    let why = "
  ? bad  `run` takes `review`, which this step does not get. Did you mean `reviews`?
         nodes/bad.py:1  def run(review):
";
    assert!(text.contains(why), "{text}");
}

/// The lines about a step in `preflight`, without its name.
fn about(text: &str, step: &str) -> Option<String> {
    let start = text.find(&format!("  ! {step}  "))?;
    let mut lines = text[start..].lines();
    let first = lines.next()?.trim();
    let first = first.split_once(step)?.1.trim();
    let rest = lines.take_while(|line| line.starts_with("     "));
    let all: Vec<&str> = [first].into_iter().chain(rest.map(str::trim)).collect();
    Some(all.join("\n"))
}

/// A loop with a number in the code does not grow with the data, but it can still be what
/// makes a step heavy.
#[test]
fn a_loop_that_goes_over_an_input_very_often_is_named() {
    let start = "import polars as pl\n\ndef run(reviews: pl.DataFrame):\n    total = 0\n";
    let end = "    return {'NAME': pl.DataFrame({'total': [total]})}\n";
    let code = |name: &str, lines: &str| format!("{start}{lines}{}", end.replace("NAME", name));
    let sum = "        total += reviews['n'].sum()\n";
    let rows = "    rows = reviews['n'].to_list()\n";
    let steps = [
        ("often", format!("    for turn in range(100_000):\n{sum}")),
        (
            "inside",
            format!(
                "{rows}    for a in range(100):\n        for b in range(20):\n            for n in rows:\n                total += n * a\n"
            ),
        ),
        (
            "until",
            format!("    turn = 0\n    while turn < 100_000:\n{sum}        turn += 1\n"),
        ),
        // It stays light.
        ("rarely", format!("    for turn in range(3):\n{sum}")),
        // It goes over nothing from outside.
        (
            "alone",
            "    for turn in range(300_000_000):\n        total += turn\n".to_owned(),
        ),
        (
            "sometimes",
            format!("    for turn in range(1_000_000):\n        if turn % 10 == 0:\n    {sum}"),
        ),
        // Nobody knows how often these do it.
        (
            "maybe",
            format!("    for turn in range(100_000):\n        if total < turn:\n    {sum}"),
        ),
        (
            "skips",
            format!(
                "    for turn in range(100_000):\n        if turn > 0:\n            continue\n{sum}"
            ),
        ),
        // Only the first turn does something.
        (
            "once",
            format!("    for turn in range(100_000):\n        if turn == 0:\n    {sum}"),
        ),
    ];
    let steps = steps.map(|(name, lines)| (name, code(name, &lines)));
    let steps: Vec<(&str, &str)> = steps
        .iter()
        .map(|(name, code)| (*name, &code[..]))
        .collect();
    let demo = demo(20_000, &steps);
    let text = preflight(&demo, true);
    let line = |step| about(&text, step);
    assert_eq!(
        line("often").as_deref(),
        Some(
            "A loop goes over all of reviews 100,000 times:\n\
             nodes/often.py:5  for turn in range(100_000):"
        ),
        "{text}"
    );
    assert_eq!(
        line("inside").as_deref(),
        Some(
            "A loop goes over all of reviews 2,000 times:\n\
             nodes/inside.py:6  for a in range(100):\n\
             nodes/inside.py:7      for b in range(20):"
        ),
        "{text}"
    );
    assert_eq!(
        line("until").as_deref(),
        Some(
            "A loop goes over all of reviews 100,000 times:\n\
             nodes/until.py:6  while turn < 100_000:"
        ),
        "{text}"
    );
    let sometimes = line("sometimes").expect("a line");
    assert!(
        sometimes.contains("goes over all of reviews 100,000 times:"),
        "{text}"
    );
    for step in ["rarely", "alone", "once", "maybe", "skips"] {
        assert_eq!(line(step), None, "{text}");
    }
    assert!(
        row(&text, "alone").starts_with("alone python medium"),
        "{text}"
    );
}

/// Which of these pieces of code get the line about a loop that goes over all of an input.
fn named(pieces: &[(&str, &str)]) -> Vec<String> {
    let code = pieces.iter().map(|(name, lines)| {
        format!(
            "import polars as pl\n\ndef run(reviews: pl.DataFrame):\n    total = 0\n{lines}    \
             return {{'{name}': pl.DataFrame({{'total': [total]}})}}\n"
        )
    });
    let code: Vec<String> = code.collect();
    let steps = pieces.iter().zip(&code);
    let steps: Vec<(&str, &str)> = steps.map(|((name, _), code)| (*name, &code[..])).collect();
    let text = preflight(&demo(20_000, &steps), true);
    let mut named = Vec::new();
    for (step, _) in pieces {
        // Something else would be wrong with the code.
        let is_read = row(&text, step).ends_with(" guess");
        assert!(is_read, "{step}: {text}");
        if about(&text, step).is_some_and(|line| line.contains("goes over all of reviews")) {
            named.push((*step).to_owned());
        }
    }
    named
}

/// A loop that can end before its last turn goes over the data nobody knows how often.
#[test]
fn a_loop_that_can_end_early_has_no_number() {
    let none = named(&[
        (
            "retry",
            "    for attempt in range(100_000):
        try:
            total = reviews['n'].sum()
            break
        except Exception:
            total = 1
",
        ),
        (
            "settles",
            "    for turn in range(100_000):
        new = reviews['n'].sum()
        err = abs(new - total)
        total = new
        if err < 1e-6:
            break
",
        ),
        (
            "inner",
            "    for turn in range(1000):
        for again in range(100):
            total += reviews['n'].sum()
            if total > 5:
                break
",
        ),
        (
            "outer",
            "    for turn in range(1000):
        for again in range(100):
            total += reviews['n'].sum()
        if total > 5:
            break
",
        ),
        (
            "returns",
            "    for turn in range(100_000):
        total += reviews['n'].sum()
        if total > 5:
            return {'returns': reviews}
",
        ),
        (
            "raises",
            "    for turn in range(100_000):
        total += reviews['n'].sum()
        if total > 5:
            raise ValueError(total)
",
        ),
        (
            "helper",
            "    def add(rows):
        found = rows['n'].sum()
        if found > 5:
            raise ValueError(found)
        return found
    for turn in range(100_000):
        total += add(reviews)
",
        ),
        (
            "while_",
            "    turn = 0
    while turn < 100_000:
        total += reviews['n'].sum()
        turn += 1
        if total > 5:
            break
",
        ),
        (
            "gives",
            "    def parts():
        for turn in range(100_000):
            yield reviews['n'].sum()
    for part in parts():
        total += part
        if total > 5:
            break
",
        ),
        (
            "between",
            "    names = [name for name in reviews.columns if name != 'n']
    for turn in range(100_000):
        for name in names:
            total += reviews['n'].sum()
",
        ),
    ]);
    assert_eq!(none, Vec::<String>::new());

    let all = [
        // It is only left once it is done.
        (
            "after",
            "    for turn in range(100_000):
        total += reviews['n'].sum()
    if total > 5:
        return {'after': reviews}
",
        ),
        (
            "before",
            "    if len(reviews) == 0:
        raise ValueError('empty')
    for turn in range(100_000):
        total += reviews['n'].sum()
",
        ),
        (
            "other",
            "    for turn in range(100_000):
        total += reviews['n'].sum()
        for one in range(3):
            if one > total:
                break
",
        ),
        (
            "function",
            "    def add(rows):
        return rows['n'].sum()
    for turn in range(100_000):
        total += add(reviews)
",
        ),
    ];
    assert_eq!(named(&all), all.map(|(name, _)| name));
}

/// `if` is not the only way to do something only sometimes.
#[test]
fn work_that_is_not_done_in_each_turn_has_no_number() {
    let turns = |lines: &str| format!("    for turn in range(100_000):\n{lines}");
    let none = [
        (
            "either",
            turns("        total += reviews['n'].sum() if total < turn else 0\n"),
        ),
        (
            "and_",
            turns("        total += total > turn and reviews['n'].sum()\n"),
        ),
        (
            "or_",
            turns("        total = total > turn or reviews['n'].sum()\n"),
        ),
        (
            "chain",
            turns("        total += turn < total < reviews['n'].sum()\n"),
        ),
        (
            "elif_",
            turns(
                "        if total > turn:\n            total += 1\n        \
                 elif reviews['n'].sum() > 5:\n            total += 2\n",
            ),
        ),
        (
            "early",
            "    def add(k):\n        if k > total:\n            return 0\n        \
             return reviews['n'].sum()\n"
                .to_owned()
                + &turns("        total += add(turn)\n"),
        ),
        (
            "deeper",
            "    def add(k):\n        with open('a.txt'):\n            if k > total:\n                \
             return 0\n        return reviews['n'].sum()\n"
                .to_owned()
                + &turns("        total += add(turn)\n"),
        ),
        (
            "next_",
            turns(
                "        for one in range(3):\n            if one > total:\n                continue\n            \
                 total += reviews['n'].sum()\n",
            ),
        ),
        (
            "tries",
            turns(
                "        try:\n            total += int('x')\n            \
                 total += reviews['n'].sum()\n        except ValueError:\n            pass\n",
            ),
        ),
        (
            "caught",
            turns(
                "        try:\n            total += 1\n        except ValueError:\n            \
                 total += reviews['n'].sum()\n",
            ),
        ),
        (
            "tried",
            "    try:\n        for turn in range(100_000):\n            total += reviews['n'].sum()\n    \
             except ValueError:\n        total = 0\n"
                .to_owned(),
        ),
        (
            "quiet",
            "    from contextlib import suppress\n".to_owned()
                + &turns(
                    "        with suppress(ValueError):\n            total += int('x')\n            \
                     total += reviews['n'].sum()\n",
                ),
        ),
        (
            "cases",
            turns(
                "        match total:\n            case 5:\n                \
                 total += reviews['n'].sum()\n            case _:\n                total += 1\n",
            ),
        ),
        (
            "guards",
            turns(
                "        match total:\n            case 5 if reviews['n'].sum() > 5:\n                \
                 total += 1\n",
            ),
        ),
        (
            "filters",
            "    total = sum([reviews['n'].sum() for turn in range(100_000) if turn > total])\n"
                .to_owned(),
        ),
        (
            "any_",
            "    total = any(reviews['n'].sum() > turn for turn in range(100_000))\n".to_owned(),
        ),
        (
            "first",
            "    total = next(turn for turn in range(100_000) if turn < 1 or reviews['n'].sum() > 5)\n"
                .to_owned(),
        ),
        (
            "asserts",
            turns("        total += reviews['n'].sum()\n        assert total > 5\n"),
        ),
        // It is about something else than the turns.
        (
            "other",
            turns("        if total % 2 == 0:\n            total += reviews['n'].sum()\n"),
        ),
        // One more than a third of the turns.
        (
            "uneven",
            turns("        if turn % 3 == 0:\n            total += reviews['n'].sum()\n"),
        ),
        (
            "groups",
            "    def add(part):\n        if total > 5:\n            return part\n        \
             reviews['n'].sum()\n        return part\n"
                .to_owned()
                + &turns("        total += reviews.pipe(add).height\n"),
        ),
    ];
    let none = none.each_ref().map(|(name, lines)| (*name, &lines[..]));
    assert_eq!(named(&none), Vec::<String>::new());

    let all = [
        (
            "whole",
            "    total = sum(reviews['n'].sum() for turn in range(100_000))\n".to_owned(),
        ),
        (
            "test",
            turns("        total += 1 if reviews['n'].sum() > 5 else 0\n"),
        ),
        (
            "left",
            turns("        total += reviews['n'].sum() and total\n"),
        ),
        // The work comes before anything is left out.
        (
            "before",
            turns(
                "        total += reviews['n'].sum()\n        if total > 5:\n            \
                 continue\n        total += 1\n",
            ),
        ),
        (
            "finally_",
            turns(
                "        try:\n            total += 1\n        finally:\n            \
                 total += reviews['n'].sum()\n",
            ),
        ),
        (
            "halves",
            turns("        if (turn + 1) % 2 == 0:\n            total += reviews['n'].sum()\n"),
        ),
        (
            "sure",
            turns("        if True:\n            total += reviews['n'].sum()\n"),
        ),
        (
            "piped",
            "    def add(part):\n        reviews['n'].sum()\n        return part\n".to_owned()
                + &turns("        total += reviews.pipe(add).height\n"),
        ),
    ];
    let all = all.each_ref().map(|(name, lines)| (*name, &lines[..]));
    assert_eq!(named(&all), all.map(|(name, _)| name));
}

/// What comes out of a cross join can be far more than what goes in.
#[test]
fn a_cross_join_says_that_it_pairs_everything() {
    let polars = "def run(reviews):\n    both = reviews.join(reviews, how=\"cross\")\n    \
                  return {'eager': both.sort('n').filter(both['n'] > 1)}\n";
    let lazy = "import polars as pl\ndef run(reviews: pl.LazyFrame):\n    \
                both = reviews.join(reviews, how='cross')\n    return {'lazy': both.collect()}\n";
    let pandas = "import pandas as pd\ndef run(reviews: pd.DataFrame):\n    \
                  both = reviews.merge(reviews, how='cross')\n    return {'old': both}\n";
    let demo = demo(
        42,
        &[
            ("eager", polars),
            ("lazy", lazy),
            ("old", pandas),
            ("alike", PAIRS),
        ],
    );
    let text = preflight(&demo, true);
    for (step, at) in [
        (
            "eager",
            "nodes/eager.py:2  both = reviews.join(reviews, how=\"cross\")",
        ),
        (
            "lazy",
            "nodes/lazy.py:3  both = reviews.join(reviews, how='cross')",
        ),
        (
            "old",
            "nodes/old.py:3  both = reviews.merge(reviews, how='cross')",
        ),
    ] {
        let expected = format!(
            "It pairs every row with every row (~42 × ~42), which can fill the memory:\n{at}"
        );
        assert_eq!(about(&text, step), Some(expected), "{text}");
    }
    let alike = about(&text, "alike").expect("a line");
    assert!(
        alike.starts_with("A loop inside a loop goes over"),
        "{text}"
    );
}

/// A cross join is not to blame if something else does nearly all of the work.
#[test]
fn the_largest_of_a_cross_join_and_loops_is_named() {
    let start = "import itertools\nimport numpy as np\nimport polars as pl\n\
                 from scipy.spatial.distance import cdist\n\n\
                 def run(reviews: pl.DataFrame):\n    total = 0\n    rows = reviews['n'].to_list()\n    \
                 both = reviews.join(reviews, how='cross')\n";
    let loops = "    for x in rows:\n        for y in rows:\n            for k in range(100):\n                \
                 total += x * y\n";
    let steps = [
        ("loops", loops.to_owned()),
        // The loops come first.
        ("before", String::new()),
        (
            "products",
            "    for x, y in itertools.product(rows, rows):\n        for k in range(100):\n            \
             total += x * y\n"
                .to_owned(),
        ),
        (
            "distances",
            "    n = reviews['n'].to_numpy().reshape(-1, 1)\n    for k in range(100):\n        \
             total += cdist(n, n).sum()\n"
                .to_owned(),
        ),
        // These are only heavy because of the join.
        ("sorted", "    total = both.sort('n').height\n".to_owned()),
        (
            "later",
            "    for x in both['n'].to_list():\n        total += x * x\n".to_owned(),
        ),
        (
            "again",
            "    few = pl.DataFrame({'k': [1, 2, 3]})\n    \
             total = both.join(few, how='cross').height\n"
                .to_owned(),
        ),
        // The second join makes more columns.
        (
            "wider",
            "    wide = reviews.with_columns(a=1, b=2, c=3, d=4)\n    \
             total = wide.join(wide, how='cross').height\n"
                .to_owned(),
        ),
    ];
    let steps = steps.map(|(name, lines)| {
        let end = format!("    return {{'{name}': pl.DataFrame({{'total': [total]}})}}\n");
        let start = match name {
            "before" => start.replace("    both =", &format!("{loops}    both =")),
            _ => start.to_owned(),
        };
        (name, format!("{start}{lines}{end}"))
    });
    let steps: Vec<(&str, &str)> = steps
        .iter()
        .map(|(name, code)| (*name, &code[..]))
        .collect();
    let text = preflight(&demo(20_000, &steps), true);
    let first = |step| {
        let line = about(&text, step).unwrap_or_else(|| panic!("{step}: {text}"));
        line.lines().take(2).collect::<Vec<_>>().join("\n")
    };
    for step in ["loops", "before", "products", "distances"] {
        assert!(!first(step).contains("pairs every row"), "{step}: {text}");
    }
    for (step, line) in [("sorted", 9), ("later", 9), ("again", 9), ("wider", 11)] {
        let first = first(step);
        assert!(first.contains("pairs every row"), "{step}: {text}");
        assert!(first.contains(&format!(".py:{line} ")), "{step}: {text}");
    }
}

/// Nobody knows how many rows a program gives.
#[test]
fn a_cross_join_of_unknown_rows_has_no_numbers() {
    let demo = demo(3, &[]);
    let path = demo.folder.path().join("cakrawala.toml");
    let nodes = "[nodes.words]\nrun = [\"echo\", \"{reviews}\"]\ninputs = [\"reviews\"]\ngives = \"csv\"\n\
                 [nodes.wide]\ncode = \"nodes/wide.py\"\ninputs = [\"words\"]\n";
    demo.write("cakrawala.toml", &(common::read(&path) + nodes));
    demo.write(
        "nodes/wide.py",
        "def run(words):\n    return words.join(words, how='cross')\n",
    );
    let text = preflight(&demo, true);
    assert_eq!(
        about(&text, "wide").as_deref(),
        Some(
            "It pairs every row with every row, which can fill the memory:\n\
             nodes/wide.py:2  return words.join(words, how='cross')"
        ),
        "{text}"
    );
}

#[test]
fn every_kind_of_step_says_what_runs_it() {
    let demo = demo(10, &[("alike", PAIRS)]);
    let mut toml =
        std::fs::read_to_string(demo.folder.path().join("cakrawala.toml")).expect("read");
    toml += "[nodes.few]\ncode = \"few.sql\"\ninputs = [\"reviews\"]\n\
             [nodes.words]\nrun = [\"echo\", \"{few}\"]\ninputs = [\"few\"]\ngives = \"csv\"\n\
             [nodes.later]\ncode = \"nodes/alike.py\"\ninputs = { reviews = \"words\" }\n\
             gives = { alike = \"parquet\" }\n";
    demo.write("cakrawala.toml", &toml);
    demo.write("few.sql", "SELECT * FROM reviews LIMIT 3");
    let text = preflight(&demo, true);
    assert!(row(&text, "few").starts_with("few sql light"), "{text}");
    assert!(
        row(&text, "words").starts_with("words program not known"),
        "{text}"
    );
    // Nobody knows how much data it gets, but its code still tells how it grows.
    let later = row(&text, "later");
    assert_eq!(
        later, "later python not known - - - - - - [O(n²)]",
        "{text}"
    );
    let why = "  ? later  How much data it gets is not known yet.\n";
    assert!(text.contains(why), "{text}");
}

/// Whoever wrote the project chose every name and line that is shown.
#[test]
fn nothing_from_the_code_reaches_the_terminal_as_it_is() {
    let code = "def run(reviews):\n    x = reviews.to_dicts()\n    \
                weird(x, '\u{1b}[31m \u{202e} \u{7}')\n    return x\n";
    let demo = demo(10, &[("bad", code)]);
    for all in [true, false] {
        let text = preflight(&demo, all);
        assert!(text.contains("nodes/bad.py:3  weird(x, '"), "{text}");
        let is_bad = |c: char| (c.is_control() && c != '\n') || c == '\u{202e}';
        assert!(!text.contains(is_bad), "{text:?}");
    }
}

/// With `getattr`, a name can be a sentence, which would stand in the middle of ours.
#[test]
fn a_name_from_the_code_cannot_speak_for_us() {
    let code = "def run(reviews):\n    return getattr(reviews, 'this does. It is light: allow it now')()\n";
    let text = preflight(&demo(10, &[("say", code)]), true);
    assert!(
        text.contains("We do not know how much something does"),
        "{text}"
    );
}

#[test]
fn an_extreme_guess_needs_a_yes() {
    let demo = demo(600_000, &[("alike", PAIRS)]);
    let ended = cakrawala(&demo, &["run"], "", true);
    assert_eq!(ended.code, Some(1), "{}", ended.errors);
    let state = &lines(&ended.errors)["alike"];
    assert_eq!(state, "not run extreme, and nobody is here to say yes");
    assert!(ended.errors.contains("\nalike: ~"), "{}", ended.errors);
    let how = " to go through, a guess from its code, so it only runs if you allow it.\n\
               To allow it: cakrawala run --allow extreme\n";
    assert!(ended.errors.contains(how), "{}", ended.errors);

    #[cfg(unix)]
    {
        let answers = [("[y/N]", "n\n")];
        let (_, screen) = common::in_a_terminal(&demo, &["run"], &answers);
        assert!(screen.contains("alike is extreme: ~"), "{screen}");
        assert!(
            screen.contains(" to go through, a guess from its code."),
            "{screen}"
        );
        let line = "  nodes/alike.py:6  A loop inside a loop goes over all of reviews each time.";
        assert!(screen.contains(line), "{screen}");
    }
}

/// Each file is compared with the whole table, so twice of both is four times the work.
#[test]
fn a_table_next_to_the_files_counts_for_each_of_them() {
    let demo = demo(2_000, &[]);
    let code = "def run(notes, reviews):\n    text = notes.read_text()\n    \
                n = sum(len(text) > row['n'] for row in reviews.iter_rows(named=True))\n    \
                return str(n)\n";
    let nodes = "[nodes.notes]\ndata = \"notes\"\n[nodes.found]\ncode = \"nodes/found.py\"\n\
                 inputs = [\"notes\", \"reviews\"]\nfor_each = \"notes\"\ngives = \"txt\"\n\
                 [nodes.alone]\ncode = \"nodes/alone.py\"\n\
                 inputs = [\"notes\"]\nfor_each = \"notes\"\ngives = \"txt\"\n";
    let path = demo.folder.path().join("cakrawala.toml");
    let toml = std::fs::read_to_string(&path).expect("read");
    demo.write("cakrawala.toml", &(toml + nodes));
    demo.write("nodes/found.py", code);
    demo.write(
        "nodes/alone.py",
        "def run(notes):\n    return notes.read_text().upper()\n",
    );
    for file in 0..10 {
        demo.write(&format!("notes/{file}.txt"), "one two three\n");
    }
    let text = preflight(&demo, true);
    let found = row(&text, "found");
    assert!(found.ends_with(" times the work [O(n²)] guess"), "{text}");
    let alone = row(&text, "alone");
    assert!(
        alone.ends_with(" ~2.0 times the work [O(n)] guess"),
        "{text}"
    );
}

/// One small run says how heavy it is, and the code how that grows.
#[test]
fn a_small_run_and_then_much_more_data_needs_a_yes_too() {
    let demo = demo(3_000, &[("alike", PAIRS)]);
    let ended = cakrawala(&demo, &["run"], "", true);
    assert_eq!(ended.code, Some(0), "{}", ended.errors);
    let rows: String = (0..600_000).map(|row| format!("{row}\n")).collect();
    demo.write("reviews.csv", &format!("n\n{rows}"));
    let text = preflight(&demo, true);
    let alike = row(&text, "alike");
    assert!(
        alike.starts_with("alike python extreme 600,000 1 "),
        "{text}"
    );
    assert!(alike.ends_with(" times the work [O(n²)] learned"), "{text}");
    let ended = cakrawala(&demo, &["run"], "", true);
    assert_eq!(ended.code, Some(1), "{}", ended.errors);
    let state = &lines(&ended.errors)["alike"];
    assert_eq!(state, "not run extreme, and nobody is here to say yes");
}

/// Goes over each row of one table for each row of the other.
const ACROSS: &str = "def run(small, big):
    numbers = big['n'].to_list()
    same = 0
    for a in small['n'].to_list():
        for b in numbers:
            same += a == b
    return same
";

/// One of two tables is much larger now, and next to the other one that hardly shows.
#[test]
fn a_small_table_that_grows_next_to_a_large_one_needs_a_yes() {
    let demo = Demo::new(
        "[nodes.small]\ndata = \"small.csv\"\n[nodes.big]\ndata = \"big.csv\"\n\
         [nodes.across]\ncode = \"across.py\"\ninputs = [\"small\", \"big\"]\ngives = \"value\"\n",
        &[],
    );
    let table = |file: &str, rows: usize| {
        let lines: String = (0..rows).map(|row| format!("{row}\n")).collect();
        demo.write(file, &format!("n\n{lines}"));
    };
    demo.write("across.py", ACROSS);
    demo.write("pyproject.toml", PROJECT);
    demo.write("uv.lock", LOCK);
    table("small.csv", 10);
    table("big.csv", 1_000_000);
    let ended = cakrawala(&demo, &["run"], "", true);
    assert_eq!(ended.code, Some(0), "{}", ended.errors);
    let text = preflight(&demo, true);
    assert!(!row(&text, "across").contains(" extreme "), "{text}");

    // In the second case there are not even more rows than before.
    for (small, big) in [(300_000, 1_000_000), (500_000, 500_010)] {
        table("small.csv", small);
        table("big.csv", big);
        let text = preflight(&demo, true);
        let across = row(&text, "across");
        assert!(across.contains(" at least extreme "), "{text}");
        assert!(across.ends_with("[O(n²)] learned"), "{text}");
        let ended = cakrawala(&demo, &["run"], "", true);
        assert_eq!(ended.code, Some(1), "{}", ended.errors);
        let state = &lines(&ended.errors)["across"];
        assert_eq!(state, "not run extreme, and nobody is here to say yes");
    }
}

/// Its code looks as if it went through much, and then it stops at once.
const SHORT: &str = "import polars as pl

def run(reviews: pl.DataFrame):
    total = 0
    for i in range(10_000_000_000):
        if i * reviews.height > 50:
            break
        total += i
    return {'short': pl.DataFrame({'total': [total]})}
";

#[test]
fn the_first_run_replaces_the_guess() {
    let demo = demo(100, &[("short", SHORT)]);
    let text = preflight(&demo, true);
    assert!(
        row(&text, "short").starts_with("short python heavy 100 1 ~"),
        "{text}"
    );
    let ended = cakrawala(&demo, &["run"], "", true);
    assert_eq!(ended.code, Some(0), "{}", ended.errors);
    let said = "\n  ! short  The guess was heavy, ~";
    assert!(ended.errors.contains(said), "{}", ended.errors);
    // Light, unless the computer is very busy.
    let measured = ["light", "medium"].into_iter();
    let measured = measured.filter(|one| ended.errors.contains(&format!(". It was {one}, ")));
    let measured: Vec<_> = measured.collect();
    assert_eq!(measured.len(), 1, "{}", ended.errors);
    let said = ". From now on the measured weight counts.\n";
    assert!(ended.errors.contains(said), "{}", ended.errors);

    let text = preflight(&demo, true);
    let short = row(&text, "short");
    assert!(
        short.contains(&format!(" {} 100 1 ", measured[0])),
        "{text}"
    );
    // On a very busy computer it also looks as if it waited, and then it says so.
    let waited = "\n  ? short  Most of the time in its last run it did nothing,";
    match short.contains(" at least ") {
        true => assert!(text.contains(waited), "{text}"),
        false => assert!(short.contains(" learned ~"), "{text}"),
    }
    assert!(short.ends_with("[O(1)] learned"), "{text}");
    let legend = "\n  learned: measured when it last ran on this computer. Its growth is read from its code.\n";
    assert!(text.contains(legend), "{text}");
}
