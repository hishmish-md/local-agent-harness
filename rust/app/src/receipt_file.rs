//! Bounded, local-only JSON receipt file import and non-overwriting export.

use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Write};
use std::path::{Component, Path, Prefix};

use pw_receipt::parse_and_project_receipt;
use sha2::{Digest, Sha256};

pub(crate) mod origin;
pub(crate) type ReceiptDigest = [u8; 32];

/// Hard I/O read cap (64 KiB) to bound memory and TOCTOU file growth.
const MAX_BYTES: usize = 64 * 1024;

/// Validates that `path` is a non-empty local filesystem path (no UNC, device,
/// extended-length, named-pipe, or Windows reserved DOS device names).
fn validate_local_path(path: &Path) -> bool {
    if !crate::qat::local_disk(path) {
        return false;
    }

    let raw = match path.to_str() {
        Some(s) if !s.is_empty() && !s.contains('\0') => s,
        _ => return false,
    };

    if raw.starts_with(r"\\") || raw.starts_with("//") {
        return false;
    }

    for comp in path.components() {
        match comp {
            Component::Prefix(prefix) => match prefix.kind() {
                Prefix::Disk(_) => {}
                Prefix::UNC(..)
                | Prefix::VerbatimUNC(..)
                | Prefix::DeviceNS(..)
                | Prefix::Verbatim(..)
                | Prefix::VerbatimDisk(..) => return false,
            },
            Component::Normal(os) => {
                let part = match os.to_str() {
                    Some(s) => s,
                    None => return false,
                };
                if part.contains(':') || is_windows_reserved_device_name(part) {
                    return false;
                }
            }
            Component::RootDir | Component::CurDir | Component::ParentDir => {}
        }
    }

    true
}

fn is_windows_reserved_device_name(name: &str) -> bool {
    let trimmed = name.trim_end_matches([' ', '.']);
    let stem = trimmed.split('.').next().unwrap_or("");
    matches!(
        stem.to_ascii_uppercase().as_str(),
        "CON"
            | "PRN"
            | "AUX"
            | "NUL"
            | "COM1"
            | "COM2"
            | "COM3"
            | "COM4"
            | "COM5"
            | "COM6"
            | "COM7"
            | "COM8"
            | "COM9"
            | "LPT1"
            | "LPT2"
            | "LPT3"
            | "LPT4"
            | "LPT5"
            | "LPT6"
            | "LPT7"
            | "LPT8"
            | "LPT9"
    )
}

fn is_symlink_or_reparse(meta: &fs::Metadata) -> bool {
    if meta.file_type().is_symlink() {
        return true;
    }
    #[cfg(windows)]
    {
        use std::os::windows::fs::MetadataExt;
        const FILE_ATTRIBUTE_REPARSE_POINT: u32 = 0x0400;
        if (meta.file_attributes() & FILE_ATTRIBUTE_REPARSE_POINT) != 0 {
            return true;
        }
    }
    false
}

/// Reads a bounded local regular JSON receipt file, validates it with `pw_receipt`,
/// and returns its canonical summary and the digest of those same bytes.
pub(crate) fn read_evidence(
    path: &Path,
) -> Result<(String, ReceiptDigest, Option<origin::FileId>), ()> {
    if !validate_local_path(path) {
        return Err(());
    }

    let meta = fs::symlink_metadata(path).map_err(|_| ())?;
    if is_symlink_or_reparse(&meta) || !meta.file_type().is_file() {
        return Err(());
    }

    let file = File::open(path).map_err(|_| ())?;
    let fmeta = file.metadata().map_err(|_| ())?;
    if is_symlink_or_reparse(&fmeta) || !fmeta.file_type().is_file() {
        return Err(());
    }

    let mut buf = Vec::new();
    let identity = origin::file_id(&file);
    file.take((MAX_BYTES + 1) as u64)
        .read_to_end(&mut buf)
        .map_err(|_| ())?;
    if buf.len() > MAX_BYTES {
        return Err(());
    }

    let text = std::str::from_utf8(&buf).map_err(|_| ())?;
    let projection = parse_and_project_receipt(text).map_err(|_| ())?;
    Ok((projection.summary, Sha256::digest(&buf).into(), identity))
}

