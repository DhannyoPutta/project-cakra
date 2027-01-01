//! Which pitches something has, over time. For each place on the screen, a short part of the
//! numbers is taken apart into waves (a Fourier transform). The loudest of its parts counts.

use std::f64::consts::PI;

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use serde_json::{Value, json};

use super::window::{Cut, whole};
use super::{Channel, Look, No, Run, Strip, Tape, summary, tidy};

/// So many parts are taken apart for one answer. That is a small part of a second.
const MOST_PARTS: usize = 8192;
const MOST_PLACES: usize = 2048;
const MOST_ROWS: usize = 256;

/// So many bytes are read for them.
const MOST_BYTES: u64 = 256 * 1024 * 1024;

/// How many numbers a part has: 0.04 seconds of a sound, in which an ear hears one moment. Slow
/// things such as a brain need enough numbers to tell their pitches apart.
fn size_for(rate: f64) -> usize {
    ((rate * 0.04).clamp(1.0, 8192.0) as usize)
        .next_power_of_two()
        .max(256)
}

pub(super) fn read(
    look: &Look<'_>,
    strip: &Strip,
    one: usize,
    from: f64,
    to: f64,
    places: usize,
    rows: usize,
) -> Result<Value, No> {
    let channel = &strip.channels[one];
    if !strip.has_time || channel.per == 0 {
        return Err(look.wrong("does not say how many values there are in a second"));
    }
    let Some(full) = channel.full else {
        return Err(look.wrong("has no scale for this channel, so nobody knows how loud it is"));
    };
    let between = strip.between(channel);
    let (places, rows) = (places.clamp(1, MOST_PLACES), rows.clamp(1, MOST_ROWS));
    let cut = Cut { from, to, places };
    let size = size_for(1.0 / between);
    let each = (to - from) / places as f64 / between;

    // Neighbours share half of their numbers, so that nothing falls between them.
    let all = (each / (size / 2) as f64).ceil().max(1.0);
    let block = strip.regions[channel.region].block as u64;
    let bytes = (size as u64 / channel.per + 2).saturating_mul(block);
    let most = (MOST_PARTS / places) as u64;
    let most = most.min(MOST_BYTES / places as u64 / bytes.max(1)).max(1);
    let parts = all.min(most as f64) as u64;
    let is_exact = parts as f64 >= all;
    look.may_read(bytes.saturating_mul(parts).saturating_mul(places as u64))?;
    // The loudest moment of each place is always among them, if somebody knows where it is.
    let summary = (!is_exact).then(|| summary::known(look, strip)).flatten();

    let pitches = Pitches::new(size, rows, full, channel);
    let mut out = vec![0u8; places * rows];
    let mut tape = Tape::of(look)?;
    let mut last: Option<(u64, Vec<f32>)> = None;
    for place in 0..places {
        let (start, end) = (cut.start(place), cut.start(place + 1));
        let mut loudest = vec![0f32; rows];
        let mut has_any = false;
        let middle = |part: u64| start + (end - start) * (part as f64 + 0.5) / parts as f64;
        let evenly = (0..parts).filter_map(|part| {
            let at = middle(part);
            let run = strip.run_at(at)?;
            Some((run, Cut::number(strip, channel, run, at)))
        });
        let mut wanted: Vec<(&Run, u64)> = evenly.collect();
        let runs = strip.runs_between(start, end);
        // Short runs can lie between these moments. Each one gets its own as long as there are not too many.
        if runs.len() > 1 || wanted.is_empty() {
            let has = |run: &Run| wanted.iter().any(|(known, _)| known.first == run.first);
            let missed = runs.iter().filter(|run| !has(run)).take(parts as usize);
            let missed = missed.map(|run| {
                let at = (run.at.max(start) + strip.end_of(run).min(end)) / 2.0;
                (*run, Cut::number(strip, channel, run, at))
            });
            let missed: Vec<(&Run, u64)> = missed.collect();
            wanted.extend(missed);
        }
        if let Some(summary) = &summary {
            let loud = runs.iter().filter_map(|run| {
                let number = |at: f64| Cut::number(strip, channel, run, at);
                let (number, size) =
                    summary.cells[one].loudest(number(start), number(end), whole(channel, run))?;
                Some((*run, number, size))
            });
            let loud = loud.max_by(|one, other| one.2.total_cmp(&other.2));
            wanted.extend(loud.map(|(run, number, _)| (run, number)));
        }
        for (run, number) in wanted {
            has_any = true;
            if last.as_ref().is_none_or(|(known, _)| *known != number) {
                let part = part(&mut tape, strip, channel, run, number, size)?;
                last = Some((number, pitches.of(&part)));
            }
            if let Some((_, strong)) = &last {
                for (one, strong) in loudest.iter_mut().zip(strong) {
                    *one = one.max(*strong);
                }
            }
        }
        if has_any {
            for (row, strong) in loudest.iter().enumerate() {
                out[row * places + place] = level(*strong);
            }
        }
    }
    Ok(json!({
        "from": from,
        "to": to,
        "places": places,
        "rows": rows,
        "lowest": tidy(pitches.lowest / between),
        "highest": tidy(0.5 / between),
        "strong": STANDARD.encode(out),
        "is_exact": is_exact,
        // Taken apart in each place, and how many it would take for all of it.
        "parts": parts + u64::from(summary.is_some()),
        "all_parts": all as u64,
    }))
}

