//! In-process, text-only inference with the pinned Unsloth QAT GGUF and native runtime.
use sha2::{Digest, Sha256};
use std::{
    ffi::{c_char, CString},
    fs::{self, File, OpenOptions},
    io::{self, Read},
    os::windows::{ffi::OsStrExt, fs::OpenOptionsExt},
    path::{Component, Path, PathBuf, Prefix},
    sync::atomic::{AtomicBool, AtomicU8, Ordering},
};
use windows_sys::Win32::System::LibraryLoader::{
    GetProcAddress, LoadLibraryExW, LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR, LOAD_LIBRARY_SEARCH_SYSTEM32,
};

const MODEL_NAME: &str = "gemma-4-E4B-it-qat-UD-Q2_K_XL.gguf";
const MODEL_BYTES: u64 = 3_219_532_192;
const MODEL_HASH: &str = "79dde517866cfbb5c00230b530de17910fc7fc78f8827554d0e14281ce5faf03";
const CPU: &str = "ggml-cpu-x64.dll";
const RUNTIME: [(&str, u64, &str); 4] = [
    (
        "llama.dll",
        3_641_152,
        "5cd75dd1590f694c8b436058d8e3657f9eb0268a2471efb19ae7cf55fd19e1d4",
    ),
    (
        "ggml.dll",
        76_096,
        "ed42629aaa4a49f7b40b829c99a7e5f66c3ef19de2f0f45362e8569dc8ce3b20",
    ),
    (
        "ggml-base.dll",
        768_320,
        "db504cedab747c4d6e5d626fc64300e1292f3429c2df84de75ae6733824ccc43",
    ),
    (
        CPU,
        911_168,
        "7315f72514eee6cadbc4ef1cd8110fb68ce9070685f3c996a9aeb4607541013d",
    ),
];
const PROMPT: &str = concat!(
    "<|turn>user\nReturn exactly this JSON object without markup or commentary: ",
    r#"{"steps":[{"label":"first","action":"select","target":"fixture:button"},{"label":"second","action":"select","target":"fixture:button"}]}"#,
    "<turn|>\n<|turn>model\n<|channel>thought\n<channel|>"
);

static CANCEL: AtomicBool = AtomicBool::new(false);
static STATUS: AtomicU8 = AtomicU8::new(0);
pub fn status_line() -> &'static str {
    match STATUS.load(Ordering::Acquire) {
        1 => "Gemma QAT: file missing, refused or not verified. No inference ran.",
        2 => "Gemma QAT: local bytes verified. No validated generation yet.",
        3 => "Gemma QAT: local bytes verified; fresh generation validated this session.",
        _ => "Gemma QAT: local file and bytes not checked. No inference yet.",
    }
}
pub fn reset_cancel() {
    CANCEL.store(false, Ordering::Release);
}
pub fn cancel() {
    CANCEL.store(true, Ordering::Release);
}
pub fn is_cancelled() -> bool {
    CANCEL.load(Ordering::Acquire)
}
extern "C" fn cancelled() -> i32 {
    i32::from(is_cancelled())
}
extern "C" fn event(code: i32) {
    crate::trace::event(match code {
        1 => "model_load_begin",
        2 => "model_load_ok",
        3 => "model_generate_begin",
        4 => "model_generate_ok",
        5 => "context_2048_verified",
        6 => "context_4096_verified",
        _ => return,
    });
}

type Run = unsafe extern "C" fn(
    *const u16,
    *const c_char,
    *const c_char,
    *const c_char,
    *mut c_char,
    i32,
    u32,
    extern "C" fn(i32),
    extern "C" fn() -> i32,
) -> i32;

#[link(name = "kernel32")]
extern "system" {
    fn GetDriveTypeW(root: *const u16) -> u32;
}

pub(crate) fn local_disk(path: &Path) -> bool {
    let Some(Component::Prefix(prefix)) = path.components().next() else {
        return false;
    };
    let (Prefix::Disk(letter) | Prefix::VerbatimDisk(letter)) = prefix.kind() else {
        return false;
    };
    let root = [u16::from(letter), 58, 92, 0];
    // SAFETY: root is the NUL-terminated name of a drive. 3 = DRIVE_FIXED.
    path.is_absolute() && unsafe { GetDriveTypeW(root.as_ptr()) } == 3
}