#[cfg(test)]
fn read(path: &Path) -> Result<String, ()> {
    read_evidence(path).map(|(summary, _, _)| summary)
}

/// Saves `data` as pretty-printed JSON with a trailing newline to a new local file.
/// Never overwrites existing files and refuses unsafe/device/UNC/symlink paths.
pub(crate) fn save_new(
    path: &Path,
    data: &serde_json::Value,
) -> io::Result<(ReceiptDigest, Option<origin::FileId>)> {
    if !validate_local_path(path) {
        return Err(io::Error::new(
            io::ErrorKind::InvalidInput,
            "invalid local receipt path",
        ));
    }

    if let Ok(meta) = fs::symlink_metadata(path) {
        if is_symlink_or_reparse(&meta) {
            return Err(io::Error::new(
                io::ErrorKind::InvalidInput,
                "symlink or reparse point is not allowed",
            ));
        }
    }

    let mut bytes = serde_json::to_vec_pretty(data)
        .map_err(|e| io::Error::new(io::ErrorKind::InvalidInput, e))?;
    bytes.push(b'\n');

    let mut file = OpenOptions::new().write(true).create_new(true).open(path)?;
    file.write_all(&bytes)?;
    file.sync_all()?;
    Ok((Sha256::digest(&bytes).into(), origin::file_id(&file)))
}

#[cfg(test)]
mod tests {
    use super::*;
    use serde_json::json;
    use std::path::PathBuf;
    use std::sync::atomic::{AtomicUsize, Ordering};
    use std::time::{SystemTime, UNIX_EPOCH};

    static COUNTER: AtomicUsize = AtomicUsize::new(0);

    struct TempDirGuard(PathBuf);

    impl TempDirGuard {
        fn new() -> Self {
            let n = COUNTER.fetch_add(1, Ordering::Relaxed);
            let nanos = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .unwrap_or_default()
                .as_nanos();
            let dir = std::env::temp_dir().join(format!(
                "crew-native-receipt-test-{}-{}-{}",
                std::process::id(),
                nanos,
                n
            ));
            fs::create_dir_all(&dir).expect("create temp test dir");
            Self(dir)
        }

        fn path(&self, name: &str) -> PathBuf {
            self.0.join(name)
        }
    }

    impl Drop for TempDirGuard {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn canonical_first_only_stop_receipt_accepted() {
        let dir = TempDirGuard::new();
        let path = dir.path("stop_requested.json");
        let payload = json!({
            "simulated": true,
            "status": "stop_requested",
            "initial_queued": 2,
            "dispatches": ["first"],
            "completed": null
        });
        save_new(&path, &payload).expect("save canonical receipt");

        let summary = read(&path).expect("canonical receipt should be accepted");
        assert_eq!(
            summary,
            "Stop requested; not confirmed. Only the first step was dispatched. Completion not reported."
        );
    }

    #[test]
    fn completed_non_null_refused() {
        let dir = TempDirGuard::new();
        let path = dir.path("completed.json");
        let payload = json!({
            "simulated": true,
            "status": "stop_confirmed",
            "initial_queued": 2,
            "dispatches": ["first"],
            "completed": 1
        });
        save_new(&path, &payload).expect("write test fixture");
        assert_eq!(read(&path), Err(()));
    }

    #[test]
    fn malformed_json_refused() {
        let dir = TempDirGuard::new();
        let path = dir.path("malformed.json");
        fs::write(&path, b"{not valid json").expect("write malformed");
        assert_eq!(read(&path), Err(()));
    }

    #[test]
    fn oversized_file_refused() {
        let dir = TempDirGuard::new();
        let path = dir.path("oversized.json");
        let mut bytes = Vec::with_capacity(MAX_BYTES + 128);
        bytes.extend_from_slice(
            br#"{"simulated":true,"status":"stop_requested","initial_queued":2,"dispatches":["first"],"completed":null}"#,
        );
        bytes.resize(MAX_BYTES + 128, b' ');
        fs::write(&path, &bytes).expect("write oversized");
        assert_eq!(read(&path), Err(()));
    }

