//! Looking closer at one file: what it is, and the part of it that somebody wants to see. Only
//! that part is read, and what needs all of a large file says so before.
//!
//! Each format is a [`Reader`] in the list below. All of them share a few shapes, and the app has
//! one screen for each shape. The files can come from anyone, so a reader believes no number in
//! them: not how long something is, and not where it is.

use std::any::Any;
use std::io::Read;
use std::path::PathBuf;
use std::sync::atomic::{AtomicBool, Ordering};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};
use std::time::SystemTime;

use serde::Serialize;
use serde::de::DeserializeOwned;
use serde_json::{Value, json};

use crate::approval::visible;
use crate::complexity::{Amount, Grade};
use crate::things::Thing;

mod bytes;
mod chains;
mod fasta;
mod fastq;
mod folds;
mod json;
mod letters;
mod lines;
mod marks;
mod mmcif;
mod molecule;
mod nifti;
mod npy;
mod obj;
mod pdb;
mod picture;
mod plane;
mod ply;
mod sam;
mod space;
mod stl;
mod strip;
mod tree;
mod xyz;

/// How one moves through it.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
#[serde(rename_all = "snake_case")]
pub enum Shape {
    /// One picture, which the app decodes itself.
    Picture,
    /// Anything measured one after the other, along one line.
    Strip,
    /// One line of letters, with rows below it.
    Letters,
    /// Text, from line to line.
    Lines,
    /// Branches.
    Tree,
    /// Numbers in two directions.
    Plane,
    /// Around it.
    Space,
    /// Nobody knows what it is.
    Bytes,
}

/// Whether a file is of a format.
enum Is {
    /// And how one sees that.
    Sure(&'static str),
    /// Somebody could want to read it like that.
    Maybe,
    No,
}

/// One format.
struct Reader {
    kind: &'static str,
    /// As in "it is …".
    words: &'static str,
    shape: Shape,
    is: fn(&Thing) -> Is,
    /// What the app has to know before it asks for a part, such as how long it is.
    about: fn(&Look<'_>) -> Result<Value, No>,
    /// The part that `ask` wants.
    read: fn(&Look<'_>) -> Result<Value, No>,
}

/// The first one that is sure has it.
const READERS: &[Reader] = &[
    picture::READER,
    strip::WAV,
    // Its start is words, and it is not text.
    strip::EDF,
    strip::SIGNAL_NUMBERS,
    tree::READER,
    fasta::READER,
    fastq::READER,
    sam::READER,
    marks::VCF,
    marks::GFF,
    marks::BED,
    npy::READER,
    nifti::READER,
    pdb::READER,
    mmcif::READER,
    ply::READER,
    stl::READER,
    obj::READER,
    xyz::READER,
    lines::READER,
    bytes::READER,
];

/// Why there is no answer.
#[derive(Debug, PartialEq, Eq)]
pub enum No {
    /// So many bytes have to be read for it, and nobody said yes to that yet.
    Heavy(u64),
    Wrong(String),
}

impl From<String> for No {
    fn from(why: String) -> Self {
        Self::Wrong(why)
    }
}

/// One question about a file.
pub(crate) struct Look<'a> {
    pub thing: &'a Thing,
    /// What the reader understands, from the app.
    pub ask: Value,
    /// Whether the user knows how much there is to read.
    pub knows: bool,
    stop: &'a AtomicBool,
}

/// So much goes through the memory at once.
const PIECE: usize = 1024 * 1024;

impl Look<'_> {
    /// The question in the words of the reader.
    pub fn asked<T: DeserializeOwned>(&self) -> Result<T, No> {
        T::deserialize(&self.ask).map_err(|error| No::Wrong(error.to_string()))
    }

    pub fn wrong(&self, why: &str) -> No {
        No::Wrong(format!("`{}` {why}", visible(&self.thing.called)))
    }

    /// Whoever reads much asks from time to time whether somebody still waits for it.
    pub fn go_on(&self) -> Result<(), No> {
        match self.stop.load(Ordering::SeqCst) {
            true => Err(No::Wrong("nobody waits for it any more".to_owned())),
            false => Ok(()),
        }
    }

