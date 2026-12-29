//! Many images beside each other, with what is known about each.

use std::collections::HashSet;

use super::figure::{Body, Figure};
use super::marked::{Image, Images, SCORE, sure};
use super::reading::{Reading, counted};
use super::{Group, Part, Setting, Takes};
use crate::approval::visible;
use crate::run::Failure;

pub(super) const PART: Part = Part {
    name: "image_grid",
    title: "Image grid",
    group: Group::Other,
    about: "The images of a folder beside each other. With a table that has a row for each image, \
            such as what a model says, they come in the order of that table and with its words below.",
    settings: &[
        Setting::needed("images", Takes::Images, "the result with the images"),
        Setting::free(
            "from",
            Takes::Table,
            "the result with a row for each image, in the order in which you want to see them",
        ),
        Setting::free(
            "file",
            Takes::Column,
            "the column of `from` with the name of the file in the folder",
        ),
        Setting::free(
            "name",
            Takes::Column,
            "the column with what stands below each image. Without it, the name of its file",
        ),
        SCORE,
        Setting::free(
            "most",
            Takes::Whole { from: 1, to: 48 },
            "how many images to show. Without it, 8",
        ),
    ],
    example: r#"show = { part = "image_grid", images = "photos", from = "guesses", file = "file", name = "label", score = "sure" }"#,
    looks: &[&["names"]],
    clash: |show| {
        let has = |name: &str| show.settings.contains_key(name);
        if has("from") != has("file") {
            return Some("needs both `from` and `file`, or none of them");
        }
        let is_lost = !has("from") && (has("name") || has("score"));
        is_lost.then_some("takes `name` and `score` only together with `from` and `file`")
    },
    count,
};

const MOST: u64 = 8;

fn count(reading: &Reading<'_>) -> Result<Figure, Failure> {
    let listing = reading.images.as_ref().expect("it is needed");
    let most = reading.whole("most").unwrap_or(MOST) as usize;
    let mut left_out = Vec::new();
    let (images, all) = match (&listing.names, reading.has("from")) {
        (None, true) => {
            return Err(Failure::new(format!(
                "`{}` is one image, and `from` and `file` are for a folder with images",
                visible(&listing.called)
            )));
        }
        (None, false) => (vec![Image::new(None, &listing.called)], 1),
        (Some(names), false) => {
            let shown = names.iter().take(most);
            let shown = shown.map(|name| Image::new(Some(name.clone()), last(name)));
            (shown.collect(), names.len() as u64)
        }
        (Some(names), true) => {
            let (images, all, lost) = of_table(reading, names, most)?;
            if lost > 0 {
                let what = counted(lost, "row names no image", "rows name no image");
                left_out.push(format!("{what} of `{}`", visible(&listing.called)));
            }
            (images, all)
        }
    };
    if images.is_empty() {
        let why = match left_out.is_empty() {
            true => format!("There are no images in `{}` yet.", visible(&listing.called)),
            false => format!("{}.", left_out.concat()),
        };
        return Ok(Figure::nothing(why));
    }
    let shown = images.len() as u64;
    Ok(Figure {
        about: match shown < all {
            true => format!("the first {shown} of {}", counted(all, "image", "images")),
            false => counted(all, "image", "images"),
        },
        left_out,
        body: Body::Images(Images {
            of: listing.called.clone(),
            images,
            ..Images::default()
        }),
        now: Vec::new(),
    })
}

