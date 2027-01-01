//! Anything at all, as it is.

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use serde::Deserialize;
use serde_json::{Value, json};

use super::{Is, Look, No, Reader, Shape};

pub(super) const READER: Reader = Reader {
    kind: "bytes",
    words: "bytes",
    shape: Shape::Bytes,
    is: |_| Is::Sure("nothing here knows what it is"),
    about: |look| Ok(json!({ "named": name_of(&look.thing.start) })),
    read,
};

/// Formats that nothing here opens, by how they begin: where that stands, what they are, and what
/// a step can do about it.
const NAMED: &[(usize, &[u8], &str, &str)] = &[
    // A BAM is packed with gzip in blocks, and says so in its header.
    (
        0,
        b"\x1f\x8b\x08\x04",
        "packed in blocks (BAM, or bgzip)",
        "A step with samtools can make a SAM out of a BAM, and bgzip unpacks the others",
    ),
    (0, b"\x1f\x8b", "packed with gzip", UNPACK),
    (0, b"BZh", "packed with bzip2", UNPACK),
    (0, b"\xfd7zXZ\0", "packed with xz", UNPACK),
    (0, b"\x28\xb5\x2f\xfd", "packed with zstd", UNPACK),
    (
        0,
        b"PK\x03\x04",
        "a ZIP archive, as Excel, Word and NPZ files are too",
        "A step can unpack it into a folder, or an Excel sheet into a table",
    ),
    (
        0,
        b"\x89HDF\r\n\x1a\n",
        "HDF5, in which H5AD and NetCDF files are too",
        "A step can take one of its tables out of it, as Parquet or NPY",
    ),
    (0, b"CDF\x01", "NetCDF", TAKE),
    (0, b"CDF\x02", "NetCDF", TAKE),
    (
        0,
        b"PAR1",
        "Parquet",
        "As data or as the result of a step it shows as a table",
    ),
    (
        0,
        b"ARROW1",
        "Arrow",
        "A step can save it as Parquet, which shows as a table",
    ),
    (
        0,
        b"SQLite format 3\0",
        "a SQLite database",
        "A step can take one of its tables out of it",
    ),
    (
        0,
        b"CRAM",
        "CRAM",
        "A step with samtools can make a SAM out of it",
    ),
    (
        128,
        b"DICM",
        "one picture of a scan (DICOM)",
        "A step can put all pictures of a scan into one NIfTI or NPY file",
    ),
    (0, b"II*\0", "TIFF", PICTURE),
    (0, b"MM\0*", "TIFF", PICTURE),
    (4, b"ftypheic", "a picture (HEIC)", PICTURE),
    (
        4,
        b"ftyp",
        "a film (MP4)",
        "A step can take its pictures out of it, into a folder",
    ),
    (
        0,
        b"\x1aE\xdf\xa3",
        "a film (MKV or WebM)",
        "A step can take its pictures out of it, into a folder",
    ),
    (
        0,
        b"%PDF",
        "PDF",
        "A step can take its text or its pages out of it",
    ),
    (0, b"fLaC", "sound (FLAC)", SOUND),
    (0, b"OggS", "sound (OGG)", SOUND),
    (0, b"ID3", "sound (MP3)", SOUND),
    (0, b"\xff\xfb", "sound (MP3)", SOUND),
    (
        0,
        b"\x80\x04",
        "Python objects (pickle)",
        "Opening it runs whatever is in it. A step of your own can read it, if you trust where it is from",
    ),
];

const UNPACK: &str = "A step can unpack it, and then it shows as what is in it";
const TAKE: &str = "A step can take one of its tables out of it, as Parquet or NPY";
const PICTURE: &str = "A step can save it as PNG";
const SOUND: &str = "A step can save it as WAV";

/// What it is, and what a step can do about it. Nothing if nobody knows.
fn name_of(start: &[u8]) -> Option<Value> {
    let begins =
        |at: usize, sign: &[u8]| start.get(at..).is_some_and(|rest| rest.starts_with(sign));
    let found = NAMED.iter().find(|(at, sign, ..)| begins(*at, sign))?;
    Some(json!({ "is": found.2, "then": found.3 }))
}

/// No window shows more at once.
const MOST: u64 = 64 * 1024;

#[derive(Deserialize)]
struct Ask {
    from: u64,
    #[serde(default = "most")]
    most: u64,
}

fn most() -> u64 {
    MOST
}

fn read(look: &Look<'_>) -> Result<Value, No> {
    let Ask { from, most } = look.asked()?;
    let part = look.thing.part(from, most.min(MOST))?;
    Ok(json!({ "from": from, "base64": STANDARD.encode(part) }))
}

#[cfg(test)]
mod tests {
    use super::super::testing::seen;
    use serde_json::json;

    #[test]
    fn a_format_that_nothing_opens_still_has_its_name() {
        let mut scan = vec![0; 128];
        scan.extend(b"DICM\x02\0");
        for (file, is) in [
            (&b"\x1f\x8b\x08\x00more"[..], "packed with gzip"),
            (b"\x1f\x8b\x08\x04more", "packed in blocks (BAM, or bgzip)"),
            (&scan, "one picture of a scan (DICOM)"),
            (b"\0\0\0\x18ftypmp42", "a film (MP4)"),
        ] {
            let seen = seen("a", file);
            assert_eq!(seen["kind"], "bytes");
            assert_eq!(seen["about"]["named"]["is"], is);
        }
        assert_eq!(seen("a", b"\0\x01")["about"]["named"], json!(null));
        assert_eq!(seen("a", b"")["about"]["named"], json!(null));
    }
}
