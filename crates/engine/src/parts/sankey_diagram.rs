//! Where things go, over two or more stages, with bands as wide as their amounts.

use std::collections::{BTreeMap, HashMap};

use super::bar_chart::NOTHING;
use super::figure::{Axis, Body, Chart, Colour, Figure, Mark, Said, Series};
use super::flowing::{Place, Stream};
use super::ranking::without_value;
use super::reading::{Reading, counted, listed};
use super::{FROM, Group, NO_CLASH, Part, Setting, Takes, look};
use crate::approval::visible;
use crate::run::Failure;

pub(super) const PART: Part = Part {
    name: "sankey_diagram",
    title: "Sankey diagram",
    group: Group::Other,
    about: "Where things go: bands from one place to the next, as wide as their amounts (a flow). \
            Take it for guests from how they came to what they did, or for money and energy. A place \
            that is a `target` in one row and a `source` in another one is a stage between them. \
            Nothing can go in a circle.",
    settings: &[
        FROM,
        Setting::needed(
            "source",
            Takes::Column,
            "the column with the place where something comes from",
        ),
        Setting::needed(
            "target",
            Takes::Column,
            "the column with the place where it goes to",
        ),
        Setting::free(
            "of",
            Takes::Numbers,
            "the column with how many or how much. Without it, rows are counted",
        ),
    ],
    example: r#"show = { part = "sankey_diagram", from = "visits", source = "came_by", target = "did", of = "visitors" }"#,
    looks: &[look::SHARES],
    clash: NO_CLASH,
    count,
};

/// In one stage. The smallest others become one.
const MOST_PLACES: usize = 8;
const MOST_STAGES: usize = 6;
/// Ways from one place to another one.
const MOST_WAYS: usize = 10_000;
/// Of a name in a sentence, in letters.
const SHORT: usize = 40;

/// So much goes from one to the other, by their numbers.
type Way = (usize, usize, f64);

struct Ways {
    names: Vec<String>,
    ways: Vec<Way>,
    left_out: Vec<String>,
}

fn count(reading: &Reading<'_>) -> Result<Figure, Failure> {
    let Ways {
        names,
        ways,
        mut left_out,
    } = ways(reading)?;
    if ways.is_empty() {
        return Ok(Figure::nothing(NOTHING));
    }
    let stages = stages(&names, &ways).map_err(Failure::new)?;
    let joined = Joined::new(names, &ways, &stages);
    if joined.small > 0 {
        let small = counted(joined.small, "", "small places");
        left_out.push(format!("{small} are together as others"));
    }
    let what = match reading.show.text("of") {
        Some(_) => reading.column("of")?.name.clone(),
        None => "Rows".to_owned(),
    };
    // Rows are whole, and no format for amounts changes them.
    let share = |value: f64, all: f64, of: &str| match reading.has("of") {
        true => Said::part(&what, value, all, of),
        false => Said::share(&what, value as u64, all as u64, of),
    };
    let places = joined.places(share);
    // Later on, often all of a place goes to the same one, which says little.
    let begin = |(_, way): &(usize, &Way)| joined.stages[way.0] == 0;
    let largest = joined.ways.iter().enumerate().filter(begin);
    // Of two that are as large, the first one.
    let largest = largest.max_by(|(i, one), (j, other)| one.2.total_cmp(&other.2).then(j.cmp(i)));
    let streams = joined.ways.iter().map(|&(from, to, value)| Stream {
        from,
        to,
        value,
        said: vec![share(
            value,
            joined.amount(from),
            &short(&joined.names[from]),
        )],
    });
    let streams: Vec<Stream> = streams.collect();
    let now = largest.map(|(i, (from, to, _))| Said {
        name: format!("{} to {}", joined.names[*from], joined.names[*to]),
        value: streams[i].said[0].value.clone(),
    });
    Ok(Figure {
        about: format!(
            "{} from {} to {}",
            if reading.has("of") { &what } else { "rows" },
            reading.column("source")?.name,
            reading.column("target")?.name
        ),
        left_out,
        now: now.into_iter().collect(),
        body: Body::Chart(Chart {
            marks: vec![Mark::Streams {
                series: 0,
                places,
                streams,
            }],
            ..Chart::new(
                Axis::words(Vec::new()),
                Axis::words(joined.names),
                Series::all(&[what]),
            )
        }),
    })
}

