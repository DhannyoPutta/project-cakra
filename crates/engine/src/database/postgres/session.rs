//! One connection to a PostgreSQL server, with a clock that can end it.

use std::error::Error as _;
use std::io;
use std::net::IpAddr;
use std::sync::Arc;
use std::sync::atomic::{AtomicBool, Ordering};
use std::time::{Duration, Instant};

use rustls::client::danger::{HandshakeSignatureValid, ServerCertVerified, ServerCertVerifier};
use rustls::crypto::{CryptoProvider, verify_tls12_signature, verify_tls13_signature};
use rustls::pki_types::{CertificateDer, ServerName, UnixTime};
use rustls::{CertificateError, ClientConfig, DigitallySignedStruct, SignatureScheme};
use rustls_platform_verifier::BuilderVerifierExt;
use tokio::runtime::Builder;
use tokio_postgres::config::SslMode;
use tokio_postgres::error::{ErrorPosition, SqlState};
use tokio_postgres::{Client, Config, Error};
use tokio_postgres_rustls::MakeRustlsConnect;

use crate::database::Login;
use crate::run::Failure;

const USUAL_PORT: u16 = 5432;

/// How long signing in may take.
const PATIENCE: Duration = Duration::from_secs(30);

/// How long to wait until the server knows that it should stop.
const FAREWELL: Duration = Duration::from_secs(5);

/// How often to look whether someone wants to stop.
const PAUSE: Duration = Duration::from_millis(50);

/// How much later than our own clock the one of the server ends a query. So ours
/// says what happened, and the other is for when this computer is gone. The
/// message of the server could be in any language.
const GRACE: Duration = Duration::from_secs(2);

/// The server ends a transaction that waits longer than this for us, for
/// example because this computer is gone.
const IDLE: Duration = Duration::from_secs(60);

/// Where the database is and how to sign in. Nothing is connected yet.
pub(super) struct Server {
    pub(super) config: Config,
    /// Such as `db.example.com:5432`.
    address: String,
    /// Whether it is on this computer.
    pub(super) is_here: bool,
    user: String,
    time: Duration,
}

/// Why work ended early.
enum Halt {
    Stopped,
    TooLong,
}

/// Accepts every certificate, only for a server on this computer. There the
/// password may go without encryption, so this makes nothing worse. It is
/// needed for a tunnel to a server that insists on encryption, whose certificate
/// has the name of the other computer.
#[derive(Debug)]
struct AnyCertificate(Arc<CryptoProvider>);

impl ServerCertVerifier for AnyCertificate {
    fn verify_server_cert(
        &self,
        _: &CertificateDer<'_>,
        _: &[CertificateDer<'_>],
        _: &ServerName<'_>,
        _: &[u8],
        _: UnixTime,
    ) -> Result<ServerCertVerified, rustls::Error> {
        Ok(ServerCertVerified::assertion())
    }

    fn verify_tls12_signature(
        &self,
        message: &[u8],
        certificate: &CertificateDer<'_>,
        signature: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        let known = &self.0.signature_verification_algorithms;
        verify_tls12_signature(message, certificate, signature, known)
    }

    fn verify_tls13_signature(
        &self,
        message: &[u8],
        certificate: &CertificateDer<'_>,
        signature: &DigitallySignedStruct,
    ) -> Result<HandshakeSignatureValid, rustls::Error> {
        let known = &self.0.signature_verification_algorithms;
        verify_tls13_signature(message, certificate, signature, known)
    }

    fn supported_verify_schemes(&self) -> Vec<SignatureScheme> {
        self.0.signature_verification_algorithms.supported_schemes()
    }
}

struct Clock<'a> {
    stop: &'a AtomicBool,
    end: Option<Instant>,
}

