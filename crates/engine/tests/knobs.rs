//! What a step says that it can be given, read from its code or its command line without
//! running it, and what changing one of them writes into the project file.

use std::fs;

use cakrawala_engine::edit::{Change, change};
use cakrawala_engine::knobs::{self, Knob, Takes};
use cakrawala_engine::project;
use serde_json::{Value, json};
use tempfile::TempDir;

struct Cafe(TempDir);

/// A project with one step `it` that has these lines, and these files.
fn cafe(step: &str, files: &[(&str, &str)]) -> Cafe {
    let folder = tempfile::tempdir().expect("folder");
    let manifest = format!(
        "[project]\nname = \"cafe\"\nformat = 1\n\n[nodes.sales]\ndata = \"sales.csv\"\n\n[nodes.it]\n{step}\n"
    );
    let all = [
        ("cakrawala.toml", &manifest[..]),
        ("sales.csv", "cups\n1\n"),
        ("pyproject.toml", "[project]\nname = \"p\"\n"),
        ("uv.lock", "version = 1\n"),
    ];
    for (file, text) in all.iter().chain(files) {
        fs::write(folder.path().join(file), text).expect("write");
    }
    Cafe(folder)
}

/// A Python step with this function.
fn python(run: &str, settings: &str) -> Cafe {
    let step = format!("code = \"it.py\"\ninputs = [\"sales\"]\n{settings}");
    cafe(&step, &[("it.py", run)])
}

impl Cafe {
    fn knobs(&self) -> Vec<Knob> {
        let project = project::load(self.0.path()).expect("valid");
        let node = project.nodes.iter().find(|node| node.name == "it");
        knobs::of(&project, node.expect("a step"))
    }

    /// Each as `name: what it takes = value (what the code says)`, with a `!` if it is set.
    fn shown(&self) -> Vec<String> {
        let shown = self.knobs().into_iter().map(|knob| {
            let takes = match &knob.takes {
                Takes::Whole => "whole".to_owned(),
                Takes::Number => "number".to_owned(),
                Takes::Switch => "switch".to_owned(),
                Takes::Text => "text".to_owned(),
                Takes::OneOf(all) => all.join("|"),
            };
            let or = |text: &Option<String>| text.clone().unwrap_or_else(|| "?".to_owned());
            let set = if knob.is_set { "!" } else { "" };
            let (value, usual) = (or(&knob.value), or(&knob.usual));
            format!("{}: {takes} = {value}{set} ({usual})", knob.name)
        });
        shown.collect()
    }

    fn turn(&self, name: &str, value: Option<&str>) -> Result<(), String> {
        let what = json!({ "do": "turn", "step": "it", "name": name, "value": value });
        self.change(what)
    }

    fn change(&self, what: Value) -> Result<(), String> {
        let what: Change = serde_json::from_value(what).expect("a change");
        change(self.0.path(), &what).map(drop)
    }

    /// The lines of the step in the project file, from this word on.
    fn line(&self, start: &str) -> Option<String> {
        let text = fs::read_to_string(self.0.path().join("cakrawala.toml")).expect("text");
        let mut lines = text.lines();
        lines
            .find(|line| line.starts_with(start))
            .map(str::to_owned)
    }

    /// Sets it, and gives the line that has it then.
    fn turned(&self, name: &str, value: &str, line: &str) -> String {
        self.turn(name, Some(value)).expect("turned");
        project::load(self.0.path()).expect("valid");
        self.line(line).expect("a line")
    }
}

const RUN: &str = "from typing import Literal

