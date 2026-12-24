//! The user's own list of databases.

use std::fs::{self, File};
use std::io::{self, Read, Write};
use std::ops::Range;
use std::path::{Path, PathBuf};

use toml_edit::{Document, DocumentMut, InlineTable, Item, Table, TableLike, Value, value};

use super::limits::{size, size_in_words, time, time_in_words};
use super::{Brand, Limits, Login, Password, address};
use crate::moved;
use crate::problem::line_at;

/// The file `connections.toml` in the user's own folder.
pub struct Logins {
    file: PathBuf,
}

/// Why there is no login.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Missing {
    /// Nobody set it up on this computer.
    NotSetUp,
    /// This environment variable has the password, and it is not there.
    NoVariable(String),
    /// The file cannot be read, or has a mistake.
    Broken(String),
}

const SETTINGS: [&str; 7] = [
    "type",
    "address",
    "database",
    "user",
    "password",
    "password_env",
    "limits",
];

/// The bytes of the file that something is in, if known.
type Place = Option<Range<usize>>;

/// A mistake in the file, and where it is. It never contains what the user
/// wrote there, because that could be a password in the wrong place.
type Mistake = (Place, String);

impl Logins {
    /// `home` is a folder that belongs to the user.
    pub fn new(home: &Path) -> Self {
        Self {
            file: home.join("connections.toml"),
        }
    }

    pub fn file(&self) -> &Path {
        &self.file
    }

    pub fn get(&self, name: &str) -> Result<Login, Missing> {
        self.get_with(name, |variable| std::env::var_os(variable))
    }

    /// `variable` looks up an environment variable.
    fn get_with(
        &self,
        name: &str,
        variable: impl Fn(&str) -> Option<std::ffi::OsString>,
    ) -> Result<Login, Missing> {
        let shown = self.file.display();
        let unreadable =
            |error: io::Error| Missing::Broken(format!("could not read {shown}: {error}"));
        let mut file = match File::open(&self.file) {
            Ok(file) => file,
            Err(error) if error.kind() == io::ErrorKind::NotFound => return Err(Missing::NotSetUp),
            Err(error) => return Err(unreadable(error)),
        };
        let mut text = String::new();
        file.read_to_string(&mut text).map_err(unreadable)?;
        let broken = |(place, message): Mistake| {
            let line = place.map(|place| format!(":{}", line_at(&text, place.start)));
            Missing::Broken(format!("{shown}{}: {message}", line.unwrap_or_default()))
        };
        let document = Document::parse(&text[..])
            .map_err(|error| broken((error.span(), error.message().trim().to_owned())))?;
        let Some((key, item)) = document.as_table().get_key_value(name) else {
            return Err(Missing::NotSetUp);
        };
        let entry = item
            .as_table_like()
            .ok_or_else(|| broken((key.span(), format!("`{name}` has to be a table"))))?;
        let place = key.span();
        let (login, secret) = read(name, entry, place.clone()).map_err(broken)?;
        let password = match secret {
            Secret::Here(password) => {
                if others_can_read(&file).map_err(unreadable)? {
                    return Err(Missing::Broken(format!(
                        "others on this computer can read {shown}, and it has a password in it. Only you should be able to: chmod 600 '{shown}'"
                    )));
                }
                password
            }
            Secret::Variable(name) => match variable(&name) {
                Some(text) if !text.is_empty() => text.into_string().map_err(|_| {
                    broken((place, format!("what is in `{name}` is not valid text")))
                })?,
                // It could be a password in the wrong place, so nobody may see it.
                _ if name.contains(|c: char| c.is_ascii_lowercase()) => {
                    let message = "names an environment variable that is not set";
                    return Err(broken((place, format!("`password_env` {message}"))));
                }
                _ => return Err(Missing::NoVariable(name)),
            },
        };
        Ok(Login {
            password: Password::new(password),
            ..login
        })
    }

    /// Adds or replaces one, and leaves the others as they are. A password that
    /// comes from an environment variable stays there, if it is still the same.
    pub fn set(&self, name: &str, login: &Login) -> io::Result<()> {
        self.set_with(name, login, |variable| std::env::var_os(variable))
    }

