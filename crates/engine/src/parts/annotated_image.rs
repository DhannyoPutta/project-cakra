//! An image with some places in it marked.

use std::collections::{HashMap, HashSet};

use super::figure::{Body, Figure, Series};
use super::image_grid::{in_folder, last};
use super::marked::{Image, Images, Label, Region, SCORE, Unit, sure};
use super::reading::{Reading, counted};
use super::rows::{Wanted, parts};
use super::{Group, Part, Setting, Takes};
use crate::approval::visible;
use crate::duck::worker::quote;
use crate::run::Failure;

pub(super) const PART: Part = Part {
    name: "annotated_image",
    title: "Annotated image",
    group: Group::Other,
    about: "An image with marked rectangles, such as the things that a model found in it. Each row \
            of the result is one rectangle, counted from the upper left corner of the image.",
    settings: &[
        Setting::needed(
            "images",
            Takes::Images,
            "the result with the images, or with the only one",
        ),
        Setting::needed(
            "from",
            Takes::Table,
            "the result with a row for each rectangle",
        ),
        Setting::free(
            "file",
            Takes::Column,
            "the column with the name of the image in the folder. Needed if `images` is a folder",
        ),
        Setting::needed("left", Takes::Numbers, "the column with its left edge"),
        Setting::needed("top", Takes::Numbers, "the column with its upper edge"),
        Setting::free("right", Takes::Numbers, "the column with its right edge"),
        Setting::free("bottom", Takes::Numbers, "the column with its lower edge"),
        Setting::free(
            "width",
            Takes::Numbers,
            "the column with its width, instead of `right`",
        ),
        Setting::free(
            "height",
            Takes::Numbers,
            "the column with its height, instead of `bottom`",
        ),
        Setting::free(
            "unit",
            Takes::OneOf {
                words: &["pixels", "shares"],
            },
            "what these are counted in: pixels, or shares of the whole image from 0 to 1",
        ),
        Setting::free(
            "by",
            Takes::Column,
            "the column with what each one is, one colour each",
        ),
        SCORE,
        Setting::free(
            "nth",
            Takes::Whole {
                from: 1,
                to: 1_000_000,
            },
            "which image to show, in the order of the rows and counted from 1. Without it, the first",
        ),
    ],
    example: r#"show = { part = "annotated_image", images = "photos", from = "found", file = "file", left = "x1", top = "y1", right = "x2", bottom = "y2", by = "label", score = "sure" }"#,
    looks: &[&["colours", "names", "legend"]],
    clash: |show| {
        let has = |name: &str| show.settings.contains_key(name);
        let fits = |edge, size| has(edge) != has(size);
        (!fits("right", "width") || !fits("bottom", "height"))
            .then_some("needs `right` and `bottom`, or `width` and `height`")
    },
    count,
};

const MOST_PLACES: usize = 200;

/// What a table says about one image, before anybody knows whether it is right.
struct Found {
    /// Left, top, right and bottom.
    edges: [Option<f64>; 4],
    group: Option<usize>,
    score: Option<f64>,
}