    /// Before so many bytes are read. It asks if that is more than light work.
    pub fn may_read(&self, bytes: u64) -> Result<(), No> {
        let amount = Amount {
            bytes: bytes as f64,
            ..Amount::default()
        };
        match self.knows || amount.grade() == Grade::Light {
            true => Ok(()),
            false => Err(No::Heavy(bytes)),
        }
    }

    /// Goes through the file from there on, piece by piece. `tell` says whether to go on.
    pub fn each(
        &self,
        from: u64,
        tell: &mut dyn FnMut(&[u8]) -> Result<bool, No>,
    ) -> Result<(), No> {
        use std::io::{Seek, SeekFrom};
        let trouble = |error: &std::io::Error| No::Wrong(self.thing.trouble(error));
        let mut file = self.thing.file()?;
        file.seek(SeekFrom::Start(from))
            .map_err(|error| trouble(&error))?;
        let mut piece = vec![0; PIECE];
        loop {
            self.go_on()?;
            let read = file.read(&mut piece).map_err(|error| trouble(&error))?;
            if read == 0 || !tell(&piece[..read])? {
                return Ok(());
            }
        }
    }

    /// What is worked out once for a file and asked for often, such as a summary of all of it.
    /// `bytes` says how much memory it takes. When the file changes, it is made again.
    pub fn kept<T: Any + Send + Sync>(
        &self,
        what: &'static str,
        bytes: fn(&T) -> usize,
        make: impl FnOnce() -> Result<T, No>,
    ) -> Result<Arc<T>, No> {
        let of = self.of(what);
        if let Some(known) = self.known(what) {
            return Ok(known);
        }
        let made = Arc::new(make()?);
        kept_now().add(of, bytes(&made), made.clone());
        Ok(made)
    }

    /// The same, if somebody asked for it before.
    pub fn known<T: Any + Send + Sync>(&self, what: &'static str) -> Option<Arc<T>> {
        kept_now().take(&self.of(what))?.downcast::<T>().ok()
    }

    fn of(&self, what: &'static str) -> Of {
        Of {
            path: self.thing.path.clone(),
            changed: self.thing.changed,
            bytes: self.thing.bytes,
            what,
        }
    }
}

/// What was worked out for which file.
#[derive(Clone, PartialEq, Eq)]
struct Of {
    path: PathBuf,
    changed: Option<SystemTime>,
    bytes: u64,
    what: &'static str,
}

struct One {
    of: Of,
    bytes: usize,
    made: Arc<dyn Any + Send + Sync>,
}

/// The ones that were asked for last, up to so many bytes together. The newest one is the last.
struct Kept(Vec<One>);

const MOST_KEPT: usize = 256 * 1024 * 1024;

static KEPT: Mutex<Kept> = Mutex::new(Kept(Vec::new()));

fn kept_now() -> MutexGuard<'static, Kept> {
    KEPT.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Kept {
    fn take(&mut self, of: &Of) -> Option<Arc<dyn Any + Send + Sync>> {
        let at = self.0.iter().position(|one| one.of == *of)?;
        let one = self.0.remove(at);
        let made = Arc::clone(&one.made);
        self.0.push(one);
        Some(made)
    }

    fn add(&mut self, of: Of, bytes: usize, made: Arc<dyn Any + Send + Sync>) {
        // An older version of the same file is of no use to anybody.
        self.0
            .retain(|one| one.of.path != of.path || one.of.what != of.what);
        self.0.push(One { of, bytes, made });
        let mut all: usize = self.0.iter().map(|one| one.bytes).sum();
        // The newest one stays, or each question about its file would read all of it again.
        while all > MOST_KEPT && self.0.len() > 1 {
            all -= self.0.remove(0).bytes;
        }
    }
}

/// What a file is and how one can look at it.
pub fn about(
    thing: &Thing,
    read_as: Option<&str>,
    knows: bool,
    stop: &AtomicBool,
) -> Result<Value, No> {
    let (reader, why) = reader_of(thing, read_as)?;
    let look = Look {
        thing,
        ask: Value::Null,
        knows,
        stop,
    };
    let can = READERS.iter();
    let can = can.filter(|one| one.kind == reader.kind || !matches!((one.is)(thing), Is::No));
    let can = can.map(|one| json!({ "kind": one.kind, "words": one.words }));
    Ok(json!({
        "kind": reader.kind,
        "words": reader.words,
        "shape": reader.shape,
        "why": why,
        "bytes": thing.bytes,
        "can": can.collect::<Vec<_>>(),
        "about": (reader.about)(&look)?,
    }))
}

/// The kind of a file and how one moves through it, by its start alone.
pub fn seems(thing: &Thing) -> Result<(&'static str, Shape), No> {
    let (reader, _) = reader_of(thing, None)?;
    Ok((reader.kind, reader.shape))
}

/// A part of a file, in the way of its format.
pub fn read(
    thing: &Thing,
    read_as: Option<&str>,
    ask: Value,
    knows: bool,
    stop: &AtomicBool,
) -> Result<Value, No> {
    let (reader, _) = reader_of(thing, read_as)?;
    (reader.read)(&Look {
        thing,
        ask,
        knows,
        stop,
    })
}

/// Who reads it, and why that one. The user can say it, because a file can look like another.
fn reader_of(thing: &Thing, read_as: Option<&str>) -> Result<(&'static Reader, &'static str), No> {
    if let Some(wanted) = read_as {
        let reader = READERS.iter().find(|one| one.kind == wanted);
        let reader =
            reader.ok_or_else(|| No::Wrong(format!("nothing here reads `{}`", visible(wanted))))?;
        return Ok((reader, "you chose it"));
    }
    let sure = READERS.iter().find_map(|one| match (one.is)(thing) {
        Is::Sure(why) => Some((one, why)),
        Is::Maybe | Is::No => None,
    });
    Ok(sure.expect("anything is bytes"))
}

/// Whether a file begins like text, which all formats of text share. A sign of two or more bytes
/// can be cut at the end of what was read.
fn is_text(thing: &Thing) -> bool {
    let start = &thing.start[..];
    let is_cut = |error: std::str::Utf8Error| error.error_len().is_none();
    !start.contains(&0) && std::str::from_utf8(start).err().is_none_or(is_cut)
}

#[cfg(test)]
pub(crate) mod testing {
    use super::*;
    use crate::things::Place;
    use crate::things::tests::folder;

