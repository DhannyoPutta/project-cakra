//! Where the arguments of a program lead once everything is filled in. In a branch, a
//! program starts from a checked copy of its files. An argument must not lead it back to
//! the files that can still change.

use std::ffi::{OsStr, OsString};
use std::ops::Range;
use std::path::{Path, PathBuf, is_separator};

use crate::approval::visible;
use crate::project::is_on_another_computer;
use crate::store::ROOT;

/// A part of a filled argument.
#[derive(Debug, Clone)]
pub(crate) enum Piece {
    /// From the project file, or the text of a value.
    Text(String),
    /// The path of an input or a result, which Cakrawala chose.
    Path(OsString),
}

impl Piece {
    pub fn as_text(&self) -> &OsStr {
        match self {
            Self::Text(text) => text.as_ref(),
            Self::Path(path) => path,
        }
    }
}

/// Adds a piece. Text next to text becomes one, because a path can go on there.
pub(crate) fn add(argument: &mut Vec<Piece>, piece: Piece) {
    match (argument.last_mut(), piece) {
        (Some(Piece::Text(before)), Piece::Text(text)) => before.push_str(&text),
        (_, piece) => argument.push(piece),
    }
}

/// What an argument may lead to. All of it is without links.
pub(crate) struct Places {
    /// Where the program starts.
    folder: PathBuf,
    project: PathBuf,
    /// The inputs, the results and the copy.
    may: Vec<PathBuf>,
    /// The project as it can be in a text, by `plain`.
    names: [String; 2],
}

impl Places {
    /// `project` is the whole project around a branch. Of `may`, what is not there yet
    /// is left out.
    pub fn new(folder: &Path, project: &Path, may: &[&Path]) -> std::io::Result<Self> {
        let folder = folder.canonicalize()?;
        let may = may.iter().filter_map(|place| place.canonicalize().ok());
        let real = project.canonicalize()?;
        Ok(Self {
            names: [project, &real].map(|place| plain(&place.to_string_lossy())),
            project: real,
            may: may.chain([folder.clone()]).collect(),
            folder,
        })
    }

    /// Whether any path in the argument leads to something else in the project. Looks at
    /// the whole argument, at what is after each `=`, and at each word of a script. Also
    /// behind a letter, as in `-f/a` or `@/a`.
    pub fn leads_back(&self, argument: &[Piece]) -> bool {
        argument.iter().enumerate().any(|(index, piece)| {
            let rest = &argument[index + 1..];
            match piece {
                // By itself, it is where it should be. `{a}:{b}` is no path, but
                // `{a}/../b` is one, also if there is no `b` yet.
                Piece::Path(path) => match rest.first() {
                    None => false,
                    Some(next) => {
                        let next = next.as_text().to_string_lossy();
                        let goes_on = next.starts_with(is_separator);
                        let mut word = path.clone();
                        word.push(until_end(&next));
                        self.is_back(&joined(path, rest), goes_on)
                            || goes_on && self.is_back(&word, true)
                    }
                },
                Piece::Text(text) => {
                    let ends = text.match_indices('=').map(|(at, _)| at + 1);
                    let starts = ends.chain((index == 0).then_some(0));
                    let addresses = addresses(text);
                    // At the end of the text, a path of ours begins.
                    let mut starts = starts
                        .filter(|start| *start < text.len() && !is_within(&addresses, *start));
                    starts.any(|start| self.leads_back_from(&text[start..], rest, false))
                        || self.has_word_back(text, index == 0, rest)
                }
            }
        })
    }

    /// Whether the text itself has the place of the project in it, or its `.cakrawala`
    /// behind a `/`. A program could take it apart in any way, and a path does not need it.
    /// In an address of the web, it means something else.
    pub fn is_named_in(&self, argument: &[Piece]) -> bool {
        argument.iter().any(|piece| {
            let Piece::Text(text) = piece else {
                return false;
            };
            let text = plain(&without_addresses(text));
            let goes_on = |c: char| c.is_alphanumeric() || "-_.".contains(c);
            let mut names = self.names.iter().map(|name| (&name[..], true));
            let is_there = |(name, is_whole): (&str, bool)| {
                text.match_indices(name).any(|(at, _)| {
                    !text[at + name.len()..].starts_with(goes_on)
                        && (is_whole || text[..at].ends_with('/'))
                })
            };
            names.any(is_there) || is_there((ROOT, false))
        })
    }

