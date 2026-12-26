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
    assert!(short.contains(" learned ~"), "{text}");
    assert!(short.ends_with("[O(1)] learned"), "{text}");
    let legend = "\n  learned: measured when it last ran on this computer. Its growth is read from its code.\n";
    assert!(text.contains(legend), "{text}");
}
