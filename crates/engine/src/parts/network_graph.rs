//! Who or what is linked with whom, as dots with lines between them.
//!
//! The places of the dots only come from the links: what is linked pulls, and all others push each
//! other away (T. Fruchterman and E. Reingold, 1991). Nothing in it is by chance, and it only adds,
//! multiplies, divides and takes roots, which are the same on every computer.

use std::collections::HashMap;

use super::bar_chart::NOTHING;
use super::figure::{Axis, Body, Chart, Figure, Mark, Said, Series};
use super::flowing::Stream;
use super::ranking::without_value;
use super::reading::{Reading, counted};
use super::{FROM, Group, Part, Setting, Show, Takes};
use crate::approval::visible;
use crate::duck::worker::quote;
use crate::run::Failure;

/// Somebody or something that has links. Its name is a word of the axis that goes up.
#[derive(Debug, Clone, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Knot {
    pub up: usize,
    pub series: usize,
    /// From 0 to 1, to the right and down.
    pub across: f64,
    pub down: f64,
    /// All its links together.
    pub value: f64,
    pub said: Vec<Said>,
}

pub(super) const PART: Part = Part {
    name: "network_graph",
    title: "Network graph",
    group: Group::Other,
    about: "Who or what is linked with whom, and who links the groups: dots with lines between \
            them. Those that are linked stand close to each other, and it does not matter which \
            of two is the `source`. More makes a wider line and a larger dot.",
    settings: &[
        FROM,
        Setting::needed("source", Takes::Column, "the column with one end of a link"),
        Setting::needed("target", Takes::Column, "the column with the other end"),
        Setting::free(
            "of",
            Takes::Numbers,
            "the column with how much a link is. Without it, rows are counted",
        ),
        Setting::free(
            "with",
            Takes::Table,
            "a result that says in which group each one is, with a row for each",
        ),
        Setting::free(
            "name",
            Takes::Column,
            "the column of `with` with the same names as `source` and `target`",
        ),
        Setting::free(
            "by",
            Takes::Column,
            "the column of `with` with the group, one colour each",
        ),
    ],
    example: r#"show = { part = "network_graph", from = "shifts", source = "one", target = "other", of = "times", with = "people", name = "person", by = "shop" }"#,
    looks: &[&["colours", "names", "marks", "format", "legend"]],
    clash,
    count,
};

/// More of them hide each other.
const MOST: usize = 40;
const MOST_LINKS: usize = 10_000;
/// So many groups can have a colour. The last one is for all others.
const MOST_GROUPS: usize = 5;

fn clash(show: &Show) -> Option<&'static str> {
    let has = |name: &str| show.settings.contains_key(name);
    match ["with", "name", "by"].map(has) {
        [true, true, true] | [false, false, false] => None,
        [true, _, _] => Some("needs `name` and `by` too, the columns of `with`"),
        [false, _, _] => Some("has `name` or `by` but no `with`, the result with the groups"),
    }
}

/// How much is between two of them, by their numbers. The first one is the smaller number.
type Link = (usize, usize, f64);

struct Network {
    names: Vec<String>,
    links: Vec<Link>,
    left_out: Vec<String>,
}

