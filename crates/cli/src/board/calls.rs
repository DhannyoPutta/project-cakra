//! The calls of the board, as HTTP and JSON. Each does one thing with the session or reads
//! one part of a step. Who may call is decided in `door.rs`.

use std::collections::{BTreeMap, BTreeSet, VecDeque};
use std::convert::Infallible;
use std::fs::File;
use std::io::Read;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use axum::body::{Body, Bytes};
use axum::extract::rejection::{
    BytesRejection, JsonRejection, PathRejection, QueryRejection, StringRejection,
};
use axum::extract::{DefaultBodyLimit, FromRequestParts, Path, Query, State};
use axum::handler::Handler;
use axum::http::request::Parts;
use axum::http::{HeaderValue, StatusCode, header};
use axum::response::sse::{Event, KeepAlive, Sse};
use axum::response::{Html, IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router, middleware};
use cakrawala_engine::command::Type;
use cakrawala_engine::images::LARGEST;
use cakrawala_engine::views;
use cakrawala_engine::wires::Wire;
use futures_util::{Stream, StreamExt, stream};
use serde::Deserialize;
use serde_json::{Value, json};
use tokio::sync::Semaphore;
use tokio::sync::mpsc::{self, error::TrySendError};

use super::areas::Arrangement;
use super::closer;
use super::door::{self, Door, OF_A_RESULT, OF_THE_BOARD, RESULTS};
use super::look::{Choice, Look};
use super::parts;
use super::past;
use super::places::Place;
use super::proposals;
use super::session::{Began, Moment, NewChart, NewCode, NewShape, Order, Session, conflict};
use super::stories;
use super::tabs::Tabs;
use super::terminal::{Heard as Said, NewSize, Page as Listener, Place as Spot, Size};
use super::tries::{self, Click};
use super::wires::Colour;

/// The longest question, in bytes. All of them are short.
const LONGEST: usize = 64 * 1024;

/// The longest result that is shown as a page.
const LONGEST_PAGE: usize = 32 * 1024 * 1024;

/// The longest new code of a step together with the version that is not used. The engine takes
/// less, and says so in better words.
const LONGEST_CODE: usize = 32 * 1024 * 1024;

/// How many parts are read at the same time. Each can start DuckDB.
const AT_ONCE: usize = 4;

/// How many tables are saved at the same time. They have places of their own, because one can take
/// minutes, and the board goes on meanwhile.
const SAVED_AT_ONCE: usize = 2;

/// How often a long read finds out whether its project was closed.
const LOOK_AGAIN: Duration = Duration::from_millis(200);

/// How long nothing more is said after a change. Many come together.
const PAUSE: Duration = Duration::from_millis(100);

/// A frame opens its address at once.
const VALID: Duration = Duration::from_secs(60);

/// More than anybody opens in that time.
const MOST_TICKETS: usize = 16;

/// How much of a file to send at once.
const PIECE: usize = 64 * 1024;

/// So many pieces of a table that is saved can wait.
const WAITING: usize = 16;

/// So often the engine looks whether there is room for another one, before it gives up on whoever
/// takes none. That is at least two minutes.
const TRIES: usize = 60_000;
const BETWEEN: Duration = Duration::from_millis(2);

/// The page of `crates/cli/page`, built with `just page`, and the fingerprints of its script
/// and styles. A browser runs nothing else, also if a text could ever get in as HTML.
const PAGE: &str = include_str!("../../page/dist/page.html");
const POLICY: &str = include_str!("../../page/dist/policy.txt");

struct Board {
    tabs: Arc<Tabs>,
    places: Semaphore,
    saving: Arc<Semaphore>,
    tickets: Mutex<Vec<Ticket>>,
}

/// Shows one page once, without the key.
struct Ticket {
    code: String,
    until: Instant,
    page: String,
}

type Shared = State<Arc<Board>>;

/// Why there is no answer: a word for the page, and a sentence for the user.
#[derive(Debug)]
pub struct No(pub StatusCode, pub &'static str, pub String);

impl IntoResponse for No {
    fn into_response(self) -> Response {
        refusal(self.0, self.1, &self.2)
    }
}

pub fn refusal(status: StatusCode, error: &str, message: &str) -> Response {
    let body = json!({ "error": error, "message": message });
    (status, Json(body)).into_response()
}

type Answer = Result<Json<Value>, No>;

pub fn all(tabs: Arc<Tabs>, door: Door) -> Router {
    let board = Arc::new(Board {
        tabs,
        places: Semaphore::new(AT_ONCE),
        saving: Arc::new(Semaphore::new(SAVED_AT_ONCE)),
        tickets: Mutex::default(),
    });
    let nothing = || async {
        No(
            StatusCode::NOT_FOUND,
            "nothing",
            "there is nothing here".to_owned(),
        )
    };
    let of_a_project = Router::new()
        .route("/state", get(state))
        .route("/look", post(look))
        .route("/allow", post(allow))
        .route("/run", post(run))
        .route("/dismiss", post(dismiss))
        .route("/stop", post(stop))
        .route("/light", post(light))
        .route("/places", post(places))
        .route("/wires", post(colour_wire))
        .route("/cards", post(open_cards))
        .route("/change", post(change))
        .route("/undo", post(undo))
        .route("/views", post(change_view))
        .route("/charts", post(change_chart))
        .route("/data", get(data))
        .route("/tries", post(add_try))
        .route(
            "/tries/{id}",
            post(write_try.layer(DefaultBodyLimit::max(LONGEST_CODE))),
        )
        .route("/tries/{id}/delete", post(delete_try))
        .route("/tries/{id}/run", post(run_try))
        .route("/tries/{id}/stop", post(stop_try))
        .route("/tries/{id}/allow", post(allow_try))
        .route("/tries/{id}/step", post(make_step))
        .route("/tries/{id}/rows", get(rows_of_try))
        .route("/tries/{id}/picture", get(picture_of_try))
        .route("/terminal", get(terminal).post(open_terminal))
        .route("/terminal/keys", post(type_in_terminal))
        .route("/terminal/size", post(resize_terminal))
        .route("/history", get(history))
        .route("/history/limit", post(limit_history))
        .route("/history/compare", get(compare))
        .route("/history/{id}", get(past_state))
        .route("/history/{id}/star", post(star))
        .route("/history/{id}/back", get(ask_back).post(bring_back))
        .route("/proposals/{name}", get(proposal))
        .route("/proposals/{name}/take", post(take_proposal))
        .route("/proposals/{name}/refuse", post(refuse_proposal))
        .route("/figure", post(figure))
        .route("/figure/row", post(row))
        .route("/steps/{step}/rows", get(rows).post(sifted))
        .route("/steps/{step}/copy", post(copied))
        .route("/steps/{step}/csv", post(csv))
        .route("/steps/{step}/values", post(values))
        .route("/steps/{step}/spread", post(spread))
        .route("/steps/{step}/drawn", get(drawn))
        .route("/steps/{step}/text", get(text))
        .route("/steps/{step}/style", get(style))
        .route("/steps/{step}/file", get(file))
        .route("/steps/{step}/image", get(image))
        .route("/steps/{step}/things", get(things))
        .route("/steps/{step}/thing", get(thing).post(part_of_thing))
        .route("/steps/{step}/told", get(tables_about).post(told))
        .route("/steps/{step}/named", get(files_named))
        .route("/steps/{step}/beside", get(beside))
        .route(
            "/steps/{step}/code",
            get(code).post(write_code.layer(DefaultBodyLimit::max(LONGEST_CODE))),
        )
        .route(
            "/steps/{step}/story",
            get(story).post(write_story.layer(DefaultBodyLimit::max(LONGEST_CODE))),
        )
        .route(
            "/steps/{step}/story/pictures",
            post(add_picture.layer(DefaultBodyLimit::max(2 * LARGEST))),
        )
        .route("/stories/pictures/{name}", get(picture_of_story))
        .route(
            "/stories/cards",
            post(cards.layer(DefaultBodyLimit::max(LONGEST_CODE))),
        )
        .route("/stories/card", post(card))
        .route("/steps/{step}/section", get(section))
        .route("/steps/{step}/log", get(log))
        .route("/steps/{step}/why", get(why));
    Router::new()
        .route("/", get(page_itself))
        .route(&format!("{RESULTS}{{code}}"), get(show_page))
        .route("/api/tabs", get(tabs_shown))
        .route("/api/changes", get(changes))
        .route("/api/terminals", get(terminals))
        .route("/api/known", get(known))
        .route("/api/parts", get(all_parts))
        .route("/api/open", post(open))
        .route("/api/close", post(close))
        .route("/api/areas", post(areas))
        .route("/api/look", get(look_kept).post(keep_look))
        .route(
            "/api/page",
            post(page).layer(DefaultBodyLimit::max(LONGEST_PAGE)),
        )
        .nest("/api/at/{at}", of_a_project)
        .fallback(nothing)
        .layer(DefaultBodyLimit::max(LONGEST))
        // The last one is the first to see a request.
        .layer(middleware::from_fn_with_state(Arc::new(door), door::guard))
        .with_state(board)
}

/// A question about one project, with the session of its tab.
struct Here {
    board: Arc<Board>,
    session: Arc<Session>,
}

#[derive(Deserialize)]
struct At {
    at: u32,
}

impl FromRequestParts<Arc<Board>> for Here {
    type Rejection = No;

    async fn from_request_parts(parts: &mut Parts, board: &Arc<Board>) -> Result<Self, No> {
        let at = Path::<At>::from_request_parts(parts, board).await;
        let odd = |error: PathRejection| No(error.status(), "bad_question", error.body_text());
        let Path(At { at }) = at.map_err(odd)?;
        Ok(Self {
            board: Arc::clone(board),
            session: board.tabs.session(at)?,
        })
    }
}

#[derive(Deserialize)]
struct OfStep {
    step: String,
}

/// Does work that takes a moment, while others are answered.
async fn work<T: Send + 'static>(
    work: impl FnOnce() -> Result<T, No> + Send + 'static,
) -> Result<T, No> {
    let done = tokio::task::spawn_blocking(work).await;
    done.unwrap_or_else(|_| {
        let message = "Something went wrong in Cakrawala. This is a bug on our side.".to_owned();
        Err(No(StatusCode::INTERNAL_SERVER_ERROR, "mistake", message))
    })
}

