//! Takes the user's passwords out of what a program said, before anybody sees it.

use std::io::{self, Read, Write};

use base64::Engine as _;
use base64::prelude::BASE64_STANDARD;

/// What stands there instead.
const HIDDEN: &[u8] = b"***";
/// A shorter password is left where it stands without its user. It would be found
/// inside ordinary words, and those would then tell what it is. The same goes for a user
/// without a password.
const SHORTEST: usize = 4;
/// How much of a file to have in memory at once.
const PIECE: usize = 64 * 1024;

/// What nobody may see. It is found in anything, not only in text.
pub(crate) struct Secrets {
    /// The longest first, because the longest one that fits wins.
    all: Vec<Vec<u8>>,
    /// Whether the first letter of one of them starts with this byte.
    starts: [bool; 256],
    /// The same for a text in any form. Nearly every place in a text is done with this
    /// one look.
    may_start: [bool; 256],
}

impl Secrets {
    /// What these addresses, such as `http://user:password@proxy:3128`, keep secret.
    pub fn in_addresses(addresses: impl IntoIterator<Item = Vec<u8>>) -> Self {
        let mut all: Vec<Vec<u8>> = addresses
            .into_iter()
            .flat_map(|address| secrets_in(&address))
            .collect();
        all.sort_by_key(|secret| std::cmp::Reverse(secret.len()));
        all.dedup();
        let (mut starts, mut may_start) = ([false; 256], [false; 256]);
        // Any letter can be written with `%`, and the first byte of an ordinary letter
        // is a zero if the small byte is last.
        may_start[usize::from(b'%')] = true;
        may_start[0] = true;
        for secret in &all {
            starts[usize::from(secret[0])] = true;
            may_start[usize::from(secret[0])] = true;
            let text = String::from_utf8_lossy(secret);
            let first = text.encode_utf16().next().unwrap_or_default();
            for byte in first.to_le_bytes() {
                may_start[usize::from(byte)] = true;
            }
        }
        Self {
            all,
            starts,
            may_start,
        }
    }

    pub fn is_empty(&self) -> bool {
        self.all.is_empty()
    }

    /// The text without them. It does not matter which letters are written as `%` and
    /// a number.
    pub fn hide(&self, text: &str) -> String {
        String::from_utf8_lossy(&self.hide_bytes(text.as_bytes())).into_owned()
    }

    pub fn hide_bytes(&self, text: &[u8]) -> Vec<u8> {
        let mut shown = Vec::new();
        // Writing to memory does not fail.
        let _ = self.write(text, text.len(), &mut shown);
        shown
    }

    /// The same for a file of any size. All other bytes stay as they are.
    pub fn copy(&self, from: &mut impl Read, to: &mut impl Write) -> io::Result<()> {
        // Three letters for each byte, if all are written with `%`, and two bytes for
        // each of those letters.
        let longest = self.all.first().map_or(0, Vec::len) * 6;
        let mut held = Vec::new();
        loop {
            let read = from.by_ref().take(PIECE as u64).read_to_end(&mut held)?;
            // What starts later could go on in the next piece, so it waits for that.
            let until = match read {
                0 => held.len(),
                _ => held.len().saturating_sub(longest),
            };
            let done = self.write(&held, until, to)?;
            held.drain(..done);
            if read == 0 {
                return Ok(());
            }
        }
    }

    /// Writes everything that starts before `until`, and returns where the rest is.
    fn write(&self, text: &[u8], until: usize, to: &mut impl Write) -> io::Result<usize> {
        let (mut at, mut written) = (0, 0);
        while at < until {
            let found = match self.may_start[usize::from(text[at])] {
                true => self.find_at(&text[at..]),
                false => None,
            };
            match found {
                Some((length, form)) => {
                    to.write_all(&text[written..at])?;
                    to.write_all(form.hidden())?;
                    at += length;
                    written = at;
                }
                // Only one byte, because `%de` can also be a `%` before a secret.
                None => at += 1,
            }
        }
        to.write_all(&text[written..at])?;
        Ok(at)
    }