def run(
    sales: pl.DataFrame,
    days: int = 7,
    average: Literal[\"mean\", \"median\"] = \"mean\",
    round_to: float = 0.1,
    skip_holidays: bool = False,
):
    ...
";

#[test]
fn a_function_says_what_it_can_be_given() {
    let cafe = python(RUN, "");
    let all = [
        "days: whole = 7 (7)",
        "average: mean|median = mean (mean)",
        "round_to: number = 0.1 (0.1)",
        "skip_holidays: switch = false (false)",
    ];
    assert_eq!(cafe.shown(), all);
    let cafe = python(RUN, "settings = { days = 14, average = \"median\" }");
    let all = [
        "days: whole = 14! (7)",
        "average: mean|median = median! (mean)",
        "round_to: number = 0.1 (0.1)",
        "skip_holidays: switch = false (false)",
    ];
    assert_eq!(cafe.shown(), all);
}

#[test]
fn types_and_values_are_read_in_every_common_way() {
    for (parameter, expected) in [
        ("a=3", "a: whole = 3 (3)"),
        ("a=-3", "a: whole = -3 (-3)"),
        ("a=1_000", "a: whole = 1000 (1000)"),
        ("a=2.0", "a: number = 2.0 (2.0)"),
        ("a=1e-5", "a: number = 1e-5 (1e-5)"),
        ("a: float = 2", "a: number = 2 (2)"),
        ("a=True", "a: switch = true (true)"),
        ("a='x'", "a: text = x (x)"),
        ("a: str = ''", "a: text =  ()"),
        ("a: int | None = None", "a: whole = ? (?)"),
        ("a: Optional[float] = None", "a: number = ? (?)"),
        ("a: 'int' = 3", "a: whole = 3 (3)"),
        ("a: Annotated[int, 'days'] = 3", "a: whole = 3 (3)"),
        ("a: typing.Literal[1, 2] = 2", "a: 1|2 = 2 (2)"),
        ("a: Literal['x', None] = None", "a: x = ? (?)"),
        ("*, a: int = 3", "a: whole = 3 (3)"),
        // What the code works out is only known when it runs.
        ("a: int = DAYS", "a: whole = ? (?)"),
        // Without it, the step cannot run.
        ("a: int", "a: whole = ? (?)"),
    ] {
        let run = format!("def run(sales, {parameter}): ...\n");
        assert_eq!(python(&run, "").shown(), [expected], "{parameter}");
    }
}

#[test]
fn what_is_no_setting_is_left_out() {
    for parameter in [
        "a",
        "a=None",
        "a: Path",
        "a: list[int] = []",
        "a=(1, 2)",
        "a=datetime.now()",
        "*a",
        "**a",
    ] {
        let run = format!("def run(sales, {parameter}): ...\n");
        assert_eq!(python(&run, "").shown(), [""; 0], "{parameter}");
    }
    // A result that it writes itself.
    let run = "def run(sales, chart: str = 'x'): ...\n";
    let cafe = python(run, "gives = { chart = \"png\" }");
    assert_eq!(cafe.shown(), [""; 0]);
    // The last one is the one that runs, and one inside something else does not.
    let run =
        "def run(sales, a=1): ...\ndef run(sales, b=2): ...\ndef more():\n    def run(c=3): ...\n";
    assert_eq!(python(run, "").shown(), ["b: whole = 2 (2)"]);
}

#[test]
fn settings_in_the_project_file_always_show() {
    // The code cannot be read, or does not say anything about it.
    let settings = "settings = { a = 7, b = 0.5, c = true, d = \"x\" }";
    let expected = [
        "a: number = 7! (?)",
        "b: number = 0.5! (?)",
        "c: switch = true! (?)",
        "d: text = x! (?)",
    ];
    for run in ["def run(sales, a, b, c, d): ...\n", "def run(:\n", ""] {
        assert_eq!(python(run, settings).shown(), expected, "{run}");
    }
}

#[test]
fn only_what_is_different_is_written() {
    let cafe = python(RUN, "");
    let line = |name: &str, value: &str| cafe.turned(name, value, "settings");
    assert_eq!(line("days", "14"), "settings = { days = 14 }");
    assert_eq!(
        line("average", "median"),
        "settings = { days = 14, average = \"median\" }"
    );
    assert_eq!(
        line("skip_holidays", "true"),
        "settings = { days = 14, average = \"median\", skip_holidays = true }"
    );
    // What the code says anyway is not written.
    assert_eq!(
        line("days", "7"),
        "settings = { average = \"median\", skip_holidays = true }"
    );
    cafe.turn("average", None).expect("back");
    cafe.turn("skip_holidays", Some("false")).expect("back");
    assert_eq!(cafe.line("settings"), None);
    // A number with a point stays one.
    assert_eq!(line("round_to", "2"), "settings = { round_to = 2.0 }");
    assert_eq!(line("round_to", ".5"), "settings = { round_to = 0.5 }");
    cafe.turn("round_to", Some("0.10")).expect("back");
    assert_eq!(cafe.line("settings"), None);
}

#[test]
fn a_text_stays_a_text() {
    let cafe = python(
        "def run(sales, city: str = 'Solo', size=Literal): ...\n",
        "",
    );
    let line = |value: &str| cafe.turned("city", value, "settings");
    assert_eq!(line("7"), "settings = { city = \"7\" }");
    assert_eq!(line("true"), "settings = { city = \"true\" }");
    assert_eq!(line(""), "settings = { city = \"\" }");
    assert_eq!(line("a \"b\" {c}"), "settings = { city = 'a \"b\" {c}' }");
    // Also a choice between numbers.
    let cafe = python("def run(sales, a: Literal[1, 2, '3'] = 1): ...\n", "");
    let line = |value: &str| cafe.turned("a", value, "settings");
    assert_eq!(line("2"), "settings = { a = 2 }");
    assert_eq!(line("3"), "settings = { a = \"3\" }");
}

#[test]
fn what_does_not_fit_is_refused_in_plain_words() {
    let cafe = python(RUN, "");
    for (name, value, expected) in [
        ("days", "7.5", "`days` is a whole number, such as 7"),
        ("days", "many", "`days` is a whole number, such as 7"),
        ("days", "", "`days` is a whole number, such as 7"),
        ("round_to", "0,1", "`round_to` is a number, such as 0.1"),
        ("round_to", "nan", "`round_to` is a number, such as 0.1"),
        ("average", "mode", "`average` is one of: mean, median"),
        ("skip_holidays", "yes", "`skip_holidays` is on or off"),
        ("other", "7", "`it` has no setting `other`"),
        ("sales", "7", "`it` has no setting `sales`"),
    ] {
        assert_eq!(
            cafe.turn(name, Some(value)).expect_err(name),
            expected,
            "{value}"
        );
    }
    assert_eq!(cafe.line("settings"), None);
    // Without one, the step could not run.
    let cafe = python(
        "def run(sales, days: int): ...\n",
        "settings = { days = 7 }",
    );
    let why = cafe.turn("days", None).expect_err("needed");
    assert_eq!(why, "`days` needs a value, because the code gives it none");
}

const SCRIPT: &str = "import argparse

def main():
    parser = argparse.ArgumentParser(description='Fits')
    parser.add_argument('file')
    parser.add_argument('--days', '-d', type=int, default=7, help='How far')
    group = parser.add_argument_group('more')
    group.add_argument('--average', choices=['mean', 'median'], default='mean')
    parser.add_argument('--fast', action='store_true')
    parser.add_argument('--rate', type=float)
    parser.add_argument('--all', nargs='+')
    parser.add_argument('--log', action=argparse.BooleanOptionalAction, default=True)
    parser.parse_args()

if __name__ == '__main__':
    main()
";

fn script(run: &str) -> Cafe {
    let step = format!("run = [{run}]\ninputs = [\"sales\"]\ngives = \"value\"");
    cafe(&step, &[("fit.py", SCRIPT)])
}

#[test]
fn a_script_says_its_options() {
    let cafe = script(r#""python3", "fit.py", "{sales}""#);
    let all = [
        "--days: whole = 7 (7)",
        "--average: mean|median = mean (mean)",
        "--fast: switch = false (false)",
        "--rate: number = ? (?)",
        "--log: switch = true (true)",
    ];
    assert_eq!(cafe.shown(), all);
    let cafe = script(
        r#""uv", "run", "fit.py", "{sales}", "-d", "9", "--rate=0.5", "--fast", "--no-log""#,
    );
    let all = [
        "--days: whole = 9! (7)",
        "--average: mean|median = mean (mean)",
        "--fast: switch = true! (false)",
        "--rate: number = 0.5! (?)",
        "--log: switch = false! (true)",
    ];
    assert_eq!(cafe.shown(), all);
}

#[test]
fn an_option_is_written_into_the_command_line() {
    let cafe = script(r#""python3", "fit.py", "{sales}""#);
    let line = |name: &str, value: &str| cafe.turned(name, value, "run");
    let start = r#"run = ["python3", "fit.py", "{sales}""#;
    assert_eq!(line("--days", "9"), format!(r#"{start}, "--days", "9"]"#));
    assert_eq!(line("--days", "8"), format!(r#"{start}, "--days", "8"]"#));
    assert_eq!(
        line("--fast", "true"),
        format!(r#"{start}, "--days", "8", "--fast"]"#)
    );
    // One that begins with a dash would look like another option.
    assert_eq!(
        line("--rate", "-0.5"),
        format!(r#"{start}, "--days", "8", "--fast", "--rate=-0.5"]"#)
    );
    assert_eq!(
        line("--rate", "2"),
        format!(r#"{start}, "--days", "8", "--fast", "--rate=2"]"#)
    );
    assert_eq!(
        line("--days", "7"),
        format!(r#"{start}, "--fast", "--rate=2"]"#)
    );
    assert_eq!(
        line("--log", "false"),
        format!(r#"{start}, "--fast", "--rate=2", "--no-log"]"#)
    );
    for name in ["--fast", "--rate", "--log"] {
        cafe.turn(name, None).expect("back");
    }
    assert_eq!(cafe.line("run").expect("a line"), format!("{start}]"));
}

#[test]
fn an_option_with_a_setting_or_a_result_stays_wired() {
    let step = "run = [\"python3\", \"fit.py\", \"{sales}\", \"--days\", \"{days}\", \"--average={how}\", \"--rate\", \"{sales}\"]\ninputs = [\"sales\"]\nsettings = { days = 9, how = \"mean\" }\ngives = \"value\"";
    let cafe = cafe(step, &[("fit.py", SCRIPT)]);
    let all = [
        "--fast: switch = false (false)",
        "--log: switch = true (true)",
        "days: whole = 9! (?)",
        "how: mean|median = mean! (?)",
    ];
    assert_eq!(cafe.shown(), all);
    let line = cafe.turned("days", "10", "settings");
    assert_eq!(line, "settings = { days = 10, how = \"mean\" }");
    let why = cafe.turn("days", None).expect_err("needed");
    assert_eq!(why, "`days` needs a value, because the code gives it none");
}

#[test]
fn a_command_line_shows_the_options_that_it_has() {
    let step = "run = [\"./crop\", \"{sales}\", \"--quality\", \"80\", \"--mode=fast\", \"-n\", \"5\", \"--quiet\", \"--out\", \"a/b.png\", \"-m\", \"x\", \"--size\", \"{sales}\", \"--twice\", \"1\", \"--twice\", \"2\"]\ninputs = [\"sales\"]\ngives = \"value\"";
    let cafe = cafe(step, &[("crop", "")]);
    let all = [
        "--quality: number = 80! (?)",
        "--mode: text = fast! (?)",
        "-n: number = 5! (?)",
    ];
    assert_eq!(cafe.shown(), all);
    let line = cafe.turned("--quality", "90", "run");
    assert!(
        line.starts_with(
            "run = [\"./crop\", \"{sales}\", \"--quality\", \"90\", \"--mode=fast\", "
        ),
        "{line}"
    );
    // A name in braces would be a mention.
    let line = cafe.turned("--mode", "{sales}", "run");
    assert!(line.contains("\"--mode={{sales}}\""), "{line}");
    assert_eq!(cafe.shown()[1], "--mode: text = {sales}! (?)");
    let why = cafe
        .turn("--quality", None)
        .expect_err("nothing to go back to");
    assert_eq!(
        why,
        "`--quality` needs a value, because the code gives it none"
    );
}

#[test]
fn a_script_with_words_for_parts_offers_only_what_is_there() {
    let text = "import argparse\np = argparse.ArgumentParser()\np.add_argument('--days', type=int, default=7)\nsub = p.add_subparsers()\none = sub.add_parser('fit')\none.add_argument('--deep', type=int, default=1)\n";
    let step = "run = [\"python3\", \"fit.py\", \"--days\", \"9\", \"fit\"]\ngives = \"value\"";
    let cafe = cafe(step, &[("fit.py", text)]);
    assert_eq!(cafe.shown(), ["--days: whole = 9! (7)"]);
    cafe.turn("--days", None).expect("back");
    assert_eq!(cafe.shown(), [""; 0]);
}

#[test]
fn strange_code_breaks_nothing() {
    let deep = format!(
        "def run(sales, a={}1{}): ...\n",
        "(".repeat(900),
        ")".repeat(900)
    );
    let long = format!(
        "def run(sales, a: Literal[{}] = 1): ...\n",
        "1, ".repeat(20_000)
    );
    let many = (0..5_000).map(|number| format!("a{number}=1, "));
    let many = format!("def run(sales, {}): ...\n", many.collect::<String>());
    for run in [
        &deep[..],
        &long,
        &many,
        "\0",
        "def run(sales, a: Literal[] = 1): ...\n",
    ] {
        python(run, "").knobs();
    }
    // Nobody can use hundreds of them on a card.
    assert_eq!(python(&many, "").knobs().len(), 100);
}

#[test]
fn a_whole_number_that_the_code_does_not_name_stays_whole() {
    // `int("81.0")` fails, and so does a sum in Bash.
    let step = "run = [\"bash\", \"trim.sh\", \"{percent}\"]\nsettings = { percent = 80 }\ngives = \"value\"";
    let cafe = cafe(step, &[("trim.sh", "")]);
    let line = |value: &str| cafe.turned("percent", value, "settings");
    assert_eq!(line("81"), "settings = { percent = 81 }");
    assert_eq!(line("80.5"), "settings = { percent = 80.5 }");
    // It has a point by now, so one without would be of another kind.
    assert_eq!(line("81"), "settings = { percent = 81.0 }");
    let cafe = python("def run(sales, days): ...\n", "settings = { days = 7 }");
    assert_eq!(
        cafe.turned("days", "8", "settings"),
        "settings = { days = 8 }"
    );
}

#[test]
fn a_negative_number_fits_each_kind_of_program() {
    let step =
        "run = [\"head\", \"-n\", \"-5\", \"--from\", \"-3\", \"--to\", \"3\"]\ngives = \"value\"";
    let cafe = cafe(step, &[]);
    assert_eq!(
        cafe.turned("-n", "-4", "run"),
        "run = [\"head\", \"-n\", \"-4\", \"--from\", \"-3\", \"--to\", \"3\"]"
    );
    assert_eq!(
        cafe.turned("--from", "-2", "run"),
        "run = [\"head\", \"-n\", \"-4\", \"--from\", \"-2\", \"--to\", \"3\"]"
    );
    // The program has not shown yet that it takes one in a word of its own.
    assert_eq!(
        cafe.turned("--to", "-1", "run"),
        "run = [\"head\", \"-n\", \"-4\", \"--from\", \"-2\", \"--to=-1\"]"
    );
}

#[test]
fn an_option_that_is_written_in_a_way_of_its_own_is_left_out() {
    let options = |words: &str| {
        let shown = script(&format!(r#""python3", "fit.py", {words}"#)).shown();
        let names = shown
            .iter()
            .map(|line| line.split(':').next().unwrap_or_default().to_owned());
        names.collect::<Vec<_>>()
    };
    let all = ["--days", "--average", "--fast", "--rate", "--log"];
    assert_eq!(options(r#""x""#), all);
    // Shorter than its name, or together with its value.
    for word in ["--day", "--day=9", "-d9"] {
        assert_eq!(options(&format!(r#""{word}""#)), &all[1..], "{word}");
    }
    // Not an option any more, and nothing new can come after it.
    assert_eq!(options(r#""--rate", "2", "--", "--days", "9""#), ["--rate"]);
    // It takes all words that are left.
    let text = "import argparse\np = argparse.ArgumentParser()\np.add_argument('--days', type=int, default=7)\np.add_argument('rest', nargs=argparse.REMAINDER)\n";
    let step = "run = [\"python3\", \"fit.py\", \"x\"]\ngives = \"value\"";
    assert_eq!(cafe(step, &[("fit.py", text)]).shown(), [""; 0]);
}

#[test]
fn a_value_that_the_code_may_change_later_is_not_shown_as_its_own() {
    for run in [
        "def run(sales, days: int = 7): ...\nif x:\n    def run(sales, days: int = 30): ...\n",
        "@changed\ndef run(sales, days: int = 7): ...\n",
        "try:\n    def run(sales, days: int = 7): ...\nexcept X:\n    pass\n",
    ] {
        let cafe = python(run, "");
        assert_eq!(cafe.shown(), ["days: whole = ? (?)"], "{run}");
        // Or the step would get another one.
        let line = cafe.turned("days", "7", "settings");
        assert_eq!(line, "settings = { days = 7 }", "{run}");
        cafe.turn("days", None).expect("back");
    }
    for run in [
        "def run(sales, days: int = 7): ...\nrun = other\n",
        "def run(sales, days: int = 7): ...\nfrom other import run\n",
        "def run(sales, days: int = 7): ...\nif x:\n    import other as run\n",
    ] {
        assert_eq!(python(run, "").shown(), [""; 0], "{run}");
    }
    // What stands before the last one does not count, and what is inside something else neither.
    let run = "run = None\ndef run(sales, days: int = 7): ...\ndef more():\n    run = 1\n[run for run in x]\nrun(1)\n";
    assert_eq!(python(run, "").shown(), ["days: whole = 7 (7)"]);

    let text = "import argparse\np = argparse.ArgumentParser()\np.add_argument('--days', type=int, default=7)\np.add_argument('--fast', action='store_true')\np.set_defaults(days=30, fast=True)\n";
    let step = "run = [\"python3\", \"fit.py\"]\ngives = \"value\"";
    let it = cafe(step, &[("fit.py", text)]);
    assert_eq!(
        it.shown(),
        ["--days: whole = ? (?)", "--fast: switch = ? (?)"]
    );
    // It is on, whatever the command line says.
    let text = "import argparse\np = argparse.ArgumentParser()\np.add_argument('--fast', action='store_true', default=True)\n";
    assert_eq!(cafe(step, &[("fit.py", text)]).shown(), [""; 0]);
}

#[test]
fn only_what_can_be_changed_is_offered() {
    // The project file has no such names for settings.
    let run = "def run(sales, N: int = 10, maxDays: int = 3, _x: int = 1, days: int = 7): ...\n";
    assert_eq!(python(run, "").shown(), ["days: whole = 7 (7)"]);
}

#[test]
fn an_option_of_an_unknown_program_is_written_as_it_was_typed() {
    let step = "run = [\"./it\", \"--month\", \"08\", \"--size=80\", \"--rm\", \"ubuntu\"]\ngives = \"value\"";
    let cafe = cafe(step, &[("it", "")]);
    // Nobody knows whether `ubuntu` belongs to `--rm`.
    let all = ["--month: number = 08! (?)", "--size: number = 80! (?)"];
    assert_eq!(cafe.shown(), all);
    let line = cafe.turned("--month", "09", "run");
    assert!(line.contains("\"--month\", \"09\""), "{line}");
    let line = cafe.turned("--size", "80%", "run");
    assert!(line.contains("\"--size=80%\""), "{line}");
    assert_eq!(cafe.shown()[1], "--size: text = 80%! (?)");
    // It would not be offered any more after that.
    let why = cafe.turn("--month", Some("may")).expect_err("no number");
    assert_eq!(why, "`--month` is a number, such as 09");
}

#[test]
fn many_steps_with_the_same_code_read_it_once() {
    let mut finder = knobs::Finder::default();
    let run = format!(
        "def run(sales, days: int = 7): ...\n#{}\n",
        "x".repeat(400_000)
    );
    let cafe = python(&run, "");
    let project = project::load(cafe.0.path()).expect("valid");
    let node = project
        .nodes
        .iter()
        .find(|node| node.name == "it")
        .expect("a step");
    for time in 0..100 {
        assert_eq!(finder.of(&project, node).len(), 1, "{time}");
    }
}
