//! `cakrawala connect`: asks how to reach a database, once per computer.

use std::io::{self, BufRead, Write};
use std::path::Path;
use std::sync::atomic::AtomicBool;

use cakrawala_engine::approval::visible;
use cakrawala_engine::database::limits::{size, size_in_words, time, time_in_words};
use cakrawala_engine::database::logins::{Logins, Missing};
use cakrawala_engine::database::{self, About, Brand, Database, Limits, Login, Password, address};
use cakrawala_engine::project::{Project, command};
use cakrawala_engine::run::Failure;
use console::Term;

use crate::ask;
use crate::show::{self, To, plain};

const TO: To = To::Errors;

/// The questions stand below each other, and so do the answers.
const WIDTH: usize = 9;

/// The end of a sentence about an answer. Arrow keys do this, for example.
const UNSEEN: &str = "has a character in it that cannot be seen, so type it again";

/// More names than this say less than how many there are.
const MOST_NAMES: usize = 3;

/// `cakrawala connect`.
pub fn connect(folder: &Path, project: &Project, name: &str) -> Result<(), String> {
    let Some(brand) = project.connections.get(name) else {
        return Err(unknown(project, name));
    };
    let logins = ask::logins()?;
    if !ask::can_answer() {
        return Err(no_terminal(folder, name, *brand, &logins));
    }
    let connect = Connect {
        project: &project.name,
        name,
        brand: *brand,
        logins: &logins,
        open: &database::open,
    };
    connect.ask(&mut Terminal)
}

fn unknown(project: &Project, name: &str) -> String {
    let title = visible(&project.name);
    let names: Vec<&str> = project.connections.keys().map(|name| &name[..]).collect();
    match &names[..] {
        [] => format!("{title} needs no database, so there is nothing to connect"),
        [only] => format!("{title} has no database `{name}`, only `{only}`"),
        all => format!(
            "{title} has no database `{name}`. It has: {}",
            all.join(", ")
        ),
    }
}

fn no_terminal(folder: &Path, name: &str, brand: Brand, logins: &Logins) -> String {
    let address = match brand {
        Brand::ClickHouse => "https://db.example.com:8443",
        Brand::Postgres => "db.example.com:5432",
    };
    format!(
        "`{}` has to run in a terminal, because it asks for a password.\n\
         \n\
         On a server, write this into {} instead, and put the password into\n\
         the environment variable that you name there:\n\
         \n\
         [{name}]\n\
         type = \"{}\"\n\
         address = \"{address}\"\n\
         database = \"...\"\n\
         user = \"...\"\n\
         password_env = \"{}_PASSWORD\"",
        command(&format!("connect {name}"), folder),
        logins.file().display(),
        brand.word(),
        name.to_uppercase()
    )
}

/// What to say when steps need a database that is not there. It has colours for
/// the error output, and everything from the project is harmless already.
pub fn missing(
    folder: &Path,
    steps: &[&str],
    name: &str,
    brand: Brand,
    missing: &Missing,
) -> String {
    let bold = |text: &str| TO.bold(visible(text)).to_string();
    let who = match steps {
        [] => "This project".to_owned(),
        [only] => bold(only),
        [first @ .., last] if steps.len() <= MOST_NAMES => {
            let first: Vec<String> = first.iter().map(|step| bold(step)).collect();
            format!("{} and {}", first.join(", "), bold(last))
        }
        _ => {
            let shown = MOST_NAMES - 1;
            let first: Vec<String> = steps[..shown].iter().map(|step| bold(step)).collect();
            let rest = show::count(steps.len() - shown, "more step");
            format!("{} and {rest}", first.join(", "))
        }
    };
    let need = if steps.len() < 2 { "needs" } else { "need" };
    let start = format!("{who} {need} the database {} ({brand})", bold(name));
    let rest = match missing {
        Missing::NotSetUp => format!(
            ",\nwhich is not set up on this computer.\n\n  Set it up once:  {}",
            TO.yellow(plain(&command(&format!("connect {name}"), folder)))
        ),
        Missing::NoVariable(variable) => format!(
            ".\nIts password comes from the environment variable {}, which is not set.\n\n  Set it, and try again.",
            TO.yellow(visible(variable))
        ),
        Missing::Broken(message) => format!(
            ",\nbut its login cannot be used:\n\n  {}",
            plain(message).replace('\n', "\n  ")
        ),
    };
    format!("{start}{rest}")
}