    fn set_with(
        &self,
        name: &str,
        login: &Login,
        variable: impl Fn(&str) -> Option<std::ffi::OsString>,
    ) -> io::Result<()> {
        let folder = self.file.parent().ok_or(io::ErrorKind::NotFound)?;
        create_private(folder)?;
        // Another program could read the file now too, and then write it without
        // this change. The lock ends with this function.
        let lock = File::options()
            .create(true)
            .truncate(false)
            .write(true)
            .open(self.file.with_extension("lock"))?;
        match lock.lock() {
            // Some network folders have no locks. Better without than not at all.
            Err(error) if error.kind() == io::ErrorKind::Unsupported => {}
            locked => locked?,
        }
        let mut document = self.document()?;
        let item = document
            .as_table_mut()
            .entry(name)
            .or_insert_with(|| Item::Table(Table::new()));
        let entry = item.as_table_like_mut().ok_or_else(|| {
            io::Error::other(format!(
                "`{name}` in {} has to be a table",
                self.file.display()
            ))
        })?;
        let stays = entry
            .get("password_env")
            .and_then(Item::as_str)
            .and_then(variable)
            .is_some_and(|text| text == login.password.reveal());
        write(entry, login, stays);
        self.replace(folder, &document.to_string())
    }

    /// Finds out early whether `set` could work, before the user types a lot.
    pub fn check_can_set(&self) -> io::Result<()> {
        self.document().map(|_| ())
    }

    fn document(&self) -> io::Result<DocumentMut> {
        let shown = self.file.display();
        match fs::symlink_metadata(&self.file) {
            // The other place can be shared, such as a folder with settings that
            // is kept in git. A password must not land there by surprise.
            Ok(found) if found.is_symlink() => {
                return Err(io::Error::other(format!(
                    "{shown} is a link to another place, and Cakrawala does not write passwords through a link. Change the file there yourself, or put a normal file in place of the link"
                )));
            }
            Ok(_) => {}
            Err(error) if error.kind() == io::ErrorKind::NotFound => {
                return Ok(DocumentMut::new());
            }
            Err(error) => return Err(error),
        }
        let text = fs::read_to_string(&self.file)?;
        text.parse().map_err(|error: toml_edit::TomlError| {
            let line = error.span().map_or(1, |span| line_at(&text, span.start));
            let message = error.message().trim();
            io::Error::other(format!("{shown}:{line}: {message}"))
        })
    }

    /// Whoever reads the file at the same time gets the old one or the new one,
    /// and never a half.
    fn replace(&self, folder: &Path, text: &str) -> io::Result<()> {
        let mut builder = tempfile::Builder::new();
        builder.prefix("connections-");
        // From the start, because later would be too late. On Windows the file
        // follows the rules of the folder, and only the user gets into that.
        #[cfg(unix)]
        builder.permissions(std::os::unix::fs::PermissionsExt::from_mode(0o600));
        let mut draft = builder.tempfile_in(folder)?;
        // Some disks, such as those of Windows inside WSL, ignore that.
        if others_can_read(draft.as_file())? {
            return Err(io::Error::other(format!(
                "others can read everything on the disk of {}, so a password is not safe there. Set CAKRAWALA_HOME to a folder on another disk",
                folder.display()
            )));
        }
        draft.write_all(text.as_bytes())?;
        draft.as_file().sync_all()?;
        moved::put_at_once(draft.into_temp_path(), &self.file)
    }
}

/// Where the password comes from.
enum Secret {
    Here(String),
    Variable(String),
}