    /// A question about a file with this name and content.
    pub(crate) fn ask(name: &str, content: &[u8], ask: Value) -> Result<Value, No> {
        with(name, content, |thing| {
            read(thing, None, ask, false, &AtomicBool::new(false))
        })
    }

    /// What it is.
    pub(crate) fn seen(name: &str, content: &[u8]) -> Value {
        with(name, content, |thing| {
            about(thing, None, false, &AtomicBool::new(false)).expect("it is something")
        })
    }

    fn with<T>(name: &str, content: &[u8], look: impl FnOnce(&Thing) -> T) -> T {
        let folder = folder(&[(name, content)]);
        let place = Place::Folder(folder.path().to_owned());
        look(&Thing::open(&place, Some(name), "all").expect("a file"))
    }
}

#[cfg(test)]
mod tests {
    use std::cell::Cell;

    use super::testing::{ask, seen};
    use super::*;
    use crate::things::Place;
    use crate::things::tests::folder;

    #[test]
    fn a_file_is_what_is_in_it_and_not_what_its_name_says() {
        let png = seen("photo.txt", b"\x89PNG\r\n\x1a\nmore");
        assert_eq!(
            (&png["kind"], &png["shape"]),
            (&json!("picture"), &json!("picture"))
        );
        assert_eq!(png["why"], "it begins like one");
        let odd = seen("photo.png", b"\0\x01\x02");
        assert_eq!((&odd["kind"], &odd["bytes"]), (&json!("bytes"), &json!(3)));
        assert_eq!(seen("empty", b"")["kind"], "bytes");
    }

    #[test]
    fn the_user_can_say_what_it_is() {
        let folder = folder(&[("a.png", b"\x89PNG\r\n\x1a\n")]);
        let place = Place::Folder(folder.path().to_owned());
        let thing = Thing::open(&place, Some("a.png"), "all").expect("a file");
        let stop = AtomicBool::new(false);
        let as_bytes = about(&thing, Some("bytes"), false, &stop).expect("bytes");
        assert_eq!(as_bytes["why"], "you chose it");
        let can = as_bytes["can"].as_array().expect("a list");
        let can: Vec<&Value> = can.iter().map(|one| &one["kind"]).collect();
        assert_eq!(can, ["picture", "bytes"]);
        let no = about(&thing, Some("song"), false, &stop).expect_err("no such reader");
        assert_eq!(no, No::Wrong("nothing here reads `song`".to_owned()));
    }

