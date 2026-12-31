//! PNG, JPEG, GIF and WebP. The app gets the bytes of a picture and decodes it itself.

use serde_json::json;

use super::{Is, Reader, Shape};
use crate::images::kind_of;

pub(super) const READER: Reader = Reader {
    kind: "picture",
    words: "a picture",
    shape: Shape::Picture,
    is: |thing| match kind_of(&thing.start) {
        Some(_) => Is::Sure("it begins like one"),
        None => Is::No,
    },
    about: |look| Ok(json!({ "kind": kind_of(&look.thing.start) })),
    read: |look| Err(look.wrong("is a picture, and `/image` gives it")),
};