/// Reads one entry. The password in the login is still empty.
fn read(name: &str, entry: &dyn TableLike, place: Place) -> Result<(Login, Secret), Mistake> {
    for (key, _) in entry.iter() {
        if !SETTINGS.contains(&key) {
            let place = entry.get_key_value(key).and_then(|(key, _)| key.span());
            return Err((
                place,
                format!(
                    "`{name}` can only have the settings {}",
                    SETTINGS.map(|setting| format!("`{setting}`")).join(", ")
                ),
            ));
        }
    }
    let text = |setting: &str| -> Result<Option<(&str, Place)>, Mistake> {
        let Some(item) = entry.get(setting) else {
            return Ok(None);
        };
        let wrong = |what: &str| (item.span(), format!("`{setting}` of `{name}` {what}"));
        let text = item
            .as_str()
            .ok_or_else(|| wrong("has to be text in quotes"))?;
        if text.contains(char::is_control) {
            return Err(wrong("has a character in it that cannot be seen"));
        }
        Ok(Some((text, item.span())))
    };
    let needed = |setting: &str| {
        let found = text(setting)?.filter(|(text, _)| !text.trim().is_empty());
        found.ok_or_else(|| (place.clone(), format!("`{name}` needs `{setting}`")))
    };

    let (word, at) = needed("type")?;
    let brand = Brand::from_word(word).ok_or_else(|| {
        let words = Brand::ALL.map(|brand| format!("`\"{}\"`", brand.word()));
        (
            at,
            format!("`type` of `{name}` has to be {}", words.join(" or ")),
        )
    })?;
    let (written, at) = needed("address")?;
    let address = address::check(brand, written)
        .map_err(|message| (at, format!("`address` of `{name}`: {message}")))?;
    let secret = match (text("password")?, text("password_env")?) {
        (Some((password, _)), None) => Secret::Here(password.to_owned()),
        (None, Some((variable, _))) if is_variable(variable) => {
            Secret::Variable(variable.to_owned())
        }
        (None, Some((_, at))) => {
            return Err((
                at,
                format!(
                    "`password_env` of `{name}` has to be the name of an environment variable, such as `SHOP_PASSWORD`, and not the password itself"
                ),
            ));
        }
        (Some(_), Some((_, at))) => {
            return Err((
                at,
                format!("`{name}` can have `password` or `password_env`, but not both"),
            ));
        }
        (None, None) => {
            return Err((
                place,
                format!(
                    "`{name}` needs `password` or `password_env`; for a user without a password, write `password = \"\"`"
                ),
            ));
        }
    };
    let login = Login {
        brand,
        address,
        database: needed("database")?.0.to_owned(),
        user: needed("user")?.0.to_owned(),
        password: Password::new(""),
        limits: read_limits(name, brand, entry.get("limits"))?,
    };
    Ok((login, secret))
}

fn read_limits(name: &str, brand: Brand, item: Option<&Item>) -> Result<Limits, Mistake> {
    let mut limits = Limits::default();
    let Some(item) = item else {
        return Ok(limits);
    };
    let example = "{ time = \"10 minutes\", read = \"100 GB\", result = \"10 GB\" }";
    let table = item.as_table_like().ok_or_else(|| {
        let message = format!("`limits` of `{name}` has to look like `{example}`");
        (item.span(), message)
    })?;
    for (key, item) in table.iter() {
        let wrong = |message: &str| {
            (
                item.span(),
                format!("the limit `{key}` of `{name}` {message}"),
            )
        };
        let text = item
            .as_str()
            .ok_or_else(|| wrong("has to be text in quotes"))?;
        match key {
            "time" => limits.time = time(text).map_err(|error| wrong(&error))?,
            // It would look like a protection that is not there.
            "read" if !brand.can_limit_reading() => {
                return Err(wrong(&format!(
                    "cannot be there, because {brand} cannot limit how much it reads"
                )));
            }
            "read" => limits.read = size(text).map_err(|error| wrong(&error))?,
            "result" => limits.result = size(text).map_err(|error| wrong(&error))?,
            _ => {
                let place = table.get_key_value(key).and_then(|(key, _)| key.span());
                let message = format!("`limits` of `{name}` has to look like `{example}`");
                return Err((place, message));
            }
        }
    }
    Ok(limits)
}

/// Fills in one entry, and leaves alone what says the same already.
fn write(entry: &mut dyn TableLike, login: &Login, keep_variable: bool) {
    put(entry, "type", login.brand.word());
    put(entry, "address", &login.address);
    put(entry, "database", &login.database);
    put(entry, "user", &login.user);
    if keep_variable {
        entry.remove("password");
    } else {
        entry.remove("password_env");
        put(entry, "password", login.password.reveal());
    }
    if entry
        .get("limits")
        .is_none_or(|limits| !limits.is_table_like())
    {
        entry.insert("limits", value(InlineTable::new()));
    }
    let limits = entry.get_mut("limits").and_then(Item::as_table_like_mut);
    let Some(limits) = limits else { return };
    let Limits {
        time: longest,
        read,
        result,
    } = login.limits;
    put_unless(limits, "time", &time_in_words(longest), |old| {
        time(old) == Ok(longest)
    });
    if login.brand.can_limit_reading() {
        put_unless(limits, "read", &size_in_words(read), |old| {
            size(old) == Ok(read)
        });
    } else {
        limits.remove("read");
    }
    put_unless(limits, "result", &size_in_words(result), |old| {
        size(old) == Ok(result)
    });
}

fn put(table: &mut dyn TableLike, key: &str, text: &str) {
    put_unless(table, key, text, |old| old == text);
}

