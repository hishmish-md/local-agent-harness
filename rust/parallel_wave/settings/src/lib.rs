//! Deterministic offline settings, theme, tint, and mode state model for `pw_settings`.
//!
//! Mirrors the offline-only, zero-network, inert-fixture posture of
//! `apps/crew_workspace/tint.js`, `workbench_data.js`, and `workbench.js`.

use std::fmt;

/// Default display name when none is provided or after sanitization.
pub const DEFAULT_DISPLAY_NAME: &str = "hish";
/// Maximum display name length (matches `workbench.js` `sanitizeName`).
pub const MAX_DISPLAY_NAME_LEN: usize = 32;

/// Fixed OKLCH lightness for every accent color (matches `tint.js`).
pub const FIXED_LIGHTNESS: f64 = 0.62;
/// Target OKLCH chroma before sRGB gamut mapping (matches `tint.js`).
pub const TARGET_CHROMA: f64 = 0.19;
/// Chroma threshold below which custom picks map to neutral gray (matches `tint.js`).
pub const NEUTRAL_CHROMA: f64 = 0.02;
/// Default OKLCH hue in degrees (Violet).
pub const DEFAULT_HUE: u16 = 295;

/// Allowlisted accent tint presets from `apps/crew_workspace/tint.js`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum TintPreset {
    Violet,
    Cobalt,
    Mint,
    Slate,
    Sunset,
    Rose,
}

impl TintPreset {
    /// All allowlisted tint presets in UI display order.
    pub const ALL: [TintPreset; 6] = [
        TintPreset::Violet,
        TintPreset::Cobalt,
        TintPreset::Mint,
        TintPreset::Slate,
        TintPreset::Sunset,
        TintPreset::Rose,
    ];

    /// Canonical lowercase identifier.
    pub const fn id(self) -> &'static str {
        match self {
            TintPreset::Violet => "violet",
            TintPreset::Cobalt => "cobalt",
            TintPreset::Mint => "mint",
            TintPreset::Slate => "slate",
            TintPreset::Sunset => "sunset",
            TintPreset::Rose => "rose",
        }
    }

    /// Human-readable label.
    pub const fn label(self) -> &'static str {
        match self {
            TintPreset::Violet => "Violet",
            TintPreset::Cobalt => "Cobalt",
            TintPreset::Mint => "Mint",
            TintPreset::Slate => "Slate",
            TintPreset::Sunset => "Sunset",
            TintPreset::Rose => "Rose",
        }
    }

    /// OKLCH hue in degrees.
    pub const fn hue(self) -> u16 {
        match self {
            TintPreset::Violet => 295,
            TintPreset::Cobalt => 255,
            TintPreset::Mint => 165,
            TintPreset::Slate => 245,
            TintPreset::Sunset => 52,
            TintPreset::Rose => 10,
        }
    }

    /// Whether the preset uses neutral chroma (`NEUTRAL_CHROMA`).
    pub const fn is_neutral(self) -> bool {
        matches!(self, TintPreset::Slate)
    }

    /// Computes the deterministic gamut-mapped `#rrggbb` accent hex for this preset.
    pub fn accent_hex(self) -> String {
        let chroma = if self.is_neutral() {
            NEUTRAL_CHROMA
        } else {
            TARGET_CHROMA
        };
        accent_for_hue(f64::from(self.hue()), chroma)
    }

    /// Strictly parses an allowlisted preset ID (case-insensitive, trimmed).
    pub fn from_id(raw: &str) -> Result<Self, SettingsError> {
        reject_css_injection(raw)?;
        let normalized = raw.trim().to_ascii_lowercase();
        match normalized.as_str() {
            "violet" => Ok(TintPreset::Violet),
            "cobalt" => Ok(TintPreset::Cobalt),
            "mint" => Ok(TintPreset::Mint),
            "slate" => Ok(TintPreset::Slate),
            "sunset" => Ok(TintPreset::Sunset),
            "rose" => Ok(TintPreset::Rose),
            _ => Err(SettingsError::UnknownTintPreset(raw.to_string())),
        }
    }
}

/// Active tint selection: either an allowlisted preset, a validated custom hex, or a clamped hue.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum TintSelection {
    Preset(TintPreset),
    CustomHex(String),
    CustomHue(u16),
}