fn count(reading: &Reading<'_>) -> Result<Figure, Failure> {
    let listing = reading.images.as_ref().expect("it is needed");
    let called = visible(&listing.called);
    let file = match (&listing.names, reading.has("file")) {
        (Some(_), true) => format!("CAST({} AS VARCHAR)", reading.column("file")?.sql()),
        (None, false) => "''".to_owned(),
        (Some(_), false) => {
            return Err(Failure::new(format!(
                "`{called}` is a folder, so `annotated_image` needs `file`, the column with the \
                 name of the image"
            )));
        }
        (None, true) => {
            return Err(Failure::new(format!(
                "`{called}` is one image, and `file` is for a folder with images"
            )));
        }
    };
    let [left, top] = [reading.numbers("left")?, reading.numbers("top")?];
    let end = |edge: &str, size: &str, start: &str| match reading.has(edge) {
        true => reading.numbers(edge),
        false => Ok(format!("{start} + {}", reading.numbers(size)?)),
    };
    let right = end("right", "width", &left)?;
    let bottom = end("bottom", "height", &top)?;
    let score = match reading.has("score") {
        true => reading.numbers("score")?,
        false => "NULL::DOUBLE".to_owned(),
    };
    let by = reading.has("by").then_some("by");
    let wanted = Wanted { by, ..Wanted::NONE };
    let (group, groups) = parts(reading, wanted)?.group;
    let rows = format!(
        "SELECT {file} AS f, row_number() OVER () AS i, {left} AS a, {top} AS b, {right} AS c,
                {bottom} AS d, {group} AS s, {score} AS score FROM {}",
        reading.from()
    );
    reading.refuse_large(reading.count(&rows)?)?;
    let nth = reading.whole("nth").unwrap_or(1);
    let (files, lost) = files(reading, &rows, listing.names.as_deref())?;
    let mut left_out = Vec::new();
    if lost > 0 {
        let what = counted(lost, "row names no image", "rows name no image");
        left_out.push(format!("{what} of `{called}`"));
    }
    if files.is_empty() {
        return Ok(Figure::nothing(match lost {
            0 => "There is nothing to show yet, because the table has no rows.".to_owned(),
            _ => format!("{}.", left_out.concat()),
        }));
    }
    let all = files.len() as u64;
    let Some((written, name)) = files.into_iter().nth(nth as usize - 1) else {
        return Err(Failure::new(format!(
            "`nth` is {nth}, and there {} only {} with rows",
            if all == 1 { "is" } else { "are" },
            counted(all, "image", "images")
        )));
    };
    let written: Vec<String> = written.iter().map(|name| quote(name)).collect();
    let sql = format!(
        "SELECT a, b, c, d, s, score FROM ({rows}) WHERE f IN ({}) ORDER BY i LIMIT {}",
        written.join(", "),
        MOST_PLACES + 1
    );
    let found = reading.all(&sql, |row| {
        Ok(Found {
            edges: [row.get(0)?, row.get(1)?, row.get(2)?, row.get(3)?],
            group: row.get::<_, Option<u32>>(4)?.map(|group| group as usize),
            score: row.get(5)?,
        })
    })?;
    let unit = match reading.word("unit") {
        "shares" => Unit::Shares,
        _ => Unit::Pixels,
    };
    let (places, missed) = places(reading, &found, unit)?;
    left_out.extend(missed);
    let marked = counted(places.len() as u64, "mark", "marks");
    let title = match &name {
        Some(name) => last(name),
        None => &listing.called,
    };
    Ok(Figure {
        about: match all {
            1 => format!("{title}, {marked}"),
            _ => format!(
                "{title}, image {nth} of {}, {marked}",
                counted(all, "", "").trim_end()
            ),
        },
        left_out,
        body: Body::Images(Images {
            of: listing.called.clone(),
            series: match by {
                Some(_) => Series::all(&groups),
                None => Series::all(&["Marked".to_owned()]),
            },
            kind: match by {
                Some(by) => reading.column(by)?.name.clone(),
                None => String::new(),
            },
            unit,
            images: vec![Image {
                places,
                ..Image::new(name.clone(), title)
            }],
            measure: None,
        }),
        now: Vec::new(),
    })
}

/// The images that have rows, each with all the ways in which the table writes its name, and with
/// its name in the folder.
type Files = Vec<(Vec<String>, Option<String>)>;

/// They come in the order of the table, and with how many rows name none.
fn files(
    reading: &Reading<'_>,
    rows: &str,
    names: Option<&[String]>,
) -> Result<(Files, u64), Failure> {
    let known: Option<HashSet<&str>> =
        names.map(|names| names.iter().map(String::as_str).collect());
    let (mut files, mut places, mut lost) = (Files::new(), HashMap::new(), 0);
    let sql = format!("SELECT f, count(*) FROM ({rows}) GROUP BY f ORDER BY min(i)");
    reading.each(&sql, |row| {
        let (file, rows): (Option<String>, u64) = (row.get(0)?, row.get(1)?);
        let own = match (&known, &file) {
            (None, _) => Some(None),
            (Some(known), Some(file)) => in_folder(known, file).map(Some),
            (Some(_), None) => None,
        };
        match (file, own) {
            (Some(file), Some(own)) => {
                let at = *places.entry(own.clone()).or_insert(files.len());
                match files.get_mut(at) {
                    Some((written, _)) => written.push(file),
                    None => files.push((vec![file], own)),
                }
            }
            _ => lost += rows,
        }
        Ok(())
    })?;
    Ok((files, lost))
}

