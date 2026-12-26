//! Finds the name that somebody probably meant when they made a typing mistake.

/// Longer names are not compared, because that takes too long.
const LONGEST: usize = 64;

/// The one of `known` that is so close to `name` that it was probably meant. Nothing if
/// two of them are as close.
///
/// A name of 4 to 7 letters may have one mistake and a longer one two: a letter too many,
/// too few or another one, or two that changed places. Shorter ones may only differ in
/// capital letters, and digits have to be the same, because `sales_2025` is no mistake for
/// `sales_2024`.
pub fn similar<'a>(name: &str, known: impl IntoIterator<Item = &'a str>) -> Option<&'a str> {
    let wrong = letters(name)?;
    let mut best: Option<(usize, &str)> = None;
    let mut is_only = true;
    for one in known {
        let Some(letters) = letters(one).filter(|_| one != name) else {
            continue;
        };
        let most = match wrong.len().min(letters.len()) {
            ..4 => 0,
            4..8 => 1,
            _ => 2,
        };
        if !digits(&wrong).eq(digits(&letters)) {
            continue;
        }
        let Some(mistakes) = mistakes(&wrong, &letters, most) else {
            continue;
        };
        match best {
            Some((least, _)) if mistakes > least => {}
            Some((least, old)) if mistakes == least => is_only &= old == one,
            _ => (best, is_only) = (Some((mistakes, one)), true),
        }
    }
    best.filter(|_| is_only).map(|(_, name)| name)
}

/// The words that every message has for that.
pub fn did_you_mean(name: &str) -> String {
    format!("Did you mean `{name}`?")
}

fn letters(name: &str) -> Option<Vec<char>> {
    let letters: Vec<char> = name.chars().take(LONGEST + 1).collect();
    let letters = (letters.len() <= LONGEST).then_some(letters)?;
    Some(letters.iter().flat_map(|c| c.to_lowercase()).collect())
}

fn digits(letters: &[char]) -> impl Iterator<Item = &char> {
    letters.iter().filter(|c| c.is_numeric())
}

/// How many mistakes make one out of the other, if there are not more than `most`.
fn mistakes(one: &[char], other: &[char], most: usize) -> Option<usize> {
    if one.len().abs_diff(other.len()) > most {
        return None;
    }
    // Each row says how many it takes from the letters so far to the start of `other`.
    let mut before: Vec<usize> = Vec::new();
    let mut last: Vec<usize> = (0..=other.len()).collect();
    for (i, letter) in one.iter().enumerate() {
        let mut row = vec![i + 1];
        for (j, wanted) in other.iter().enumerate() {
            let changed = last[j] + usize::from(letter != wanted);
            let mut least = changed.min(last[j + 1] + 1).min(row[j] + 1);
            if i > 0 && j > 0 && *letter == other[j - 1] && one[i - 1] == *wanted {
                least = least.min(before[j - 1] + 1);
            }
            row.push(least);
        }
        if row.iter().all(|mistakes| *mistakes > most) {
            return None;
        }
        (before, last) = (last, row);
    }
    last.last().copied().filter(|mistakes| *mistakes <= most)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_a_typing_mistake_is_similar() {
        for (wrong, meant) in [
            ("long_trip", "long_trips"),
            ("by_zon", "by_zone"),
            ("dayly", "daily"),
            ("dialy", "daily"),
            ("tirp", "trip"),
            ("custmoer_ordrs", "customer_orders"),
            ("Sales", "sales"),
            ("ID", "id"),
            ("sales_2O24", "sales_2o24"),
        ] {
            assert_eq!(similar(wrong, [meant]), Some(meant), "{wrong}");
        }
        for (name, other) in [
            ("a", "b"),
            ("day", "days"),
            ("trips", "zones"),
            ("sales", "stores"),
            ("orders", "older"),
            ("sales_2024", "sales_2025"),
            ("part_1", "part_11"),
            ("trips", "long_trips"),
            ("trips", "trips"),
            ("", "a"),
        ] {
            assert_eq!(similar(name, [other]), None, "{name}");
        }
        let long = "a".repeat(100_000);
        assert_eq!(similar(&long, [&format!("{long}b")[..]]), None);
    }

    #[test]
    fn of_several_only_a_clear_one_is_meant() {
        assert_eq!(
            similar("daly_cups", ["daily_cup", "daily_cups"]),
            Some("daily_cups")
        );
        assert_eq!(similar("cats", ["cars", "caps"]), None);
        assert_eq!(similar("dayly", ["daily", "daily"]), Some("daily"));
    }
}
