//! Pure-std packaging integrity, allowlist validation, and unsigned inventory
//! verification for `pw_packaging`.
//!
//! Security & diagnostic invariants:
//! - Zero external crate dependencies (pure Rust `std`).
//! - Strict POSIX relative paths only (rejects `..`, `.`, backslashes, drive
//!   letters, leading/trailing/empty slashes, NUL/control bytes, symlinks,
//!   cache directories, test artifacts, and forbidden extensions such as
//!   `.gguf`, `.safetensors`, and `.env`).
//! - Unsigned inventories explicitly set `is_signed = false` and `trust = false`.
//!   Integrity verification (`integrity_verified = true`) proves byte-for-byte
//!   consistency against the inventory, never cryptographic signature or trust.
//! - All error messages are strictly path-free and never echo raw input paths,
//!   filenames, or OS filesystem error strings.

use std::collections::{BTreeMap, BTreeSet};
use std::fmt;
use std::fs::{self, File};
use std::io::{self, Read};
use std::path::{Path, PathBuf};

/// Schema version for the deterministic unsigned inventory format.
pub const INVENTORY_SCHEMA_VERSION: u32 = 1;

/// Canonical format identifier for unsigned inventories.
pub const INVENTORY_FORMAT: &str = "pw-packaging-unsigned-inventory-v1";

/// Standard inventory filename excluded from payload file entries.
pub const INVENTORY_FILENAME: &str = "INVENTORY.json";

/// Machine-readable, path-free error categories.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ErrorCode {
    EmptyPath,
    InvalidControlChar,
    BackslashNotAllowed,
    AbsoluteOrTrailingSlash,
    DriveLetterNotAllowed,
    EmptyPathSegment,
    PathTraversal,
    ForbiddenExtension,
    ForbiddenCacheOrHidden,
    ForbiddenTestArtifact,
    ForbiddenInventoryPath,
    DuplicatePath,
    PathNotAllowlisted,
    SymlinkNotAllowed,
    InvalidFileType,
    MissingEntry,
    ExtraEntry,
    SizeMismatch,
    DigestMismatch,
    InvalidInventorySchema,
    UnsupportedSignedInventory,
    MalformedInventoryJson,
    IoFailure,
}

/// Path-free error returned by all `pw_packaging` operations.
///
/// Neither `code()` nor `message()` nor `Display` ever contains raw paths,
/// filenames, drive letters, or OS `io::Error` text.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct PackagingError {
    code: ErrorCode,
    message: &'static str,
}

impl PackagingError {
    const fn new(code: ErrorCode, message: &'static str) -> Self {
        Self { code, message }
    }

    /// Returns the machine-readable error code.
    pub const fn code(&self) -> ErrorCode {
        self.code
    }

    /// Returns a static, path-free diagnostic message.
    pub const fn message(&self) -> &'static str {
        self.message
    }
}

impl fmt::Display for PackagingError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(self.message)
    }
}

impl std::error::Error for PackagingError {}

impl From<io::Error> for PackagingError {
    fn from(_err: io::Error) -> Self {
        // Intentionally discard the OS error string so local paths are never echoed.
        Self::new(
            ErrorCode::IoFailure,
            "filesystem I/O operation failed during packaging check",
        )
    }
}

// ---------------------------------------------------------------------------
// Pure-std SHA-256 (FIPS 180-4)
// ---------------------------------------------------------------------------

const SHA256_INIT: [u32; 8] = [
    0x6a09e667, 0xbb67ae85, 0x3c6ef372, 0xa54ff53a, 0x510e527f, 0x9b05688c, 0x1f83d9ab, 0x5be0cd19,
];

const SHA256_K: [u32; 64] = [
    0x428a2f98, 0x71374491, 0xb5c0fbcf, 0xe9b5dba5, 0x3956c25b, 0x59f111f1, 0x923f82a4, 0xab1c5ed5,
    0xd807aa98, 0x12835b01, 0x243185be, 0x550c7dc3, 0x72be5d74, 0x80deb1fe, 0x9bdc06a7, 0xc19bf174,
    0xe49b69c1, 0xefbe4786, 0x0fc19dc6, 0x240ca1cc, 0x2de92c6f, 0x4a7484aa, 0x5cb0a9dc, 0x76f988da,
    0x983e5152, 0xa831c66d, 0xb00327c8, 0xbf597fc7, 0xc6e00bf3, 0xd5a79147, 0x06ca6351, 0x14292967,
    0x27b70a85, 0x2e1b2138, 0x4d2c6dfc, 0x53380d13, 0x650a7354, 0x766a0abb, 0x81c2c92e, 0x92722c85,
    0xa2bfe8a1, 0xa81a664b, 0xc24b8b70, 0xc76c51a3, 0xd192e819, 0xd6990624, 0xf40e3585, 0x106aa070,
    0x19a4c116, 0x1e376c08, 0x2748774c, 0x34b0bcb5, 0x391c0cb3, 0x4ed8aa4a, 0x5b9cca4f, 0x682e6ff3,
    0x748f82ee, 0x78a5636f, 0x84c87814, 0x8cc70208, 0x90befffa, 0xa4506ceb, 0xbef9a3f7, 0xc67178f2,
];

/// Incremental pure-std SHA-256 hasher.
#[derive(Clone)]
pub struct Sha256 {
    state: [u32; 8],
    buffer: [u8; 64],
    buffer_len: usize,
    total_bits: u64,
}

impl Default for Sha256 {
    fn default() -> Self {
        Self::new()
    }
}

impl Sha256 {
    /// Creates a new SHA-256 hasher.
    pub const fn new() -> Self {
        Self {
            state: SHA256_INIT,
            buffer: [0u8; 64],
            buffer_len: 0,
            total_bits: 0,
        }
    }

    /// Feeds bytes into the hasher.
    pub fn update(&mut self, mut data: &[u8]) {
        self.total_bits = self.total_bits.wrapping_add((data.len() as u64) * 8);

        if self.buffer_len > 0 {
            let take = (64 - self.buffer_len).min(data.len());
            self.buffer[self.buffer_len..self.buffer_len + take].copy_from_slice(&data[..take]);
            self.buffer_len += take;
            data = &data[take..];

            if self.buffer_len == 64 {
                let block = self.buffer;
                self.compress(&block);
                self.buffer_len = 0;
            }
        }

        while data.len() >= 64 {
            let mut block = [0u8; 64];
            block.copy_from_slice(&data[..64]);
            self.compress(&block);
            data = &data[64..];
        }

        if !data.is_empty() {
            self.buffer[..data.len()].copy_from_slice(data);
            self.buffer_len = data.len();
        }
    }

