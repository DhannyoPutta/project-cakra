//! JSON as it comes out of a file, piece by piece, so that a very large one never has to be in the
//! memory. It says what it meets to whoever listens, and where the file stops being JSON.

use serde::{Deserialize, Serialize};

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub(super) enum Kind {
    Object,
    List,
    Text,
    Number,
    YesNo,
    Null,
    /// A line that is no JSON, in a file with one value in each line.
    Broken,
}

/// What to do after something was heard.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Next {
    On,
    Stop,
    /// Past all of what was just opened, which ends before this byte.
    To(u64),
}

/// Texts and keys come as they are in the file, without their quotes, and long ones are cut.
pub(super) trait Hear {
    fn key(&mut self, at: u64, raw: &[u8]);
    fn open(&mut self, at: u64, is_list: bool) -> Next;
    fn close(&mut self, end: u64) -> Next;
    fn plain(&mut self, at: u64, end: u64, kind: Kind, raw: &[u8]) -> Next;
    /// A line that is no JSON. What was open in it is over.
    fn broken(&mut self, at: u64, end: u64, why: &'static str) -> Next;
}

/// Where the file is no JSON any more.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize)]
pub(super) struct Broken {
    pub at: u64,
    pub why: &'static str,
}

pub(super) const FOLLOWS: &str = "something follows after the end";

/// So much of a text is kept.
pub(super) const LONGEST: usize = 4000;

/// How the values of a file stand, if it has more than one.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub(super) enum Mode {
    /// There is only one.
    One,
    /// None goes on in the next line.
    Lines,
    /// One after the other, over as many lines as they need.
    Many,
}

