//! Same-process offline native Gemma 4 E4B bridge via dynamically loaded Unsloth Studio CPython.

use std::{
    ffi::{c_char, c_int, c_void, CString},
    fs,
    path::{Path, PathBuf},
    ptr::null_mut,
    sync::OnceLock,
};
use windows_sys::Win32::{
    Foundation::HMODULE,
    System::LibraryLoader::{GetProcAddress, LoadLibraryW},
};

#[repr(C)]
struct PyObject {
    _private: [u8; 0],
}

type PySetProgramNameFn = unsafe extern "C" fn(*const u16);
type PyInitializeExFn = unsafe extern "C" fn(c_int);
type PyIsInitializedFn = unsafe extern "C" fn() -> c_int;
type PyEvalSaveThreadFn = unsafe extern "C" fn() -> *mut c_void;
type PyGILStateEnsureFn = unsafe extern "C" fn() -> c_int;
type PyGILStateReleaseFn = unsafe extern "C" fn(c_int);
type PyImportImportModuleFn = unsafe extern "C" fn(*const c_char) -> *mut PyObject;
type PyObjectGetAttrStringFn = unsafe extern "C" fn(*mut PyObject, *const c_char) -> *mut PyObject;
type PyObjectCallFunctionObjArgsFn = unsafe extern "C" fn(*mut PyObject, ...) -> *mut PyObject;
type PyUnicodeFromStringAndSizeFn = unsafe extern "C" fn(*const c_char, isize) -> *mut PyObject;
type PyUnicodeAsUTF8AndSizeFn = unsafe extern "C" fn(*mut PyObject, *mut isize) -> *const c_char;
type PyErrOccurredFn = unsafe extern "C" fn() -> *mut PyObject;
type PyErrGetRaisedExceptionFn = unsafe extern "C" fn() -> *mut PyObject;
type PyErrClearFn = unsafe extern "C" fn();
type PyObjectStrFn = unsafe extern "C" fn(*mut PyObject) -> *mut PyObject;
type PyDecRefFn = unsafe extern "C" fn(*mut PyObject);
type PySysGetObjectFn = unsafe extern "C" fn(*const c_char) -> *mut PyObject;
type PyListInsertFn = unsafe extern "C" fn(*mut PyObject, isize, *mut PyObject) -> c_int;

struct PythonApi {
    _module: HMODULE,
    _program_name_utf16: Vec<u16>,
    py_set_program_name: PySetProgramNameFn,
    py_initialize_ex: PyInitializeExFn,
    py_is_initialized: PyIsInitializedFn,
    py_eval_save_thread: PyEvalSaveThreadFn,
    py_gil_state_ensure: PyGILStateEnsureFn,
    py_gil_state_release: PyGILStateReleaseFn,
    py_import_import_module: PyImportImportModuleFn,
    py_object_get_attr_string: PyObjectGetAttrStringFn,
    py_object_call_function_obj_args: PyObjectCallFunctionObjArgsFn,
    py_unicode_from_string_and_size: PyUnicodeFromStringAndSizeFn,
    py_unicode_as_utf8_and_size: PyUnicodeAsUTF8AndSizeFn,
    py_err_occurred: PyErrOccurredFn,
    py_err_get_raised_exception: PyErrGetRaisedExceptionFn,
    py_err_clear: PyErrClearFn,
    py_object_str: PyObjectStrFn,
    py_dec_ref: PyDecRefFn,
    py_sys_get_object: PySysGetObjectFn,
    py_list_insert: PyListInsertFn,
}

// SAFETY: Once initialized, PythonApi holds read-only function pointers to the process-wide
// dynamically loaded CPython DLL; all Python C API calls synchronize via PyGILState_Ensure/Release.
unsafe impl Send for PythonApi {}
// SAFETY: Same as Send above; CPython GIL serializes interpreter access across threads.
unsafe impl Sync for PythonApi {}

static PYTHON_RUNTIME: OnceLock<Result<PythonApi, String>> = OnceLock::new();

struct GilGuard<'a> {
    api: &'a PythonApi,
    state: c_int,
}

