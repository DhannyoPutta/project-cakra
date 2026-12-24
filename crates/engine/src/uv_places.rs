//! Where the packages of a project may come from: an encrypted address, this computer
//! itself, or a folder inside the project. The user never agreed to anything else.

use std::collections::BTreeMap;
use std::fs;
use std::path::{Component, Path, PathBuf};

use toml_edit::Value;

use crate::approval::visible;

const FILE: &str = "file://";

/// Where packages come from if nobody says otherwise.
const USUAL: [&str; 2] = ["https://pypi.org", "https://files.pythonhosted.org"];

/// Decides about the places that one project names.
pub(crate) struct Places {
    project: PathBuf,
    /// What it said about folders before. A lock names the same one for each package.
    known: BTreeMap<String, Option<String>>,
}

impl Places {
    pub fn new(project: &Path) -> Result<Self, String> {
        let project = std::path::absolute(project).map_err(|error| error.to_string())?;
        Ok(Self {
            project,
            known: BTreeMap::new(),
        })
    }

    /// Looks at an index or a folder with packages, and completes its path, because uv
    /// works in another folder. `file` is where this stands, for the message.
    pub fn settle(&mut self, place: &mut Value, file: &str) -> Result<(), String> {
        let text = place.as_str().unwrap_or_default().to_owned();
        if let Some(complete) = self.index(&text, file)? {
            *place = complete.into();
        }
        Ok(())
    }

    fn index(&mut self, place: &str, file: &str) -> Result<Option<String>, String> {
        if let Some(known) = self.known.get(place) {
            return Ok(known.clone());
        }
        let answer = self.look_at_index(place, file)?;
        self.known.insert(place.to_owned(), answer.clone());
        Ok(answer)
    }

    fn look_at_index(&self, place: &str, file: &str) -> Result<Option<String>, String> {
        if is_server(place, file)? {
            return Ok(None);
        }
        let folder = self.inside(&self.project, place).filter(|it| it.is_dir());
        let folder = folder.ok_or_else(|| elsewhere(place, file))?;
        // uv follows these, and takes what it finds there for the content of the folder.
        if let Some(link) = self.link_out(&folder, 2) {
            let link = link.strip_prefix(&self.project).unwrap_or(&link);
            return Err(elsewhere(&link.to_string_lossy(), file));
        }
        if place.starts_with(FILE) || Path::new(place).is_absolute() {
            return Ok(None);
        }
        let complete = folder
            .to_str()
            .ok_or("the path of this project is not valid text")?;
        Ok(Some(match cfg!(windows) {
            true => complete.replace('\\', "/"),
            false => complete.to_owned(),
        }))
    }

    /// Looks at one package. If it is a path, that starts in the folder `index`.
    pub fn package(&self, index: &str, place: &str, file: &str) -> Result<(), String> {
        let is_fine = is_server(place, file)? || self.package_file(index, place).is_some();
        is_fine.then_some(()).ok_or_else(|| elsewhere(place, file))
    }

    /// The file of a package that lies in a folder of the project.
    pub fn package_file(&self, index: &str, place: &str) -> Option<PathBuf> {
        self.inside(&self.inside(&self.project, index)?, place)
    }

    /// The complete path of something that is inside the project, by its name and in
    /// truth. `None` for anything else, also if there is nothing.
    fn inside(&self, folder: &Path, place: &str) -> Option<PathBuf> {
        let decoded = match place.strip_prefix(FILE) {
            // uv sees the start of something else there.
            Some(path) if path.contains(['?', '#']) => return None,
            Some(path) => Some(decoded(path)?),
            None => None,
        };
        let path = decoded.as_deref().unwrap_or(place);
        // Windows logs in at a server that is named like this, just to look. So this has
        // to come before any look, and on every system, because a project moves around.
        let is_slash = |c| ['/', '\\'].contains(&c);
        let mut start = path.chars();
        if start.next().is_some_and(is_slash) && start.next().is_some_and(is_slash) {
            return None;
        }
        let has_drive = cfg!(windows) && Path::new(path).is_absolute();
        let rest = if has_drive { path.get(2..)? } else { path };
        let is_odd = |c: char| c.is_control() || c == '#' || (c == '\\' && !cfg!(windows));
        // What uv would read as the start of an address. No path that starts with `/` is.
        let has_scheme = !path.starts_with('/') && rest.contains(':');
        if has_scheme || path.contains(is_odd) {
            return None;
        }
        let path = Path::new(path);
        // After a link, uv goes back to another folder than the system does.
        if path.components().any(|part| part == Component::ParentDir) {
            return None;
        }
        // Without the `.` that people write in front.
        let full: PathBuf = folder.join(path).components().collect();
        let real = full.canonicalize().ok()?;
        self.has(&real).then_some(full)
    }