    /// Whether a word of a script leads back, such as in `cat a; . ../b`.
    fn has_word_back(&self, text: &str, is_start: bool, rest: &[Piece]) -> bool {
        let addresses = addresses(text);
        let mut start = 0;
        for (at, c) in text.char_indices().chain([(text.len(), ' ')]) {
            if !ends_word(c) || (c == ':' && is_disk(&text[start..at])) {
                continue;
            }
            let (word, is_first) = (&text[start..at], start == 0);
            let is_web = is_within(&addresses, start);
            start = at + c.len_utf8();
            // Before the first, a path of ours can end.
            if (is_first && !is_start) || is_web || !word.contains(is_separator) {
                continue;
            }
            let rest = if at == text.len() { rest } else { &[] };
            if self.leads_back_from(word, rest, true) {
                return true;
            }
        }
        false
    }

    /// `is_word` if this is from the middle of a script, so perhaps no path at all.
    fn leads_back_from(&self, text: &str, rest: &[Piece], is_word: bool) -> bool {
        let whole = joined(text.as_ref(), rest);
        let is_back = |path: &OsStr, is_certain| {
            self.is_back(path, is_certain) && !(is_word && self.is_around(path))
        };
        if is_back(&whole, true) {
            return true;
        }
        let is_option = text.starts_with('-');
        // `lib/data/a` is that file, and not also `/data/a`.
        if !is_option && self.folder.join(&whole).exists() {
            return false;
        }
        let own = text.split('=').next().unwrap_or(text);
        let slash = own.find(is_separator);
        let letters = own.char_indices().map(|(at, _)| at).skip(1);
        let addresses = addresses(text);
        letters
            .take_while(|at| *at <= slash.unwrap_or(2))
            // Without a `/`, only one letter can be in front of a path, as in `-C..`.
            .filter(|at| slash.is_some() || (is_option && *at == 2))
            .filter(|at| !is_within(&addresses, *at))
            .any(|at| {
                let path = joined(text[at..].as_ref(), rest);
                // The others are a guess, so only what is there counts.
                let is_certain = is_option && (at == 2 || Some(at) == slash);
                is_back(&path, is_certain)
            })
    }

    /// Whether this is only the folder around the copy, as in `s/^../x/`, or would be right
    /// in there. Nobody else writes there while the program runs.
    fn is_around(&self, path: &OsStr) -> bool {
        let full = self.folder.join(path);
        let real = full.ancestors().find_map(|path| path.canonicalize().ok());
        real.as_deref() == self.folder.parent()
    }

    /// If there is nothing, `is_certain` says whether it counts where that would be. It
    /// could come while the program runs.
    fn is_back(&self, path: &OsStr, is_certain: bool) -> bool {
        // Such as the one in the address of a web page.
        if may_not_look(path) {
            return false;
        }
        let full = match cfg!(windows) {
            true => self.folder.join(self.as_windows_reads_it(path)),
            false => self.folder.join(path),
        };
        let mut found = full.ancestors().map(Path::canonicalize);
        let real = match is_certain {
            true => found.find_map(Result::ok),
            false => found.next().and_then(Result::ok),
        };
        real.is_some_and(|real| {
            real.starts_with(&self.project) && !self.may.iter().any(|may| real.starts_with(may))
        })
    }

    /// Without `\\?\`, behind which Windows takes neither `/` nor `..`, but a program can
    /// take them. `C:x` is `x` in the folder where the program is on that disk.
    fn as_windows_reads_it(&self, path: &OsStr) -> PathBuf {
        let Some(text) = path.to_str() else {
            return path.into();
        };
        let text = on_a_disk(text).unwrap_or(text);
        let is_same_disk = |disk: &str| {
            let own = self.folder.to_string_lossy();
            let own = on_a_disk(&own).unwrap_or(&own).get(..2);
            own.is_some_and(|own| own.eq_ignore_ascii_case(disk))
        };
        match text.split_at_checked(2) {
            Some((disk, rest))
                if disk.ends_with(':') && !rest.starts_with(is_separator) && is_same_disk(disk) =>
            {
                rest.into()
            }
            _ => text.into(),
        }
    }
}

