//! The one restore image the Windows pilot accepts. Checked before any USB access.

use std::path::Path;

use sha2::Sha256;

use super::cache::hash_file;
use crate::error::{Error, Result};

/// macOS 15.6.1 (24G90) for Mac16,10, the version used in the one known
/// successful restore from Windows.
pub const PINNED_BUILD: &str = "24G90";
pub const PINNED_SIZE: u64 = 16_814_137_790;
pub const PINNED_SHA256: &str = "3d87686b691ac765eb6a6b3082b2334e2af9710096a00432dd519af89ff2ea78";

/// Accept only the pinned restore image.
pub fn verify_pinned(path: &Path) -> Result<()> {
    verify_against(path, PINNED_SIZE, PINNED_SHA256)
}

/// Compare size first, because hashing a 16 GB file takes minutes.
fn verify_against(path: &Path, size: u64, sha256: &str) -> Result<()> {
    let actual_size = std::fs::metadata(path)?.len();
    if actual_size != size {
        return Err(Error::ChecksumMismatch {
            path: path.to_path_buf(),
            expected: format!("{size} bytes"),
            actual: format!("{actual_size} bytes"),
        });
    }
    let actual = hash_file::<Sha256>(path)?;
    if actual.eq_ignore_ascii_case(sha256) {
        Ok(())
    } else {
        Err(Error::ChecksumMismatch {
            path: path.to_path_buf(),
            expected: sha256.to_owned(),
            actual,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    // SHA-256 of "abc", from FIPS 180-2.
    const ABC: &str = "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad";

    fn file_with(name: &str, bytes: &[u8]) -> std::path::PathBuf {
        let path = std::env::temp_dir().join(format!("restorekit-pin-{}-{name}", std::process::id()));
        std::fs::write(&path, bytes).unwrap();
        path
    }

    #[test]
    fn accepts_matching_size_and_hash_in_any_case() {
        let path = file_with("ok", b"abc");
        assert!(verify_against(&path, 3, ABC).is_ok());
        assert!(verify_against(&path, 3, &ABC.to_uppercase()).is_ok());
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn rejects_wrong_size_and_wrong_content() {
        let path = file_with("bad", b"abd");
        assert!(matches!(verify_against(&path, 4, ABC), Err(Error::ChecksumMismatch { .. })));
        assert!(matches!(verify_against(&path, 3, ABC), Err(Error::ChecksumMismatch { .. })));
        std::fs::remove_file(path).unwrap();
    }

    #[test]
    fn missing_file_is_an_error() {
        let path = std::env::temp_dir().join("restorekit-pin-does-not-exist");
        assert!(verify_against(&path, 3, ABC).is_err());
    }

    #[test]
    fn a_small_file_never_passes_the_pinned_check() {
        let path = file_with("small", b"abc");
        assert!(verify_pinned(&path).is_err());
        std::fs::remove_file(path).unwrap();
    }
}