/// Allowlisted backdrop modes from `apps/crew_workspace/workbench.js`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum BackdropMode {
    Standard,
    Subtle,
    Minimal,
}

impl BackdropMode {
    pub const fn as_str(self) -> &'static str {
        match self {
            BackdropMode::Standard => "standard",
            BackdropMode::Subtle => "subtle",
            BackdropMode::Minimal => "minimal",
        }
    }

    /// Strictly parses an allowlisted backdrop mode (`"soft"` normalizes to `Standard`).
    pub fn parse(raw: &str) -> Result<Self, SettingsError> {
        reject_css_injection(raw)?;
        match raw.trim().to_ascii_lowercase().as_str() {
            "standard" | "soft" => Ok(BackdropMode::Standard),
            "subtle" => Ok(BackdropMode::Subtle),
            "minimal" => Ok(BackdropMode::Minimal),
            _ => Err(SettingsError::UnsafeMode(format!(
                "unsupported backdrop mode: {raw}"
            ))),
        }
    }
}

/// Allowlisted offline agent roles from `apps/crew_workspace/workbench_data.js`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum AgentRole {
    Coder,
    Chief,
    Researcher,
    Auditor,
}

impl AgentRole {
    pub const fn as_str(self) -> &'static str {
        match self {
            AgentRole::Coder => "Coder",
            AgentRole::Chief => "Chief",
            AgentRole::Researcher => "Researcher",
            AgentRole::Auditor => "Auditor",
        }
    }

    pub fn parse(raw: &str) -> Result<Self, SettingsError> {
        reject_css_injection(raw)?;
        match raw.trim().to_ascii_lowercase().as_str() {
            "coder" => Ok(AgentRole::Coder),
            "chief" => Ok(AgentRole::Chief),
            "researcher" => Ok(AgentRole::Researcher),
            "auditor" => Ok(AgentRole::Auditor),
            _ => Err(SettingsError::InvalidSettingValue {
                key: "default_agent",
                value: raw.to_string(),
            }),
        }
    }
}

/// Runtime execution mode. Only `OfflineFixture` is permitted in this build.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Hash)]
pub enum RuntimeMode {
    OfflineFixture,
}

impl RuntimeMode {
    pub const fn as_str(self) -> &'static str {
        "offline_fixture"
    }

    pub fn parse(raw: &str) -> Result<Self, SettingsError> {
        reject_css_injection(raw)?;
        match raw.trim().to_ascii_lowercase().as_str() {
            "offline" | "offline_fixture" | "offline-fixture" | "demo" => {
                Ok(RuntimeMode::OfflineFixture)
            }
            _ => Err(SettingsError::UnsafeMode(format!(
                "unsafe or unsupported runtime mode: {raw}"
            ))),
        }
    }
}

/// Errors returned by strict settings validation and policy enforcement.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum SettingsError {
    UnknownTintPreset(String),
    InvalidHexColor(String),
    CssInjectionDetected(String),
    InvalidHue(String),
    UnsafeMode(String),
    PolicyViolation(&'static str),
    UnknownSettingKey(String),
    InvalidSettingValue { key: &'static str, value: String },
}

impl fmt::Display for SettingsError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            SettingsError::UnknownTintPreset(id) => {
                write!(f, "unknown tint preset: {id}")
            }
            SettingsError::InvalidHexColor(hex) => {
                write!(f, "invalid hex color: {hex}")
            }
            SettingsError::CssInjectionDetected(val) => {
                write!(f, "rejected potential CSS/script injection: {val}")
            }
            SettingsError::InvalidHue(val) => {
                write!(f, "invalid hue (expected 0..=360): {val}")
            }
            SettingsError::UnsafeMode(msg) => {
                write!(f, "unsafe mode rejected: {msg}")
            }
            SettingsError::PolicyViolation(msg) => {
                write!(f, "offline policy violation: {msg}")
            }
            SettingsError::UnknownSettingKey(key) => {
                write!(f, "unknown setting key: {key}")
            }
            SettingsError::InvalidSettingValue { key, value } => {
                write!(f, "invalid value for {key}: {value}")
            }
        }
    }
}

impl std::error::Error for SettingsError {}