    /// Whether this path without links is in the project.
    fn has(&self, real: &Path) -> bool {
        let project = self.project.canonicalize();
        project.is_ok_and(|project| real.starts_with(project))
    }

    /// The first link in a folder that leads out of the project. An index has a folder
    /// for each package, and nothing is looked for below.
    fn link_out(&self, folder: &Path, depth: usize) -> Option<PathBuf> {
        let entries = fs::read_dir(folder).ok()?;
        entries.flatten().find_map(|entry| {
            let (path, kind) = (entry.path(), entry.file_type().ok()?);
            if kind.is_symlink() {
                let real = path.canonicalize().ok()?;
                return (!self.has(&real)).then_some(path);
            }
            match kind.is_dir() && depth > 1 {
                true => self.link_out(&path, depth - 1),
                false => None,
            }
        })
    }
}

/// The path in an address of a file, without the `%` in it. `None` if it names a server.
fn decoded(path: &str) -> Option<String> {
    let mut bytes = Vec::new();
    let mut rest = path.bytes();
    while let Some(byte) = rest.next() {
        let digit = |byte: Option<u8>| char::from(byte?).to_digit(16);
        bytes.push(match byte {
            b'%' => u8::try_from(digit(rest.next())? * 16 + digit(rest.next())?).ok()?,
            byte => byte,
        });
    }
    let path = String::from_utf8(bytes).ok()?;
    let start = path.strip_prefix('/')?;
    // As in `file:///C:/folder`.
    Some(match cfg!(windows) {
        true => start.to_owned(),
        false => path,
    })
}

/// Whether this is the address of a server that uv may ask. A server gets the password
/// that the user has for it, so nobody may listen on the way.
fn is_server(place: &str, file: &str) -> Result<bool, String> {
    if is_open(place) {
        return Err(format!(
            "`{}` in `{file}` is not encrypted, so others could read your password for it, or change what arrives: use `https://`",
            visible(&without_user(place))
        ));
    }
    Ok(place.starts_with("https://") || place.starts_with("http://"))
}

fn elsewhere(place: &str, file: &str) -> String {
    format!(
        "`{}` in `{file}` is not in this project, and packages can come only from there or from an `https://` address: put them in a folder of the project, and write its path from there, such as `wheels`",
        visible(&without_user(place))
    )
}

/// Whether this is a way over the network that others can listen to.
pub(crate) fn is_open(address: &str) -> bool {
    // As lenient as the programs that read it later.
    let is_seen = |c: &char| !c.is_whitespace() && !c.is_control();
    let plain: String = address.chars().filter(is_seen).collect();
    let is_http = |plain: &str| plain.to_ascii_lowercase().starts_with("http:");
    is_http(&plain) && !address.strip_prefix("http://").is_some_and(is_here)
}

/// Whether an address without its beginning leads to this computer.
fn is_here(rest: &str) -> bool {
    let end = rest.find(['/', '\\', '?', '#']).unwrap_or(rest.len());
    let server = &rest[..end];
    let server = server.rsplit_once('@').map_or(server, |(_, server)| server);
    let is_port = |port: &str| port.bytes().all(|byte| byte.is_ascii_digit());
    ["localhost", "127.0.0.1", "[::1]"].iter().any(|here| {
        let port = server.strip_prefix(here);
        port.is_some_and(|port| port.is_empty() || port.strip_prefix(':').is_some_and(is_port))
    })
}

