//! `cakrawala parts`: what can be on a card of a view, for people. Agents get the same list as a
//! tool (`mcp/tools.rs`).

use cakrawala_engine::parts::{self, Part, Setting, look};
use cakrawala_engine::views;

use crate::show::To;

/// Not a part, but how all of them can look.
pub const STYLE: &str = "style";
/// Not a part either, but what is around them.
pub const CARD: &str = "card";

/// All of them, or what one takes.
pub fn text(name: Option<&str>) -> Result<String, String> {
    match name {
        None => Ok(all()),
        Some(STYLE) => Ok(style()),
        Some(CARD) => Ok(card()),
        Some(name) => parts::find(name)
            .map(one)
            .ok_or_else(|| parts::unknown(name)),
    }
}

fn all() -> String {
    let mut text = String::from("Each of these can be on a card in `views/`.\n");
    let width = parts::ALL.iter().map(|part| part.name.len()).max();
    let width = width.unwrap_or_default();
    let mut group = None;
    for part in parts::ALL {
        if group != Some(part.group) {
            group = Some(part.group);
            text += &format!("\n{}\n", To::Output.bold(part.group.title()));
        }
        text += &format!("  {:width$}  {}\n", part.name, part.in_short());
    }
    text + "\n`cakrawala parts histogram` says what `histogram` takes.\n\
            `cakrawala parts card` says how to write a card and its file.\n\
            `cakrawala parts style` says how to change colours, scales and more."
}

fn one(part: &Part) -> String {
    let mut text = format!("{}: {}\n\n", To::Output.bold(part.title), part.about);
    text += &format!("  {}\n\n", part.example);
    let width = part.settings.iter().map(|one| one.name.len()).max();
    let width = width.unwrap_or_default();
    for Setting {
        name,
        about,
        takes,
        is_needed,
    } in part.settings
    {
        let needed = if *is_needed { ", needed" } else { "" };
        text += &format!("  {name:width$}  {about}\n");
        let takes = format!("{}{needed}", takes.describe());
        text += &format!("  {:width$}  {}\n", "", To::Output.grey(takes));
    }
    let looks = look::ALL.iter().filter(|field| part.takes_look(field.name));
    let looks: Vec<&str> = looks.map(|field| field.name).collect();
    text + &format!(
        "\nIts look, in `[card.style]`: {}.\n`cakrawala parts style` says what each of them does.",
        looks.join(", ")
    )
}

/// A piece of a file, so that it stands apart.
fn indented(file: &str) -> String {
    let lines = file.lines().map(|line| format!("  {line}\n"));
    lines.collect::<String>().replace("  \n", "\n")
}

fn card() -> String {
    let mut text = format!(
        "A view is a file in `views/`, such as `views/week.toml`, with a title and its cards:\n\n{}\n\
         A card can have:\n\n",
        indented(views::EXAMPLE)
    );
    let width = views::CARD_HAS.iter().map(|(name, _)| name.len()).max();
    let width = width.unwrap_or_default();
    for (name, about) in views::CARD_HAS {
        text += &format!("  {}  {about}\n", To::Output.bold(format!("{name:width$}")));
    }
    text + "\nA chart on the canvas, beside its step, is a file in `charts/` with one such card and without\n\
            the line `[[card]]`.\n\
            \nA result is called like its step, or like `step.name` if it gives several. No part joins two\n\
            tables, keeps some of the rows or counts something new. A step with SQL does that first.\n\
            `cakrawala check` says whether the file can be read and each card can be drawn."
}

fn style() -> String {
    let mut text = format!(
        "How a chart looks, where you want something else than usual. Write it below the card,\n\
         in `[card.style]`:\n\n{}\n\
         Or let a step return it as JSON and name that result: `style = \"look.style\"`.\n\
         A card in a story has the table `[style]` instead.\n\n{}\n",
        indented(look::ON_A_CARD),
        look::WHICH_NAMES,
    );
    for field in look::ALL {
        text += &format!("\n{}  {}\n", To::Output.bold(field.name), field.about);
        text += &format!("  {}\n", field.example);
        if field.inside().is_empty() {
            text += &format!("  {}\n", To::Output.grey(field.wants.describe()));
        }
        for inside in field.inside() {
            let wants = format!("({})", inside.wants.describe());
            let wants = To::Output.grey(wants);
            text += &format!("    {}: {} {wants}\n", inside.name, inside.about);
        }
    }
    text.truncate(text.trim_end().len());
    text
}