/// Deterministic offline settings state.
///
/// Invariants enforced at all times:
/// - `network_enabled == false`
/// - `trust_established == false`
/// - `offline_fixture_mode == true`
/// - `runtime_mode == RuntimeMode::OfflineFixture`
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SettingsState {
    tint: TintSelection,
    tint_hue: u16,
    accent_hex: String,
    backdrop_mode: BackdropMode,
    reduced_motion: bool,
    display_name: String,
    default_agent: AgentRole,
    runtime_mode: RuntimeMode,
    network_enabled: bool,
    trust_established: bool,
    offline_fixture_mode: bool,
}

impl Default for SettingsState {
    fn default() -> Self {
        Self::new()
    }
}

impl SettingsState {
    /// Creates a new `SettingsState` initialized to safe offline defaults.
    pub fn new() -> Self {
        let default_preset = TintPreset::Violet;
        Self {
            tint: TintSelection::Preset(default_preset),
            tint_hue: default_preset.hue(),
            accent_hex: default_preset.accent_hex(),
            backdrop_mode: BackdropMode::Standard,
            reduced_motion: false,
            display_name: DEFAULT_DISPLAY_NAME.to_string(),
            default_agent: AgentRole::Coder,
            runtime_mode: RuntimeMode::OfflineFixture,
            network_enabled: false,
            trust_established: false,
            offline_fixture_mode: true,
        }
    }

    pub fn tint(&self) -> &TintSelection {
        &self.tint
    }

    pub fn tint_hue(&self) -> u16 {
        self.tint_hue
    }

    pub fn accent_hex(&self) -> &str {
        &self.accent_hex
    }

    pub fn backdrop_mode(&self) -> BackdropMode {
        self.backdrop_mode
    }

    pub fn reduced_motion(&self) -> bool {
        self.reduced_motion
    }

    pub fn display_name(&self) -> &str {
        &self.display_name
    }

    pub fn default_agent(&self) -> AgentRole {
        self.default_agent
    }

    pub fn runtime_mode(&self) -> RuntimeMode {
        self.runtime_mode
    }

    pub fn network_enabled(&self) -> bool {
        self.network_enabled
    }

    pub fn trust_established(&self) -> bool {
        self.trust_established
    }

    pub fn offline_fixture_mode(&self) -> bool {
        self.offline_fixture_mode
    }

    /// Verifies that all offline safety invariants hold.
    pub fn verify_invariants(&self) -> Result<(), SettingsError> {
        if self.network_enabled {
            return Err(SettingsError::PolicyViolation(
                "network_enabled must remain false",
            ));
        }
        if self.trust_established {
            return Err(SettingsError::PolicyViolation(
                "trust_established must remain false",
            ));
        }
        if !self.offline_fixture_mode {
            return Err(SettingsError::PolicyViolation(
                "offline_fixture_mode must remain true",
            ));
        }
        if self.runtime_mode != RuntimeMode::OfflineFixture {
            return Err(SettingsError::PolicyViolation(
                "runtime_mode must remain OfflineFixture",
            ));
        }
        Ok(())
    }

    /// Selects an allowlisted tint preset by ID.
    pub fn set_tint_preset(&mut self, id: &str) -> Result<(), SettingsError> {
        let preset = TintPreset::from_id(id)?;
        self.tint = TintSelection::Preset(preset);
        self.tint_hue = preset.hue();
        self.accent_hex = preset.accent_hex();
        Ok(())
    }

    /// Applies a validated custom `#rgb` or `#rrggbb` hex color, mapped through OKLCH policy.
    pub fn set_custom_tint_hex(&mut self, raw_hex: &str) -> Result<(), SettingsError> {
        let normalized = normalize_hex(raw_hex)?;
        let (accent, hue) = accent_for_custom_hex(&normalized);
        self.tint = TintSelection::CustomHex(normalized);
        self.tint_hue = hue;
        self.accent_hex = accent;
        Ok(())
    }

    /// Sets a custom OKLCH hue in `0..=360`.
    pub fn set_tint_hue(&mut self, hue: u16) -> Result<(), SettingsError> {
        if hue > 360 {
            return Err(SettingsError::InvalidHue(hue.to_string()));
        }
        self.tint = TintSelection::CustomHue(hue);
        self.tint_hue = hue;
        self.accent_hex = accent_for_hue(f64::from(hue), TARGET_CHROMA);
        Ok(())
    }

