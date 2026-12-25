//! Compares how heavy the code of Python steps looks with how heavy they turn out. A
//! guess may be off by one grade, which is a hundred times.
//! What nobody can tell from the code has to say so.

use std::collections::BTreeMap;

mod common;

use common::{Demo, cakrawala};

/// Each with the table that it reads: `few` has 4,000 rows, `many` has 200,000.
const PROGRAMS: &[(&str, &str, &str)] = &[
    (
        "total",
        "many",
        "    return str(sum(row['x'] for row in t.iter_rows(named=True)))",
    ),
    (
        "pairs",
        "few",
        "    rows = t.rows()\n    same = 0\n    for a in rows:\n        for b in rows:\n            if a[1] == b[1]:\n                same += 1\n    return str(same)",
    ),
    (
        "start",
        "many",
        "    xs = t['x'].to_list()[:3000]\n    return str(sum(1 for a in xs for b in xs if a < b))",
    ),
    (
        "sorts",
        "many",
        "    rows = t.to_dicts()\n    rows.sort(key=lambda row: (row['name'], -row['x']))\n    return rows[0]['name']",
    ),
    (
        "words",
        "many",
        "    import re\n    from collections import Counter\n    all = Counter()\n    for name in t['name'].to_list():\n        all.update(re.findall(r'[a-z]+', name))\n    return str(len(all))",
    ),
    (
        "groups",
        "many",
        "    from collections import defaultdict\n    by = defaultdict(list)\n    for row in t.iter_rows(named=True):\n        by[row['k']].append(row['x'])\n    return str({k: sum(xs) / len(xs) for k, xs in by.items()})",
    ),
    (
        "means",
        "many",
        "    import polars as pl\n    return str(t.group_by('k').agg(pl.col('x').mean()).sort('k').height)",
    ),
    (
        "lines",
        "many",
        "    import json\n    return str(len([json.dumps(row) for row in t.to_dicts()]))",
    ),
    (
        "inside",
        "few",
        "    xs = [x * 2 for x in t['id'].to_list()]\n    return str(sum(1 for x in t['id'].to_list() if x in xs))",
    ),
    (
        "rounds",
        "many",
        "    xs = t['x'].to_list()\n    for _ in range(10):\n        xs = [x * 0.5 + 1 for x in xs]\n    return str(xs[0])",
    ),
    (
        "things",
        "many",
        "    from dataclasses import dataclass\n    @dataclass\n    class One:\n        name: str\n        x: float\n    all = [One(name=a, x=b) for a, b in zip(t['name'], t['x'])]\n    return str(max(one.x for one in all))",
    ),
    (
        "every",
        "few",
        "    from itertools import combinations\n    xs = t['x'].to_list()\n    return str(min(abs(a - b) for a, b in combinations(xs, 2)))",
    ),
    (
        "alike",
        "few",
        "    from difflib import get_close_matches\n    names = t['name'].to_list()\n    \
         return str(get_close_matches(names[0], names))",
    ),
];

/// The grade and the work of each step on the screen, in GB. Nothing if it is not known.
fn weights(demo: &Demo) -> BTreeMap<String, Option<(usize, f64)>> {
    let ended = cakrawala(demo, &["preflight", "--all"], "", true);
    assert_eq!(ended.code, Some(0), "{}", ended.errors);
    let mut found = BTreeMap::new();
    for line in ended.output.lines() {
        let mut words = line.split_whitespace().filter(|word| *word != "▲");
        let (Some(name), Some("python")) = (words.next(), words.next()) else {
            continue;
        };
        let words: Vec<&str> = words.collect();
        let grades = ["light", "medium", "heavy", "extreme"];
        // A busy computer can make a step look as if it waited.
        let grade = words
            .iter()
            .take(3)
            .find_map(|word| grades.iter().position(|grade| grade == word));
        // After its grade, rows and columns come its data and its work.
        let sizes = words.windows(2).filter_map(|pair| {
            let unit = ["B", "kB", "MB", "GB", "TB"]
                .iter()
                .position(|unit| *unit == pair[1])?;
            let number: f64 = pair[0].trim_start_matches('~').parse().ok()?;
            Some(number * 1000_f64.powf(unit as f64 - 3.0))
        });
        let work = sizes.skip(1).last();
        found.insert(name.to_owned(), grade.zip(work));
    }
    found
}

#[test]
fn a_guess_is_at_most_one_grade_away_from_what_is_measured() {
    let nodes = PROGRAMS.iter().map(|(name, table, _)| {
        format!(
            "[nodes.{name}]\ncode = \"nodes/{name}.py\"\ninputs = {{ t = \"{table}\" }}\ngives = \"value\"\n"
        )
    });
    let nodes: String = nodes.collect();
    let data = "[nodes.few]\ndata = \"few.csv\"\n[nodes.many]\ndata = \"many.csv\"\n";
    let demo = Demo::new(&format!("{data}{nodes}"), &[]);
    demo.write("pyproject.toml", include_str!("python/pyproject.toml"));
    demo.write("uv.lock", include_str!("python/uv.lock"));
    for (name, rows) in [("few", 4_000), ("many", 200_000)] {
        let line = |row: usize| {
            let (k, x) = (row % 50, (row * 7919) % 100_003);
            format!("{row},{k},product {} of shop {k},{x}.5\n", row % 977)
        };
        let lines: String = (0..rows).map(line).collect();
        demo.write(&format!("{name}.csv"), &format!("id,k,name,x\n{lines}"));
    }
    for (name, _, code) in PROGRAMS {
        demo.write(
            &format!("nodes/{name}.py"),
            &format!("def run(t):\n{code}\n"),
        );
    }
    let guessed = weights(&demo);
    let ended = cakrawala(&demo, &["run"], "", true);
    assert_eq!(ended.code, Some(0), "{}", ended.errors);
    let measured = weights(&demo);

    let mut table = String::new();
    let mut wrong = Vec::new();
    for (name, ..) in PROGRAMS {
        let (grade, work) = measured[*name].expect("measured");
        let guess = guessed[*name];
        let times = guess.map(|(_, guess)| guess / work);
        table += &format!("{name}: {guess:?}, was {grade} {work} GB, {times:?}\n");
        let is_right = match guess {
            Some((guess, _)) => guess.abs_diff(grade) <= 1,
            None => *name == "alike",
        };
        // Below a tenth of a GB there is little to measure, and nothing to wait for.
        let is_near = times.is_none_or(|times| work < 0.1 || (0.03..30.0).contains(&times));
        if !is_right || !is_near {
            wrong.push(*name);
        }
    }
    assert!(wrong.is_empty(), "{wrong:?} of\n{table}");
    println!("{table}");
}
