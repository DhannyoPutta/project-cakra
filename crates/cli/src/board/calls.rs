//! The calls of the board, as HTTP and JSON. Each does one thing with the session or reads
//! one part of a step. Who may call is decided in `door.rs`.

use std::collections::BTreeMap;
use std::convert::Infallible;
use std::fs::File;
use std::io::Read;
use std::sync::{Arc, Mutex, PoisonError};
use std::time::{Duration, Instant};

use axum::body::{Body, Bytes};
use axum::extract::rejection::{JsonRejection, QueryRejection, StringRejection};
use axum::extract::{DefaultBodyLimit, Path, Query, State};
use axum::http::{HeaderValue, StatusCode, header};
use axum::response::sse::{Event, KeepAlive, Sse};
use axum::response::{Html, IntoResponse, Response};
use axum::routing::{get, post};
use axum::{Json, Router, middleware};
use cakrawala_engine::command::Type;
use futures_util::stream::{self, Stream};
use serde::Deserialize;
use serde_json::{Value, json};
use tokio::sync::Semaphore;

use super::door::{self, Door, OF_A_RESULT, OF_THE_BOARD, RESULTS};
use super::panel::Panel;
use super::parts;
use super::places::Place;
use super::session::{Began, Moment, Order, Session};

/// The longest question, in bytes. All of them are short.
const LONGEST: usize = 64 * 1024;

/// The longest result that is shown as a page.
const LONGEST_PAGE: usize = 32 * 1024 * 1024;

/// How many parts are read at the same time. Each can start DuckDB.
const AT_ONCE: usize = 4;

/// How long nothing more is said after a change. Many come together.
const PAUSE: Duration = Duration::from_millis(100);

/// A frame opens its address at once.
const VALID: Duration = Duration::from_secs(60);

/// More than anybody opens in that time.
const MOST_TICKETS: usize = 16;

/// How much of a file to send at once.
const PIECE: usize = 64 * 1024;

/// The page of `crates/cli/page`, built with `just page`, and the fingerprints of its script
/// and styles. A browser runs nothing else, also if a text could ever get in as HTML.
const PAGE: &str = include_str!("../../page/dist/page.html");
const POLICY: &str = include_str!("../../page/dist/policy.txt");