fn count(reading: &Reading<'_>) -> Result<Figure, Failure> {
    let Network {
        names,
        links,
        mut left_out,
    } = links(reading)?;
    if links.is_empty() {
        return Ok(Figure::nothing(match left_out.is_empty() {
            true => NOTHING,
            false => "There is nothing to draw, because nothing is linked with something else.",
        }));
    }
    let all = names.len();
    let (names, links, totals) = largest(names, &links);
    let what = match reading.has("of") {
        true => reading.column("of")?.name.clone(),
        false => "Rows".to_owned(),
    };
    if names.len() < all {
        let gone = counted((all - names.len()) as u64, "", "others");
        left_out.push(format!("{} with less {what} not shown", gone.trim()));
    }
    let (groups, group_of) = match reading.has("with") {
        true => groups(reading, &names)?,
        false => (vec![what.clone()], vec![0; names.len()]),
    };
    let amount = |name: &str, value: f64| match reading.has("of") {
        true => Said::number(name, value),
        false => Said::rows(name, value as u64),
    };
    let places = placed(names.len(), &links);
    let knots: Vec<Knot> = (0..names.len())
        .map(|one| {
            let Total { value, links, most } = &totals[one];
            Knot {
                up: one,
                series: group_of[one],
                across: places[one].0,
                down: places[one].1,
                value: *value,
                said: vec![
                    amount(&what, *value),
                    Said::rows("Links", *links),
                    amount(&format!("Most with {}", most.0), most.1),
                ],
            }
        })
        .collect();
    let links = links.iter().map(|&(from, to, value)| Stream {
        from,
        to,
        value,
        said: vec![amount(&what, value)],
    });
    // The first one has the most, because `largest` puts them so.
    let mut now = vec![Said::words("Most", &names[0])];
    now.extend(knots[0].said[..2].iter().cloned());
    let by = match reading.has("by") {
        true => format!(" by {}", reading.show.text("by").unwrap_or_default()),
        false => String::new(),
    };
    Ok(Figure {
        about: format!(
            "{} between {} and {}{by}",
            if reading.has("of") { &what } else { "rows" },
            reading.column("source")?.name,
            reading.column("target")?.name,
        ),
        left_out,
        now,
        body: Body::Chart(Chart {
            marks: vec![Mark::Links {
                links: links.collect(),
                knots,
            }],
            ..Chart::new(
                Axis::words(Vec::new()),
                Axis::words(names),
                Series::all(&groups),
            )
        }),
    })
}