/// Who answers the questions.
trait Person {
    fn tell(&mut self, text: &str);
    /// The next line, or `None` if there will not be any more.
    fn answer(&mut self) -> io::Result<Option<String>>;
    /// The same, but nobody can see what is typed.
    fn secret(&mut self) -> io::Result<Option<String>>;
    /// Shows a line that disappears as soon as there is another one.
    fn wait(&mut self, text: Option<&str>);
}

struct Terminal;

impl Person for Terminal {
    fn tell(&mut self, text: &str) {
        eprint!("{text}");
        // If this fails, there is nowhere to say so.
        let _ = io::stderr().flush();
    }

    fn answer(&mut self) -> io::Result<Option<String>> {
        let mut line = String::new();
        let length = io::stdin().lock().read_line(&mut line)?;
        Ok((length > 0).then(|| line.trim().to_owned()))
    }

    #[cfg(not(windows))]
    fn secret(&mut self) -> io::Result<Option<String>> {
        Term::stderr().read_secure_line().map(Some)
    }

    /// The function of `console` ignores the backspace key on Windows, so a
    /// typing mistake would stay in the password. Windows shows no keys that are
    /// read one by one.
    #[cfg(windows)]
    fn secret(&mut self) -> io::Result<Option<String>> {
        use console::Key;
        let terminal = Term::stderr();
        let mut typed = String::new();
        loop {
            match terminal.read_key()? {
                Key::Enter => break,
                Key::Backspace => {
                    typed.pop();
                }
                Key::Char(c) => typed.push(c),
                _ => {}
            }
        }
        terminal.write_line("")?;
        Ok(Some(typed))
    }

    fn wait(&mut self, text: Option<&str>) {
        let terminal = Term::stderr();
        let _ = match text {
            Some(text) => {
                eprint!("{text}");
                terminal.flush()
            }
            None => terminal.clear_line(),
        };
    }
}

type Open<'a> = &'a dyn Fn(&Login) -> Result<Box<dyn Database>, Failure>;

struct Connect<'a> {
    project: &'a str,
    name: &'a str,
    brand: Brand,
    logins: &'a Logins,
    open: Open<'a>,
}

/// What to do about a login that is there already.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Change {
    Nothing,
    Login,
    Limits,
}

/// What was answered so far. After a mistake, these are offered again.
#[derive(Clone, Default)]
struct Draft {
    address: Option<String>,
    database: Option<String>,
    user: Option<String>,
    password: Option<Password>,
}

impl Draft {
    fn new(login: &Login) -> Self {
        Self {
            address: Some(login.address.clone()),
            database: Some(login.database.clone()),
            user: Some(login.user.clone()),
            password: Some(login.password.clone()),
        }
    }
}