    #[test]
    fn contradictory_contact_lost_with_stop_confirmed_refused() {
        let dir = TempDirGuard::new();
        let path = dir.path("contradictory.json");
        let payload = json!({
            "simulated": true,
            "status": "stop_confirmed",
            "initial_queued": 2,
            "dispatches": ["first"],
            "completed": null,
            "contact": "lost",
            "last_reported_in_flight": 1,
            "current_in_flight": null
        });
        save_new(&path, &payload).expect("write test fixture");
        assert_eq!(read(&path), Err(()));
    }

    #[test]
    fn non_null_current_in_flight_refused() {
        let dir = TempDirGuard::new();
        let path = dir.path("in_flight.json");
        let payload = json!({
            "simulated": true,
            "status": "stop_requested",
            "initial_queued": 2,
            "dispatches": ["first"],
            "completed": null,
            "contact": "lost",
            "last_reported_in_flight": 1,
            "current_in_flight": 1
        });
        save_new(&path, &payload).expect("write test fixture");
        assert_eq!(read(&path), Err(()));
    }

    #[test]
    fn stale_preloss_ack_claiming_stop_confirmed_refused() {
        let dir = TempDirGuard::new();
        let path = dir.path("stale_ack.json");
        let payload = json!({
            "simulated": true,
            "status": "stop_confirmed",
            "initial_queued": 2,
            "dispatches": ["first"],
            "completed": null,
            "contact": "connected",
            "last_reported_in_flight": 1,
            "current_in_flight": null,
            "observations": [
                {
                    "event": "preloss_ack",
                    "status": "stop_confirmed",
                    "dispatches": ["first"],
                    "current_in_flight": null,
                    "completed": null
                },
                {
                    "event": "fresh_ack",
                    "status": "stop_confirmed",
                    "dispatches": ["first"],
                    "current_in_flight": null,
                    "completed": null
                }
            ]
        });
        save_new(&path, &payload).expect("write test fixture");
        assert_eq!(read(&path), Err(()));
    }

    #[test]
    fn unc_device_empty_and_missing_paths_refused() {
        let dir = TempDirGuard::new();
        let missing = dir.path("does_not_exist.json");

        assert_eq!(read(Path::new("")), Err(()));
        assert_eq!(read(Path::new(r"\\server\share\r.json")), Err(()));
        assert_eq!(read(Path::new("//server/share/r.json")), Err(()));
        assert_eq!(read(Path::new(r"\\.\NUL")), Err(()));
        assert_eq!(read(Path::new(r"\\?\C:\foo.json")), Err(()));
        assert_eq!(read(Path::new("NUL")), Err(()));
        assert_eq!(read(Path::new("nul.json")), Err(()));
        assert_eq!(read(Path::new("CON")), Err(()));
        assert_eq!(read(Path::new("COM1")), Err(()));
        assert_eq!(read(&missing), Err(()));
        assert_eq!(read(&dir.0), Err(()));
    }

    #[test]
    fn save_new_writes_once_and_refuses_overwrite_and_unsafe_paths() {
        let dir = TempDirGuard::new();
        let path = dir.path("saved.json");
        let original = json!({"a": 1});
        let replacement = json!({"a": 2});

        save_new(&path, &original).expect("first save_new should succeed");
        let original_bytes = fs::read(&path).expect("read saved bytes");

        let err = save_new(&path, &replacement).expect_err("second save_new must refuse overwrite");
        assert_eq!(err.kind(), io::ErrorKind::AlreadyExists);
        assert_eq!(
            fs::read(&path).expect("re-read original bytes"),
            original_bytes
        );

        for bad in [
            "",
            r"\\server\share\r.json",
            "//server/share/r.json",
            r"\\.\NUL",
            r"\\?\C:\foo.json",
            "NUL",
            "LPT1",
        ] {
            let e = save_new(Path::new(bad), &original).expect_err("unsafe path must fail");
            assert_eq!(e.kind(), io::ErrorKind::InvalidInput);
        }
    }
}
