use super::data::{normalize_agent, sanitize_display_name, SkillRecord, DEFAULT_DISPLAY_NAME};
use serde_json::{json, Value};
use std::{cell::RefCell, fs, io::Write, path::PathBuf};

#[derive(Clone, Debug)]
pub struct ChatEntry {
    pub role: String,
    pub agent: String,
    pub text: String,
    pub suggested_view: Option<usize>,
    pub suggested_commands: Vec<String>,
}

impl ChatEntry {
    pub fn to_json_value(&self) -> Value {
        json!({
            "role": self.role,
            "agent": self.agent,
            "text": self.text,
            "suggestedView": self.suggested_view,
            "suggestedCommands": self.suggested_commands,
        })
    }

    pub fn from_json_value(v: &Value) -> Option<Self> {
        let obj = v.as_object()?;
        let s = |k: &str| {
            obj.get(k)
                .and_then(|x| x.as_str())
                .unwrap_or("")
                .to_string()
        };
        let cmds = obj
            .get("suggestedCommands")
            .and_then(|x| x.as_array())
            .map(|a| {
                a.iter()
                    .filter_map(|i| i.as_str().map(|t| t.to_string()))
                    .collect()
            })
            .unwrap_or_default();
        let sv = obj
            .get("suggestedView")
            .and_then(|x| x.as_u64())
            .map(|n| n as usize);
        Some(Self {
            role: s("role"),
            agent: s("agent"),
            text: s("text"),
            suggested_view: sv,
            suggested_commands: cmds,
        })
    }
}

#[derive(Clone, Debug)]
pub struct WorkbenchPrefs {
    pub display_name: String,
    pub default_agent: String,
    pub backdrop_mode: String,
    pub tint_preset: String,
    pub tint_hue: Option<u16>,
    pub chat_history: Vec<ChatEntry>,
    pub skill_drafts: Vec<SkillRecord>,
}

impl Default for WorkbenchPrefs {
    fn default() -> Self {
        Self {
            display_name: DEFAULT_DISPLAY_NAME.to_string(),
            default_agent: "Coder".to_string(),
            backdrop_mode: "standard".to_string(),
            tint_preset: "violet".to_string(),
            tint_hue: None,
            chat_history: Vec::new(),
            skill_drafts: Vec::new(),
        }
    }
}

#[derive(Clone, Debug)]
pub struct SkillCreatorForm {
    pub name: String,
    pub version: String,
    pub scope: String,
    pub purpose: String,
    pub parameters: String,
    pub preconditions: String,
    pub target_role: String,
    pub target_name: String,
    pub bounded_wait_ms: String,
    pub action_index: usize,
    pub verification: String,
    pub require_confirmation: bool,
    pub exclude_passwords: bool,
    pub output_text: String,
}

impl Default for SkillCreatorForm {
    fn default() -> Self {
        Self {
            name: String::new(),
            version: "0.1.0".into(),
            scope: "workspace".into(),
            purpose: String::new(),
            parameters: String::new(),
            preconditions: String::new(),
            target_role: String::new(),
            target_name: String::new(),
            bounded_wait_ms: "250".into(),
            action_index: 1,
            verification: String::new(),
            require_confirmation: true,
            exclude_passwords: true,
            output_text: "Fill fields and click Validate or Save Draft.".into(),
        }
    }
}

pub struct AppState {
    pub prefs: WorkbenchPrefs,
    pub loaded: bool,
    pub active_view: usize,
    pub greeting_seed: usize,
    pub chat_agent_index: usize,
    pub chat_last_suggested_view: Option<usize>,
    pub readiness_category: usize,
    pub readiness_cap_filter: usize,
    pub readiness_selected_idx: usize,
    pub skills_query: String,
    pub skills_selected_id: Option<String>,
    pub skills_selected_idx: usize,
    pub skill_form: SkillCreatorForm,
    pub model_pin: String,
    pub model_sim_index: usize,
    pub model_manifest: String,
    pub model_result: String,
    pub iso_filter: usize,
    pub iso_selected_idx: usize,
    pub portable_folder: String,
    pub portable_route_idx: usize,
    pub portable_mode_idx: usize,
    pub portable_json: bool,
    pub portable_output: String,
    pub settings_status: String,
}

