//! Tells texts that look random, such as codes, from those with words in them. DuckDB
//! looks for pieces that come again and again to make texts smaller, and where it finds
//! none, saving takes several times as long.

use std::collections::HashSet;

/// How many letters a piece has.
const PIECE: usize = 4;

/// Which part of all pieces of these texts was not there before, from 0 for texts that say
/// the same again and again to 1 for random ones. `None` if they are too short to tell.
pub(super) fn noise<'t>(texts: impl Iterator<Item = &'t str>) -> Option<f64> {
    let mut known = HashSet::new();
    let (mut all, mut new) = (0_u32, 0_u32);
    for piece in texts.flat_map(|text| text.as_bytes().windows(PIECE)) {
        all += 1;
        new += u32::from(known.insert(piece));
    }
    (all > 0).then(|| f64::from(new) / f64::from(all))
}

#[cfg(test)]
mod tests {
    use super::*;

    fn of(text: impl Fn(u64) -> String) -> f64 {
        let texts: Vec<String> = (0..300).map(text).collect();
        noise(texts.iter().map(|text| &text[..])).expect("long enough")
    }

    #[test]
    fn codes_are_more_random_than_words() {
        let code = |n: u64| blake3::hash(&n.to_le_bytes()).to_hex()[..32].to_owned();
        assert!(of(code) > 0.9);
        assert!(of(|n| format!("customer {n}")) < 0.2);
        assert!(of(|n| format!("2026-{:02}-{:02}", n % 12 + 1, n % 28 + 1)) < 0.3);
        assert_eq!(noise(["abc", "", "é"].into_iter()), None);
    }
}