/// All links in both directions together, and what is not one of them.
fn links(reading: &Reading<'_>) -> Result<Network, Failure> {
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
    let (all, own, alone, least): (u64, u64, u64, Option<f64>) = reading.one(
        &format!(
            "SELECT count(*), count(*) FILTER ({there}), count(*) FILTER ({there} AND a = b),
             min(n) FILTER ({there}) FROM ({rows})"
        ),
        |row| Ok((row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?)),
    )?;
    reading.refuse_large(all)?;
    if least.is_some_and(|least| least < 0.0) {
        return Err(Failure::new(format!(
            "`{table}` has amounts below 0, and a line cannot be less wide than nothing. Add a \
             step that leaves these rows out"
        )));
    }
    let found = reading.all(
        &format!(
            "SELECT least(a, b), greatest(a, b), sum(n) FROM ({rows}) WHERE {there} AND a <> b
             GROUP BY 1, 2 ORDER BY min(i) LIMIT {MOST_LINKS} + 1"
        ),
        |row| {
            let (a, b): (String, String) = (row.get(0)?, row.get(1)?);
            Ok((a, b, row.get::<_, f64>(2)?))
        },
    )?;
    if found.len() > MOST_LINKS {
        return Err(Failure::new(format!(
            "`{table}` has more than {}. Add a step that keeps the most important ones",
            counted(MOST_LINKS as u64, "link", "links")
        )));
    }
    if !found.iter().map(|(.., n)| 2.0 * n).sum::<f64>().is_finite() {
        return Err(Failure::new(format!(
            "the amounts in `{table}` are too large to add up"
        )));
    }
    let mut left_out: Vec<String> = without_value(all - own).into_iter().collect();
    if alone > 0 {
        let alone = counted(alone, "row that links", "rows that link");
        left_out.push(format!("{alone} something to itself left out"));
    }
    if found.iter().any(|(.., n)| *n == 0.0) {
        left_out.push("links with 0 not shown".to_owned());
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
    let links = there.map(|(a, b, n)| (number(a), number(b), n)).collect();
    Ok(Network {
        names,
        links,
        left_out,
    })
}

/// Of one: all its links together, how many these are, and with whom it has the most.
struct Total {
    value: f64,
    links: u64,
    most: (String, f64),
}

/// Those with the most, the largest first, and the links between them. The numbers of each one are
/// those of all its links, also to those that are not shown.
fn largest(names: Vec<String>, links: &[Link]) -> (Vec<String>, Vec<Link>, Vec<Total>) {
    let mut values = vec![(0.0, 0_u64); names.len()];
    let mut most: Vec<Option<(usize, f64)>> = vec![None; names.len()];
    for &(one, other, n) in links {
        for (own, with) in [(one, other), (other, one)] {
            values[own].0 += n;
            values[own].1 += 1;
            // Of two with as much, the names decide, so that the order of the rows does not matter.
            let is_more = most[own].is_none_or(|(before, least)| {
                n > least || (n == least && names[with] < names[before])
            });
            if is_more {
                most[own] = Some((with, n));
            }
        }
    }
    let mut order: Vec<usize> = (0..names.len()).collect();
    order.sort_by(|&one, &other| {
        let size = values[other].0.total_cmp(&values[one].0);
        size.then_with(|| names[one].cmp(&names[other]))
    });
    order.truncate(MOST);
    let mut now = vec![None; names.len()];
    for (place, old) in order.iter().enumerate() {
        now[*old] = Some(place);
    }
    let kept = links.iter().filter_map(|&(one, other, n)| {
        let (one, other) = (now[one]?, now[other]?);
        Some((one.min(other), one.max(other), n))
    });
    let mut kept: Vec<Link> = kept.collect();
    kept.sort_by_key(|&(one, other, _)| (one, other));
    let totals = order.iter().map(|&old| Total {
        value: values[old].0,
        links: values[old].1,
        most: most[old]
            .map(|(with, n)| (names[with].clone(), n))
            .unwrap_or_default(),
    });
    let totals = totals.collect();
    (
        order.iter().map(|&old| names[old].clone()).collect(),
        kept,
        totals,
    )
}

/// The groups of `with`, and which one each name has.
fn groups(reading: &Reading<'_>, names: &[String]) -> Result<(Vec<String>, Vec<usize>), Failure> {
    let table = reading.other();
    let called = visible(&table.called);
    let column = |setting: &str| table.column(reading.show.text(setting).unwrap_or_default());
    let (name, by) = (column("name")?, column("by")?);
    let wanted: Vec<String> = names.iter().map(|name| quote(name)).collect();
    // The groups come as in the table, so that a colour stays the same when the amounts change.
    let own = reading.all(
        &format!(
            "SELECT w, min(g), max(g) FROM (
                 SELECT row_number() OVER () AS i, {} AS w, {} AS g FROM {}
             ) WHERE list_contains([{}]::VARCHAR[], w) GROUP BY w ORDER BY min(i)",
            name.words(),
            by.words(),
            table.from,
            wanted.join(", ")
        ),
        |row| {
            let ends: (Option<String>, Option<String>) = (row.get(1)?, row.get(2)?);
            Ok((row.get::<_, String>(0)?, ends))
        },
    )?;
    let mut all: Vec<(String, usize)> = Vec::new();
    for (_, (group, _)) in &own {
        if let Some(group) = group
            .as_ref()
            .filter(|group| all.iter().all(|(one, _)| one != *group))
        {
            all.push((group.clone(), 0));
        }
    }
    let own: HashMap<String, (Option<String>, Option<String>)> = own.into_iter().collect();
    let mut group_of = Vec::new();
    for one in names {
        let (name, by, one_called) = (visible(&name.name), visible(&by.name), visible(one));
        let group = match own.get(one) {
            None => {
                return Err(Failure::new(format!(
                    "`{called}` has no row where `{name}` is `{one_called}`. Each one with a link \
                     needs a group"
                )));
            }
            Some((Some(first), Some(last))) if first == last => first,
            Some((Some(first), Some(last))) => {
                let (first, last) = (visible(first), visible(last));
                return Err(Failure::new(format!(
                    "`{one_called}` has more than one `{by}` in `{called}`, such as `{first}` and \
                     `{last}`, and each one can only have one colour"
                )));
            }
            Some(_) => {
                return Err(Failure::new(format!(
                    "`{by}` in `{called}` is empty for `{one_called}`. Each one with a link needs \
                     a group"
                )));
            }
        };
        let at = all.iter().position(|(known, _)| known == group);
        let at = at.expect("all groups are in it");
        all[at].1 += 1;
        group_of.push(at);
    }
    if all.len() <= MOST_GROUPS {
        return Ok((all.into_iter().map(|(name, _)| name).collect(), group_of));
    }
    // The largest ones keep their colour.
    let mut by_size: Vec<usize> = (0..all.len()).collect();
    by_size.sort_by_key(|one| std::cmp::Reverse(all[*one].1));
    by_size.truncate(MOST_GROUPS - 1);
    by_size.sort_unstable();
    for group in &mut group_of {
        let kept = by_size.iter().position(|one| one == group);
        *group = kept.unwrap_or(MOST_GROUPS - 1);
    }
    let mut kept: Vec<String> = by_size.iter().map(|one| all[*one].0.clone()).collect();
    kept.push(format!("{} others", all.len() - kept.len()));
    Ok((kept, group_of))
}

