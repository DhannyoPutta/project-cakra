//! Who may talk to the board. A page from anywhere can make a browser send requests to
//! this computer, so each one is looked at before anything else sees it:
//!
//! - It has to name the address that we print. A name on the web can be made to lead here,
//!   but the browser then sends that name.
//! - If it says from which page it comes, that has to be the board.
//! - It needs the key in a header, except for the page itself and for results that were
//!   opened with a ticket.
//!
//! No answer allows other pages to read it. Each answer to someone with the key has a proof
//! that only we know. When the board is over, another program can get its address, and the
//! page then sees that it is not us.

use std::path::PathBuf;
use std::sync::{Arc, Mutex, PoisonError};

use axum::extract::{Request, State};
use axum::http::{HeaderMap, HeaderName, HeaderValue, StatusCode, header};
use axum::middleware::Next;
use axum::response::{IntoResponse, Response};

use super::calls::refusal;

pub const KEY: &str = "cakrawala-key";
const PROOF: HeaderName = HeaderName::from_static("cakrawala-proof");

/// Where results are that a frame shows. A frame cannot send a header, so what comes after
/// this is a ticket that works once.
pub const RESULTS: &str = "/result/";

/// The page loads only what is ours, and nobody can put it in a frame. It adds which script
/// and which styles it may use. Nothing else has any.
pub const OF_THE_BOARD: &str = "default-src 'none'; img-src 'self' blob:; font-src 'self'; connect-src 'self'; frame-src 'self'; \
     base-uri 'none'; form-action 'none'; frame-ancestors 'none'";

/// For a result, which a stranger could have written: no scripts, nothing from the network,
/// and no part in the board. It can only show what is in it. Browsers still follow hints to
/// connect somewhere, so the page takes those out before (`clean.ts`).
pub const OF_A_RESULT: &str = "sandbox; default-src 'none'; img-src data:; font-src data:; \
     style-src 'unsafe-inline'; base-uri 'none'; form-action 'none'; frame-ancestors 'self'";

pub struct Door {
    host: String,
    origin: String,
    /// Comparing two of these takes the same time for every wrong key.
    key: blake3::Hash,
    /// The page never sends it back, so nobody can learn it by asking.
    proof: HeaderValue,
    /// The file that brought the browser here.
    opened_by: Mutex<Option<PathBuf>>,
}

impl Door {
    /// Also returns the new key.
    pub fn new(port: u16) -> Result<(Self, String), String> {
        let key = secret()?;
        let host = format!("127.0.0.1:{port}");
        let door = Self {
            origin: format!("http://{host}"),
            host,
            key: blake3::hash(key.as_bytes()),
            proof: HeaderValue::from_str(&secret()?).map_err(|error| error.to_string())?,
            opened_by: Mutex::default(),
        };
        Ok((door, key))
    }

    /// The key is in this file, so it goes away as soon as someone has the key.
    pub fn delete_when_open(&mut self, file: PathBuf) {
        self.opened_by = Mutex::new(Some(file));
    }

    /// Whether this request has the key. It was not refused, so it did not lack it.
    fn has_key(request: &Request) -> bool {
        request.headers().contains_key(KEY) && needs_key(request.uri().path())
    }

    fn is_open(&self) {
        let mut file = self
            .opened_by
            .lock()
            .unwrap_or_else(PoisonError::into_inner);
        if let Some(file) = file.take() {
            let _ = std::fs::remove_file(file);
        }
    }

    fn refuses(&self, request: &Request) -> Option<Response> {
        let headers = request.headers();
        let is_ours = |name: HeaderName, ours: &str| {
            only(headers, &name).is_some_and(|value| value == ours.as_bytes())
        };
        if !is_ours(header::HOST, &self.host) {
            let why = "this address does not lead to the board";
            return Some(refusal(StatusCode::FORBIDDEN, "wrong_host", why));
        }
        if headers.contains_key(header::ORIGIN) && !is_ours(header::ORIGIN, &self.origin) {
            let why = "only the board itself may ask";
            return Some(refusal(StatusCode::FORBIDDEN, "wrong_origin", why));
        }
        if !needs_key(request.uri().path()) {
            return None;
        }
        let key = only(headers, &HeaderName::from_static(KEY));
        if key.is_none_or(|key| blake3::hash(key) != self.key) {
            let why = "open the address that `cakrawala board` printed";
            return Some(refusal(StatusCode::UNAUTHORIZED, "no_key", why));
        }
        None
    }
}

fn needs_key(path: &str) -> bool {
    path != "/" && !path.starts_with(RESULTS)
}

/// The value of a header. Nothing if it is there twice, because then nobody can say which
/// one counts.
fn only<'a>(headers: &'a HeaderMap, name: &HeaderName) -> Option<&'a [u8]> {
    let mut values = headers.get_all(name).iter();
    let first = values.next()?;
    values.next().is_none().then_some(first.as_bytes())
}

/// 256 random bits from the system.
pub fn secret() -> Result<String, String> {
    let mut bytes = [0; 32];
    getrandom::fill(&mut bytes).map_err(|error| format!("could not make a key: {error}"))?;
    Ok(blake3::Hash::from_bytes(bytes).to_hex().to_string())
}

/// Stands in front of every call.
pub async fn guard(State(door): State<Arc<Door>>, request: Request, next: Next) -> Response {
    let mut answer = match door.refuses(&request) {
        Some(refusal) => refusal,
        None if Door::has_key(&request) => {
            door.is_open();
            let mut answer = next.run(request).await.into_response();
            answer.headers_mut().insert(PROOF, door.proof.clone());
            answer
        }
        None => next.run(request).await.into_response(),
    };
    let headers = answer.headers_mut();
    headers
        .entry(header::CONTENT_SECURITY_POLICY)
        .or_insert(HeaderValue::from_static(OF_THE_BOARD));
    for (name, value) in [
        (header::X_CONTENT_TYPE_OPTIONS, "nosniff"),
        (header::REFERRER_POLICY, "no-referrer"),
        (header::CACHE_CONTROL, "no-store"),
        (header::X_DNS_PREFETCH_CONTROL, "off"),
        (
            HeaderName::from_static("cross-origin-resource-policy"),
            "same-origin",
        ),
        (
            HeaderName::from_static("cross-origin-opener-policy"),
            "same-origin",
        ),
    ] {
        headers.insert(name, HeaderValue::from_static(value));
    }
    answer
}
