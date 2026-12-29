//! What a whole is made of, as a ring or as boxes.

use super::bar_chart::NOTHING;
use super::comparing::{Slice, Tile};
use super::figure::{Axis, Body, Chart, Colour, Figure, Mark, Said, Series};
use super::ranking::{BY, OF, Ranked};
use super::reading::Reading;
use super::{FROM, Group, NO_CLASH, Part, look};
use crate::approval::visible;
use crate::run::Failure;

pub(super) const DONUT: Part = Part {
    name: "donut_chart",
    title: "Donut chart",
    group: Group::Compare,
    about: "A ring with the share of each group, the largest one first. Take it for a whole with \
            two to five parts. More than five become `Other`, and `horizontal_bar_chart` shows them better.",
    settings: &[FROM, BY, OF],
    example: r#"show = { part = "donut_chart", from = "orders", by = "drink" }"#,
    looks: &[look::SHARES],
    clash: NO_CLASH,
    count: donut,
};

pub(super) const TREEMAP: Part = Part {
    name: "treemap",
    title: "Treemap",
    group: Group::Compare,
    about: "A box for each group, as large as its share of the whole. Take it for a whole with \
            more parts than a `donut_chart` can show. Very small ones become `Other`.",
    settings: &[FROM, BY, OF],
    example: r#"show = { part = "treemap", from = "sales", by = "product", of = "euros" }"#,
    looks: &[look::SHARES],
    clash: NO_CLASH,
    count: treemap,
};

const MOST_SLICES: usize = 5;
const MOST_TILES: usize = 12;
/// Of the whole. The name of a smaller box could not be read.
const SMALLEST: f64 = 0.01;

/// Groups that are shares of a whole. All after the first `kept` are `rest`.
struct Shares {
    ranked: Ranked,
    all: f64,
    rest: Option<Rest>,
}

struct Rest {
    name: &'static str,
    value: f64,
    said: Vec<Said>,
}

fn donut(reading: &Reading<'_>) -> Result<Figure, Failure> {
    let kept = |ranked: &Ranked, _| match ranked.all as usize > MOST_SLICES {
        true => MOST_SLICES - 1,
        false => MOST_SLICES,
    };
    let shares = match shares(reading, MOST_SLICES, kept)? {
        Ok(shares) => shares,
        Err(nothing) => return Ok(nothing),
    };
    let ranked = &shares.ranked;
    let mut names: Vec<String> = ranked.shown.iter().map(|one| one.name.clone()).collect();
    let mut series = Series::all(&names);
    let slices = ranked.shown.iter().enumerate().map(|(series, one)| Slice {
        series,
        value: one.value,
        said: ranked.said(one.value, one.rows),
    });
    let mut slices: Vec<Slice> = slices.collect();
    if let Some(rest) = shares.rest {
        names.push(rest.name.to_owned());
        series.push(Series::new(rest.name, Colour::Grey));
        slices.push(Slice {
            series: slices.len(),
            value: rest.value,
            said: rest.said,
        });
    }
    Ok(Figure {
        about: ranked.about(),
        left_out: ranked.left_out(true),
        now: ranked.now(),
        body: Body::Chart(Chart {
            marks: vec![Mark::Slices {
                slices,
                all: shares.all,
                name: ranked.what.clone(),
            }],
            ..Chart::new(Axis::words(Vec::new()), Axis::words(Vec::new()), series)
        }),
    })
}

