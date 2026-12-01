//! Writing a file so that a crash or a full disk never leaves half of it: the new content goes into
//! a file beside it first, which then takes its place in one step.

use std::io::Write;
use std::path::Path;

/// Write `bytes` to `path`. When it fails, what was there before is still whole.
pub fn write(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    // through a link to the file it stands for, so the link itself stays
    let path = &std::fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf());
    let mut name = path.file_name().unwrap_or_default().to_os_string();
    name.push(format!(".{}.tmp", std::process::id()));
    let beside = path.with_file_name(name);
    let done = fill(&beside, path, bytes).and_then(|()| std::fs::rename(&beside, path));
    if done.is_err() {
        let _ = std::fs::remove_file(&beside);
    }
    done
}

/// The new content, safely on the disk, with the permissions of the file it replaces.
fn fill(beside: &Path, replaces: &Path, bytes: &[u8]) -> std::io::Result<()> {
    let mut file = std::fs::File::create(beside)?;
    file.write_all(bytes)?;
    if let Ok(old) = std::fs::metadata(replaces) {
        // a write-protected file stays as it is, as with an ordinary write
        if old.permissions().readonly() {
            return Err(std::io::ErrorKind::PermissionDenied.into());
        }
        std::fs::set_permissions(beside, old.permissions())?;
    }
    file.sync_all()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_is_replaced_whole_and_a_failure_leaves_the_old_one() {
        let dir = std::env::temp_dir().join(format!("cnccraft-safefile-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let path = dir.join("projekt.cnccraft");
        write(&path, b"a long first version").unwrap();
        write(&path, b"second").unwrap();
        assert_eq!(std::fs::read(&path).unwrap(), b"second");
        // a folder can't be replaced by a file
        let blocked = dir.join("folder");
        std::fs::create_dir_all(blocked.join("inside")).unwrap();
        assert!(write(&blocked, b"x").is_err());
        assert!(blocked.join("inside").is_dir());
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 2, "no leftovers");
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