/// All that goes from one place to another one, as they come in the table.
fn ways(reading: &Reading<'_>) -> Result<Ways, Failure> {
    let table = visible(&reading.table().called);
    let of = match reading.has("of") {
        true => reading.numbers("of")?,
        false => "1::DOUBLE".to_owned(),
    };
    let rows = format!(
        "SELECT row_number() OVER () AS i, {} AS a, {} AS b, {of} AS n FROM {}",
        reading.column("source")?.words(),
        reading.column("target")?.words(),
        reading.from()
    );
    let there = "a IS NOT NULL AND b IS NOT NULL AND n IS NOT NULL";
    let (all, own, least): (u64, u64, Option<f64>) = reading.one(
        &format!(
            "SELECT count(*), count(*) FILTER ({there}), min(n) FILTER ({there}) FROM ({rows})"
        ),
        |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?)),
    )?;
    reading.refuse_large(all)?;
    if least.is_some_and(|least| least < 0.0) {
        return Err(Failure::new(format!(
            "`{table}` has amounts below 0, and nothing less than nothing can go anywhere. Turn \
             `source` and `target` around in these rows"
        )));
    }
    let found = reading.all(
        &format!(
            "SELECT a, b, sum(n) FROM ({rows}) WHERE {there} GROUP BY a, b ORDER BY min(i)
             LIMIT {MOST_WAYS} + 1"
        ),
        |row| {
            Ok((
                row.get::<_, String>(0)?,
                row.get::<_, String>(1)?,
                row.get::<_, f64>(2)?,
            ))
        },
    )?;
    if found.len() > MOST_WAYS {
        return Err(Failure::new(format!(
            "`{table}` has more than {} from one place to another one. Add a step that puts rare \
             places together",
            counted(MOST_WAYS as u64, "way", "ways")
        )));
    }
    if !found.iter().map(|(.., n)| n).sum::<f64>().is_finite() {
        return Err(Failure::new(format!(
            "the amounts in `{table}` are too large to add up"
        )));
    }
    let mut left_out: Vec<String> = without_value(all - own).into_iter().collect();
    if found.iter().any(|(.., n)| *n == 0.0) {
        left_out.push("those with 0 not shown".to_owned());
    }
    let mut known: HashMap<String, usize> = HashMap::new();
    let mut names = Vec::new();
    let mut number = |name: String| {
        *known.entry(name).or_insert_with_key(|name| {
            names.push(name.clone());
            names.len() - 1
        })
    };
    let there = found.into_iter().filter(|(.., n)| *n > 0.0);
    let ways = there.map(|(a, b, n)| (number(a), number(b), n)).collect();
    Ok(Ways {
        names,
        ways,
        left_out,
    })
}

/// How many steps each place is from the beginning, on the longest way there. Going in a circle, or
/// over too many stages, is refused.
fn stages(names: &[String], ways: &[Way]) -> Result<Vec<usize>, String> {
    let mut onwards = vec![Vec::new(); names.len()];
    let mut before = vec![0_usize; names.len()];
    for &(from, to, _) in ways {
        onwards[from].push(to);
        before[to] += 1;
    }
    let mut stages = vec![0; names.len()];
    // Those that nothing comes to any more from a place that has no stage yet.
    let mut ready: Vec<usize> = (0..names.len()).filter(|one| before[*one] == 0).collect();
    while let Some(from) = ready.pop() {
        for &to in &onwards[from] {
            stages[to] = stages[to].max(stages[from] + 1);
            before[to] -= 1;
            if before[to] == 0 {
                ready.push(to);
            }
        }
    }
    if let Some(start) = before.iter().position(|left| *left > 0) {
        return Err(circle(names, &ways_left(ways, &before), start));
    }
    let count = stages.iter().max().map_or(0, |last| last + 1);
    if count > MOST_STAGES {
        return Err(format!(
            "it goes over {count} stages, and there is room for {MOST_STAGES}. Add a step that keeps \
             the most important ones"
        ));
    }
    Ok(stages)
}

/// From where something still comes to each place that has no stage. Each of them has one.
fn ways_left(ways: &[Way], before: &[usize]) -> BTreeMap<usize, usize> {
    let left = ways
        .iter()
        .filter(|(from, to, _)| before[*from] > 0 && before[*to] > 0);
    left.map(|(from, to, _)| (*to, *from)).collect()
}