fn verified_file(path: &Path, bytes: u64, expected: &str) -> io::Result<File> {
    if !local_disk(path) {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    let path = fs::canonicalize(path)?;
    if !local_disk(&path) || !fs::metadata(&path)?.is_file() {
        return Err(io::ErrorKind::InvalidInput.into());
    }
    // Permit other readers (llama.cpp) but hold out writes/deletes during inference.
    let mut file = OpenOptions::new().read(true).share_mode(1).open(path)?;
    if file.metadata()?.len() != bytes {
        return Err(io::ErrorKind::InvalidData.into());
    }
    let mut hasher = Sha256::new();
    let mut buffer = vec![0; 1024 * 1024];
    loop {
        if cancelled() != 0 {
            return Err(io::ErrorKind::Interrupted.into());
        }
        let count = file.read(&mut buffer)?;
        if count == 0 {
            break;
        }
        hasher.update(&buffer[..count]);
    }
    if format!("{:x}", hasher.finalize()) != expected {
        return Err(io::ErrorKind::InvalidData.into());
    }
    Ok(file)
}

fn path_arg(path: &Path) -> Result<CString, &'static str> {
    let text = path.to_str().ok_or("path_encoding_refused")?;
    CString::new(text.strip_prefix(r"\\?\").unwrap_or(text)).map_err(|_| "path_encoding_refused")
}

pub fn generate(cap: u32) -> Result<String, &'static str> {
    if !matches!(cap, 2048 | 4096) {
        return Err("invalid_context_cap");
    }
    STATUS.store(1, Ordering::Release);
    let exe = std::env::current_exe().map_err(|_| "app_location_unavailable")?;
    let root = exe.parent().ok_or("app_location_unavailable")?;
    let path = std::env::var_os("CREW_GGUF_MODEL")
        .map(PathBuf::from)
        .unwrap_or_else(|| root.join("model").join(MODEL_NAME));
    if !local_disk(&path) {
        return Err("model_path_refused");
    }
    let path = fs::canonicalize(path).map_err(|e| match e.kind() {
        io::ErrorKind::NotFound => "model_file_missing",
        _ => "model_file_unavailable",
    })?;
    crate::trace::event("model_hash_begin");
    let _pinned_model =
        verified_file(&path, MODEL_BYTES, MODEL_HASH).map_err(|e| match e.kind() {
            io::ErrorKind::Interrupted => "generation_cancelled",
            _ => "model_pin_refused",
        })?;
    STATUS.store(2, Ordering::Release);
    crate::trace::event("model_hash_ok");
    let dll_dir = root.join("runtime");
    let mut pinned_runtime = Vec::with_capacity(RUNTIME.len());
    for (name, count, sha) in RUNTIME {
        pinned_runtime.push(
            verified_file(&dll_dir.join(name), count, sha).map_err(|_| "runtime_pin_refused")?,
        );
    }
    let path_ffi = path_arg(&path)?;
    let cpu_ffi = path_arg(&dll_dir.join(CPU))?;
    let prompt = CString::new(PROMPT).map_err(|_| "prompt_encoding_refused")?;
    let adapter = dll_dir.join("crew_qat_adapter.dll");
    let adapter_w: Vec<_> = adapter.as_os_str().encode_wide().chain(Some(0)).collect();
    let dir_w: Vec<_> = dll_dir.as_os_str().encode_wide().chain(Some(0)).collect();
    // SAFETY: the DLL is packaged beside the EXE in the private runtime directory, with
    // dependency search confined to its directory and System32. Keep it loaded for process life.
    let module = unsafe {
        LoadLibraryExW(
            adapter_w.as_ptr(),
            std::ptr::null_mut(),
            LOAD_LIBRARY_SEARCH_DLL_LOAD_DIR | LOAD_LIBRARY_SEARCH_SYSTEM32,
        )
    };
    if module.is_null() {
        return Err("runtime_adapter_unavailable");
    }
    // SAFETY: the matching packaged adapter exports exactly this versioned fixed-signature ABI.
    let raw = unsafe { GetProcAddress(module, c"crew_qat_v2".as_ptr().cast()) }
        .ok_or("adapter_context_cap_unsupported")?;
    let run: Run = unsafe { std::mem::transmute(raw) };
    let mut output = [0u8; 2048];
    crate::trace::event("native_runtime_ready");
    // SAFETY: the input strings are NUL-terminated and remain alive; output has capacity bytes.
    let count = unsafe {
        run(
            dir_w.as_ptr(),
            cpu_ffi.as_ptr(),
            path_ffi.as_ptr(),
            prompt.as_ptr(),
            output.as_mut_ptr().cast(),
            output.len() as i32,
            cap,
            event,
            cancelled,
        )
    };
    if cancelled() != 0 {
        return Err("generation_cancelled");
    }
    if !(1..=output.len() as i32).contains(&count) {
        return Err(match count {
            -1 => "runtime_module_unavailable",
            -2 => "runtime_abi_refused",
            -3 => "runtime_backend_unavailable",
            -4 => "model_load_refused",
            -5 => "model_context_refused",
            -6 => "model_decode_refused",
            -7 => "model_reply_incomplete",
            -10 => "adapter_context_cap_unsupported",
            -11 => "prompt_budget_exhausted",
            _ => "native_inference_refused",
        });
    }
    let reply = std::str::from_utf8(&output[..count as usize])
        .map_err(|_| "model_reply_encoding_refused")?;
    crate::trace::event("native_validation_begin");
    if !gemma_fixture_gate::accepts_reply(reply) {
        return Err("native_validation_refused");
    }
    STATUS.store(3, Ordering::Release);
    crate::trace::event("native_validation_ok");
    Ok(crate::flow::DIGEST.to_owned())
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn network_device_relative_and_drive_relative_inputs_are_rejected() {
        for raw in [
            r"\\host\share\file.gguf",
            r"\\?\UNC\host\share\file.gguf",
            r"\\.\PhysicalDrive0",
            r"C:file.gguf",
            "file.gguf",
        ] {
            assert!(!local_disk(Path::new(raw)), "{raw}");
        }
    }
}