    /// Finalizes the hash and returns the 32-byte digest.
    pub fn finalize(mut self) -> [u8; 32] {
        self.buffer[self.buffer_len] = 0x80;
        self.buffer_len += 1;

        if self.buffer_len > 56 {
            for b in &mut self.buffer[self.buffer_len..64] {
                *b = 0;
            }
            let block = self.buffer;
            self.compress(&block);
            self.buffer_len = 0;
        }

        for b in &mut self.buffer[self.buffer_len..56] {
            *b = 0;
        }
        self.buffer[56..64].copy_from_slice(&self.total_bits.to_be_bytes());
        let block = self.buffer;
        self.compress(&block);

        let mut out = [0u8; 32];
        for (i, word) in self.state.iter().enumerate() {
            out[i * 4..i * 4 + 4].copy_from_slice(&word.to_be_bytes());
        }
        out
    }

    fn compress(&mut self, block: &[u8; 64]) {
        let mut w = [0u32; 64];
        for i in 0..16 {
            let j = i * 4;
            w[i] = u32::from_be_bytes([block[j], block[j + 1], block[j + 2], block[j + 3]]);
        }
        for i in 16..64 {
            let s0 = w[i - 15].rotate_right(7) ^ w[i - 15].rotate_right(18) ^ (w[i - 15] >> 3);
            let s1 = w[i - 2].rotate_right(17) ^ w[i - 2].rotate_right(19) ^ (w[i - 2] >> 10);
            w[i] = w[i - 16]
                .wrapping_add(s0)
                .wrapping_add(w[i - 7])
                .wrapping_add(s1);
        }

        let [mut a, mut b, mut c, mut d, mut e, mut f, mut g, mut h] = self.state;

        for i in 0..64 {
            let s1 = e.rotate_right(6) ^ e.rotate_right(11) ^ e.rotate_right(25);
            let ch = (e & f) ^ ((!e) & g);
            let temp1 = h
                .wrapping_add(s1)
                .wrapping_add(ch)
                .wrapping_add(SHA256_K[i])
                .wrapping_add(w[i]);
            let s0 = a.rotate_right(2) ^ a.rotate_right(13) ^ a.rotate_right(22);
            let maj = (a & b) ^ (a & c) ^ (b & c);
            let temp2 = s0.wrapping_add(maj);

            h = g;
            g = f;
            f = e;
            e = d.wrapping_add(temp1);
            d = c;
            c = b;
            b = a;
            a = temp1.wrapping_add(temp2);
        }

        self.state[0] = self.state[0].wrapping_add(a);
        self.state[1] = self.state[1].wrapping_add(b);
        self.state[2] = self.state[2].wrapping_add(c);
        self.state[3] = self.state[3].wrapping_add(d);
        self.state[4] = self.state[4].wrapping_add(e);
        self.state[5] = self.state[5].wrapping_add(f);
        self.state[6] = self.state[6].wrapping_add(g);
        self.state[7] = self.state[7].wrapping_add(h);
    }
}

/// Computes the raw 32-byte SHA-256 digest of `data`.
pub fn sha256_digest(data: &[u8]) -> [u8; 32] {
    let mut hasher = Sha256::new();
    hasher.update(data);
    hasher.finalize()
}

/// Computes the 64-character lowercase hexadecimal SHA-256 digest of `data`.
pub fn sha256_hex(data: &[u8]) -> String {
    bytes_to_lower_hex(&sha256_digest(data))
}

/// Computes `(size_bytes, sha256_hex)` from a `Read` stream without echoing paths.
pub fn sha256_reader<R: Read>(reader: &mut R) -> Result<(u64, String), PackagingError> {
    let mut hasher = Sha256::new();
    let mut buf = [0u8; 8192];
    let mut total: u64 = 0;
    loop {
        let n = reader.read(&mut buf)?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
        total = total.saturating_add(n as u64);
    }
    Ok((total, bytes_to_lower_hex(&hasher.finalize())))
}

fn bytes_to_lower_hex(bytes: &[u8; 32]) -> String {
    const HEX: &[u8; 16] = b"0123456789abcdef";
    let mut out = String::with_capacity(64);
    for &b in bytes {
        out.push(HEX[(b >> 4) as usize] as char);
        out.push(HEX[(b & 0x0f) as usize] as char);
    }
    out
}

fn is_valid_sha256_hex(s: &str) -> bool {
    s.len() == 64
        && s.bytes()
            .all(|b| matches!(b, b'0'..=b'9' | b'a'..=b'f'))
}

// ---------------------------------------------------------------------------
// Strict POSIX relative path & allowlist validation
// ---------------------------------------------------------------------------

const FORBIDDEN_SEGMENTS_LOWER: &[&str] = &[
    "__pycache__",
    ".git",
    ".hg",
    ".svn",
    ".venv",
    "venv",
    "node_modules",
    ".pytest_cache",
    ".mypy_cache",
    ".ruff_cache",
    ".ds_store",
    "thumbs.db",
];

const FORBIDDEN_EXTENSIONS_LOWER: &[&str] = &[
    ".gguf",
    ".safetensors",
    ".env",
    ".pem",
    ".key",
    ".pyc",
    ".pyo",
    ".exe",
    ".dll",
    ".so",
    ".dylib",
];

fn has_forbidden_extension_or_env(filename_lower: &str) -> bool {
    if filename_lower == ".env" || filename_lower.starts_with(".env.") {
        return true;
    }
    FORBIDDEN_EXTENSIONS_LOWER
        .iter()
        .any(|ext| filename_lower.ends_with(ext))
}

fn is_forbidden_test_artifact(filename_lower: &str) -> bool {
    (filename_lower.starts_with("test_") && filename_lower.ends_with(".py"))
        || filename_lower.ends_with("_test.py")
}