/// `C:\x` of `\\?\C:\x`, `\\.\C:\x` or `\??\C:\x`. Nothing if it does not begin like that.
fn on_a_disk(path: &str) -> Option<&str> {
    let is_slash = |c: char| c == '\\' || c == '/';
    let (start, rest) = path.split_at_checked(4)?;
    let start: Vec<char> = start.chars().collect();
    let is_device = matches!(start[..], [a, b, '?' | '.', c]
        if is_slash(a) && (is_slash(b) || b == '?') && is_slash(c));
    let is_disk = rest.starts_with(|c: char| c.is_ascii_alphabetic()) && rest[1..].starts_with(':');
    (is_device && is_disk).then_some(rest)
}

/// Where the addresses of the web are in a text. Each ends before anything that begins a
/// new word for a shell, unless it is the last thing in the text.
fn addresses(text: &str) -> Vec<Range<usize>> {
    let small = text.to_ascii_lowercase();
    let starts = small.match_indices("http").filter(|(at, _)| {
        let rest = &small[at + 4..];
        let host = rest.strip_prefix("s").unwrap_or(rest).strip_prefix("://");
        host.is_some_and(|host| host.starts_with(char::is_alphanumeric))
    });
    let mut found: Vec<Range<usize>> = Vec::new();
    for (start, _) in starts {
        if is_within(&found, start) {
            continue;
        }
        let whole = &text[start..];
        let end = |is_last| until_end_of_address(whole, is_last);
        let address = match end(true) {
            all if all.len() == whole.len() => all,
            _ => end(false),
        };
        // Not `http://../a`, which is a path from a folder `http:`.
        if !address.split(['/', '=']).any(|part| part == "..") {
            found.push(start..start + address.len());
        }
    }
    found
}

/// If this `is_last`, `&` can stand between its parts, as in `?a=1&b=2`.
fn until_end_of_address(text: &str, is_last: bool) -> &str {
    let scheme = text.find("://").map_or(0, |at| at + 3);
    let goes_on = |at: usize, c: char| match c {
        // `P=https://a:/b` has two paths.
        ':' => !text[at + 1..].starts_with(is_separator),
        '&' => {
            let is_name = |c: char| c.is_alphanumeric() || "-_.".contains(c);
            let rest = text[at + 1..].trim_start_matches(is_name);
            is_last && (rest.is_empty() || rest.starts_with(['=', '&']))
        }
        // `C:\a` is a path of its own.
        c if cfg!(windows) && c.is_ascii_alphabetic() => {
            let rest = text[at + 1..].strip_prefix(':');
            !rest.is_some_and(|rest| rest.starts_with(is_separator))
        }
        c => c.is_alphanumeric() || "/-._~%?=#@+".contains(c),
    };
    let mut rest = text[scheme..].char_indices();
    let end = rest.find(|(at, c)| !goes_on(scheme + at, *c));
    end.map_or(text, |(at, _)| &text[..scheme + at])
}

/// Whether this place is behind the start of one of them, so that no path begins there.
fn is_within(addresses: &[Range<usize>], at: usize) -> bool {
    addresses.iter().any(|it| it.start < at && at < it.end)
}

fn without_addresses(text: &str) -> String {
    let mut rest = text.to_owned();
    for address in addresses(text).into_iter().rev() {
        rest.replace_range(address, " ");
    }
    rest
}

/// Why no program may get this argument. Windows logs in on another computer as soon as
/// anybody looks at such a path. Elsewhere it is one on this computer, or no path at all.
pub(crate) fn refuse_far(argument: &OsStr) -> Result<(), String> {
    match cfg!(windows) && is_far(argument) {
        true => Err(format!(
            "`{}` looks like a path on another computer, which is not supported",
            visible(&argument.to_string_lossy())
        )),
        false => Ok(()),
    }
}

/// Whether what is after a `=` at this place can be a path.
pub(crate) fn can_be_path(argument: &str, at: usize) -> bool {
    !is_within(&addresses(argument), at)
}