    #[test]
    fn what_was_worked_out_last_stays_however_large_it_is() {
        let of = |what| Of {
            path: PathBuf::from("a"),
            changed: None,
            bytes: 1,
            what,
        };
        let mut kept = Kept(Vec::new());
        kept.add(of("small"), 1, Arc::new(1));
        kept.add(of("large"), MOST_KEPT + 1, Arc::new(2));
        assert!(kept.take(&of("large")).is_some());
        assert!(kept.take(&of("small")).is_none());
        kept.add(of("small"), 1, Arc::new(1));
        assert!(kept.take(&of("large")).is_none());
    }

    #[test]
    fn some_bytes_of_anything_can_be_read() {
        let got = ask("odd", b"\0abcdef", json!({ "from": 2, "most": 3 })).expect("bytes");
        assert_eq!(got, json!({ "from": 2, "base64": "YmNk" }));
        let end = ask("odd", b"\0abc", json!({ "from": 90, "most": 3 })).expect("nothing");
        assert_eq!(end["base64"], "");
        ask("odd", b"\0", json!({ "from": -1 })).expect_err("no such place");
    }

    #[test]
    fn what_is_worked_out_is_kept_until_the_file_changes() {
        let folder = folder(&[("a", b"one")]);
        let place = Place::Folder(folder.path().to_owned());
        let made = Cell::new(0);
        let stop = AtomicBool::new(false);
        let count = || {
            let thing = Thing::open(&place, Some("a"), "all").expect("a file");
            let look = Look {
                thing: &thing,
                ask: Value::Null,
                knows: false,
                stop: &stop,
            };
            let kept = look.kept(
                "test",
                |_: &usize| 8,
                || {
                    made.set(made.get() + 1);
                    Ok(thing.bytes as usize)
                },
            );
            *kept.expect("it")
        };
        assert_eq!((count(), count(), made.get()), (3, 3, 1));
        std::fs::write(folder.path().join("a"), b"longer").expect("write");
        assert_eq!((count(), made.get()), (6, 2));
    }

    /// `LOOK_AT=file ASK='{…}' cargo test --release -p cakrawala-engine --lib how_long -- --ignored
    /// --nocapture` says how long the core needs for a real file. All questions are asked twice.
    #[test]
    #[ignore = "it needs a large file"]
    fn how_long_it_takes() {
        let file = PathBuf::from(std::env::var("LOOK_AT").expect("LOOK_AT is a file"));
        let asks = std::env::var("ASK").expect("ASK is what to ask, one in each line");
        let thing = Thing::open(&Place::Alone(file), None, "it").expect("a file");
        let stop = AtomicBool::new(false);
        let watch = std::time::Instant::now();
        let kind = about(&thing, None, true, &stop).expect("something")["kind"].clone();
        println!("{kind}: {:?}", watch.elapsed());
        for ask in asks.lines().chain(asks.lines()) {
            let watch = std::time::Instant::now();
            let got = read(&thing, None, ask.parse().expect("JSON"), true, &stop);
            let got = got.expect("an answer").to_string();
            println!("{ask}: {:?}, {} bytes", watch.elapsed(), got.len());
        }
    }

    #[test]
    fn a_lot_to_read_asks_first() {
        let folder = folder(&[("a", b"one")]);
        let place = Place::Folder(folder.path().to_owned());
        let thing = Thing::open(&place, Some("a"), "all").expect("a file");
        let stop = AtomicBool::new(false);
        let look = |knows| Look {
            thing: &thing,
            ask: Value::Null,
            knows,
            stop: &stop,
        };
        let much = 1 << 50;
        assert_eq!(look(false).may_read(3), Ok(()));
        assert_eq!(look(false).may_read(much), Err(No::Heavy(much)));
        assert_eq!(look(true).may_read(much), Ok(()));
        stop.store(true, Ordering::SeqCst);
        look(true)
            .each(0, &mut |_| Ok(true))
            .expect_err("nobody waits");
    }
}
