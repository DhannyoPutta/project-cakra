//! The `sha256` of a file, which is what uv compares. Our own hashes are of another
//! kind.

use std::collections::HashMap;
use std::fs::File;
use std::io::{self, Read};
use std::path::{Path, PathBuf};
use std::sync::{Mutex, PoisonError};

use rustls::crypto::aws_lc_rs::cipher_suite::TLS13_AES_128_GCM_SHA256;

use crate::files::{Belongs, Seen};

/// Reads the file only if it looks different from the last time.
pub(crate) fn of_file(path: &Path) -> io::Result<String> {
    // A package can be large, and a run asks for it again with each step.
    static KNOWN: Mutex<Option<HashMap<PathBuf, (Seen, String)>>> = Mutex::new(None);
    let look = || {
        let found = path.metadata()?;
        // Anything else could keep us waiting for ever.
        match found.is_file() {
            true => Seen::new(&found, Belongs::ToUser),
            false => Err(io::Error::other("it is not a file")),
        }
    };
    // Held while it reads, so that others who need the same file wait for the answer.
    let mut known = KNOWN.lock().unwrap_or_else(PoisonError::into_inner);
    let known = known.get_or_insert_default();
    let seen = look()?;
    if let Some((before, hash)) = known.get(path)
        && *before == seen
    {
        return Ok(hash.clone());
    }
    let hash = read(File::open(path)?)?;
    if look()? != seen {
        return Err(io::Error::other("it changed while it was read"));
    }
    known.insert(path.to_owned(), (seen, hash.clone()));
    Ok(hash)
}

fn read(mut from: impl Read) -> io::Result<String> {
    // It belongs to encrypted connections, which need the same hash.
    let suite = TLS13_AES_128_GCM_SHA256.tls13();
    let suite = suite.ok_or_else(|| io::Error::other("there is no `sha256` here"))?;
    let mut hasher = suite.common.hash_provider.start();
    let mut bytes = vec![0; 256 * 1024];
    loop {
        match from.read(&mut bytes) {
            Ok(0) => break,
            Ok(length) => hasher.update(&bytes[..length]),
            Err(error) if error.kind() == io::ErrorKind::Interrupted => {}
            Err(error) => return Err(error),
        }
    }
    let hash = hasher.finish();
    let hash = hash.as_ref().iter().map(|byte| format!("{byte:02x}"));
    Ok(hash.collect())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn it_is_the_one_that_everybody_knows() {
        assert_eq!(
            read(&b"abc"[..]).expect("a hash"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        // Longer than what is read at once.
        assert_eq!(
            read(io::repeat(b'a').take(1_000_000)).expect("a hash"),
            "cdc76e5c9914fb9281a1c7e284d73e67f1809a48a497200e046d39ccc7112cd0"
        );
    }

    #[test]
    fn a_file_is_read_again_only_if_it_changed() {
        let folder = tempfile::tempdir().expect("folder");
        let path = folder.path().join("x");
        std::fs::write(&path, "abc").expect("write");
        let first = of_file(&path).expect("a hash");
        assert_eq!(of_file(&path).expect("a hash"), first);
        std::fs::write(&path, "abcd").expect("write");
        assert_ne!(of_file(&path).expect("a hash"), first);
        assert!(of_file(folder.path()).is_err());
    }
}