/// Whether an argument, or what is after a `=` in it, is a path on another computer. By its
/// text alone. Without a name and a share, as in `//c`, it is something else.
fn is_far(argument: &OsStr) -> bool {
    let text = argument.to_string_lossy();
    let ends = text.match_indices('=').map(|(at, _)| at + 1);
    [0].into_iter().chain(ends).any(|start| {
        let path = &text[start..];
        let mut parts = path.get(2..).unwrap_or_default().split(['/', '\\']);
        let is_name = |name: &str| {
            let is_known = |c: char| c.is_alphanumeric() || ".-_:[]?$@%".contains(c);
            !name.is_empty() && name.chars().all(is_known)
        };
        is_on_another_computer(path)
            && on_a_disk(path).is_none()
            && parts.next().is_some_and(is_name)
            && parts.next().is_some_and(|share| !share.is_empty())
    })
}

/// Whether Windows could ask another computer when somebody looks at this path.
pub(crate) fn may_not_look(path: &OsStr) -> bool {
    let path = path.to_string_lossy();
    cfg!(windows) && is_on_another_computer(&path) && on_a_disk(&path).is_none()
}

/// Whether a path in a script can end here. It can go on behind a space too, but then the
/// folder before that is looked at.
fn ends_word(c: char) -> bool {
    c.is_whitespace() || "'\"`;:,()[]{}<>|&=".contains(c)
}

fn until_end(text: &str) -> &str {
    text.split(ends_word).next().unwrap_or(text)
}

/// Whether a `:` after this belongs to a disk, as in `C:` or `-fC:`.
fn is_disk(word: &str) -> bool {
    let mut letters = word.chars().rev();
    cfg!(windows) && letters.next().is_some_and(|c| c.is_ascii_alphabetic()) && word.len() < 4
}

/// Paths in a text in the same way, whoever wrote them: Windows takes both kinds of `/`, and
/// some scripts need two of them. It and macOS take capital letters for small ones.
fn plain(text: &str) -> String {
    let text = on_a_disk(text).unwrap_or(text);
    let mut plain = String::with_capacity(text.len());
    for c in text.chars().flat_map(char::to_lowercase) {
        let c = if c == '\\' { '/' } else { c };
        if c != '/' || !plain.ends_with('/') {
            plain.push(c);
        }
    }
    plain
}

fn joined(start: &OsStr, rest: &[Piece]) -> OsString {
    let mut all = start.to_owned();
    all.extend(rest.iter().map(Piece::as_text));
    all
}

#[cfg(test)]
mod tests {
    use std::fs;

    use super::*;

    /// A project with a branch, and in there an input and the copy of a program.
    fn places(project: &Path) -> Places {
        for folder in ["data/in", "copy/lib/data", "results", "branch"] {
            fs::create_dir_all(project.join(folder)).expect("create");
        }
        for file in [
            "data/a.csv",
            "data/a.csv.key",
            "copy/lib/data/x",
            "branch/x",
        ] {
            fs::write(project.join(file), "").expect("write");
        }
        let may = ["data/in", "data/a.csv", "results", "gone"].map(|path| project.join(path));
        let may = may.each_ref().map(PathBuf::as_path);
        Places::new(&project.join("copy"), project, &may).expect("a project")
    }

