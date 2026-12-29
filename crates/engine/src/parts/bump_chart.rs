//! Which group is ahead at each place, and how that changes.

use std::cmp::Ordering;
use std::collections::BTreeMap;

use super::bar_chart::NOTHING;
use super::comparing::Rank;
use super::figure::{Answers, Axis, Body, Chart, Colour, Figure, Mark, Said, Series};
use super::reading::{Reading, counted};
use super::rows::{
    Parts, Rows, Scale, TAKE_IF_MANY, Taken, Wanted, described, groups_not_shown, names, number_of,
    parts, position,
};
use super::{FROM, Group, NO_CLASH, Part, Setting, Takes};
use crate::approval::visible;
use crate::duck::table::Column;
use crate::run::Failure;

pub(super) const PART: Part = Part {
    name: "bump_chart",
    title: "Bump chart",
    group: Group::Time,
    about: "Who is ahead, and how the places change: a line for each group through its place, with \
            the largest number on top. Only the group that climbed most and the one that fell most \
            have a colour. If two have the same number, the one that was ahead before stays ahead.",
    settings: &[
        FROM,
        Setting::needed(
            "across",
            Takes::Column,
            "the column that goes from left to right, mostly months or years",
        ),
        Setting::needed(
            "by",
            Takes::Column,
            "the column with the groups, one line each. Of more than 12, those with the largest \
             numbers are shown",
        ),
        Setting::needed("of", Takes::Numbers, "the column with the numbers"),
        TAKE_IF_MANY,
    ],
    example: r#"show = { part = "bump_chart", from = "sales", across = "month", by = "drink", of = "cups" }"#,
    looks: &[&[
        "colours", "names", "order", "across", "format", "legend", "opacity",
    ]],
    clash: NO_CLASH,
    count,
};

const MOST_GROUPS: usize = 12;
const WANTED: Wanted<'static> = Wanted {
    across: Some("across"),
    of: Some("of"),
    scale: Scale::TimeAndNumbers,
    ..Wanted::NONE
};
/// The places of the series.
const CLIMBED: usize = 0;
const FELL: usize = 1;
const REST: usize = 2;
/// Of more places, one could not tell the lines apart.
const MOST_PLACES: usize = 60;

fn count(reading: &Reading<'_>) -> Result<Figure, Failure> {
    let by = reading.column("by")?;
    let take = reading.show.text("take");
    let all = names(reading, by)?;
    let shown = match all.len() > MOST_GROUPS {
        true => largest(reading, by, take.unwrap_or("sum"))?,
        false => all.iter().map(|(name, _)| name.clone()).collect(),
    };
    // A group that is not shown is no row without a value.
    let place = format!(
        "CASE WHEN {} IS NOT NULL THEN coalesce({}, -1) END",
        by.words(),
        position(by, &shown)
    );
    let rows = Rows::new(
        reading,
        Parts {
            group: (place, shown.clone()),
            ..parts(reading, WANTED)?
        },
    )?;
    let rows = Rows {
        sql: format!("SELECT * FROM ({}) WHERE s >= 0", rows.placed()),
        ..rows
    };
    if take.is_none() {
        rows.refuse_twice(reading, "across")?;
    }
    refuse_long(reading, &rows)?;
    let taken = rows.taken(reading, take.unwrap_or("sum"))?;
    let taken = taken.into_iter().filter(|one| one.value.is_some());
    let mut lines = lines(taken.collect(), shown.len());
    if lines.iter().all(|line| line.points.is_empty()) {
        return Ok(Figure::nothing(NOTHING));
    }

    let what = described(Some(&reading.column("of")?.name), take);
    let end = lines
        .iter()
        .filter_map(|line| line.last())
        .map(|last| last.0);
    let end = end.fold(f64::MIN, f64::max);
    let is_there = |line: &Climb| line.last().is_some_and(|last| last.0 == end);
    let mut left_out = rows.left_out();
    if all.len() > shown.len() {
        left_out.push(format!(
            "{}, and the places are without them",
            groups_not_shown(all.len(), shown.len())
        ));
    }
    let gone: Vec<&Climb> = lines.iter().filter(|line| !is_there(line)).collect();
    match &gone[..] {
        [] => {}
        [one] => left_out.push(format!(
            "{} has no number at the end, so its name is only in the box",
            visible(&shown[one.group])
        )),
        several => left_out.push(format!(
            "{} have no number at the end, so their names are only in the box",
            counted(several.len() as u64, "group", "groups")
        )),
    }
    // The names stand beside the ends of the lines.
    lines.sort_by_key(|line| (!is_there(line), line.last().map(|last| last.1)));
    let climber = most(&lines, Climb::climbed);
    let faller = most(&lines, |line| -line.climbed());
    let now = match climber {
        Some(i) => {
            let line = &lines[i];
            let (first, last) = (line.points[0].1, line.last().map_or(0, |last| last.1));
            let words = format!("from {} to {}", ordinal(first), ordinal(last));
            vec![
                Said::words(&shown[line.group], &words),
                Said::number(&what, line.last_value()),
            ]
        }
        None => vec![
            Said::words("First", &shown[lines[0].group]),
            Said::number(&what, lines[0].last_value()),
        ],
    };
    let mut marks = [CLIMBED, FELL, REST].map(|series| (series, Vec::new()));
    let names = lines.iter().map(|line| shown[line.group].clone()).collect();
    for (up, line) in lines.into_iter().enumerate() {
        let series = match up {
            up if climber == Some(up) => CLIMBED,
            up if faller == Some(up) => FELL,
            _ => REST,
        };
        marks[series].1.push(Rank {
            up,
            said: line.said(&what, take),
            points: line.points,
        });
    }
    let marks = marks.into_iter().filter(|(_, ranks)| !ranks.is_empty());
    Ok(Figure {
        about: format!("place of each {} by {what}, 1 has the most", by.name),
        left_out,
        now,
        body: Body::Chart(Chart {
            answers: Answers::Nearest,
            marks: marks
                .map(|(series, ranks)| Mark::Ranks { series, ranks })
                .collect(),
            ..Chart::new(
                rows.across,
                Axis::words(names),
                vec![
                    Series::new("Climbed most", Colour::Blue),
                    Series::new("Fell most", Colour::Orange),
                    Series::new("The rest", Colour::Grey),
                ],
            )
        }),
    })
}