/// Nobody means more branches in each other than that.
const DEEPEST: usize = 1000;

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Want {
    Value,
    ValueOrEnd,
    Key,
    KeyOrEnd,
    Colon,
    CommaOrEnd,
    /// The value is over.
    Nothing,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum Token {
    None,
    Text { is_key: bool, is_escaped: bool },
    Bare,
}

pub(super) struct Parser {
    /// The next byte that it wants.
    pub at: u64,
    /// Where the value began that is not inside of another one.
    pub began: u64,
    /// For each open one, whether it is a list.
    open: Vec<bool>,
    want: Want,
    token: Token,
    raw: Vec<u8>,
    token_at: u64,
    mode: Mode,
    /// Whether a value goes on in the next line.
    pub has_breaks: bool,
    /// Where the last value ended that is not inside of another one.
    pub ended: u64,
    /// So much of a text is kept.
    longest: usize,
}

impl Parser {
    pub fn new(at: u64, mode: Mode) -> Self {
        Self {
            at,
            began: at,
            open: Vec::new(),
            want: Want::Value,
            token: Token::None,
            raw: Vec::new(),
            token_at: at,
            mode,
            has_breaks: false,
            ended: at,
            longest: LONGEST,
        }
    }

    /// Long texts are kept up to there.
    pub fn with_longest(mut self, longest: usize) -> Self {
        self.longest = longest;
        self
    }

    /// Begins again at the next line.
    pub fn again(&mut self, at: u64) {
        *self = Self::new(at, self.mode).with_longest(self.longest);
    }

    /// Inside of something that began before, right before one of its children.
    pub fn inside(at: u64, is_list: bool, is_first: bool) -> Self {
        let mut parser = Self::new(at, Mode::One);
        parser.open.push(is_list);
        parser.want = match (is_list, is_first) {
            (true, true) => Want::ValueOrEnd,
            (true, false) => Want::Value,
            (false, true) => Want::KeyOrEnd,
            (false, false) => Want::Key,
        };
        parser
    }

    /// Takes the bytes from `at` on. If it does not take all of them, `at` says from where on it
    /// wants more.
    pub fn feed(&mut self, piece: &[u8], hear: &mut dyn Hear) -> Result<Next, Broken> {
        let base = self.at;
        let mut i = 0;
        while let Some(&byte) = piece.get(i) {
            self.at = base + i as u64;
            let next = match self.token {
                Token::Text {
                    is_key,
                    is_escaped: true,
                } => {
                    self.keep(&[byte]);
                    self.token = Token::Text {
                        is_key,
                        is_escaped: false,
                    };
                    i += 1;
                    Next::On
                }
                Token::Text { is_key, .. } => {
                    let end = piece[i..]
                        .iter()
                        .position(|byte| matches!(byte, b'"' | b'\\' | b'\n'));
                    let end = end.map_or(piece.len(), |end| i + end);
                    self.keep(&piece[i..end]);
                    i = end + 1;
                    match piece.get(end) {
                        None => Next::On,
                        Some(b'"') => {
                            self.at = base + i as u64;
                            self.end_text(is_key, hear)
                        }
                        Some(b'\\') => {
                            self.keep(b"\\");
                            self.token = Token::Text {
                                is_key,
                                is_escaped: true,
                            };
                            Next::On
                        }
                        Some(_) => {
                            self.at = base + end as u64;
                            return Err(self.broken("a text has no end"));
                        }
                    }
                }
                Token::Bare => {
                    let end = piece[i..].iter().position(|byte| !is_bare(*byte));
                    let end = end.map_or(piece.len(), |end| i + end);
                    self.keep(&piece[i..end]);
                    i = end;
                    self.at = base + i as u64;
                    match end < piece.len() {
                        true => self.end_bare(hear)?,
                        false => Next::On,
                    }
                }
                Token::None => {
                    i += 1;
                    match byte {
                        b'\n' if !self.is_between() => {
                            if self.mode == Mode::Lines {
                                return Err(self.broken("it ends too early"));
                            }
                            self.has_breaks = true;
                            Next::On
                        }
                        b' ' | b'\t' | b'\r' | b'\n' => Next::On,
                        _ => {
                            let next = self.sign(byte, hear)?;
                            if self.token == Token::Bare {
                                i -= 1;
                            }
                            next
                        }
                    }
                }
            };
            match next {
                Next::On => {}
                Next::Stop => {
                    self.at = base + i as u64;
                    return Ok(Next::Stop);
                }
                Next::To(to) => {
                    self.open.pop();
                    // Never back, whatever somebody says.
                    let to = to.max(base + i as u64);
                    self.after_value(to);
                    if to > base + piece.len() as u64 {
                        self.at = to;
                        return Ok(Next::On);
                    }
                    i = (to - base) as usize;
                }
            }
        }
        self.at = base + piece.len() as u64;
        Ok(Next::On)
    }

    /// The file is over.
    pub fn finish(&mut self, hear: &mut dyn Hear) -> Result<(), Broken> {
        if self.token == Token::Bare {
            self.end_bare(hear)?;
        }
        match self.is_between() {
            true => Ok(()),
            false => Err(self.broken("it ends too early")),
        }
    }

    /// Whether nothing is open.
    fn is_between(&self) -> bool {
        self.open.is_empty() && self.token == Token::None
    }

    fn broken(&self, why: &'static str) -> Broken {
        Broken { at: self.at, why }
    }

    fn keep(&mut self, more: &[u8]) {
        let room = self.longest.saturating_sub(self.raw.len());
        self.raw.extend(&more[..more.len().min(room)]);
    }

    fn begin(&mut self, token: Token) {
        self.token = token;
        self.token_at = self.at;
        self.raw.clear();
    }

    fn after_value(&mut self, end: u64) {
        if self.open.is_empty() {
            self.ended = end;
        }
        self.want = match self.open.is_empty() {
            true => Want::Nothing,
            false => Want::CommaOrEnd,
        };
    }

    fn sign(&mut self, byte: u8, hear: &mut dyn Hear) -> Result<Next, Broken> {
        if self.want == Want::Nothing {
            if self.mode == Mode::One {
                return Err(self.broken(FOLLOWS));
            }
            // Some programs write several values without a new line between them.
            self.want = Want::Value;
        }
        let is_value = matches!(self.want, Want::Value | Want::ValueOrEnd);
        if is_value && self.open.is_empty() {
            self.began = self.at;
        }
        match byte {
            b'{' | b'[' if is_value => {
                if self.open.len() >= DEEPEST {
                    return Err(self.broken("there are too many branches in each other"));
                }
                let is_list = byte == b'[';
                self.open.push(is_list);
                self.want = if is_list {
                    Want::ValueOrEnd
                } else {
                    Want::KeyOrEnd
                };
                Ok(hear.open(self.at, is_list))
            }
            b'"' if is_value || matches!(self.want, Want::Key | Want::KeyOrEnd) => {
                self.begin(Token::Text {
                    is_key: !is_value,
                    is_escaped: false,
                });
                Ok(Next::On)
            }
            b'}' | b']' => {
                let can = matches!(
                    self.want,
                    Want::CommaOrEnd | Want::ValueOrEnd | Want::KeyOrEnd
                );
                if !can || self.open.last() != Some(&(byte == b']')) {
                    return Err(self.broken("a bracket ends what did not begin"));
                }
                self.open.pop();
                self.after_value(self.at + 1);
                Ok(hear.close(self.at + 1))
            }
            b',' if self.want == Want::CommaOrEnd => {
                self.want = match self.open.last() {
                    Some(true) => Want::Value,
                    _ => Want::Key,
                };
                Ok(Next::On)
            }
            b':' if self.want == Want::Colon => {
                self.want = Want::Value;
                Ok(Next::On)
            }
            _ if is_value && is_bare(byte) => {
                self.begin(Token::Bare);
                Ok(Next::On)
            }
            _ => Err(self.broken(match self.want {
                Want::Colon => "a `:` is missing",
                Want::CommaOrEnd => "a `,` is missing",
                Want::Key | Want::KeyOrEnd => "the name of a field is missing",
                _ => "a value is missing",
            })),
        }
    }

    fn end_text(&mut self, is_key: bool, hear: &mut dyn Hear) -> Next {
        self.token = Token::None;
        if is_key {
            self.want = Want::Colon;
            hear.key(self.token_at, &self.raw);
            return Next::On;
        }
        self.after_value(self.at);
        hear.plain(self.token_at, self.at, Kind::Text, &self.raw)
    }

    fn end_bare(&mut self, hear: &mut dyn Hear) -> Result<Next, Broken> {
        self.token = Token::None;
        let kind = match &self.raw[..] {
            b"true" | b"false" => Kind::YesNo,
            b"null" => Kind::Null,
            // Python writes them, although they are not in the rules.
            b"NaN" | b"Infinity" | b"-Infinity" => Kind::Number,
            raw if number_of(raw).is_some() => Kind::Number,
            _ => {
                return Err(Broken {
                    at: self.token_at,
                    why: "this is no value",
                });
            }
        };
        self.after_value(self.at);
        Ok(hear.plain(self.token_at, self.at, kind, &self.raw))
    }
}

fn is_bare(byte: u8) -> bool {
    byte.is_ascii_alphanumeric() || matches!(byte, b'-' | b'+' | b'.')
}

pub(super) fn number_of(raw: &[u8]) -> Option<f64> {
    let digits = raw.strip_prefix(b"-").unwrap_or(raw);
    // What `parse` takes and JSON does not, such as `inf`, `+1` and `.5`.
    if !digits.first()?.is_ascii_digit() || raw.len() >= LONGEST {
        return None;
    }
    std::str::from_utf8(raw).ok()?.parse().ok()
}

/// The words of a text or a key as somebody reads them. One that is cut can end in the middle of a
/// letter, and that one is left out.
pub(super) fn words_of(raw: &[u8], is_cut: bool) -> String {
    // The longest way to write one letter is `\ud83d\ude00`.
    let fewer = if is_cut { 11.min(raw.len()) } else { 0 };
    let words = (0..=fewer).find_map(|fewer| {
        let raw = &raw[..raw.len() - fewer];
        let quoted = [b"\"", raw, b"\""].concat();
        serde_json::from_slice(&quoted).ok()
    });
    // One that has something wrong in it shows as it is.
    words.unwrap_or_else(|| lossy(raw, is_cut))
}

pub(super) fn lossy(raw: &[u8], is_cut: bool) -> String {
    let mut words = String::from_utf8_lossy(raw).into_owned();
    if is_cut && words.ends_with('\u{fffd}') {
        words.pop();
    }
    words
}
