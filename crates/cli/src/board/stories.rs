//! Stories on the board: the text of each step, and the cards and pictures in it. Nothing here
//! starts a step.

use serde::Deserialize;
use serde_json::{Value, json};

use cakrawala_engine::approval::visible;
use cakrawala_engine::command::Type;
use cakrawala_engine::stories;
use cakrawala_engine::views::{self, Shows};

use super::calls::No;
use super::parts::{self, Found};
use super::past;
use super::session::{Session, conflict};
use crate::show::plain;

/// More cards than anybody puts into one story.
const MOST_CARDS: usize = 100;

/// The texts of cards, as they are in a story.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Texts {
    texts: Vec<String>,
    past: Option<i64>,
}

/// What a card should show, and the text that it has now.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Card {
    text: String,
    shows: Shows,
}

/// As the code of a step. That of an earlier run has no version, because nobody can change it.
pub fn read(session: &Session, step: &str, past: Option<i64>) -> Result<Value, No> {
    let trouble = |message: String| conflict("trouble", plain(&message));
    let looked = past.map(|id| past::open(session, id)).transpose()?;
    let folder = match &looked {
        Some(looked) => looked.project(),
        None => session.folder.clone(),
    };
    let story = stories::read(&folder, step).map_err(trouble)?;
    let version = looked.is_none().then_some(story.version);
    Ok(json!({
        "run": null, "file": visible(&story.file), "text": story.text, "version": version,
        "why": null,
    }))
}

/// What is on each card, or what is wrong with it.
pub fn cards(session: &Session, asked: &Texts) -> Result<Value, No> {
    past::scene(session, asked.past, |scene| {
        let seen = scene.seen();
        let project = seen.as_ref().and_then(|seen| seen.project.as_ref());
        let results = project.map(|project| &project.outputs);
        let texts = asked.texts.iter().take(MOST_CARDS);
        let cards: Vec<_> = texts.map(|text| views::card(text, results)).collect();
        Ok(json!({ "cards": cards }))
    })
}

/// The text of a card that shows something else now.
pub fn card(session: &Session, new: &Card) -> Result<Value, No> {
    let seen = session.seen();
    let project = seen.as_ref().and_then(|seen| seen.project.as_ref());
    let results = project.map(|project| &project.outputs);
    let text = views::write_card(&new.text, &new.shows, results);
    let text = text.map_err(|message| conflict("trouble", plain(&message)))?;
    Ok(json!({ "text": text }))
}

pub fn save_picture(session: &Session, step: &str, bytes: &[u8]) -> Result<Value, No> {
    let saved = stories::save_picture(&session.folder, step, bytes);
    let path = saved.map_err(|message| conflict("trouble", plain(&message)))?;
    Ok(json!({ "path": path }))
}

/// Also for a story of an earlier run, because the history keeps no pictures.
pub fn picture(session: &Session, name: &str) -> Result<Found, No> {
    let (path, kind) = stories::picture(&session.folder, name)
        .map_err(|message| parts::no_result(plain(&message)))?;
    Ok(Found {
        path,
        kind: Type::File(kind.to_owned()),
        keep: None,
    })
}