impl Connect<'_> {
    fn ask(&self, person: &mut dyn Person) -> Result<(), String> {
        let saved = match self.logins.get(self.name) {
            Ok(login) => Some(login),
            Err(Missing::NotSetUp) => None,
            Err(Missing::NoVariable(variable)) => {
                return Err(format!(
                    "The password of `{}` comes from the environment variable `{variable}`, which is not set. Set it and try again. To type a new login instead, delete the one of `{}` from {}",
                    self.name,
                    self.name,
                    self.logins.file().display()
                ));
            }
            Err(Missing::Broken(message)) => return Err(message),
        };
        self.logins
            .check_can_set()
            .map_err(|error| error.to_string())?;

        person.tell(&format!(
            "\n{} needs a {} database that it calls {}.\n",
            TO.bold(visible(self.project)),
            self.brand,
            TO.bold(visible(self.name))
        ));
        let change = match &saved {
            Some(login) => self.what_to_change(person, login)?,
            None => {
                person.tell("\n");
                Change::Login
            }
        };
        // What reaches another kind of database is of no use here.
        let old = saved.as_ref().filter(|login| login.brand == self.brand);
        let limits = match (old, change) {
            (Some(login), Change::Limits) => Some(self.new_limits(person, login.limits)?),
            (old, _) => old.map(|login| login.limits),
        };
        let mut login = match (old, change) {
            (Some(login), Change::Nothing | Change::Limits) => login.clone(),
            _ => self.fill_in(person, old.map(Draft::new).unwrap_or_default(), old)?,
        };
        while let Err(reason) = self.try_out(person, &login) {
            person.tell(&format!(
                "  {} {}\n\n{}\n\n",
                TO.red("✗"),
                plain(&reason).replace('\n', "\n    "),
                TO.grey(
                    "Nothing was saved. Correct what is wrong, and press Enter for the rest.\nCtrl-C stops."
                )
            ));
            login = self.fill_in(person, Draft::new(&login), old)?;
        }

        login.limits = match limits {
            Some(limits) => limits,
            None => self.limits(person, login.limits)?,
        };
        if saved.as_ref() != Some(&login) {
            self.logins
                .set(self.name, &login)
                .map_err(|error| format!("could not save the login: {error}"))?;
        }
        person.tell(&format!(
            "\n{} {}\n",
            TO.green(format!("{} is ready.", visible(self.name))),
            TO.grey("The login is in your own Cakrawala folder, not in the project.")
        ));
        Ok(())
    }

    /// Shows a login that is there already.
    fn what_to_change(&self, person: &mut dyn Person, login: &Login) -> Result<Change, String> {
        person.tell("You have a login with that name already:\n\n");
        for (question, value) in [
            ("Address", &login.address),
            ("Database", &login.database),
            ("User", &login.user),
        ] {
            person.tell(&format!("  {question:<WIDTH$}  {}\n", visible(value)));
        }
        let new = "A new one replaces it for all your projects that use this name.";
        if login.brand != self.brand {
            person.tell(&format!(
                "\n{} It is for {}, and this project needs {}.\n  {new}\n\n",
                TO.yellow("!"),
                login.brand,
                self.brand
            ));
            return match yes_or_no(person, "Enter a new one?", false)? {
                true => {
                    person.tell("\n");
                    Ok(Change::Login)
                }
                false => Err("Nothing was changed.".to_owned()),
            };
        }
        let Limits { time, read, result } = login.limits;
        let read = match self.brand.can_limit_reading() {
            true => format!("{} for each step", size_in_words(read)),
            false => TO
                .grey(format!("no limit, {} cannot stop at one", self.brand))
                .to_string(),
        };
        person.tell(&format!(
            "\n  time       {} for each step\n  result     {} for each step\n  data read  {read}\n\n",
            time_in_words(time),
            size_in_words(result)
        ));
        let change = loop {
            person.tell(&format!(
                "{} keeps it, {} changes the login, {} changes the limits: ",
                TO.bold("Enter"),
                TO.bold("l"),
                TO.bold("m")
            ));
            match &heard(person.answer())?.trim().to_lowercase()[..] {
                "" => break Change::Nothing,
                "l" => break Change::Login,
                "m" => break Change::Limits,
                _ => {}
            }
        };
        if change == Change::Login {
            person.tell(&format!("\n{}\n", TO.grey(new)));
        }
        person.tell("\n");
        Ok(change)
    }

    /// Asks for each limit, with the one from before to choose.
    fn new_limits(&self, person: &mut dyn Person, old: Limits) -> Result<Limits, String> {
        let limits = Limits {
            time: until_right(person, "Time", &time_in_words(old.time), time)?,
            read: match self.brand.can_limit_reading() {
                true => until_right(person, "Data read", &size_in_words(old.read), size)?,
                false => old.read,
            },
            result: until_right(person, "Result", &size_in_words(old.result), size)?,
        };
        person.tell("\n");
        Ok(limits)
    }

    /// Asks for everything but the limits, which stay as they were saved.
    fn fill_in(
        &self,
        person: &mut dyn Person,
        mut draft: Draft,
        saved: Option<&Login>,
    ) -> Result<Login, String> {
        let address = loop {
            let typed = question(person, "Address", draft.address.as_deref())?;
            match address::take_apart(self.brand, &typed) {
                Ok(parts) => {
                    let is_at_the_end = typed.to_lowercase().contains("password=");
                    if parts.password.is_some() || is_at_the_end {
                        person.tell(&format!(
                            "  {} That had your password in it, where others could see it on the screen.\n",
                            TO.yellow("!")
                        ));
                    }
                    if parts.has_rest {
                        let text = "The end of it, after the server, is not used.";
                        person.tell(&format!("  {}\n", TO.grey(text)));
                    }
                    draft.database = parts.database.or(draft.database.take());
                    draft.user = parts.user.or(draft.user.take());
                    draft.password = parts.password.or(draft.password.take());
                    break parts.address;
                }
                Err(message) => correct(person, &message),
            }
        };
        let database = word(person, "Database", draft.database.as_deref())?;
        let user = word(person, "User", draft.user.as_deref())?;
        // Otherwise pressing Enter could send a saved password to a server that
        // it was never meant for.
        let goes_elsewhere = saved.is_some_and(|saved| {
            draft.password.as_ref() == Some(&saved.password)
                && (&saved.address, &saved.user) != (&address, &user)
        });
        if goes_elsewhere {
            draft.password = None;
        }
        let password = self.password(person, draft.password.take())?;
        person.tell("\n");
        Ok(Login {
            brand: self.brand,
            address,
            database,
            user,
            password,
            limits: saved.map(|saved| saved.limits).unwrap_or_default(),
        })
    }

    fn password(&self, person: &mut dyn Person, old: Option<Password>) -> Result<Password, String> {
        let hint = match old {
            Some(_) => "(not shown while you type, Enter keeps the last one)",
            None => "(not shown while you type)",
        };
        loop {
            person.tell(&format!("  {:<WIDTH$}  {} ", "Password", TO.grey(hint)));
            let typed = heard(person.secret())?;
            if typed.contains(char::is_control) {
                correct(person, &format!("the password {UNSEEN}"));
                continue;
            }
            return Ok(match old {
                Some(old) if typed.is_empty() => old,
                _ => Password::new(typed),
            });
        }
    }

    /// Signs in, and says what it found. Returns why it did not work.
    fn try_out(&self, person: &mut dyn Person, login: &Login) -> Result<(), String> {
        let host = visible(address::host(&login.address));
        person.wait(Some(&format!("  asking {host} ...")));
        let never = AtomicBool::new(false);
        let found = (self.open)(login).and_then(|database| database.about(&never));
        person.wait(None);
        let About { version, may_write } = found.map_err(|failure| failure.message)?;
        let user = visible(&login.user);
        let done = TO.green("✓");
        person.tell(&format!(
            "  {done} reached {host}, {} {}\n  {done} signed in as {user}\n",
            self.brand,
            visible(&version)
        ));
        let warning = match may_write {
            Some(false) => return Ok(()),
            Some(true) => format!("{user} may also change data there."),
            None => format!("{user} may be able to change data there, nobody could tell."),
        };
        person.tell(&format!(
            "  {} {} Cakrawala only ever reads,\n    but a login that may only read is safer.\n",
            TO.yellow("!"),
            TO.yellow(warning)
        ));
        Ok(())
    }

    fn limits(&self, person: &mut dyn Person, old: Limits) -> Result<Limits, String> {
        let longest = time_in_words(old.time);
        let read = size_in_words(old.read);
        let result = size_in_words(old.result);
        let mut lines = format!("  time       {longest}\n");
        if self.brand.can_limit_reading() {
            lines += &format!("  data read  {read}\n");
        }
        lines += &format!("  result     {result}\n");
        person.tell(&format!(
            "\nA step stops when it goes over one of these limits:\n\n{lines}\n"
        ));
        if yes_or_no(person, "Keep these limits?", true)? {
            return Ok(old);
        }
        person.tell("\n");
        self.new_limits(person, old)
    }
}

