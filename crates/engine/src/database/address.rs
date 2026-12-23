//! Where a database is, as people write it.

use std::net::{Ipv4Addr, Ipv6Addr};

use super::{Brand, Password};

/// PostgreSQL uses this port unless somebody changes it.
const POSTGRES_PORT: u16 = 5432;

/// What was in one line of text, such as
/// `postgres://sari:secret@db.example.com/shop`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Parts {
    /// Without anything else, and always written in the same way.
    pub address: String,
    pub database: Option<String>,
    pub user: Option<String>,
    pub password: Option<Password>,
    /// Whether there was more at the end, which nobody uses.
    pub has_rest: bool,
}

/// Returns an address that has nothing else in it, always written in the same
/// way. No error here contains the text itself, because it could have a
/// password in it.
pub fn check(brand: Brand, text: &str) -> Result<String, String> {
    let parts = take_apart(brand, text)?;
    let is_only_address = !parts.has_rest
        && parts.database.is_none()
        && parts.user.is_none()
        && parts.password.is_none();
    match is_only_address {
        true => Ok(parts.address),
        false => Err(format!(
            "the address may only have the server and the port, like `{}`; the database, user and password have their own places",
            parts.address
        )),
    }
}

/// The server alone, such as `db.example.com`.
pub fn host(address: &str) -> &str {
    let place = address
        .split_once("://")
        .map_or(address, |(_, place)| place);
    match place.rsplit_once(':') {
        Some((host, port)) if port.bytes().all(|b| b.is_ascii_digit()) => host,
        _ => place,
    }
}

/// Finds the address in a line that can have a database, a user and a password
/// in it too, because many people copy such a line from somewhere.
pub fn take_apart(brand: Brand, text: &str) -> Result<Parts, String> {
    let text = text.trim();
    let (scheme, rest) = match text.split_once("://") {
        Some((scheme, rest)) => (Some(scheme.to_lowercase()), rest),
        None => (None, text),
    };
    let scheme = scheme.as_deref();
    let end = rest.find(['/', '?', '#']).unwrap_or(rest.len());
    let (server, rest) = rest.split_at(end);
    // The password can have one of these characters in it, and then the server
    // is not what it looks like.
    if rest.contains('@') {
        return Err(like(brand));
    }
    let (login, place) = match server.rsplit_once('@') {
        Some((login, place)) => (Some(login), place),
        None => (None, server),
    };
    let (host, port) = split_port(place).ok_or_else(|| like(brand))?;
    let address = match brand {
        Brand::ClickHouse => clickhouse(scheme, &host, port)?,
        Brand::Postgres => postgres(scheme, &host, port)?,
    };
    let (user, password) = match login.map(|login| login.split_once(':').unwrap_or((login, ""))) {
        Some((user, password)) => (part(user, brand)?, part(password, brand)?),
        None => (None, None),
    };
    let (path, more) = rest.split_at(rest.find(['?', '#']).unwrap_or(rest.len()));
    let path = path.trim_start_matches('/');
    let (database, has_path) = match brand {
        // Its addresses have no database in them, but people copy the one of
        // its web page.
        Brand::ClickHouse => (None, !path.is_empty()),
        Brand::Postgres => (part(path, brand)?, false),
    };
    Ok(Parts {
        address,
        database,
        user,
        password: password.map(Password::new),
        has_rest: has_path || !more.is_empty(),
    })
}

fn like(brand: Brand) -> String {
    let example = match brand {
        Brand::ClickHouse => "https://db.example.com:8443",
        Brand::Postgres => "db.example.com:5432",
    };
    format!("write only the server and the port, like `{example}`")
}

fn clickhouse(scheme: Option<&str>, host: &str, port: Option<u16>) -> Result<String, String> {
    let here = is_this_computer(host);
    let (right, usual) = match here {
        true => ("http", 8123),
        false => ("https", 8443),
    };
    let suggested = port.unwrap_or(usual);
    let scheme = match scheme {
        Some("https") => "https",
        Some("http") if here => "http",
        Some("http") => {
            return Err(format!(
                "`http://` is not encrypted, so others could read your password on the way; use `https://`, for example `https://{host}:{suggested}`"
            ));
        }
        Some("postgres" | "postgresql") => {
            return Err("this is an address of PostgreSQL, but it has to be ClickHouse".to_owned());
        }
        Some(_) | None => {
            return Err(format!(
                "the address of ClickHouse has to start with `{right}://`, for example `{right}://{host}:{suggested}`"
            ));
        }
    };
    match port {
        Some(port) => Ok(format!("{scheme}://{host}:{port}")),
        None => Err(format!(
            "the port is missing, for example `{scheme}://{host}:{usual}`"
        )),
    }
}

