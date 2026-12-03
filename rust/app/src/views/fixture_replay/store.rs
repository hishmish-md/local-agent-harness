//! Only the declarative fixture steps enter DPAPI. No consent or field values.
use std::{
    fs,
    io::{self, Read, Write},
    path::PathBuf,
    ptr::{null, null_mut},
};
use windows_sys::Win32::{Foundation::LocalFree, Security::Cryptography::*};
fn path() -> io::Result<PathBuf> {
    let base = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .filter(|p| p.is_absolute())
        .ok_or(io::ErrorKind::NotFound)?;
    Ok(base.join("CrewNative").join("fixture-skill.dpapi"))
}
fn crypt(input: &[u8], encrypt: bool) -> io::Result<Vec<u8>> {
    let data = CRYPT_INTEGER_BLOB {
        cbData: input
            .len()
            .try_into()
            .map_err(|_| io::ErrorKind::InvalidData)?,
        pbData: input.as_ptr().cast_mut(),
    };
    let mut out = CRYPT_INTEGER_BLOB::default();
    // SAFETY: borrowed input lives through the call; DPAPI owns the output until LocalFree.
    unsafe {
        let ok = if encrypt {
            CryptProtectData(
                &data,
                null(),
                null(),
                null(),
                null(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut out,
            )
        } else {
            CryptUnprotectData(
                &data,
                null_mut(),
                null(),
                null(),
                null(),
                CRYPTPROTECT_UI_FORBIDDEN,
                &mut out,
            )
        };
        if ok == 0 {
            return Err(io::Error::last_os_error());
        }
        let bytes = if out.cbData == 0 {
            Vec::new()
        } else {
            std::slice::from_raw_parts(out.pbData, out.cbData as usize).to_vec()
        };
        LocalFree(out.pbData.cast());
        Ok(bytes)
    }
}
pub(super) fn save(plan: &[super::Step], previous: Option<&[super::Step]>) -> io::Result<Vec<u8>> {
    let path = path()?;
    let entries = |steps: &[super::Step]| steps.iter().map(|s| s.parts()).collect::<Vec<_>>();
    let current = entries(plan);
    // One atomic protected file; fresh recordings and consumed rollbacks keep no history.
    let plain = match previous {
        Some(prior) => {
            serde_json::to_vec(&serde_json::json!({"current":current,"previous":entries(prior)}))?
        }
        None => serde_json::to_vec(&current)?,
    };
    let bytes = crypt(&plain, true)?;
    fs::create_dir_all(path.parent().unwrap())?;
    let temp = path.with_extension(format!("{}.tmp", std::process::id()));
    let mut file = fs::OpenOptions::new()
        .create_new(true)
        .write(true)
        .open(&temp)?;
    let result = (|| {
        file.write_all(&bytes)?;
        file.sync_all()?;
        drop(file);
        fs::rename(&temp, &path)
    })();
    if result.is_err() {
        let _ = fs::remove_file(temp);
    }
    result.map(|_| bytes)
}
pub(super) fn blob() -> io::Result<Vec<u8>> {
    let mut bytes = Vec::new();
    fs::File::open(path()?)?
        .take(8193)
        .read_to_end(&mut bytes)?;
    if bytes.len() > 8192 {
        return Err(io::ErrorKind::InvalidData.into());
    }
    Ok(bytes)
}
pub(super) fn open() -> Option<(Vec<super::Step>, Option<Vec<super::Step>>, Vec<u8>)> {
    let bytes = blob().ok()?;
    let plain = crypt(&bytes, false).ok()?;
    let value: serde_json::Value = serde_json::from_slice(&plain).ok()?;
    let (current, previous) = match value {
        serde_json::Value::Object(mut obj) if obj.len() == 2 => (
            parse(obj.remove("current")?)?,
            Some(parse(obj.remove("previous")?)?),
        ),
        legacy => (parse(legacy)?, None),
    };
    Some((current, previous, bytes))
}
fn parse(value: serde_json::Value) -> Option<Vec<super::Step>> {
    let entries: Vec<(String, u16)> = serde_json::from_value(value).ok()?;
    if !(1..=8).contains(&entries.len()) {
        return None;
    }
    entries
        .iter()
        .map(|(s, w)| super::Step::parse(s, *w))
        .collect()
}