/// Validates that `path` is a strict POSIX relative path with no traversal,
/// backslashes, drive letters, forbidden extensions, cache directories, or test files.
pub fn validate_posix_rel_path(path: &str) -> Result<(), PackagingError> {
    if path.is_empty() {
        return Err(PackagingError::new(
            ErrorCode::EmptyPath,
            "bundle path must not be empty",
        ));
    }

    if path.chars().any(|c| c == '\0' || c.is_control()) {
        return Err(PackagingError::new(
            ErrorCode::InvalidControlChar,
            "bundle path contains NUL or control characters",
        ));
    }

    if path.contains('\\') {
        return Err(PackagingError::new(
            ErrorCode::BackslashNotAllowed,
            "bundle path must use POSIX forward slashes, not backslashes",
        ));
    }

    if path.starts_with('/') || path.ends_with('/') {
        return Err(PackagingError::new(
            ErrorCode::AbsoluteOrTrailingSlash,
            "bundle path must be relative with no leading or trailing slash",
        ));
    }

    let bytes = path.as_bytes();
    if (bytes.len() >= 2 && bytes[0].is_ascii_alphabetic() && bytes[1] == b':')
        || path.contains(':')
    {
        return Err(PackagingError::new(
            ErrorCode::DriveLetterNotAllowed,
            "bundle path must not contain drive letters or colons",
        ));
    }

    let segments: Vec<&str> = path.split('/').collect();
    for (idx, seg) in segments.iter().enumerate() {
        if seg.is_empty() {
            return Err(PackagingError::new(
                ErrorCode::EmptyPathSegment,
                "bundle path must not contain empty segments",
            ));
        }
        if *seg == "." || *seg == ".." {
            return Err(PackagingError::new(
                ErrorCode::PathTraversal,
                "bundle path must not contain dot or parent traversal segments",
            ));
        }

        let seg_lower = seg.to_ascii_lowercase();
        if FORBIDDEN_SEGMENTS_LOWER.contains(&seg_lower.as_str()) {
            return Err(PackagingError::new(
                ErrorCode::ForbiddenCacheOrHidden,
                "bundle path contains a forbidden cache or VCS segment",
            ));
        }

        if idx == segments.len() - 1 {
            if seg_lower == INVENTORY_FILENAME.to_ascii_lowercase() {
                return Err(PackagingError::new(
                    ErrorCode::ForbiddenInventoryPath,
                    "inventory manifest filename cannot be listed as a payload file",
                ));
            }
            if has_forbidden_extension_or_env(&seg_lower) {
                return Err(PackagingError::new(
                    ErrorCode::ForbiddenExtension,
                    "bundle path uses a forbidden file extension or environment file",
                ));
            }
            if is_forbidden_test_artifact(&seg_lower) {
                return Err(PackagingError::new(
                    ErrorCode::ForbiddenTestArtifact,
                    "bundle path must not include test artifacts",
                ));
            }
        }
    }

    Ok(())
}

/// Validates an allowlist of POSIX relative paths, rejecting invalid or duplicate entries.
pub fn validate_allowlist(allowlist: &[&str]) -> Result<BTreeSet<String>, PackagingError> {
    let mut validated = BTreeSet::new();
    for &entry in allowlist {
        validate_posix_rel_path(entry)?;
        if !validated.insert(entry.to_string()) {
            return Err(PackagingError::new(
                ErrorCode::DuplicatePath,
                "allowlist contains duplicate path entries",
            ));
        }
    }
    Ok(validated)
}

fn check_allowlisted(path: &str, allowset: &BTreeSet<String>) -> Result<(), PackagingError> {
    validate_posix_rel_path(path)?;
    if !allowset.contains(path) {
        return Err(PackagingError::new(
            ErrorCode::PathNotAllowlisted,
            "bundle path is not present in the runtime allowlist",
        ));
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// Unsigned inventory model & deterministic serializer / parser
// ---------------------------------------------------------------------------

/// A single allowlisted file entry inside an unsigned bundle inventory.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct InventoryEntry {
    pub path: String,
    pub size_bytes: u64,
    pub sha256: String,
}

/// Deterministic unsigned bundle inventory.
///
/// `is_signed` and `trust` are always `false` for unsigned inventories.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct UnsignedInventory {
    pub schema_version: u32,
    pub format: String,
    pub is_signed: bool,
    pub trust: bool,
    pub files: Vec<InventoryEntry>,
}

/// Verification outcome separating byte integrity from signature/trust status.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct VerificationReport {
    pub integrity_verified: bool,
    pub is_signed: bool,
    pub trust: bool,
    pub verified_file_count: usize,
}

/// Builds a deterministic [`UnsignedInventory`] from in-memory `(path, bytes)` entries.
///
/// Every entry must pass strict POSIX validation, forbidden-extension/cache checks,
/// allowlist membership, and uniqueness. Entries are sorted deterministically by `path`.
pub fn build_unsigned_inventory(
    entries: &[(&str, &[u8])],
    allowlist: &[&str],
) -> Result<UnsignedInventory, PackagingError> {
    let allowset = validate_allowlist(allowlist)?;
    let mut by_path: BTreeMap<String, InventoryEntry> = BTreeMap::new();

    for &(rel_path, bytes) in entries {
        check_allowlisted(rel_path, &allowset)?;
        if by_path.contains_key(rel_path) {
            return Err(PackagingError::new(
                ErrorCode::DuplicatePath,
                "duplicate bundle path in inventory input",
            ));
        }
        by_path.insert(
            rel_path.to_string(),
            InventoryEntry {
                path: rel_path.to_string(),
                size_bytes: bytes.len() as u64,
                sha256: sha256_hex(bytes),
            },
        );
    }

    Ok(UnsignedInventory {
        schema_version: INVENTORY_SCHEMA_VERSION,
        format: INVENTORY_FORMAT.to_string(),
        is_signed: false,
        trust: false,
        files: by_path.into_values().collect(),
    })
}