/// Sets a value, but keeps the user's comment next to it.
fn put_unless(table: &mut dyn TableLike, key: &str, text: &str, is_same: impl Fn(&str) -> bool) {
    let mut new = Value::from(text);
    if let Some(old) = table.get(key).and_then(Item::as_value) {
        if old.as_str().is_some_and(is_same) {
            return;
        }
        *new.decor_mut() = old.decor().clone();
    }
    match table.get_mut(key) {
        Some(item) => *item = Item::Value(new),
        None => {
            table.insert(key, Item::Value(new));
        }
    }
}

/// Anything else could be a password in the wrong place.
fn is_variable(name: &str) -> bool {
    !name.starts_with(|c: char| c.is_ascii_digit())
        && !name.is_empty()
        && name.bytes().all(|b| b.is_ascii_alphanumeric() || b == b'_')
}

#[cfg(unix)]
fn others_can_read(file: &File) -> io::Result<bool> {
    let mode = std::os::unix::fs::PermissionsExt::mode(&file.metadata()?.permissions());
    Ok(mode & 0o077 != 0)
}

/// Rust cannot tell on Windows. The user's own folder is private there.
#[cfg(not(unix))]
fn others_can_read(_: &File) -> io::Result<bool> {
    Ok(false)
}

/// Folders that are there already stay as they are.
fn create_private(folder: &Path) -> io::Result<()> {
    let mut builder = fs::DirBuilder::new();
    builder.recursive(true);
    #[cfg(unix)]
    std::os::unix::fs::DirBuilderExt::mode(&mut builder, 0o700);
    builder.create(folder)
}

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::*;

    const SHOP: &str = r#"# My databases.
[shop]
type = "clickhouse" # the fast one
address = "https://db.example.com:8443"
database = "shop"
user = "sari"
password = "hunter2"  # changes in May
limits = { time = "60 minutes", read = "2 TB" }