type Spot = (f64, f64);

/// How often everybody moves a little.
const MOVES: usize = 400;
/// It begins in so many ways, and the one where the fewest lines cross is taken.
const TRIES: usize = 12;
/// What pulls everybody to the middle, or parts without a link would fly away.
const TO_MIDDLE: f64 = 0.12;
/// How much wider a chart is than high.
const WIDER: f64 = 1.8;
/// It may be so much stretched to fill its place.
const STRETCH: f64 = 1.5;

/// Where each one stands, from 0 to 1, to the right and down.
fn placed(many: usize, links: &[Link]) -> Vec<Spot> {
    let steps = (1..many.max(2)).filter(|step| {
        let (mut one, mut other) = (*step, many);
        while other > 0 {
            (one, other) = (other, one % other);
        }
        one == 1
    });
    let tries = steps.take(TRIES).map(|step| settled(many, links, step));
    let best = tries.min_by_key(|places| crossings(places, links));
    fitted(best.unwrap_or_else(|| vec![(0.0, 0.0); many]))
}

/// Everybody begins on a circle, `step` places from the one before, and moves until all is calm.
fn settled(many: usize, links: &[Link], step: usize) -> Vec<Spot> {
    let round = 1.0 + (many as f64).sqrt() / 2.0;
    let mut places: Vec<Spot> = (0..many)
        .map(|one| {
            // From -1 to 1 it is half of a circle, and the other half is that one turned around.
            let at = (one * step % many) as f64 / many as f64 * 2.0;
            let (half, side) = if at < 1.0 {
                (at, 1.0)
            } else {
                (at - 1.0, -1.0)
            };
            let t = 2.0 * half - 1.0;
            let long = 1.0 + t * t;
            (
                side * round * (1.0 - t * t) / long,
                side * round * 2.0 * t / long,
            )
        })
        .collect();
    for time in 0..MOVES {
        let mut pushed: Vec<Spot> = places
            .iter()
            .map(|(x, y)| (-x * TO_MIDDLE, -y * TO_MIDDLE))
            .collect();
        let mut push = |one: usize, other: usize, force: f64, (x, y): Spot| {
            pushed[one].0 += x * force;
            pushed[one].1 += y * force;
            pushed[other].0 -= x * force;
            pushed[other].1 -= y * force;
        };
        for one in 0..many {
            for other in one + 1..many {
                let way = away(places[one], places[other]);
                let far = way.0 * way.0 + way.1 * way.1;
                push(one, other, 1.0 / far.max(1e-6), way);
            }
        }
        for &(one, other, _) in links {
            let way = away(places[one], places[other]);
            let far = (way.0 * way.0 + way.1 * way.1).sqrt();
            push(one, other, -far, way);
        }
        // Less and less far, so that it comes to an end.
        let most = round / 4.0 * (1.0 - time as f64 / MOVES as f64);
        for ((x, y), (right, up)) in places.iter_mut().zip(pushed) {
            let far = (right * right + up * up).sqrt();
            let share = if far > most { most / far } else { 1.0 };
            *x += right * share;
            *y += up * share;
        }
    }
    places
}

fn away(one: Spot, other: Spot) -> Spot {
    (one.0 - other.0, one.1 - other.1)
}

