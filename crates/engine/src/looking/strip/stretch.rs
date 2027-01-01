//! What is known about all values between two moments.

use serde_json::{Value, json};

use super::window::{Cut, whole};
use super::{Channel, Look, No, Run, Strip, Tape, tidy};

#[derive(Default)]
struct Sums {
    many: u64,
    /// How many are no numbers.
    none: u64,
    low: Option<(f64, u64)>,
    high: Option<(f64, u64)>,
    /// The first value. The sums are about how far the others are from it, because the last digits
    /// of a large sum get lost.
    first: f64,
    sum: f64,
    squares: f64,
}

impl Sums {
    /// Some numbers of a channel, and which one the first of them is.
    fn add(&mut self, channel: &Channel, from: u64, some: &[f64]) {
        for (number, one) in (from..).zip(some) {
            let value = channel.value(*one);
            if value.is_nan() {
                self.none += 1;
                continue;
            }
            if self.many == 0 {
                self.first = value;
            }
            self.many += 1;
            if self.low.is_none_or(|low| value < low.0) {
                self.low = Some((value, number));
            }
            if self.high.is_none_or(|high| value > high.0) {
                self.high = Some((value, number));
            }
            let far = value - self.first;
            self.sum += far;
            self.squares += far * far;
        }
    }
}

pub(super) fn read(
    look: &Look<'_>,
    strip: &Strip,
    wanted: &[usize],
    from: f64,
    to: f64,
) -> Result<Value, No> {
    let runs = strip.runs_between(from, to);
    let blocks = |run: &&Run| strip.blocks_between(run, from, to);
    let many = runs.iter().map(blocks).map(|(from, to)| to - from).sum();
    look.may_read(strip.bytes(wanted, many))?;
    let mut all: Vec<Sums> = wanted.iter().map(|_| Sums::default()).collect();
    let mut tape = Tape::of(look)?;
    for run in &runs {
        let (first, last) = blocks(run);
        for (at, region) in strip.regions.iter().enumerate() {
            if !wanted.iter().any(|one| strip.channels[*one].region == at) {
                continue;
            }
            tape.blocks(
                region,
                run.first + first,
                run.first + last,
                &mut |first, bytes| {
                    for (one, sums) in wanted.iter().zip(&mut all) {
                        let channel = &strip.channels[*one];
                        if channel.region != at {
                            continue;
                        }
                        let from = Cut::number(strip, channel, run, from);
                        let to = Cut::number(strip, channel, run, to);
                        strip.pieces(channel, first, bytes, from, to, &mut |number, piece| {
                            let mut number = number;
                            channel
                                .number
                                .each(piece, strip.step(channel), &mut |some| {
                                    sums.add(channel, number, some);
                                    number += some.len() as u64;
                                });
                        });
                    }
                    Ok(())
                },
            )?;
        }
    }
    let channels = wanted.iter().zip(all).map(|(one, sums)| {
        let channel = &strip.channels[*one];
        let when = |number: u64| {
            let run = runs.partition_point(|run| whole(channel, run).1 <= number);
            let run = runs.get(run)?;
            Some(run.at + (number - run.first * channel.per) as f64 * strip.between(channel))
        };
        let value = |end: Option<(f64, u64)>| end.map(|(value, _)| tidy(value));
        let at = |end: Option<(f64, u64)>| end.and_then(|(_, at)| when(at)).map(tidy);
        let many = sums.many.max(1) as f64;
        let (far, squares) = (sums.sum / many, sums.squares / many);
        let mean = sums.first + far;
        // Rounding can bring it a little below 0. With an infinite value, nobody knows it.
        let spread = match squares - far * far {
            spread if spread.is_nan() => spread,
            spread => spread.max(0.0),
        };
        let known = |value: f64| (sums.many > 0).then(|| tidy(value));
        json!({
            "channel": one,
            "many": sums.many,
            "none": sums.none,
            "low": value(sums.low),
            "low_at": at(sums.low),
            "high": value(sums.high),
            "high_at": at(sums.high),
            "mean": known(mean),
            // How far the values are from their mean, as a rule, and from 0. For a sound, the
            // second one is how loud it is.
            "spread": known(spread.sqrt()),
            "loud": known((spread + mean * mean).sqrt()),
        })
    });
    Ok(json!({ "from": from, "to": to, "channels": channels.collect::<Vec<_>>() }))
}
