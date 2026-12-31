//! What shows between two moments, and the values at one of them.

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use serde_json::{Value, json};

use super::summary::{self, Summary};
use super::{Channel, Look, No, QUICK, Run, Strip, Tape, tidy};

/// No window has more places than this.
const MOST_PLACES: usize = 4096;

/// All channels together get not more than so many.
const MOST_OF_ALL: usize = 512 * 1024;

/// A place whose edges lie within a thousandth of a number is meant to begin at it. Times are sums
/// of fractions, and those are only nearly right.
const NEARLY: f64 = 1e-3;

/// Moments that are cut into places of the same length.
#[derive(Debug, Clone, Copy)]
pub(super) struct Cut {
    pub from: f64,
    pub to: f64,
    pub places: usize,
}

impl Cut {
    pub fn start(&self, place: usize) -> f64 {
        match place == self.places {
            true => self.to,
            false => self.from + (self.to - self.from) * place as f64 / self.places as f64,
        }
    }

    /// The first number of a channel at that moment or after it, within a run. It is counted
    /// through the whole file.
    pub fn number(strip: &Strip, channel: &Channel, run: &Run, at: f64) -> u64 {
        let numbers = (at - run.at) / strip.between(channel);
        // What is below 0 becomes 0, and what is too large the largest one.
        let own = ((numbers - NEARLY).ceil() as u64).min(run.many * channel.per);
        run.first * channel.per + own
    }

    /// The place in which something is, if the first place has it or one after that.
    fn place(&self, at: f64) -> usize {
        ((at - self.from) / (self.to - self.from) * self.places as f64) as usize
    }
}

/// The first and last number of a channel in a run.
pub(super) fn whole(channel: &Channel, run: &Run) -> (u64, u64) {
    let first = run.first * channel.per;
    (first, first + run.many * channel.per)
}

/// What one channel shows.
enum Shown {
    /// The lowest and highest value of each place.
    Ends { low: Vec<f32>, high: Vec<f32> },
    /// All values that follow each other, the moment of the first one, and the number of it.
    Values(Vec<(f64, u64, Vec<f32>)>),
}

impl Shown {
    fn add(&mut self, place: usize, low: f32, high: f32) {
        let Self::Ends {
            low: lows,
            high: highs,
        } = self
        else {
            return;
        };
        if let (Some(one), Some(other)) = (lows.get_mut(place), highs.get_mut(place)) {
            // `min` takes the other one if there is nothing yet.
            *one = one.min(low);
            *other = other.max(high);
        }
    }
}

pub(super) fn read(
    look: &Look<'_>,
    strip: &Strip,
    wanted: &[usize],
    from: f64,
    to: f64,
    places: usize,
) -> Result<Value, No> {
    let places = places.min(MOST_OF_ALL / wanted.len().max(1));
    let places = places.clamp(1, MOST_PLACES);
    let cut = Cut { from, to, places };
    let runs = strip.runs_between(from, to);
    let each = |channel: &Channel| (to - from) / places as f64 / strip.between(channel);
    let mut shown: Vec<Shown> = wanted
        .iter()
        .map(|one| match each(&strip.channels[*one]) <= 1.0 {
            true => Shown::Values(Vec::new()),
            false => Shown::Ends {
                low: vec![f32::NAN; places],
                high: vec![f32::NAN; places],
            },
        })
        .collect();

    let blocks = |run: &&Run| strip.blocks_between(run, from, to);
    let many: u64 = runs.iter().map(blocks).map(|(from, to)| to - from).sum();
    let bytes = |channels: &[usize]| strip.bytes(channels, many);

    let plan = summary::plan(strip);
    // Where a place has only a few cells, moving its edges to the next cell could be seen.
    let is_far = |one: usize| each(&strip.channels[one]) >= plan[one].long as f64 * 4.0;
    let far: Vec<usize> = wanted.iter().copied().filter(|one| is_far(*one)).collect();
    let summary = match far.is_empty() {
        true => None,
        false => match summary::known(look, strip) {
            None if bytes(wanted) > QUICK => Some(summary::of(look, strip)?),
            known => known,
        },
    };
    let mut near = Vec::new();
    for (one, shown) in wanted.iter().zip(&mut shown) {
        match &summary {
            Some(summary) if is_far(*one) => from_summary(strip, summary, *one, &runs, &cut, shown),
            _ => near.push((*one, shown)),
        }
    }
    let own: Vec<usize> = near.iter().map(|one| one.0).collect();
    look.may_read(bytes(&own))?;
    let mut tape = Tape::of(look)?;
    for run in &runs {
        let (first, last) = blocks(run);
        for (at, region) in strip.regions.iter().enumerate() {
            let own = |one: &&mut (usize, &mut Shown)| strip.channels[one.0].region == at;
            let mut own: Vec<_> = near.iter_mut().filter(own).collect();
            if own.is_empty() {
                continue;
            }
            tape.blocks(
                region,
                run.first + first,
                run.first + last,
                &mut |first, bytes| {
                    for (one, shown) in &mut own {
                        from_file(strip, &strip.channels[*one], run, &cut, first, bytes, shown);
                    }
                    Ok(())
                },
            )?;
        }
    }
    let channels = wanted.iter().zip(&shown).map(|(one, shown)| {
        let channel = &strip.channels[*one];
        match shown {
            Shown::Ends { low, high } => {
                json!({ "channel": one, "each": tidy(each(channel)), "low": packed(low), "high": packed(high) })
            }
            Shown::Values(runs) => {
                let every = tidy(strip.between(channel));
                let runs = runs.iter().filter(|run| !run.2.is_empty());
                let runs = runs.map(|(at, _, values)| json!({ "at": tidy(*at), "every": every, "values": packed(values) }));
                json!({ "channel": one, "each": tidy(each(channel)), "runs": runs.collect::<Vec<_>>() })
            }
        }
    });
    Ok(
        json!({ "from": from, "to": to, "places": places, "channels": channels.collect::<Vec<_>>() }),
    )
}