/// Says which places lead to each other. Whoever goes back from any of them comes round.
fn circle(names: &[String], back: &BTreeMap<usize, usize>, start: usize) -> String {
    let mut way = vec![start];
    let round = loop {
        let last = back[&way[way.len() - 1]];
        if let Some(at) = way.iter().position(|one| *one == last) {
            break way.split_off(at);
        }
        way.push(last);
    };
    let name = |at: &usize| format!("`{}`", visible(&short(&names[*at])));
    let first = name(&round[0]);
    // The way was found from its end.
    let mut over: Vec<String> = round[1..].iter().rev().map(name).collect();
    let more = over.len().saturating_sub(3);
    if more > 0 {
        over.truncate(3);
        over.push(counted(more as u64, "more", "more"));
    }
    let way = match over.is_empty() {
        true => format!("some go from {first} to {first}"),
        false => format!("{first} leads back to itself over {}", listed(&over)),
    };
    format!(
        "{way}, and in this chart nothing can go in a circle. Give a place that comes twice another \
         name for the second time, such as `{} again`",
        visible(&short(&names[round[0]]))
    )
}

/// The places as they stand in the chart: by stage and from top to bottom, with the smallest ones
/// of each stage together.
struct Joined {
    names: Vec<String>,
    stages: Vec<usize>,
    /// Those that are several places.
    is_others: Vec<bool>,
    ways: Vec<Way>,
    /// How many places became others.
    small: u64,
}

impl Joined {
    fn new(names: Vec<String>, ways: &[Way], stages: &[usize]) -> Self {
        let amounts = amounts(names.len(), ways);
        let mut all = Self {
            names: Vec::new(),
            stages: Vec::new(),
            is_others: Vec::new(),
            ways: Vec::new(),
            small: 0,
        };
        // Where each of the old places is now, and how far down in its stage, from 0 to 1.
        let mut now = vec![0; names.len()];
        let mut heights = vec![0.0; names.len()];
        let count = stages.iter().max().map_or(0, |last| last + 1);
        for stage in 0..count {
            let mut own: Vec<usize> = (0..names.len()).filter(|i| stages[*i] == stage).collect();
            let mut others = Vec::new();
            if own.len() > MOST_PLACES {
                own.sort_by(|one, other| amounts[*other].total_cmp(&amounts[*one]));
                others = own.split_off(MOST_PLACES - 1);
                own.sort_unstable();
            }
            // Close to where most of it comes from, so that fewer bands cross.
            let height = |place: &usize| {
                let came = ways.iter().filter(|(_, to, _)| to == place);
                let (sum, all) = came.fold((0.0, 0.0), |(sum, all), (from, _, n)| {
                    (
                        sum + heights[*from] * (n / amounts[*place]),
                        all + n / amounts[*place],
                    )
                });
                if all > 0.0 { sum / all } else { 0.0 }
            };
            let mut by_height: Vec<(f64, usize)> =
                own.iter().map(|one| (height(one), *one)).collect();
            by_height.sort_by(|(one, _), (other, _)| one.total_cmp(other));
            let rows = by_height.len() + usize::from(!others.is_empty());
            for (row, (_, place)) in by_height.into_iter().enumerate() {
                now[place] = all.names.len();
                heights[place] = row as f64 / rows as f64;
                all.push(names[place].clone(), stage, false);
            }
            if !others.is_empty() {
                for place in &others {
                    now[*place] = all.names.len();
                    heights[*place] = 1.0;
                }
                all.small += others.len() as u64;
                all.push(format!("{} others", others.len()), stage, true);
            }
        }
        let mut together: BTreeMap<(usize, usize), f64> = BTreeMap::new();
        for (from, to, n) in ways {
            *together.entry((now[*from], now[*to])).or_default() += n;
        }
        all.ways = together.into_iter().map(|((a, b), n)| (a, b, n)).collect();
        all
    }

    fn push(&mut self, name: String, stage: usize, is_others: bool) {
        self.names.push(name);
        self.stages.push(stage);
        self.is_others.push(is_others);
    }

    fn sum(&self, is_own: impl Fn(&Way) -> bool) -> f64 {
        self.ways
            .iter()
            .filter(|way| is_own(way))
            .map(|(.., n)| n)
            .sum()
    }

    fn came(&self, place: usize) -> f64 {
        self.sum(|(_, to, _)| *to == place)
    }

    fn went(&self, place: usize) -> f64 {
        self.sum(|(from, ..)| *from == place)
    }

    /// What comes to a place or goes on from it, whichever is more.
    fn amount(&self, place: usize) -> f64 {
        self.came(place).max(self.went(place))
    }

