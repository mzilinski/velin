//! Notes that a cloud drive keeps online only, such as iCloud with
//! "Optimise Mac Storage": the file exists, but its content is not on this
//! Mac. Reading one waits until the drive has downloaded it, which may take
//! forever (offline, or the drive stalls). Readers that go through a whole
//! folder skip such notes and ask the drive to download them instead; the
//! notes join once they are here and the folder is read again.

use std::collections::HashMap;
use std::path::{Path, PathBuf};
use std::sync::{Mutex, OnceLock};
use std::time::{Duration, Instant};

/// Whether the content of `path` is not on this Mac.
pub(super) fn is_online_only(path: &Path) -> bool {
    #[cfg(target_os = "macos")]
    {
        use std::os::macos::fs::MetadataExt as _;
        /// `SF_DATALESS` from `<sys/stat.h>`.
        const SF_DATALESS: u32 = 0x4000_0000;
        std::fs::metadata(path).is_ok_and(|meta| meta.st_flags() & SF_DATALESS != 0)
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = path;
        false
    }
}

/// How long a download request is trusted before it is made again (the
/// Mac may have been offline, or the cloud evicted the file again).
const REQUEST_COOLDOWN: Duration = Duration::from_secs(60);

/// `true` when `path` can be read without waiting for a download. For an
/// online-only note, the download is requested (at most once a minute per
/// note) and `false` returned.
pub(super) fn is_local_or_request(path: &Path) -> bool {
    if !is_online_only(path) {
        return true;
    }
    static REQUESTED: OnceLock<Mutex<HashMap<PathBuf, Instant>>> = OnceLock::new();
    let due = REQUESTED
        .get_or_init(Default::default)
        .lock()
        .is_ok_and(|requested| {
            requested
                .get(path)
                .is_none_or(|at| at.elapsed() >= REQUEST_COOLDOWN)
        });
    if due {
        crate::perf_log::note(format!(
            "Nur in der Cloud, Download angefordert: {}",
            path.display()
        ));
        // Only a started download is remembered; a refused one is asked
        // for again next time.
        if request_download(path)
            && let Ok(mut requested) = REQUESTED.get_or_init(Default::default).lock()
        {
            requested.insert(path.to_path_buf(), Instant::now());
        }
    }
    false
}

/// Asks the cloud drive to download `path`, without waiting for it.
// The `objc` macros check a `cargo-clippy` cfg that newer Rust flags.
#[allow(unexpected_cfgs)]
fn request_download(path: &Path) -> bool {
    #[cfg(target_os = "macos")]
    {
        use objc::runtime::{NO, Object};
        use objc::{class, msg_send, sel, sel_impl};
        use std::os::unix::ffi::OsStrExt as _;

        let Ok(path) = std::ffi::CString::new(path.as_os_str().as_bytes()) else {
            return false;
        };
        let mut started_download = false;
        // SAFETY: plain Foundation calls on objects created and released
        // here; `startDownloadingUbiquitousItemAtURL:error:` only starts the
        // download and accepts a null error pointer.
        unsafe {
            let pool: *mut Object = msg_send![class!(NSAutoreleasePool), new];
            let string: *mut Object =
                msg_send![class!(NSString), stringWithUTF8String: path.as_ptr()];
            if !string.is_null() {
                let url: *mut Object = msg_send![class!(NSURL), fileURLWithPath: string];
                let manager: *mut Object = msg_send![class!(NSFileManager), defaultManager];
                if !url.is_null() && !manager.is_null() {
                    let started: objc::runtime::BOOL = msg_send![
                        manager,
                        startDownloadingUbiquitousItemAtURL: url
                        error: std::ptr::null_mut::<*mut Object>()
                    ];
                    if started == NO {
                        crate::perf_log::note("Download aus der Cloud nicht gestartet");
                    } else {
                        started_download = true;
                    }
                }
            }
            let _: () = msg_send![pool, drain];
        }
        started_download
    }
    #[cfg(not(target_os = "macos"))]
    {
        let _ = path;
        false
    }
}

#[cfg(test)]
mod tests {
    use super::{is_local_or_request, is_online_only};

    #[test]
    fn ordinary_files_are_local() {
        let dir = std::env::temp_dir().join(format!("velin-cloud-files-{}", std::process::id()));
        std::fs::create_dir_all(&dir).unwrap();
        let note = dir.join("Notiz.md");
        std::fs::write(&note, "# Notiz\n").unwrap();
        assert!(!is_online_only(&note));
        assert!(is_local_or_request(&note));
        // A missing file is not online-only either; its read just fails.
        assert!(!is_online_only(&dir.join("fehlt.md")));
        std::fs::remove_dir_all(&dir).unwrap();
    }
}