impl<'a> GilGuard<'a> {
    fn acquire(api: &'a PythonApi) -> Self {
        // SAFETY: CPython is initialized and PyEval_SaveThread was called during setup.
        let state = unsafe { (api.py_gil_state_ensure)() };
        Self { api, state }
    }
}

impl Drop for GilGuard<'_> {
    fn drop(&mut self) {
        // SAFETY: Pairs with PyGILState_Ensure on the same thread.
        unsafe { (self.api.py_gil_state_release)(self.state) };
    }
}

struct PyRef<'a> {
    api: &'a PythonApi,
    ptr: *mut PyObject,
}

impl<'a> PyRef<'a> {
    fn new(api: &'a PythonApi, ptr: *mut PyObject) -> Option<Self> {
        if ptr.is_null() {
            None
        } else {
            Some(Self { api, ptr })
        }
    }

    fn as_ptr(&self) -> *mut PyObject {
        self.ptr
    }
}

impl Drop for PyRef<'_> {
    fn drop(&mut self) {
        // SAFETY: Owns a non-null strong reference to a CPython object while GIL is held.
        unsafe { (self.api.py_dec_ref)(self.ptr) };
    }
}

const OFFLINE_ENV_KEYS: [&str; 8] = [
    "HF_HUB_OFFLINE",
    "TRANSFORMERS_OFFLINE",
    "HF_HUB_DISABLE_TELEMETRY",
    "HF_HUB_DISABLE_IMPLICIT_TOKEN",
    "UNSLOTH_OFFLINE",
    "UNSLOTH_DISABLE_STATISTICS",
    "PIP_NO_INDEX",
    "UV_OFFLINE",
];

fn set_offline_env() {
    for key in OFFLINE_ENV_KEYS {
        std::env::set_var(key, "1");
    }
}

fn to_wide_nul(path: &Path) -> Vec<u16> {
    use std::os::windows::ffi::OsStrExt;
    path.as_os_str().encode_wide().chain(Some(0)).collect()
}

fn parse_pyvenv_cfg(contents: &str) -> (Option<PathBuf>, Option<String>) {
    let mut home = None;
    let mut version_info = None;
    for line in contents.lines() {
        let Some((k, v)) = line.split_once('=') else {
            continue;
        };
        let key = k.trim();
        let val = v.trim();
        if key == "home" && !val.is_empty() {
            home = Some(PathBuf::from(val));
        } else if key == "version_info" && !val.is_empty() {
            version_info = Some(val.to_string());
        }
    }
    (home, version_info)
}

fn find_python_dll_in_dir(dir: &Path, preferred_minor: Option<&str>) -> Option<PathBuf> {
    if let Some(minor) = preferred_minor {
        let candidate = dir.join(format!("python3{minor}.dll"));
        if candidate.is_file() {
            return Some(candidate);
        }
    }
    let entries = fs::read_dir(dir).ok()?;
    let mut matches: Vec<PathBuf> = entries
        .filter_map(|e| e.ok())
        .map(|e| e.path())
        .filter(|p| {
            p.is_file()
                && p.file_name()
                    .and_then(|n| n.to_str())
                    .map(|name| {
                        let lower = name.to_ascii_lowercase();
                        lower.starts_with("python3")
                            && lower.ends_with(".dll")
                            && lower != "python3.dll"
                            && lower["python3".len()..lower.len() - ".dll".len()]
                                .bytes()
                                .all(|b| b.is_ascii_digit())
                    })
                    .unwrap_or(false)
        })
        .collect();
    matches.sort();
    matches.into_iter().next()
}

