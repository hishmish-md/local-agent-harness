//! Atomic private-profile JSON persistence for PlannerState across full app restart.

use super::state::{is_valid_iso_day, PlannerAgent, PlannerState, PlannerTask};
use serde_json::{json, Value};
use std::fs;
use std::path::{Path, PathBuf};

pub fn default_profile_path() -> PathBuf {
    if let Ok(p) = std::env::var("CREW_PLANNER_PROFILE_PATH") {
        if !p.trim().is_empty() {
            return PathBuf::from(p);
        }
    }
    let base = std::env::var("LOCALAPPDATA").unwrap_or_else(|_| ".".to_string());
    PathBuf::from(base)
        .join("crew-native")
        .join("planner_state_v1.json")
}

pub fn to_json_value(state: &PlannerState) -> Value {
    let agents: Vec<Value> = state
        .agents
        .iter()
        .map(|a| json!({"id": a.id, "name": a.name, "role": a.role,"icon":a.icon}))
        .collect();
    let tasks: Vec<Value> = state
        .tasks
        .iter()
        .map(|t| {
            json!({
                "id": t.id,
                "title": t.title,
                "task_day": t.task_day,
                "assigned_agent_id": t.assigned_agent_id,
                "suggested_agent_id": t.suggested_agent_id,
                "override_explicit": t.override_explicit,
                "completed": t.completed
            })
        })
        .collect();
    json!({
        "schema_version": state.schema_version,
        "next_agent_seq": state.next_agent_seq,
        "next_task_seq": state.next_task_seq,
        "agents": agents,
        "tasks": tasks
    })
}

pub fn from_json_value(val: &Value) -> Result<PlannerState, String> {
    let obj = val.as_object().ok_or("planner_state_not_object")?;
    let schema_version = obj
        .get("schema_version")
        .and_then(Value::as_u64)
        .ok_or("missing_schema_version")? as u32;
    if schema_version != 1 {
        return Err("unsupported_schema_version".to_string());
    }
    let next_agent_seq = obj
        .get("next_agent_seq")
        .and_then(Value::as_u64)
        .unwrap_or(1) as u32;
    let next_task_seq = obj
        .get("next_task_seq")
        .and_then(Value::as_u64)
        .unwrap_or(1) as u32;
    let mut agents = Vec::new();
    for a in obj
        .get("agents")
        .and_then(Value::as_array)
        .ok_or("missing_agents")?
    {
        let id = a
            .get("id")
            .and_then(Value::as_str)
            .ok_or("invalid_agent_id")?
            .to_string();
        let name = a
            .get("name")
            .and_then(Value::as_str)
            .ok_or("invalid_agent_name")?
            .to_string();
        let role = a
            .get("role")
            .and_then(Value::as_str)
            .ok_or("invalid_agent_role")?
            .to_string();
        if agents.iter().any(|other: &PlannerAgent| other.id == id) {
            return Err("duplicate_agent_id".into());
        }
        let icon = a
            .get("icon")
            .and_then(Value::as_u64)
            .filter(|i| *i < 8)
            .unwrap_or(0) as u8;
        agents.push(PlannerAgent {
            id,
            name,
            role,
            icon,
        });
    }
    let mut tasks = Vec::new();
    for t in obj
        .get("tasks")
        .and_then(Value::as_array)
        .ok_or("missing_tasks")?
    {
        let id = t
            .get("id")
            .and_then(Value::as_str)
            .ok_or("invalid_task_id")?
            .to_string();
        let title = t
            .get("title")
            .and_then(Value::as_str)
            .ok_or("invalid_task_title")?
            .to_string();
        let task_day = t
            .get("task_day")
            .and_then(Value::as_str)
            .ok_or("invalid_task_day")?
            .to_string();
        if !is_valid_iso_day(&task_day) {
            return Err("invalid_task_day".to_string());
        }
        let assigned_agent_id = t
            .get("assigned_agent_id")
            .and_then(Value::as_str)
            .map(String::from);
        let suggested_agent_id = t
            .get("suggested_agent_id")
            .and_then(Value::as_str)
            .map(String::from);
        let override_explicit = t
            .get("override_explicit")
            .and_then(Value::as_bool)
            .unwrap_or(false);
        let completed = t.get("completed").and_then(Value::as_bool).unwrap_or(false);
        tasks.push(PlannerTask {
            id,
            title,
            task_day,
            assigned_agent_id,
            suggested_agent_id,
            override_explicit,
            completed,
        });
    }
    Ok(PlannerState {
        schema_version,
        agents,
        tasks,
        next_agent_seq,
        next_task_seq,
    })
}

pub fn save_atomic(path: &Path, state: &PlannerState) -> Result<(), String> {
    if let Some(parent) = path.parent() {
        fs::create_dir_all(parent).map_err(|e| format!("create_dir_failed: {e}"))?;
    }
    let payload = serde_json::to_string_pretty(&to_json_value(state))
        .map_err(|e| format!("serialize_failed: {e}"))?
        + "\n";
    let tmp_path = path.with_extension("json.tmp");
    fs::write(&tmp_path, payload).map_err(|e| format!("write_tmp_failed: {e}"))?;
    // std::fs::rename uses replacement semantics on Windows. Keep the old file on failure.
    fs::rename(&tmp_path, path).map_err(|e| format!("rename_failed: {e}"))?;
    Ok(())
}

pub fn load_or_default(path: &Path) -> Result<PlannerState, String> {
    if !path.exists() {
        return Ok(PlannerState::default());
    }
    let raw = fs::read_to_string(path).map_err(|e| format!("read_failed: {e}"))?;
    let val: Value = serde_json::from_str(&raw).map_err(|e| format!("parse_failed: {e}"))?;
    from_json_value(&val)
}