/// Goes away with a question, and then nobody waits for the answer.
struct Asked(Arc<AtomicBool>);

impl Drop for Asked {
    fn drop(&mut self) {
        self.0.store(true, Ordering::SeqCst);
    }
}

impl Here {
    /// Does work that takes a moment, while others are answered.
    async fn work<T: Send + 'static>(
        &self,
        work: impl FnOnce(&Arc<Session>) -> Result<T, No> + Send + 'static,
    ) -> Result<T, No> {
        let session = Arc::clone(&self.session);
        self::work(move || work(&session)).await
    }

    /// Before that, nobody knows which steps there are.
    async fn first_look(&self) {
        let mut heard = self.session.listen();
        while self.session.seen().is_none() && heard.changed().await.is_ok() {}
    }

    /// The same as `work` for one part of a step, when there is a place for it.
    async fn read<T: Send + 'static>(
        &self,
        work: impl FnOnce(&Session) -> Result<T, No> + Send + 'static,
    ) -> Result<T, No> {
        self.first_look().await;
        let _place = self.board.places.acquire().await;
        self.work(move |session| work(session)).await
    }

    /// The same for what can take long. It ends when nobody waits for it any more.
    async fn read_or_stop<T: Send + 'static>(
        &self,
        work: impl FnOnce(&Session, &AtomicBool) -> Result<T, No> + Send + 'static,
    ) -> Result<T, No> {
        let asked = Asked(Arc::default());
        let stop = Arc::clone(&asked.0);
        let read = self.read(move |session| work(session, &stop));
        let mut read = std::pin::pin!(read);
        loop {
            if let Ok(done) = tokio::time::timeout(LOOK_AGAIN, &mut read).await {
                return done;
            }
            if self.session.is_over.load(Ordering::SeqCst) {
                asked.0.store(true, Ordering::SeqCst);
            }
        }
    }
}

/// The JSON of a question, or what is wrong with it.
fn body<T>(given: Result<Json<T>, JsonRejection>) -> Result<T, No> {
    let why = |error: JsonRejection| No(error.status(), "bad_question", error.body_text());
    given.map(|Json(given)| given).map_err(why)
}

fn query<T>(given: Result<Query<T>, QueryRejection>) -> Result<T, No> {
    let why = |error: QueryRejection| No(error.status(), "bad_question", error.body_text());
    given.map(|Query(given)| given).map_err(why)
}

async fn page_itself(State(board): Shared) -> Response {
    let mut page = Html(board.tabs.dressed(PAGE)).into_response();
    let policy = HeaderValue::from_str(&format!("{OF_THE_BOARD}; {POLICY}"));
    let policy = policy.expect("both parts are plain text of ours");
    page.headers_mut()
        .insert(header::CONTENT_SECURITY_POLICY, policy);
    page
}

async fn state(here: Here) -> Answer {
    here.first_look().await;
    Ok(Json(here.session.state().unwrap_or_default()))
}

#[derive(Deserialize)]
struct Seen {
    /// The tab that the page shows. Without it, only the row of tabs is told.
    at: Option<u32>,
    /// The one that stands next to it.
    beside: Option<u32>,
}

/// A project that the page shows, and what the page heard of it already.
struct Followed {
    session: Arc<Session>,
    heard: Moment,
    /// What the events about it are called.
    state: &'static str,
    run: &'static str,
}

/// WebKitGTK gives a message to the page only when the next one is there. So an empty one
/// follows, unless there is a real one by then.
fn pushed(
    events: impl Stream<Item = Result<Event, Infallible>>,
) -> impl Stream<Item = Result<Event, Infallible>> {
    const SOON: Duration = Duration::from_millis(20);
    stream::unfold((Box::pin(events), false), |(mut events, owes)| async move {
        if !owes {
            return Some((events.next().await?, (events, true)));
        }
        match tokio::time::timeout(SOON, events.next()).await {
            Ok(event) => Some((event?, (events, true))),
            Err(_) => Some((Ok(Event::default().comment("")), (events, false))),
        }
    })
}