fn resolve_python_dll(venv_root: &Path) -> Result<(PathBuf, PathBuf), String> {
    if !venv_root.is_dir() {
        return Err("Unsloth Studio Python directory missing".to_string());
    }
    let program_exe = venv_root.join("Scripts").join("python.exe");
    if !program_exe.is_file() {
        return Err("Unsloth Studio python.exe missing".to_string());
    }

    if let Some(dll) = find_python_dll_in_dir(venv_root, None) {
        return Ok((dll, program_exe));
    }

    let cfg_path = venv_root.join("pyvenv.cfg");
    let cfg_text = fs::read_to_string(&cfg_path)
        .map_err(|_| "Unsloth Studio pyvenv.cfg missing or unreadable".to_string())?;
    let (home, version_info) = parse_pyvenv_cfg(&cfg_text);
    let home_dir = home.ok_or_else(|| "pyvenv.cfg missing home entry".to_string())?;
    let preferred_minor = version_info.as_deref().and_then(|v| {
        let mut parts = v.split('.');
        let major = parts.next()?;
        let minor = parts.next()?;
        if major == "3" && minor.bytes().all(|b| b.is_ascii_digit()) {
            Some(minor)
        } else {
            None
        }
    });
    let dll = find_python_dll_in_dir(&home_dir, preferred_minor)
        .ok_or_else(|| "CPython 3.x DLL not found in Unsloth Studio base home".to_string())?;
    Ok((dll, program_exe))
}

fn resolve_unsloth_python_root() -> Result<PathBuf, String> {
    if let Some(val) = std::env::var_os("CREW_UNSLOTH_PYTHON_ROOT") {
        if !val.is_empty() {
            return Ok(PathBuf::from(val));
        }
    }
    let profile = std::env::var_os("USERPROFILE")
        .filter(|v| !v.is_empty())
        .ok_or_else(|| "USERPROFILE not set; cannot locate Unsloth Studio Python".to_string())?;
    Ok(PathBuf::from(profile)
        .join(".unsloth")
        .join("studio")
        .join("unsloth_studio"))
}

fn resolve_checkpoint_dir() -> Result<PathBuf, String> {
    if let Some(val) = std::env::var_os("CREW_GEMMA_CHECKPOINT") {
        if !val.is_empty() {
            return Ok(PathBuf::from(val));
        }
    }
    let profile = std::env::var_os("USERPROFILE")
        .filter(|v| !v.is_empty())
        .ok_or_else(|| "USERPROFILE not set; cannot locate Gemma 4 E4B checkpoint".to_string())?;
    Ok(PathBuf::from(profile)
        .join("Models")
        .join("google")
        .join("gemma-4-E4B-it"))
}

fn resolve_model_support_dir() -> Result<PathBuf, String> {
    if let Some(val) = std::env::var_os("CREW_MODEL_SUPPORT_DIR") {
        if !val.is_empty() {
            let p = PathBuf::from(val);
            if p.join("gemma_bridge.py").is_file() {
                return Ok(p);
            }
            return Err("CREW_MODEL_SUPPORT_DIR missing gemma_bridge.py".to_string());
        }
    }

    let mut roots = Vec::new();
    if let Ok(exe) = std::env::current_exe() {
        if let Some(dir) = exe.parent() {
            roots.push(dir.to_path_buf());
        }
    }
    if let Ok(cwd) = std::env::current_dir() {
        roots.push(cwd);
    }

    for start in roots {
        for ancestor in start.ancestors() {
            for rel in ["model_support", "rust\\app\\model_support"] {
                let candidate = ancestor.join(rel);
                if candidate.join("gemma_bridge.py").is_file() {
                    return Ok(candidate);
                }
            }
        }
    }
    Err("model_support/gemma_bridge.py sidecar directory not found".to_string())
}

unsafe fn load_symbol<T>(module: HMODULE, name: &[u8]) -> Result<T, String> {
    let proc = GetProcAddress(module, name.as_ptr())
        .ok_or_else(|| format!("missing CPython symbol: {}", String::from_utf8_lossy(name)))?;
    Ok(std::mem::transmute_copy(&proc))
}