fn treemap(reading: &Reading<'_>) -> Result<Figure, Failure> {
    let kept = |ranked: &Ranked, all: f64| {
        let is_large = |one: &&super::ranking::One| one.value >= all * SMALLEST;
        let large = ranked.shown.iter().take_while(is_large).count();
        // One small one alone says more with its own name.
        match ranked.all as usize - large {
            0 | 1 if ranked.least > 0.0 => ranked.all as usize,
            // One box for everything would say nothing.
            _ if large == 0 => MOST_TILES,
            _ => large,
        }
        .min(MOST_TILES)
    };
    let shares = match shares(reading, MOST_TILES, kept)? {
        Ok(shares) => shares,
        Err(nothing) => return Ok(nothing),
    };
    let ranked = &shares.ranked;
    let mut names: Vec<String> = ranked.shown.iter().map(|one| one.name.clone()).collect();
    let largest = ranked.shown.first().map_or(1.0, |one| one.value);
    let tiles = ranked.shown.iter().enumerate().map(|(up, one)| Tile {
        up,
        value: one.value,
        strength: one.value / largest,
        is_rest: false,
        said: ranked.said(one.value, one.rows),
    });
    let mut tiles: Vec<Tile> = tiles.collect();
    let mut left_out = ranked.left_out(true);
    match shares.rest {
        // Something without any size cannot be drawn.
        Some(rest) if rest.value == 0.0 => left_out.push("those with 0 not shown".to_owned()),
        Some(rest) => {
            names.push(rest.name.to_owned());
            tiles.push(Tile {
                up: tiles.len(),
                value: rest.value,
                strength: (rest.value / largest).min(1.0),
                is_rest: true,
                said: rest.said,
            });
        }
        None => {}
    }
    Ok(Figure {
        about: ranked.about(),
        left_out,
        now: ranked.now(),
        body: Body::Chart(Chart {
            marks: vec![Mark::Tiles { series: 0, tiles }],
            ..Chart::new(
                Axis::words(Vec::new()),
                Axis::words(names),
                Series::all(std::slice::from_ref(&ranked.what)),
            )
        }),
    })
}

/// `kept` says how many groups keep their own name. Without any shares, there is a figure that
/// says why.
fn shares(
    reading: &Reading<'_>,
    most: usize,
    kept: impl Fn(&Ranked, f64) -> usize,
) -> Result<Result<Shares, Figure>, Failure> {
    let Some(mut ranked) = Ranked::new(reading, most as u64)? else {
        return Ok(Err(Figure::nothing(NOTHING)));
    };
    let by = visible(&ranked.by);
    if ranked.least < 0.0 {
        return Err(Failure::new(format!(
            "a share of a whole cannot be below zero, and some of `{by}` are. Use `horizontal_bar_chart` or \
             `waterfall_chart`"
        )));
    }
    let Some(all) = ranked.whole else {
        return Err(Failure::new(format!(
            "the numbers of `{by}` are too large to add up"
        )));
    };
    if all == 0.0 {
        let why = "All of them are 0, so none has a share.";
        return Ok(Err(Figure::nothing(why)));
    }
    let kept = kept(&ranked, all).min(ranked.shown.len());
    ranked.shown.truncate(kept);
    let others = ranked.all - kept as u64;
    let rest = match others {
        0 => None,
        _ => {
            let (value, rows) = ranked.rest(reading, kept)?;
            let mut said = ranked.said(value, rows);
            said.push(Said::rows("Groups", others));
            let is_taken = ranked.shown.iter().any(|one| one.name == "Other");
            Some(Rest {
                name: if is_taken { "All others" } else { "Other" },
                value,
                said,
            })
        }
    };
    Ok(Ok(Shares { ranked, all, rest }))
}

#[cfg(test)]
mod tests {
    use crate::parts::testing::{chart, close, expected, figure, numbers, why_nothing};
    use crate::parts::{Colour, Figure, Kind, Mark, Said, Slice, Tile};

    fn slices(figure: &Figure) -> (&[Slice], f64) {
        match &chart(figure).marks[0] {
            Mark::Slices { slices, all, .. } => (slices, *all),
            other => panic!("{other:?}"),
        }
    }