/// `tabs` with all of them, whenever one changed for the row on top. And about the project
/// that the page shows: `state` with everything, whenever something else than progress
/// changed, and `run` with the steps of the run while it goes on. The same about the one next
/// to it, with other names, because a browser has room for few such streams. Whoever is slow
/// gets only the newest.
async fn changes(
    State(board): Shared,
    given: Result<Query<Seen>, QueryRejection>,
) -> Result<Sse<impl Stream<Item = Result<Event, Infallible>>>, No> {
    let Seen { at, beside } = query(given)?;
    let tabs = Arc::clone(&board.tabs);
    let listens = tabs.listen();
    let shown = [
        (at, "state", "run"),
        (
            beside.filter(|_| beside != at),
            "state beside",
            "run beside",
        ),
    ];
    // One that was just closed has no news.
    let followed = shown.into_iter().filter_map(|(at, state, run)| {
        Some(Followed {
            session: tabs.session(at?).ok()?,
            heard: Moment::default(),
            state,
            run,
        })
    });
    let followed: VecDeque<_> = followed.collect();
    let page = tabs.page();
    let row = None::<Value>;
    let start = (tabs, followed, listens, row, false, page);
    let events = stream::unfold(start, |all| async move {
        let (tabs, mut followed, mut listens, mut heard, is_news, page) = all;
        if is_news {
            tokio::time::sleep(PAUSE).await;
        }
        loop {
            // From here on, another change is noticed.
            listens.borrow_and_update();
            let row = tabs.shown();
            let news = if heard.as_ref() == Some(&row) {
                followed.iter_mut().enumerate().find_map(|(i, one)| {
                    let now = one.session.moment();
                    let news = if now.state != one.heard.state {
                        one.session.state().map(|state| (one.state, state))
                    } else if now.run != one.heard.run {
                        one.session.run_now().map(|run| (one.run, run))
                    } else {
                        None
                    }?;
                    one.heard = now;
                    Some((news, Some(i)))
                })
            } else {
                heard = Some(row.clone());
                Some((("tabs", row), None))
            };
            if let Some(((name, data), told)) = news {
                // The other one first the next time, or it could wait for as long as this one
                // has news.
                if let Some(one) = told.and_then(|i| followed.remove(i)) {
                    followed.push_back(one);
                }
                // A text without line breaks, so this is one line.
                let event = Event::default().event(name).data(data.to_string());
                let is_news = told.is_some();
                return Some((Ok(event), (tabs, followed, listens, heard, is_news, page)));
            }
            listens.changed().await.ok()?;
        }
    });
    Ok(Sse::new(pushed(events)).keep_alive(KeepAlive::default()))
}

