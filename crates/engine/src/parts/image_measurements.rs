//! How long things in an image are, as lines with their lengths and a bar that shows the scale.

use super::Given;
use super::figure::{Body, Figure, Said, Series};
use super::marked::{Image, Images, Label, Measure, Measured};
use super::ranking::without_value;
use super::reading::{Reading, counted};
use super::{Group, Part, Setting, Takes};
use crate::approval::visible;
use crate::run::Failure;

pub(super) const PART: Part = Part {
    name: "image_measurements",
    title: "Image measurements",
    group: Group::Other,
    about: "How long things in one image are, such as grains under a microscope or cracks in a \
            wall. Each row of the table is a line from one point to another one, in pixels from \
            the upper left corner. A bar shows how long something is there.",
    settings: &[
        Setting::needed(
            "images",
            Takes::Images,
            "the result that is the image, or a folder with only this one",
        ),
        Setting::needed("from", Takes::Table, "the result with a row for each line"),
        Setting::needed(
            "x1",
            Takes::Numbers,
            "the column with how far to the right a line begins",
        ),
        Setting::needed(
            "y1",
            Takes::Numbers,
            "the column with how far down it begins",
        ),
        Setting::needed(
            "x2",
            Takes::Numbers,
            "the column with how far to the right it ends",
        ),
        Setting::needed("y2", Takes::Numbers, "the column with how far down it ends"),
        Setting::free(
            "scale",
            Takes::Number,
            "how much one pixel is in `unit`, such as 1.55. Without it, 1",
        ),
        Setting::free(
            "unit",
            Takes::Text,
            "what the lengths are measured in, such as µm. Without it, pixels",
        ),
    ],
    example: r#"show = { part = "image_measurements", images = "microscope", from = "grains", x1 = "x1", y1 = "y1", x2 = "x2", y2 = "y2", scale = 1.55, unit = "µm" }"#,
    looks: &[&["colours", "names", "legend"]],
    clash: |show| {
        let is_odd = matches!(show.settings.get("scale"), Some(Given::Number(scale))
            if !(1e-12..=1e12).contains(scale));
        is_odd.then_some("needs a `scale` above 0, which is how much one pixel is")
    },
    count,
};

/// More of them hide the image.
const MOST: usize = 200;
/// In pixels. No image is so large, and larger ones could not be multiplied.
const FAR: &str = "1e6";

