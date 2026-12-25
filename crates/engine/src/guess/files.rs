//! What the code does with files: opening, reading, writing and finding them. Only the
//! inputs of the step and the files that `uses` names have a size here.

use std::rc::Rc;

use super::Why;
use super::builtin::FEW;
use super::calls::made;
use super::size::{Is as SymbolIs, Size};
use super::value::{Content, Given, TEXT, Value};
use super::walk::{NS, Reader, Res};
use crate::complexity::Kind;

/// The mean line of a text file, in bytes.
pub(super) const LINE: f64 = 50.0;

impl Reader<'_> {
    /// The file that a value stands for, if anybody knows it.
    pub fn content_of(&self, value: &Value) -> Option<Rc<Content>> {
        match value {
            Value::Path(content) | Value::File(content) => content.clone(),
            Value::Text(_, Some(text)) => self.listed(text),
            _ => None,
        }
    }

    pub fn open(&mut self, given: &Given) -> Res<Value> {
        self.work(2e4 * NS);
        let mode = given.text(1, "mode").unwrap_or("r");
        if mode.contains(['w', 'a', 'x']) {
            return Ok(Value::File(None));
        }
        let of = given.get(0, "file").cloned().unwrap_or(Value::None);
        Ok(Value::File(self.content_of(&of)))
    }

    /// The files in a folder. All of them together have what is in the folder.
    fn files_in(&mut self, folder: Option<Rc<Content>>) -> Value {
        let Some(folder) = folder else {
            return Value::items(Size::of(FEW), Value::Path(None), None);
        };
        let whole = folder.lines.clone();
        let groups = self.symbols.add(SymbolIs::Groups { whole, sure: None });
        let members = self.symbols.add(SymbolIs::Members { groups });
        let file = Content {
            lines: Size::symbol(members),
            is_folder: false,
            ..Content::clone(&folder)
        };
        let name = folder.name.clone();
        Value::items(Size::symbol(groups), Value::Path(Some(Rc::new(file))), name)
    }

    /// Nothing if it is no function that this file knows.
    pub fn call_files(&mut self, path: &str, given: &Given) -> Res<Option<Value>> {
        let (module, name) = path.split_once('.').unwrap_or((path, ""));
        let first = given.all.first().cloned().unwrap_or(Value::None);
        Ok(Some(match (module, name) {
            ("pathlib", "Path" | "PurePath" | "PosixPath") => match given.all.len() {
                0 | 1 => Value::Path(self.content_of(&first)),
                _ => self.inside(&first),
            },
            ("pathlib", "Path.cwd" | "Path.home") => Value::Path(None),
            ("os", "path.join") => self.inside(&first),
            (
                "os",
                "path.abspath" | "path.realpath" | "path.normpath" | "fspath" | "path.expanduser",
            ) => first,
            ("os", "path.basename" | "path.dirname" | "path.relpath") => Value::text(),
            ("os", "path.splitext" | "path.split") => {
                Value::Tuple([Value::text(), Value::text()].into())
            }
            ("os", "listdir" | "scandir") => {
                let folder = self.content_of(&first);
                self.files_in(folder)
            }
            ("os", "walk") => {
                let folder = self.content_of(&first);
                let files = self.files_in(folder);
                let item = Value::Tuple([Value::Path(None), Value::VALUE, files].into());
                Value::items(Size::one(), item, None)
            }
            ("glob", "glob" | "iglob") => match self.content_of(&first) {
                Some(folder) => self.files_in(Some(folder)),
                None => self.list(Size::of(FEW), Value::Path(None), None),
            },
            ("shutil", "copy" | "copy2" | "copyfile" | "copytree" | "move" | "copyfileobj") => {
                if let Some(content) = self.content_of(&first) {
                    self.charge(
                        Kind::Save,
                        &content.lines.scaled(LINE * NS),
                        content.name.clone(),
                    );
                }
                Value::Path(None)
            }
            ("tempfile", "NamedTemporaryFile" | "TemporaryFile" | "SpooledTemporaryFile") => {
                Value::File(None)
            }
            ("tempfile", _) => Value::Path(None),
            ("gzip" | "bz2" | "lzma" | "io" | "codecs", "open") => self.open(given)?,
            ("io", "StringIO" | "BytesIO") => match &first {
                Value::Text(size, _) => Value::File(Some(Rc::new(Content {
                    lines: size.scaled(1.0 / LINE),
                    columns: Size::of(5.0),
                    is_folder: false,
                    name: None,
                }))),
                _ => Value::File(None),
            },
            ("io", "TextIOWrapper" | "BufferedReader" | "BufferedWriter") => first,
            ("json", "load") => match self.content_of(&first) {
                Some(content) => self.tree(&content.lines, content.name.clone()),
                None => return self.stop(Why::Holds("this file".to_owned())),
            },
            ("json", "loads") => match &first {
                Value::Text(size, _) if self.symbols.is_large(size) => {
                    let lines = size.scaled(1.0 / LINE);
                    self.tree(&lines, None)
                }
                Value::Unknown(_) if self.is_large(&first) => return self.stop_at_call(path),
                _ => {
                    self.work(2_000.0 * NS);
                    Value::VALUE
                }
            },
            ("json", "dumps" | "dump") => {
                let default = given.named("default").cloned();
                let what = Given::of(first);
                let size = self.through(&what, 60.0, Kind::Loops);
                if let Some(default) = default.filter(Value::is_function) {
                    self.each_call(&size, None, &default, &Given::of(Value::VALUE))?;
                }
                match name {
                    "dumps" => Value::Text(size.scaled(FEW), None),
                    _ => Value::None,
                }
            }
            ("csv", "reader" | "DictReader") => {
                let (lines, _, name) = self.all_of(&first)?;
                self.charge(Kind::Loops, &lines.scaled(500.0 * NS), name.clone());
                Value::items(lines, Value::ROW, name)
            }
            ("csv", "writer" | "DictWriter") => made("csv.writer", Vec::new(), Size::one()),
            ("csv", _) => Value::VALUE,
            _ => return Ok(None),
        }))
    }

    /// Something in a folder.
    fn inside(&mut self, folder: &Value) -> Value {
        let content = self.content_of(folder);
        Value::Path(content.map(|content| {
            Rc::new(Content {
                is_folder: false,
                ..Content::clone(&content)
            })
        }))
    }

    fn tree(&mut self, lines: &Size, name: super::value::Name) -> Value {
        self.charge(Kind::Through, &lines.scaled(LINE * 10.0 * NS), name.clone());
        Value::Tree(lines.clone(), name)
    }

    /// Methods of a path or of an open file.
    pub fn call_on_file(&mut self, of: &Value, name: &str, given: &Given) -> Res<Value> {
        let content = self.content_of(of);
        let first = given.all.first().cloned();
        let is_path = matches!(of, Value::Path(_));
        self.work(200.0 * NS);
        Ok(match name {
            "read" | "read_text" | "read_bytes" | "readlines" => {
                if let Some(count) = first.as_ref().and_then(Value::exact).filter(|_| !is_path) {
                    return Ok(Value::Text(Size::of(count.max(0.0)), None));
                }
                let Some(content) = content else {
                    return self.stop(Why::Holds("this file".to_owned()));
                };
                let size = content.lines.scaled(LINE);
                self.charge(Kind::Through, &size.scaled(NS), content.name.clone());
                match name {
                    "readlines" => {
                        self.list(content.lines.clone(), Value::text(), content.name.clone())
                    }
                    _ => Value::Text(size, None),
                }
            }
            "readline" => Value::Text(Size::of(TEXT), None),
            "write" | "write_text" | "write_bytes" | "writelines" => {
                let what = Given::of(first.unwrap_or(Value::None));
                self.through(&what, 1.5, Kind::Save);
                Value::VALUE
            }
            "open" => {
                let mode = given.text(0, "mode").unwrap_or("r").to_owned();
                match mode.contains(['w', 'a', 'x']) {
                    true => Value::File(None),
                    false => Value::File(content),
                }
            }
            "iterdir" | "glob" | "rglob" | "walk" => self.files_in(content),
            "joinpath" => self.inside(of),
            "resolve" | "absolute" | "expanduser" => of.clone(),
            "with_suffix" | "with_name" | "with_stem" | "relative_to" => Value::Path(None),
            "as_posix" | "as_uri" => Value::Path(content),
            "exists" | "is_file" | "is_dir" | "mkdir" | "unlink" | "rmdir" | "stat" | "touch"
            | "rename" | "replace" | "chmod" | "match" | "is_absolute" | "close" | "flush"
            | "seek" | "tell" | "truncate" | "fileno" | "isatty" | "seekable" | "readable"
            | "writable" => Value::VALUE,
            // What is in there was written by the step itself.
            "getvalue" | "getbuffer" => self.unknown_large("getvalue"),
            _ => return self.stop_at_call(name),
        })
    }
}
