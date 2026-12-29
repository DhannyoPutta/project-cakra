//! Where a price began and ended, and how far it went meanwhile.

use std::cmp::Ordering;

use super::bar_chart::NOTHING;
use super::figure::{Axis, Body, Chart, Colour, Figure, Kind, Mark, Said, Series, Spread, Style};
use super::reading::{Reading, counted};
use super::rows::{Scale, Wanted, parts};
use super::{FROM, Group, NO_CLASH, Part, Setting, Takes, look};
use crate::approval::visible;
use crate::run::Failure;

pub(super) const PART: Part = Part {
    name: "candlestick_chart",
    title: "Candlestick chart",
    group: Group::Time,
    about: "Four prices of each day: the bar goes from the first to the last one, and the thin line \
            to the highest and the lowest. Take it for prices that need one row for each day. Of \
            many, the newest 120 are shown.",
    settings: &[
        FROM,
        Setting::needed(
            "across",
            Takes::Column,
            "the column that goes from left to right, mostly days",
        ),
        Setting::needed("open", Takes::Numbers, "the column with the first price"),
        Setting::needed("high", Takes::Numbers, "the column with the highest price"),
        Setting::needed("low", Takes::Numbers, "the column with the lowest price"),
        Setting::needed("close", Takes::Numbers, "the column with the last price"),
    ],
    example: r#"show = { part = "candlestick_chart", from = "prices", across = "day", open = "open", high = "high", low = "low", close = "close" }"#,
    looks: &[look::AXES],
    clash: NO_CLASH,
    count,
};

/// More cannot be told apart.
const MOST: u64 = 120;

struct Candle {
    at: f64,
    open: f64,
    high: f64,
    low: f64,
    close: f64,
}

fn count(reading: &Reading<'_>) -> Result<Figure, Failure> {
    let wanted = Wanted {
        across: Some("across"),
        scale: Scale::TimeAndNumbers,
        ..Wanted::NONE
    };
    let (place, across) = parts(reading, wanted)?.place;
    let rows = format!(
        "SELECT {place} AS p, {} AS o, {} AS h, {} AS l, {} AS c FROM {}",
        reading.numbers("open")?,
        reading.numbers("high")?,
        reading.numbers("low")?,
        reading.numbers("close")?,
        reading.from()
    );
    let is_there =
        "p IS NOT NULL AND o IS NOT NULL AND h IS NOT NULL AND l IS NOT NULL AND c IS NOT NULL";
    let (all, there, places) = reading.one(
        &format!(
            "SELECT count(*), count(*) FILTER ({is_there}),
                    count(DISTINCT p) FILTER ({is_there}) FROM ({rows})"
        ),
        |row| {
            Ok((
                row.get::<_, u64>(0)?,
                row.get::<_, u64>(1)?,
                row.get::<_, u64>(2)?,
            ))
        },
    )?;
    reading.refuse_large(all)?;
    if there == 0 {
        return Ok(Figure::nothing(NOTHING));
    }
    if places < there {
        return Err(Failure::new(format!(
            "`{}` has several rows with the same `{}`, and there is one candle for each. Add a \
             step that takes the first, the highest, the lowest and the last price of them",
            visible(&reading.table().called),
            visible(&reading.column("across")?.name)
        )));
    }
    let candles = reading.all(
        &format!(
            "FROM (SELECT * FROM ({rows}) WHERE {is_there} ORDER BY p DESC LIMIT {MOST}) ORDER BY p"
        ),
        |row| {
            Ok(Candle {
                at: row.get(0)?,
                open: row.get(1)?,
                high: row.get(2)?,
                low: row.get(3)?,
                close: row.get(4)?,
            })
        },
    )?;
    let mut left_out = Vec::new();
    if there < all {
        left_out.push(format!(
            "{} without a value left out",
            counted(all - there, "row", "rows")
        ));
    }
    if there > MOST {
        left_out.push(format!(
            "{} not shown",
            counted(there - MOST, "earlier one", "earlier ones")
        ));
    }
    let is_mixed =
        |one: &&Candle| one.high < one.open.max(one.close) || one.low > one.open.min(one.close);
    let mixed = candles.iter().filter(is_mixed).count() as u64;
    if mixed > 0 {
        left_out.push(format!(
            "{} where the highest or the lowest price cannot be right",
            counted(mixed, "row", "rows")
        ));
    }
    let ways = [
        ("Went up", Colour::Blue, Ordering::Greater),
        ("Went down", Colour::Orange, Ordering::Less),
        ("Stayed", Colour::Grey, Ordering::Equal),
    ];
    let mut series = Vec::new();
    let mut marks = Vec::new();
    for (name, colour, way) in ways {
        let own = candles
            .iter()
            .filter(|one| one.close.total_cmp(&one.open) == way);
        let boxes: Vec<Spread> = own.map(spread).collect();
        // The first two explain the colours also where only one of them came.
        if boxes.is_empty() && colour == Colour::Grey {
            continue;
        }
        marks.push(Mark::Boxes {
            series: series.len(),
            boxes,
            style: Style::Candle,
        });
        series.push(Series::new(name, colour));
    }
    let across = match across.kind {
        Kind::Words { .. } => across,
        _ => Axis {
            name: None,
            ..across
        },
    };
    Ok(Figure {
        about: format!("prices by {}", reading.column("across")?.name),
        left_out,
        body: Body::Chart(Chart {
            marks,
            ..Chart::new(across, Axis::number(None, None), series)
        }),
        now: Vec::new(),
    })
}

