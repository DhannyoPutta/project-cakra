//! `cakrawala parts`: what can be on a card of a view, for people. Agents get the same list as a
//! tool (`mcp/tools.rs`).

use cakrawala_engine::parts::{self, Part, Setting, look};

use crate::show::To;

/// Not a part, but how all of them can look.
pub const STYLE: &str = "style";

/// All of them, or what one takes.
pub fn text(name: Option<&str>) -> Result<String, String> {
    match name {
        None => Ok(all()),
        Some(STYLE) => Ok(style()),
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
        text += &format!("  {:width$}  {}\n", part.name, first_sentence(part.about));
    }
    text + "\n`cakrawala parts bars` says what `bars` takes.\n\
            `cakrawala parts style` says how to change colours, scales and more."
}

fn first_sentence(text: &str) -> &str {
    text.split_inclusive(". ").next().unwrap_or(text).trim_end()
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

fn style() -> String {
    let card: String = look::ON_A_CARD
        .lines()
        .map(|line| format!("  {line}\n"))
        .collect();
    let mut text = format!(
        "How a chart looks, where you want something else than usual. Write it below the card,\n\
         in `[card.style]`:\n\n{}\n\
         Or let a step return it as JSON and name that result: `style = \"look.style\"`.\n\
         A card in a story has the table `[style]` instead.\n\n{}\n",
        card.replace("  \n", "\n"),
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