/// The answer, or an error when nobody is there any more.
fn heard(answer: io::Result<Option<String>>) -> Result<String, String> {
    match answer {
        Ok(Some(answer)) => Ok(answer),
        Ok(None) => Err("\nNothing was saved.".to_owned()),
        Err(error) => Err(format!("could not read your answer: {error}")),
    }
}

/// Says what was wrong with an answer. The question comes again after it.
fn correct(person: &mut dyn Person, message: &str) {
    person.tell(&format!("  {} {}\n", TO.red("✗"), plain(&message)));
}

/// Pressing Enter gives the old answer.
fn question(person: &mut dyn Person, name: &str, old: Option<&str>) -> Result<String, String> {
    let shown = match old {
        Some(old) => format!("{} ", TO.grey(format!("[{}]", visible(old)))),
        None => String::new(),
    };
    person.tell(&format!("  {name:<WIDTH$}  {shown}"));
    let typed = heard(person.answer())?;
    let typed = typed.trim();
    Ok(match old {
        Some(old) if typed.is_empty() => old.to_owned(),
        _ => typed.to_owned(),
    })
}

/// An answer that can be anything, but not nothing.
fn word(person: &mut dyn Person, name: &str, old: Option<&str>) -> Result<String, String> {
    until_right(person, name, old.unwrap_or_default(), |typed| {
        if typed.is_empty() {
            return Err("is still missing".to_owned());
        }
        match typed.contains(char::is_control) {
            true => Err(UNSEEN.to_owned()),
            false => Ok(typed.to_owned()),
        }
    })
}