fn postgres(scheme: Option<&str>, host: &str, port: Option<u16>) -> Result<String, String> {
    let port = port.unwrap_or(POSTGRES_PORT);
    match scheme {
        None | Some("postgres" | "postgresql") => Ok(format!("{host}:{port}")),
        Some("clickhouse" | "clickhouses") => {
            Err("this is an address of ClickHouse, but it has to be PostgreSQL".to_owned())
        }
        Some("http" | "https") => Err(format!(
            "PostgreSQL has no web address, so leave out `http://` or `https://` and check the port, which is usually {POSTGRES_PORT}"
        )),
        Some(_) => Err(like(Brand::Postgres)),
    }
}

/// Whether a `host` is surely this computer. Without encryption, a password may
/// not leave it.
pub fn is_this_computer(host: &str) -> bool {
    let inside = host.trim_start_matches('[').trim_end_matches(']');
    host == "localhost"
        || host.parse::<Ipv4Addr>().is_ok_and(|ip| ip.is_loopback())
        || inside.parse::<Ipv6Addr>().is_ok_and(|ip| ip.is_loopback())
}

fn is_plain(part: &str) -> bool {
    let allowed = |b: u8| b.is_ascii_alphanumeric() || b == b'-' || b == b'_';
    !part.is_empty() && !part.starts_with('-') && part.bytes().all(allowed)
}

/// The server in small letters, and the port if there is one.
fn split_port(place: &str) -> Option<(String, Option<u16>)> {
    // An address with colons in it is in brackets, such as `[::1]:5432`.
    let (host, port) = match place.find(']') {
        Some(end) => {
            let ip: Ipv6Addr = place.strip_prefix('[')?.get(..end - 1)?.parse().ok()?;
            let rest = &place[end + 1..];
            let port = match rest.is_empty() {
                true => None,
                false => Some(rest.strip_prefix(':')?),
            };
            (format!("[{ip}]"), port)
        }
        None => {
            let (host, port) = match place.split_once(':') {
                Some((host, port)) => (host, Some(port)),
                None => (place, None),
            };
            let host = host.to_lowercase();
            (host.split('.').all(is_plain).then_some(host)?, port)
        }
    };
    let port = match port {
        Some(port) if port.bytes().all(|b| b.is_ascii_digit()) => {
            Some(port.parse().ok().filter(|port| *port > 0)?)
        }
        Some(_) => return None,
        None => None,
    };
    Some((host, port))
}

/// One piece of such a line. In there, `%40` means `@`.
fn part(text: &str, brand: Brand) -> Result<Option<String>, String> {
    let decoded = decode(text).filter(|text| !text.contains(char::is_control));
    // More than one `/` in a row could be anything.
    let decoded = decoded.filter(|_| !text.contains('/'));
    let decoded = decoded.ok_or_else(|| like(brand))?;
    Ok((!decoded.is_empty()).then_some(decoded))
}

fn decode(text: &str) -> Option<String> {
    let mut bytes = Vec::new();
    let mut rest = text.as_bytes();
    while let Some((first, after)) = rest.split_first() {
        rest = after;
        if *first != b'%' {
            bytes.push(*first);
            continue;
        }
        let (code, after) = rest.split_at_checked(2)?;
        let digit = |b: u8| char::from(b).to_digit(16);
        bytes.push(u8::try_from(digit(code[0])? * 16 + digit(code[1])?).ok()?);
        rest = after;
    }
    String::from_utf8(bytes).ok()
}

#[cfg(test)]
mod tests {
    use super::*;
    use Brand::{ClickHouse, Postgres};

