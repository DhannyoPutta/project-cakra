//! Sends one query to ClickHouse and hands on what comes back.
//!
//! The waiting happens on a thread of its own, so that `stop` works at any
//! moment.

use std::hash::{BuildHasher, RandomState};
use std::io::{self, Read};
use std::net::IpAddr;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, AtomicU64, Ordering};
use std::sync::mpsc::{Receiver, RecvTimeoutError, SyncSender, sync_channel};
use std::thread;
use std::time::{Duration, Instant};

use base64::Engine as _;
use base64::prelude::BASE64_STANDARD;
use ureq::http::{HeaderMap, HeaderValue, Uri};
use ureq::tls::{RootCerts, TlsConfig};
use ureq::{Agent, Timeout};

use crate::run::Failure;

const CONNECT: Duration = Duration::from_secs(10);
/// How often someone who waits looks at `stop`.
const LOOK: Duration = Duration::from_millis(20);
/// How long to wait until the server heard that a query should end.
const GOODBYE: Duration = Duration::from_secs(1);
const PIECE: usize = 64 * 1024;

/// Where a database is, and who asks.
pub(super) struct Server {
    /// Such as `https://db.example.com:8443/`.
    uri: String,
    /// The same as people say it: `db.example.com:8443`.
    pub name: String,
    has_port: bool,
    /// The user and password. It is marked, so that no log shows it.
    login: HeaderValue,
}

impl Server {
    pub fn new(address: &str, user: &str, password: &str) -> Result<Self, Failure> {
        let wrong = |why: &str| {
            Err(Failure::new(format!(
                "the address of this ClickHouse {why}. It looks like `https://db.example.com:8443`"
            )))
        };
        let Ok(uri) = address.trim().parse::<Uri>() else {
            return wrong("cannot be read");
        };
        // The address itself is not shown: there could be a password in it.
        let (Some(scheme), Some(authority)) = (uri.scheme_str(), uri.authority()) else {
            return wrong("has to begin with `https://`");
        };
        if authority.as_str().contains('@') {
            return wrong("must not contain a user or password");
        }
        if !matches!(uri.path(), "" | "/") || uri.query().is_some() {
            return wrong("has to end after the name and the port");
        }
        let host = authority.host();
        match scheme {
            "https" => {}
            "http" if is_this_computer(host) => {}
            "http" => {
                return Err(Failure::new(format!(
                    "the way to {host} is not encrypted, so others could read your password. \
                     Use an address with `https://`. Only a database on this computer can do without"
                )));
            }
            _ => return wrong("has to begin with `https://`"),
        }
        if user.contains(':') {
            return Err(Failure::new("the user name cannot have a `:` in it"));
        }
        let secret = BASE64_STANDARD.encode(format!("{user}:{password}"));
        let mut login = HeaderValue::from_str(&format!("Basic {secret}"))
            .map_err(|_| Failure::new("this user and password cannot be sent"))?;
        login.set_sensitive(true);
        Ok(Self {
            uri: format!("{scheme}://{authority}/"),
            name: authority.to_string(),
            has_port: uri.port_u16().is_some(),
            login,
        })
    }