impl Default for AppState {
    fn default() -> Self {
        let default_manifest = serde_json::to_string_pretty(&json!({
            "file": "gemma-e2b-q4.gguf",
            "sha256": "0123456789abcdef0123456789abcdef0123456789abcdef0123456789abcdef",
            "size_bytes": 1024
        }))
        .unwrap_or_default();
        Self {
            prefs: WorkbenchPrefs::default(),
            loaded: false,
            active_view: 0,
            greeting_seed: 0,
            chat_agent_index: 0,
            chat_last_suggested_view: None,
            readiness_category: 0,
            readiness_cap_filter: 0,
            readiness_selected_idx: 0,
            skills_query: String::new(),
            skills_selected_id: None,
            skills_selected_idx: 0,
            skill_form: SkillCreatorForm::default(),
            model_pin: String::new(),
            model_sim_index: 0,
            model_manifest: default_manifest,
            model_result: String::new(),
            iso_filter: 0,
            iso_selected_idx: 0,
            portable_folder: "dist/portable-pack".into(),
            portable_route_idx: 0,
            portable_mode_idx: 0,
            portable_json: false,
            portable_output: String::new(),
            settings_status: "Offline guardrails active.".into(),
        }
    }
}

thread_local! {
    pub static STATE: RefCell<AppState> = RefCell::new(AppState::default());
}

pub fn data_dir() -> PathBuf {
    let base = std::env::var_os("LOCALAPPDATA")
        .map(PathBuf::from)
        .unwrap_or_else(std::env::temp_dir);
    base.join("CrewNative")
}

pub fn prefs_path() -> PathBuf {
    data_dir().join("workbench_prefs.json")
}

pub fn load_prefs_into_state(st: &mut AppState) {
    if st.loaded {
        return;
    }
    st.loaded = true;
    let Ok(raw) = fs::read_to_string(prefs_path()) else {
        return;
    };
    let Ok(val) = serde_json::from_str::<Value>(&raw) else {
        return;
    };
    let Some(obj) = val.as_object() else {
        return;
    };
    if let Some(dn) = obj.get("displayName").and_then(|v| v.as_str()) {
        st.prefs.display_name = sanitize_display_name(dn);
    }
    if let Some(da) = obj.get("defaultAgent").and_then(|v| v.as_str()) {
        st.prefs.default_agent = normalize_agent(da).to_string();
        st.chat_agent_index = match st.prefs.default_agent.as_str() {
            "Chief" => 1,
            "Researcher" => 2,
            "Auditor" => 3,
            _ => 0,
        };
    }
    if let Some(bm) = obj.get("backdropMode").and_then(|v| v.as_str()) {
        if matches!(bm, "standard" | "subtle" | "minimal") {
            st.prefs.backdrop_mode = bm.to_string();
        }
    }
    if let Some(tp) = obj.get("tintPreset").and_then(|v| v.as_str()) {
        let (preset, hue) = super::settings::normalized_tint(tp, obj.get("tintHue").and_then(Value::as_u64));
        st.prefs.tint_preset = preset.to_owned();
        st.prefs.tint_hue = hue;
    }
    if let Some(hist) = obj.get("chatHistory").and_then(|v| v.as_array()) {
        let mut parsed: Vec<ChatEntry> =
            hist.iter().filter_map(ChatEntry::from_json_value).collect();
        if parsed.len() > 60 {
            parsed = parsed.split_off(parsed.len() - 60);
        }
        st.prefs.chat_history = parsed;
    }
    if let Some(drafts) = obj.get("skillDrafts").and_then(|v| v.as_array()) {
        st.prefs.skill_drafts = drafts
            .iter()
            .filter_map(SkillRecord::from_json_value)
            .collect();
    }
}

pub fn save_prefs(prefs: &WorkbenchPrefs) {
    let dir = data_dir();
    if fs::create_dir_all(&dir).is_err() {
        return;
    }
    let mut payload = json!({
        "displayName": prefs.display_name,
        "defaultAgent": prefs.default_agent,
        "backdropMode": prefs.backdrop_mode,
        "tintPreset": prefs.tint_preset,
        "chatHistory": prefs.chat_history.iter().map(|c| c.to_json_value()).collect::<Vec<_>>(),
        "skillDrafts": prefs.skill_drafts.iter().map(|s| s.to_json_value()).collect::<Vec<_>>(),
    });
    if let Some(hue) = prefs.tint_hue {
        payload["tintHue"] = json!(hue);
    }
    if let Ok(mut f) = fs::File::create(prefs_path()) {
        let _ = f.write_all(
            serde_json::to_string_pretty(&payload)
                .unwrap_or_default()
                .as_bytes(),
        );
    }
}

pub fn reset_all_prefs(st: &mut AppState) {
    let _ = fs::remove_file(prefs_path());
    st.prefs = WorkbenchPrefs::default();
    st.chat_agent_index = 0;
    st.chat_last_suggested_view = None;
    st.skills_selected_id = None;
    st.skills_selected_idx = 0;
    st.skill_form = SkillCreatorForm::default();
    st.settings_status = "All local workbench data reset to defaults.".into();
}