    #[test]
    fn a_good_address_is_always_written_the_same() {
        for (brand, text, expected) in [
            (ClickHouse, "https://db.example.com:8443", None),
            (
                ClickHouse,
                " HTTPS://DB.example.com:8443/ ",
                Some("https://db.example.com:8443"),
            ),
            (ClickHouse, "http://localhost:8123", None),
            (ClickHouse, "http://127.0.0.1:8123", None),
            (ClickHouse, "http://[::1]:8123", None),
            (Postgres, "db.example.com:5433", None),
            (Postgres, "db.example.com", Some("db.example.com:5432")),
            (Postgres, "[2001:db8::1]:5432", None),
            (Postgres, "[2001:DB8::1]", Some("[2001:db8::1]:5432")),
            (Postgres, "postgres://db", Some("db:5432")),
        ] {
            let found = check(brand, text);
            assert_eq!(found.as_deref(), Ok(expected.unwrap_or(text)), "{text}");
        }
    }

    #[test]
    fn a_mistake_says_what_to_type_and_never_repeats_a_password() {
        for (brand, text, expected) in [
            (ClickHouse, "", "like `https://db.example.com:8443`"),
            (
                ClickHouse,
                "db.example.com",
                "`https://db.example.com:8443`",
            ),
            (ClickHouse, "db.example.com:9000", "start with `https://`"),
            (ClickHouse, "localhost", "`http://localhost:8123`"),
            (ClickHouse, "https://db", "`https://db:8443`"),
            (ClickHouse, "http://db.example.com:8123", "not encrypted"),
            // This is not the computer that it looks like.
            (ClickHouse, "http://127.0.0.1.evil.com:1", "not encrypted"),
            (ClickHouse, "http://localhost@evil.com:1", "not encrypted"),
            (ClickHouse, "postgres://a:hunter2@db/x", "PostgreSQL"),
            (ClickHouse, "a:hunter2@db:8443", "start with `https://`"),
            (ClickHouse, "https://a:hunter2@db:1", "own places"),
            (ClickHouse, "https://db:8443/play", "own places"),
            (Postgres, "https://db.example.com:8443", "no web address"),
            (Postgres, "clickhouse://db", "ClickHouse"),
            (Postgres, "postgres://a:hunter2@db/x", "`db:5432`"),
            (Postgres, "db:5432?password=hunter2", "`db:5432`"),
            // A password that is not written as it should be.
            (Postgres, "postgres://a:1/hunter2@db/x", "write only"),
            (Postgres, "postgres://a:1?hunter2@db/x", "write only"),
            (Postgres, "postgres://a:hunter2%zz@db/x", "write only"),
            (Postgres, "postgres://a:hunter2%0a@db/x", "write only"),
            (Postgres, "db:hunter2", "write only"),
            (Postgres, "db:0", "write only"),
            (Postgres, "db:99999", "write only"),
            (Postgres, "db:+1", "write only"),
            (Postgres, "db:", "write only"),
            (Postgres, "a b", "write only"),
            (Postgres, "::1", "write only"),
            (Postgres, "]:1", "write only"),
            (Postgres, "[", "write only"),
            (Postgres, "/var/run/postgresql", "write only"),
            (Postgres, "one,two:5432", "write only"),
            (Postgres, "db/a/b", "write only"),
        ] {
            let error = check(brand, text).expect_err(text);
            assert!(error.contains(expected), "{text}: {error}");
            assert!(!error.contains("hunter2"), "{text}: {error}");
        }
    }

    #[test]
    fn a_copied_line_is_taken_apart() {
        let found = take_apart(
            Postgres,
            "postgresql://sari:a%40b:c@db.example.com/shop?sslmode=require",
        );
        let expected = Parts {
            address: "db.example.com:5432".to_owned(),
            database: Some("shop".to_owned()),
            user: Some("sari".to_owned()),
            password: Some(Password::new("a@b:c")),
            has_rest: true,
        };
        assert_eq!(found, Ok(expected));
        let found = take_apart(ClickHouse, "https://sari@db.example.com:8443/play");
        let expected = Parts {
            address: "https://db.example.com:8443".to_owned(),
            database: None,
            user: Some("sari".to_owned()),
            password: None,
            has_rest: true,
        };
        assert_eq!(found, Ok(expected));
    }

    #[test]
    fn the_server_is_shown_alone() {
        for (address, expected) in [
            ("https://db.example.com:8443", "db.example.com"),
            ("db.example.com:5432", "db.example.com"),
            ("[::1]:5432", "[::1]"),
        ] {
            assert_eq!(host(address), expected);
        }
    }
}