impl Clock<'_> {
    fn new(stop: &AtomicBool, time: Duration) -> Clock<'_> {
        let end = Instant::now().checked_add(time);
        Clock { stop, end }
    }

    fn halt(&self) -> Option<Halt> {
        if self.stop.load(Ordering::Relaxed) {
            return Some(Halt::Stopped);
        }
        let is_over = self.end.is_some_and(|end| Instant::now() >= end);
        is_over.then_some(Halt::TooLong)
    }

    async fn watch<T>(&self, work: impl Future<Output = T>) -> Result<T, Halt> {
        let mut work = std::pin::pin!(work);
        loop {
            if let Some(halt) = self.halt() {
                return Err(halt);
            }
            if let Ok(done) = tokio::time::timeout(PAUSE, &mut work).await {
                return Ok(done);
            }
        }
    }
}

impl Server {
    pub fn new(login: &Login) -> Result<Self, Failure> {
        let (host, port) = split(&login.address).ok_or_else(|| {
            // Without the text itself, because it could have a password in it.
            Failure::new(
                "the address of a PostgreSQL server is only its name and port, like `db.example.com:5432`",
            )
        })?;
        let is_here = is_this_computer(host);
        let mut config = Config::new();
        config
            .host(host)
            .port(port)
            .user(&login.user)
            .dbname(&login.database)
            .application_name("cakrawala")
            .connect_timeout(PATIENCE)
            // Without encryption, others on the way could read the password.
            .ssl_mode(match is_here {
                true => SslMode::Prefer,
                false => SslMode::Require,
            });
        let password = login.password.reveal();
        if !password.is_empty() {
            config.password(password);
        }
        Ok(Self {
            config,
            address: login.address.clone(),
            is_here,
            user: login.user.clone(),
            time: login.limits.time,
        })
    }

    /// Signs in, does the work in a transaction that can only read, and signs
    /// out. Ends soon when `stop` is true or the time is over, also on the
    /// server.
    pub fn with<T>(
        &self,
        stop: &AtomicBool,
        time: Duration,
        work: impl AsyncFnOnce(&Client) -> Result<T, Failure>,
    ) -> Result<T, Failure> {
        let time = time.min(self.time);
        let encryption = self.encryption()?;
        let runtime = Builder::new_current_thread()
            .enable_all()
            .build()
            .map_err(|error| Failure::new(format!("cannot start a connection: {error}")))?;
        let result = runtime.block_on(self.connected(stop, time, encryption, work));
        // Does not wait for a name that is still being looked up.
        runtime.shutdown_background();
        result
    }

    async fn connected<T>(
        &self,
        stop: &AtomicBool,
        time: Duration,
        encryption: MakeRustlsConnect,
        work: impl AsyncFnOnce(&Client) -> Result<T, Failure>,
    ) -> Result<T, Failure> {
        let clock = Clock::new(stop, time.min(PATIENCE));
        let connected = clock.watch(self.config.connect(encryption.clone())).await;
        let (client, connection) = match connected {
            Ok(Ok(both)) => both,
            Ok(Err(error)) => return Err(self.no_connection(&error)),
            Err(Halt::Stopped) => return Err(stopped()),
            Err(Halt::TooLong) => {
                return Err(Failure::of_login(format!(
                    "PostgreSQL at {} does not answer; check the address, and whether you need a VPN",
                    self.address
                )));
            }
        };
        let connection = tokio::spawn(connection);

        let clock = Clock::new(stop, time);
        let cancel = client.cancel_token();
        let work = async {
            client
                .batch_execute(&rules(time))
                .await
                .map_err(|error| failure(&error))?;
            work(&client).await
        };
        match clock.watch(work).await {
            Ok(Err(failure)) if client.is_closed() => {
                // The connection itself knows why.
                let ended = tokio::time::timeout(PAUSE, connection).await;
                match ended {
                    Ok(Ok(Err(error))) => Err(self.lost(&error)),
                    _ => Err(failure),
                }
            }
            Ok(result) => result,
            Err(halt) => {
                // Otherwise the server goes on until it wants to send something.
                let _ = tokio::time::timeout(FAREWELL, cancel.cancel_query(encryption)).await;
                Err(match halt {
                    Halt::Stopped => stopped(),
                    Halt::TooLong => too_long(),
                })
            }
        }
    }