/// Asks again until the answer makes sense. The error of `read` is the end of a
/// sentence that starts with the name.
fn until_right<T>(
    person: &mut dyn Person,
    name: &str,
    old: &str,
    read: impl Fn(&str) -> Result<T, String>,
) -> Result<T, String> {
    let old = (!old.is_empty()).then_some(old);
    loop {
        match read(&question(person, name, old)?) {
            Ok(value) => return Ok(value),
            Err(message) => {
                correct(person, &format!("the {} {message}", name.to_lowercase()));
            }
        }
    }
}

/// Asks again if the answer is something else. Enter gives the usual answer.
fn yes_or_no(person: &mut dyn Person, question: &str, usual: bool) -> Result<bool, String> {
    let choice = if usual { "[Y/n]" } else { "[y/N]" };
    loop {
        person.tell(&format!("{question} {choice} "));
        match &heard(person.answer())?.trim().to_lowercase()[..] {
            "" => return Ok(usual),
            "y" | "yes" => return Ok(true),
            "n" | "no" => return Ok(false),
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use std::cell::RefCell;
    use std::collections::VecDeque;
    use std::path::PathBuf;
    use std::time::Duration;

    use cakrawala_engine::database::{Amount, Answer};
    use cakrawala_engine::project;

    use super::*;

    /// Answers from a list, and remembers the screen. What is typed is on it in
    /// brackets like `<this>`, but a password only as `<hidden>`.
    struct Script {
        answers: VecDeque<&'static str>,
        screen: String,
    }

    impl Person for Script {
        fn tell(&mut self, text: &str) {
            self.screen += &console::strip_ansi_codes(text);
        }

        fn answer(&mut self) -> io::Result<Option<String>> {
            let answer = self.answers.pop_front();
            self.screen += &format!("<{}>\n", answer.unwrap_or("end"));
            Ok(answer.map(str::to_owned))
        }

        fn secret(&mut self) -> io::Result<Option<String>> {
            self.screen += "<hidden>\n";
            Ok(self.answers.pop_front().map(str::to_owned))
        }

        fn wait(&mut self, _: Option<&str>) {}
    }

    struct Fake(Result<About, Failure>);

    impl Database for Fake {
        fn about(&self, _: &AtomicBool) -> Result<About, Failure> {
            self.0.clone()
        }

        fn estimate(&self, _: &str, _: &AtomicBool) -> Result<Option<Amount>, Failure> {
            unreachable!("nobody asks for this")
        }

        fn run(&self, _: &str, _: &Path, _: &AtomicBool) -> Result<Answer, Failure> {
            unreachable!("nobody asks for this")
        }
    }

    struct Ended {
        screen: String,
        result: Result<(), String>,
        tried: Vec<Login>,
    }

    /// The only right password is `hunter2`.
    fn ask(home: &Path, brand: Brand, may_write: Option<bool>, answers: &[&'static str]) -> Ended {
        let tried = RefCell::new(Vec::new());
        let open = |login: &Login| -> Result<Box<dyn Database>, Failure> {
            tried.borrow_mut().push(login.clone());
            let version = match brand {
                Brand::ClickHouse => "26.8",
                Brand::Postgres => "18.1",
            };
            Ok(Box::new(Fake(
                match login.password == Password::new("hunter2") {
                    true => Ok(About {
                        version: version.to_owned(),
                        may_write,
                    }),
                    false => Err(Failure::new("wrong password for sari\u{1b}[2J")),
                },
            )))
        };
        let mut person = Script {
            answers: answers.iter().copied().collect(),
            screen: String::new(),
        };
        let connect = Connect {
            project: "targets",
            name: "shop",
            brand,
            logins: &Logins::new(home),
            open: &open,
        };
        let result = connect.ask(&mut person);
        assert!(!person.screen.contains("hunter2"), "{}", person.screen);
        if result.is_ok() {
            assert!(person.answers.is_empty(), "{}", person.screen);
        }
        Ended {
            screen: person.screen,
            result,
            tried: tried.into_inner(),
        }
    }

    fn login(user: &str) -> Login {
        Login {
            brand: Brand::ClickHouse,
            address: "https://db.example.com:8443".to_owned(),
            database: "shop".to_owned(),
            user: user.to_owned(),
            password: Password::new("hunter2"),
            limits: Limits::default(),
        }
    }

    const ADDRESS: &str = "https://db.example.com:8443";

    #[test]
    fn a_first_login_looks_like_the_mockup() {
        let home = tempfile::tempdir().expect("folder");
        let answers = [ADDRESS, "shop", "sari", "hunter2", "y"];
        let ended = ask(home.path(), Brand::ClickHouse, Some(true), &answers);
        assert_eq!(ended.result, Ok(()));
        assert_eq!(
            ended.screen,
            "\n\
             targets needs a ClickHouse database that it calls shop.\n\
             \n\
             \x20 Address    <https://db.example.com:8443>\n\
             \x20 Database   <shop>\n\
             \x20 User       <sari>\n\
             \x20 Password   (not shown while you type) <hidden>\n\
             \n\
             \x20 ✓ reached db.example.com, ClickHouse 26.8\n\
             \x20 ✓ signed in as sari\n\
             \x20 ! sari may also change data there. Cakrawala only ever reads,\n\
             \x20   but a login that may only read is safer.\n\
             \n\
             A step stops when it goes over one of these limits:\n\
             \n\
             \x20 time       10 minutes\n\
             \x20 data read  100 GB\n\
             \x20 result     10 GB\n\
             \n\
             Keep these limits? [Y/n] <y>\n\
             \n\
             shop is ready. The login is in your own Cakrawala folder, not in the project.\n"
        );
        let saved = Logins::new(home.path()).get("shop").expect("a login");
        assert_eq!(saved, login("sari"));
    }

    #[test]
    fn after_a_mistake_only_that_has_to_be_typed_again() {
        let home = tempfile::tempdir().expect("folder");
        let answers = [
            "db.example.com:8443",
            ADDRESS,
            "",
            "shop",
            "sari",
            "wrong",
            // The second time.
            "",
            "",
            "",
            "hunter2",
            "what",
            "",
        ];
        let ended = ask(home.path(), Brand::ClickHouse, Some(false), &answers);
        assert_eq!(ended.result, Ok(()));
        for expected in [
            "  ✗ the address of ClickHouse has to start with `https://`",
            "  ✗ the database is still missing\n",
            // The server cannot do anything to the terminal.
            "  ✗ wrong password for sari\\u{1b}[2J\n\nNothing was saved.",
            "  Address    [https://db.example.com:8443] <>\n",
            "  Database   [shop] <>\n",
            "  User       [sari] <>\n",
            "(not shown while you type, Enter keeps the last one) <hidden>",
            "Keep these limits? [Y/n] <what>\nKeep these limits? [Y/n] <>\n",
        ] {
            assert!(
                ended.screen.contains(expected),
                "{expected}: {}",
                ended.screen
            );
        }
        assert!(
            !ended.screen.contains("may also change"),
            "{}",
            ended.screen
        );
        assert_eq!(ended.tried.len(), 2);
        let saved = Logins::new(home.path()).get("shop").expect("a login");
        assert_eq!(saved, login("sari"));
    }

    #[test]
    fn nothing_is_saved_without_an_end() {
        let home = tempfile::tempdir().expect("folder");
        for answers in [
            &[][..],
            &[ADDRESS, "shop", "sari", "wrong"],
            &[ADDRESS, "shop", "sari", "hunter2"],
            &[ADDRESS, "shop", "sari", "hunter2", "n", "1 hour"],
        ] {
            let ended = ask(home.path(), Brand::ClickHouse, None, answers);
            assert_eq!(ended.result, Err("\nNothing was saved.".to_owned()));
            let found = Logins::new(home.path()).get("shop");
            assert!(matches!(found, Err(Missing::NotSetUp)), "{found:?}");
        }
    }

    #[test]
    fn a_whole_line_with_everything_is_taken_apart() {
        let home = tempfile::tempdir().expect("folder");
        // Typed again, or this test would show the password.
        let answers = [
            "postgres://sari:wrong@db.example.com/shop?sslmode=require",
            "",
            "",
            "hunter2",
            "n",
            "1 minuts",
            "5 minutes",
            "",
        ];
        let ended = ask(home.path(), Brand::Postgres, None, &answers);
        assert_eq!(ended.result, Ok(()));
        for expected in [
            "  ! That had your password in it",
            "  The end of it, after the server, is not used.\n",
            "  Database   [shop] <>\n",
            "  User       [sari] <>\n",
            "Enter keeps the last one) <hidden>",
            "PostgreSQL 18.1\n",
            "  ! sari may be able to change data there, nobody could tell.",
            "limits:\n\n  time       10 minutes\n  result     10 GB\n",
            "  Time       [10 minutes] <1 minuts>\n  ✗ the time must be a whole number",
            "  Result     [10 GB] <>\n",
        ] {
            assert!(
                ended.screen.contains(expected),
                "{expected}: {}",
                ended.screen
            );
        }
        let saved = Logins::new(home.path()).get("shop").expect("a login");
        assert_eq!(saved.address, "db.example.com:5432");
        assert_eq!(saved.limits.time, Duration::from_secs(300));
    }

    #[test]
    fn a_password_that_was_on_the_screen_gets_a_warning() {
        for (address, is_there) in [
            ("postgres://sari:wrong@db/shop", true),
            ("db?user=sari&password=wrong", true),
            ("postgres://sari@db/shop?sslmode=require", false),
        ] {
            let home = tempfile::tempdir().expect("folder");
            let ended = ask(home.path(), Brand::Postgres, None, &[address]);
            let warning = "had your password in it";
            assert_eq!(ended.screen.contains(warning), is_there, "{address}");
        }
    }

    #[test]
    fn a_login_that_is_there_can_stay_with_other_limits() {
        let home = tempfile::tempdir().expect("folder");
        let logins = Logins::new(home.path());
        logins.set("shop", &login("sari")).expect("saved");
        let answers = ["y", "m", "", "2 TB", ""];
        let ended = ask(home.path(), Brand::ClickHouse, Some(false), &answers);
        assert_eq!(ended.result, Ok(()));
        let start = "\n\
             targets needs a ClickHouse database that it calls shop.\n\
             You have a login with that name already:\n\
             \n\
             \x20 Address    https://db.example.com:8443\n\
             \x20 Database   shop\n\
             \x20 User       sari\n\
             \n\
             \x20 time       10 minutes for each step\n\
             \x20 result     10 GB for each step\n\
             \x20 data read  100 GB for each step\n\
             \n\
             Enter keeps it, l changes the login, m changes the limits: <y>\n\
             Enter keeps it, l changes the login, m changes the limits: <m>\n\
             \n\
             \x20 Time       [10 minutes] <>\n\
             \x20 Data read  [100 GB] <2 TB>\n\
             \x20 Result     [10 GB] <>\n\
             \n\
             \x20 ✓ reached";
        assert!(ended.screen.starts_with(start), "{}", ended.screen);
        let mut expected = login("sari");
        expected.limits.read = 2_000_000_000_000;
        assert_eq!(logins.get("shop").expect("a login"), expected);
        assert!(!ended.screen.contains("Keep these limits?"));
        // Enter changes nothing, and nothing else is asked.
        let ended = ask(home.path(), Brand::ClickHouse, Some(false), &[""]);
        assert_eq!(ended.result, Ok(()));
        assert_eq!(logins.get("shop").expect("a login"), expected);
        // Another login keeps the limits.
        let answers = ["l", "", "", "ali", "hunter2"];
        let ended = ask(home.path(), Brand::ClickHouse, Some(false), &answers);
        assert_eq!(ended.result, Ok(()));
        expected.user = "ali".to_owned();
        assert_eq!(logins.get("shop").expect("a login"), expected);
    }

    /// Changing the limits of a login that does not work any more.
    #[test]
    fn new_limits_survive_a_wrong_password() {
        let home = tempfile::tempdir().expect("folder");
        let logins = Logins::new(home.path());
        let mut saved = login("sari");
        saved.brand = Brand::Postgres;
        saved.address = "db.example.com:5432".to_owned();
        saved.password = Password::new("old");
        logins.set("shop", &saved).expect("saved");
        let answers = ["m", "1 hour", "", "", "", "", "hunter2"];
        let ended = ask(home.path(), Brand::Postgres, Some(false), &answers);
        assert_eq!(ended.result, Ok(()), "{}", ended.screen);
        let expected = "  data read  no limit, PostgreSQL cannot stop at one\n";
        assert!(ended.screen.contains(expected), "{}", ended.screen);
        assert!(!ended.screen.contains("Data read"), "{}", ended.screen);
        let now = logins.get("shop").expect("a login");
        assert_eq!(now.limits.time, Duration::from_secs(3600));
        assert_eq!(now.password, Password::new("hunter2"));
    }

    #[test]
    fn a_saved_password_is_only_offered_for_the_same_server_and_user() {
        for (address, user, is_offered) in [
            ("", "", true),
            ("https://other.example.com:8443", "", false),
            ("", "ali", false),
        ] {
            let home = tempfile::tempdir().expect("folder");
            let logins = Logins::new(home.path());
            logins.set("shop", &login("sari")).expect("saved");
            // Without the offer, this is an empty password and does not work.
            let answers = ["l", address, "", user, ""];
            let ended = ask(home.path(), Brand::ClickHouse, Some(false), &answers);
            assert_eq!(ended.result.is_ok(), is_offered, "{}", ended.screen);
            assert_eq!(ended.screen.contains("Enter keeps the last"), is_offered);
            let old = Password::new("hunter2");
            assert_eq!(ended.tried[0].password == old, is_offered);
            assert_eq!(logins.get("shop").expect("a login"), login("sari"));
        }
    }

    #[test]
    fn a_login_for_another_kind_of_database_is_not_replaced_by_accident() {
        let home = tempfile::tempdir().expect("folder");
        let logins = Logins::new(home.path());
        logins.set("shop", &login("sari")).expect("saved");
        let ended = ask(home.path(), Brand::Postgres, Some(false), &[""]);
        assert_eq!(ended.result, Err("Nothing was changed.".to_owned()));
        let expected = "! It is for ClickHouse, and this project needs PostgreSQL.";
        assert!(ended.screen.contains(expected), "{}", ended.screen);
        assert_eq!(logins.get("shop").expect("a login"), login("sari"));

        let answers = ["y", "db.example.com", "shop", "sari", "hunter2", ""];
        let ended = ask(home.path(), Brand::Postgres, Some(false), &answers);
        assert_eq!(ended.result, Ok(()));
        let saved = logins.get("shop").expect("a login");
        assert_eq!(saved.brand, Brand::Postgres);
    }

    #[test]
    fn a_missing_login_stops_everything_and_says_what_to_do() {
        let here = Path::new(".");
        let text = |folder: &Path, steps: &[&str], why: &Missing| {
            let text = missing(folder, steps, "shop", Brand::ClickHouse, why);
            console::strip_ansi_codes(&text).into_owned()
        };
        assert_eq!(
            text(here, &["daily_sales"], &Missing::NotSetUp),
            "daily_sales needs the database shop (ClickHouse),\n\
             which is not set up on this computer.\n\
             \n\
             \x20 Set it up once:  cakrawala connect shop"
        );
        let why = Missing::NoVariable("SHOP_PASSWORD".to_owned());
        assert_eq!(
            text(here, &["a", "b"], &why),
            "a and b need the database shop (ClickHouse).\n\
             Its password comes from the environment variable SHOP_PASSWORD, which is not set.\n\
             \n\
             \x20 Set it, and try again."
        );
        let why = Missing::Broken("connections.toml:4: no\u{1b}[2J".to_owned());
        assert_eq!(
            text(here, &["a", "b", "c", "d"], &why),
            "a, b and 2 more steps need the database shop (ClickHouse),\n\
             but its login cannot be used:\n\
             \n\
             \x20 connections.toml:4: no\\u{1b}[2J"
        );
        let elsewhere = text(Path::new("targets"), &["a", "b", "c"], &Missing::NotSetUp);
        assert!(elsewhere.starts_with("a, b and c need the database"));
        assert!(elsewhere.ends_with("cakrawala connect shop targets"));
    }

    #[test]
    fn a_wrong_name_lists_the_right_ones() {
        let folder = tempfile::tempdir().expect("folder");
        let text = "[project]\nname = \"targets\"\nformat = 1\n";
        std::fs::write(folder.path().join("cakrawala.toml"), text).expect("write");
        let mut project = project::load(folder.path()).expect("valid");
        let said = |project: &Project| connect(Path::new("."), project, "shpo").expect_err("no");
        assert!(said(&project).starts_with("targets needs no database"));
        let mut add = |name: &str| project.connections.insert(name.to_owned(), Brand::Postgres);
        add("shop");
        add("stock");
        assert_eq!(
            said(&project),
            "targets has no database `shpo`. It has: shop, stock"
        );
    }

    #[test]
    fn without_a_terminal_it_says_what_to_write() {
        let logins = Logins::new(&PathBuf::from("own"));
        let text = no_terminal(Path::new("."), "shop", Brand::Postgres, &logins);
        assert!(text.starts_with("`cakrawala connect shop` has to run in a terminal"));
        assert!(text.contains("connections.toml"), "{text}");
        assert!(text.contains("password_env = \"SHOP_PASSWORD\""), "{text}");
    }
}