    /// Sets the backdrop mode from an allowlisted string.
    pub fn set_backdrop_mode(&mut self, mode: &str) -> Result<(), SettingsError> {
        self.backdrop_mode = BackdropMode::parse(mode)?;
        Ok(())
    }

    /// Sets the reduced-motion preference.
    pub fn set_reduced_motion(&mut self, enabled: bool) {
        self.reduced_motion = enabled;
    }

    /// Toggles reduced-motion and returns the new value.
    pub fn toggle_reduced_motion(&mut self) -> bool {
        self.reduced_motion = !self.reduced_motion;
        self.reduced_motion
    }

    /// Validates and sanitizes the display name (rejects CSS/script injection).
    pub fn set_display_name(&mut self, raw: &str) -> Result<(), SettingsError> {
        reject_css_injection(raw)?;
        self.display_name = sanitize_display_name(raw);
        Ok(())
    }

    /// Sets the default offline agent role.
    pub fn set_default_agent(&mut self, role: &str) -> Result<(), SettingsError> {
        self.default_agent = AgentRole::parse(role)?;
        Ok(())
    }

    /// Validates runtime mode transitions. Only offline fixture mode is allowed.
    pub fn set_runtime_mode(&mut self, mode: &str) -> Result<(), SettingsError> {
        let parsed = RuntimeMode::parse(mode)?;
        self.runtime_mode = parsed;
        Ok(())
    }

    /// Enforces `network_enabled == false`. Any attempt to enable fails closed.
    pub fn set_network_enabled(&mut self, enabled: bool) -> Result<(), SettingsError> {
        if enabled {
            return Err(SettingsError::PolicyViolation(
                "enabling network_enabled is forbidden in offline fixture mode",
            ));
        }
        self.network_enabled = false;
        Ok(())
    }

    /// Enforces `trust_established == false`. Any attempt to enable fails closed.
    pub fn set_trust_established(&mut self, established: bool) -> Result<(), SettingsError> {
        if established {
            return Err(SettingsError::PolicyViolation(
                "enabling trust_established is forbidden in offline fixture mode",
            ));
        }
        self.trust_established = false;
        Ok(())
    }

    /// Enforces `offline_fixture_mode == true`. Any attempt to disable fails closed.
    pub fn set_offline_fixture_mode(&mut self, enabled: bool) -> Result<(), SettingsError> {
        if !enabled {
            return Err(SettingsError::PolicyViolation(
                "disabling offline_fixture_mode is forbidden",
            ));
        }
        self.offline_fixture_mode = true;
        Ok(())
    }

    /// Applies a key-value setting update using a strict key allowlist.
    pub fn apply_setting(&mut self, key: &str, value: &str) -> Result<(), SettingsError> {
        reject_css_injection(key)?;
        match key.trim() {
            "tint" | "tint_preset" => self.set_tint_preset(value),
            "tint_hex" => self.set_custom_tint_hex(value),
            "tint_hue" => {
                reject_css_injection(value)?;
                let hue = value
                    .trim()
                    .parse::<u16>()
                    .map_err(|_| SettingsError::InvalidHue(value.to_string()))?;
                self.set_tint_hue(hue)
            }
            "backdrop_mode" => self.set_backdrop_mode(value),
            "reduced_motion" => {
                let b = parse_strict_bool("reduced_motion", value)?;
                self.set_reduced_motion(b);
                Ok(())
            }
            "display_name" => self.set_display_name(value),
            "default_agent" => self.set_default_agent(value),
            "runtime_mode" => self.set_runtime_mode(value),
            "network_enabled" => {
                let b = parse_strict_bool("network_enabled", value)?;
                self.set_network_enabled(b)
            }
            "trust_established" => {
                let b = parse_strict_bool("trust_established", value)?;
                self.set_trust_established(b)
            }
            "offline_fixture_mode" => {
                let b = parse_strict_bool("offline_fixture_mode", value)?;
                self.set_offline_fixture_mode(b)
            }
            _ => Err(SettingsError::UnknownSettingKey(key.to_string())),
        }
    }

    /// Resets only the tint selection back to the default Violet preset.
    pub fn reset_tint(&mut self) {
        let default_preset = TintPreset::Violet;
        self.tint = TintSelection::Preset(default_preset);
        self.tint_hue = default_preset.hue();
        self.accent_hex = default_preset.accent_hex();
    }