    /// Sends one query. The answer is complete on the server when its first
    /// part is there.
    pub fn send<'a>(
        &self,
        sql: String,
        settings: &[(&str, String)],
        until: Instant,
        stop: &'a AtomicBool,
    ) -> Result<Reply<'a>, Lost> {
        let id = query_id();
        let (agent, parts) = self.post(sql, settings, &id)?;
        let mut reply = Reply {
            status: 0,
            headers: HeaderMap::new(),
            parts,
            agent,
            until,
            stop,
        };
        match reply.part() {
            Ok(Part::Head(status, headers)) => {
                reply.status = status;
                reply.headers = headers;
                Ok(reply)
            }
            Ok(Part::Bytes(_) | Part::End) => Err(Lost::Other("it sent nothing".to_owned())),
            Err(lost) => {
                drop(reply);
                // It could still be running there, also if only the network broke.
                if !matches!(lost, Lost::Other(_)) {
                    self.end(&id);
                }
                Err(lost)
            }
        }
    }

    fn post(
        &self,
        sql: String,
        settings: &[(&str, String)],
        id: &str,
    ) -> Result<(Agent, Parts), Lost> {
        let agent = agent();
        let request = settings
            .iter()
            .fold(agent.post(&self.uri), |request, (name, value)| {
                request.query(name, value)
            })
            .query("query_id", id)
            .header("Authorization", self.login.clone());
        let (sender, parts) = sync_channel(16);
        thread::Builder::new()
            .name("clickhouse".to_owned())
            .spawn(move || talk(request.send(sql), &sender))
            .map_err(|error| Lost::Other(error.to_string()))?;
        Ok((agent, parts))
    }

    /// Ends a query in the database. A closed connection is noticed only when
    /// the query reads something, which can take long in a large join. Not
    /// every login may use `KILL QUERY`, but each can replace its own query by
    /// another one with the same id.
    fn end(&self, id: &str) {
        let settings = [
            ("readonly", "1".to_owned()),
            ("replace_running_query", "1".to_owned()),
        ];
        if let Ok((agent, parts)) = self.post("SELECT 1".to_owned(), &settings, id) {
            // The connection closes anyway, so the answer does not matter.
            let _ = parts.recv_timeout(GOODBYE);
            agent.shutdown();
        }
    }

    /// What went wrong on the way, for people.
    pub fn explain(&self, error: &ureq::Error) -> String {
        let name = &self.name;
        let unknown = format!("there is no server with the name {name}");
        let port = match self.has_port {
            true => "",
            false => {
                ". The address has no port: ClickHouse often uses 8443, as in `https://db.example.com:8443`"
            }
        };
        let error = match error {
            ureq::Error::HostNotFound => return unknown,
            ureq::Error::Timeout(Timeout::Connect | Timeout::Resolve) => {
                return format!("{name} does not answer{port}");
            }
            ureq::Error::Io(error) => error,
            other => return format!("the connection to {name} broke: {other}"),
        };
        if error.kind() == io::ErrorKind::ConnectionRefused {
            return format!("no database answers at {name}{port}");
        }
        if is_unknown_name(error) {
            return unknown;
        }
        let secrecy = error
            .get_ref()
            .and_then(|error| error.downcast_ref::<rustls::Error>());
        match secrecy {
            Some(rustls::Error::InvalidCertificate(why)) => format!(
                "{name} could not prove who it is, so your password was not sent. {}",
                refused(why)
            ),
            Some(rustls::Error::InvalidMessage(_)) => {
                format!("{name} does not answer with encryption. Is the port right?")
            }
            _ => format!("the connection to {name} broke: {error}"),
        }
    }
}

/// The system says this in its own way, without a kind of error for it.
fn is_unknown_name(error: &io::Error) -> bool {
    let is_windows_number = matches!(error.raw_os_error(), Some(11_001..=11_004));
    is_windows_number || error.to_string().starts_with("failed to lookup address")
}

/// Every query gets its own, because stopping a query closes its agent for good.
fn agent() -> Agent {
    let tls = TlsConfig::builder()
        // The certificates of this computer. Companies often add their own.
        .root_certs(RootCerts::PlatformVerifier)
        .unversioned_rustls_crypto_provider(Arc::new(rustls::crypto::aws_lc_rs::default_provider()))
        .build();
    Agent::config_builder()
        .tls_config(tls)
        // Otherwise a variable such as `HTTP_PROXY` picks who sees the login.
        .proxy(None)
        // A server could send the login on to a stranger.
        .max_redirects(0)
        .max_redirects_will_error(false)
        .http_status_as_error(false)
        .timeout_resolve(Some(CONNECT))
        .timeout_connect(Some(CONNECT))
        .user_agent("cakrawala")
        .build()
        .new_agent()
}

fn is_this_computer(host: &str) -> bool {
    let bare = host.trim_start_matches('[').trim_end_matches(']');
    host.eq_ignore_ascii_case("localhost")
        || bare.parse::<IpAddr>().is_ok_and(|ip| ip.is_loopback())
}

