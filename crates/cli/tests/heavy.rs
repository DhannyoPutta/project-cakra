//! The question before a very heavy step.

mod common;

use common::{Demo, ENDLESS, cakrawala, lines};

/// `pairs` is extreme, `report` needs it, and `daily` has nothing to do with it.
fn demo() -> Demo {
    Demo::new(
        "[nodes.daily]\ncode = \"daily.sql\"\n\
         [nodes.pairs]\ncode = \"pairs.sql\"\nsave = true\n\
         [nodes.report]\ncode = \"report.sql\"\ninputs = [\"pairs\"]\n",
        &[
            ("daily.sql", "SELECT 1 AS day"),
            ("pairs.sql", ENDLESS),
            ("report.sql", "SELECT n + 1 AS n FROM pairs"),
        ],
    )
}

/// The same, but nothing in it is heavy.
fn small() -> Demo {
    let demo = demo();
    demo.write("pairs.sql", "SELECT 2 AS n");
    demo
}

/// How much `pairs` has to go through, as the program says it.
fn weight(errors: &str) -> &str {
    let rest = errors.split(" to go through").next().expect("a text");
    let start = rest.rfind(": ").expect("the name of the step");
    &rest[start + 2..]
}

#[test]
fn a_script_leaves_an_extreme_step_out_and_fails() {
    let demo = demo();
    let ended = cakrawala(&demo, &["run"], "y\n", true);
    assert_eq!(ended.code, Some(1), "{}", ended.errors);
    let lines = lines(&ended.errors);
    assert!(lines["daily"].starts_with("done"), "{}", ended.errors);
    assert_eq!(
        lines["pairs"],
        "not run extreme, and nobody is here to say yes"
    );
    assert_eq!(lines["report"], "skipped needs pairs");
    let weight = weight(&ended.errors);
    assert!(weight.ends_with(" PB"), "{}", ended.errors);
    let how = format!(
        "\npairs: {weight} to go through, so it only runs if you allow it.\n\
         To allow it: cakrawala run --allow extreme\n\n"
    );
    assert!(ended.errors.contains(&how), "{}", ended.errors);
    assert!(!ended.errors.contains("[y/N]"), "{}", ended.errors);
}

#[test]
fn an_allowed_step_starts() {
    let demo = demo();
    let run = ["run", "--allow", "extreme", "--limit", "time=1s"];
    let ended = cakrawala(&demo, &run, "", true);
    let state = &lines(&ended.errors)["pairs"];
    assert!(state.starts_with("stopped after "), "{}", ended.errors);

    // A lower grade does not allow it.
    let ended = cakrawala(&demo, &["run", "--allow", "heavy"], "", true);
    let state = &lines(&ended.errors)["pairs"];
    assert!(state.starts_with("not run extreme"), "{}", ended.errors);

    let ended = cakrawala(&demo, &["run", "--allow", "huge"], "", true);
    assert_eq!(ended.code, Some(2));
    assert!(ended.errors.contains("extreme"), "{}", ended.errors);
}

#[test]
fn your_settings_say_from_when_to_ask() {
    let demo = small();
    let ended = cakrawala(&demo, &["run"], "", true);
    assert_eq!(ended.code, Some(0), "{}", ended.errors);

    demo.set("ask_from = \"light\"\n");
    // Everything is up to date, so there is nothing to ask.
    let ended = cakrawala(&demo, &["run"], "", true);
    assert_eq!(ended.code, Some(0), "{}", ended.errors);

    demo.write("pairs.sql", "SELECT 3 AS n");
    let ended = cakrawala(&demo, &["run"], "", true);
    assert_eq!(ended.code, Some(1), "{}", ended.errors);
    let lines = lines(&ended.errors);
    assert_eq!(
        lines["pairs"],
        "not run light, and nobody is here to say yes"
    );
    assert!(ended.errors.contains("--allow light"), "{}", ended.errors);

    demo.set("ask_from = \"never\"\n");
    demo.write("pairs.sql", ENDLESS);
    let run = ["run", "--limit", "time=1s"];
    let ended = cakrawala(&demo, &run, "", true);
    let state = &common::lines(&ended.errors)["pairs"];
    assert!(state.starts_with("stopped after "), "{}", ended.errors);
}

/// It is part of the query of the step that reads it, so that one is the heavy step.
#[test]
fn a_step_inside_another_counts_for_that_one() {
    let demo = Demo::new(
        "[nodes.every]\ncode = \"every.sql\"\n\
         [nodes.count]\ncode = \"count.sql\"\ninputs = [\"every\"]\n",
        &[
            (
                "every.sql",
                "SELECT a.range AS a, b.range AS b FROM range(10000000) a, range(10000000) b",
            ),
            (
                "count.sql",
                "SELECT count(*) AS n FROM every WHERE hash(a, b) = 1",
            ),
        ],
    );
    let ended = cakrawala(&demo, &["run"], "", true);
    assert_eq!(ended.code, Some(1), "{}", ended.errors);
    let state = &lines(&ended.errors)["count"];
    assert!(state.starts_with("not run extreme"), "{}", ended.errors);
}

#[cfg(unix)]
mod in_a_terminal {
    use super::*;
    use common::in_a_terminal;

    #[test]
    fn no_leaves_the_step_out_and_runs_the_rest() {
        let demo = demo();
        for answer in ["n\n", "\n", "\u{4}"] {
            let (code, screen) = in_a_terminal(&demo, &["run"], &[("[y/N] ", answer)]);
            assert_eq!(code, Some(1), "{screen}");
            let question = format!(
                "pairs is extreme: {} to go through. report needs it.\n",
                weight(&screen)
            );
            assert!(screen.contains(&question), "{screen}");
            assert!(screen.contains("Run pairs"), "{screen}");
            assert!(screen.contains("extreme, and you said no"), "{screen}");
            assert!(screen.contains("needs pairs"), "{screen}");
            assert!(!screen.contains("To allow it"), "{screen}");
        }
    }

    #[test]
    fn yes_runs_everything() {
        let demo = small();
        demo.set("ask_from = \"light\"\n");
        let (code, screen) = in_a_terminal(&demo, &["run"], &[("[y/N] ", "y\n")]);
        assert_eq!(code, Some(0), "{screen}");
        assert!(screen.contains("Run them? [y/N] "), "{screen}");
        // Nothing runs again, so nobody is asked again.
        let (code, screen) = in_a_terminal(&demo, &["run"], &[]);
        assert_eq!(code, Some(0), "{screen}");
        assert!(!screen.contains("[y/N]"), "{screen}");
    }

    #[test]
    fn the_rest_of_the_run_is_in_the_question() {
        let demo = demo();
        let (_, screen) = in_a_terminal(&demo, &["run"], &[("[y/N] ", "n\n")]);
        let rest = "Everything else that has to run is light.\n\nRun pairs too? [y/N] ";
        assert!(screen.contains(rest), "{screen}");
        let (code, screen) = in_a_terminal(&demo, &["run"], &[("[y/N] ", "\u{3}")]);
        assert_eq!(code, Some(130), "{screen}");
        assert!(!screen.contains("not run"), "{screen}");
    }
}