/// The groups with the largest numbers, in the order of these.
fn largest(reading: &Reading<'_>, by: &Column, take: &str) -> Result<Vec<String>, Failure> {
    let place = parts(reading, WANTED)?;
    let sql = format!(
        "SELECT w FROM (
             SELECT w, {} AS v FROM (SELECT {} AS w, {} AS p, {} AS n FROM {})
             WHERE w IS NOT NULL AND p IS NOT NULL GROUP BY w, p
         ) GROUP BY w ORDER BY max(v) DESC NULLS LAST, w LIMIT {MOST_GROUPS}",
        number_of(take),
        by.words(),
        place.place.0,
        place.number,
        reading.from()
    );
    reading.all(&sql, |row| row.get(0))
}

fn refuse_long(reading: &Reading<'_>, rows: &Rows) -> Result<(), Failure> {
    let places: usize = reading.one(
        &format!("SELECT count(DISTINCT p) FROM ({})", rows.placed()),
        |row| row.get(0),
    )?;
    if places <= MOST_PLACES {
        return Ok(());
    }
    Err(Failure::new(format!(
        "`{}` in `{}` has {places} different values, and there is room for {MOST_PLACES}. Add a \
         step that puts several together, such as one row for each month",
        visible(&reading.column("across")?.name),
        visible(&reading.table().called),
    )))
}

/// One group on its way.
struct Climb {
    group: usize,
    points: Vec<(f64, usize)>,
    /// Its number at each of them, from how many rows that is, and how many groups are there.
    values: Vec<(f64, u64, usize)>,
}

impl Climb {
    fn last(&self) -> Option<&(f64, usize)> {
        self.points.last()
    }

    fn last_value(&self) -> f64 {
        self.values.last().map_or(0.0, |last| last.0)
    }

    /// By how many places, or below zero for a fall.
    fn climbed(&self) -> i64 {
        let ends = self.points.first().zip(self.points.last());
        ends.map_or(0, |(first, last)| first.1 as i64 - last.1 as i64)
    }

    fn said(&self, what: &str, take: Option<&str>) -> Vec<Vec<Said>> {
        let each = self.points.iter().zip(&self.values);
        let each = each.map(|((_, place), (value, rows, all))| {
            let mut said = vec![
                Said::words("Place", &format!("{place} of {all}")),
                Said::number(what, *value),
            ];
            // Of a sum nobody asks from how many rows it is, but of an average.
            if take.is_some_and(|take| take != "sum") {
                said.push(Said::rows("Rows", *rows));
            }
            said
        });
        each.collect()
    }
}