    /// How long the secret is with which the text starts, if it does, and in which form.
    fn find_at(&self, text: &[u8]) -> Option<(usize, Form)> {
        FORMS.into_iter().find_map(|form| {
            let (first, _) = form.letter(text)?;
            if !self.starts[usize::from(first.bytes[0])] {
                return None;
            }
            let mut all = self.all.iter();
            all.find_map(|secret| Some((form.length_of(secret, text)?, form)))
        })
    }
}

/// How a program writes its letters.
#[derive(Clone, Copy, PartialEq, Eq)]
enum Form {
    /// As nearly all do. An ordinary letter is one byte.
    Utf8,
    /// Two bytes for each, as some programs do on Windows. The small byte is first.
    Utf16Little,
    /// The same with the small byte last.
    Utf16Big,
}

const FORMS: [Form; 3] = [Form::Utf8, Form::Utf16Little, Form::Utf16Big];

impl Form {
    /// `HIDDEN`, so that the text after it can still be read.
    fn hidden(self) -> &'static [u8] {
        match self {
            Self::Utf8 => HIDDEN,
            Self::Utf16Little => b"*\0*\0*\0",
            Self::Utf16Big => b"\0*\0*\0*",
        }
    }

    /// How many bytes the secret takes at the start of the text, if it is there.
    fn length_of(self, secret: &[u8], text: &[u8]) -> Option<usize> {
        let (mut left, mut at) = (secret, 0);
        while !left.is_empty() {
            let (letter, length) = self.letter(text.get(at..)?)?;
            left = left.strip_prefix(letter.as_bytes())?;
            at += length;
        }
        Some(at)
    }

    /// The first letter of a text, and how many bytes it takes there.
    fn letter(self, text: &[u8]) -> Option<(Letter, usize)> {
        if self == Self::Utf8 {
            let (byte, length) = letter(text.first().map(|_| text)?);
            return Some((Letter::of_byte(byte), length));
        }
        let unit = |place: usize| {
            let bytes = text.get(place * 2..place * 2 + 2)?;
            let bytes = [bytes[0], bytes[1]];
            Some(match self {
                Self::Utf16Big => u16::from_be_bytes(bytes),
                _ => u16::from_le_bytes(bytes),
            })
        };
        // With `%`, three of them can stand for one byte, as in `letter`.
        let three = || Some([unit(0)?, unit(1)?, unit(2)?]);
        let three = three().and_then(|three| {
            let byte = |unit| u8::try_from(unit).ok();
            Some([byte(three[0])?, byte(three[1])?, byte(three[2])?])
        });
        if let Some((byte, 3)) = three.map(|three| letter(&three)) {
            return Some((Letter::of_byte(byte), 6));
        }
        let units = [unit(0), unit(1)].into_iter().map_while(|unit| unit);
        let found = char::decode_utf16(units).next()?.ok()?;
        let mut bytes = [0; 4];
        let length = found.encode_utf8(&mut bytes).len();
        Some((Letter { bytes, length }, found.len_utf16() * 2))
    }
}

/// One letter as a secret has it: in UTF-8, or a byte that is no letter alone.
struct Letter {
    bytes: [u8; 4],
    length: usize,
}

impl Letter {
    fn of_byte(byte: u8) -> Self {
        let bytes = [byte, 0, 0, 0];
        Self { bytes, length: 1 }
    }

    fn as_bytes(&self) -> &[u8] {
        &self.bytes[..self.length]
    }
}

