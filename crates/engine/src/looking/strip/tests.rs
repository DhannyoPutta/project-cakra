//! Small files made by hand, and what every format has to answer about them.

use std::sync::atomic::AtomicBool;

use base64::Engine;
use base64::engine::general_purpose::STANDARD;

use super::{
    Look, Make, No, Value, edf, json, pitches, signal_numbers, summary, tidy, wav, window,
};
use crate::looking::testing::{ask, seen};
use crate::looking::{Is, about, read};
use crate::things::tests::folder;
use crate::things::{Place, Thing};
use std::io::SeekFrom;

fn chunk(name: &[u8; 4], bytes: &[u8]) -> Vec<u8> {
    let mut all = name.to_vec();
    all.extend((bytes.len() as u32).to_le_bytes());
    all.extend(bytes);
    all.resize(all.len().next_multiple_of(2), 0);
    all
}

fn format(kind: u16, channels: u16, rate: u32, bits: u16) -> Vec<u8> {
    let block = channels * bits.div_ceil(8);
    let mut all = Vec::new();
    all.extend(kind.to_le_bytes());
    all.extend(channels.to_le_bytes());
    all.extend(rate.to_le_bytes());
    all.extend((rate * u32::from(block)).to_le_bytes());
    all.extend(block.to_le_bytes());
    all.extend(bits.to_le_bytes());
    chunk(b"fmt ", &all)
}

fn riff(chunks: &[Vec<u8>]) -> Vec<u8> {
    let mut all = b"RIFF\0\0\0\0WAVE".to_vec();
    all.extend(chunks.concat());
    all
}

/// 16 bits, the channels beside each other.
fn wav(channels: u16, rate: u32, values: &[i16]) -> Vec<u8> {
    let data: Vec<u8> = values.iter().flat_map(|one| one.to_le_bytes()).collect();
    riff(&[format(1, channels, rate, 16), chunk(b"data", &data)])
}

struct Measured<'a> {
    name: &'a str,
    unit: &'a str,
    /// The lowest and highest real value, and what the file has for them.
    real: [f64; 2],
    stored: [i32; 2],
    /// What each record has of it.
    records: Vec<Vec<u8>>,
}

fn measured<'a>(name: &'a str, unit: &'a str, records: &[&[i16]]) -> Measured<'a> {
    let bytes = |record: &&[i16]| record.iter().flat_map(|one| one.to_le_bytes()).collect();
    Measured {
        name,
        unit,
        real: [-100.0, 100.0],
        stored: [-1000, 1000],
        records: records.iter().map(bytes).collect(),
    }
}

/// The notes of each record, with room for 40 bytes.
fn said(records: &[&str]) -> Measured<'static> {
    let bytes = |record: &&str| {
        let mut bytes = record.as_bytes().to_vec();
        bytes.resize(40, 0);
        bytes
    };
    Measured {
        name: "EDF Annotations",
        unit: "",
        real: [-1.0, 1.0],
        stored: [-32768, 32767],
        records: records.iter().map(bytes).collect(),
    }
}