/// The rectangles, and why others are not there.
fn places(
    reading: &Reading<'_>,
    found: &[Found],
    unit: Unit,
) -> Result<(Vec<Region>, Vec<String>), Failure> {
    let mut places = Vec::new();
    let [mut odd, mut without] = [0; 2];
    for one in found.iter().take(MOST_PLACES) {
        let [Some(left), Some(top), Some(right), Some(bottom)] = one.edges else {
            // An image without anything in it has a row with nothing.
            odd += u64::from(one.edges.iter().any(Option::is_some));
            continue;
        };
        // A little above 1 comes from rounding.
        if unit == Unit::Shares && right.max(bottom) > 1.01 {
            return Err(Failure::new(format!(
                "one of them ends at {}, and shares go from 0 to 1. Leave out `unit` if these are \
                 pixels",
                right.max(bottom)
            )));
        }
        if left >= right || top >= bottom {
            odd += 1;
            continue;
        }
        let Some(series) = one.group else {
            without += 1;
            continue;
        };
        places.push(Region {
            left,
            top,
            right,
            bottom,
            mark: Label {
                series,
                said: sure(reading, one.score)?.into_iter().collect(),
            },
        });
    }
    let mut missed = Vec::new();
    for (count, one, many) in [
        (odd, "mark has no size", "marks have no size"),
        (without, "mark has no kind", "marks have no kind"),
    ] {
        if count > 0 {
            missed.push(counted(count, one, many));
        }
    }
    if found.len() > MOST_PLACES {
        missed.push(format!("only the first {MOST_PLACES} marks"));
    }
    Ok((places, missed))
}

#[cfg(test)]
mod tests {
    use crate::parts::testing::{figure_of_image, figure_of_images, images, why_nothing};
    use crate::parts::{Figure, Unit, Val};

    const FOLDER: &[&str] = &["a.png", "b/c.png", "d.png"];
    const SHOW: &str = "annotated_image, file = \"f\", left = \"x\", top = \"y\", right = \"r\", bottom = \"b\", by = \"what\"";

    fn table(rows: &str) -> String {
        format!("SELECT * FROM (VALUES {rows}) AS v(f, x, y, r, b, what, sure)")
    }

    fn places(figure: &Figure) -> Vec<([f64; 4], &str)> {
        let own = images(figure);
        let all = own.images[0].places.iter();
        all.map(|one| {
            let edges = [one.left, one.top, one.right, one.bottom];
            (edges, &own.series[one.mark.series].name[..])
        })
        .collect()
    }

    #[test]
    fn an_image_has_its_own_marks() {
        let sql = table(
            "('photos/b/c.png', 10, 20, 30, 60, 'cup', 0.97), ('a.png', 1, 2, 3, 4, 'cake', 0.5),
             ('photos/b/c.png', 40, 50, 41.5, 52, 'cake', 0.88), ('gone.png', 1, 1, 2, 2, 'cup', 1),
             ('d.png', NULL, NULL, NULL, NULL, NULL, NULL)",
        );
        let got = figure_of_images(FOLDER, Some(&sql), &format!("{SHOW}, score = \"sure\""))
            .expect("an image");
        assert_eq!(
            places(&got),
            [
                ([10.0, 20.0, 30.0, 60.0], "cup"),
                ([40.0, 50.0, 41.5, 52.0], "cake")
            ]
        );
        assert_eq!(got.about, "c.png, image 1 of 3, 2 marks");
        assert_eq!(got.left_out, ["1 row names no image of `i`"]);
        assert_eq!(images(&got).images[0].file.as_deref(), Some("b/c.png"));
        let said = &images(&got).images[0].places[1].mark.said[0];
        assert_eq!(
            (&said.name[..], &said.value),
            ("sure", &Val::Percent { percent: 88.0 })
        );

        let empty =
            figure_of_images(FOLDER, Some(&sql), &format!("{SHOW}, nth = 3")).expect("an image");
        assert_eq!(
            (places(&empty).len(), &empty.about[..]),
            (0, "d.png, image 3 of 3, 0 marks")
        );
        let why =
            figure_of_images(FOLDER, Some(&sql), &format!("{SHOW}, nth = 4")).expect_err("three");
        assert_eq!(why, "`nth` is 4, and there are only 3 images with rows");
    }