/// The whole address, its user with the password, and the password, each as it is
/// written and as it is meant. Nothing if it has neither: then it is no secret, and
/// helps to see what went wrong.
fn secrets_in(address: &[u8]) -> Vec<Vec<u8>> {
    let start = address.windows(3).position(|part| part == b"://");
    let rest = &address[start.map_or(0, |at| at + 3)..];
    let Some(end) = rest.iter().rposition(|byte| *byte == b'@') else {
        return Vec::new();
    };
    let user = &rest[..end];
    let colon = user.iter().position(|byte| *byte == b':');
    let (name, password) = match colon {
        Some(at) => (&user[..at], &user[at + 1..]),
        None => (user, &[][..]),
    };
    let is_long = |secret: &[u8]| decoded(secret).len() >= SHORTEST;
    let mut secrets = vec![address];
    if !password.is_empty() {
        secrets.push(user);
        secrets.extend(is_long(password).then_some(password));
    } else if is_long(name) {
        // It can be a key, and then it is as secret as a password.
        secrets.push(name);
    } else if name.is_empty() {
        return Vec::new();
    }
    let mut all: Vec<Vec<u8>> = secrets
        .into_iter()
        .flat_map(|secret| [secret.to_vec(), decoded(secret)])
        .collect();
    // This is how a program sends it to the proxy, and some print that.
    let sent = [decoded(name), b":".to_vec(), decoded(password)].concat();
    all.push(BASE64_STANDARD.encode(sent).into_bytes());
    all
}

/// The first letter of a text that is not empty, and how many bytes it takes: `%40`
/// is one, an `@`.
fn letter(text: &[u8]) -> (u8, usize) {
    let digit = |at: usize| {
        let digit = char::from(*text.get(at)?).to_digit(16)?;
        u8::try_from(digit).ok()
    };
    let written = || Some(digit(1)? * 16 + digit(2)?);
    match text[0] {
        b'%' => written().map_or((b'%', 1), |byte| (byte, 3)),
        byte => (byte, 1),
    }
}

fn decoded(mut text: &[u8]) -> Vec<u8> {
    let mut bytes = Vec::new();
    while !text.is_empty() {
        let (byte, length) = letter(text);
        bytes.push(byte);
        text = &text[length..];
    }
    bytes
}

#[cfg(test)]
mod tests {
    use super::*;

    fn without(text: &str, address: &str) -> String {
        Secrets::in_addresses([address.as_bytes().to_vec()]).hide(text)
    }

    #[test]
    fn no_way_to_write_a_password_gets_through() {
        let proxy = "http://sari:p%40ss-wörd@proxy.example:3128";
        for (text, expected) in [
            (&format!("asked {proxy}/ for it")[..], "asked ***/ for it"),
            ("at http://sari:p%40ss-wörd@other", "at http://***@other"),
            ("sari:p@ss-wörd", "***"),
            ("SARI%3ap%40ss%2Dw%C3%B6rd.", "SARI%3a***."),
            ("sari%3Ap%2540ss-w%c3%b6rd.", "***."),
            (
                "the password p@ss-wörd is wrong",
                "the password *** is wrong",
            ),
            (
                "100% of sari, %zz, %4 and wörd%",
                "100% of sari, %zz, %4 and wörd%",
            ),
        ] {
            assert_eq!(without(text, proxy), expected, "{text}");
        }
    }

    #[test]
    fn an_address_without_a_password_stays() {
        let text = "could not reach http://proxy.example:3128";
        for proxy in ["http://proxy.example:3128", "", "proxy.example"] {
            assert_eq!(without(text, proxy), text);
        }
        // Also without the start of an address, or with only a key.
        for proxy in [
            "key-1234@proxy.example",
            "http://key-1234@proxy.example",
            "http://key-1234:@proxy.example",
        ] {
            let shown = without("sent key-1234 there", proxy);
            assert_eq!(shown, "sent *** there");
        }
        // The password alone is too short, but not together with its user.
        let shown = without("a tab: me:tab", "http://me:tab@proxy");
        assert_eq!(shown, "a tab: ***");
    }