fn count(reading: &Reading<'_>) -> Result<Figure, Failure> {
    let listing = reading.images.as_ref().expect("it is needed");
    let called = visible(&listing.called);
    let file = match listing.names.as_deref() {
        None => None,
        Some([one]) => Some(one.clone()),
        Some([]) => {
            return Ok(Figure::nothing(format!(
                "There are no images in `{called}` yet."
            )));
        }
        Some(all) => {
            return Err(Failure::new(format!(
                "`{called}` has {}, and these lines are for one. Add a step that keeps this one",
                counted(all.len() as u64, "image", "images")
            )));
        }
    };
    let ends = ["x1", "y1", "x2", "y2"];
    let own = ends
        .iter()
        .map(|end| Ok(format!("{} AS {end}", reading.numbers(end)?)));
    let own = own.collect::<Result<Vec<_>, Failure>>()?.join(", ");
    // A row with something empty is nowhere, and one far away could not be multiplied.
    let rows = format!(
        "SELECT *, CASE WHEN is_there AND NOT is_far THEN sqrt((x2 - x1) ** 2 + (y2 - y1) ** 2) END AS n
         FROM (SELECT *, x1 IS NOT NULL AND y1 IS NOT NULL AND x2 IS NOT NULL AND y2 IS NOT NULL AS is_there,
                      greatest(abs(x1), abs(y1), abs(x2), abs(y2)) > {FAR} AS is_far
               FROM (SELECT row_number() OVER () AS i, {own} FROM {}))",
        reading.from()
    );
    let (all, there, far, still, middle): (u64, u64, u64, u64, Option<f64>) = reading.one(
        &format!(
            "SELECT count(*), count(*) FILTER (is_there), count(*) FILTER (is_there AND is_far),
                    count(*) FILTER (n = 0), median(n) FILTER (n > 0) FROM ({rows})"
        ),
        |row| {
            Ok((
                row.get(0)?,
                row.get(1)?,
                row.get(2)?,
                row.get(3)?,
                row.get(4)?,
            ))
        },
    )?;
    reading.refuse_large(all)?;
    let mut left_out: Vec<String> = without_value(all - there).into_iter().collect();
    for (many, one, more) in [
        (
            far,
            "line outside of any image",
            "lines outside of any image",
        ),
        (still, "line without a length", "lines without a length"),
    ] {
        if many > 0 {
            left_out.push(format!("{} left out", counted(many, one, more)));
        }
    }
    let lines = there - far - still;
    let Some(middle) = middle else {
        return Ok(Figure::nothing(match all {
            0 => "There is nothing to measure yet, because the table has no rows.",
            _ => "There is nothing to measure, because no row has a line with a length.",
        }));
    };
    let scale = reading.number("scale").unwrap_or(1.0);
    let read = reading.all(
        &format!(
            "SELECT x1, y1, x2, y2, n FROM ({rows}) WHERE n > 0 ORDER BY n DESC, i LIMIT {MOST}"
        ),
        |row| {
            let ends = [row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?];
            Ok((ends, row.get::<_, f64>(4)?))
        },
    )?;
    let longest = read[0].1 * scale;
    if lines > read.len() as u64 {
        let gone = counted(lines - read.len() as u64, "shorter line", "shorter lines");
        left_out.push(format!("{gone} not shown"));
    }
    let is_one = read.len() == 1;
    let measured = read.into_iter().enumerate().map(|(place, (ends, pixels))| {
        let [x1, y1, x2, y2] = ends;
        Measured {
            x1,
            y1,
            x2,
            y2,
            value: pixels * scale,
            mark: Label {
                // The longest one comes first.
                series: usize::from(place > 0),
                said: match reading.has("scale") {
                    true => vec![Said::rows("Pixels", pixels.round() as u64)],
                    false => Vec::new(),
                },
            },
        }
    });
    let measured = measured.collect();
    let names: &[&str] = if is_one {
        &["Length"]
    } else {
        &["Longest", "Others"]
    };
    let names: Vec<String> = names.iter().map(|name| (*name).to_owned()).collect();
    let mut series = Series::all(&names);
    if let [first, others] = &mut series[..] {
        // The one that a card is mostly about stands out.
        std::mem::swap(&mut first.colour, &mut others.colour);
    }
    let name = match &file {
        Some(file) => super::image_grid::last(file).to_owned(),
        None => listing.called.clone(),
    };
    Ok(Figure {
        about: format!("{name}, {}", counted(lines, "line", "lines")),
        left_out,
        now: match is_one {
            true => vec![Said::number("Length", longest)],
            false => vec![
                Said::number("Longest", longest),
                Said::number("Median", middle * scale),
                Said::rows("Lines", lines),
            ],
        },
        body: Body::Images(Images {
            of: listing.called.clone(),
            series,
            kind: if is_one { "" } else { "line" }.to_owned(),
            measure: Some(Measure {
                each: scale,
                unit: reading.show.text("unit").unwrap_or("pixels").to_owned(),
            }),
            images: vec![Image {
                lines: measured,
                ..Image::new(file, &name)
            }],
            ..Images::default()
        }),
    })
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::parts::testing::{
        close, expected, figure_of_image, figure_of_images, images, numbers, why_nothing,
    };
    use crate::parts::{Colour, Val};

    const SHOW: &str = "image_measurements, x1 = \"a\", y1 = \"b\", x2 = \"c\", y2 = \"d\", scale = 1.55, unit = \"µm\"";
    const PLAIN: &str = "image_measurements, x1 = \"a\", y1 = \"b\", x2 = \"c\", y2 = \"d\"";

    fn table(rows: &str) -> String {
        format!("FROM (VALUES {rows}) AS t(a, b, c, d)")
    }

    fn lines(figure: &Figure) -> &[Measured] {
        &images(figure).images[0].lines
    }

    /// `np.hypot` and `np.median`.
    #[test]
    fn the_lengths_are_those_of_numpy() {
        let (sql, says) = expected("image_measurements");
        let got = figure_of_image(&sql, SHOW).expect("lines");
        let own = numbers(&says["lengths"]);
        assert_eq!(lines(&got).len(), own.len());
        for (one, other) in lines(&got).iter().zip(&own) {
            assert!(close(one.value, *other), "{} {other}", one.value);
        }
        assert_eq!(got.now[1].name, "Median");
        let Val::Number(median) = got.now[1].value else {
            panic!("{:?}", got.now)
        };
        assert!(close(median, says["median"].as_f64().expect("a number")));
        assert_eq!(got.now[2], Said::rows("Lines", own.len() as u64));
    }

    #[test]
    fn the_longest_one_stands_out() {
        let got = figure_of_image(
            &table(
                "(0, 0, 3, 4), (10, 10, 40, 50), (5, 5, 5, 5), (1, 1, NULL, 1), (-2, 0, 1e9, 0)",
            ),
            SHOW,
        )
        .expect("lines");
        let [first, second] = lines(&got) else {
            panic!("{:?}", lines(&got))
        };
        assert_eq!((first.x1, first.y2, first.mark.series), (10.0, 50.0, 0));
        assert!(close(first.value, 77.5));
        assert_eq!(first.mark.said, [Said::rows("Pixels", 50)]);
        assert_eq!((second.mark.series, second.value), (1, 7.75));
        let own = images(&got);
        assert_eq!(
            own.measure,
            Some(Measure {
                each: 1.55,
                unit: "µm".to_owned()
            })
        );
        let series: Vec<(&str, Colour)> = own
            .series
            .iter()
            .map(|one| (&one.name[..], one.colour))
            .collect();
        assert_eq!(
            series,
            [("Longest", Colour::Orange), ("Others", Colour::Blue)]
        );
        assert_eq!(got.about, "i, 2 lines");
        assert_eq!(
            got.left_out,
            [
                "1 row without a value left out",
                "1 line outside of any image left out",
                "1 line without a length left out"
            ]
        );
    }

    #[test]
    fn a_folder_has_to_be_one_image() {
        let sql = table("(0, 0, 3, 4)");
        let got = figure_of_images(&["a/one.png"], Some(&sql), PLAIN).expect("a line");
        assert_eq!(images(&got).images[0].file.as_deref(), Some("a/one.png"));
        assert_eq!(got.about, "one.png, 1 line");
        assert_eq!(got.now, [Said::number("Length", 5.0)]);
        assert_eq!(
            images(&got).measure.as_ref().expect("a unit").unit,
            "pixels"
        );
        let why = figure_of_images(&["a.png", "b.png"], Some(&sql), PLAIN).expect_err("two");
        assert_eq!(
            why,
            "`i` has 2 images, and these lines are for one. Add a step that keeps this one"
        );
        let none = figure_of_images(&[], Some(&sql), PLAIN).expect("nothing");
        assert_eq!(why_nothing(&none), "There are no images in `i` yet.");
        for scale in ["0", "-1", "1e300"] {
            let why = figure_of_image(&sql, &format!("{PLAIN}, scale = {scale}")).expect_err(scale);
            assert!(why.contains("needs a `scale` above 0"), "{why}");
        }
    }

    #[test]
    fn little_and_much_data_is_said() {
        for (sql, says) in [
            (
                "SELECT 1 AS a, 1 AS b, 1 AS c, 1 AS d WHERE false",
                "no rows",
            ),
            (
                "SELECT 1 AS a, 1 AS b, 1 AS c, 1 AS d",
                "no row has a line with a length",
            ),
            (
                "SELECT NULL::INTEGER AS a, 1 AS b, 1 AS c, 1 AS d",
                "no row has a line with a length",
            ),
            (
                "SELECT -1.7e308 AS a, 1 AS b, 1.7e308 AS c, 1 AS d",
                "no row has a line with a length",
            ),
        ] {
            let got = figure_of_image(sql, SHOW).expect(sql);
            assert!(why_nothing(&got).contains(says), "{}", why_nothing(&got));
        }
        let many = "SELECT 0 AS a, 0 AS b, i + 1 AS c, 0 AS d FROM range(250) AS r(i)";
        let got = figure_of_image(many, PLAIN).expect("lines");
        assert_eq!(lines(&got).len(), 200);
        // The shortest ones are gone, and the numbers below are of all of them.
        assert_eq!(lines(&got)[0].value, 250.0);
        assert_eq!(got.left_out, ["50 shorter lines not shown"]);
        assert_eq!(got.now[1], Said::number("Median", 125.5));
    }
}