    /// Resets all settings to safe offline defaults while preserving offline invariants.
    pub fn reset_to_safe_defaults(&mut self) {
        *self = Self::new();
    }
}

fn parse_strict_bool(key: &'static str, raw: &str) -> Result<bool, SettingsError> {
    reject_css_injection(raw)?;
    match raw.trim().to_ascii_lowercase().as_str() {
        "true" | "1" | "yes" | "on" => Ok(true),
        "false" | "0" | "no" | "off" => Ok(false),
        _ => Err(SettingsError::InvalidSettingValue {
            key,
            value: raw.to_string(),
        }),
    }
}

/// Rejects CSS injection, HTML/script tags, control characters, and CSS function tokens.
pub fn reject_css_injection(raw: &str) -> Result<(), SettingsError> {
    if raw.chars().any(|c| c.is_control()) {
        return Err(SettingsError::CssInjectionDetected(
            "control character in input".to_string(),
        ));
    }
    let lower = raw.to_ascii_lowercase();
    const FORBIDDEN_PATTERNS: [&str; 12] = [
        ";",
        "{",
        "}",
        "<",
        ">",
        "url(",
        "expression(",
        "var(",
        "calc(",
        "javascript:",
        "data:",
        "/*",
    ];
    for pat in FORBIDDEN_PATTERNS {
        if lower.contains(pat) {
            return Err(SettingsError::CssInjectionDetected(raw.to_string()));
        }
    }
    Ok(())
}

/// Sanitizes a display name: collapses whitespace, trims, limits to `MAX_DISPLAY_NAME_LEN`.
pub fn sanitize_display_name(raw: &str) -> String {
    let mut cleaned = String::with_capacity(raw.len().min(MAX_DISPLAY_NAME_LEN));
    let mut prev_space = true;
    for ch in raw.chars() {
        if ch.is_control() || ch.is_whitespace() {
            if !prev_space {
                cleaned.push(' ');
                prev_space = true;
            }
        } else {
            cleaned.push(ch);
            prev_space = false;
        }
    }
    let trimmed = cleaned.trim();
    if trimmed.is_empty() {
        return DEFAULT_DISPLAY_NAME.to_string();
    }
    let bounded: String = trimmed.chars().take(MAX_DISPLAY_NAME_LEN).collect();
    let final_trimmed = bounded.trim();
    if final_trimmed.is_empty() {
        DEFAULT_DISPLAY_NAME.to_string()
    } else {
        final_trimmed.to_string()
    }
}

/// Normalizes `#rgb` or `#rrggbb` into lowercase `#rrggbb`, rejecting invalid or unsafe strings.
pub fn normalize_hex(raw: &str) -> Result<String, SettingsError> {
    reject_css_injection(raw)?;
    let s = raw.trim().to_ascii_lowercase();
    let bytes = s.as_bytes();
    if bytes.len() == 4 && bytes[0] == b'#' && bytes[1..].iter().all(u8::is_ascii_hexdigit) {
        let mut out = String::with_capacity(7);
        out.push('#');
        for &b in &bytes[1..] {
            let c = b as char;
            out.push(c);
            out.push(c);
        }
        return Ok(out);
    }
    if bytes.len() == 7 && bytes[0] == b'#' && bytes[1..].iter().all(u8::is_ascii_hexdigit) {
        return Ok(s);
    }
    Err(SettingsError::InvalidHexColor(raw.to_string()))
}

/* ---------- OKLCH <-> sRGB Color Math (matches apps/crew_workspace/tint.js) ---------- */

fn srgb_to_linear(c: f64) -> f64 {
    if c <= 0.04045 {
        c / 12.92
    } else {
        ((c + 0.055) / 1.055).powf(2.4)
    }
}

fn linear_to_srgb(c: f64) -> f64 {
    if c <= 0.0031308 {
        12.92 * c
    } else {
        1.055 * c.powf(1.0 / 2.4) - 0.055
    }
}

