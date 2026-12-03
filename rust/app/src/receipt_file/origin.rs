//! Local, informational receipt bindings only. No controller state is deserialized here.
use super::{is_symlink_or_reparse, ReceiptDigest};
use std::{
    fs::{self, File, OpenOptions},
    io::{self, Read, Write},
    os::windows::io::AsRawHandle,
    path::{Path, PathBuf},
    ptr,
};
use windows_sys::Win32::{
    Foundation::LocalFree,
    Security::Cryptography::{
        CryptProtectData, CryptUnprotectData, CRYPTPROTECT_UI_FORBIDDEN, CRYPT_INTEGER_BLOB,
    },
    Storage::FileSystem::{GetFileInformationByHandle, BY_HANDLE_FILE_INFORMATION},
};

pub(super) type FileId = [u32; 5];
pub(super) fn file_id(file: &File) -> Option<FileId> {
    let mut i = BY_HANDLE_FILE_INFORMATION::default();
    // The receipt file itself stays open while identity and bytes are sampled.
    if unsafe { GetFileInformationByHandle(file.as_raw_handle(), &mut i) } == 0
        || (i.nFileIndexHigh, i.nFileIndexLow) == (0, 0)
        || i.nNumberOfLinks != 1
    {
        return None;
    }
    Some([
        i.dwVolumeSerialNumber,
        i.nFileIndexHigh,
        i.nFileIndexLow,
        i.ftCreationTime.dwHighDateTime,
        i.ftCreationTime.dwLowDateTime,
    ])
}
fn invalid() -> io::Error {
    io::ErrorKind::InvalidData.into()
}
fn generated_id(value: &str, fields: usize) -> bool {
    if value.len() > 100 {
        return false;
    }
    let Some(s) = value.strip_prefix("run-") else {
        return false;
    };
    let mut it = s.split('-');
    (0..fields).all(|_| {
        it.next().is_some_and(|v| {
            !v.is_empty() && v.len() <= 39 && v.bytes().all(|b| b.is_ascii_digit())
        })
    }) && it.next().is_none()
}
fn ordinary_dir(p: &Path) -> bool {
    fs::symlink_metadata(p).is_ok_and(|m| m.is_dir() && !is_symlink_or_reparse(&m))
}
fn location(path: &Path, create: bool) -> io::Result<(PathBuf, String)> {
    let base = PathBuf::from(std::env::var_os("LOCALAPPDATA").ok_or_else(invalid)?);
    if !crate::qat::local_disk(&base) {
        return Err(invalid());
    }
    let root = base.join("CrewNative");
    let dir = root.join("receipts");
    if path.parent() != Some(dir.as_path()) || !dir.ancestors().all(ordinary_dir) {
        return Err(invalid());
    }
    let name = path
        .file_name()
        .and_then(|n| n.to_str())
        .ok_or_else(invalid)?;
    if !name
        .strip_suffix(".json")
        .is_some_and(|v| generated_id(v, 2))
    {
        return Err(invalid());
    }
    let meta = root.join("origins-v1");
    if create {
        match fs::create_dir(&meta) {
            Ok(()) => (),
            Err(e) if e.kind() == io::ErrorKind::AlreadyExists => (),
            Err(e) => return Err(e),
        }
    }
    if !ordinary_dir(&meta) {
        return Err(invalid());
    }
    Ok((meta.join(format!("{name}.bin")), name.into()))
}
// Current-user DPAPI, no UI and no machine-wide flag. This is not attestation against
// another process already running with that user's credentials.
fn transform(input: &[u8], seal: bool) -> io::Result<Vec<u8>> {
    if input.is_empty() || input.len() > 8192 {
        return Err(invalid());
    }
    let src = CRYPT_INTEGER_BLOB {
        cbData: input.len() as u32,
        pbData: input.as_ptr().cast_mut(),
    };
    let mut dst = CRYPT_INTEGER_BLOB::default();
    // DPAPI borrows src for this call and returns a LocalAlloc output on success.
    unsafe {
        let ok = if seal {
            CryptProtectData(
                &src,
                ptr::null(),
                ptr::null(),
                ptr::null(),
                ptr::null(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut dst,
            )
        } else {
            CryptUnprotectData(
                &src,
                ptr::null_mut(),
                ptr::null(),
                ptr::null(),
                ptr::null(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut dst,
            )
        };
        if ok == 0 {
            return Err(io::Error::last_os_error());
        }
        if dst.pbData.is_null() {
            return Err(invalid());
        }
        let res = if dst.cbData == 0 || dst.cbData > 8192 {
            Err(invalid())
        } else {
            Ok(std::slice::from_raw_parts(dst.pbData, dst.cbData as usize).to_vec())
        };
        LocalFree(dst.pbData.cast());
        res
    }
}
type Binding = (String, String, FileId, ReceiptDigest, usize, String);
const DOMAIN: &str = "CrewNative/receipt-origin/v1";
pub(crate) fn record(
    path: &Path,
    digest: ReceiptDigest,
    id: FileId,
    seat: usize,
    run: &str,
) -> io::Result<()> {
    if seat >= 4 || !generated_id(run, 3) {
        return Err(invalid());
    }
    let (metadata, name) = location(path, true)?;
    let bytes = serde_json::to_vec(&(DOMAIN, name, id, digest, seat, run))?;
    let sealed = transform(&bytes, true)?;
    let mut f = OpenOptions::new()
        .create_new(true)
        .write(true)
        .open(metadata)?;
    f.write_all(&sealed)?;
    f.sync_all()
}
pub(crate) fn lookup(path: &Path, digest: ReceiptDigest, id: FileId) -> Option<(usize, String)> {
    let (metadata, name) = location(path, false).ok()?;
    let m = fs::symlink_metadata(&metadata).ok()?;
    if !m.is_file() || is_symlink_or_reparse(&m) || m.len() > 8192 {
        return None;
    }
    let mut blob = Vec::new();
    File::open(metadata)
        .ok()?
        .take(8193)
        .read_to_end(&mut blob)
        .ok()?;
    let bytes = transform(&blob, false).ok()?;
    let (tag, n, file, hash, seat, run): Binding = serde_json::from_slice(&bytes).ok()?;
    (tag == DOMAIN
        && n == name
        && file == id
        && hash == digest
        && seat < 4
        && generated_id(&run, 3))
    .then_some((seat, run))
}