/// Builds a deterministic [`UnsignedInventory`] by reading allowlisted files under `root`.
///
/// Rejects symlinks, non-regular files, unallowlisted files, and forbidden artifacts.
pub fn build_unsigned_inventory_from_dir(
    root: &Path,
    allowlist: &[&str],
) -> Result<UnsignedInventory, PackagingError> {
    let allowset = validate_allowlist(allowlist)?;
    let disk_files = collect_dir_files_checked(root)?;
    let mut entries = Vec::with_capacity(disk_files.len());

    for (rel_path, full_path) in disk_files {
        check_allowlisted(&rel_path, &allowset)?;
        let mut file = File::open(&full_path)?;
        let (size_bytes, sha256) = sha256_reader(&mut file)?;
        entries.push(InventoryEntry {
            path: rel_path,
            size_bytes,
            sha256,
        });
    }

    entries.sort_by(|a, b| a.path.cmp(&b.path));
    Ok(UnsignedInventory {
        schema_version: INVENTORY_SCHEMA_VERSION,
        format: INVENTORY_FORMAT.to_string(),
        is_signed: false,
        trust: false,
        files: entries,
    })
}

/// Serializes an [`UnsignedInventory`] into deterministic, canonical JSON.
pub fn serialize_inventory_json(inventory: &UnsignedInventory) -> Result<String, PackagingError> {
    validate_inventory_metadata(inventory)?;
    let mut seen = BTreeSet::new();
    let mut sorted_files = inventory.files.clone();
    for entry in &sorted_files {
        validate_posix_rel_path(&entry.path)?;
        if !is_valid_sha256_hex(&entry.sha256) {
            return Err(PackagingError::new(
                ErrorCode::InvalidInventorySchema,
                "inventory entry contains an invalid SHA-256 hex digest",
            ));
        }
        if !seen.insert(entry.path.clone()) {
            return Err(PackagingError::new(
                ErrorCode::DuplicatePath,
                "inventory contains duplicate path entries",
            ));
        }
    }
    sorted_files.sort_by(|a, b| a.path.cmp(&b.path));

    let mut out = String::new();
    out.push_str("{\n");
    out.push_str(&format!("  \"schema_version\": {},\n", inventory.schema_version));
    out.push_str("  \"format\": ");
    push_json_string(&mut out, &inventory.format);
    out.push_str(",\n");
    out.push_str("  \"is_signed\": false,\n");
    out.push_str("  \"trust\": false,\n");
    out.push_str("  \"files\": [");

    if !sorted_files.is_empty() {
        out.push('\n');
        for (idx, entry) in sorted_files.iter().enumerate() {
            out.push_str("    {\n");
            out.push_str("      \"path\": ");
            push_json_string(&mut out, &entry.path);
            out.push_str(",\n");
            out.push_str(&format!("      \"size_bytes\": {},\n", entry.size_bytes));
            out.push_str("      \"sha256\": ");
            push_json_string(&mut out, &entry.sha256);
            out.push('\n');
            out.push_str("    }");
            if idx + 1 < sorted_files.len() {
                out.push(',');
            }
            out.push('\n');
        }
        out.push_str("  ]");
    } else {
        out.push(']');
    }
    out.push_str("\n}\n");
    Ok(out)
}

fn push_json_string(out: &mut String, s: &str) {
    out.push('"');
    for ch in s.chars() {
        match ch {
            '"' => out.push_str("\\\""),
            '\\' => out.push_str("\\\\"),
            '\n' => out.push_str("\\n"),
            '\r' => out.push_str("\\r"),
            '\t' => out.push_str("\\t"),
            c if c.is_control() => {
                out.push_str(&format!("\\u{:04x}", c as u32));
            }
            c => out.push(c),
        }
    }
    out.push('"');
}