fn oklab_to_linear_rgb(l: f64, a: f64, b: f64) -> [f64; 3] {
    let l_ = l + 0.3963377774 * a + 0.2158037573 * b;
    let m_ = l - 0.1055613458 * a - 0.0638541728 * b;
    let s_ = l - 0.0894841775 * a - 1.2914855480 * b;
    let l3 = l_ * l_ * l_;
    let m3 = m_ * m_ * m_;
    let s3 = s_ * s_ * s_;
    [
        4.0767416621 * l3 - 3.3077115913 * m3 + 0.2309699292 * s3,
        -1.2684380046 * l3 + 2.6097574011 * m3 - 0.3413193965 * s3,
        -0.0041960863 * l3 - 0.7034186147 * m3 + 1.7076147010 * s3,
    ]
}

fn linear_rgb_to_oklab(r: f64, g: f64, b: f64) -> [f64; 3] {
    let l = (0.4122214708 * r + 0.5363371362 * g + 0.0514459929 * b).cbrt();
    let m = (0.2119034982 * r + 0.6806995451 * g + 0.1073969566 * b).cbrt();
    let s = (0.0883024619 * r + 0.2817188376 * g + 0.6299787005 * b).cbrt();
    [
        0.2104542553 * l + 0.7936177850 * m - 0.0040720468 * s,
        1.9779984951 * l - 2.4285922050 * m + 0.4505937099 * s,
        0.0259040371 * l + 0.7827717662 * m - 0.8086757660 * s,
    ]
}

fn oklch_to_linear_rgb(l: f64, c: f64, h_deg: f64) -> [f64; 3] {
    let h = h_deg.to_radians();
    oklab_to_linear_rgb(l, c * h.cos(), c * h.sin())
}

fn in_gamut(rgb: [f64; 3]) -> bool {
    const EPS: f64 = 1e-6;
    rgb[0] >= -EPS
        && rgb[0] <= 1.0 + EPS
        && rgb[1] >= -EPS
        && rgb[1] <= 1.0 + EPS
        && rgb[2] >= -EPS
        && rgb[2] <= 1.0 + EPS
}

fn max_in_gamut_chroma(l: f64, h_deg: f64, target: f64) -> f64 {
    if in_gamut(oklch_to_linear_rgb(l, target, h_deg)) {
        return target;
    }
    let mut lo = 0.0;
    let mut hi = target;
    for _ in 0..28 {
        let mid = (lo + hi) * 0.5;
        if in_gamut(oklch_to_linear_rgb(l, mid, h_deg)) {
            lo = mid;
        } else {
            hi = mid;
        }
    }
    lo
}

fn to_hex_byte(v: f64) -> u8 {
    v.clamp(0.0, 1.0).mul_add(255.0, 0.0).round() as u8
}

fn linear_rgb_to_hex(rgb: [f64; 3]) -> String {
    let r = to_hex_byte(linear_to_srgb(rgb[0]));
    let g = to_hex_byte(linear_to_srgb(rgb[1]));
    let b = to_hex_byte(linear_to_srgb(rgb[2]));
    format!("#{r:02x}{g:02x}{b:02x}")
}

/// Computes a gamut-mapped `#rrggbb` accent hex for an OKLCH hue and target chroma.
pub fn accent_for_hue(h_deg: f64, target_c: f64) -> String {
    let c = max_in_gamut_chroma(FIXED_LIGHTNESS, h_deg, target_c);
    linear_rgb_to_hex(oklch_to_linear_rgb(FIXED_LIGHTNESS, c, h_deg))
}