    #[test]
    fn a_size_is_as_good_as_the_other_edge() {
        let sql = "SELECT 0.25 AS x, 0.5 AS y, 0.5 AS w, 0.25 AS h";
        let show = "annotated_image, left = \"x\", top = \"y\", width = \"w\", height = \"h\"";
        let got = figure_of_image(sql, &format!("{show}, unit = \"shares\"")).expect("an image");
        assert_eq!(places(&got), [([0.25, 0.5, 0.75, 0.75], "Marked")]);
        assert_eq!(
            (images(&got).unit, &got.about[..]),
            (Unit::Shares, "i, 1 mark")
        );
        assert_eq!(images(&got).images[0].file, None);
        let pixels = "SELECT 25 AS x, 5 AS y, 5 AS w, 2 AS h";
        let why =
            figure_of_image(pixels, &format!("{show}, unit = \"shares\"")).expect_err("pixels");
        assert!(
            why.starts_with("one of them ends at 30, and shares go from 0 to 1"),
            "{why}"
        );
        for wrong in ["", ", right = \"w\", width = \"w\", bottom = \"h\""] {
            let show = format!("annotated_image, left = \"x\", top = \"y\"{wrong}");
            let why = figure_of_image(sql, &show).expect_err("not both");
            assert_eq!(
                why,
                "`annotated_image` needs `right` and `bottom`, or `width` and `height`"
            );
        }
    }

    #[test]
    fn what_does_not_fit_is_said() {
        let sql = table(
            "('a.png', 5, 5, 5, 9, 'x', 1), ('a.png', 5, NULL, 6, 9, 'x', 1), ('a.png', 1, 1, 2, 2, NULL, 1),
             ('a.png', 1, 1, 2, 2, 'x', 1)",
        );
        let got = figure_of_images(FOLDER, Some(&sql), SHOW).expect("an image");
        assert_eq!(places(&got).len(), 1);
        assert_eq!(got.left_out, ["2 marks have no size", "1 mark has no kind"]);
        let none =
            figure_of_images(FOLDER, Some(&format!("{sql} WHERE false")), SHOW).expect("nothing");
        assert!(why_nothing(&none).contains("no rows"));
        let lost = figure_of_images(&["z.png"], Some(&sql), SHOW).expect("nothing");
        assert_eq!(why_nothing(&lost), "4 rows name no image of `i`.");
        let no_file = SHOW.replace("file = \"f\", ", "");
        let why = figure_of_images(FOLDER, Some(&sql), &no_file).expect_err("which one?");
        assert!(
            why.starts_with("`i` is a folder, so `annotated_image` needs `file`"),
            "{why}"
        );
        let why = figure_of_image(&sql, SHOW).expect_err("only one");
        assert_eq!(
            why,
            "`i` is one image, and `file` is for a folder with images"
        );
    }

    #[test]
    fn two_ways_to_write_a_name_are_one_image() {
        let sql = table(
            "('a.png', 1, 1, 5, 5, 'cup', 1), ('photos/a.png', 6, 6, 9, 9, 'cup', 1),
             ('d.png', 1, 1, 5, 5, 'cup', 1)",
        );
        let got = figure_of_images(FOLDER, Some(&sql), SHOW).expect("an image");
        assert_eq!(got.about, "a.png, image 1 of 2, 2 marks");
        let next = figure_of_images(FOLDER, Some(&sql), &format!("{SHOW}, nth = 2"));
        assert_eq!(next.expect("an image").about, "d.png, image 2 of 2, 1 mark");
    }
}
