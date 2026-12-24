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
    /// Whether one of them starts with this byte. Nearly every place in a text is
    /// done with this one look.
    starts: [bool; 256],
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
        let mut starts = [false; 256];
        for secret in &all {
            starts[usize::from(secret[0])] = true;
        }
        Self { all, starts }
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
        // Three bytes for each letter, if all are written with `%`, and a few more to
        // see where the letter after that ends.
        let longest = self.all.first().map_or(0, Vec::len) * 3 + 3;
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
            let (byte, length) = letter(&text[at..]);
            let found = match self.starts[usize::from(byte)] {
                true => self.length_at(&text[at..]),
                false => None,
            };
            match found {
                Some(length) => {
                    to.write_all(&text[written..at])?;
                    to.write_all(HIDDEN)?;
                    at += length;
                    written = at;
                }
                None => at += length,
            }
        }
        to.write_all(&text[written..at])?;
        Ok(at)
    }

    /// How long the secret is with which the text starts, if it does.
    fn length_at(&self, text: &[u8]) -> Option<usize> {
        self.all.iter().find_map(|secret| {
            let mut at = 0;
            for expected in secret {
                let rest = text.get(at..).filter(|rest| !rest.is_empty())?;
                let (byte, length) = letter(rest);
                if byte != *expected {
                    return None;
                }
                at += length;
            }
            Some(at)
        })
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

    /// Where the pieces meet must not matter, and neither must bytes that are no text.
    #[test]
    fn a_password_across_two_pieces_is_found() {
        let secrets = Secrets::in_addresses([b"http://sari:p%40ss@proxy".to_vec()]);
        for written in ["http://sari:p%40ss@proxy", "sari:p@ss", "%70%40%73%73"] {
            for before in PIECE - 100..PIECE + 5 {
                let mut text = vec![0xff; before];
                text.extend(written.as_bytes());
                text.extend(vec![b'%'; PIECE]);
                let mut shown = Vec::new();
                secrets.copy(&mut &text[..], &mut shown).expect("copy");
                let mut expected = vec![0xff; before];
                expected.extend(HIDDEN);
                expected.extend(vec![b'%'; PIECE]);
                assert!(shown == expected, "{written} after {before} bytes");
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