[stock]
type = "postgres"
address = "stock.example.com"
database = "stock"
user = "sari"
password_env = "STOCK_PASSWORD"
"#;

    fn logins(text: &str) -> (tempfile::TempDir, Logins) {
        let home = tempfile::tempdir().expect("folder");
        let logins = Logins::new(home.path());
        fs::write(&logins.file, text).expect("write");
        make_private(&logins.file);
        (home, logins)
    }

    fn make_private(_file: &Path) {
        #[cfg(unix)]
        fs::set_permissions(_file, std::os::unix::fs::PermissionsExt::from_mode(0o600))
            .expect("private");
    }

    fn shop() -> Login {
        Login {
            brand: Brand::ClickHouse,
            address: "https://db.example.com:8443".to_owned(),
            database: "shop".to_owned(),
            user: "sari".to_owned(),
            password: Password::new("hunter2"),
            limits: Limits {
                time: Duration::from_secs(3600),
                read: 2_000_000_000_000,
                ..Limits::default()
            },
        }
    }

    fn broken(logins: &Logins, name: &str) -> String {
        match logins.get_with(name, |_| None) {
            Err(Missing::Broken(message)) => message,
            other => panic!("{other:?}"),
        }
    }

    #[test]
    fn a_login_is_read_from_the_file() {
        let (_home, logins) = logins(SHOP);
        assert_eq!(logins.get("shop").expect("a login"), shop());
        let stock = logins.get_with("stock", |name| {
            (name == "STOCK_PASSWORD").then(|| "secret".into())
        });
        let stock = stock.expect("a login");
        assert_eq!(stock.address, "stock.example.com:5432");
        assert_eq!(stock.password, Password::new("secret"));
        assert_eq!(stock.limits, Limits::default());
    }

    #[test]
    fn a_missing_login_says_why() {
        let home = tempfile::tempdir().expect("folder");
        let none = Logins::new(home.path()).get("shop");
        assert!(matches!(none, Err(Missing::NotSetUp)), "{none:?}");
        let (_home, logins) = logins(SHOP);
        let other = logins.get("other");
        assert!(matches!(other, Err(Missing::NotSetUp)), "{other:?}");
        for value in [None, Some("".into())] {
            let stock = logins.get_with("stock", |_| value.clone());
            assert!(
                matches!(&stock, Err(Missing::NoVariable(name)) if name == "STOCK_PASSWORD"),
                "{stock:?}"
            );
        }
    }

    #[test]
    fn a_mistake_has_a_line_and_never_shows_a_password() {
        for (from, to, line, expected) in [
            ("\"clickhouse\"", "\"mysql\"", 3, "`\"clickhouse\"` or"),
            ("https://db", "http://db", 4, "not encrypted"),
            ("https://db", "https://sari:hunter2@db", 4, "own places"),
            ("database = \"shop\"", "", 2, "needs `database`"),
            ("\"sari\"", "\" \"", 2, "needs `user`"),
            ("\"sari\"", "7", 6, "text in quotes"),
            ("\"hunter2\"", "\"hunter2\\n\"", 7, "cannot be seen"),
            ("\"hunter2\"", "[\"hunter2\"]", 7, "text in quotes"),
            ("password =", "pasword =", 7, "only have the settings"),
            ("password = \"hunter2\"", "", 2, "`password = \"\"`"),
            ("password =", "password_env = \"A\"\npassword =", 7, "both"),
            ("password = ", "password_env = \"my-\" # ", 7, "the name of"),
            ("password =", "password_env =", 2, "that is not set"),
            (
                "60 minutes",
                "60 minuts",
                8,
                "limit `time` of `shop` must be a whole",
            ),
            ("2 TB", "0 TB", 8, "limit `read` of `shop` must be more"),
            ("\"2 TB\"", "2", 8, "in quotes"),
            ("read =", "reads =", 8, "has to look like"),
            // Not even TOML.
            ("\"hunter2\"", "hunter2", 7, ""),
            ("\"hunter2\"", "\"hunter2", 7, ""),
            ("\"hunter2\"", "2026-hunter2", 7, ""),
            ("\"hunter2\"", "\"\\hunter2\"", 7, ""),
            ("password = \"hunter2\"", "hunter2", 7, ""),
            ("password = \"hunter2\"", "hunter2 = 1\nhunter2 = 1", 8, ""),
        ] {
            let text = SHOP.replacen(from, to, 1);
            assert_ne!(text, SHOP, "{from}");
            let (_home, logins) = logins(&text);
            let message = broken(&logins, "shop");
            let place = format!("connections.toml:{line}: ");
            assert!(message.contains(&place), "{to}: {message}");
            assert!(message.contains(expected), "{to}: {message}");
            assert!(!message.contains("hunter2"), "{to}: {message}");
            // The others still work, unless nothing can be read.
            if !expected.is_empty() {
                let stock = logins.get_with("stock", |_| Some("x".into()));
                assert!(stock.is_ok(), "{to}: {stock:?}");
            }
        }
    }

    #[test]
    fn postgres_has_no_limit_for_reading() {
        let limits = "password_env = \"STOCK_PASSWORD\"\nlimits = { read = \"1 GB\" }";
        let text = SHOP.replace("password_env = \"STOCK_PASSWORD\"", limits);
        let (_home, logins) = logins(&text);
        let message = broken(&logins, "stock");
        assert!(message.contains("PostgreSQL cannot limit"), "{message}");
    }

    #[test]
    fn a_login_is_saved_while_somebody_reads_the_others() {
        let (_home, logins) = logins("");
        let _open = File::open(&logins.file).expect("open");
        logins.set("shop", &shop()).expect("saved");
        assert!(
            fs::read_to_string(&logins.file)
                .expect("read")
                .contains("sari")
        );
    }

    #[test]
    fn a_new_login_changes_nothing_else() {
        let (_home, logins) = logins(SHOP);
        logins.set("shop", &shop()).expect("saved");
        let text = || fs::read_to_string(&logins.file).expect("read");
        // Only what the user left out is added.
        let expected = SHOP.replace("\"2 TB\" }", "\"2 TB\" , result = \"10 GB\" }");
        assert_eq!(text(), expected);

        let new = Login {
            password: Password::new("a\"b\\c'\u{e9}"),
            user: "ali".to_owned(),
            ..shop()
        };
        logins.set("shop", &new).expect("saved");
        assert_eq!(logins.get("shop").expect("a login"), new);
        for kept in [
            "# My databases.",
            "# the fast one",
            "  # changes in May",
            "[stock]",
        ] {
            assert!(text().contains(kept), "{kept}: {}", text());
        }
        assert!(!text().contains("hunter2"));
    }

    #[test]
    fn a_first_login_makes_the_folder_and_a_readable_file() {
        let home = tempfile::tempdir().expect("folder");
        let logins = Logins::new(&home.path().join("own/cakrawala"));
        logins.set("shop", &shop()).expect("saved");
        assert_eq!(logins.get("shop").expect("a login"), shop());
        let other = Login {
            brand: Brand::Postgres,
            address: "db:5432".to_owned(),
            limits: Limits::default(),
            ..shop()
        };
        logins.set("other", &other).expect("saved");
        assert_eq!(logins.get("other").expect("a login"), other);
        assert_eq!(
            fs::read_to_string(&logins.file).expect("read"),
            "[shop]\n\
             type = \"clickhouse\"\n\
             address = \"https://db.example.com:8443\"\n\
             database = \"shop\"\n\
             user = \"sari\"\n\
             password = \"hunter2\"\n\
             limits = { time = \"1 hour\", read = \"2 TB\", result = \"10 GB\" }\n\
             \n\
             [other]\n\
             type = \"postgres\"\n\
             address = \"db:5432\"\n\
             database = \"shop\"\n\
             user = \"sari\"\n\
             password = \"hunter2\"\n\
             limits = { time = \"10 minutes\", result = \"10 GB\" }\n"
        );
    }

    #[test]
    fn a_password_from_a_variable_does_not_land_in_the_file() {
        let (_home, logins) = logins(SHOP);
        let variable = |_: &str| Some("from outside".into());
        let mut login = logins.get_with("stock", variable).expect("a login");
        login.limits.time = Duration::from_secs(60);
        logins.set_with("stock", &login, variable).expect("saved");
        let text = fs::read_to_string(&logins.file).expect("read");
        assert!(text.contains("password_env = \"STOCK_PASSWORD\""), "{text}");
        assert!(!text.contains("from outside"), "{text}");
        // With a new one, the variable is not used any more.
        login.password = Password::new("typed");
        logins.set_with("stock", &login, variable).expect("saved");
        let text = fs::read_to_string(&logins.file).expect("read");
        assert!(!text.contains("password_env"), "{text}");
        assert_eq!(logins.get("stock").expect("a login"), login);
    }

    #[test]
    fn a_file_with_a_mistake_is_not_replaced() {
        for text in ["[shop\npassword = \"hunter2\"", "shop = \"hunter2\""] {
            let (_home, logins) = logins(text);
            let error = logins.set("shop", &shop()).expect_err(text).to_string();
            assert!(!error.contains("hunter2"), "{error}");
            assert_eq!(fs::read_to_string(&logins.file).expect("read"), text);
        }
    }

    #[test]
    fn logins_that_are_saved_at_the_same_time_all_arrive() {
        let home = tempfile::tempdir().expect("folder");
        std::thread::scope(|scope| {
            for number in 0..8 {
                let home = home.path();
                scope.spawn(move || {
                    let logins = Logins::new(home);
                    logins
                        .set(&format!("shop{number}"), &shop())
                        .expect("saved");
                });
            }
        });
        for number in 0..8 {
            let found = Logins::new(home.path()).get(&format!("shop{number}"));
            assert_eq!(found.expect("a login"), shop());
        }
    }

    #[cfg(unix)]
    #[test]
    fn only_the_user_can_read_the_file() {
        use std::os::unix::fs::PermissionsExt;
        let mode = |path: &Path| fs::metadata(path).expect("file").permissions().mode() & 0o777;
        let home = tempfile::tempdir().expect("folder");
        let logins = Logins::new(&home.path().join("own"));
        logins.set("shop", &shop()).expect("saved");
        assert_eq!(mode(&logins.file), 0o600);
        assert_eq!(mode(&home.path().join("own")), 0o700);

        let open = fs::Permissions::from_mode(0o644);
        fs::set_permissions(&logins.file, open.clone()).expect("open");
        let message = broken(&logins, "shop");
        assert!(message.contains("chmod 600 '"), "{message}");
        // Saving makes it private again.
        logins.set("shop", &shop()).expect("saved");
        assert_eq!(mode(&logins.file), 0o600);

        // Without a password in it, everybody may read it.
        let stock = SHOP.replace("STOCK_PASSWORD", "PATH");
        fs::write(&logins.file, stock).expect("write");
        fs::set_permissions(&logins.file, open).expect("open");
        assert!(logins.get("stock").is_ok());
    }

    #[cfg(unix)]
    #[test]
    fn a_link_is_read_but_never_written() {
        let (_real, real) = logins(SHOP);
        let home = tempfile::tempdir().expect("folder");
        let logins = Logins::new(home.path());
        std::os::unix::fs::symlink(&real.file, &logins.file).expect("link");
        assert_eq!(logins.get("shop").expect("a login"), shop());
        assert!(logins.check_can_set().is_err());
        let error = logins.set("shop", &shop()).expect_err("refused");
        assert!(error.to_string().contains("is a link"), "{error}");
        assert_eq!(fs::read_to_string(&real.file).expect("read"), SHOP);
    }
}