async fn look(here: Here) -> Answer {
    let look = |session: &Arc<Session>| {
        session.look();
        Ok(Json(session.state().unwrap_or_default()))
    };
    here.work(look).await
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Allow {
    id: String,
}

async fn allow(here: Here, given: Result<Json<Allow>, JsonRejection>) -> Answer {
    let Allow { id } = body(given)?;
    let allow = move |session: &Arc<Session>| {
        session.allow(&id)?;
        Ok(Json(json!({ "allowed": true })))
    };
    here.work(allow).await
}

/// The question about heavy steps gets no answer.
async fn dismiss(here: Here, given: Result<Json<Allow>, JsonRejection>) -> Answer {
    here.session.dismiss(&body(given)?.id);
    Ok(Json(json!({ "dismissed": true })))
}

/// Answers when it is clear whether the run starts.
async fn run(here: Here, given: Result<Json<Order>, JsonRejection>) -> Answer {
    let order = body(given)?;
    // It can have to wait for what runs by itself.
    let began = here.work(move |session| session.run(order)).await?;
    let gone = || {
        Began::Not(No(
            StatusCode::INTERNAL_SERVER_ERROR,
            "mistake",
            "Something went wrong in Cakrawala. This is a bug on our side.".to_owned(),
        ))
    };
    match began.await.unwrap_or_else(|_| gone()) {
        Began::Started => Ok(Json(json!({ "started": true }))),
        Began::Asks(asks) => Ok(Json(json!({ "started": false, "asks": asks }))),
        Began::Not(no) => Err(no),
    }
}

async fn stop(here: Here) -> Answer {
    match here.session.stop() {
        true => Ok(Json(json!({ "stopping": true }))),
        false => Err(No(
            StatusCode::CONFLICT,
            "no_run",
            "nothing runs".to_owned(),
        )),
    }
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Light {
    on: bool,
}

/// Changes the project file: steps, wires and what a step may do.
async fn change(here: Here, given: Result<Json<NewShape>, JsonRejection>) -> Answer {
    let new = body(given)?;
    let change = move |session: &Arc<Session>| session.change_project(&new);
    let number = here.work(change).await?;
    Ok(Json(json!({ "changed": true, "undo": number })))
}

/// The delete that somebody takes back. Only the number that came with it, and no name or text.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Undo {
    id: u64,
}

async fn undo(here: Here, given: Result<Json<Undo>, JsonRejection>) -> Answer {
    let Undo { id } = body(given)?;
    here.work(move |session: &Arc<Session>| session.undo(id))
        .await?;
    Ok(Json(json!({ "undone": true })))
}

/// Changes one chart of the canvas, and gives the name of its file.
async fn change_chart(here: Here, given: Result<Json<NewChart>, JsonRejection>) -> Answer {
    let new = body(given)?;
    let change = move |session: &Arc<Session>| session.change_chart(&new);
    let (chart, number) = here.work(change).await?;
    let mut answer = json!({ "chart": chart });
    if let Some(number) = number {
        answer["undo"] = number.into();
    }
    Ok(Json(answer))
}

/// Changes one view, and gives the name of its file.
async fn change_view(here: Here, given: Result<Json<views::Change>, JsonRejection>) -> Answer {
    let change = body(given)?;
    let change = move |session: &Arc<Session>| session.change_view(&change);
    let view = here.work(change).await?;
    Ok(Json(json!({ "view": view })))
}

/// The files of the project that can be data.
async fn data(here: Here) -> Answer {
    let find = |session: &Session| Ok(Json(json!(parts::data_files(&session.folder))));
    here.read(find).await
}

/// Whether light SQL runs by itself.
async fn light(here: Here, given: Result<Json<Light>, JsonRejection>) -> Answer {
    let Light { on } = body(given)?;
    let turn = move |session: &Arc<Session>| {
        session.turn_light(on)?;
        Ok(Json(json!({ "on": on })))
    };
    here.work(turn).await
}

/// Starts the shell of the project, or goes on with the one that is there.
async fn open_terminal(here: Here, given: Result<Json<Size>, JsonRejection>) -> Answer {
    let size = body(given)?;
    let open = move |session: &Arc<Session>| session.terminal.open(size);
    let (shell, is_new) = here.work(open).await?;
    Ok(Json(json!({ "shell": shell, "is_new": is_new })))
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Keys {
    shell: u32,
    text: String,
}

async fn type_in_terminal(here: Here, given: Result<Json<Keys>, JsonRejection>) -> Answer {
    let Keys { shell, text } = body(given)?;
    here.session.terminal.type_in(shell, &text)?;
    Ok(Json(json!({ "typed": true })))
}

async fn resize_terminal(here: Here, given: Result<Json<NewSize>, JsonRejection>) -> Answer {
    here.session.terminal.resize(body(given)?)?;
    Ok(Json(json!({ "resized": true })))
}

#[derive(Deserialize)]
struct Since {
    shell: Option<u32>,
    from: Option<u64>,
    /// The tab of a project whose shell shows too, and where the page is there.
    beside: Option<u32>,
    beside_shell: Option<u32>,
    beside_from: Option<u64>,
}

/// What the shell says, from where the page is, each time with the place after it. A page that
/// is slow misses what is not kept any more, and then starts again. The same about a second
/// shell, with another name, because a browser has room for few such streams.
async fn terminal(
    here: Here,
    given: Result<Query<Since>, QueryRejection>,
) -> Result<Sse<impl Stream<Item = Result<Event, Infallible>>>, No> {
    let since = query(given)?;
    let spot = |shell: Option<u32>, from: Option<u64>| {
        shell.zip(from).map(|(shell, from)| Spot { shell, from })
    };
    let page = here
        .session
        .terminal
        .listen(spot(since.shell, since.from))?;
    // One that was just closed says nothing.
    let beside = since.beside.and_then(|at| here.board.tabs.session(at).ok());
    let beside = beside.map(|session| {
        let place = spot(since.beside_shell, since.beside_from);
        session.terminal.listen(place)
    });
    let beside = beside.transpose()?.map(|page| heard(page, "said beside"));
    // They take turns, so one that says a lot does not keep the other one waiting.
    let events = stream::select(heard(page, "said"), stream::iter(beside).flatten());
    Ok(Sse::new(pushed(events)).keep_alive(KeepAlive::default()))
}

/// What a shell says, as events with this name.
fn heard(page: Listener, name: &'static str) -> impl Stream<Item = Result<Event, Infallible>> {
    stream::unfold(page, move |mut page| async move {
        let Said {
            place,
            bytes,
            is_start,
            is_past,
            is_over,
        } = page.next().await?;
        // Each byte as one character, because a piece can end inside of a letter.
        let text: String = bytes.into_iter().map(char::from).collect();
        let data = json!({
            "shell": place.shell,
            "from": place.from,
            "text": text,
            "is_start": is_start,
            "is_past": is_past,
            "is_over": is_over,
        });
        let event = Event::default().event(name).data(data.to_string());
        Some((Ok(event), page))
    })
}

async fn areas(State(board): Shared, given: Result<Json<Arrangement>, JsonRejection>) -> Answer {
    let arrangement = body(given)?;
    let tabs = Arc::clone(&board.tabs);
    work(move || tabs.put_areas(arrangement)).await?;
    Ok(Json(json!({ "put": true })))
}

/// For what shows the board itself. The page has it in its first tag already.
async fn look_kept(State(board): Shared) -> Json<Look> {
    Json(board.tabs.look())
}

async fn keep_look(State(board): Shared, given: Result<Json<Choice>, JsonRejection>) -> Answer {
    let choice = body(given)?;
    let tabs = Arc::clone(&board.tabs);
    work(move || tabs.put_look(choice)).await?;
    Ok(Json(json!({ "put": true })))
}

async fn tabs_shown(State(board): Shared) -> Json<Value> {
    Json(board.tabs.shown())
}

/// What a launcher asks before it ends the core.
async fn terminals(State(board): Shared) -> Answer {
    let tabs = Arc::clone(&board.tabs);
    let busy = work(move || Ok(tabs.busy_terminals())).await?;
    Ok(Json(json!({ "busy": busy })))
}

/// The same for every project, so nothing of one is in it.
async fn all_parts() -> Json<Value> {
    Json(parts::list())
}

/// What the user opened before.
async fn known(State(board): Shared) -> Answer {
    let tabs = Arc::clone(&board.tabs);
    work(move || tabs.others()).await.map(Json)
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct OfKnown {
    /// One of those that `known` gave.
    id: String,
}

async fn open(State(board): Shared, given: Result<Json<OfKnown>, JsonRejection>) -> Answer {
    let OfKnown { id } = body(given)?;
    let tabs = Arc::clone(&board.tabs);
    let at = work(move || tabs.open_known(&id)).await?;
    Ok(Json(json!({ "at": at })))
}

/// Stops nothing.
async fn close(State(board): Shared, given: Result<Json<At>, JsonRejection>) -> Answer {
    board.tabs.close(body(given)?.at)?;
    Ok(Json(json!({ "closed": true })))
}

/// The steps whose cards show their settings.
#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct OpenCards {
    open: BTreeSet<String>,
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Moved {
    cards: BTreeMap<String, Option<Place>>,
}

async fn open_cards(here: Here, given: Result<Json<OpenCards>, JsonRejection>) -> Answer {
    let OpenCards { open } = body(given)?;
    let put = move |session: &Arc<Session>| {
        session.open_cards(open.clone())?;
        Ok(Json(json!({ "put": true })))
    };
    here.work(put).await
}

async fn places(here: Here, given: Result<Json<Moved>, JsonRejection>) -> Answer {
    let Moved { cards } = body(given)?;
    let place = move |session: &Arc<Session>| {
        let placed = session.place(&cards)?;
        Ok(Json(json!({ "placed": placed })))
    };
    here.work(place).await
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct NewColour {
    wire: Wire,
    /// Has to be there. `null` is a wire as usual.
    #[serde(deserialize_with = "Option::deserialize")]
    colour: Option<Colour>,
}

async fn colour_wire(here: Here, given: Result<Json<NewColour>, JsonRejection>) -> Answer {
    let NewColour { wire, colour } = body(given)?;
    let put = move |session: &Arc<Session>| {
        let placed = session.colour_wire(&wire, colour)?;
        Ok(Json(json!({ "placed": placed })))
    };
    here.work(put).await
}

#[derive(Deserialize)]
struct Which {
    /// The name of a result. Not needed if there is only one that fits.
    result: Option<String>,
    /// The number of an earlier run, or nothing for the project now.
    past: Option<i64>,
}

#[derive(Deserialize)]
struct Page {
    result: Option<String>,
    #[serde(default)]
    from: usize,
    most: Option<usize>,
    past: Option<i64>,
}

#[derive(Deserialize)]
struct Before {
    before: Option<i64>,
}

/// The earlier runs, the newest first.
async fn history(here: Here, given: Result<Query<Before>, QueryRejection>) -> Answer {
    let Before { before } = query(given)?;
    here.read(move |session| past::list(session, before))
        .await
        .map(Json)
}

async fn limit_history(here: Here, given: Result<Json<past::NewLimit>, JsonRejection>) -> Answer {
    let new = body(given)?;
    here.first_look().await;
    here.work(move |session| past::set_limit(session, &new))
        .await
        .map(Json)
}

#[derive(Deserialize)]
struct Two {
    one: i64,
    /// Nothing for the project now.
    other: Option<i64>,
}

async fn compare(here: Here, given: Result<Query<Two>, QueryRejection>) -> Answer {
    let Two { one, other } = query(given)?;
    here.read(move |session| past::compare(session, one, other))
        .await
        .map(Json)
}

#[derive(Deserialize)]
struct OfPast {
    id: i64,
}

/// The number of a run in the address, or what is wrong with it.
fn run_in(path: Result<Path<OfPast>, PathRejection>) -> Result<i64, No> {
    let why = |error: PathRejection| No(error.status(), "bad_question", error.body_text());
    path.map(|Path(OfPast { id })| id).map_err(why)
}

/// The state of the project as it was in that run.
async fn past_state(here: Here, path: Result<Path<OfPast>, PathRejection>) -> Answer {
    let id = run_in(path)?;
    here.read(move |session| past::state(session, id))
        .await
        .map(Json)
}

async fn star(
    here: Here,
    path: Result<Path<OfPast>, PathRejection>,
    given: Result<Json<Light>, JsonRejection>,
) -> Answer {
    let (id, Light { on }) = (run_in(path)?, body(given)?);
    here.first_look().await;
    here.work(move |session| past::star(session, id, on))
        .await
        .map(Json)
}

async fn ask_back(here: Here, path: Result<Path<OfPast>, PathRejection>) -> Answer {
    let id = run_in(path)?;
    here.read(move |session| past::question(session, id))
        .await
        .map(Json)
}

async fn bring_back(
    here: Here,
    path: Result<Path<OfPast>, PathRejection>,
    given: Result<Json<Allow>, JsonRejection>,
) -> Answer {
    let (id, Allow { id: asked }) = (run_in(path)?, body(given)?);
    here.first_look().await;
    here.work(move |session| past::bring_back(session, id, &asked))
        .await
        .map(Json)
}

#[derive(Deserialize)]
struct OfProposal {
    name: String,
}

#[derive(Deserialize)]
struct Take {
    /// The names of steps with commas between them, or nothing for all that can be taken.
    take: Option<String>,
}

/// The name of a proposal in the address, or what is wrong with it.
fn name_in(path: Result<Path<OfProposal>, PathRejection>) -> Result<String, No> {
    let why = |error: PathRejection| No(error.status(), "bad_question", error.body_text());
    path.map(|Path(OfProposal { name })| name).map_err(why)
}

/// What an agent proposes, and what taking these steps of it would do.
async fn proposal(
    here: Here,
    path: Result<Path<OfProposal>, PathRejection>,
    given: Result<Query<Take>, QueryRejection>,
) -> Answer {
    let (name, Take { take }) = (name_in(path)?, query(given)?);
    let take = take.map(|take| {
        let steps = take.split(',').filter(|step| !step.is_empty());
        steps.map(str::to_owned).collect::<Vec<_>>()
    });
    here.read(move |session| proposals::show(session, &name, take.as_deref()))
        .await
        .map(Json)
}

async fn take_proposal(
    here: Here,
    path: Result<Path<OfProposal>, PathRejection>,
    given: Result<Json<proposals::Wanted>, JsonRejection>,
) -> Answer {
    let (name, wanted) = (name_in(path)?, body(given)?);
    here.first_look().await;
    here.work(move |session| proposals::take(session, &name, &wanted))
        .await
        .map(Json)
}

async fn refuse_proposal(
    here: Here,
    path: Result<Path<OfProposal>, PathRejection>,
    given: Result<Json<proposals::Unwanted>, JsonRejection>,
) -> Answer {
    let (name, unwanted) = (name_in(path)?, body(given)?);
    here.first_look().await;
    here.work(move |session| proposals::refuse(session, &name, &unwanted))
        .await
        .map(Json)
}

async fn rows(
    here: Here,
    Path(OfStep { step }): Path<OfStep>,
    given: Result<Query<Page>, QueryRejection>,
) -> Answer {
    let Page {
        result,
        from,
        most,
        past,
    } = query(given)?;
    let read = move |session: &Session| {
        past::scene(session, past, |scene| {
            parts::rows(scene, &step, result.as_deref(), from, most)
        })
    };
    here.read(read).await.map(Json)
}

/// The rows in another order, or only some of them.
async fn sifted(
    here: Here,
    Path(OfStep { step }): Path<OfStep>,
    given: Result<Json<parts::Sifting>, JsonRejection>,
) -> Answer {
    let wanted = body(given)?;
    let past = wanted.past;
    let read = move |session: &Session, stop: &AtomicBool| {
        past::scene(session, past, |scene| {
            parts::sifted(scene, &step, wanted, stop)
        })
    };
    here.read_or_stop(read).await.map(Json)
}

/// The start of a table as text.
async fn copied(
    here: Here,
    Path(OfStep { step }): Path<OfStep>,
    given: Result<Json<parts::Taking>, JsonRejection>,
) -> Answer {
    let wanted = body(given)?;
    let past = wanted.past;
    let read = move |session: &Session, stop: &AtomicBool| {
        past::scene(session, past, |scene| {
            let _gives = session.gives()?;
            parts::copied(scene, &step, wanted, stop)
        })
    };
    here.read_or_stop(read).await.map(Json)
}

/// A table on its way to whoever saves it.
struct Saving {
    pieces: mpsc::Receiver<Result<parts::Piece, No>>,
    session: Arc<Session>,
    asked: Asked,
}

impl Saving {
    /// The next piece. After the last one there is nothing, also if the end never came.
    async fn next(&mut self) -> Option<Result<parts::Piece, No>> {
        loop {
            if let Ok(piece) = tokio::time::timeout(LOOK_AGAIN, self.pieces.recv()).await {
                return piece;
            }
            if self.session.is_over.load(Ordering::SeqCst) {
                self.asked.0.store(true, Ordering::SeqCst);
            }
        }
    }
}

/// All rows of a table as a file. Only a few pieces are in memory at once: whoever saves it
/// slowly makes the engine wait.
async fn csv(
    here: Here,
    Path(OfStep { step }): Path<OfStep>,
    given: Result<Json<parts::Taking>, JsonRejection>,
) -> Result<Response, No> {
    let wanted = body(given)?;
    let past = wanted.past;
    here.first_look().await;
    // One that was just given up can need a moment to end.
    let place = Arc::clone(&here.board.saving).acquire_owned();
    let place = tokio::time::timeout(LOOK_AGAIN * 5, place).await;
    let busy = "Two tables are being saved already. Try again when one of them is there.";
    let place = place.map_err(|_| conflict("busy", busy))?;
    let place = place.map_err(|_| conflict("trouble", "Cakrawala is closing"))?;
    let asked = Asked(Arc::default());
    let stop = Arc::clone(&asked.0);
    let (send, pieces) = mpsc::channel(WAITING);
    let mut saving = Saving {
        pieces,
        session: Arc::clone(&here.session),
        asked,
    };
    let session = Arc::clone(&here.session);
    tokio::task::spawn_blocking(move || {
        // The next one can begin when the engine is through with this one, also if somebody
        // still holds the last pieces.
        let _place = place;
        let mut tell = |piece| hand_over(&send, Ok(piece), &session, &stop);
        let done = past::scene(&session, past, |scene| {
            let _gives = session.gives()?;
            parts::csv(scene, &step, wanted, &stop, &mut tell)
        });
        // Nothing after the last piece is the good end, as an empty text.
        let end = done.map(|()| parts::Piece::Text(String::new()));
        hand_over(&send, end, &session, &stop);
    });
    // Waits for the first piece, so that what is wrong with the question is said as usual.
    let first = match saving.next().await {
        Some(Ok(parts::Piece::Text(text))) => text,
        Some(Ok(parts::Piece::Asks(asks))) => {
            return Ok(Json(json!({ "asks": asks })).into_response());
        }
        Some(Err(no)) => return Err(no),
        None => return Err(conflict("trouble", "this table could not be read")),
    };
    let pieces = stream::unfold(Some((first, saving)), |now| async {
        let (text, mut saving) = now?;
        if text.is_empty() {
            return None;
        }
        let next = match saving.next().await {
            Some(Ok(parts::Piece::Text(next))) => Some((next, saving)),
            // The answer breaks off, so nobody takes this for the whole table.
            _ => return Some((Err(std::io::Error::other("it broke off")), None)),
        };
        Some((Ok(Bytes::from(text)), next))
    });
    let mut answer = Response::new(Body::from_stream(pieces));
    let headers = answer.headers_mut();
    let kind = HeaderValue::from_static("text/csv; charset=utf-8");
    headers.insert(header::CONTENT_TYPE, kind);
    let policy = HeaderValue::from_static(OF_A_RESULT);
    headers.insert(header::CONTENT_SECURITY_POLICY, policy);
    let attached = HeaderValue::from_static("attachment");
    headers.insert(header::CONTENT_DISPOSITION, attached);
    Ok(answer)
}

/// Waits until there is room for it, but not for somebody who is gone or takes nothing any more.
fn hand_over(
    send: &mpsc::Sender<Result<parts::Piece, No>>,
    mut piece: Result<parts::Piece, No>,
    session: &Session,
    stop: &AtomicBool,
) {
    for _ in 0..TRIES {
        piece = match send.try_send(piece) {
            Ok(()) => return,
            Err(TrySendError::Full(again)) => again,
            Err(TrySendError::Closed(_)) => break,
        };
        if stop.load(Ordering::SeqCst) || session.is_over.load(Ordering::SeqCst) {
            break;
        }
        std::thread::sleep(BETWEEN);
    }
    stop.store(true, Ordering::SeqCst);
}

async fn values(
    here: Here,
    Path(OfStep { step }): Path<OfStep>,
    given: Result<Json<parts::Column>, JsonRejection>,
) -> Answer {
    let wanted = body(given)?;
    let past = wanted.past;
    let read = move |session: &Session, stop: &AtomicBool| {
        past::scene(session, past, |scene| {
            parts::values(scene, &step, wanted, stop)
        })
    };
    here.read_or_stop(read).await.map(Json)
}

async fn spread(
    here: Here,
    Path(OfStep { step }): Path<OfStep>,
    given: Result<Json<parts::OfTable>, JsonRejection>,
) -> Answer {
    let wanted = body(given)?;
    let past = wanted.past;
    let read = move |session: &Session, stop: &AtomicBool| {
        past::scene(session, past, |scene| {
            parts::spread(scene, &step, wanted, stop)
        })
    };
    here.read_or_stop(read).await.map(Json)
}

/// One layer of a chart.
async fn drawn(
    here: Here,
    Path(OfStep { step }): Path<OfStep>,
    given: Result<Query<parts::Layer>, QueryRejection>,
) -> Answer {
    let layer = query(given)?;
    let past = layer.past;
    let read = move |session: &Session| {
        past::scene(session, past, |scene| {
            parts::drawn(scene, &step, layer).map(|drawn| json!(drawn))
        })
    };
    here.read(read).await.map(Json)
}

/// What a ready-made part of a card shows. It names its results itself.
async fn figure(here: Here, given: Result<Json<parts::Part>, JsonRejection>) -> Answer {
    let wanted = body(given)?;
    let past = wanted.past;
    let read = move |session: &Session, stop: &AtomicBool| {
        past::scene(session, past, |scene| {
            parts::figure(scene, wanted.show, stop).map(|figure| json!(figure))
        })
    };
    here.read_or_stop(read).await.map(Json)
}

/// What else the row of one of its points has.
async fn row(here: Here, given: Result<Json<parts::Point>, JsonRejection>) -> Answer {
    let wanted = body(given)?;
    let past = wanted.past;
    let read = move |session: &Session, stop: &AtomicBool| {
        past::scene(session, past, |scene| parts::row(scene, wanted, stop))
    };
    here.read_or_stop(read).await.map(Json)
}

async fn text(
    here: Here,
    Path(OfStep { step }): Path<OfStep>,
    given: Result<Query<Which>, QueryRejection>,
) -> Answer {
    let Which { result, past } = query(given)?;
    let read = move |session: &Session| {
        past::scene(session, past, |scene| {
            parts::text(scene, &step, result.as_deref())
        })
    };
    here.read(read).await.map(Json)
}

/// How a chart looks, if a step says it.
async fn style(
    here: Here,
    Path(OfStep { step }): Path<OfStep>,
    given: Result<Query<Which>, QueryRejection>,
) -> Answer {
    let Which { result, past } = query(given)?;
    let read = move |session: &Session| {
        past::scene(session, past, |scene| {
            parts::look(scene, &step, result.as_deref())
        })
    };
    here.read(read).await.map(Json)
}

async fn code(
    here: Here,
    Path(OfStep { step }): Path<OfStep>,
    given: Result<Query<Which>, QueryRejection>,
) -> Answer {
    let Which { past, .. } = query(given)?;
    here.read(move |session| past::scene(session, past, |scene| parts::code(scene, &step)))
        .await
        .map(Json)
}

async fn write_code(
    here: Here,
    Path(OfStep { step }): Path<OfStep>,
    given: Result<Json<NewCode>, JsonRejection>,
) -> Answer {
    let new = body(given)?;
    here.work(move |session| session.write_code(&step, &new))
        .await
        .map(Json)
}

/// The text that explains a step.
async fn story(
    here: Here,
    Path(OfStep { step }): Path<OfStep>,
    given: Result<Query<Which>, QueryRejection>,
) -> Answer {
    let Which { past, .. } = query(given)?;
    here.read(move |session| stories::read(session, &step, past))
        .await
        .map(Json)
}

async fn write_story(
    here: Here,
    Path(OfStep { step }): Path<OfStep>,
    given: Result<Json<NewCode>, JsonRejection>,
) -> Answer {
    let new = body(given)?;
    here.work(move |session| session.write_story(&step, &new))
        .await
        .map(Json)
}

/// Saves a picture that somebody pasted, and gives where it is.
async fn add_picture(
    here: Here,
    Path(OfStep { step }): Path<OfStep>,
    given: Result<Bytes, BytesRejection>,
) -> Answer {
    let bytes = given.map_err(|error| No(error.status(), "bad_question", error.body_text()))?;
    here.work(move |session| stories::save_picture(session, &step, &bytes))
        .await
        .map(Json)
}

#[derive(Deserialize)]
struct OfPicture {
    name: String,
}

async fn picture_of_story(
    here: Here,
    Path(OfPicture { name }): Path<OfPicture>,
) -> Result<Response, No> {
    let find = move |session: &Session| stories::picture(session, &name);
    send(here.read(find).await?).await
}

/// Reads the cards of a story, without the file, because it can be behind.
async fn cards(here: Here, given: Result<Json<stories::Texts>, JsonRejection>) -> Answer {
    let asked = body(given)?;
    here.read(move |session| stories::cards(session, &asked))
        .await
        .map(Json)
}

async fn card(here: Here, given: Result<Json<stories::Card>, JsonRejection>) -> Answer {
    let new = body(given)?;
    here.read(move |session| stories::card(session, &new))
        .await
        .map(Json)
}

async fn section(here: Here, Path(OfStep { step }): Path<OfStep>) -> Answer {
    here.read(move |session| parts::section(session, &step))
        .await
        .map(Json)
}

async fn log(here: Here, Path(OfStep { step }): Path<OfStep>) -> Answer {
    here.read(move |session| parts::log(session, &step))
        .await
        .map(Json)
}

async fn why(here: Here, Path(OfStep { step }): Path<OfStep>) -> Answer {
    here.read(move |session| parts::why(session, &step))
        .await
        .map(Json)
}

async fn file(
    here: Here,
    Path(OfStep { step }): Path<OfStep>,
    given: Result<Query<Which>, QueryRejection>,
) -> Result<Response, No> {
    let Which { result, past } = query(given)?;
    let find = move |session: &Session| {
        past::scene(session, past, |scene| {
            parts::file(scene, &step, result.as_deref())
        })
    };
    send(here.read(find).await?).await
}

#[derive(Deserialize)]
struct WhichImage {
    result: Option<String>,
    /// As the list of the folder has it. Nothing if the result is one image.
    name: Option<String>,
    past: Option<i64>,
}

async fn image(
    here: Here,
    Path(OfStep { step }): Path<OfStep>,
    given: Result<Query<WhichImage>, QueryRejection>,
) -> Result<Response, No> {
    let WhichImage { result, name, past } = query(given)?;
    let find = move |session: &Session| {
        past::scene(session, past, |scene| {
            parts::image(scene, &step, result.as_deref(), name.as_deref())
        })
    };
    send(here.read(find).await?).await
}

/// All files of a result.
async fn things(
    here: Here,
    Path(OfStep { step }): Path<OfStep>,
    given: Result<Query<Which>, QueryRejection>,
) -> Answer {
    let Which { result, past } = query(given)?;
    let list = move |session: &Session| {
        past::scene(session, past, |scene| {
            closer::things(scene, &step, result.as_deref())
        })
    };
    here.read(list).await.map(Json)
}

/// What one of them is.
async fn thing(
    here: Here,
    Path(OfStep { step }): Path<OfStep>,
    given: Result<Query<closer::Which>, QueryRejection>,
) -> Answer {
    let which = query(given)?;
    let look = move |session: &Session, stop: &AtomicBool| {
        past::scene(session, which.past, |scene| {
            closer::about(scene, &step, &which, stop)
        })
    };
    here.read_or_stop(look).await.map(Json)
}

async fn part_of_thing(
    here: Here,
    Path(OfStep { step }): Path<OfStep>,
    given: Result<Json<closer::Asking>, JsonRejection>,
) -> Answer {
    let wanted = body(given)?;
    let past = wanted.which.past;
    let read = move |session: &Session, stop: &AtomicBool| {
        past::scene(session, past, |scene| {
            closer::part(scene, &step, wanted, stop)
        })
    };
    here.read_or_stop(read).await.map(Json)
}

/// Which tables say something about the files of a result.
async fn tables_about(
    here: Here,
    Path(OfStep { step }): Path<OfStep>,
    given: Result<Query<Which>, QueryRejection>,
) -> Answer {
    let Which { result, past } = query(given)?;
    let look = move |session: &Session, stop: &AtomicBool| {
        past::scene(session, past, |scene| {
            closer::tables_about(scene, &step, result.as_deref(), stop)
        })
    };
    here.read_or_stop(look).await.map(Json)
}

/// Which folders have the files that a table names.
async fn files_named(
    here: Here,
    Path(OfStep { step }): Path<OfStep>,
    given: Result<Query<Which>, QueryRejection>,
) -> Answer {
    let Which { result, past } = query(given)?;
    let look = move |session: &Session, stop: &AtomicBool| {
        past::scene(session, past, |scene| {
            closer::files_named(scene, &step, result.as_deref(), stop)
        })
    };
    here.read_or_stop(look).await.map(Json)
}

/// Which files of other steps are like this one.
async fn beside(
    here: Here,
    Path(OfStep { step }): Path<OfStep>,
    given: Result<Query<closer::Which>, QueryRejection>,
) -> Answer {
    let which = query(given)?;
    let look = move |session: &Session, stop: &AtomicBool| {
        past::scene(session, which.past, |scene| {
            closer::beside(scene, &step, &which, stop)
        })
    };
    here.read_or_stop(look).await.map(Json)
}

/// What one of these tables says about each file.
async fn told(
    here: Here,
    Path(OfStep { step }): Path<OfStep>,
    given: Result<Json<closer::Telling>, JsonRejection>,
) -> Answer {
    let wanted = body(given)?;
    let past = wanted.past;
    let read = move |session: &Session, stop: &AtomicBool| {
        past::scene(session, past, |scene| {
            closer::told(scene, &step, wanted, stop)
        })
    };
    here.read_or_stop(read).await.map(Json)
}

#[derive(Deserialize)]
struct OfTry {
    id: u32,
}

async fn add_try(here: Here, given: Result<Json<tries::New>, JsonRejection>) -> Answer {
    let new = body(given)?;
    here.work(move |session| tries::add(session, &new))
        .await
        .map(Json)
}

async fn write_try(
    here: Here,
    Path(OfTry { id }): Path<OfTry>,
    given: Result<Json<tries::Text>, JsonRejection>,
) -> Answer {
    let new = body(given)?;
    here.work(move |session| tries::write(session, id, new))
        .await
        .map(Json)
}

async fn delete_try(here: Here, Path(OfTry { id }): Path<OfTry>) -> Answer {
    here.work(move |session| tries::delete(session, id))
        .await
        .map(Json)
}

/// Answers at once. What comes out is in the state.
async fn run_try(
    here: Here,
    Path(OfTry { id }): Path<OfTry>,
    given: Result<Json<Click>, JsonRejection>,
) -> Answer {
    let click = body(given)?;
    here.work(move |session| tries::run(session, id, click))
        .await
        .map(Json)
}

async fn stop_try(here: Here, Path(OfTry { id }): Path<OfTry>) -> Answer {
    here.work(move |session| tries::stop(session, id))
        .await
        .map(Json)
}

async fn allow_try(
    here: Here,
    Path(OfTry { id }): Path<OfTry>,
    given: Result<Json<Allow>, JsonRejection>,
) -> Answer {
    let Allow { id: asked } = body(given)?;
    here.work(move |session| tries::allow(session, id, &asked))
        .await
        .map(Json)
}

async fn make_step(
    here: Here,
    Path(OfTry { id }): Path<OfTry>,
    given: Result<Json<tries::Name>, JsonRejection>,
) -> Answer {
    let new = body(given)?;
    here.work(move |session| tries::make_step(session, id, &new))
        .await
        .map(Json)
}

async fn rows_of_try(
    here: Here,
    Path(OfTry { id }): Path<OfTry>,
    given: Result<Query<Page>, QueryRejection>,
) -> Answer {
    let Page { from, most, .. } = query(given)?;
    here.read(move |session| tries::rows(session, id, from, most))
        .await
        .map(Json)
}

#[derive(Deserialize)]
struct Number {
    number: usize,
}

async fn picture_of_try(
    here: Here,
    Path(OfTry { id }): Path<OfTry>,
    given: Result<Query<Number>, QueryRejection>,
) -> Result<Response, No> {
    let Number { number } = query(given)?;
    let find = move |session: &Session| tries::picture(session, id, number);
    send(here.read(find).await?).await
}

/// A place where a frame finds this page. It is a result from which the board took out what
/// browsers would follow to the network (`clean.ts`).
async fn page(State(board): Shared, given: Result<String, StringRejection>) -> Answer {
    let page = given.map_err(|error| No(error.status(), "bad_question", error.body_text()))?;
    let mistake = |message| No(StatusCode::INTERNAL_SERVER_ERROR, "mistake", message);
    let code = door::secret().map_err(mistake)?;
    let path = format!("{RESULTS}{code}");
    let mut tickets = board.tickets.lock().unwrap_or_else(PoisonError::into_inner);
    let now = Instant::now();
    tickets.retain(|ticket| ticket.until > now);
    if tickets.len() >= MOST_TICKETS {
        tickets.remove(0);
    }
    let until = now + VALID;
    tickets.push(Ticket { code, until, page });
    Ok(Json(json!({ "path": path })))
}

async fn show_page(State(board): Shared, Path(code): Path<String>) -> Result<Response, No> {
    let page = {
        let mut tickets = board.tickets.lock().unwrap_or_else(PoisonError::into_inner);
        let now = Instant::now();
        let fits = |ticket: &Ticket| ticket.code == code && ticket.until > now;
        let place = tickets.iter().position(fits);
        place.map(|place| tickets.remove(place).page)
    };
    let gone = "This page can be opened only once. Click the result again.".to_owned();
    let page = page.ok_or(No(StatusCode::NOT_FOUND, "no_result", gone))?;
    let mut answer = Html(page).into_response();
    let policy = HeaderValue::from_static(OF_A_RESULT);
    answer
        .headers_mut()
        .insert(header::CONTENT_SECURITY_POLICY, policy);
    Ok(answer)
}

/// Sends a result as it is, and takes all rights from it.
async fn send(found: parts::Found) -> Result<Response, No> {
    let parts::Found { path, kind, keep } = found;
    let gone = |_| {
        let message = "this result is not there any more".to_owned();
        No(StatusCode::NOT_FOUND, "no_result", message)
    };
    let opened = tokio::task::spawn_blocking(move || {
        let _keep = keep;
        let file = File::open(path)?;
        let length = file.metadata()?.len();
        std::io::Result::Ok((file, length))
    });
    let (file, length) = opened
        .await
        .map_err(|_| ())
        .and_then(|file| file.map_err(|_| ()))
        .map_err(gone)?;
    let pieces = stream::unfold(Some(file), |file| async {
        let mut file = file?;
        let read = tokio::task::spawn_blocking(move || {
            let mut piece = vec![0; PIECE];
            let read = file.read(&mut piece);
            read.map(|length| {
                piece.truncate(length);
                (piece, file)
            })
        });
        match read
            .await
            .unwrap_or_else(|error| Err(std::io::Error::other(error)))
        {
            Ok((piece, _)) if piece.is_empty() => None,
            Ok((piece, file)) => Some((Ok(Bytes::from(piece)), Some(file))),
            Err(error) => Some((Err(error), None)),
        }
    });
    let mut answer = Response::new(Body::from_stream(pieces));
    let headers = answer.headers_mut();
    let kind = media(&kind);
    headers.insert(header::CONTENT_TYPE, HeaderValue::from_static(kind));
    headers.insert(header::CONTENT_LENGTH, HeaderValue::from(length));
    let policy = HeaderValue::from_static(OF_A_RESULT);
    headers.insert(header::CONTENT_SECURITY_POLICY, policy);
    if kind == UNKNOWN {
        let attached = HeaderValue::from_static("attachment");
        headers.insert(header::CONTENT_DISPOSITION, attached);
    }
    Ok(answer)
}

const UNKNOWN: &str = "application/octet-stream";

/// What a browser may show. Everything else is only a file.
fn media(kind: &Type) -> &'static str {
    let Type::File(ending) = kind else {
        return "text/plain; charset=utf-8";
    };
    match &ending[..] {
        "html" | "htm" => "text/html; charset=utf-8",
        "png" => "image/png",
        "jpg" | "jpeg" => "image/jpeg",
        "gif" => "image/gif",
        "webp" => "image/webp",
        "svg" => "image/svg+xml",
        "txt" | "md" | "json" | "csv" | "log" => "text/plain; charset=utf-8",
        _ => UNKNOWN,
    }
}

#[cfg(test)]
mod tests {
    use std::collections::BTreeSet;

    use super::super::DOOR;

    /// Launchers are made from `docs/DOOR.md`, so a call that is not in there does not exist
    /// for them, and one that is gone breaks them.
    #[test]
    fn the_door_is_written_down() {
        let written = include_str!("../../../../docs/DOOR.md");
        assert!(written.contains(&format!("**This is door {DOOR}.**")));
        let (routes, _) = include_str!("calls.rs")
            .split_once("struct Here")
            .expect("code");
        let mut calls = BTreeSet::new();
        for route in routes.split(".route(").skip(1) {
            let (_, route) = route.split_once('"').expect("a path");
            let (path, does) = route.split_once('"').expect("a path");
            // The page of our own, and the one place of a page that a step made.
            if path == "/" || path.contains("{{") {
                continue;
            }
            for (method, how) in [("GET", "get("), ("POST", "post(")] {
                if does.contains(how) {
                    calls.insert(format!("{method} {path}"));
                }
            }
        }
        assert!(calls.len() > 60, "{calls:?}");
        // The first cell of a row in a table. Two calls of the same path share one.
        let rows = written.lines().filter_map(|line| line.strip_prefix("| `"));
        let mut said = BTreeSet::new();
        for row in rows.filter(|row| row.starts_with("GET") || row.starts_with("POST")) {
            let cell = row.split(" |").next().expect("a cell");
            let words = format!("`{cell}");
            let mut last = String::new();
            for call in words.split('`').skip(1).step_by(2) {
                let call = call.split('?').next().expect("a call");
                let (method, path) = call.split_once(' ').unwrap_or((call, ""));
                let method = if path.is_empty() && method.starts_with('/') {
                    said.insert(format!("POST {method}"));
                    continue;
                } else {
                    method
                };
                if !path.is_empty() {
                    path.clone_into(&mut last);
                }
                said.insert(format!("{method} {last}"));
            }
        }
        let missing: Vec<_> = calls.difference(&said).collect();
        let gone: Vec<_> = said.difference(&calls).collect();
        assert!(
            missing.is_empty() && gone.is_empty(),
            "missing {missing:?}, gone {gone:?}"
        );
    }
}