    fn encryption(&self) -> Result<MakeRustlsConnect, Failure> {
        let cannot = |error: &dyn std::fmt::Display| {
            Failure::new(format!(
                "cannot check certificates on this computer: {error}"
            ))
        };
        let provider = Arc::new(rustls::crypto::aws_lc_rs::default_provider());
        let config = ClientConfig::builder_with_provider(provider.clone())
            .with_safe_default_protocol_versions()
            .map_err(|error| cannot(&error))?;
        let config = match self.is_here {
            true => config
                .dangerous()
                .with_custom_certificate_verifier(Arc::new(AnyCertificate(provider))),
            // Companies have certificates of their own, and the system knows
            // them.
            false => config
                .with_platform_verifier()
                .map_err(|error| cannot(&error))?,
        };
        Ok(MakeRustlsConnect::new(config.with_no_client_auth()))
    }

    fn no_connection(&self, error: &Error) -> Failure {
        let address = &self.address;
        if let Some(error) = error.as_db_error() {
            let user = &self.user;
            return Failure::of_login(match *error.code() {
                SqlState::INVALID_PASSWORD => {
                    format!("PostgreSQL at {address} did not accept the password for `{user}`")
                }
                _ => format!("PostgreSQL at {address} said no: {}", said(error)),
            });
        }
        let Some(cause) = error.source() else {
            return Failure::of_login(format!(
                "cannot connect to PostgreSQL at {address}: {error}"
            ));
        };
        let outside = cause.downcast_ref::<io::Error>();
        let inside = outside
            .and_then(io::Error::get_ref)
            .and_then(|cause| cause.downcast_ref::<rustls::Error>());
        Failure::of_login(match (inside, &cause.to_string()[..]) {
            (Some(error), _) => certificate(address, error),
            (None, "server does not support TLS") => format!(
                "PostgreSQL at {address} does not offer encryption, so others could read your password on the way. Ask the people who run it to turn on `ssl`. Or, if you can sign in there with SSH, open a tunnel and use the address `localhost:5433`:  ssh -L 5433:localhost:5432 the-server"
            ),
            (None, "password missing") => {
                format!("PostgreSQL at {address} wants a password, and there is none")
            }
            (None, cause) => format!("cannot connect to PostgreSQL at {address}: {cause}"),
        })
    }

    fn lost(&self, error: &Error) -> Failure {
        let why = match error.as_db_error() {
            Some(error) => said(error),
            None => match error.source() {
                Some(cause) => cause.to_string(),
                None => error.to_string(),
            },
        };
        Failure::new(format!(
            "the connection to PostgreSQL at {} ended: {why}",
            self.address
        ))
    }
}

/// Opens the transaction. The SQL of a step cannot make it a writing one again.
/// The rest makes the text of the answer the same with every server.
fn rules(time: Duration) -> String {
    let milliseconds = |time: Duration| time.as_millis().clamp(1, i32::MAX as u128);
    format!(
        "BEGIN READ ONLY;
         SET LOCAL statement_timeout = {};
         SET LOCAL idle_in_transaction_session_timeout = {};
         SET LOCAL standard_conforming_strings = on;
         SET LOCAL TimeZone = 'UTC';
         SET LOCAL DateStyle = 'ISO, YMD';
         SET LOCAL IntervalStyle = 'postgres';
         SET LOCAL bytea_output = 'hex';
         SET LOCAL extra_float_digits = 3;
         -- Otherwise a big table is not always read from its beginning.
         SET LOCAL synchronize_seqscans = off;
         -- If this program is killed, the server notices and stops working. Only
         -- newer servers can, and not on every system.
         SELECT pg_catalog.set_config(name, '2s', true) FROM pg_catalog.pg_settings
         WHERE name = 'client_connection_check_interval' AND pg_catalog.version() ~ 'linux';",
        milliseconds(time.saturating_add(GRACE)),
        milliseconds(IDLE),
    )
}

pub(super) fn stopped() -> Failure {
    Failure::new("stopped")
}

pub(super) fn too_long() -> Failure {
    Failure::new("it took longer than your time limit, so it was stopped")
}