/// The first images of the table, how many rows it has with an image, and how many without one.
fn of_table(
    reading: &Reading<'_>,
    names: &[String],
    most: usize,
) -> Result<(Vec<Image>, u64, u64), Failure> {
    let words = |setting: &str| match reading.has(setting) {
        true => Ok(reading.column(setting)?.words()),
        false => Ok::<_, Failure>("NULL::VARCHAR".to_owned()),
    };
    let score = match reading.has("score") {
        true => reading.numbers("score")?,
        false => "NULL::DOUBLE".to_owned(),
    };
    let sql = format!(
        "SELECT CAST({} AS VARCHAR), {}, {score} FROM {}",
        reading.column("file")?.sql(),
        words("name")?,
        reading.from()
    );
    reading.refuse_large(reading.count(&sql)?)?;
    let known: HashSet<&str> = names.iter().map(String::as_str).collect();
    let (mut all, mut lost, mut images) = (0, 0, Vec::new());
    // One after the other, because a table can have many more rows than there is room for.
    reading.each(&sql, |row| {
        let file: Option<String> = row.get(0)?;
        let Some(file) = file.as_deref().and_then(|file| in_folder(&known, file)) else {
            lost += 1;
            return Ok(());
        };
        all += 1;
        if images.len() < most {
            let name: Option<String> = row.get(1)?;
            let score: Option<f64> = row.get(2)?;
            images.push((file, name, score));
        }
        Ok(())
    })?;
    let images = images.into_iter().map(|(file, name, score)| {
        let name = name.unwrap_or_else(|| last(&file).to_owned());
        let mut image = Image::new(Some(file), &name);
        image.said.extend(sure(reading, score)?);
        Ok(image)
    });
    Ok((images.collect::<Result<_, Failure>>()?, all, lost))
}

/// The name of the image that a table means. It can also have the way to the folder in front.
pub(super) fn in_folder(known: &HashSet<&str>, file: &str) -> Option<String> {
    let file = file.replace('\\', "/");
    let mut rest = &file[..];
    loop {
        if known.contains(rest) {
            return Some(rest.to_owned());
        }
        rest = rest.split_once('/')?.1;
    }
}

/// The file without its folders.
pub(super) fn last(name: &str) -> &str {
    name.rsplit('/').next().unwrap_or(name)
}

#[cfg(test)]
mod tests {
    use crate::parts::testing::{figure_of_images, images, why_nothing};
    use crate::parts::{Figure, Val};

    fn shown(figure: &Figure) -> Vec<(&str, &str)> {
        let all = images(figure).images.iter();
        all.map(|one| (one.file.as_deref().unwrap_or("-"), &one.name[..]))
            .collect()
    }

    const FOLDER: &[&str] = &["a/1.png", "b.png", "c.png"];

    #[test]
    fn a_folder_shows_its_first_images() {
        let got = figure_of_images(FOLDER, None, "image_grid, most = 2").expect("images");
        assert_eq!(shown(&got), [("a/1.png", "1.png"), ("b.png", "b.png")]);
        assert_eq!(got.about, "the first 2 of 3 images");
        let many: Vec<String> = (0..9).map(|i| format!("{i}.png")).collect();
        let many: Vec<&str> = many.iter().map(String::as_str).collect();
        let got = figure_of_images(&many, None, "image_grid").expect("images");
        assert_eq!(shown(&got).len(), 8);
        let none = figure_of_images(&[], None, "image_grid").expect("nothing");
        assert_eq!(why_nothing(&none), "There are no images in `i` yet.");
    }

    #[test]
    fn a_table_gives_the_order_and_the_words() {
        let sql = "SELECT * FROM (VALUES ('photos/c.png', 'cup', 0.97), ('gone.png', 'cup', 0.5),
                   ('a\\1.png', NULL, NULL), (NULL, 'x', 1), ('c.png', 'again', 12)) AS v(f, n, s)";
        let show = "image_grid, file = \"f\", name = \"n\", score = \"s\"";
        let got = figure_of_images(FOLDER, Some(sql), show).expect("images");
        assert_eq!(
            shown(&got),
            [("c.png", "cup"), ("a/1.png", "1.png"), ("c.png", "again")]
        );
        assert_eq!(got.about, "3 images");
        assert_eq!(got.left_out, ["2 rows name no image of `i`"]);
        let said: Vec<&Val> = images(&got)
            .images
            .iter()
            .flat_map(|one| &one.said)
            .map(|one| &one.value)
            .collect();
        assert_eq!(said, [&Val::Percent { percent: 97.0 }, &Val::Number(12.0)]);
        let lost = "SELECT 'x.png' AS f, 'n' AS n, 1 AS s";
        let none = figure_of_images(FOLDER, Some(lost), show).expect("nothing");
        assert_eq!(why_nothing(&none), "1 row names no image of `i`.");
        let why = figure_of_images(FOLDER, None, "image_grid, name = \"n\"").expect_err("alone");
        assert_eq!(
            why,
            "`image_grid` takes `name` and `score` only together with `from` and `file`"
        );
    }
}