    fn places(&self, share: impl Fn(f64, f64, &str) -> Said) -> Vec<Place> {
        let begin = |place: usize| self.stages[place] == 0;
        let all = self.sum(|(from, ..)| begin(*from));
        let mut row = 0;
        let each = (0..self.names.len()).map(|up| {
            let stage = self.stages[up];
            row = if up > 0 && self.stages[up - 1] == stage {
                row + 1
            } else {
                0
            };
            // At the beginning each has its own colour, which its bands take along. Later, the
            // first one stands out from the others.
            let colour = match (self.is_others[up], stage, row) {
                (true, ..) => Colour::Grey,
                (_, 0, row) => Colour::ALL.get(row).copied().unwrap_or(Colour::Grey),
                (_, _, 0) => Colour::Blue,
                _ => Colour::Grey,
            };
            let (came, went) = (self.came(up), self.went(up));
            let value = came.max(went);
            let mut said = vec![share(value, all, "all")];
            // More can come later than there was at the beginning, which is no share then.
            if value > all * (1.0 + 1e-9) {
                said = vec![Said::number(&said[0].name.clone(), value)];
            }
            let is_less = |one: f64, other: f64| one < other * (1.0 - 1e-9);
            if came > 0.0 && went > 0.0 && (is_less(came, went) || is_less(went, came)) {
                said.push(Said::number("Came here", came));
                said.push(Said::number("Went on", went));
            }
            Place {
                up,
                stage,
                value,
                colour,
                said,
            }
        });
        each.collect()
    }
}

/// What comes to each place or goes on from it, whichever is more.
fn amounts(places: usize, ways: &[Way]) -> Vec<f64> {
    let mut all = vec![(0.0, 0.0); places];
    for (from, to, n) in ways {
        all[*from].0 += n;
        all[*to].1 += n;
    }
    all.into_iter()
        .map(|(went, came): (f64, f64)| went.max(came))
        .collect()
}

fn short(name: &str) -> String {
    name.chars().take(SHORT).collect()
}

#[cfg(test)]
mod tests {
    use crate::parts::testing::{chart, figure, why_nothing};
    use crate::parts::{Colour, Figure, Kind, Mark, Place, Said, Stream};

    const SHOW: &str = "sankey_diagram, source = \"a\", target = \"b\", of = \"n\"";

    fn streams(figure: &Figure) -> (&[String], &[Place], &[Stream]) {
        let Kind::Words { words } = &chart(figure).up.kind else {
            panic!("no words")
        };
        match &chart(figure).marks[0] {
            Mark::Streams {
                places, streams, ..
            } => (words, places, streams),
            other => panic!("{other:?}"),
        }
    }

