//! Takes the user's passwords out of what a program said, before anybody sees it.

/// What stands there instead.
const HIDDEN: &str = "***";
/// A shorter password is left where it stands without its user. It would be found
/// inside ordinary words, and those would then tell what it is.
const SHORTEST: usize = 4;

/// The text without what these addresses, such as `http://user:password@proxy:3128`,
/// keep secret. It does not matter which letters are written as `%` and a number.
pub(crate) fn without(text: &str, addresses: &[String]) -> String {
    let mut secrets: Vec<Vec<u8>> = Vec::new();
    for address in addresses {
        for secret in secrets_in(address) {
            secrets.push(secret.as_bytes().to_vec());
            secrets.push(decoded(secret).map(|(byte, _)| byte).collect());
        }
    }
    // The longest one that fits wins.
    secrets.sort_by_key(|secret| std::cmp::Reverse(secret.len()));

    let letters: Vec<(u8, usize)> = decoded(text).collect();
    let bytes: Vec<u8> = letters.iter().map(|(byte, _)| *byte).collect();
    let mut shown = Vec::new();
    let mut at = 0;
    while at < letters.len() {
        if let Some(secret) = secrets
            .iter()
            .find(|secret| bytes[at..].starts_with(secret))
        {
            shown.extend_from_slice(HIDDEN.as_bytes());
            at += secret.len();
            continue;
        }
        let end = letters.get(at + 1).map_or(text.len(), |(_, start)| *start);
        shown.extend_from_slice(&text.as_bytes()[letters[at].1..end]);
        at += 1;
    }
    String::from_utf8_lossy(&shown).into_owned()
}

/// The whole address, its user with the password, and the password. Nothing if it has
/// neither: then it is no secret, and helps to see what went wrong.
fn secrets_in(address: &str) -> Vec<&str> {
    let start = address.find("://").map_or(0, |at| at + 3);
    let Some((user, _)) = address[start..].rsplit_once('@') else {
        return Vec::new();
    };
    let password = user.split_once(':').map(|(_, password)| password);
    let password = password.filter(|password| password.len() >= SHORTEST);
    let all = [Some(address), Some(user), password].into_iter().flatten();
    all.filter(|secret| !secret.is_empty()).collect()
}

/// Each byte, and where it starts in the text: `%40` is one, an `@`.
fn decoded(text: &str) -> impl Iterator<Item = (u8, usize)> {
    let bytes = text.as_bytes();
    let digit = |at: usize| {
        let digit = char::from(*bytes.get(at)?).to_digit(16)?;
        u8::try_from(digit).ok()
    };
    let mut at = 0;
    std::iter::from_fn(move || {
        let start = at;
        let byte = *bytes.get(start)?;
        let written = (byte == b'%').then(|| Some(digit(start + 1)? * 16 + digit(start + 2)?));
        at += if written.flatten().is_some() { 3 } else { 1 };
        Some((written.flatten().unwrap_or(byte), start))
    })
}

#[cfg(test)]
mod tests {
    use super::*;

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
            assert_eq!(without(text, &[proxy.to_owned()]), expected, "{text}");
        }
    }

    #[test]
    fn an_address_without_a_password_stays() {
        let text = "could not reach http://proxy.example:3128";
        for proxy in ["http://proxy.example:3128", "", "proxy.example"] {
            assert_eq!(without(text, &[proxy.to_owned()]), text);
        }
        // Also without the start of an address, or with only a key.
        for proxy in ["key-1234@proxy.example", "http://key-1234@proxy.example"] {
            let shown = without("sent key-1234 there", &[proxy.to_owned()]);
            assert_eq!(shown, "sent *** there");
        }
        // The password alone is too short, but not together with its user.
        let shown = without("a tab: me:tab", &["http://me:tab@proxy".to_owned()]);
        assert_eq!(shown, "a tab: ***");
    }
}