fn init_python_runtime() -> Result<PythonApi, String> {
    set_offline_env();
    let venv_root = resolve_unsloth_python_root()?;
    let (dll_path, program_exe) = resolve_python_dll(&venv_root)?;

    let dll_wide = to_wide_nul(&dll_path);
    // SAFETY: dll_wide is nul-terminated UTF-16 pointing to an existing CPython DLL.
    let module = unsafe { LoadLibraryW(dll_wide.as_ptr()) };
    if module.is_null() {
        return Err("LoadLibraryW failed for Unsloth Studio CPython DLL".to_string());
    }

    // SAFETY: Each symbol is resolved from the loaded CPython 3.13 DLL with matching ABI signature.
    let api = unsafe {
        PythonApi {
            _module: module,
            _program_name_utf16: to_wide_nul(&program_exe),
            py_set_program_name: load_symbol(module, b"Py_SetProgramName\0")?,
            py_initialize_ex: load_symbol(module, b"Py_InitializeEx\0")?,
            py_is_initialized: load_symbol(module, b"Py_IsInitialized\0")?,
            py_eval_save_thread: load_symbol(module, b"PyEval_SaveThread\0")?,
            py_gil_state_ensure: load_symbol(module, b"PyGILState_Ensure\0")?,
            py_gil_state_release: load_symbol(module, b"PyGILState_Release\0")?,
            py_import_import_module: load_symbol(module, b"PyImport_ImportModule\0")?,
            py_object_get_attr_string: load_symbol(module, b"PyObject_GetAttrString\0")?,
            py_object_call_function_obj_args: load_symbol(module, b"PyObject_CallFunctionObjArgs\0")?,
            py_unicode_from_string_and_size: load_symbol(module, b"PyUnicode_FromStringAndSize\0")?,
            py_unicode_as_utf8_and_size: load_symbol(module, b"PyUnicode_AsUTF8AndSize\0")?,
            py_err_occurred: load_symbol(module, b"PyErr_Occurred\0")?,
            py_err_get_raised_exception: load_symbol(module, b"PyErr_GetRaisedException\0")?,
            py_err_clear: load_symbol(module, b"PyErr_Clear\0")?,
            py_object_str: load_symbol(module, b"PyObject_Str\0")?,
            py_dec_ref: load_symbol(module, b"Py_DecRef\0")?,
            py_sys_get_object: load_symbol(module, b"PySys_GetObject\0")?,
            py_list_insert: load_symbol(module, b"PyList_Insert\0")?,
        }
    };

    // SAFETY: Program name buffer lives inside PythonApi in OnceLock for the process lifetime.
    unsafe {
        if (api.py_is_initialized)() == 0 {
            (api.py_set_program_name)(api._program_name_utf16.as_ptr());
            (api.py_initialize_ex)(0);
            (api.py_eval_save_thread)();
        }
    }
    Ok(api)
}

fn py_str_to_string(api: &PythonApi, obj: *mut PyObject) -> Result<String, String> {
    let mut len: isize = 0;
    // SAFETY: GIL is held and obj is a valid PyUnicodeObject.
    let ptr = unsafe { (api.py_unicode_as_utf8_and_size)(obj, &mut len) };
    if ptr.is_null() || len < 0 {
        return Err("failed to decode Python string as UTF-8".to_string());
    }
    // SAFETY: ptr points to len valid UTF-8 bytes owned by obj while obj is alive.
    let bytes = unsafe { std::slice::from_raw_parts(ptr.cast::<u8>(), len as usize) };
    std::str::from_utf8(bytes)
        .map(|s| s.to_string())
        .map_err(|_| "Python string was not valid UTF-8".to_string())
}

fn fetch_python_error(api: &PythonApi, context: &str) -> String {
    // SAFETY: GIL is held.
    unsafe {
        if (api.py_err_occurred)().is_null() {
            return context.to_string();
        }
        let exc = PyRef::new(api, (api.py_err_get_raised_exception)());
        (api.py_err_clear)();
        if let Some(exc_ref) = exc {
            if let Some(str_ref) = PyRef::new(api, (api.py_object_str)(exc_ref.as_ptr())) {
                if let Ok(msg) = py_str_to_string(api, str_ref.as_ptr()) {
                    return format!("{context}: {msg}");
                }
            }
        }
        context.to_string()
    }
}

fn make_py_str<'a>(api: &'a PythonApi, s: &str) -> Result<PyRef<'a>, String> {
    let len = isize::try_from(s.len()).map_err(|_| "string too long for CPython".to_string())?;
    // SAFETY: GIL is held and s.as_ptr() is valid for len UTF-8 bytes.
    let raw = unsafe { (api.py_unicode_from_string_and_size)(s.as_ptr().cast(), len) };
    PyRef::new(api, raw).ok_or_else(|| fetch_python_error(api, "PyUnicode_FromStringAndSize failed"))
}