fn validate_inventory_metadata(inventory: &UnsignedInventory) -> Result<(), PackagingError> {
    if inventory.is_signed || inventory.trust {
        return Err(PackagingError::new(
            ErrorCode::UnsupportedSignedInventory,
            "unsigned packaging verifier rejects claimed signed or trusted inventories",
        ));
    }
    if inventory.schema_version != INVENTORY_SCHEMA_VERSION || inventory.format != INVENTORY_FORMAT
    {
        return Err(PackagingError::new(
            ErrorCode::InvalidInventorySchema,
            "inventory schema version or format identifier is invalid",
        ));
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// Pure-std strict JSON parser for UnsignedInventory
// ---------------------------------------------------------------------------

struct JsonParser<'a> {
    bytes: &'a [u8],
    pos: usize,
}

impl<'a> JsonParser<'a> {
    fn new(input: &'a str) -> Self {
        Self {
            bytes: input.as_bytes(),
            pos: 0,
        }
    }

    fn err(&self) -> PackagingError {
        PackagingError::new(
            ErrorCode::MalformedInventoryJson,
            "inventory JSON is malformed or has unexpected field types",
        )
    }

    fn skip_ws(&mut self) {
        while self.pos < self.bytes.len() && self.bytes[self.pos].is_ascii_whitespace() {
            self.pos += 1;
        }
    }

    fn peek(&mut self) -> Option<u8> {
        self.skip_ws();
        self.bytes.get(self.pos).copied()
    }

    fn expect_byte(&mut self, expected: u8) -> Result<(), PackagingError> {
        self.skip_ws();
        if self.bytes.get(self.pos) == Some(&expected) {
            self.pos += 1;
            Ok(())
        } else {
            Err(self.err())
        }
    }

    fn parse_string(&mut self) -> Result<String, PackagingError> {
        self.expect_byte(b'"')?;
        let mut out = String::new();
        while self.pos < self.bytes.len() {
            let b = self.bytes[self.pos];
            self.pos += 1;
            if b == b'"' {
                return Ok(out);
            }
            if b == b'\\' {
                if self.pos >= self.bytes.len() {
                    return Err(self.err());
                }
                let esc = self.bytes[self.pos];
                self.pos += 1;
                match esc {
                    b'"' => out.push('"'),
                    b'\\' => out.push('\\'),
                    b'/' => out.push('/'),
                    b'n' => out.push('\n'),
                    b'r' => out.push('\r'),
                    b't' => out.push('\t'),
                    b'u' => {
                        if self.pos + 4 > self.bytes.len() {
                            return Err(self.err());
                        }
                        let hex = std::str::from_utf8(&self.bytes[self.pos..self.pos + 4])
                            .map_err(|_| self.err())?;
                        let code = u32::from_str_radix(hex, 16).map_err(|_| self.err())?;
                        let ch = char::from_u32(code).ok_or_else(|| self.err())?;
                        out.push(ch);
                        self.pos += 4;
                    }
                    _ => return Err(self.err()),
                }
            } else if b < 0x20 {
                return Err(self.err());
            } else if b < 0x80 {
                out.push(b as char);
            } else {
                // Multi-byte UTF-8 sequence starting at self.pos - 1.
                let start = self.pos - 1;
                let rest = std::str::from_utf8(&self.bytes[start..]).map_err(|_| self.err())?;
                let ch = rest.chars().next().ok_or_else(|| self.err())?;
                out.push(ch);
                self.pos = start + ch.len_utf8();
            }
        }
        Err(self.err())
    }

    fn parse_u64(&mut self) -> Result<u64, PackagingError> {
        self.skip_ws();
        let start = self.pos;
        while self.pos < self.bytes.len() && self.bytes[self.pos].is_ascii_digit() {
            self.pos += 1;
        }
        if self.pos == start {
            return Err(self.err());
        }
        let s = std::str::from_utf8(&self.bytes[start..self.pos]).map_err(|_| self.err())?;
        s.parse::<u64>().map_err(|_| self.err())
    }

    fn parse_bool(&mut self) -> Result<bool, PackagingError> {
        self.skip_ws();
        if self.bytes[self.pos..].starts_with(b"true") {
            self.pos += 4;
            Ok(true)
        } else if self.bytes[self.pos..].starts_with(b"false") {
            self.pos += 5;
            Ok(false)
        } else {
            Err(self.err())
        }
    }

    fn parse_entry(&mut self) -> Result<InventoryEntry, PackagingError> {
        self.expect_byte(b'{')?;
        let mut path: Option<String> = None;
        let mut size_bytes: Option<u64> = None;
        let mut sha256: Option<String> = None;

        if self.peek() == Some(b'}') {
            return Err(self.err());
        }

        loop {
            let key = self.parse_string()?;
            self.expect_byte(b':')?;
            match key.as_str() {
                "path" => {
                    if path.is_some() {
                        return Err(self.err());
                    }
                    path = Some(self.parse_string()?);
                }
                "size_bytes" => {
                    if size_bytes.is_some() {
                        return Err(self.err());
                    }
                    size_bytes = Some(self.parse_u64()?);
                }
                "sha256" => {
                    if sha256.is_some() {
                        return Err(self.err());
                    }
                    sha256 = Some(self.parse_string()?);
                }
                _ => return Err(self.err()),
            }

            match self.peek() {
                Some(b',') => {
                    self.pos += 1;
                }
                Some(b'}') => {
                    self.pos += 1;
                    break;
                }
                _ => return Err(self.err()),
            }
        }

        Ok(InventoryEntry {
            path: path.ok_or_else(|| self.err())?,
            size_bytes: size_bytes.ok_or_else(|| self.err())?,
            sha256: sha256.ok_or_else(|| self.err())?,
        })
    }

    fn parse_inventory(&mut self) -> Result<UnsignedInventory, PackagingError> {
        self.expect_byte(b'{')?;
        let mut schema_version: Option<u32> = None;
        let mut format: Option<String> = None;
        let mut is_signed: Option<bool> = None;
        let mut trust: Option<bool> = None;
        let mut files: Option<Vec<InventoryEntry>> = None;

        if self.peek() == Some(b'}') {
            return Err(self.err());
        }

        loop {
            let key = self.parse_string()?;
            self.expect_byte(b':')?;
            match key.as_str() {
                "schema_version" => {
                    if schema_version.is_some() {
                        return Err(self.err());
                    }
                    let v = self.parse_u64()?;
                    schema_version = Some(u32::try_from(v).map_err(|_| self.err())?);
                }
                "format" => {
                    if format.is_some() {
                        return Err(self.err());
                    }
                    format = Some(self.parse_string()?);
                }
                "is_signed" => {
                    if is_signed.is_some() {
                        return Err(self.err());
                    }
                    is_signed = Some(self.parse_bool()?);
                }
                "trust" => {
                    if trust.is_some() {
                        return Err(self.err());
                    }
                    trust = Some(self.parse_bool()?);
                }
                "files" => {
                    if files.is_some() {
                        return Err(self.err());
                    }
                    self.expect_byte(b'[')?;
                    let mut list = Vec::new();
                    if self.peek() != Some(b']') {
                        loop {
                            list.push(self.parse_entry()?);
                            match self.peek() {
                                Some(b',') => self.pos += 1,
                                Some(b']') => {
                                    self.pos += 1;
                                    break;
                                }
                                _ => return Err(self.err()),
                            }
                        }
                    } else {
                        self.pos += 1;
                    }
                    files = Some(list);
                }
                _ => return Err(self.err()),
            }

            match self.peek() {
                Some(b',') => self.pos += 1,
                Some(b'}') => {
                    self.pos += 1;
                    break;
                }
                _ => return Err(self.err()),
            }
        }

        if self.peek().is_some() {
            return Err(self.err());
        }

        let inv = UnsignedInventory {
            schema_version: schema_version.ok_or_else(|| self.err())?,
            format: format.ok_or_else(|| self.err())?,
            is_signed: is_signed.ok_or_else(|| self.err())?,
            trust: trust.ok_or_else(|| self.err())?,
            files: files.ok_or_else(|| self.err())?,
        };
        validate_inventory_metadata(&inv)?;
        Ok(inv)
    }
}

/// Parses a serialized unsigned inventory JSON string and validates its metadata.
pub fn parse_inventory_json(input: &str) -> Result<UnsignedInventory, PackagingError> {
    let mut parser = JsonParser::new(input);
    parser.parse_inventory()
}

// ---------------------------------------------------------------------------
// Integrity verification (in-memory and filesystem)
// ---------------------------------------------------------------------------

/// Verifies an [`UnsignedInventory`] against in-memory `(path, bytes)` files and `allowlist`.
///
/// Always returns `is_signed = false` and `trust = false` even when `integrity_verified = true`.
pub fn verify_inventory_bytes(
    inventory: &UnsignedInventory,
    actual_files: &[(&str, &[u8])],
    allowlist: &[&str],
) -> Result<VerificationReport, PackagingError> {
    validate_inventory_metadata(inventory)?;
    let allowset = validate_allowlist(allowlist)?;

    let mut expected_map: BTreeMap<&str, &InventoryEntry> = BTreeMap::new();
    for entry in &inventory.files {
        check_allowlisted(&entry.path, &allowset)?;
        if !is_valid_sha256_hex(&entry.sha256) {
            return Err(PackagingError::new(
                ErrorCode::InvalidInventorySchema,
                "inventory entry contains an invalid SHA-256 hex digest",
            ));
        }
        if expected_map.insert(entry.path.as_str(), entry).is_some() {
            return Err(PackagingError::new(
                ErrorCode::DuplicatePath,
                "inventory contains duplicate path entries",
            ));
        }
    }

    let mut actual_map: BTreeMap<&str, &[u8]> = BTreeMap::new();
    for &(rel_path, bytes) in actual_files {
        check_allowlisted(rel_path, &allowset)?;
        if actual_map.insert(rel_path, bytes).is_some() {
            return Err(PackagingError::new(
                ErrorCode::DuplicatePath,
                "bundle input contains duplicate path entries",
            ));
        }
    }

    for (path, entry) in &expected_map {
        let Some(bytes) = actual_map.get(path) else {
            return Err(PackagingError::new(
                ErrorCode::MissingEntry,
                "expected allowlisted bundle file is missing",
            ));
        };
        if (bytes.len() as u64) != entry.size_bytes {
            return Err(PackagingError::new(
                ErrorCode::SizeMismatch,
                "bundle file size does not match inventory",
            ));
        }
        if sha256_hex(bytes) != entry.sha256 {
            return Err(PackagingError::new(
                ErrorCode::DigestMismatch,
                "bundle file SHA-256 digest does not match inventory",
            ));
        }
    }

    for path in actual_map.keys() {
        if !expected_map.contains_key(path) {
            return Err(PackagingError::new(
                ErrorCode::ExtraEntry,
                "unexpected extra file present in bundle",
            ));
        }
    }

    Ok(VerificationReport {
        integrity_verified: true,
        is_signed: false,
        trust: false,
        verified_file_count: expected_map.len(),
    })
}

/// Verifies an [`UnsignedInventory`] against an on-disk directory `root` and `allowlist`.
///
/// Rejects symlinks (on `root` or any nested component), non-regular files, missing
/// entries, extra entries, forbidden files/caches, size mismatches, and SHA-256 mismatches.
pub fn verify_inventory_dir(
    inventory: &UnsignedInventory,
    root: &Path,
    allowlist: &[&str],
) -> Result<VerificationReport, PackagingError> {
    validate_inventory_metadata(inventory)?;
    let allowset = validate_allowlist(allowlist)?;

    let mut expected_map: BTreeMap<&str, &InventoryEntry> = BTreeMap::new();
    for entry in &inventory.files {
        check_allowlisted(&entry.path, &allowset)?;
        if !is_valid_sha256_hex(&entry.sha256) {
            return Err(PackagingError::new(
                ErrorCode::InvalidInventorySchema,
                "inventory entry contains an invalid SHA-256 hex digest",
            ));
        }
        if expected_map.insert(entry.path.as_str(), entry).is_some() {
            return Err(PackagingError::new(
                ErrorCode::DuplicatePath,
                "inventory contains duplicate path entries",
            ));
        }
    }

    let disk_files = collect_dir_files_checked(root)?;
    let mut disk_map: BTreeMap<String, PathBuf> = BTreeMap::new();
    for (rel_path, full_path) in disk_files {
        check_allowlisted(&rel_path, &allowset)?;
        disk_map.insert(rel_path, full_path);
    }

    for (path, entry) in &expected_map {
        let Some(full_path) = disk_map.get(*path) else {
            return Err(PackagingError::new(
                ErrorCode::MissingEntry,
                "expected allowlisted bundle file is missing on disk",
            ));
        };
        let mut file = File::open(full_path)?;
        let (actual_size, actual_sha256) = sha256_reader(&mut file)?;
        if actual_size != entry.size_bytes {
            return Err(PackagingError::new(
                ErrorCode::SizeMismatch,
                "bundle file size on disk does not match inventory",
            ));
        }
        if actual_sha256 != entry.sha256 {
            return Err(PackagingError::new(
                ErrorCode::DigestMismatch,
                "bundle file SHA-256 digest on disk does not match inventory",
            ));
        }
    }

    for path in disk_map.keys() {
        if !expected_map.contains_key(path.as_str()) {
            return Err(PackagingError::new(
                ErrorCode::ExtraEntry,
                "unexpected extra file present on disk",
            ));
        }
    }

    Ok(VerificationReport {
        integrity_verified: true,
        is_signed: false,
        trust: false,
        verified_file_count: expected_map.len(),
    })
}

fn collect_dir_files_checked(root: &Path) -> Result<Vec<(String, PathBuf)>, PackagingError> {
    let root_meta = fs::symlink_metadata(root)?;
    if root_meta.file_type().is_symlink() {
        return Err(PackagingError::new(
            ErrorCode::SymlinkNotAllowed,
            "bundle root must not be a symbolic link",
        ));
    }
    if !root_meta.file_type().is_dir() {
        return Err(PackagingError::new(
            ErrorCode::InvalidFileType,
            "bundle root must be a directory",
        ));
    }

    let mut out = Vec::new();
    collect_dir_recursive(root, "", &mut out)?;
    Ok(out)
}

fn collect_dir_recursive(
    dir: &Path,
    prefix: &str,
    out: &mut Vec<(String, PathBuf)>,
) -> Result<(), PackagingError> {
    let entries = fs::read_dir(dir)?;
    for entry_res in entries {
        let entry = entry_res?;
        let name_os = entry.file_name();
        let name = name_os.to_str().ok_or_else(|| {
            PackagingError::new(
                ErrorCode::InvalidControlChar,
                "bundle contains non-UTF-8 filename",
            )
        })?;

        let rel = if prefix.is_empty() {
            name.to_string()
        } else {
            format!("{prefix}/{name}")
        };

        let meta = fs::symlink_metadata(entry.path())?;
        let ft = meta.file_type();
        if ft.is_symlink() {
            return Err(PackagingError::new(
                ErrorCode::SymlinkNotAllowed,
                "symbolic links are not permitted in bundle",
            ));
        }

        if ft.is_dir() {
            let name_lower = name.to_ascii_lowercase();
            if FORBIDDEN_SEGMENTS_LOWER.contains(&name_lower.as_str()) {
                return Err(PackagingError::new(
                    ErrorCode::ForbiddenCacheOrHidden,
                    "bundle directory contains a forbidden cache or VCS folder",
                ));
            }
            collect_dir_recursive(&entry.path(), &rel, out)?;
        } else if ft.is_file() {
            if prefix.is_empty() && name.eq_ignore_ascii_case(INVENTORY_FILENAME) {
                continue;
            }
            validate_posix_rel_path(&rel)?;
            out.push((rel, entry.path()));
        } else {
            return Err(PackagingError::new(
                ErrorCode::InvalidFileType,
                "bundle contains a non-regular file entry",
            ));
        }
    }
    Ok(())
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::{SystemTime, UNIX_EPOCH};

    const CREW_ALLOWLIST: &[&str] = &[
        "apps/crew_workspace/index.html",
        "apps/crew_workspace/workbench.js",
        "apps/crew_workspace/workbench.css",
    ];

    fn make_temp_dir(label: &str) -> PathBuf {
        let nanos = SystemTime::now()
            .duration_since(UNIX_EPOCH)
            .expect("system clock")
            .as_nanos();
        let dir = std::env::temp_dir().join(format!(
            "pw_packaging_{}_{}_{}",
            label,
            std::process::id(),
            nanos
        ));
        fs::create_dir_all(&dir).expect("create temp dir");
        dir
    }

    fn assert_path_free_error(err: &PackagingError, forbidden_fragments: &[&str]) {
        let msg = err.message();
        let disp = err.to_string();
        assert_eq!(msg, disp);
        for frag in forbidden_fragments {
            assert!(
                !msg.contains(frag),
                "error message leaked forbidden fragment: {msg}"
            );
        }
    }

    #[test]
    fn sha256_matches_nist_vectors() {
        assert_eq!(
            sha256_hex(b""),
            "e3b0c44298fc1c149afbf4c8996fb92427ae41e4649b934ca495991b7852b855"
        );
        assert_eq!(
            sha256_hex(b"abc"),
            "ba7816bf8f01cfea414140de5dae2223b00361a396177a9cb410ff61f20015ad"
        );
        assert_eq!(
            sha256_hex(b"abcdbcdecdefdefgefghfghighijhijkijkljklmklmnlmnomnopnopq"),
            "248d6a61d20638b8e5c026930c3e6039a33ce45964ff2167f6ecedd419db06c1"
        );
    }

    #[test]
    fn intact_allowlisted_manifest_verifies_unsigned_not_trusted() {
        let files: &[(&str, &[u8])] = &[
            ("apps/crew_workspace/workbench.js", b"console.log('ok');"),
            ("apps/crew_workspace/index.html", b"<!doctype html>"),
            ("apps/crew_workspace/workbench.css", b"body { margin: 0; }"),
        ];

        let inv = build_unsigned_inventory(files, CREW_ALLOWLIST).expect("build inventory");
        assert!(!inv.is_signed);
        assert!(!inv.trust);
        assert_eq!(inv.schema_version, INVENTORY_SCHEMA_VERSION);
        assert_eq!(inv.format, INVENTORY_FORMAT);
        // Sorted deterministically by path regardless of input order.
        assert_eq!(
            inv.files.iter().map(|e| e.path.as_str()).collect::<Vec<_>>(),
            vec![
                "apps/crew_workspace/index.html",
                "apps/crew_workspace/workbench.css",
                "apps/crew_workspace/workbench.js",
            ]
        );

        let json_a = serialize_inventory_json(&inv).expect("serialize");
        let parsed = parse_inventory_json(&json_a).expect("parse");
        let json_b = serialize_inventory_json(&parsed).expect("re-serialize");
        assert_eq!(json_a, json_b, "serialization must be deterministic");

        let report = verify_inventory_bytes(&parsed, files, CREW_ALLOWLIST).expect("verify");
        assert!(report.integrity_verified);
        assert!(!report.is_signed);
        assert!(!report.trust);
        assert_eq!(report.verified_file_count, 3);
    }

    #[test]
    fn rejects_path_traversal_backslashes_and_drive_letters() {
        let bad_cases = [
            ("../secret.js", ErrorCode::PathTraversal, "secret.js"),
            ("apps/../secret.js", ErrorCode::PathTraversal, "secret.js"),
            ("./apps/index.html", ErrorCode::PathTraversal, "index.html"),
            ("apps\\crew\\index.html", ErrorCode::BackslashNotAllowed, "crew"),
            ("C:apps/index.html", ErrorCode::DriveLetterNotAllowed, "C:"),
            ("C:/apps/index.html", ErrorCode::DriveLetterNotAllowed, "C:/"),
            ("/apps/index.html", ErrorCode::AbsoluteOrTrailingSlash, "/apps"),
            ("apps/index.html/", ErrorCode::AbsoluteOrTrailingSlash, "index.html"),
            ("apps//index.html", ErrorCode::EmptyPathSegment, "apps//"),
            ("", ErrorCode::EmptyPath, ""),
        ];

        for (bad_path, expected_code, leak_probe) in bad_cases {
            let err = validate_posix_rel_path(bad_path).expect_err("must reject invalid path");
            assert_eq!(err.code(), expected_code);
            if !leak_probe.is_empty() {
                assert_path_free_error(&err, &[bad_path, leak_probe]);
            }
        }
    }

    #[test]
    fn rejects_forbidden_extensions_caches_and_tests() {
        let forbidden = [
            ("models/gemma.gguf", ErrorCode::ForbiddenExtension, "gemma.gguf"),
            ("models/weights.SAFETENSORS", ErrorCode::ForbiddenExtension, "weights"),
            (".env", ErrorCode::ForbiddenExtension, ".env"),
            ("config/.env.local", ErrorCode::ForbiddenExtension, ".env.local"),
            ("apps/__pycache__/mod.js", ErrorCode::ForbiddenCacheOrHidden, "__pycache__"),
            (".git/config", ErrorCode::ForbiddenCacheOrHidden, ".git"),
            ("apps/crew_workspace/test_workbench.py", ErrorCode::ForbiddenTestArtifact, "test_workbench"),
            ("INVENTORY.json", ErrorCode::ForbiddenInventoryPath, "INVENTORY.json"),
        ];

        for (bad_path, expected_code, leak_probe) in forbidden {
            let err = validate_posix_rel_path(bad_path).expect_err("must reject forbidden path");
            assert_eq!(err.code(), expected_code);
            assert_path_free_error(&err, &[bad_path, leak_probe]);
        }
    }

    #[test]
    fn rejects_duplicate_paths_in_allowlist_and_inputs() {
        let dup_allowlist = &[
            "apps/crew_workspace/index.html",
            "apps/crew_workspace/index.html",
        ];
        let err = validate_allowlist(dup_allowlist).expect_err("duplicate allowlist");
        assert_eq!(err.code(), ErrorCode::DuplicatePath);
        assert_path_free_error(&err, &["apps/crew_workspace/index.html", "index.html"]);

        let dup_files: &[(&str, &[u8])] = &[
            ("apps/crew_workspace/index.html", b"a"),
            ("apps/crew_workspace/index.html", b"b"),
        ];
        let err = build_unsigned_inventory(dup_files, CREW_ALLOWLIST).expect_err("duplicate input");
        assert_eq!(err.code(), ErrorCode::DuplicatePath);
        assert_path_free_error(&err, &["apps/crew_workspace/index.html", "index.html"]);
    }

    #[test]
    fn rejects_tampered_bytes_missing_and_extra_entries() {
        let intact: &[(&str, &[u8])] = &[
            ("apps/crew_workspace/index.html", b"<!doctype html>"),
            ("apps/crew_workspace/workbench.js", b"console.log(1);"),
        ];
        let inv = build_unsigned_inventory(intact, CREW_ALLOWLIST).expect("build");

        // Same length, tampered byte -> DigestMismatch
        let tampered_same_len: &[(&str, &[u8])] = &[
            ("apps/crew_workspace/index.html", b"<!doctype html>"),
            ("apps/crew_workspace/workbench.js", b"console.log(2);"),
        ];
        let err = verify_inventory_bytes(&inv, tampered_same_len, CREW_ALLOWLIST)
            .expect_err("tampered bytes must fail");
        assert_eq!(err.code(), ErrorCode::DigestMismatch);
        assert_path_free_error(&err, &["workbench.js", "apps/crew_workspace"]);

        // Different length -> SizeMismatch
        let tampered_len: &[(&str, &[u8])] = &[
            ("apps/crew_workspace/index.html", b"<!doctype html>"),
            ("apps/crew_workspace/workbench.js", b"console.log(12345);"),
        ];
        let err = verify_inventory_bytes(&inv, tampered_len, CREW_ALLOWLIST)
            .expect_err("size mismatch must fail");
        assert_eq!(err.code(), ErrorCode::SizeMismatch);
        assert_path_free_error(&err, &["workbench.js"]);

        // Missing entry -> MissingEntry
        let missing: &[(&str, &[u8])] = &[("apps/crew_workspace/index.html", b"<!doctype html>")];
        let err = verify_inventory_bytes(&inv, missing, CREW_ALLOWLIST)
            .expect_err("missing entry must fail");
        assert_eq!(err.code(), ErrorCode::MissingEntry);
        assert_path_free_error(&err, &["workbench.js"]);

        // Extra allowlisted entry not in inventory -> ExtraEntry
        let extra: &[(&str, &[u8])] = &[
            ("apps/crew_workspace/index.html", b"<!doctype html>"),
            ("apps/crew_workspace/workbench.js", b"console.log(1);"),
            ("apps/crew_workspace/workbench.css", b"body{}"),
        ];
        let err = verify_inventory_bytes(&inv, extra, CREW_ALLOWLIST)
            .expect_err("extra entry must fail");
        assert_eq!(err.code(), ErrorCode::ExtraEntry);
        assert_path_free_error(&err, &["workbench.css"]);
    }

    #[test]
    fn rejects_claimed_signed_or_trusted_unsigned_inventory() {
        let intact: &[(&str, &[u8])] = &[("apps/crew_workspace/index.html", b"<!doctype html>")];
        let mut inv = build_unsigned_inventory(intact, CREW_ALLOWLIST).expect("build");
        inv.trust = true;
        let err = verify_inventory_bytes(&inv, intact, CREW_ALLOWLIST)
            .expect_err("trust=true on unsigned inventory must be rejected");
        assert_eq!(err.code(), ErrorCode::UnsupportedSignedInventory);

        inv.trust = false;
        inv.is_signed = true;
        let err = serialize_inventory_json(&inv)
            .expect_err("is_signed=true on unsigned inventory must be rejected");
        assert_eq!(err.code(), ErrorCode::UnsupportedSignedInventory);
    }

    #[test]
    fn filesystem_roundtrip_and_non_echoing_io_error() {
        let dir = make_temp_dir("roundtrip");
        let sub = dir.join("apps").join("crew_workspace");
        fs::create_dir_all(&sub).expect("mkdir");
        fs::write(sub.join("index.html"), b"<!doctype html>").expect("write html");
        fs::write(sub.join("workbench.js"), b"console.log('ok');").expect("write js");
        fs::write(dir.join(INVENTORY_FILENAME), b"{}").expect("placeholder inventory");

        let inv = build_unsigned_inventory_from_dir(&dir, CREW_ALLOWLIST).expect("build from dir");
        let report = verify_inventory_dir(&inv, &dir, CREW_ALLOWLIST).expect("verify dir");
        assert!(report.integrity_verified);
        assert!(!report.is_signed);
        assert!(!report.trust);
        assert_eq!(report.verified_file_count, 2);

        fs::remove_dir_all(&dir).expect("cleanup");

        // Missing directory produces path-free IoFailure
        let missing_dir = dir.join("nonexistent_secret_dir");
        let err = verify_inventory_dir(&inv, &missing_dir, CREW_ALLOWLIST)
            .expect_err("missing dir must fail");
        assert_eq!(err.code(), ErrorCode::IoFailure);
        assert_path_free_error(
            &err,
            &[
                "nonexistent_secret_dir",
                "pw_packaging",
                &missing_dir.to_string_lossy(),
            ],
        );
    }
}
