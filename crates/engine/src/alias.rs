//! Programs from the Microsoft Store, and some that `winget` installs, are found
//! as an alias: a file that Windows can start but nobody can read. The path of
//! the real program is written inside.

use std::path::{Path, PathBuf};

/// The file with the program itself: what an alias stands for, or else `path`.
/// Also `path` if Windows does not say, because reading that gives a better error.
pub fn real_file(path: &Path) -> PathBuf {
    #[cfg(windows)]
    if let Some(target) = windows::reparse_data(path)
        .ok()
        .and_then(|data| target(&data))
    {
        return target.into();
    }
    path.to_owned()
}

/// Windows calls this kind of file `IO_REPARSE_TAG_APPEXECLINK`.
#[cfg(any(windows, test))]
const ALIAS: u32 = 0x8000_001B;

/// Finds the path in what Windows keeps for an alias: the kind of file, a length,
/// a version, and then texts that each end in a zero. The third is the path.
/// Returns nothing for any other file.
#[cfg(any(windows, test))]
fn target(data: &[u8]) -> Option<String> {
    let (kind, rest) = data.split_first_chunk()?;
    if u32::from_le_bytes(*kind) != ALIAS {
        return None;
    }
    // Two bytes with the length, two without a meaning, four with the version.
    let texts: Vec<u16> = rest
        .get(8..)?
        .as_chunks()
        .0
        .iter()
        .map(|pair| u16::from_le_bytes(*pair))
        .collect();
    let path = String::from_utf16(texts.split(|unit| *unit == 0).nth(2)?).ok()?;
    (!path.is_empty()).then_some(path)
}

#[cfg(windows)]
mod windows {
    use std::fs::OpenOptions;
    use std::io;
    use std::os::windows::fs::{MetadataExt, OpenOptionsExt};
    use std::os::windows::io::AsRawHandle;
    use std::path::Path;

    use windows_sys::Win32::Storage::FileSystem::{
        FILE_ATTRIBUTE_REPARSE_POINT, FILE_FLAG_BACKUP_SEMANTICS, FILE_FLAG_OPEN_REPARSE_POINT,
    };
    use windows_sys::Win32::System::IO::DeviceIoControl;
    use windows_sys::Win32::System::Ioctl::FSCTL_GET_REPARSE_POINT;

    /// The most that Windows keeps for one file.
    const MOST: u32 = 16 * 1024;

    /// What Windows keeps for a link or alias. Empty for a normal file.
    #[expect(unsafe_code, reason = "Rust has no other way to ask Windows for this")]
    pub fn reparse_data(path: &Path) -> io::Result<Vec<u8>> {
        let found = std::fs::symlink_metadata(path)?;
        if found.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT == 0 {
            return Ok(Vec::new());
        }
        let file = OpenOptions::new()
            .access_mode(0)
            .custom_flags(FILE_FLAG_OPEN_REPARSE_POINT | FILE_FLAG_BACKUP_SEMANTICS)
            .open(path)?;
        let mut data = vec![0_u8; MOST as usize];
        let mut length = 0;
        // SAFETY: the file stays open during the call, `data` has room for `MOST`
        // bytes, and Windows writes no more than that.
        let went_well = unsafe {
            DeviceIoControl(
                file.as_raw_handle(),
                FSCTL_GET_REPARSE_POINT,
                std::ptr::null(),
                0,
                data.as_mut_ptr().cast(),
                MOST,
                &raw mut length,
                std::ptr::null_mut(),
            )
        };
        if went_well == 0 {
            return Err(io::Error::last_os_error());
        }
        data.truncate(length as usize);
        Ok(data)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn data(kind: u32, texts: &str) -> Vec<u8> {
        let texts: Vec<u8> = texts.encode_utf16().flat_map(u16::to_le_bytes).collect();
        let length = u16::try_from(texts.len() + 4).expect("short");
        let mut data = kind.to_le_bytes().to_vec();
        data.extend(length.to_le_bytes());
        data.extend([0, 0, 3, 0, 0, 0]);
        data.extend(texts);
        data
    }

    #[test]
    fn the_path_in_an_alias_is_found() {
        let texts = "Some.App_1\0Some.App_1!App\0C:\\Program Files\\é\\pwsh.exe\x000\0";
        let found = target(&data(ALIAS, texts));
        assert_eq!(found.as_deref(), Some("C:\\Program Files\\é\\pwsh.exe"));
    }

    #[test]
    fn anything_else_is_not_an_alias() {
        let link = 0xA000_000C;
        assert_eq!(target(&data(link, "a\0b\0c\0")), None);
        assert_eq!(target(&data(ALIAS, "a\0b")), None);
        assert_eq!(target(&data(ALIAS, "a\0b\0\0")), None);
        assert_eq!(target(&ALIAS.to_le_bytes()), None);
        assert_eq!(target(&[]), None);
    }

    #[test]
    fn a_normal_file_is_itself() {
        let file = tempfile::NamedTempFile::new().expect("file");
        assert_eq!(real_file(file.path()), file.path());
        let missing = file.path().join("missing");
        assert_eq!(real_file(&missing), missing);
    }

    /// Only checks something on a computer that has such a program.
    #[cfg(windows)]
    #[test]
    fn an_alias_of_this_computer_leads_to_a_file_that_can_be_read() {
        let Ok(alias) = which::which("pwsh") else {
            return;
        };
        let real = real_file(&alias);
        std::fs::File::open(&real).expect("a file that can be read");
    }
}