fn is_valid_sha256_hex(s: &str) -> bool {
    s.len() == 64 && s.bytes().all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

fn generate_with_paths(model_support_dir: &Path, checkpoint_dir: &Path) -> Result<String, String> {
    crate::trace::event("native_runtime_begin");
    let api = PYTHON_RUNTIME
        .get_or_init(init_python_runtime)
        .as_ref()
        .map_err(|e| e.clone())?;

    let _gil = GilGuard::acquire(api);
    crate::trace::event("native_runtime_ready");

    let support_str = model_support_dir
        .to_str()
        .ok_or_else(|| "model_support path is not valid UTF-8".to_string())?;
    let checkpoint_str = checkpoint_dir
        .to_str()
        .ok_or_else(|| "checkpoint path is not valid UTF-8".to_string())?;

    // SAFETY: GIL is held; PySys_GetObject returns a borrowed reference to sys.path.
    unsafe {
        let sys_path = (api.py_sys_get_object)(b"path\0".as_ptr().cast());
        if sys_path.is_null() {
            return Err(fetch_python_error(api, "failed to access sys.path"));
        }
        let support_py = make_py_str(api, support_str)?;
        if (api.py_list_insert)(sys_path, 0, support_py.as_ptr()) != 0 {
            return Err(fetch_python_error(api, "failed to insert model_support into sys.path"));
        }
    }

    let mod_name = CString::new("gemma_bridge").map_err(|_| "invalid module name".to_string())?;
    // SAFETY: GIL is held and mod_name is nul-terminated.
    let module = PyRef::new(api, unsafe { (api.py_import_import_module)(mod_name.as_ptr()) })
        .ok_or_else(|| fetch_python_error(api, "failed to import gemma_bridge"))?;

    let fn_name =
        CString::new("generate_pending_reply").map_err(|_| "invalid function name".to_string())?;
    // SAFETY: GIL is held, module is valid, and fn_name is nul-terminated.
    let func = PyRef::new(api, unsafe {
        (api.py_object_get_attr_string)(module.as_ptr(), fn_name.as_ptr())
    })
    .ok_or_else(|| fetch_python_error(api, "missing gemma_bridge.generate_pending_reply"))?;

    let ckpt_py = make_py_str(api, checkpoint_str)?;
    // SAFETY: GIL is held; variadic call is terminated with a null PyObject pointer.
    let result = PyRef::new(api, unsafe {
        (api.py_object_call_function_obj_args)(
            func.as_ptr(),
            ckpt_py.as_ptr(),
            null_mut::<PyObject>(),
        )
    })
    .ok_or_else(|| fetch_python_error(api, "gemma_bridge.generate_pending_reply failed"))?;

    let reply = py_str_to_string(api, result.as_ptr())?;
    crate::trace::event("native_validation_begin");
    if !gemma_fixture_gate::accepts_reply(&reply) {
        crate::trace::event("native_validation_refused");
        return Err("raw suggestion did not match the ordered fixture".into());
    }
    crate::trace::event("native_validation_ok");
    Ok(crate::flow::DIGEST.to_owned())
}

/// Run offline native Gemma 4 E4B in-process via dynamically loaded Unsloth Studio CPython
/// and return ONLY the validated SHA-256 preview digest for the two-step `pending` fixture.
pub fn generate() -> Result<String, String> {
    let model_support_dir = resolve_model_support_dir()?;
    let checkpoint_dir = resolve_checkpoint_dir()?;
    generate_with_paths(&model_support_dir, &checkpoint_dir)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    struct TempDir(PathBuf);

    impl TempDir {
        fn new(prefix: &str) -> Self {
            let nanos = SystemTime::now()
                .duration_since(UNIX_EPOCH)
                .expect("clock")
                .as_nanos();
            let dir = std::env::temp_dir().join(format!("{prefix}_{}_{}", std::process::id(), nanos));
            fs::create_dir_all(&dir).expect("create temp dir");
            Self(dir)
        }
    }

    impl Drop for TempDir {
        fn drop(&mut self) {
            let _ = fs::remove_dir_all(&self.0);
        }
    }

    #[test]
    fn parse_pyvenv_cfg_extracts_home_and_version() {
        let sample = "home = C:\\Python313\nimplementation = CPython\nversion_info = 3.13.16\n";
        let (home, ver) = parse_pyvenv_cfg(sample);
        assert_eq!(home, Some(PathBuf::from(r"C:\Python313")));
        assert_eq!(ver.as_deref(), Some("3.13.16"));
    }

    #[test]
    fn resolve_python_dll_finds_base_dll_via_pyvenv_cfg() {
        let tmp = TempDir::new("gemma_pyvenv_test");
        let venv = tmp.0.join("venv");
        let base = tmp.0.join("base");
        fs::create_dir_all(venv.join("Scripts")).unwrap();
        fs::create_dir_all(&base).unwrap();
        fs::write(venv.join("Scripts").join("python.exe"), b"").unwrap();
        fs::write(base.join("python3.dll"), b"").unwrap();
        fs::write(base.join("python313.dll"), b"").unwrap();
        fs::write(
            venv.join("pyvenv.cfg"),
            format!("home = {}\nversion_info = 3.13\n", base.display()),
        )
        .unwrap();

        let (dll, exe) = resolve_python_dll(&venv).expect("should resolve python313.dll");
        assert_eq!(dll, base.join("python313.dll"));
        assert_eq!(exe, venv.join("Scripts").join("python.exe"));
    }

    #[test]
    fn resolve_python_dll_fails_closed_when_missing() {
        let tmp = TempDir::new("gemma_missing_venv");
        let err = resolve_python_dll(&tmp.0.join("absent")).unwrap_err();
        assert!(err.contains("missing"));
    }

    #[test]
    fn validate_sha256_digest_accepts_only_64_lowercase_hex() {
        let valid = "9228b8a0a4de3277e36046df88878de83ad9aef6f60a710862f4b9bdc33a3aea";
        assert!(is_valid_sha256_hex(valid));
        assert!(!is_valid_sha256_hex(&valid.to_ascii_uppercase()));
        assert!(!is_valid_sha256_hex("abc"));
        assert!(!is_valid_sha256_hex(&format!("{valid}\n")));
        assert!(!is_valid_sha256_hex(&format!("{{\"digest\":\"{valid}\"}}")));
    }

    #[test]
    fn digest_only_sidecar_cannot_unlock_preview() {
        // Keep the synthetic module out of the suite's process-wide import cache.
        const CHILD: &str = "CREW_GATE_REGRESSION_CHILD";
        if std::env::var_os(CHILD).is_none() {
            let status = std::process::Command::new(std::env::current_exe().unwrap())
                .args(["--exact", "gemma::tests::digest_only_sidecar_cannot_unlock_preview"])
                .env(CHILD, "1").status().unwrap();
            assert!(status.success());
            return;
        }
        let dir = TempDir::new("digest_only_sidecar");
        fs::write(dir.0.join("gemma_bridge.py"), format!("def generate_pending_digest(p): return '{}'\ndef generate_pending_reply(p): return '{}'\n", crate::flow::DIGEST, crate::flow::DIGEST)).unwrap();
        assert!(generate_with_paths(&dir.0, &dir.0).is_err());
    }

    #[test]
    fn embedded_cpython_loads_and_rejects_missing_checkpoint_without_fallback() {
        let support = resolve_model_support_dir().expect("model_support sidecar must exist");
        let tmp = TempDir::new("gemma_absent_ckpt");
        let err = generate_with_paths(&support, &tmp.0.join("absent_checkpoint"))
            .expect_err("missing checkpoint must fail closed");
        assert!(
            err.contains("checkpoint directory missing"),
            "unexpected error: {err}"
        );
    }

    #[test]
    #[ignore = "loads 16GB staged Gemma 4 E4B checkpoint"]
    fn live_pending_fixture_returns_exact_digest() {
        let digest = generate().expect("live offline Gemma 4 E4B pending fixture should succeed");
        assert_eq!(
            digest,
            "9228b8a0a4de3277e36046df88878de83ad9aef6f60a710862f4b9bdc33a3aea"
        );
    }
}