fn accent_for_custom_hex(normalized_hex: &str) -> (String, u16) {
    let r_byte = u8::from_str_radix(&normalized_hex[1..3], 16).unwrap_or(0);
    let g_byte = u8::from_str_radix(&normalized_hex[3..5], 16).unwrap_or(0);
    let b_byte = u8::from_str_radix(&normalized_hex[5..7], 16).unwrap_or(0);
    let r = srgb_to_linear(f64::from(r_byte) / 255.0);
    let g = srgb_to_linear(f64::from(g_byte) / 255.0);
    let b = srgb_to_linear(f64::from(b_byte) / 255.0);
    let lab = linear_rgb_to_oklab(r, g, b);
    let chroma = (lab[1] * lab[1] + lab[2] * lab[2]).sqrt();
    if chroma < NEUTRAL_CHROMA {
        return (accent_for_hue(0.0, 0.0), 0);
    }
    let mut hue = lab[2].atan2(lab[1]).to_degrees();
    if hue < 0.0 {
        hue += 360.0;
    }
    let rounded_hue = hue.round().clamp(0.0, 360.0) as u16;
    (accent_for_hue(hue, TARGET_CHROMA), rounded_hue)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn defaults_enforce_offline_invariants() {
        let state = SettingsState::new();
        assert_eq!(state.tint(), &TintSelection::Preset(TintPreset::Violet));
        assert_eq!(state.tint_hue(), 295);
        assert_eq!(state.backdrop_mode(), BackdropMode::Standard);
        assert!(!state.reduced_motion());
        assert_eq!(state.display_name(), "hish");
        assert_eq!(state.default_agent(), AgentRole::Coder);
        assert_eq!(state.runtime_mode(), RuntimeMode::OfflineFixture);
        assert!(!state.network_enabled());
        assert!(!state.trust_established());
        assert!(state.offline_fixture_mode());
        assert!(state.verify_invariants().is_ok());
        assert!(state.accent_hex().starts_with('#'));
        assert_eq!(state.accent_hex().len(), 7);
    }

    #[test]
    fn valid_tint_preset_transitions() {
        let mut state = SettingsState::new();
        for preset in TintPreset::ALL {
            state.set_tint_preset(preset.id()).unwrap();
            assert_eq!(state.tint(), &TintSelection::Preset(preset));
            assert_eq!(state.tint_hue(), preset.hue());
            assert_eq!(state.accent_hex(), preset.accent_hex());
        }
        // Case-insensitive and whitespace-trimmed allowlist lookup
        state.set_tint_preset("  COBALT ").unwrap();
        assert_eq!(state.tint(), &TintSelection::Preset(TintPreset::Cobalt));
    }

    #[test]
    fn valid_custom_hex_and_neutral_gray_mapping() {
        let mut state = SettingsState::new();
        state.set_custom_tint_hex("#abc").unwrap();
        assert_eq!(
            state.tint(),
            &TintSelection::CustomHex("#aabbcc".to_string())
        );
        assert_eq!(state.accent_hex().len(), 7);

        // Near-gray custom pick maps to neutral chroma (hue 0)
        state.set_custom_tint_hex("#808080").unwrap();
        assert_eq!(state.tint_hue(), 0);
        assert_eq!(state.accent_hex(), accent_for_hue(0.0, 0.0));
    }

    #[test]
    fn valid_hue_backdrop_motion_agent_and_name_transitions() {
        let mut state = SettingsState::new();

        state.set_tint_hue(165).unwrap();
        assert_eq!(state.tint(), &TintSelection::CustomHue(165));
        assert_eq!(state.tint_hue(), 165);

        state.set_backdrop_mode("minimal").unwrap();
        assert_eq!(state.backdrop_mode(), BackdropMode::Minimal);
        state.set_backdrop_mode("soft").unwrap();
        assert_eq!(state.backdrop_mode(), BackdropMode::Standard);

        assert!(!state.reduced_motion());
        assert!(state.toggle_reduced_motion());
        assert!(state.reduced_motion());
        state.set_reduced_motion(false);
        assert!(!state.reduced_motion());

        state.set_default_agent("auditor").unwrap();
        assert_eq!(state.default_agent(), AgentRole::Auditor);

        state.set_display_name("   Alice   Smith  ").unwrap();
        assert_eq!(state.display_name(), "Alice Smith");
    }

    #[test]
    fn apply_setting_accepts_valid_keys_and_values() {
        let mut state = SettingsState::new();
        state.apply_setting("tint", "mint").unwrap();
        state.apply_setting("backdrop_mode", "subtle").unwrap();
        state.apply_setting("reduced_motion", "true").unwrap();
        state.apply_setting("default_agent", "Chief").unwrap();
        state.apply_setting("runtime_mode", "offline_fixture").unwrap();
        state.apply_setting("network_enabled", "false").unwrap();
        state.apply_setting("trust_established", "false").unwrap();
        state.apply_setting("offline_fixture_mode", "true").unwrap();

        assert_eq!(state.tint(), &TintSelection::Preset(TintPreset::Mint));
        assert_eq!(state.backdrop_mode(), BackdropMode::Subtle);
        assert!(state.reduced_motion());
        assert_eq!(state.default_agent(), AgentRole::Chief);
        assert!(state.verify_invariants().is_ok());
    }

    #[test]
    fn counterexample_rejects_unknown_tints_and_css_injection() {
        let mut state = SettingsState::new();
        let before = state.clone();

        let bad_tints = [
            "",
            "neon-green",
            "ultraviolet",
            "violet; background: url(https://evil.example)",
            "cobalt} body { display: none",
            "mint<script>alert(1)</script>",
            "var(--evil)",
            "rose\ncolor: red",
        ];

        for bad in bad_tints {
            assert!(
                state.set_tint_preset(bad).is_err(),
                "expected error for tint preset: {bad:?}"
            );
            assert_eq!(state, before, "state must remain unchanged on error");
        }

        let bad_hexes = [
            "red",
            "#12",
            "#12345",
            "#123456; color: red",
            "#gggggg",
            "url(javascript:alert(1))",
        ];
        for bad in bad_hexes {
            assert!(
                state.set_custom_tint_hex(bad).is_err(),
                "expected error for hex: {bad:?}"
            );
            assert_eq!(state, before);
        }

        assert!(matches!(
            state.set_tint_hue(361),
            Err(SettingsError::InvalidHue(_))
        ));
        assert!(matches!(
            state.set_display_name("bob<script>"),
            Err(SettingsError::CssInjectionDetected(_))
        ));
        assert_eq!(state, before);
    }

    #[test]
    fn counterexample_rejects_network_trust_and_unsafe_modes() {
        let mut state = SettingsState::new();
        let before = state.clone();

        assert!(matches!(
            state.set_network_enabled(true),
            Err(SettingsError::PolicyViolation(_))
        ));
        assert!(matches!(
            state.apply_setting("network_enabled", "true"),
            Err(SettingsError::PolicyViolation(_))
        ));
        assert!(matches!(
            state.set_trust_established(true),
            Err(SettingsError::PolicyViolation(_))
        ));
        assert!(matches!(
            state.apply_setting("trust_established", "1"),
            Err(SettingsError::PolicyViolation(_))
        ));
        assert!(matches!(
            state.set_offline_fixture_mode(false),
            Err(SettingsError::PolicyViolation(_))
        ));
        assert!(matches!(
            state.apply_setting("offline_fixture_mode", "false"),
            Err(SettingsError::PolicyViolation(_))
        ));

        for unsafe_mode in ["live", "online", "production", "unrestricted", "standard;"] {
            assert!(
                state.set_runtime_mode(unsafe_mode).is_err(),
                "expected unsafe mode rejection for {unsafe_mode:?}"
            );
        }
        assert!(state.set_backdrop_mode("glass; position: fixed").is_err());

        assert_eq!(state, before);
        assert!(!state.network_enabled());
        assert!(!state.trust_established());
        assert!(state.offline_fixture_mode());
    }

    #[test]
    fn counterexample_rejects_unknown_setting_keys() {
        let mut state = SettingsState::new();
        let before = state.clone();

        for key in [
            "",
            "__proto__",
            "constructor",
            "remote_endpoint",
            "api_key",
            "tint;evil",
        ] {
            assert!(
                state.apply_setting(key, "value").is_err(),
                "expected unknown key error for {key:?}"
            );
        }
        assert_eq!(state, before);
    }

    #[test]
    fn reset_invariants_restore_safe_defaults() {
        let mut state = SettingsState::new();
        state.set_tint_preset("sunset").unwrap();
        state.set_backdrop_mode("minimal").unwrap();
        state.set_reduced_motion(true);
        state.set_display_name("Custom Tester").unwrap();
        state.set_default_agent("Researcher").unwrap();

        state.reset_tint();
        assert_eq!(state.tint(), &TintSelection::Preset(TintPreset::Violet));
        assert_eq!(state.tint_hue(), DEFAULT_HUE);
        assert_eq!(state.backdrop_mode(), BackdropMode::Minimal);
        assert!(state.reduced_motion());

        state.reset_to_safe_defaults();
        assert_eq!(state, SettingsState::new());
        assert!(!state.network_enabled());
        assert!(!state.trust_established());
        assert!(state.offline_fixture_mode());
        assert!(state.verify_invariants().is_ok());
    }
}
