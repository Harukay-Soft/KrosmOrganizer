//! Puts a downloaded exe in place of the running one. Windows lets a running
//! exe be renamed, not overwritten: the old one is moved aside and deleted at
//! the next launch.

use std::fs;
use std::path::{Path, PathBuf};
use std::process::Command;

use windows::Win32::Security::Cryptography::{BCRYPT_SHA256_ALG_HANDLE, BCryptHash};

/// Given to the new exe: the previous one may still be exiting.
pub const UPDATED_ARG: &str = "--updated";

pub fn sha256(data: &[u8]) -> Option<[u8; 32]> {
    let mut out = [0u8; 32];
    // SAFETY: a pseudo-handle needing no open or close, and two slices.
    unsafe { BCryptHash(BCRYPT_SHA256_ALG_HANDLE, None, data, &mut out) }
        .is_ok()
        .then_some(out)
}

fn old_path(exe: &Path) -> PathBuf {
    exe.with_extension("old")
}

/// Writes `bytes` where the running exe is, and returns that path. None,
/// with the current exe still there, if the folder can't be written to.
pub fn replace_exe(bytes: &[u8]) -> Option<PathBuf> {
    let exe = std::env::current_exe().ok()?;
    swap(&exe, bytes).then_some(exe)
}

fn swap(exe: &Path, bytes: &[u8]) -> bool {
    let new = exe.with_extension("new");
    let old = old_path(exe);
    let done = fs::write(&new, bytes).is_ok() && {
        let _ = fs::remove_file(&old);
        fs::rename(exe, &old).is_ok() && {
            let put = fs::rename(&new, exe).is_ok();
            if !put {
                let _ = fs::rename(&old, exe);
            }
            put
        }
    };
    if !done {
        let _ = fs::remove_file(&new);
    }
    done
}

pub fn relaunch(exe: &Path) {
    let _ = Command::new(exe).arg(UPDATED_ARG).spawn();
}

/// Deletes the exe an update moved aside.
pub fn remove_old_exe() {
    if let Ok(exe) = std::env::current_exe() {
        let _ = fs::remove_file(old_path(&exe));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn hashes_with_sha256() {
        let abc = sha256(b"abc").unwrap();
        assert_eq!(abc[..4], [0xba, 0x78, 0x16, 0xbf]);
        assert_eq!(abc[28..], [0xf2, 0x00, 0x15, 0xad]);
    }

    #[test]
    fn swaps_the_exe_and_keeps_the_old_one() {
        let dir = tempfile::tempdir().unwrap();
        let exe = dir.path().join("app.exe");
        fs::write(&exe, b"one").unwrap();
        assert!(swap(&exe, b"two"));
        assert_eq!(fs::read(&exe).unwrap(), b"two");
        assert_eq!(fs::read(old_path(&exe)).unwrap(), b"one");
        // A second update replaces the leftover.
        assert!(swap(&exe, b"three"));
        assert_eq!(fs::read(old_path(&exe)).unwrap(), b"two");
    }

    #[test]
    fn a_missing_exe_leaves_nothing_behind() {
        let dir = tempfile::tempdir().unwrap();
        let exe = dir.path().join("app.exe");
        assert!(!swap(&exe, b"two"));
        assert_eq!(fs::read_dir(dir.path()).unwrap().count(), 0);
    }
}
