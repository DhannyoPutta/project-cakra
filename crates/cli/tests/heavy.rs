//! The question before a very heavy step.

mod common;

use common::{Demo, ENDLESS, FREE, cakrawala, lines};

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

    /// Otherwise the board could start the same steps while the question is open.
    #[test]
    fn a_run_is_seen_from_the_question_on() {
        let demo = super::demo();
        let mut seen = Vec::new();
        let mut look = |_| seen.push(demo.store.is_running());
        let mut run = crate::common::command(&demo, &["run"], true);
        let answers = [("[y/N] ", "n\n")];
        crate::common::answering_with(&mut run, &answers, &mut look);
        assert_eq!(seen, [true]);
        assert!(!demo.store.is_running());
    }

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

/// How much a program gives is known only when it ran. The question is over by then.
#[test]
fn a_query_that_turns_out_to_be_extreme_does_not_start() {
    let endless = ENDLESS.replace(" WHERE", ", n WHERE");
    let demo = Demo::new(
        &format!(
            "[nodes.n]\n{FREE}run = [\"hostname\"]\ngives = \"csv\"\n\
             [nodes.pairs]\ncode = \"pairs.sql\"\ninputs = [\"n\"]\n\
             [nodes.small]\ncode = \"small.sql\"\ninputs = [\"n\"]\n\
             [nodes.report]\ncode = \"report.sql\"\nafter = [\"pairs\"]\n"
        ),
        &[
            ("pairs.sql", &endless),
            ("small.sql", "SELECT count(*) AS n FROM n"),
            ("report.sql", "SELECT 1 AS n"),
        ],
    );
    // The time only ends the test if it is wrong.
    let run = ["run", "--limit", "time=20s"];
    let ended = cakrawala(&demo, &run, "", true);
    assert_eq!(ended.code, Some(1), "{}", ended.errors);
    let states = lines(&ended.errors);
    assert_eq!(
        states["pairs"], "not run extreme, which nobody knew before",
        "{}",
        ended.errors
    );
    assert_eq!(states["report"], "skipped needs pairs");
    assert!(states["small"].starts_with("done"), "{}", ended.errors);
    let how = " to go through, so it only runs if you allow it.\n\
               To allow it: cakrawala run --allow extreme --limit time=20s\n";
    assert!(ended.errors.contains(how), "{}", ended.errors);
    // Now it is known before.
    let ended = cakrawala(&demo, &run, "", true);
    let state = &lines(&ended.errors)["pairs"];
    assert!(
        state.ends_with("nobody is here to say yes"),
        "{}",
        ended.errors
    );
}

/// There are three times more ways through the project with each layer.
#[test]
fn many_steps_side_by_side_take_no_time_to_look_at() {
    let mut nodes =
        "[nodes.pairs]\ncode = \"pairs.sql\"\n[nodes.first]\ncode = \"first.sql\"\n".to_owned();
    let mut before = "\"first\"".to_owned();
    for layer in 0..20 {
        let names = [0, 1, 2].map(|step| format!("s{layer}_{step}"));
        for name in &names {
            nodes += &format!("[nodes.{name}]\ncode = \"one.sql\"\nafter = [{before}]\n");
        }
        before = names.map(|name| format!("\"{name}\"")).join(", ");
    }
    let demo = Demo::new(
        &nodes,
        &[
            ("pairs.sql", ENDLESS),
            // None of the others starts, so only the question takes time.
            ("first.sql", "SELECT error('no') AS n"),
            ("one.sql", "SELECT 1 AS n"),
        ],
    );
    let clock = std::time::Instant::now();
    let ended = cakrawala(&demo, &["run"], "", true);
    assert!(
        ended
            .errors
            .ends_with("\n1 step failed, 1 not run, 60 skipped\n"),
        "{}",
        ended.errors
    );
    assert!(clock.elapsed().as_secs() < 30);
}

/// It says so at the end, and the question comes all the same.
#[test]
fn a_ledger_that_cannot_be_used_stops_nothing() {
    let demo = demo();
    cakrawala(&demo, &["run"], "", true);
    let ledger = demo.folder.path().join(".cakrawala/ledger.db");
    let ledger = rusqlite::Connection::open(ledger).expect("open");
    ledger
        .pragma_update(None, "user_version", 99)
        .expect("change");
    drop(ledger);
    demo.write("daily.sql", "SELECT 2 AS day");
    let ended = cakrawala(&demo, &["run"], "", true);
    let states = lines(&ended.errors);
    assert!(states["daily"].starts_with("done"), "{}", ended.errors);
    assert!(
        states["pairs"].starts_with("not run extreme"),
        "{}",
        ended.errors
    );
    assert!(ended.errors.contains("newer Cakrawala"), "{}", ended.errors);
}

#[test]
fn the_advice_keeps_what_you_typed() {
    let demo = demo();
    let run = |more: &[&str]| {
        let mut arguments = vec![
            "run",
            "--out",
            "report=my report.csv",
            "--limit",
            "memory=4GB",
        ];
        arguments.extend(more);
        cakrawala(&demo, &arguments, "", true).errors
    };
    let quote = if cfg!(windows) { '"' } else { '\'' };
    let start = format!("cakrawala run --out {quote}report=my report.csv{quote}");
    let errors = run(&["--limit", "time=1s"]);
    let advice = format!("{start} --allow extreme --limit memory=4GB --limit time=1s\n");
    assert!(errors.contains(&advice), "{errors}");
    let errors = run(&["--limit", "time=1s", "--allow", "extreme"]);
    let advice = format!("{start} --allow extreme --limit memory=4GB --limit time=1min\n");
    assert!(errors.contains(&advice), "{errors}");
}

/// The step inside is read eight times, and its work is done as often. Each time alone is much
/// less than what the user is asked about: the same step weighs three times more on a Mac.
#[test]
fn a_query_that_repeats_a_step_inside_it_counts_all_of_that() {
    let read = "SELECT max(h) AS h FROM big";
    let demo = Demo::new(
        &format!(
            "[nodes.n]\n{FREE}run = [\"hostname\"]\ngives = \"csv\"\n\
             [nodes.big]\ncode = \"big.sql\"\ninputs = [\"n\"]\n\
             [nodes.once]\ncode = \"once.sql\"\ninputs = [\"big\"]\n\
             [nodes.often]\ncode = \"often.sql\"\ninputs = [\"big\"]\n"
        ),
        &[
            (
                "big.sql",
                "SELECT max(hash(a.range, b.range, c.n)) AS h
                 FROM range(10000) a, range(700) b, (SELECT count(*) AS n FROM n) c",
            ),
            ("once.sql", read),
            ("often.sql", &[read; 8].join(" UNION ALL ")),
        ],
    );
    demo.set("ask_from = \"medium\"\n");
    let ended = cakrawala(&demo, &["run"], "", true);
    let states = lines(&ended.errors);
    assert!(states["once"].starts_with("done"), "{}", ended.errors);
    assert_eq!(
        states["often"], "not run medium, which nobody knew before",
        "{}",
        ended.errors
    );
}