    /// It would be found inside ordinary words.
    #[test]
    fn a_short_name_without_a_password_stays() {
        for proxy in ["http://me@proxy", "http://me:@proxy", "http://%6de@proxy"] {
            let shown = without(&format!("the name me: at {proxy}/"), proxy);
            assert_eq!(shown, "the name me: at ***/", "{proxy}");
        }
    }

    /// `curl -v` prints this.
    #[test]
    fn the_way_it_is_sent_is_hidden_too() {
        for (proxy, sent) in [
            ("http://sari:p%40ss@proxy.example", "c2FyaTpwQHNz"),
            ("http://key-1234@proxy.example", "a2V5LTEyMzQ6"),
        ] {
            let shown = without(&format!("Basic {sent}\r\n"), proxy);
            assert_eq!(shown, "Basic ***\r\n", "{proxy}");
        }
    }

    #[test]
    fn two_bytes_for_each_letter_do_not_help() {
        let proxy = "http://sari:p%40ss-w\u{f6}rd\u{1f511}@proxy.example:3128";
        for (text, expected) in [
            (&format!("asked {proxy}/ for it")[..], "asked ***/ for it"),
            ("sari:p@ss-w\u{f6}rd\u{1f511}.", "***."),
            (
                "it is p%40ss-w%C3%B6rd\u{1f511}, not p%40",
                "it is ***, not p%40",
            ),
            ("100%p@ss-w\u{f6}rd\u{1f511}", "100%***"),
            ("nothing of sari in 100%", "nothing of sari in 100%"),
        ] {
            let secrets = Secrets::in_addresses([proxy.as_bytes().to_vec()]);
            for bytes in [u16::to_le_bytes, u16::to_be_bytes] {
                let written =
                    |text: &str| -> Vec<u8> { text.encode_utf16().flat_map(bytes).collect() };
                let shown = secrets.hide_bytes(&written(text));
                assert!(shown == written(expected), "{text}: {shown:?}");
            }
        }
    }

    /// `%de` could be one letter.
    #[test]
    fn a_percent_sign_in_front_does_not_help() {
        let shown = without("100%decoy-1234", "http://sari:decoy-1234@proxy");
        assert_eq!(shown, "100%***");
    }

    /// Where the pieces meet must not matter, and neither must bytes that are no text.
    #[test]
    fn a_password_across_two_pieces_is_found() {
        let secrets = Secrets::in_addresses([b"http://sari:p%40ss@proxy".to_vec()]);
        let wide = |text: &str| text.encode_utf16().flat_map(u16::to_le_bytes).collect();
        for (written, hidden) in [
            (b"http://sari:p%40ss@proxy".to_vec(), HIDDEN),
            (b"sari:p@ss".to_vec(), HIDDEN),
            (b"%70%40%73%73".to_vec(), HIDDEN),
            (wide("%70%40%73%73"), Form::Utf16Little.hidden()),
            (wide("http://sari:p%40ss@proxy"), Form::Utf16Little.hidden()),
        ] {
            for before in PIECE - 200..PIECE + 5 {
                let mut text = vec![0xff; before];
                text.extend(&written);
                text.extend(vec![b'%'; 1000]);
                let mut shown = Vec::new();
                secrets.copy(&mut &text[..], &mut shown).expect("copy");
                let mut expected = vec![0xff; before];
                expected.extend(hidden);
                expected.extend(vec![b'%'; 1000]);
                assert!(shown == expected, "{written:?} after {before} bytes");
            }
        }
    }

    #[test]
    fn a_file_without_a_password_stays_as_it_was() {
        let secrets = Secrets::in_addresses([b"http://sari:p%40ss@proxy".to_vec()]);
        let bytes: Vec<u8> = (0..=255).cycle().take(3 * PIECE + 7).collect();
        for text in [&bytes[..], b"", b"p@s", b"sari:p%40s%", b"\xffp%4"] {
            let mut shown = Vec::new();
            secrets.copy(&mut &text[..], &mut shown).expect("copy");
            assert!(shown == text);
        }
    }
}