/// The server that an address names, with how it is asked, or nothing if it names none, or
/// one of those that packages come from if nobody says otherwise.
pub(crate) fn unusual_server(address: &str) -> Option<String> {
    let is_address = ["https://", "http://"].iter();
    if !is_address
        .into_iter()
        .any(|start| address.starts_with(start))
    {
        return None;
    }
    let (kind, rest) = address.split_once("://")?;
    // Programs that read it later skip more of these.
    let rest = rest.trim_start_matches(['/', '\\']);
    let server = &rest[..rest.find(['/', '\\', '?', '#']).unwrap_or(rest.len())];
    let server = without_user(&format!("{kind}://{server}")).to_lowercase();
    (!USUAL.contains(&&server[..])).then_some(server)
}

/// The address without the user and password in it.
pub(crate) fn without_user(address: &str) -> String {
    let start = address.find("://").map_or(0, |at| at + 3);
    let rest = &address[start..];
    let end = rest.find(['/', '\\', '?', '#']).unwrap_or(rest.len());
    let server = rest[..end].rfind('@').map_or(0, |at| at + 1);
    format!("{}{}", &address[..start], &rest[server..])
}

/// What a package needs, such as `thing @ https://a:b@host/x?key=c`, for an error: without
/// the login, and without what is behind `?`, which can be one too.
pub(crate) fn without_secrets(package: &str) -> String {
    let package = match package.split_once('@') {
        Some((name, from)) if !name.contains("://") => format!("{name}@{}", without_user(from)),
        _ => without_user(package),
    };
    let end = package.find('?').unwrap_or(package.len());
    visible(&package[..end])
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_this_computer_may_be_asked_without_encryption() {
        for address in [
            "https://pypi.org/simple",
            "http://localhost/simple",
            "http://127.0.0.1:8080",
            "http://[::1]:80/simple",
            "http://sari:decoy@127.0.0.1:8080/simple",
            "wheels",
            "httpd/wheels",
        ] {
            assert!(!is_open(address), "{address}");
        }
        for address in [
            "http://pypi.example/simple",
            "HTTP://pypi.example",
            " http://pypi.example",
            "ht\ntp://pypi.example",
            "http:pypi.example",
            "http:/pypi.example",
            "http:\\\\pypi.example",
            "http://127.0.0.1@pypi.example",
            "http://127.0.0.1:80@pypi.example",
            "http://pypi.example\\@127.0.0.1",
            "http://pypi.example#@127.0.0.1",
            "http://127.0.0.1.pypi.example",
            "http://localhost.pypi.example",
            "http://192.168.0.1",
        ] {
            assert!(is_open(address), "{address}");
        }
        assert_eq!(without_user("http://a:b@c.d/e@f"), "http://c.d/e@f");
    }

    #[test]
    fn a_server_is_named_without_what_nobody_should_see() {
        for (address, expected) in [
            (
                "https://a:b@C.example:8443/x?y",
                Some("https://c.example:8443"),
            ),
            ("http://127.0.0.1:1/x@y", Some("http://127.0.0.1:1")),
            ("https:///c.example/x", Some("https://c.example")),
            ("https://pypi.org\\@c.example", None),
            ("https://pypi.org@c.example", Some("https://c.example")),
            (
                "https://pypi.org.c.example",
                Some("https://pypi.org.c.example"),
            ),
            ("https://pypi.org/simple", None),
            ("https://files.pythonhosted.org/a", None),
            ("wheels", None),
        ] {
            assert_eq!(unusual_server(address).as_deref(), expected, "{address}");
        }
    }

    #[test]
    fn a_folder_has_to_be_in_the_project() {
        let place = tempfile::tempdir().expect("folder");
        let project = place.path().join("a b");
        fs::create_dir_all(project.join("wheels/thing")).expect("create");
        fs::create_dir_all(place.path().join("other")).expect("create");
        fs::write(project.join("wheels/thing/x.whl"), "").expect("write");
        fs::write(place.path().join("other/x.whl"), "").expect("write");
        let mut places = Places::new(&project).expect("a folder");
        let complete = |path: &str| {
            project
                .join(path)
                .to_str()
                .expect("text")
                .replace('\\', "/")
        };
        let slash = if cfg!(windows) { "/" } else { "" };
        let address = format!("file://{slash}{}", complete("wheels").replace(' ', "%20"));

        let made = |path: &str| Ok(Some(complete(path)));
        for (index, expected) in [
            ("wheels", made("wheels")),
            ("./wheels/", made("wheels")),
            ("wheels/thing", made("wheels/thing")),
            (&complete("wheels"), Ok(None)),
            (&address, Ok(None)),
            ("https://pypi.org/simple", Ok(None)),
            ("http://localhost:80/simple", Ok(None)),
        ] {
            assert_eq!(places.index(index, "x"), expected, "{index}");
        }
        let outside = place.path().join("other");
        let outside = outside.to_str().expect("text");
        for index in [
            outside,
            &format!("file://{slash}{outside}"),
            &format!("{address}/../../other"),
            &format!("{address}/%2e%2e/%2E%2E/other"),
            &format!("{address}#x"),
            &format!("{address}?x"),
            &address.replace("file:///", "file://localhost/"),
            &address.replace("file:///", "file:/"),
            &address.replace("file:///", "file:////"),
            &address.replace("file:", "FILE:"),
            &format!(" {address}"),
            "../other",
            "wheels/../wheels",
            "missing",
            "wheels/thing/x.whl",
            "wheels#x",
            "\\\\evil.example\\share",
            "//evil.example/share",
            "\\/evil.example/share",
            "/\\evil.example/share",
            "file://evil.example/share",
            "file:evil.example/share",
            "file:\\\\evil.example\\share",
            "ssh://evil.example/share",
            "HTTPS://evil.example",
            " https://evil.example",
        ] {
            let problem = places.index(index, "uv.lock").expect_err(index);
            assert!(
                problem.contains("in `uv.lock` is not in this project"),
                "{problem}"
            );
        }

        let web = "https://pypi.org/simple";
        for (index, package) in [
            ("wheels", "thing/x.whl"),
            (&complete("wheels"), "thing/x.whl"),
            ("wheels", &format!("{address}/thing/x.whl")),
            (web, "https://files.example/x.whl"),
        ] {
            assert_eq!(places.package(index, package, "x"), Ok(()), "{package}");
        }
        for (index, package) in [
            ("wheels", "../../other/x.whl"),
            ("wheels", &format!("{outside}/x.whl")),
            ("wheels", "missing.whl"),
            (web, &format!("file://{slash}{outside}/x.whl")),
            (web, "file://evil.example/x.whl"),
            (web, "ftp://evil.example/x.whl"),
        ] {
            assert!(places.package(index, package, "x").is_err(), "{package}");
        }
    }

    #[cfg(unix)]
    #[test]
    fn no_link_leads_out_of_the_project() {
        use std::os::unix::fs::symlink;
        let place = tempfile::tempdir().expect("folder");
        let project = place.path().join("project");
        let other = place.path().join("other");
        fs::create_dir_all(project.join("real")).expect("create");
        fs::create_dir_all(other.join("deep")).expect("create");
        fs::write(other.join("x.whl"), "").expect("write");
        symlink("real", project.join("inside")).expect("link");
        symlink(&other, project.join("outside")).expect("link");
        for (folder, link, to) in [
            ("one", "x.whl", other.join("x.whl")),
            ("two", "thing/x.whl", other.join("x.whl")),
            ("three", "thing", other.join("deep")),
        ] {
            let link = project.join(folder).join(link);
            fs::create_dir_all(link.parent().expect("parent")).expect("create");
            symlink(to, link).expect("link");
        }
        let mut places = Places::new(&project).expect("a folder");
        assert!(places.index("inside", "x").is_ok());
        for index in ["outside", "outside/deep", "one", "two", "three"] {
            assert!(places.index(index, "x").is_err(), "{index}");
        }
    }
}