struct Board {
    session: Arc<Session>,
    places: Semaphore,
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

pub fn all(session: Arc<Session>, door: Door) -> Router {
    let board = Arc::new(Board {
        session,
        places: Semaphore::new(AT_ONCE),
        tickets: Mutex::default(),
    });
    let nothing = || async {
        No(
            StatusCode::NOT_FOUND,
            "nothing",
            "there is nothing here".to_owned(),
        )
    };
    Router::new()
        .route("/", get(page_itself))
        .route(&format!("{RESULTS}{{code}}"), get(open))
        .route("/api/state", get(state))
        .route("/api/changes", get(changes))
        .route("/api/look", post(look))
        .route("/api/allow", post(allow))
        .route("/api/run", post(run))
        .route("/api/stop", post(stop))
        .route("/api/light", post(light))
        .route("/api/places", post(places))
        .route("/api/panel", post(panel))
        .route(
            "/api/page",
            post(page).layer(DefaultBodyLimit::max(LONGEST_PAGE)),
        )
        .route("/api/steps/{step}/rows", get(rows))
        .route("/api/steps/{step}/text", get(text))
        .route("/api/steps/{step}/file", get(file))
        .route("/api/steps/{step}/code", get(code))
        .route("/api/steps/{step}/log", get(log))
        .route("/api/steps/{step}/why", get(why))
        .fallback(nothing)
        .layer(DefaultBodyLimit::max(LONGEST))
        // The last one is the first to see a request.
        .layer(middleware::from_fn_with_state(Arc::new(door), door::guard))
        .with_state(board)
}

impl Board {
    /// Does work that takes a moment, while others are answered.
    async fn work<T: Send + 'static>(
        &self,
        work: impl FnOnce(&Arc<Session>) -> Result<T, No> + Send + 'static,
    ) -> Result<T, No> {
        let session = Arc::clone(&self.session);
        let done = tokio::task::spawn_blocking(move || work(&session)).await;
        done.unwrap_or_else(|_| {
            let message =
                "Something went wrong in Cakrawala. This is a bug on our side.".to_owned();
            Err(No(StatusCode::INTERNAL_SERVER_ERROR, "mistake", message))
        })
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
        let _place = self.places.acquire().await;
        self.work(move |session| work(session)).await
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

async fn page_itself() -> Response {
    let mut page = Html(PAGE).into_response();
    let policy = HeaderValue::from_str(&format!("{OF_THE_BOARD}; {POLICY}"));
    let policy = policy.expect("both parts are plain text of ours");
    page.headers_mut()
        .insert(header::CONTENT_SECURITY_POLICY, policy);
    page
}

async fn state(State(board): Shared) -> Answer {
    board.first_look().await;
    Ok(Json(board.session.state().unwrap_or_default()))
}

/// `state` with everything, whenever something else than progress changed, and `run` with
/// the steps of the run while it goes on. Whoever is slow gets only the newest.
async fn changes(State(board): Shared) -> Sse<impl Stream<Item = Result<Event, Infallible>>> {
    let session = Arc::clone(&board.session);
    let heard = session.listen();
    let start = (session, heard, Moment::default());
    let events = stream::unfold(start, |(session, mut heard, mut last)| async move {
        if last != Moment::default() {
            tokio::time::sleep(PAUSE).await;
        }
        loop {
            // From here on, another change is noticed.
            heard.borrow_and_update();
            let now = session.moment();
            let news = if now.state != last.state {
                session.state().map(|state| ("state", state))
            } else if now.run != last.run {
                session.run_now().map(|run| ("run", run))
            } else {
                None
            };
            if let Some((name, data)) = news {
                // A text without line breaks, so this is one line.
                let event = Event::default().event(name).data(data.to_string());
                last = now;
                return Some((Ok(event), (session, heard, last)));
            }
            heard.changed().await.ok()?;
        }
    });
    Sse::new(events).keep_alive(KeepAlive::default())
}

async fn look(State(board): Shared) -> Answer {
    let look = |session: &Arc<Session>| {
        session.look();
        Ok(Json(session.state().unwrap_or_default()))
    };
    board.work(look).await
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Allow {
    id: String,
}

async fn allow(State(board): Shared, given: Result<Json<Allow>, JsonRejection>) -> Answer {
    let Allow { id } = body(given)?;
    let allow = move |session: &Arc<Session>| {
        session.allow(&id)?;
        Ok(Json(json!({ "allowed": true })))
    };
    board.work(allow).await
}

/// Answers when it is clear whether the run starts.
async fn run(State(board): Shared, given: Result<Json<Order>, JsonRejection>) -> Answer {
    let order = body(given)?;
    // It can have to wait for what runs by itself.
    let began = board.work(move |session| session.run(order)).await?;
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

async fn stop(State(board): Shared) -> Answer {
    match board.session.stop() {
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

/// Whether light SQL runs by itself.
async fn light(State(board): Shared, given: Result<Json<Light>, JsonRejection>) -> Answer {
    let Light { on } = body(given)?;
    let turn = move |session: &Arc<Session>| {
        session.turn_light(on)?;
        Ok(Json(json!({ "on": on })))
    };
    board.work(turn).await
}

async fn panel(State(board): Shared, given: Result<Json<Panel>, JsonRejection>) -> Answer {
    let panel = body(given)?;
    let put = move |session: &Arc<Session>| {
        session.put_panel(panel)?;
        Ok(Json(json!({ "put": true })))
    };
    board.work(put).await
}

#[derive(Deserialize)]
#[serde(deny_unknown_fields)]
struct Moved {
    cards: BTreeMap<String, Option<Place>>,
}

async fn places(State(board): Shared, given: Result<Json<Moved>, JsonRejection>) -> Answer {
    let Moved { cards } = body(given)?;
    let place = move |session: &Arc<Session>| {
        let placed = session.place(&cards)?;
        Ok(Json(json!({ "placed": placed })))
    };
    board.work(place).await
}

#[derive(Deserialize)]
struct Which {
    /// The name of a result. Not needed if there is only one that fits.
    result: Option<String>,
}

#[derive(Deserialize)]
struct Page {
    result: Option<String>,
    #[serde(default)]
    from: usize,
    most: Option<usize>,
}

async fn rows(
    State(board): Shared,
    Path(step): Path<String>,
    given: Result<Query<Page>, QueryRejection>,
) -> Answer {
    let Page { result, from, most } = query(given)?;
    let read = move |session: &Session| parts::rows(session, &step, result.as_deref(), from, most);
    board.read(read).await.map(Json)
}

async fn text(
    State(board): Shared,
    Path(step): Path<String>,
    given: Result<Query<Which>, QueryRejection>,
) -> Answer {
    let Which { result } = query(given)?;
    let read = move |session: &Session| parts::text(session, &step, result.as_deref());
    board.read(read).await.map(Json)
}

async fn code(State(board): Shared, Path(step): Path<String>) -> Answer {
    board
        .read(move |session| parts::code(session, &step))
        .await
        .map(Json)
}

async fn log(State(board): Shared, Path(step): Path<String>) -> Answer {
    board
        .read(move |session| parts::log(session, &step))
        .await
        .map(Json)
}

async fn why(State(board): Shared, Path(step): Path<String>) -> Answer {
    board
        .read(move |session| parts::why(session, &step))
        .await
        .map(Json)
}

async fn file(
    State(board): Shared,
    Path(step): Path<String>,
    given: Result<Query<Which>, QueryRejection>,
) -> Result<Response, No> {
    let Which { result } = query(given)?;
    let find = move |session: &Session| parts::file(session, &step, result.as_deref());
    send(board.read(find).await?).await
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

async fn open(State(board): Shared, Path(code): Path<String>) -> Result<Response, No> {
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
    let parts::Found { path, kind } = found;
    let gone = |_| {
        let message = "this result is not there any more".to_owned();
        No(StatusCode::NOT_FOUND, "no_result", message)
    };
    let opened = tokio::task::spawn_blocking(move || {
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
