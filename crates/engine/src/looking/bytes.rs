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
    about: |_| Ok(json!({})),
    read,
};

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