/// Who is where at each place, from left to right.
fn lines(taken: Vec<Taken>, groups: usize) -> Vec<Climb> {
    let mut lines: Vec<Climb> = (0..groups)
        .map(|group| Climb {
            group,
            points: Vec::new(),
            values: Vec::new(),
        })
        .collect();
    let mut places: Vec<(f64, Vec<Taken>)> = Vec::new();
    let mut taken = taken;
    taken.sort_by(|one, other| {
        let place = one.place.total_cmp(&other.place);
        place.then(one.group.cmp(&other.group))
    });
    for one in taken {
        match places.last_mut() {
            Some((at, there)) if *at == one.place => there.push(one),
            _ => places.push((one.place, vec![one])),
        }
    }
    let mut before: BTreeMap<usize, usize> = BTreeMap::new();
    for (at, mut there) in places {
        there.sort_by(|one, other| {
            let more = other.value.partial_cmp(&one.value);
            let place = |one: &Taken| before.get(&one.group).copied().unwrap_or(usize::MAX);
            more.unwrap_or(Ordering::Equal)
                .then(place(one).cmp(&place(other)))
        });
        let all = there.len();
        for (i, one) in there.into_iter().enumerate() {
            before.insert(one.group, i + 1);
            let line = &mut lines[one.group];
            line.points.push((at, i + 1));
            line.values
                .push((one.value.unwrap_or_default(), one.rows, all));
        }
    }
    lines.retain(|line| !line.points.is_empty());
    lines
}

/// Which line has the most of something, if any has it at all. Of several, the first one.
fn most(lines: &[Climb], of: impl Fn(&Climb) -> i64) -> Option<usize> {
    let mut best = None;
    for (i, line) in lines.iter().enumerate() {
        let own = of(line);
        if own > best.map_or(0, |(_, most)| most) {
            best = Some((i, own));
        }
    }
    best.map(|(i, _)| i)
}

/// `1st`, `2nd`, `11th`
fn ordinal(place: usize) -> String {
    let end = match (place % 10, place % 100) {
        (_, 11..=13) => "th",
        (1, _) => "st",
        (2, _) => "nd",
        (3, _) => "rd",
        _ => "th",
    };
    format!("{place}{end}")
}

#[cfg(test)]
mod tests {
    use crate::parts::testing::{chart, figure, why_nothing};
    use crate::parts::{Figure, Kind, Mark, Said};