    /// Those of the drawing.
    const VISITS: &str =
        "FROM (VALUES ('Walked by', 'Ordered', 1000), ('Walked by', 'Looked', 680),
        ('Website', 'Ordered', 400), ('Website', 'Looked', 560), ('Ordered', 'Came back', 1000),
        ('Ordered', 'Did not', 560), ('Looked', 'Did not', 1240), ('Walked by', 'Ordered', 160),
        (NULL, 'Ordered', 5)) AS t(a, b, n)";

    #[test]
    fn places_have_stages_and_bands_their_share() {
        let got = figure(VISITS, SHOW).expect("a flow");
        let (names, places, all) = streams(&got);
        assert_eq!(
            names,
            [
                "Walked by",
                "Website",
                "Ordered",
                "Looked",
                "Came back",
                "Did not"
            ]
        );
        let stages: Vec<usize> = places.iter().map(|one| one.stage).collect();
        assert_eq!(stages, [0, 0, 1, 1, 2, 2]);
        let values: Vec<f64> = places.iter().map(|one| one.value).collect();
        assert_eq!(values, [1840.0, 960.0, 1560.0, 1240.0, 1000.0, 1800.0]);
        let colours: Vec<Colour> = places.iter().map(|one| one.colour).collect();
        use Colour::{Blue, Grey, Orange};
        assert_eq!(colours, [Blue, Orange, Blue, Grey, Blue, Grey]);
        assert_eq!((all[0].from, all[0].to, all[0].value), (0, 2, 1160.0));
        assert_eq!(all[0].said, [Said::part("n", 1160.0, 1840.0, "Walked by")]);
        assert_eq!(places[2].said, [Said::part("n", 1560.0, 2800.0, "all")]);
        // The largest band of those from the beginning.
        assert_eq!(got.now[0].name, "Walked by to Ordered");
        assert_eq!(got.about, "n from a to b");
        assert_eq!(got.left_out, ["1 row without a value left out"]);
    }

    #[test]
    fn rows_are_counted_without_numbers() {
        let sql = "FROM (VALUES ('x', 'y'), ('x', 'y'), ('x', 'z')) AS t(a, b)";
        let show = "sankey_diagram, source = \"a\", target = \"b\"";
        let got = figure(sql, show).expect("a flow");
        assert_eq!(streams(&got).2[0].said, [Said::share("Rows", 2, 3, "x")]);
        assert_eq!(got.about, "rows from a to b");
    }

    #[test]
    fn a_circle_is_refused_with_its_places() {
        for (sql, says) in [
            ("('x', 'x', 1)", "some go from `x` to `x`"),
            (
                "('s', 'x', 1), ('x', 'y', 1), ('y', 'x', 1), ('y', 'end', 1)",
                "leads back to itself over",
            ),
            (
                "('x', 'y', 1), ('y', 'z', 1), ('z', 'x', 1)",
                "`x` leads back to itself over `y` and `z`",
            ),
        ] {
            let why = figure(&format!("FROM (VALUES {sql}) AS t(a, b, n)"), SHOW).expect_err(says);
            assert!(why.contains(says), "{why}");
            assert!(why.contains(" again`"), "{why}");
        }
        let long = "SELECT i AS a, (i + 1) % 100 AS b, 1 AS n FROM range(100) AS r(i)";
        let why = figure(long, SHOW).expect_err("a circle");
        assert!(why.contains("`1`, `2`, `3` and 96 more"), "{why}");
    }

    #[test]
    fn too_many_places_become_others_with_their_number() {
        let sql = "SELECT 'all' AS a, 'p' || i AS b, 20 - i AS n FROM range(12) AS r(i)
                   UNION ALL SELECT 'p' || i, 'end', 20 - i FROM range(12) AS r(i)";
        let got = figure(sql, SHOW).expect("a flow");
        let (names, places, all) = streams(&got);
        assert_eq!(names.len(), 1 + 8 + 1);
        assert_eq!(names[8], "5 others");
        assert_eq!((places[8].value, places[8].colour), (55.0, Colour::Grey));
        assert_eq!(all.len(), 16);
        assert_eq!(got.left_out, ["5 small places are together as others"]);
        // Exactly as many as there is room for keep their names.
        let sql = "SELECT 'all' AS a, 'p' || i AS b, 1 AS n FROM range(8) AS r(i)";
        assert!(figure(sql, SHOW).expect("a flow").left_out.is_empty());
    }

    #[test]
    fn a_place_is_near_to_where_most_comes_from() {
        let sql = "FROM (VALUES ('a', 'low', 1), ('b', 'low', 9), ('a', 'high', 9)) AS t(a, b, n)";
        let got = figure(sql, SHOW).expect("a flow");
        assert_eq!(streams(&got).0, ["a", "b", "high", "low"]);
    }

    #[test]
    fn what_stays_or_comes_from_elsewhere_is_said() {
        let sql = "FROM (VALUES ('a', 'b', 10), ('b', 'c', 4)) AS t(a, b, n)";
        let got = figure(sql, SHOW).expect("a flow");
        let said = &streams(&got).1[1].said;
        assert_eq!(
            said[1..],
            [
                Said::number("Came here", 10.0),
                Said::number("Went on", 4.0)
            ]
        );
        let more = "FROM (VALUES ('a', 'b', 4), ('b', 'c', 10)) AS t(a, b, n)";
        let got = figure(more, SHOW).expect("a flow");
        // More than all at the beginning is no share of them.
        assert_eq!(streams(&got).1[1].said[0], Said::number("n", 10.0));
    }

    #[test]
    fn odd_rows_say_what_is_wrong() {
        for (sql, says) in [
            ("SELECT 'a' AS a, 'b' AS b, -1 AS n", "amounts below 0"),
            (
                "SELECT i AS a, i + 1 AS b, 1 AS n FROM range(6) AS r(i)",
                "over 7 stages",
            ),
            (
                "SELECT i AS a, -1 AS b, 1 AS n FROM range(10001) AS r(i)",
                "more than 10,000 ways",
            ),
            (
                "SELECT i AS a, 'b' AS b, 1.7e308 AS n FROM range(2) AS r(i)",
                "too large to add up",
            ),
        ] {
            let why = figure(sql, SHOW).expect_err(says);
            assert!(why.contains(says), "{why}");
        }
        for sql in [
            "SELECT 'a' AS a, 'b' AS b, 1 AS n WHERE false",
            "SELECT 'a' AS a, 'b' AS b, NULL::INTEGER AS n",
            "SELECT 'a' AS a, 'b' AS b, 0 AS n",
        ] {
            assert!(
                why_nothing(&figure(sql, SHOW).expect("nothing")).starts_with("There is nothing")
            );
        }
        let long = "SELECT 'a' || repeat('w', 3000) AS a, 'b' AS b, 1 AS n";
        let long = figure(long, SHOW).expect("a flow");
        assert_eq!(streams(&long).2.len(), 1);
    }
}