fn spread(one: &Candle) -> Spread {
    Spread {
        at: one.at,
        low: one.low,
        from: one.open.min(one.close),
        middle: one.close,
        to: one.open.max(one.close),
        high: one.high,
        far: Vec::new(),
        curve: Vec::new(),
        said: vec![
            Said::number("Open", one.open),
            Said::number("High", one.high),
            Said::number("Low", one.low),
            Said::number("Close", one.close),
        ],
    }
}

#[cfg(test)]
mod tests {
    use crate::parts::testing::{chart, figure, why_nothing};
    use crate::parts::{Figure, Mark, Said, Spread};

    const SHOW: &str =
        "candlestick_chart, across = \"d\", open = \"o\", high = \"h\", low = \"l\", close = \"c\"";

    fn boxes(figure: &Figure, i: usize) -> &[Spread] {
        match &chart(figure).marks[i] {
            Mark::Boxes { boxes, .. } => boxes,
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn up_and_down_have_their_own_colour() {
        let sql = "FROM (VALUES (DATE '2026-01-01', 10, 14, 9, 12), (DATE '2026-01-02', 12, 13, -8, 9),
                   (DATE '2026-01-05', 9, 9, 9, 9), (DATE '2026-01-06', 9, NULL, 9, 9)) AS t(d, o, h, l, c)";
        let got = figure(sql, SHOW).expect("candles");
        let names: Vec<&str> = chart(&got).series.iter().map(|one| &one.name[..]).collect();
        assert_eq!(names, ["Went up", "Went down", "Stayed"]);
        let up = &boxes(&got, 0)[0];
        assert_eq!([up.low, up.from, up.to, up.high], [9.0, 10.0, 12.0, 14.0]);
        let down = &boxes(&got, 1)[0];
        assert_eq!(
            [down.low, down.from, down.to, down.high],
            [-8.0, 9.0, 12.0, 13.0]
        );
        assert_eq!(down.said[3], Said::number("Close", 9.0));
        assert_eq!(boxes(&got, 2).len(), 1);
        assert_eq!(got.left_out, ["1 row without a value left out"]);
    }

    #[test]
    fn of_many_the_newest_are_shown() {
        let sql =
            "SELECT DATE '2025-01-01' + i::INTEGER AS d, i AS o, i + 2 AS h, i - 1 AS l, i + 1 AS c
                   FROM range(200) AS r(i)";
        let got = figure(sql, SHOW).expect("candles");
        assert_eq!(boxes(&got, 0).len(), 120);
        assert_eq!(boxes(&got, 0)[119].to, 200.0);
        assert!(boxes(&got, 1).is_empty());
        assert_eq!(chart(&got).series.len(), 2);
        assert_eq!(got.left_out, ["80 earlier ones not shown"]);
    }

    #[test]
    fn what_cannot_be_right_is_said() {
        let sql = "SELECT 1 AS d, 5 AS o, 4 AS h, 1 AS l, 6 AS c";
        let got = figure(sql, SHOW).expect("a candle");
        assert_eq!(
            got.left_out,
            ["1 row where the highest or the lowest price cannot be right"]
        );
        let twice = "SELECT 1 AS d, 5 AS o, 9 AS h, 1 AS l, 6 AS c FROM range(2)";
        let why = figure(twice, SHOW).expect_err("twice");
        assert!(why.starts_with("`t` has several rows with the same `d`"));
        for none in [
            "SELECT 1 AS d, 5 AS o, 9 AS h, 1 AS l, 6 AS c WHERE false",
            "SELECT 1 AS d, 5 AS o, 9 AS h, 1 AS l, NULL::INTEGER AS c",
        ] {
            let got = figure(none, SHOW).expect("nothing");
            assert!(why_nothing(&got).starts_with("There is nothing"));
        }
        let why = figure("SELECT 1 AS d, 5 AS o, 9 AS h, 1 AS l", SHOW).expect_err("no close");
        assert_eq!(why, "`t` has no column `c`");
    }
}
