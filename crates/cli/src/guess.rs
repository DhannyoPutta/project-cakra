//! What the code of a Python step says about its work, in words. For the screens of the
//! user and for what agents read, so nothing here has a colour.

use cakrawala_engine::approval::visible;
use cakrawala_engine::guess::{Cause, Untold, Why};
pub use cakrawala_engine::guess::{Heavy, Place};

use crate::show::number;

/// Longer names than this lose their end.
const LONGEST: usize = 40;

/// A name from the code. Whoever wrote the project chose it, and with `getattr` it can be a
/// whole sentence, which nobody may take for one of ours.
fn name(name: &str) -> String {
    if !name
        .chars()
        .all(|letter| letter.is_alphanumeric() || "_.".contains(letter))
    {
        return "something".to_owned();
    }
    let shown = visible(name);
    match shown.char_indices().nth(LONGEST) {
        Some((end, _)) => format!("{}…", &shown[..end]),
        None => shown,
    }
}

/// Such as "We do not know how much fit does", without a full stop. Only a mistake is a
/// whole sentence.
pub fn why(untold: &Untold) -> String {
    match &untold.why {
        Why::Call(called) => format!("We do not know how much {} does", name(called)),
        Why::Turns => "We do not know how often this loop goes round".to_owned(),
        Why::Recursion => "We do not know how often this function calls itself".to_owned(),
        Why::Number => "How much it does depends on a number in the data".to_owned(),
        Why::Different => {
            "How much it does depends on how many different values there are".to_owned()
        }
        Why::Holds(it) => format!("We do not know what {} holds", name(it)),
        Why::Grows(it) => format!("We do not know how large {} gets", name(it)),
        Why::Import(module) => format!("We cannot follow the import of {}", name(module)),
        Why::Decorator(it) => format!("We do not know what the decorator {} does", name(it)),
        Why::Made => "It makes new code while it runs".to_owned(),
        Why::Patched => "It changes how something else works".to_owned(),
        Why::NoRun => "It needs a function called `run`.".to_owned(),
        Why::Takes(it, _) => {
            let it = name(it);
            format!("`run` takes `{it}`, which this step does not get.")
        }
        Why::Leaves(it) => {
            let it = name(it);
            format!("`run` does not take `{it}`, which this step gives it.")
        }
        Why::NotPython(reason) => {
            let reason = visible(reason);
            format!("This does not look like valid Python: {reason}")
        }
        Why::NotText => "Its file is not text in UTF-8".to_owned(),
        Why::TooLong => "Its file is larger than 512 kB".to_owned(),
        Why::TooDeep => "Too many things are inside each other".to_owned(),
        Why::TooMuch => "It is too much to read".to_owned(),
    }
}

/// Such as "A loop inside a loop goes over all of reviews each time", without a full stop.
pub fn cause(heavy: &Heavy) -> String {
    match &heavy.cause {
        Cause::Loops(over) => format!(
            "A loop inside a loop goes over all of {} each time",
            name(over)
        ),
        Cause::Inside(over) => format!(
            "Something in a loop goes over all of {} each time",
            name(over)
        ),
        Cause::Call(over) => format!("One call does more than go over {} once", name(over)),
        Cause::Pairs(rows) => {
            let rows = rows.map(|(one, other)| (number(one as f64), number(other as f64)));
            let rows = rows.map(|(one, other)| format!(" (~{one} × ~{other})"));
            let rows = rows.unwrap_or_default();
            format!("It pairs every row with every row{rows}, which can fill the memory")
        }
        Cause::Again(over, times) => format!(
            "A loop goes over all of {} {} times",
            name(over),
            number(*times as f64)
        ),
    }
}

/// Why the code of a step does not tell, in one sentence and without the lines themselves,
/// as in `in_one_line`.
pub fn untold(untold: &Untold) -> String {
    let mut what = why(untold);
    if let Some(suggestion) = untold.why.suggestion() {
        what = format!("{what} {}", visible(&suggestion));
    }
    match (untold.why.is_mistake(), &untold.place) {
        (true, Some(place)) => format!("{what} ({})", at(place)),
        (true, None) => what,
        (false, place) => {
            let what = format!("its Python code does not tell. {what}");
            in_one_line(what, place.as_slice())
        }
    }
}

/// Something about lines of code in one sentence, without the lines themselves: agents
/// read them in the file, if they may see it.
pub fn in_one_line(what: String, places: &[Place]) -> String {
    let places: Vec<String> = places.iter().map(at).collect();
    match places.is_empty() {
        true => what,
        false => format!("{what}: {}", places.join(", ")),
    }
}

/// Such as `nodes/alike.py:9`.
pub fn at(place: &Place) -> String {
    match place.line {
        0 => visible(&place.file),
        line => format!("{}:{line}", visible(&place.file)),
    }
}

/// The lines, one below the other, with where they are and how far in they begin.
pub fn lines(places: &[Place]) -> Vec<(String, String)> {
    const DEEPEST: usize = 12;
    let first = places.iter().map(|place| place.indent).min().unwrap_or(0);
    let widest = places.iter().map(|place| at(place).chars().count());
    let widest = widest.max().unwrap_or(0);
    let line = |place: &Place| {
        let at = at(place);
        let more = (place.indent - first).min(DEEPEST);
        let space = " ".repeat(widest - at.chars().count() + 2 + more);
        let code = format!("{space}{}", visible(&place.code));
        (at, code.trim_end().to_owned())
    };
    places.iter().map(line).collect()
}