/// What the server said about our work.
pub(super) fn failure(error: &Error) -> Failure {
    match error.as_db_error() {
        Some(error) if *error.code() == SqlState::QUERY_CANCELED => {
            // Someone else on the server can stop it too.
            match error.message().contains("statement timeout") {
                true => too_long(),
                false => Failure::new(said(error)),
            }
        }
        Some(error) => Failure::new(said(error)),
        None => {
            let cause = error.source().map(ToString::to_string);
            Failure::new(format!(
                "the connection to PostgreSQL broke: {}",
                cause.unwrap_or_else(|| error.to_string())
            ))
        }
    }
}

/// The same, with the place in a query that has `before` in front of `sql`.
pub(super) fn failure_in(error: &Error, before: &str, sql: &str) -> Failure {
    let place = match error.as_db_error().and_then(|error| error.position()) {
        Some(ErrorPosition::Original(letter)) => place(*letter, before, sql),
        _ => None,
    };
    Failure {
        offset: place,
        ..failure(error)
    }
}

/// PostgreSQL counts letters, and from 1.
fn place(letter: u32, before: &str, sql: &str) -> Option<usize> {
    let letter = usize::try_from(letter).ok()?.checked_sub(1)?;
    let letter = letter.checked_sub(before.chars().count())?;
    sql.char_indices().nth(letter).map(|(at, _)| at)
}

fn said(error: &tokio_postgres::error::DbError) -> String {
    let message = error.message();
    match error.hint() {
        Some(hint) => format!("{message}. {hint}"),
        None => message.to_owned(),
    }
}

fn certificate(address: &str, error: &rustls::Error) -> String {
    let why = match error {
        rustls::Error::InvalidCertificate(why) => why,
        _ => return format!("cannot start encryption with PostgreSQL at {address}: {error}"),
    };
    match why {
        CertificateError::UnknownIssuer => format!(
            "nobody that this computer trusts vouches for the certificate of PostgreSQL at {address}. If your company or provider has its own certificate authority, add its certificate to the ones of this computer"
        ),
        CertificateError::NotValidForName | CertificateError::NotValidForNameContext { .. } => {
            format!(
                "the certificate of PostgreSQL at {address} belongs to a server with another name; use the name in the certificate as the address"
            )
        }
        CertificateError::Expired | CertificateError::ExpiredContext { .. } => format!(
            "the certificate of PostgreSQL at {address} has expired; the people who run it have to renew it"
        ),
        _ => format!("the certificate of PostgreSQL at {address} is not valid: {error}"),
    }
}

fn split(address: &str) -> Option<(&str, u16)> {
    // An address with colons in it is in brackets, such as `[::1]:5432`.
    let (host, port) = match address.strip_prefix('[') {
        Some(rest) => {
            let (host, port) = rest.split_once(']')?;
            host.parse::<IpAddr>().ok()?;
            (
                host,
                port.strip_prefix(':').or(port.is_empty().then_some(""))?,
            )
        }
        None => address.split_once(':').unwrap_or((address, "")),
    };
    // Also refuses the path of a socket and several servers in one address.
    ServerName::try_from(host).ok()?;
    let port = match port {
        "" => USUAL_PORT,
        port => port.parse().ok().filter(|port| *port > 0)?,
    };
    Some((host, port))
}