fn edf(kind: &str, every: &str, records: &str, channels: &[Measured<'_>]) -> Vec<u8> {
    let mut all = String::new();
    let mut add = |words: &str, wide: usize| all.push_str(&format!("{words:<wide$}"));
    add("0", 8);
    add("X", 80);
    add("Startdate", 80);
    add("02.08.51", 8);
    add("23.15.00", 8);
    add(&(256 * (channels.len() + 1)).to_string(), 8);
    add(kind, 44);
    add(records, 8);
    add(every, 8);
    add(&channels.len().to_string(), 4);
    let mut column = |wide: usize, of: &dyn Fn(&Measured<'_>) -> String| {
        for channel in channels {
            add(&of(channel), wide);
        }
    };
    column(16, &|one| one.name.to_owned());
    column(80, &|_| String::new());
    column(8, &|one| one.unit.to_owned());
    column(8, &|one| one.real[0].to_string());
    column(8, &|one| one.real[1].to_string());
    column(8, &|one| one.stored[0].to_string());
    column(8, &|one| one.stored[1].to_string());
    column(80, &|_| String::new());
    column(8, &|one| (one.records[0].len() / 2).to_string());
    column(32, &|_| String::new());
    let mut all = all.into_bytes();
    for record in 0..channels[0].records.len() {
        for channel in channels {
            all.extend(&channel.records[record]);
        }
    }
    all
}

fn npy(kind: &str, is_turned: bool, shape: &str, numbers: &[u8]) -> Vec<u8> {
    let turned = if is_turned { "True" } else { "False" };
    let mut words = format!("{{'descr': '{kind}', 'fortran_order': {turned}, 'shape': {shape}, }}");
    while (words.len() + 11) % 64 != 0 {
        words.push(' ');
    }
    words.push('\n');
    let mut all = b"\x93NUMPY\x01\0".to_vec();
    all.extend((words.len() as u16).to_le_bytes());
    all.extend(words.as_bytes());
    all.extend(numbers);
    all
}

fn floats(all: &[f32]) -> Vec<u8> {
    all.iter().flat_map(|one| one.to_le_bytes()).collect()
}

fn unpacked(packed: &Value) -> Vec<f32> {
    let bytes = STANDARD
        .decode(packed.as_str().expect("numbers"))
        .expect("base64");
    bytes
        .as_chunks()
        .0
        .iter()
        .map(|one| f32::from_le_bytes(*one))
        .collect()
}

fn window(file: &[u8], channels: &[usize], from: f64, to: f64, places: usize) -> Value {
    let wanted =
        json!({ "is": "window", "channels": channels, "from": from, "to": to, "places": places });
    ask("a", file, wanted).expect("a window")
}

/// The same numbers for the same start, without any order that one sees.
struct Chance(u64);

impl Chance {
    fn next(&mut self) -> u64 {
        self.0 ^= self.0 << 13;
        self.0 ^= self.0 >> 7;
        self.0 ^= self.0 << 17;
        self.0
    }

    fn below(&mut self, most: usize) -> usize {
        (self.next() % most as u64) as usize
    }

    fn values(&mut self, many: usize) -> Vec<i16> {
        (0..many).map(|_| self.next() as i16).collect()
    }
}

#[test]
fn a_sound_says_what_it_is() {
    let file = wav(2, 4, &[0, 16384, -32768, 32767, 0, 0, 0, 0]);
    let about = seen("a.txt", &file);
    assert_eq!(
        (&about["kind"], &about["shape"]),
        (&json!("wav"), &json!("strip"))
    );
    let own = &about["about"];
    assert_eq!(
        (&own["long"], &own["has_time"], &own["notes"]),
        (&json!(1.0), &json!(true), &json!([]))
    );
    let left = &own["channels"][0];
    assert_eq!((&left["name"], &left["many"]), (&json!("left"), &json!(4)));
    assert_eq!(left["rate"], 4.0);
    let highest = left["full"][1].as_f64().expect("a number");
    assert!((highest - 32767.0 / 32768.0).abs() < 1e-9, "{highest}");
    assert_eq!(own["channels"][1]["name"], "right");
    let got = window(&file, &[1, 0], 0.0, 1.0, 100);
    let right = &got["channels"][0];
    assert_eq!(
        (&right["channel"], &right["runs"][0]["every"]),
        (&json!(1), &json!(0.25))
    );
    assert_eq!(
        unpacked(&right["runs"][0]["values"]),
        [0.5, 32767.0 / 32768.0, 0.0, 0.0]
    );
    assert_eq!(
        unpacked(&got["channels"][1]["runs"][0]["values"]),
        [0.0, -1.0, 0.0, 0.0]
    );
}

#[test]
fn sounds_are_written_in_many_ways() {
    let two = |kind: u16, bits: u16, data: &[u8]| {
        let file = riff(&[
            chunk(b"junk", b"odd"),
            chunk(b"data", data),
            format(kind, 1, 8, bits),
        ]);
        unpacked(&window(&file, &[0], 0.0, 0.25, 9)["channels"][0]["runs"][0]["values"])
    };
    assert_eq!(two(1, 8, &[0, 192]), [-1.0, 0.5]);
    assert_eq!(two(1, 24, &[0, 0, 128, 0, 0, 64]), [-1.0, 0.5]);
    assert_eq!(two(1, 32, &[0, 0, 0, 128, 0, 0, 0, 64]), [-1.0, 0.5]);
    assert_eq!(two(3, 32, &floats(&[-1.5, 0.25])), [-1.5, 0.25]);
    let long: Vec<u8> = [-1.5f64, 0.25]
        .iter()
        .flat_map(|one| one.to_le_bytes())
        .collect();
    assert_eq!(two(3, 64, &long), [-1.5, 0.25]);
    // The longer way to say it, with the kind further behind, and a place for each channel.
    let mut own = format(0xfffe, 3, 8, 16)[8..].to_vec();
    own.extend([22, 0, 16, 0, 0b1011, 0, 0, 0, 1, 0]);
    own.extend([0; 14]);
    let file = riff(&[chunk(b"fmt ", &own), chunk(b"data", &[0, 64, 0, 0, 0, 0])]);
    let about = seen("a", &file);
    let name = |one: usize| about["about"]["channels"][one]["name"].clone();
    assert_eq!(
        [name(0), name(1), name(2)],
        ["front left", "front right", "low"]
    );
    let packed = riff(&[format(7, 1, 8, 8), chunk(b"data", b"ab")]);
    let why = ask(
        "a",
        &packed,
        json!({ "is": "at", "channels": [0], "at": 0.0 }),
    );
    let why = why.expect_err("packed");
    assert_eq!(
        why,
        No::Wrong("`a` is packed (µ-law), and only plain sound can be read here".to_owned())
    );
}

#[test]
fn a_recording_that_was_cut_off_shows_what_is_there() {
    let whole = wav(1, 4, &[1, 2, 3, 4, 5, 6, 7, 8]);
    let long = |file: &[u8]| {
        let about = &seen("a", file)["about"];
        (
            about["long"].clone(),
            about["notes"][0].as_str().unwrap_or_default().to_owned(),
        )
    };
    let cut = &whole[..whole.len() - 6];
    let said = "This recording was cut off: only 62% of what its start promises is there.";
    assert_eq!(long(cut), (json!(1.25), said.to_owned()));
    for size in [0, u32::MAX] {
        let mut file = whole.clone();
        let at = file.len() - 20;
        file[at..at + 4].copy_from_slice(&size.to_le_bytes());
        let (long, said) = long(&file);
        assert_eq!(long, 2.0);
        assert!(
            said.starts_with("This recording was not finished"),
            "{said}"
        );
    }
    // No sound at all is not the same.
    let empty = riff(&[
        format(1, 1, 4, 16),
        chunk(b"data", b""),
        chunk(b"LIST", b"INFOx"),
    ]);
    assert_eq!(long(&empty), (json!(0.0), String::new()));
    assert_eq!(
        window(&empty, &[0], 0.0, 1.0, 3)["channels"][0]["channel"],
        0
    );
}

#[test]
fn marks_of_a_sound_have_words_and_a_length() {
    let cue = |id: u32, at: u32| [id, at, 0, 0, 0, at].map(u32::to_le_bytes).concat();
    let mut cues = 4u32.to_le_bytes().to_vec();
    cues.extend([cue(7, 4), cue(8, 2), cue(9, 6), cue(10, 5000)].concat());
    let mut words = b"adtl".to_vec();
    words.extend(chunk(b"labl", b"\x07\0\0\0cough\0"));
    words.extend(chunk(b"labl", b"\x08\0\0\0door\0"));
    words.extend(chunk(b"ltxt", b"\x07\0\0\0\x02\0\0\0rgn "));
    let data = chunk(b"data", &[0; 16]);
    let file = riff(&[
        format(1, 1, 4, 16),
        chunk(b"cue ", &cues),
        data,
        chunk(b"LIST", &words),
    ]);
    let marks = &seen("a", &file)["about"]["marks"];
    let wanted = json!({
        "kinds": ["cough", "door", "mark"], "kind": [1, 0, 2], "at": [0.5, 1.0, 1.5], "long": [0.0, 0.5, 0.0], "has_more": false,
    });
    assert_eq!(marks, &wanted);
}

#[test]
fn a_heart_has_channels_with_their_own_units_and_rates() {
    let file = edf(
        "",
        "2",
        "2",
        &[
            measured("I", "mV", &[&[0, 1000, -1000, 500], &[10, 20, 30, 40]]),
            measured("Warmth", "degC", &[&[100], &[200]]),
        ],
    );
    let about = seen("heart.edf", &file);
    assert_eq!(about["kind"], "edf");
    let own = &about["about"];
    assert_eq!(
        (&own["long"], &own["begins"]),
        (&json!(4.0), &json!("2051-08-02 23:15:00"))
    );
    let warm = json!({ "name": "Warmth", "unit": "degC", "rate": 0.5, "many": 2, "full": [-100.0, 100.0] });
    assert_eq!(
        (&own["channels"][1], &own["channels"][0]["rate"]),
        (&warm, &json!(2.0))
    );
    let got = window(&file, &[0, 1], 0.0, 4.0, 100);
    let values = |one: usize| unpacked(&got["channels"][one]["runs"][0]["values"]);
    assert_eq!(values(0), [0.0, 100.0, -100.0, 50.0, 1.0, 2.0, 3.0, 4.0]);
    assert_eq!(values(1), [10.0, 20.0]);
    // Only a part of it, with one value more at each side for the line that comes from there.
    let part = window(&file, &[0], 1.0, 2.0, 100);
    let run = &part["channels"][0]["runs"][0];
    assert_eq!(
        (&run["at"], unpacked(&run["values"])),
        (&json!(0.5), vec![100.0, -100.0, 50.0, 1.0])
    );
}

#[test]
fn notes_become_marks_and_a_gap_stays_empty() {
    let values = |start: i16| [start, start + 1, start + 2, start + 3];
    let records = [values(0), values(10), values(20)];
    let records: Vec<&[i16]> = records.iter().map(|one| &one[..]).collect();
    let file = edf(
        "EDF+D",
        "1",
        "3",
        &[
            measured("Fz", "uV", &records),
            said(&[
                "+5\x14\x14\0+5.5\x151.5\x14spike\x14\0",
                "+6\x14\x14\0",
                "+20\x14\x14\0+20\x14end\x14spike\x14\0",
            ]),
        ],
    );
    let about = seen("a", &file);
    let own = &about["about"];
    assert_eq!(own["channels"].as_array().expect("channels").len(), 1);
    assert_eq!(
        (&own["long"], &own["gaps"]),
        (&json!(16.0), &json!([[2.0, 15.0]]))
    );
    let marks = json!({
        "kinds": ["spike", "end"], "kind": [0, 1, 0], "at": [0.5, 15.0, 15.0], "long": [1.5, 0.0, 0.0], "has_more": false,
    });
    assert_eq!(own["marks"], marks);
    // Near, the two parts are two lines. Far, the places between them have nothing.
    let near = window(&file, &[0], 0.0, 16.0, 100);
    let runs = near["channels"][0]["runs"]
        .as_array()
        .expect("runs")
        .clone();
    assert_eq!(
        (
            runs.len(),
            &runs[1]["at"],
            unpacked(&runs[1]["values"]).len()
        ),
        (2, &json!(15.0), 4)
    );
    let far = window(&file, &[0], 0.0, 16.0, 8);
    let low = unpacked(&far["channels"][0]["low"]);
    let is_there: Vec<bool> = low.iter().map(|one| !one.is_nan()).collect();
    assert_eq!(
        is_there,
        [true, false, false, false, false, false, false, true]
    );
    let at = |at: f64| {
        ask("a", &file, json!({ "is": "at", "channels": [0], "at": at })).expect("it")["channels"]
            [0]
        .clone()
    };
    assert_eq!(at(1.3), json!({ "channel": 0, "at": 1.25, "value": 1.1 }));
    assert_eq!(at(9.0), json!({ "channel": 0, "at": null, "value": null }));
    assert_eq!(at(16.0)["value"], 2.3);
}

#[test]
fn a_measurement_that_was_not_finished_shows_what_is_there() {
    let note = |records: &str, cut: usize| {
        let file = edf(
            "",
            "1",
            records,
            &[measured("a", "V", &[&[1, 2], &[3, 4], &[5, 6]])],
        );
        let about = seen("a", &file[..file.len() - cut])["about"].clone();
        (
            about["long"].clone(),
            about["notes"][0].as_str().unwrap_or_default().to_owned(),
        )
    };
    assert_eq!(note("3", 0), (json!(3.0), String::new()));
    let said = "This file was cut off: 1 of its 3 records are there.";
    assert_eq!(note("3", 5), (json!(1.0), said.to_owned()));
    assert!(
        note("-1", 0)
            .1
            .starts_with("This recording was not finished")
    );
    assert!(note("2", 0).1.starts_with("Its start speaks of 2 records"));
}

#[test]
fn a_row_of_numbers_is_a_strip_and_a_table_of_them_can_be_one() {
    let row = npy("<f4", false, "(3,)", &floats(&[1.0, f32::NAN, -2.5]));
    let about = seen("a.npy", &row);
    assert_eq!(
        (&about["kind"], &about["about"]["long"]),
        (&json!("signal_numbers"), &json!(3.0))
    );
    assert_eq!(
        (
            &about["about"]["has_time"],
            &about["about"]["channels"][0]["rate"]
        ),
        (&json!(false), &Value::Null)
    );
    let got = unpacked(&window(&row, &[0], 0.0, 3.0, 9)["channels"][0]["runs"][0]["values"]);
    assert!(
        got[0] == 1.0 && got[1].is_nan() && got[2] == -2.5,
        "{got:?}"
    );

    // Two channels with three numbers each, beside each other and behind each other.
    let as_strip = |file: &[u8]| {
        let folder = folder(&[("a", file)]);
        let thing =
            Thing::open(&Place::Folder(folder.path().to_owned()), Some("a"), "a").expect("a file");
        let stop = AtomicBool::new(false);
        let own = about_as(&thing, &stop);
        assert_ne!(own.0, "signal_numbers", "a table is only maybe a strip");
        let wanted = json!({ "is": "window", "channels": own.1, "from": 0, "to": 3, "places": 9 });
        let got = read(&thing, Some("signal_numbers"), wanted, false, &stop).expect("a window");
        let channels = got["channels"].as_array().expect("channels").clone();
        channels
            .iter()
            .map(|one| unpacked(&one["runs"][0]["values"]))
            .collect::<Vec<_>>()
    };
    let numbers: Vec<u8> = [1i16, 2, 3, 4, 5, 6]
        .iter()
        .flat_map(|one| one.to_be_bytes())
        .collect();
    let beside = [vec![1.0, 3.0, 5.0], vec![2.0, 4.0, 6.0]];
    let behind = [vec![1.0, 2.0, 3.0], vec![4.0, 5.0, 6.0]];
    assert_eq!(as_strip(&npy(">i2", false, "(3, 2)", &numbers)), beside);
    assert_eq!(as_strip(&npy(">i2", true, "(3, 2)", &numbers)), behind);
    assert_eq!(as_strip(&npy(">i2", false, "(2, 3)", &numbers)), behind);
    assert_eq!(as_strip(&npy(">i2", true, "(2, 3)", &numbers)), beside);
    // The second channel is not whole.
    assert_eq!(
        as_strip(&npy(">i2", false, "(2, 3)", &numbers[..8])),
        behind[..1]
    );
    let is_sure = |file: &[u8]| {
        let folder = folder(&[("a", file)]);
        let thing = Thing::open(&Place::Folder(folder.path().to_owned()), Some("a"), "a");
        let is = (signal_numbers::READER.is)(&thing.expect("a file"));
        matches!(is, Is::Sure(_))
    };
    assert!(is_sure(&row));
    for other in ["(3, 2, 1)", "(100, 100)", "()", "(-3,)", "(x,)"] {
        assert!(!is_sure(&npy("<f4", false, other, &[0; 24])), "{other}");
    }
    assert!(!is_sure(&npy("<c8", false, "(3,)", &[0; 24])));
}

/// What it is by itself, and the channels that it has as a strip.
fn about_as(thing: &Thing, stop: &AtomicBool) -> (String, Vec<usize>) {
    let own = about(thing, None, false, stop).expect("something");
    let strip = about(thing, Some("signal_numbers"), false, stop).expect("a strip");
    let channels = strip["about"]["channels"]
        .as_array()
        .expect("channels")
        .len();
    (
        own["kind"].as_str().expect("a kind").to_owned(),
        (0..channels).collect(),
    )
}

/// The lowest and highest of each place, counted in the slowest way.
fn slowly(values: &[f64], from: usize, to: usize, places: usize) -> Vec<(f32, f32)> {
    let long = to - from;
    let in_place = |place: usize| (from..to).filter(move |at| (at - from) * places / long == place);
    let ends = |place: usize| {
        let own = in_place(place).map(|at| values[at] as f32);
        own.fold((f32::NAN, f32::NAN), |ends, one| {
            (ends.0.min(one), ends.1.max(one))
        })
    };
    (0..places).map(ends).collect()
}

#[test]
fn each_place_has_the_lowest_and_highest_of_all_its_values() {
    let mut chance = Chance(7);
    let values = chance.values(3 * 5000);
    let sound = wav(3, 1, &values);
    let of = |one: usize| -> Vec<f64> {
        values
            .iter()
            .skip(one)
            .step_by(3)
            .map(|one| f64::from(*one) / 32768.0)
            .collect()
    };
    for _ in 0..40 {
        let from = chance.below(4000);
        let (to, places) = (
            from + 200 + chance.below(5000 - from - 200 + 1),
            1 + chance.below(150),
        );
        let got = window(&sound, &[2, 0], from as f64, to as f64, places);
        for (at, one) in [2, 0].into_iter().enumerate() {
            let own = &got["channels"][at];
            let pairs: Vec<(f32, f32)> = unpacked(&own["low"])
                .into_iter()
                .zip(unpacked(&own["high"]))
                .collect();
            assert_eq!(
                pairs,
                slowly(&of(one), from, to, places),
                "{from} to {to} in {places}"
            );
        }
    }
}

fn look<'a>(thing: &'a Thing, stop: &'a AtomicBool) -> Look<'a> {
    Look {
        thing,
        ask: Value::Null,
        knows: false,
        stop,
    }
}

#[test]
fn the_summary_leaves_out_no_peak() {
    let mut chance = Chance(11);
    let mut quiet: Vec<i16> = chance
        .values(200_010)
        .iter()
        .map(|one| one % 10_000)
        .collect();
    let many = quiet.len();
    // One at each end, and some between.
    let mut peaks = vec![0, many - 1];
    peaks.extend((0..30).map(|_| chance.below(many)));
    for peak in &peaks {
        quiet[*peak] = if peak % 2 == 0 { 30_000 } else { -30_000 };
    }
    let short: Vec<&[i16]> = quiet.chunks(130).take(1538).collect();
    let files = [
        ("sound", wav(1, 1, &quiet)),
        (
            "measurement",
            edf("", "130", "-1", &[measured("a", "V", &short)]),
        ),
    ];
    for (name, file) in files {
        let folder = folder(&[("a", &file)]);
        let thing =
            Thing::open(&Place::Folder(folder.path().to_owned()), Some("a"), "a").expect("a file");
        let stop = AtomicBool::new(false);
        let look = look(&thing, &stop);
        let make: Make = if name == "sound" {
            wav::make
        } else {
            edf::make
        };
        let strip = make(&look).expect("a strip");
        let long = strip.long();
        let of = || window::read(&look, &strip, &[0], 0.0, long, 200).expect("a window");
        let exact = of();
        summary::of(&look, &strip).expect("a summary");
        let quick = of();
        let own = |got: &Value, side: &str| unpacked(&got["channels"][0][side]);
        assert_eq!(
            (own(&quick, "low").len(), own(&quick, "high").len()),
            (200, 200)
        );
        assert!(quick != exact, "{name} did not come from the summary");
        let most = own(&exact, "high").into_iter().fold(0.0, f32::max);
        for (at, (low, high)) in own(&quick, "low")
            .iter()
            .zip(own(&quick, "high"))
            .enumerate()
        {
            assert!(
                !low.is_nan() && !high.is_nan(),
                "{name}: nothing in place {at}"
            );
        }
        for peak in peaks.iter().filter(|peak| (**peak as f64) < long) {
            let place = peak * 200 / long as usize;
            // The edges of a place move by less than half of a cell.
            let near = place.saturating_sub(1)..(place + 2).min(200);
            let (low, high) = (own(&quick, "low"), own(&quick, "high"));
            let is_seen = near.clone().any(|at| high[at] >= most)
                || near.clone().any(|at| low[at] <= -most * 0.99);
            assert!(is_seen, "{name}: the peak at {peak} is lost");
        }
    }
}

#[test]
fn a_stretch_says_what_is_in_it() {
    let file = edf(
        "EDF+D",
        "1",
        "3",
        &[
            measured("Fz", "uV", &[&[10, 20], &[30, -40], &[1000, 0]]),
            said(&["+0\x14\x14\0", "+1\x14\x14\0", "+9\x14\x14\0"]),
        ],
    );
    let ask = |from: f64, to: f64| {
        let got = ask(
            "a",
            &file,
            json!({ "is": "stretch", "channels": [0], "from": from, "to": to }),
        );
        got.expect("a stretch")["channels"][0].clone()
    };
    let first = ask(0.0, 2.0);
    let ends = json!([
        first["many"],
        first["low"],
        first["low_at"],
        first["high"],
        first["high_at"],
        first["mean"]
    ]);
    assert_eq!(ends, json!([4, -4.0, 1.5, 3.0, 1.0, 0.5]));
    let near =
        |name: &str, wanted: f64| (first[name].as_f64().expect("a number") - wanted).abs() < 1e-9;
    assert!(
        near("loud", (30f64 / 4.0).sqrt()) && near("spread", (30f64 / 4.0 - 0.25).sqrt()),
        "{first}"
    );
    let last = ask(1.5, 20.0);
    assert_eq!((&last["many"], &last["high_at"]), (&json!(3), &json!(9.0)));
    let gap = ask(3.0, 8.0);
    assert_eq!(
        (&gap["many"], &gap["mean"], &gap["low"]),
        (&json!(0), &Value::Null, &Value::Null)
    );
}

#[test]
fn values_without_an_end_have_no_known_spread() {
    let file = npy(
        "<f4",
        false,
        "(4,)",
        &floats(&[1.0, 5.0, f32::INFINITY, 2.0]),
    );
    let ask_for = json!({ "is": "stretch", "channels": [0], "from": 0, "to": 4 });
    let got = ask("a.npy", &file, ask_for).expect("a stretch");
    let one = &got["channels"][0];
    assert_eq!((&one["spread"], &one["mean"]), (&Value::Null, &Value::Null));
    assert_eq!(one["low"], 1.0);
}

#[test]
fn a_pitch_shows_where_it_belongs() {
    let rate = 8000;
    let wave =
        |pitch: f64, at: usize| (at as f64 / f64::from(rate) * pitch * std::f64::consts::TAU).sin();
    // First a deep one that fills everything, and then a high one with a tenth of that.
    let sound: Vec<i16> = (0..16000)
        .map(|at| match at < 8000 {
            true => (wave(500.0, at) * 32767.0) as i16,
            false => (wave(2000.0, at) * 3276.7) as i16,
        })
        .collect();
    let file = wav(1, rate, &sound);
    let wanted =
        json!({ "is": "pitches", "channel": 0, "from": 0, "to": 2, "places": 20, "rows": 64 });
    let got = ask("a", &file, wanted).expect("pitches");
    let strong = STANDARD
        .decode(got["strong"].as_str().expect("bytes"))
        .expect("base64");
    let (low, high) = (
        got["lowest"].as_f64().expect("a pitch"),
        got["highest"].as_f64().expect("a pitch"),
    );
    assert_eq!((high, &got["is_exact"]), (4000.0, &json!(true)));
    let loudest = |place: usize| {
        let row = (0..64)
            .max_by_key(|row| strong[row * 20 + place])
            .expect("a row");
        (
            high * (low / high).powf((row as f64 + 0.5) / 64.0),
            strong[row * 20 + place],
        )
    };
    let (pitch, level) = loudest(3);
    assert!(
        (450.0..550.0).contains(&pitch) && level >= 253,
        "{pitch} {level}"
    );
    let (pitch, level) = loudest(15);
    // A tenth is 20 decibels less, and a step has a half.
    assert!(
        (1800.0..2200.0).contains(&pitch) && (212..=216).contains(&level),
        "{pitch} {level}"
    );
}

#[test]
fn pitches_of_much_say_that_they_are_only_a_part_of_it() {
    let mut chance = Chance(5);
    let mut sound: Vec<i16> = chance.values(3_000_000).iter().map(|one| one % 9).collect();
    for (at, one) in sound[2_000_000..2_000_128].iter_mut().enumerate() {
        *one = if at % 8 < 4 { 30_000 } else { -30_000 };
    }
    let file = wav(1, 8000, &sound);
    let folder = folder(&[("a", &file)]);
    let thing =
        Thing::open(&Place::Folder(folder.path().to_owned()), Some("a"), "a").expect("a file");
    let stop = AtomicBool::new(false);
    let look = look(&thing, &stop);
    let strip = wav::make(&look).expect("a strip");
    let of = || pitches::read(&look, &strip, 0, 0.0, strip.long(), 1500, 32).expect("pitches");
    let got = of();
    assert_eq!(
        (&got["is_exact"], &got["parts"]),
        (&json!(false), &json!(5))
    );
    // With the summary, the loudest moment is always there.
    summary::of(&look, &strip).expect("a summary");
    let got = of();
    let strong = STANDARD
        .decode(got["strong"].as_str().expect("bytes"))
        .expect("base64");
    let highest = (0..32).map(|row| strong[row * 1500 + 1000]).max();
    assert!(highest > Some(230), "{highest:?}");
}

#[test]
fn a_very_large_file_asks_first_and_shows_its_start() {
    let folder = folder(&[("a", &wav(1, 48_000, &[1, 2, 3, 4]))]);
    // With nothing in it, so it takes no room on the disk.
    let path = folder.path().join("a");
    let file = std::fs::OpenOptions::new()
        .write(true)
        .open(path)
        .expect("a file");
    // More than the 32 bits of a length can say.
    let bytes = 5_000_000_000u64;
    file.set_len(bytes).expect("a long file");
    let thing =
        Thing::open(&Place::Folder(folder.path().to_owned()), Some("a"), "a").expect("a file");
    let stop = AtomicBool::new(false);
    let own = about(&thing, None, false, &stop).expect("a sound");
    // The start says that there are 4 values.
    assert_eq!(
        own["about"]["long"],
        json!(4.0 / 48_000.0).as_f64().map(tidy).expect("a time")
    );
    let mut start = std::fs::OpenOptions::new()
        .write(true)
        .open(folder.path().join("a"))
        .expect("a file");
    std::io::Seek::seek(&mut start, SeekFrom::Start(40)).expect("the length");
    std::io::Write::write_all(&mut start, &u32::MAX.to_le_bytes()).expect("the length");
    drop(start);
    let thing =
        Thing::open(&Place::Folder(folder.path().to_owned()), Some("a"), "a").expect("a file");
    let own = about(&thing, None, false, &stop).expect("a sound")["about"].clone();
    let (long, quick) = (
        own["long"].as_f64().expect("long"),
        own["quick"].as_f64().expect("quick"),
    );
    let ask = |to: f64| {
        let wanted = json!({ "is": "window", "channels": [0], "from": 0, "to": to, "places": 100 });
        read(&thing, None, wanted, false, &stop)
    };
    assert!(
        long > 30_000.0 && quick > 300.0 && quick < 400.0,
        "{long} {quick}"
    );
    let first = ask(quick).expect("the start");
    assert_eq!(unpacked(&first["channels"][0]["high"])[0], 4.0 / 32768.0);
    assert_eq!(
        ask(long).expect_err("a lot"),
        No::Heavy((bytes - 44) / 2 * 2)
    );
}

#[test]
fn a_sound_that_lost_its_last_bit_is_not_said_to_be_all_there() {
    let file = wav(1, 8000, &[5; 1000]);
    let about = seen("a", &file[..file.len() - 2]);
    let note = about["about"]["notes"][0].as_str().expect("a note");
    assert!(note.contains("only more than 99% of"), "{note}");
}

#[test]
fn a_file_with_nothing_but_notes_shows_them() {
    let notes = said(&[
        "+0\x14\x14\0+0\x1530\x14sleep\x14\0",
        "+30\x1560\x14awake\x14\0",
    ]);
    let own = seen("a", &edf("EDF+C", "0", "2", &[notes]))["about"].clone();
    assert_eq!(
        (&own["long"], &own["has_time"]),
        (&json!(90.0), &json!(true))
    );
    assert_eq!(own["marks"]["kinds"], json!(["sleep", "awake"]));
    assert_eq!(own["marks"]["at"], json!([0.0, 30.0]));
    assert_eq!(own["channels"], json!([]));
    assert_eq!(own["gaps"], json!([]));
    assert_eq!(
        own["notes"],
        json!(["It has notes, and nothing that was measured."])
    );
    // With values that have no time, nobody knows where a note belongs.
    let records: [&[i16]; 2] = [&[1, 2], &[3, 4]];
    let notes = said(&["+0\x14\x14\0+0\x14sleep\x14\0", "+1\x14\x14\0"]);
    let file = edf("EDF+C", "0", "2", &[measured("a", "V", &records), notes]);
    let own = seen("a", &file)["about"].clone();
    assert_eq!(own["has_time"], false);
    let note = own["notes"][0].as_str().expect("a note");
    assert!(note.contains("its notes do not show"), "{note}");
}

#[test]
fn a_record_that_begins_a_little_early_does_not_lose_the_gaps() {
    let values: Vec<i16> = (0..5000).collect();
    let records = [&values[..]; 4];
    let gaps = |times: [&str; 4]| {
        let times = times.map(|time| format!("+{time}\x14\x14\0"));
        let times: Vec<&str> = times.iter().map(String::as_str).collect();
        let file = edf(
            "EDF+D",
            "1",
            "4",
            &[measured("a", "V", &records), said(&times)],
        );
        let own = seen("a", &file)["about"].clone();
        (
            own["gaps"].clone(),
            own["notes"].as_array().map_or(0, Vec::len),
        )
    };
    let (found, notes) = gaps(["0", "0.99", "7200", "7201.0003"]);
    assert_eq!((found, notes), (json!([[2.0, 7200.0]]), 0));
    // This one really goes back.
    let (found, notes) = gaps(["0", "1", "0.5", "7200"]);
    assert_eq!((found, notes), (json!([]), 1));
}

#[test]
fn a_slow_channel_keeps_its_peak_on_its_side_of_a_gap() {
    // One value in each second, and a pause after 1,000 of them.
    let mut values = vec![[1i16]; 40_000];
    values[999] = [900];
    let times: Vec<String> = (0..values.len())
        .map(|at| format!("+{}\x14\x14\0", if at < 1000 { at } else { at + 100_000 }))
        .collect();
    let records: Vec<&[i16]> = values.iter().map(|one| &one[..]).collect();
    let times: Vec<&str> = times.iter().map(String::as_str).collect();
    let file = edf(
        "EDF+D",
        "1",
        "-1",
        &[measured("a", "V", &records), said(&times)],
    );
    let folder = folder(&[("a", &file)]);
    let thing =
        Thing::open(&Place::Folder(folder.path().to_owned()), Some("a"), "a").expect("a file");
    let stop = AtomicBool::new(false);
    let look = look(&thing, &stop);
    let strip = edf::make(&look).expect("a strip");
    summary::of(&look, &strip).expect("a summary");
    let got = window::read(&look, &strip, &[0], 0.0, strip.long(), 140).expect("a window");
    let high = unpacked(&got["channels"][0]["high"]);
    assert!(high[0] > 89.0, "{}", high[0]);
    let after = high[1..].iter().copied().fold(0.0, f32::max);
    assert!(after < 1.0, "{after} after the gap");
}

/// The strength of each row and place.
fn strengths(got: &Value) -> Vec<Vec<u8>> {
    let all = STANDARD.decode(got["strong"].as_str().expect("bytes"));
    let places = got["places"].as_u64().expect("places") as usize;
    all.expect("base64")
        .chunks(places)
        .map(<[u8]>::to_vec)
        .collect()
}

#[test]
fn what_stays_the_same_has_no_pitch_at_its_ends_either() {
    let records = [&[500i16; 250][..]; 8];
    let file = edf("", "1", "8", &[measured("a", "V", &records)]);
    let wanted =
        json!({ "is": "pitches", "channel": 0, "from": 0, "to": 8, "places": 40, "rows": 32 });
    let got = strengths(&ask("a", &file, wanted).expect("pitches"));
    let most = got.iter().flatten().max();
    assert!(most < Some(&40), "{most:?}");
}

#[test]
fn pitches_of_a_short_part_between_long_gaps_show() {
    // The quiet part comes first in its place, and the loud one between two of the moments that are looked at.
    let quiet: Vec<i16> = (0..250).map(|at| at % 2).collect();
    let loud: Vec<i16> = (0..250)
        .map(|at| if at % 10 < 5 { 900 } else { -900 })
        .collect();
    let records = [&quiet[..], &loud[..], &quiet[..]];
    let notes = said(&["+0\x14\x14\0", "+70\x14\x14\0", "+9999\x14\x14\0"]);
    let file = edf("EDF+D", "1", "3", &[measured("a", "V", &records), notes]);
    let wanted =
        json!({ "is": "pitches", "channel": 0, "from": 0, "to": 10000, "places": 200, "rows": 32 });
    let got = strengths(&ask("a", &file, wanted).expect("pitches"));
    let most = |place: usize| got.iter().map(|row| row[place]).max().expect("rows");
    assert!(
        most(0) > 0 && most(1) > 220 && most(199) > 0,
        "{} {} {}",
        most(0),
        most(1),
        most(199)
    );
    assert_eq!(most(50), 0);
    // A channel that does not say what its numbers mean has no loudness, but it has a time.
    let mut plain = measured("a", "V", &records);
    plain.real = [0.0, 0.0];
    let file = edf("", "1", "3", &[plain]);
    let wanted =
        json!({ "is": "pitches", "channel": 0, "from": 0, "to": 3, "places": 9, "rows": 9 });
    let trouble = format!("{:?}", ask("a", &file, wanted).expect_err("no pitches"));
    assert!(trouble.contains("no scale"), "{trouble}");
}

#[test]
fn broken_files_never_stop_the_core() {
    let good = [
        wav(2, 8, &Chance(3).values(400)),
        edf(
            "EDF+D",
            "1",
            "3",
            &[
                measured("Fz", "uV", &[&[1; 9], &[2; 9], &[3; 9]]),
                said(&[
                    "+0\x14\x14\0+1\x15zz\x14a\x14\0",
                    "+4\x14\x14\0",
                    "+2\x14\x14\0",
                ]),
            ],
        ),
        npy("<f8", false, "(2, 20)", &[7; 320]),
        npy("<i4", false, "(70,)", &[7; 280]),
    ];
    let mut chance = Chance(99);
    for file in &good {
        for round in 0..300 {
            let mut file = file.clone();
            match round % 3 {
                0 => file.truncate(chance.below(file.len())),
                1 => {
                    for _ in 0..1 + chance.below(6) {
                        let at = chance.below(file.len().min(900));
                        file[at] = chance.next() as u8;
                    }
                }
                // Large numbers where a length or a count can be.
                _ => {
                    let at = chance.below(file.len().min(900) - 8);
                    let with: &[u8] = [
                        &[255; 4][..],
                        b"99999999",
                        b"-1",
                        &[0; 4],
                        &[255, 255, 255, 127],
                    ][chance.below(5)];
                    file[at..at + with.len()].copy_from_slice(with);
                }
            }
            try_all(&file, &mut chance);
        }
    }
    for size in [0, 11, 300, 5000] {
        let odd: Vec<u8> = (0..size).map(|_| chance.next() as u8).collect();
        for start in [
            &b"RIFF\0\0\0\0WAVEfmt "[..],
            b"0       ",
            b"\x93NUMPY\x01\0",
        ] {
            try_all(&[start, &odd].concat(), &mut chance);
        }
    }
}

/// Asks everything about a file. The answer does not matter, only that there is one.
fn try_all(file: &[u8], chance: &mut Chance) {
    let folder = folder(&[("a", file)]);
    let thing =
        Thing::open(&Place::Folder(folder.path().to_owned()), Some("a"), "a").expect("a file");
    let stop = AtomicBool::new(false);
    for kind in ["wav", "edf", "signal_numbers"] {
        let Ok(own) = about(&thing, Some(kind), true, &stop) else {
            continue;
        };
        let long = own["about"]["long"].as_f64().unwrap_or(1.0);
        let many = own["about"]["channels"].as_array().expect("channels").len();
        let channels: Vec<usize> = (0..many.min(3)).collect();
        let places = 1 + chance.below(60);
        for (from, to) in [
            (0.0, long),
            (long / 3.0, long / 2.0),
            (-5.0, 1e300),
            (long, long + 1.0),
            (f64::MIN, f64::MAX),
        ] {
            for wanted in [
                json!({ "is": "window", "channels": channels, "from": from, "to": to, "places": places }),
                json!({ "is": "stretch", "channels": channels, "from": from, "to": to }),
                json!({ "is": "at", "channels": channels, "at": from }),
                json!({ "is": "pitches", "channel": 0, "from": from, "to": to, "places": places, "rows": 9 }),
            ] {
                _ = read(&thing, Some(kind), wanted, true, &stop);
            }
        }
        let look = look(&thing, &stop);
        let make: Make = match kind {
            "wav" => wav::make,
            "edf" => edf::make,
            _ => signal_numbers::make,
        };
        if let Ok(strip) = make(&look) {
            _ = summary::of(&look, &strip);
            _ = window::read(&look, &strip, &channels, 0.0, long, 7);
        }
    }
}

/// How long it takes with a real recording of an hour. `HOUR` names the file.
#[test]
#[ignore = "needs a large file, and only says something with --release"]
fn an_hour_of_sound_is_there_at_once() {
    let path = std::env::var("HOUR").expect("HOUR names a sound");
    let stop = AtomicBool::new(false);
    let place = Place::Alone(path.into());
    let time = |what: &str, wanted: Value| {
        let start = std::time::Instant::now();
        let thing = Thing::open(&place, None, "hour").expect("a file");
        let got = match wanted.is_null() {
            true => about(&thing, None, false, &stop),
            false => read(&thing, None, wanted, false, &stop),
        };
        let got = got.expect("an answer");
        println!(
            "{what}: {:.1} ms, {} kB",
            start.elapsed().as_secs_f64() * 1000.0,
            got.to_string().len() / 1000
        );
        got
    };
    let own = time("what it is", Value::Null)["about"].clone();
    let (long, quick) = (
        own["long"].as_f64().expect("long"),
        own["quick"].as_f64().expect("quick"),
    );
    let window = |from: f64, to: f64| json!({ "is": "window", "channels": [0], "from": from, "to": to, "places": 1700 });
    time(
        "the first minutes, before all is read",
        window(0.0, quick * 0.99),
    );
    time("all of it, with the summary", window(0.0, long));
    time("all of it again", window(0.0, long));
    time("ten minutes", window(600.0, 1200.0));
    time("a minute", window(600.0, 660.0));
    time("a second", window(600.0, 601.0));
    time("single values", window(600.0, 600.02));
    let pitches = |from: f64, to: f64| json!({ "is": "pitches", "channel": 0, "from": from, "to": to, "places": 850, "rows": 128 });
    time("pitches of all of it", pitches(0.0, long));
    time("pitches of a minute", pitches(600.0, 660.0));
    time("pitches of a second", pitches(600.0, 601.0));
    time(
        "a stretch of a minute",
        json!({ "is": "stretch", "channels": [0], "from": 600, "to": 660 }),
    );
    time(
        "a stretch of all of it",
        json!({ "is": "stretch", "channels": [0], "from": 0, "to": long }),
    );
}