/// How often two links cross each other.
fn crossings(places: &[Spot], links: &[Link]) -> usize {
    let side = |a: usize, b: usize, c: usize| {
        let (one, other) = (away(places[b], places[a]), away(places[c], places[a]));
        one.0 * other.1 > one.1 * other.0
    };
    let cross = |&&(a, b, _): &&Link, &(c, d, _): &Link| {
        let is_apart = a != c && a != d && b != c && b != d;
        is_apart && side(a, b, c) != side(a, b, d) && side(c, d, a) != side(c, d, b)
    };
    let all = links.iter().enumerate();
    all.map(|(i, one)| links[..i].iter().filter(|other| cross(other, one)).count())
        .sum()
}

/// Turned so that it is as wide as it can be, and as large as there is room.
fn fitted(places: Vec<Spot>) -> Vec<Spot> {
    let many = places.len() as f64;
    let sum = |of: fn(&Spot) -> f64| places.iter().map(of).sum::<f64>() / many;
    let middle = (sum(|one| one.0), sum(|one| one.1));
    let places: Vec<Spot> = places.iter().map(|one| away(*one, middle)).collect();
    // The direction in which they are the farthest apart.
    let sum = |of: fn(&Spot) -> f64| places.iter().map(of).sum::<f64>();
    let (a, b, c) = (sum(|p| p.0 * p.0), sum(|p| p.0 * p.1), sum(|p| p.1 * p.1));
    let largest = (a + c + ((a - c) * (a - c) + 4.0 * b * b).sqrt()) / 2.0;
    let (x, y) = match b.abs() > 1e-9 * (a + c) {
        true => (b, largest - a),
        false if a >= c => (1.0, 0.0),
        false => (0.0, 1.0),
    };
    let long = (x * x + y * y).sqrt();
    let (x, y) = (x / long, y / long);
    let turned: Vec<Spot> = places
        .iter()
        .map(|p| (p.0 * x + p.1 * y, p.1 * x - p.0 * y))
        .collect();
    let ends = |of: fn(&Spot) -> f64| {
        let (low, high) = turned
            .iter()
            .map(of)
            .fold((f64::INFINITY, f64::NEG_INFINITY), |(low, high), one| {
                (low.min(one), high.max(one))
            });
        ((low + high) / 2.0, high - low)
    };
    let (across, down) = (ends(|one| one.0), ends(|one| one.1));
    let fits = (1.0 / across.1).min(1.0 / (down.1 * WIDER)).min(1e9);
    let wide = (1.0 / across.1).min(fits * STRETCH);
    let high = (1.0 / down.1).min(fits * WIDER * STRETCH);
    // The largest one is on the left, however it was turned.
    let side = |place: f64| if place > 0.0 { -1.0 } else { 1.0 };
    let first = turned[0];
    let (left, up) = (side(first.0 - across.0), side(first.1 - down.0));
    turned
        .iter()
        .map(|one| {
            (
                0.5 + (one.0 - across.0) * wide * left,
                0.5 + (one.1 - down.0) * high * up,
            )
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parts::testing::{
        chart, close, expected, figure, figure_with, numbers, why_nothing,
    };

    const SHOW: &str = "network_graph, source = \"a\", target = \"b\", of = \"n\"";
    const WITH: &str = "network_graph, source = \"a\", target = \"b\", of = \"n\", with = \"e\", name = \"who\", by = \"shop\"";

    fn marks(figure: &Figure) -> (&[Knot], &[Stream]) {
        match &chart(figure).marks[0] {
            Mark::Links { knots, links } => (knots, links),
            other => panic!("{other:?}"),
        }
    }

    fn names(figure: &Figure) -> &[String] {
        match &chart(figure).up.kind {
            crate::parts::Kind::Words { words } => words,
            other => panic!("{other:?}"),
        }
    }

    fn between(knots: &[Knot], one: usize, other: usize) -> f64 {
        let (one, other) = (&knots[one], &knots[other]);
        let (x, y) = ((one.across - other.across) * WIDER, one.down - other.down);
        (x * x + y * y).sqrt()
    }

    /// Each link from both of its ends, `groupby` and `agg`.
    #[test]
    fn the_numbers_are_those_of_pandas() {
        let (sql, says) = expected("network_graph");
        let got = figure(&sql, SHOW).expect("a network");
        let (knots, links) = marks(&got);
        let order: Vec<&str> = says["names"]
            .as_array()
            .expect("names")
            .iter()
            .filter_map(|one| one.as_str())
            .collect();
        assert_eq!(names(&got), order);
        let values: Vec<f64> = knots.iter().map(|one| one.value).collect();
        assert_eq!(values, numbers(&says["weights"]));
        for (knot, many) in knots.iter().zip(numbers(&says["links"])) {
            assert_eq!(knot.said[1], Said::rows("Links", many as u64));
        }
        assert_eq!(links.len() as u64, says["all"].as_u64().expect("a number"));
        let sum: f64 = links.iter().map(|one| one.value).sum();
        assert!(close(sum, says["sum"].as_f64().expect("a number")));
        assert!(got.left_out.is_empty());

        // Each in the chart, none on another one, and friends closer than strangers.
        assert!(
            knots
                .iter()
                .all(|one| (0.0..=1.0).contains(&one.across) && (0.0..=1.0).contains(&one.down))
        );
        let (mut near, mut far) = (Vec::new(), Vec::new());
        for one in 0..knots.len() {
            for other in one + 1..knots.len() {
                let way = between(knots, one, other);
                assert!(way > 0.1, "{one} and {other}: {way}");
                match links
                    .iter()
                    .any(|link| (link.from, link.to) == (one, other))
                {
                    true => near.push(way),
                    false => far.push(way),
                }
            }
        }
        let average = |all: &[f64]| all.iter().sum::<f64>() / all.len() as f64;
        assert!(
            average(&near) * 1.7 < average(&far),
            "{} {}",
            average(&near),
            average(&far)
        );
        // The rows can come in any order, and it is always the same picture.
        let turned =
            figure(&format!("SELECT * FROM ({sql}) ORDER BY n, a"), SHOW).expect("a network");
        assert_eq!(turned, got);
    }

    #[test]
    fn a_link_counts_in_both_directions() {
        let sql = "FROM (VALUES ('Ana', 'Ben', 3), ('Ben', 'Ana', 4), ('Ben', 'Cai', 2), ('Cai', 'Cai', 9), ('Cai', 'Dia', 0), ('Eli', NULL, 1)) AS t(a, b, n)";
        let got = figure(sql, SHOW).expect("a network");
        let (knots, links) = marks(&got);
        assert_eq!(names(&got), ["Ben", "Ana", "Cai"]);
        assert_eq!(
            links
                .iter()
                .map(|one| (one.from, one.to, one.value))
                .collect::<Vec<_>>(),
            [(0, 1, 7.0), (0, 2, 2.0)]
        );
        assert_eq!(
            knots[0].said,
            [
                Said::number("n", 9.0),
                Said::rows("Links", 2),
                Said::number("Most with Ana", 7.0)
            ]
        );
        assert_eq!(
            got.now,
            [
                Said::words("Most", "Ben"),
                Said::number("n", 9.0),
                Said::rows("Links", 2)
            ]
        );
        assert_eq!(got.about, "n between a and b");
        assert_eq!(
            got.left_out,
            [
                "1 row without a value left out",
                "1 row that links something to itself left out",
                "links with 0 not shown"
            ]
        );
        // Without a number, rows count.
        let rows = figure(sql, "network_graph, source = \"a\", target = \"b\"").expect("a network");
        assert_eq!(marks(&rows).0[0].said[0], Said::rows("Rows", 3));
    }

    #[test]
    fn each_has_the_colour_of_its_group() {
        let sql = "SELECT 'p' || i AS a, 'p' || (i + 1) AS b, 1 AS n FROM range(8) AS r(i)";
        let shops =
            |shop: &str| format!("SELECT 'p' || i AS who, {shop} AS shop FROM range(20) AS r(i)");
        let got = figure_with(sql, &shops("'s' || (i % 2)"), WITH).expect("a network");
        assert_eq!(got.about, "n between a and b by shop");
        let series: Vec<&str> = chart(&got).series.iter().map(|one| &one.name[..]).collect();
        assert_eq!(series, ["s0", "s1"]);
        let (knots, _) = marks(&got);
        for (knot, name) in knots.iter().zip(names(&got)) {
            let other = knots
                .iter()
                .zip(names(&got))
                .find(|(_, one)| one.ends_with(&name[1..]) && *one != name);
            assert!(other.is_none());
            let even = |name: &str| name[1..].parse::<u32>().expect("a number") % 2;
            assert_eq!(
                knot.series == knots[0].series,
                even(name) == even(&names(&got)[0])
            );
        }
        let many = figure_with(sql, &shops("'s' || i"), WITH).expect("a network");
        let series: Vec<&str> = chart(&many)
            .series
            .iter()
            .map(|one| &one.name[..])
            .collect();
        assert_eq!(series.len(), 5);
        assert_eq!(series[4], "5 others");
        for (with, says) in [
            (
                "SELECT 'p1' AS who, 'x' AS shop",
                "`e` has no row where `who` is `p",
            ),
            (
                "SELECT 'p' || (i % 20) AS who, i // 20 AS shop FROM range(40) AS r(i)",
                "has more than one `shop` in `e`, such as `0` and `1`",
            ),
            (
                "SELECT 'p' || i AS who, NULL AS shop FROM range(20) AS r(i)",
                "`shop` in `e` is empty for `p",
            ),
        ] {
            let why = figure_with(sql, with, WITH).expect_err(says);
            assert!(why.contains(says), "{why}");
        }
    }

    #[test]
    fn little_and_much_data_is_said() {
        for (rows, says) in [
            (
                "SELECT 'x' AS a, 'y' AS b, 1 AS n WHERE false",
                "nothing to draw",
            ),
            ("SELECT NULL AS a, NULL AS b, 1 AS n", "nothing is linked"),
            ("SELECT 'x' AS a, 'x' AS b, 1 AS n", "nothing is linked"),
        ] {
            let got = figure(rows, SHOW).expect(rows);
            assert!(why_nothing(&got).contains(says), "{}", why_nothing(&got));
        }
        let two = figure("SELECT repeat('w', 3000) AS a, 'y' AS b, 1 AS n", SHOW).expect("two");
        assert!(
            marks(&two)
                .0
                .iter()
                .all(|one| one.down == 0.5 && (one.across == 0.0 || one.across == 1.0)),
            "{:?}",
            marks(&two).0
        );
        let why =
            figure("SELECT 'x' AS a, 'y' AS b, -1 AS n", SHOW).expect_err("less than nothing");
        assert!(why.starts_with("`t` has amounts below 0"), "{why}");
        let why = figure(
            "SELECT i AS a, 1.7e308 AS n, 'y' AS b FROM range(3) AS r(i)",
            SHOW,
        )
        .expect_err("too large");
        assert!(why.contains("too large to add up"), "{why}");
        // Everybody with everybody else, and more links than anybody can see.
        let many = "SELECT i AS a, j AS b, 1 + i % 7 AS n FROM range(130) AS r(i), range(130) AS s(j) WHERE i < j";
        let got = figure(many, SHOW).expect("a network");
        assert_eq!(names(&got).len(), MOST);
        assert_eq!(got.left_out, ["90 others with less n not shown"]);
        assert!(
            marks(&got)
                .0
                .iter()
                .all(|one| one.across.is_finite() && one.down.is_finite())
        );
        let why = figure(
            "SELECT i AS a, i + 1 AS b, 1 AS n FROM range(10001) AS r(i)",
            SHOW,
        )
        .expect_err("too many");
        assert!(why.starts_with("`t` has more than 10,000 links"), "{why}");
        // Pairs that have nothing to do with each other.
        let pairs = figure(
            "SELECT 'l' || i AS a, 'r' || i AS b, 1 AS n FROM range(20) AS r(i)",
            SHOW,
        )
        .expect("pairs");
        assert_eq!(marks(&pairs).1.len(), 20);
    }

    #[test]
    fn groups_need_all_three_settings() {
        for (show, says) in [
            ("with = \"e\"", "needs `name` and `by` too"),
            ("by = \"shop\"", "has `name` or `by` but no `with`"),
        ] {
            let why = figure_with(
                "SELECT 'x' AS a, 'y' AS b, 1 AS n",
                "SELECT 1 AS who, 2 AS shop",
                &format!("{SHOW}, {show}"),
            )
            .expect_err(show);
            assert!(why.contains(says), "{why}");
        }
    }
}