/// One byte for how strong a pitch is, in steps of half a decibel. The highest one is a wave that
/// fills all that the file can hold, and 0 means that nothing was measured there.
fn level(strong: f32) -> u8 {
    // A wave with twice the size has four times the strength.
    (255.0 + 2.0 * 10.0 * strong.max(1e-30).log10()).clamp(1.0, 255.0) as u8
}

/// So many values around a number of the channel, and 0 where there are none.
fn part(
    tape: &mut Tape<'_>,
    strip: &Strip,
    channel: &Channel,
    run: &Run,
    number: u64,
    size: usize,
) -> Result<Vec<f32>, No> {
    let whole = whole(channel, run);
    let half = size as u64 / 2;
    let from = number.saturating_sub(half).max(whole.0);
    let to = (number + half).min(whole.1);
    let mut part = vec![0f32; size];
    if from >= to {
        return Ok(part);
    }
    // The part can begin before the first number.
    let shift = (from + half - number) as usize;
    let region = &strip.regions[channel.region];
    let step = strip.step(channel);
    tape.blocks(
        region,
        from / channel.per,
        (to - 1) / channel.per + 1,
        &mut |first, bytes| {
            strip.pieces(channel, first, bytes, from, to, &mut |number, piece| {
                let mut at = shift + (number - from) as usize;
                channel.number.each(piece, step, &mut |some| {
                    for one in some {
                        let value = channel.value(*one) as f32;
                        if let Some(room) = part.get_mut(at) {
                            *room = if value.is_finite() { value } else { 0.0 };
                        }
                        at += 1;
                    }
                });
            });
            Ok(())
        },
    )?;
    // Something that stays the same is no pitch.
    let mean = part.iter().sum::<f32>() / (to - from) as f32;
    let own = shift..(shift + (to - from) as usize).min(size);
    for one in &mut part[own] {
        *one -= mean;
    }
    Ok(part)
}

/// All that is the same for each part.
struct Pitches {
    size: usize,
    /// Soft ends for a part, because hard ones would sound like a click.
    soft: Vec<f32>,
    /// The number of each place with its bits the other way round.
    order: Vec<usize>,
    turns: Vec<(f32, f32)>,
    /// From where to where each row goes, in waves per part.
    rows: Vec<(f32, f32)>,
    /// In waves for each number.
    lowest: f64,
    /// So that a wave that fills everything has the strength 1.
    scale: f32,
}

impl Pitches {
    fn new(size: usize, rows: usize, full: [f64; 2], channel: &Channel) -> Self {
        let bits = size.trailing_zeros();
        let turn = |i: usize, all: usize| 2.0 * PI * i as f64 / all as f64;
        // Each octave gets as much room as the next one, as on a piano.
        let highest = size as f64 / 2.0;
        let edge = |row: usize| highest.powf(1.0 - row as f64 / rows as f64) as f32;
        let most = ((full[1] - full[0]) / 2.0)
            .abs()
            .max(channel.gain.abs())
            .max(1e-300);
        Self {
            size,
            soft: (0..size)
                .map(|i| (0.5 - 0.5 * turn(i, size).cos()) as f32)
                .collect(),
            order: (0..size)
                .map(|i| i.reverse_bits() >> (usize::BITS - bits))
                .collect(),
            turns: (0..size / 2)
                .map(|i| (turn(i, size).cos() as f32, -turn(i, size).sin() as f32))
                .collect(),
            rows: (0..rows).map(|row| (edge(row + 1), edge(row))).collect(),
            lowest: 1.0 / size as f64,
            // Soft ends take half of a wave, and the other half is at the pitch below 0.
            scale: (4.0 / (most * size as f64)) as f32,
        }
    }

    /// How strong each row is, the highest pitch first.
    fn of(&self, part: &[f32]) -> Vec<f32> {
        let waves = self.waves(part);
        let strong = |at: usize| waves.get(at).copied().unwrap_or_default();
        self.rows
            .iter()
            .map(|(low, high)| {
                let (first, last) = (low.ceil() as usize, high.floor() as usize);
                match first <= last {
                    true => (first..=last).map(strong).fold(0.0, f32::max),
                    // Between two waves that were measured.
                    false => {
                        let middle = (low * high).sqrt();
                        let share = middle.fract();
                        let below = middle.floor() as usize;
                        strong(below) * (1.0 - share) + strong(below + 1) * share
                    }
                }
            })
            .collect()
    }

    /// The strength of each wave that fits into a part a whole number of times, up to the highest.
    fn waves(&self, part: &[f32]) -> Vec<f32> {
        let size = self.size;
        let own = |i: &usize| (part[*i] * self.soft[*i] * self.scale, 0.0);
        let mut all: Vec<(f32, f32)> = self.order.iter().map(own).collect();
        let mut long = 2;
        while long <= size {
            let every = size / long;
            for some in all.chunks_exact_mut(long) {
                let (even, odd) = some.split_at_mut(long / 2);
                let turns = self.turns.iter().step_by(every);
                for ((one, other), turn) in even.iter_mut().zip(odd).zip(turns) {
                    let turned = (
                        other.0 * turn.0 - other.1 * turn.1,
                        other.0 * turn.1 + other.1 * turn.0,
                    );
                    *other = (one.0 - turned.0, one.1 - turned.1);
                    *one = (one.0 + turned.0, one.1 + turned.1);
                }
            }
            long *= 2;
        }
        all[..=size / 2]
            .iter()
            .map(|(a, b)| a * a + b * b)
            .collect()
    }
}