    fn tiles(figure: &Figure) -> (&[String], &[Tile]) {
        let Kind::Words { words } = &chart(figure).up.kind else {
            panic!("no words")
        };
        match &chart(figure).marks[0] {
            Mark::Tiles { tiles, .. } => (words, tiles),
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn they_have_the_same_shares_as_pandas() {
        let (sql, says) = expected("groups");
        let sums = numbers(&says["ranked_sums"]);
        let got = figure(&sql, "donut_chart, by = \"drink\", of = \"cups\"").expect("a donut");
        let (ring, all) = slices(&got);
        assert!(close(all, sums.iter().sum()));
        let map = figure(&sql, "treemap, by = \"drink\", of = \"cups\"").expect("a treemap");
        let (names, boxes) = tiles(&map);
        assert_eq!(serde_json::json!(names), says["ranked"]);
        for ((slice, tile), sum) in ring.iter().zip(boxes).zip(&sums) {
            assert!(close(slice.value, *sum) && close(tile.value, *sum));
            assert!(close(tile.strength, sum / sums[0]));
        }
        assert_eq!((ring.len(), boxes.len()), (sums.len(), sums.len()));
    }

    #[test]
    fn a_ring_has_at_most_five_parts() {
        let sql = "SELECT 'g' || i AS g, 10 - i AS n FROM range(7) AS r(i)";
        let got = figure(sql, "donut_chart, by = \"g\", of = \"n\"").expect("a donut");
        let names: Vec<&str> = chart(&got).series.iter().map(|one| &one.name[..]).collect();
        assert_eq!(names, ["g0", "g1", "g2", "g3", "Other"]);
        assert_eq!(chart(&got).series[4].colour, Colour::Grey);
        let rest = &slices(&got).0[4];
        assert_eq!(rest.value, 6.0 + 5.0 + 4.0);
        assert_eq!(
            rest.said,
            [Said::part("n", 15.0, 49.0, "all"), Said::rows("Groups", 3)]
        );
        assert!(got.left_out.is_empty());
        let five = format!("{sql} WHERE i < 5");
        let got = figure(&five, "donut_chart, by = \"g\"").expect("a donut");
        assert_eq!(slices(&got).0.len(), 5);
        assert_eq!(chart(&got).series[4].name, "g4");
        // The table can have a group that is called like that.
        let own = sql.replace("'g' || i", "CASE i WHEN 0 THEN 'Other' ELSE 'g' || i END");
        let got = figure(&own, "donut_chart, by = \"g\", of = \"n\"").expect("a donut");
        assert_eq!(chart(&got).series[4].name, "All others");
    }

    #[test]
    fn small_boxes_become_one() {
        let sql =
            "FROM (VALUES ('Coffee', 900), ('Tea', 90), ('a', 5), ('b', 4), ('c', 1)) AS t(g, n)";
        let show = "treemap, by = \"g\", of = \"n\"";
        let got = figure(sql, show).expect("a treemap");
        assert_eq!(tiles(&got).0, ["Coffee", "Tea", "Other"]);
        let rest = &tiles(&got).1[2];
        assert!(rest.is_rest && rest.value == 10.0);
        // One alone keeps its name.
        let one = "FROM (VALUES ('Coffee', 900), ('a', 5)) AS t(g, n)";
        assert_eq!(tiles(&figure(one, show).expect("two")).0, ["Coffee", "a"]);
        let none = "FROM (VALUES ('Coffee', 900), ('a', 0), ('b', 0)) AS t(g, n)";
        let got = figure(none, show).expect("one");
        assert_eq!(tiles(&got).0, ["Coffee"]);
        assert_eq!(got.left_out, ["those with 0 not shown"]);
        let many = "SELECT i AS g, 1 AS n FROM range(40) AS r(i)";
        let got = figure(many, show).expect("many");
        assert_eq!((tiles(&got).0.len(), tiles(&got).1[12].value), (13, 28.0));
    }

    /// Each is below the size at which a box is worth its name, but one large box says nothing.
    #[test]
    fn many_equal_boxes_do_not_all_become_one() {
        let sql = "SELECT i AS g, 1 AS n FROM range(200) AS r(i)";
        let got = figure(sql, "treemap, by = \"g\", of = \"n\"").expect("a chart");
        let Mark::Tiles { tiles, .. } = &chart(&got).marks[0] else {
            panic!("{got:?}");
        };
        assert_eq!((tiles.len(), tiles[12].value), (13, 188.0));
        assert!(!got.now.is_empty());
    }

    #[test]
    fn what_has_no_shares_is_said() {
        for part in ["donut_chart", "treemap"] {
            let show = format!("{part}, by = \"g\", of = \"n\"");
            let less = "FROM (VALUES ('a', 3), ('b', -1)) AS t(g, n)";
            let why = figure(less, &show).expect_err("below zero");
            assert!(
                why.contains("cannot be below zero, and some of `g` are"),
                "{why}"
            );
            let zero = figure("SELECT 'a' AS g, 0 AS n", &show).expect("nothing");
            assert_eq!(
                why_nothing(&zero),
                "All of them are 0, so none has a share."
            );
            let none = figure("SELECT 'a' AS g, NULL::INTEGER AS n", &show).expect("nothing");
            assert!(why_nothing(&none).starts_with("There is nothing"));
            let large = "SELECT i AS g, 1.7e308 AS n FROM range(2) AS r(i)";
            let why = figure(large, &show).expect_err("too large");
            assert!(why.contains("too large to add up"), "{why}");
        }
    }
}
