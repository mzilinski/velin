//! Writing files so that a crash, a full disk or a power cut leaves either
//! the old or the new content, never a truncated mix: the bytes go to a
//! temporary file next to the target, are flushed to disk, and then replace
//! the target in one rename.

use std::fs::{self, File};
use std::io::{self, Write as _};
use std::path::{Path, PathBuf};

/// Replaces the content of `path` with `bytes` atomically. A symlink keeps
/// pointing where it did (its target is replaced), and an existing file
/// keeps its permissions. Where the rename is refused (some network or
/// Windows file systems with the file open elsewhere), the file is written
/// in place as before.
pub(crate) fn write_atomic(path: &Path, bytes: impl AsRef<[u8]>) -> io::Result<()> {
    let bytes = bytes.as_ref();
    let target = resolve_symlink(path);
    let Some(dir) = target.parent().filter(|dir| !dir.as_os_str().is_empty()) else {
        return fs::write(&target, bytes);
    };
    let name = target
        .file_name()
        .map(|name| name.to_string_lossy().into_owned())
        .unwrap_or_default();
    let temp = dir.join(format!(
        ".{name}.velin-{}.tmp",
        uuid::Uuid::new_v4().simple()
    ));

    let existing = fs::metadata(&target).ok();
    // A read-only file stays protected: the rename would replace it anyway.
    if existing
        .as_ref()
        .is_some_and(|metadata| metadata.permissions().readonly())
    {
        return Err(io::Error::new(
            io::ErrorKind::PermissionDenied,
            format!("'{}' is read-only", target.display()),
        ));
    }
    let written = (|| {
        let mut file = create_temp_file(&temp, existing.is_some())?;
        // The target's permissions before any byte is written, so a private
        // file is never readable by others, not even for a moment.
        if let Some(metadata) = existing {
            file.set_permissions(metadata.permissions())?;
        }
        file.write_all(bytes)?;
        file.sync_all()?;
        drop(file);
        fs::rename(&temp, &target)
    })();
    match written {
        Ok(()) => {
            sync_dir(dir);
            Ok(())
        }
        Err(error) => {
            let _ = fs::remove_file(&temp);
            // Without a usable temporary file or rename, write in place
            // rather than not at all; a missing folder is reported as such.
            if error.kind() == io::ErrorKind::NotFound && !dir.exists() {
                return Err(error);
            }
            fs::write(&target, bytes)
        }
    }
}

/// Creates the temporary file, never opening an existing one (or a symlink
/// planted at its name). Replacing an existing file, it starts owner-only
/// on Unix until that file's permissions are applied; a new file gets the
/// default permissions, as `File::create` would give it.
fn create_temp_file(temp: &Path, replaces_existing: bool) -> io::Result<File> {
    let mut options = fs::OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    if replaces_existing {
        use std::os::unix::fs::OpenOptionsExt as _;
        options.mode(0o600);
    }
    #[cfg(not(unix))]
    let _ = replaces_existing;
    options.open(temp)
}

/// The file a symlink finally points to; any other path as given.
fn resolve_symlink(path: &Path) -> PathBuf {
    match fs::symlink_metadata(path) {
        Ok(metadata) if metadata.file_type().is_symlink() => {
            fs::canonicalize(path).unwrap_or_else(|_| path.to_path_buf())
        }
        _ => path.to_path_buf(),
    }
}

/// Flushes the directory entry of the rename (best effort, Unix only).
fn sync_dir(dir: &Path) {
    #[cfg(unix)]
    if let Ok(dir) = File::open(dir) {
        let _ = dir.sync_all();
    }
    #[cfg(not(unix))]
    let _ = dir;
}

#[cfg(test)]
mod tests {
    use super::write_atomic;

    fn temp_dir() -> std::path::PathBuf {
        let dir = std::env::temp_dir().join(format!("velin-atomic-{}", uuid::Uuid::new_v4()));
        std::fs::create_dir_all(&dir).unwrap();
        dir
    }

    #[test]
    fn replaces_content_and_leaves_no_temporary_files() {
        let dir = temp_dir();
        let file = dir.join("Notiz.md");
        write_atomic(&file, "eins").unwrap();
        write_atomic(&file, "zwei, länger").unwrap();
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "zwei, länger");
        assert_eq!(std::fs::read_dir(&dir).unwrap().count(), 1);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[cfg(unix)]
    #[test]
    fn keeps_symlinks_and_permissions() {
        use std::os::unix::fs::PermissionsExt as _;
        let dir = temp_dir();
        let real = dir.join("real.md");
        std::fs::write(&real, "alt").unwrap();
        std::fs::set_permissions(&real, std::fs::Permissions::from_mode(0o600)).unwrap();
        let link = dir.join("link.md");
        std::os::unix::fs::symlink(&real, &link).unwrap();

        write_atomic(&link, "neu").unwrap();
        assert!(
            std::fs::symlink_metadata(&link)
                .unwrap()
                .file_type()
                .is_symlink()
        );
        assert_eq!(std::fs::read_to_string(&real).unwrap(), "neu");
        let mode = std::fs::metadata(&real).unwrap().permissions().mode() & 0o777;
        assert_eq!(mode, 0o600);
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn read_only_files_are_not_replaced() {
        let dir = temp_dir();
        let file = dir.join("fest.md");
        std::fs::write(&file, "alt").unwrap();
        let mut permissions = std::fs::metadata(&file).unwrap().permissions();
        permissions.set_readonly(true);
        std::fs::set_permissions(&file, permissions.clone()).unwrap();
        assert!(write_atomic(&file, "neu").is_err());
        assert_eq!(std::fs::read_to_string(&file).unwrap(), "alt");
        #[allow(clippy::permissions_set_readonly_false)]
        permissions.set_readonly(false);
        std::fs::set_permissions(&file, permissions).unwrap();
        std::fs::remove_dir_all(dir).unwrap();
    }

    #[test]
    fn a_missing_folder_is_an_error() {
        let dir = temp_dir().join("fehlt");
        assert!(write_atomic(&dir.join("a.md"), "x").is_err());
    }
}