/// Different for every query, also between computers.
fn query_id() -> String {
    static COUNT: AtomicU64 = AtomicU64::new(0);
    let count = COUNT.fetch_add(1, Ordering::Relaxed);
    let random = || RandomState::new().hash_one((count, std::process::id()));
    format!("cakrawala-{:016x}{:016x}", random(), random())
}

fn refused(why: &rustls::CertificateError) -> String {
    use rustls::CertificateError as Why;
    match why {
        Why::UnknownIssuer => {
            "Nobody that this computer trusts vouches for its certificate. If it belongs to your \
             company, its administrator can tell you how to add their certificate to this computer"
                .to_owned()
        }
        Why::Expired | Why::ExpiredContext { .. } => "Its certificate is too old".to_owned(),
        Why::NotValidForName | Why::NotValidForNameContext { .. } => {
            "Its certificate is for another name".to_owned()
        }
        other => format!("Its certificate was refused: {other}"),
    }
}

enum Part {
    Head(u16, HeaderMap),
    Bytes(Vec<u8>),
    End,
}

type Parts = Receiver<Result<Part, ureq::Error>>;

/// Why there is no answer, or no more of it.
pub(super) enum Lost {
    Stopped,
    TooLong,
    Broken(ureq::Error),
    Other(String),
}

/// Runs on the other thread. It ends when nobody listens any more.
fn talk(
    result: Result<ureq::http::Response<ureq::Body>, ureq::Error>,
    sender: &SyncSender<Result<Part, ureq::Error>>,
) {
    let response = match result {
        Ok(response) => response,
        Err(error) => {
            let _ = sender.send(Err(error));
            return;
        }
    };
    let (head, body) = response.into_parts();
    let mut body = body.into_reader();
    let mut part = Ok(Part::Head(head.status.as_u16(), head.headers));
    loop {
        let is_last = !matches!(part, Ok(Part::Head(..) | Part::Bytes(_)));
        if sender.send(part).is_err() || is_last {
            return;
        }
        let mut piece = vec![0; PIECE];
        part = match body.read(&mut piece) {
            Ok(0) => Ok(Part::End),
            Ok(length) => {
                piece.truncate(length);
                Ok(Part::Bytes(piece))
            }
            Err(error) => Err(ureq::Error::Io(error)),
        };
    }
}

/// An answer that is still arriving. Dropping it closes the connection.
pub(super) struct Reply<'a> {
    pub status: u16,
    pub headers: HeaderMap,
    parts: Parts,
    agent: Agent,
    until: Instant,
    stop: &'a AtomicBool,
}

impl Reply<'_> {
    pub fn header(&self, name: &str) -> Option<&str> {
        self.headers.get(name)?.to_str().ok()
    }

    /// The next bytes, or `None` at the end.
    pub fn next(&mut self) -> Result<Option<Vec<u8>>, Lost> {
        match self.part()? {
            Part::Bytes(bytes) => Ok(Some(bytes)),
            Part::Head(..) | Part::End => Ok(None),
        }
    }

    /// All of a short answer. The rest of a long one is left out.
    pub fn text(&mut self, most: usize) -> Result<String, Lost> {
        let mut all = Vec::new();
        while let Some(bytes) = self.next()? {
            all.extend(bytes);
            if all.len() >= most {
                all.truncate(most);
                break;
            }
        }
        Ok(String::from_utf8_lossy(&all).into_owned())
    }

    fn part(&mut self) -> Result<Part, Lost> {
        loop {
            if self.stop.load(Ordering::Relaxed) {
                return Err(Lost::Stopped);
            }
            if Instant::now() >= self.until {
                return Err(Lost::TooLong);
            }
            match self.parts.recv_timeout(LOOK) {
                Ok(part) => return part.map_err(Lost::Broken),
                Err(RecvTimeoutError::Timeout) => {}
                Err(RecvTimeoutError::Disconnected) => {
                    return Err(Lost::Other("it ended without a reason".to_owned()));
                }
            }
        }
    }
}

impl Drop for Reply<'_> {
    fn drop(&mut self) {
        self.agent.clone().shutdown();
    }
}