    /// The place of the project as people write it. Windows itself writes it with `\\?\` in
    /// front, and then takes no `/`.
    fn shown(project: &Path) -> String {
        let project = project.display().to_string();
        project.trim_start_matches(r"\\?\").to_owned()
    }

    /// `PROJECT` is the place of the project, and what is between `<` and `>` a path in it
    /// that Cakrawala chose.
    fn argument(project: &Path, text: &str) -> Vec<Piece> {
        let name = shown(project);
        let mut pieces = Vec::new();
        for part in text.split('>') {
            let (text, path) = match part.split_once('<') {
                Some((text, path)) => (text, Some(path)),
                None => (part, None),
            };
            if !text.is_empty() {
                add(&mut pieces, Piece::Text(text.replace("PROJECT", &name)));
            }
            if let Some(path) = path {
                add(&mut pieces, Piece::Path(project.join(path).into()));
            }
        }
        pieces
    }

    #[test]
    fn only_a_path_to_something_else_in_the_project_leads_back() {
        let folder = tempfile::tempdir().expect("folder");
        let project = folder.path().canonicalize().expect("a folder");
        let places = places(&project);
        for (text, expected) in [
            ("PROJECT", true),
            ("PROJECT/branch/x", true),
            ("PROJECT/branch/later", true),
            ("PROJECT/copy/../branch/x", true),
            ("PROJECT/copy/lib/data/x", false),
            ("PROJECT/data/in/later", false),
            ("..", true),
            ("-C..", true),
            ("../branch/x", true),
            ("-xflib/../../branch/x", true),
            ("a=b=../branch/x", true),
            ("-I=PROJECT/branch", true),
            ("lib/data/x", false),
            ("lib/later", false),
            ("and so on..", false),
            ("1 .. 2", false),
            ("=", false),
            ("", false),
            ("-", false),
            ("-é/ü", false),
            ("é=ü/é", false),
            ("<data/in>", false),
            ("<data/in>/..", true),
            ("<data/in>/../later", true),
            ("<data/in>/later", false),
            // The index of a file is another file.
            ("<data/a.csv>.key", true),
            ("<data/a.csv>.later", false),
            ("--in=<data/a.csv>:<results>/a,ro", false),
            ("-v<data/a.csv>:<results>", false),
            ("<data/a.csv>=<results>", false),
            ("<data/a.csv>=PROJECT/branch/x", true),
            // A script can have a path anywhere.
            ("cat lib/a; . PROJECT/branch/x", true),
            ("cat lib/a;. '../branch/x'", true),
            (
                "cat lib/a; . ./../../PROJECTNAME/branch/later && echo",
                true,
            ),
            (". lib/../../branch/x;", true),
            ("P=/bin:PROJECT/branch", true),
            ("open(\"PROJECT/branch/x\")", true),
            ("[PROJECT/branch/x,1]", true),
            ("x -fPROJECT/branch/x", true),
            ("cat <data/in>/../../branch/x; echo", true),
            ("cat <data/in>/x; echo <results>", false),
            // A folder in the folder of this run, where nobody else writes.
            ("s/.. ../x/", false),
            ("s,../,,", false),
            ("cd .. ; ls", false),
            ("at 10:30, 1/2 (or 3/4); `a/b` | c", false),
            // In an address of the web, but not in one of this computer. On Windows, a disk
            // cannot be a part of one, and `is_named_in` finds the place in `file://C:/x`.
            ("https://example.com/?a=PROJECT/branch/x", cfg!(windows)),
            ("https://example.com/?a=1&b=PROJECT/branch/x", cfg!(windows)),
            ("file://PROJECT/branch/x", cfg!(unix)),
            ("https://a=../branch/x", true),
            ("curl https://example.com&PROJECT/branch/x", true),
        ] {
            let name = project.file_name().expect("a name").to_string_lossy();
            let argument = argument(&project, &text.replace("PROJECTNAME", &name));
            assert_eq!(places.leads_back(&argument), expected, "{text}");
        }
    }

    /// A program can take such a text apart, so it may not even have it.
    #[test]
    fn the_place_of_the_project_is_found_in_any_text() {
        let folder = tempfile::tempdir().expect("folder");
        let project = folder.path().canonicalize().expect("a folder");
        let places = places(&project);
        for (text, expected) in [
            ("PROJECT", true),
            ("xPROJECT/copy/lib", true),
            ("cd PROJECT; ls", true),
            // Alone, it is only a name, such as one that is to be left out.
            ("cat lib/a .cakrawala", false),
            ("--exclude=.cakrawala", false),
            (".cakrawala/x", false),
            ("../../.Cakrawala/x", true),
            (r"..\.cakrawala\x", true),
            ("a/.cakrawala;", true),
            // In an address of the web, it is no path on this computer. A disk of Windows
            // cannot be a part of one.
            ("https://example.comPROJECT/x", cfg!(windows)),
            ("--from=HTTP://example.com:80PROJECT", cfg!(windows)),
            ("https://example.com/?a=1&b=PROJECT/x&c", cfg!(windows)),
            ("https://example.com/.cakrawala", false),
            ("file://PROJECT/x", true),
            ("https://PROJECT/x", true),
            ("https://example.com/;. PROJECT/x", true),
            ("https://example.com/&PROJECT/x", true),
            ("https://example.com$IFS$PROJECT/x", true),
            ("P=https://example.com:PROJECT/x", true),
            ("https://../..PROJECT/x", true),
            ("https://example.com PROJECT/x", true),
            ("PROJECT2/x", false),
            ("PROJECT.old", false),
            ("a.cakrawala", false),
            (".cakrawalarc", false),
            ("cakrawala.toml", false),
            ("<data/in>/.cakrawala", true),
            ("cat <data/in>/x <results>", false),
            ("", false),
        ] {
            let argument = argument(&project, text);
            assert_eq!(places.is_named_in(&argument), expected, "{text}");
        }
        let doubled = shown(&project).replace(['/', '\\'], "//");
        assert!(places.is_named_in(&[Piece::Text(format!("{doubled}//x"))]));
    }

    /// `/data/x` is in there too, but nobody means that.
    #[test]
    fn a_path_in_the_copy_is_not_another_one_behind_some_letters() {
        let folder = tempfile::tempdir().expect("folder");
        let project = folder.path().canonicalize().expect("a folder");
        let places = places(&project);
        let inner = format!("lib{}", shown(&project.join("branch/x")));
        assert!(places.leads_back(&[Piece::Text(inner.clone())]));
        if cfg!(windows) {
            // It has a `:`, so nothing in the copy can be called like that.
            return;
        }
        let copy = project.join("copy").join(&inner);
        fs::create_dir_all(copy.parent().expect("a folder")).expect("create");
        fs::write(copy, "").expect("write");
        assert!(!places.leads_back(&[Piece::Text(inner)]));
    }

    /// Windows logs in there only to look, so nobody may even do that.
    #[test]
    fn a_path_on_another_computer_is_known_by_its_text() {
        for path in [
            "//evil.example/share/x",
            r"\\evil.example\share\x",
            r"/\evil.example/share",
            "//?/UNC/evil.example/share/x",
            r"\\.\UNC\evil.example\share\x",
            "--from=//evil.example/share/x",
            r"a=b=\\evil.example\share",
        ] {
            assert!(is_far(OsStr::new(path)), "{path}");
        }
        for path in [
            "https://example.com/a",
            "--from=https://example.com/a",
            "/a//b",
            "//",
            "//c",
            "//d;s/a/b/",
            ".a // 1",
            "// a / b",
            r"\\?\C:\a",
            "//./C:/a",
            r"\d+",
            "",
        ] {
            assert!(!is_far(OsStr::new(path)), "{path}");
        }
    }

    /// Windows understands all of these, and none of them asks another computer.
    #[cfg(windows)]
    #[test]
    fn every_way_to_write_a_path_on_windows_is_understood() {
        let folder = tempfile::tempdir().expect("folder");
        let project = folder.path().canonicalize().expect("a folder");
        let places = places(&project);
        for (text, expected) in [
            (r"PROJECT\branch\x", true),
            (r"PROJECT\data\in\later", false),
            (r"\\?\PROJECT\branch\x", true),
            (r"\\?\PROJECT/branch/x", true),
            (r"\\?\PROJECT\copy\..\branch\x", true),
            (r"\\?\PROJECT\copy\lib", false),
            (r"\\.\PROJECT\branch\x", true),
            (r"\??\PROJECT\branch\x", true),
            ("//?/PROJECT/branch/x", true),
            (r"-f\\?\PROJECT\branch\x", true),
            (r"@\\?\PROJECT\branch\x", true),
            (r"a=\\?\PROJECT\branch\x", true),
            ("-fPROJECT/branch/x", true),
        ] {
            let argument = argument(&project, text);
            assert_eq!(places.leads_back(&argument), expected, "{text}");
        }
        // From the folder of that disk where the program starts.
        let disk = &shown(&project)[..2];
        for (text, expected) in [(r"..\branch\x", true), (r"lib\data\x", false)] {
            let text = format!("{disk}{text}");
            assert_eq!(places.leads_back(&[Piece::Text(text)]), expected);
        }
    }
}