/// Numbers of 32 bits, the smallest part first.
fn packed(all: &[f32]) -> String {
    let bytes: Vec<u8> = all.iter().flat_map(|one| one.to_le_bytes()).collect();
    STANDARD.encode(bytes)
}

fn from_summary(
    strip: &Strip,
    summary: &Summary,
    one: usize,
    runs: &[&Run],
    cut: &Cut,
    shown: &mut Shown,
) {
    let (channel, cells) = (&strip.channels[one], &summary.cells[one]);
    for run in runs {
        let whole = whole(channel, run);
        let mut from = Cut::number(strip, channel, run, cut.from);
        for place in cut.place(run.at)..cut.places {
            let to = Cut::number(strip, channel, run, cut.start(place + 1));
            if from < to
                && let Some((low, high)) = cells.between(from, to, whole)
            {
                shown.add(place, low, high);
            }
            from = to;
            if to >= whole.1 {
                break;
            }
        }
    }
}

fn from_file(
    strip: &Strip,
    channel: &Channel,
    run: &Run,
    cut: &Cut,
    first: u64,
    bytes: &[u8],
    shown: &mut Shown,
) {
    let step = strip.step(channel);
    let begins = first * channel.per;
    let ends = begins + (bytes.len() / strip.regions[channel.region].block) as u64 * channel.per;
    let wanted = |at: f64| Cut::number(strip, channel, run, at);
    if let Shown::Values(runs) = shown {
        let whole = whole(channel, run);
        // One more at each end, for the line that comes from there.
        let from = wanted(cut.from).saturating_sub(1).max(whole.0).max(begins);
        let to = (wanted(cut.to) + 1).min(whole.1).min(ends);
        if from >= to {
            return;
        }
        // The next part of the file goes on where this one ended.
        if runs
            .last()
            .is_none_or(|(_, first, all)| first + all.len() as u64 != from || from == whole.0)
        {
            let at = run.at + (from - whole.0) as f64 * strip.between(channel);
            runs.push((at, from, Vec::new()));
        }
        let Some((_, _, all)) = runs.last_mut() else {
            return;
        };
        strip.pieces(channel, first, bytes, from, to, &mut |_, piece| {
            channel.number.each(piece, step, &mut |some| {
                all.extend(some.iter().map(|one| channel.value(*one) as f32));
            });
        });
        return;
    }
    let mut from = wanted(cut.from).max(begins);
    // The place in which the first number of these blocks is. Counting can be off by one there.
    let at = run.at + (from - run.first * channel.per) as f64 * strip.between(channel);
    for place in cut.place(at).saturating_sub(1)..cut.places {
        let to = wanted(cut.start(place + 1)).min(ends);
        if from < to {
            strip.pieces(channel, first, bytes, from, to, &mut |_, piece| {
                if let Some(own) = channel.number.ends(piece, step) {
                    let (low, high) = channel.ends(own);
                    shown.add(place, low as f32, high as f32);
                }
            });
            from = to;
        }
        if from >= ends {
            break;
        }
    }
}

/// The value of each of these channels that is nearest to a moment, and its own moment. In a gap,
/// there is none.
pub(super) fn at(look: &Look<'_>, strip: &Strip, wanted: &[usize], at: f64) -> Result<Value, No> {
    // The very end belongs to the last value.
    let run = match at == strip.long() {
        true => strip.runs.last().filter(|run| run.many > 0),
        false => strip.run_at(at),
    };
    let mut tape = Tape::of(look)?;
    let mut all = Vec::new();
    for one in wanted {
        look.go_on()?;
        let channel = &strip.channels[*one];
        let mut found = (Value::Null, Value::Null);
        if let Some(run) = run
            && channel.per > 0
        {
            let (first, last) = whole(channel, run);
            let own = ((at - run.at) / strip.between(channel)).round() as u64;
            let number = (first + own).min(last - 1);
            let block = number / channel.per;
            tape.blocks(
                &strip.regions[channel.region],
                block,
                block + 1,
                &mut |first, bytes| {
                    strip.pieces(
                        channel,
                        first,
                        bytes,
                        number,
                        number + 1,
                        &mut |_, piece| {
                            channel.number.each(piece, piece.len(), &mut |some| {
                                for one in some {
                                    found.1 = tidy(channel.value(*one));
                                }
                            });
                        },
                    );
                    Ok(())
                },
            )?;
            found.0 = tidy(run.at + (number - first) as f64 * strip.between(channel));
        }
        all.push(json!({ "channel": one, "at": found.0, "value": found.1 }));
    }
    Ok(json!({ "at": at, "channels": all }))
}