/// Only what is surely this computer.
fn is_this_computer(host: &str) -> bool {
    host.eq_ignore_ascii_case("localhost")
        || host.parse::<IpAddr>().is_ok_and(|ip| ip.is_loopback())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::database::{Brand, Limits, Password};

    fn login(address: &str) -> Login {
        Login {
            brand: Brand::Postgres,
            address: address.to_owned(),
            database: "shop".to_owned(),
            user: "sari".to_owned(),
            password: Password::new("top secret"),
            limits: Limits::default(),
        }
    }

    #[test]
    fn an_address_is_a_name_and_a_port() {
        assert_eq!(split("db.example.com:6543"), Some(("db.example.com", 6543)));
        assert_eq!(split("db.example.com"), Some(("db.example.com", 5432)));
        assert_eq!(split("10.0.0.7:5432"), Some(("10.0.0.7", 5432)));
        assert_eq!(split("[::1]:5433"), Some(("::1", 5433)));
        assert_eq!(split("[2001:db8::7]"), Some(("2001:db8::7", 5432)));
        for wrong in [
            "",
            ":5432",
            "db.example.com:0",
            "db.example.com:99999",
            "db:5432:1",
            "[::1",
            "[::1]5432",
            "[db.example.com]:5432",
            "/var/run/postgresql",
            "postgres://db.example.com",
            "sari:top secret@db.example.com",
            "a.example.com,b.example.com",
        ] {
            assert_eq!(split(wrong), None, "{wrong}");
        }
    }

    #[test]
    fn only_this_computer_may_go_without_encryption() {
        for here in ["localhost:5432", "127.0.0.1", "127.1.2.3:1", "[::1]:5432"] {
            let server = Server::new(&login(here)).expect("a good address");
            assert_eq!(server.config.get_ssl_mode(), SslMode::Prefer, "{here}");
        }
        for away in [
            "db.example.com",
            "localhost.example.com",
            "10.0.0.7",
            "0.0.0.0",
            "[::2]",
            "127.0.0.1.example.com",
        ] {
            let server = Server::new(&login(away)).expect("a good address");
            assert_eq!(server.config.get_ssl_mode(), SslMode::Require, "{away}");
        }
    }

    #[test]
    fn a_wrong_address_is_not_repeated() {
        let login = login("postgres://sari:top secret@db.example.com/shop");
        let failure = Server::new(&login).err().expect("a refusal");
        assert!(!failure.message.contains("top secret"), "{failure:?}");
        assert!(failure.message.contains("db.example.com:5432"));
    }

    #[test]
    fn a_place_is_counted_in_letters_and_from_one() {
        let sql = "SELECT 'é', x";
        assert_eq!(place(9 + 13, "BEFORE (\n", sql), sql.find('x'));
        assert_eq!(place(1, "BEFORE (\n", sql), None);
        assert_eq!(place(0, "", sql), None);
        assert_eq!(place(99, "", sql), None);
    }

    #[test]
    fn a_long_time_still_fits_into_the_setting() {
        assert!(rules(Duration::MAX).contains("statement_timeout = 2147483647;"));
        // Zero would mean no limit.
        assert!(rules(Duration::ZERO).contains("statement_timeout = 2000;"));
    }

    #[test]
    fn nobody_waits_for_a_server_that_says_nothing() {
        let silent = std::net::TcpListener::bind("127.0.0.1:0").expect("a free port");
        let address = silent.local_addr().expect("a port").to_string();
        let server = Server::new(&login(&address)).expect("a good address");
        let begin = Instant::now();
        let ask = |stop: bool, time: u64| {
            let time = Duration::from_millis(time);
            let done = server.with(&AtomicBool::new(stop), time, async |_| Ok(()));
            done.expect_err("a refusal").message
        };
        assert_eq!(ask(true, 60_000), "stopped");
        assert!(ask(false, 200).contains("does not answer"));
        assert!(begin.elapsed() < Duration::from_secs(10));
    }

    #[test]
    fn a_server_without_encryption_gets_no_password() {
        use std::io::{Read, Write};
        let server = std::net::TcpListener::bind("127.0.0.1:0").expect("a free port");
        let port = server.local_addr().expect("a port").port();
        let heard = std::thread::spawn(move || {
            let (mut stream, _) = server.accept().expect("a connection");
            let mut question = [0; 8];
            stream.read_exact(&mut question).expect("a connection");
            stream.write_all(b"N").expect("a connection");
            let mut rest = Vec::new();
            stream.read_to_end(&mut rest).expect("a connection");
            rest
        });
        // As if it was another computer.
        let mut server = Server::new(&login(&format!("127.0.0.1:{port}"))).expect("a good address");
        server.config.ssl_mode(SslMode::Require);
        let stop = AtomicBool::new(false);
        let done = server.with(&stop, PATIENCE, async |_| Ok(()));
        let message = done.expect_err("a refusal").message;
        assert!(message.contains("does not offer encryption"), "{message}");
        assert!(message.contains("ssh -L"), "{message}");
        assert_eq!(heard.join().expect("no panic"), b"");
    }
}
