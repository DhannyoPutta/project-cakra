//! How `uv` reaches other computers: never without encryption. A server can lead `uv` to
//! any other one, and `uv` sends the password that the user has for that. It cannot refuse
//! by itself, so what is not encrypted gets a proxy that is not there.

use std::ffi::OsString;

use crate::approval::visible;
use crate::uv_places::{is_open, without_user};

/// Nothing can listen here.
const NOWHERE: &str = "http://127.0.0.1:0";
/// What `uv_places` lets a project ask without encryption.
const HERE: &str = "localhost,127.0.0.1,::1,[::1]";
/// The user's proxy for everything, which programs do not get from us.
pub(crate) const FOR_ALL: &[&str] = &["ALL_PROXY", "all_proxy"];

/// The variables for `uv`, from the user's own. Each has two names, and one that is left
/// out would come from the user after all.
pub(crate) fn variables(user: impl Fn(&str) -> Option<OsString>) -> Vec<(&'static str, OsString)> {
    let first = |names: &[&str]| {
        let mut values = names.iter().filter_map(|name| user(name));
        values.find(|value| !value.is_empty())
    };
    let encrypted = first(&["HTTPS_PROXY", "https_proxy"]).or_else(|| first(FOR_ALL));
    let mut around = OsString::new();
    // This counts for both kinds of address. Without a proxy it only does harm.
    if encrypted.is_some()
        && let Some(own) = first(&["NO_PROXY", "no_proxy"])
    {
        around = own;
        around.push(",");
    }
    around.push(HERE);
    let mut all = vec![
        ("HTTP_PROXY", NOWHERE.into()),
        ("http_proxy", NOWHERE.into()),
        ("NO_PROXY", around.clone()),
        ("no_proxy", around),
    ];
    if let Some(proxy) = encrypted {
        all.extend([("HTTPS_PROXY", proxy.clone()), ("https_proxy", proxy)]);
    }
    all
}

/// What to say if `uv` came to such an address, from its own message:
/// "error sending request for url (http://...)", and then "client error (Connect)".
pub(crate) fn led_away(message: &str) -> Option<String> {
    let (_, rest) = message.split_once("error sending request for url (")?;
    let (line, after) = rest.split_once('\n')?;
    let address = line.trim_end().strip_suffix(')')?;
    // Only then is it certain that nothing was sent.
    let is_unsent = after.lines().next()?.contains("client error (Connect)");
    (is_unsent && is_open(address)).then(|| {
        format!(
            "a server led to `{}`, which is not encrypted, so nothing was sent there",
            visible(&without_user(address))
        )
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn given(user: &[(&str, &str)]) -> Vec<(&'static str, String)> {
        let find = |name: &str| {
            let mut found = user.iter().filter(|(own, _)| *own == name);
            found.next().map(|(_, value)| value.into())
        };
        let text = |value: OsString| value.into_string().expect("text");
        let all = variables(find).into_iter();
        all.map(|(name, value)| (name, text(value))).collect()
    }

    #[test]
    fn only_what_is_encrypted_gets_the_proxy_of_the_user() {
        let ours = [
            ("HTTP_PROXY", NOWHERE.to_owned()),
            ("http_proxy", NOWHERE.to_owned()),
            ("NO_PROXY", HERE.to_owned()),
            ("no_proxy", HERE.to_owned()),
        ];
        assert_eq!(given(&[]), ours);
        let user = [("http_proxy", "http://a"), ("no_proxy", "*")];
        assert_eq!(given(&user), ours);

        for (name, other) in [("https_proxy", "all_proxy"), ("ALL_PROXY", "HTTPS_PROXY")] {
            let other = match name {
                "ALL_PROXY" => (other, ""),
                _ => (other, "http://b"),
            };
            let given = given(&[(name, "http://a"), other, ("NO_PROXY", "c")]);
            let around = format!("c,{HERE}");
            assert_eq!(
                given[2..4],
                [("NO_PROXY", around.clone()), ("no_proxy", around)]
            );
            let a = || "http://a".to_owned();
            assert_eq!(given[4..], [("HTTPS_PROXY", a()), ("https_proxy", a())]);
        }
    }

    #[test]
    fn only_an_open_address_that_heard_nothing_is_named() {
        let message = |address: &str, why: &str| {
            format!("Failed\n  cause: error sending request for url ({address})\n  cause: {why}\n")
        };
        let refused = "client error (Connect)";
        let said = led_away(&message("http://a:b@c.example/d", refused)).expect("a reason");
        assert!(said.contains("`http://c.example/d`"), "{said}");
        for (address, why) in [
            ("https://c.example/d", refused),
            ("http://localhost:80/d", refused),
            ("http://c.example/d", "client error (SendRequest)"),
        ] {
            assert_eq!(led_away(&message(address, why)), None, "{address} {why}");
        }
    }
}