    const SHOW: &str = "bump_chart, across = \"m\", by = \"g\", of = \"n\"";
    const SALES: &str = "FROM (VALUES
        ('Jan', 'Tea', 9), ('Jan', 'Milk', 7), ('Jan', 'Iced', 1), ('Jan', 'Mocha', 3),
        ('Feb', 'Tea', 8), ('Feb', 'Milk', 7), ('Feb', 'Iced', 7), ('Feb', 'Mocha', 2),
        ('Mar', 'Tea', 2), ('Mar', 'Milk', 7), ('Mar', 'Iced', 9), ('Mar', 'Mocha', 3)) AS t(m, g, n)";

    /// The name of a line, its series, and its places.
    type Own = (String, usize, Vec<(f64, usize)>);

    fn lines(figure: &Figure) -> Vec<Own> {
        let Kind::Words { words } = &chart(figure).up.kind else {
            panic!("no words")
        };
        let marks = chart(figure).marks.iter().flat_map(|mark| match mark {
            Mark::Ranks { series, ranks } => ranks
                .iter()
                .map(|one| (words[one.up].clone(), *series, one.points.clone()))
                .collect::<Vec<_>>(),
            other => panic!("{other:?}"),
        });
        let mut lines: Vec<_> = marks.collect();
        lines.sort_by_key(|(_, _, points)| points.last().map(|(_, place)| *place));
        lines
    }

    #[test]
    fn only_the_climber_and_the_faller_have_a_colour() {
        let got = figure(SALES, SHOW).expect("lines");
        let line = |name: &str, series: usize, places: [usize; 3]| {
            let points = places.into_iter().enumerate();
            let points = points.map(|(at, place)| (at as f64, place)).collect();
            (name.to_owned(), series, points)
        };
        // Milk was ahead of the iced one in January, so it stays ahead with as much in February.
        let wanted = [
            line("Iced", 0, [4, 3, 1]),
            line("Milk", 2, [2, 2, 2]),
            line("Mocha", 2, [3, 4, 3]),
            line("Tea", 1, [1, 1, 4]),
        ];
        assert_eq!(lines(&got), wanted);
        let names: Vec<&str> = chart(&got).series.iter().map(|one| &one.name[..]).collect();
        assert_eq!(names, ["Climbed most", "Fell most", "The rest"]);
        assert_eq!(got.about, "place of each g by n, 1 has the most");
        let now = [
            Said::words("Iced", "from 4th to 1st"),
            Said::number("n", 9.0),
        ];
        assert_eq!(got.now, now);
        assert!(got.left_out.is_empty());
        let Mark::Ranks { ranks, .. } = &chart(&got).marks[0] else {
            panic!("no lines")
        };
        assert_eq!(
            ranks[0].said[0],
            [Said::words("Place", "4 of 4"), Said::number("n", 1.0)]
        );
    }

    #[test]
    fn who_is_missing_has_no_place_and_a_gap() {
        let sql = "FROM (VALUES (1, 'a', 1), (1, 'b', 2), (2, 'b', 5), (3, 'a', -1), (3, 'b', -2),
                   (3, NULL, 9), (2, 'a', NULL)) AS t(m, g, n)";
        let got = figure(sql, SHOW).expect("lines");
        assert_eq!(
            lines(&got),
            [
                ("a".to_owned(), 0, vec![(1.0, 2), (3.0, 1)]),
                ("b".to_owned(), 1, vec![(1.0, 1), (2.0, 1), (3.0, 2)]),
            ]
        );
        assert_eq!(got.left_out, ["2 rows without a value left out"]);
        let gone = "FROM (VALUES (1, 'a', 1), (1, 'b', 2), (2, 'b', 5)) AS t(m, g, n)";
        let got = figure(gone, SHOW).expect("lines");
        assert_eq!(
            got.left_out,
            ["a has no number at the end, so its name is only in the box"]
        );
        assert_eq!(got.now, [Said::words("First", "b"), Said::number("n", 5.0)]);
    }

    #[test]
    fn of_many_groups_those_with_the_largest_numbers_are_there() {
        let sql = "SELECT m, 'g' || i AS g, CASE WHEN m = 1 THEN i ELSE 100 - i END AS n
                   FROM range(20) AS r(i), range(1, 3) AS s(m)";
        let got = figure(sql, SHOW).expect("lines");
        let all = lines(&got);
        assert_eq!(all.len(), 12);
        // Each one that is shown has its place among those that are shown.
        assert_eq!(all[0].2, [(1.0, 12), (2.0, 1)]);
        assert_eq!(
            got.left_out,
            ["8 more groups not shown, and the places are without them"]
        );
    }

    #[test]
    fn several_rows_at_one_place_need_to_be_put_together() {
        let sql = "FROM (VALUES (1, 'a', 1), (1, 'a', 2), (1, 'b', 2)) AS t(m, g, n)";
        let why = figure(sql, SHOW).expect_err("twice");
        assert!(why.contains("Say with `take`"), "{why}");
        let got = figure(sql, &format!("{SHOW}, take = \"sum\"")).expect("one place");
        assert_eq!(lines(&got)[0], ("a".to_owned(), 2, vec![(1.0, 1)]));
        let many = "SELECT i AS m, 'a' AS g, 1 AS n FROM range(61) AS r(i)";
        let why = figure(many, SHOW).expect_err("too many");
        assert_eq!(
            why,
            "`m` in `t` has 61 different values, and there is room for 60. Add a step that puts \
             several together, such as one row for each month"
        );
    }

    #[test]
    fn no_rows_are_no_mistake_and_long_names_stay_whole() {
        for none in [
            "SELECT 1 AS m, 'a' AS g, 1 AS n WHERE false",
            "SELECT 1 AS m, 'a' AS g, NULL::INTEGER AS n",
        ] {
            let got = figure(none, SHOW).expect("nothing");
            assert!(why_nothing(&got).starts_with("There is nothing"));
        }
        let long = "SELECT 1 AS m, repeat('long ', 100) AS g, 1 AS n";
        let got = figure(long, SHOW).expect("one");
        assert_eq!(lines(&got)[0].0.len(), 500);
    }
}
