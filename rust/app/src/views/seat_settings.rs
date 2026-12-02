//! Stage 4 Role-separated four-seat settings store, isolation guards, and readiness separation.

use super::observer_consent::redact_private_inputs;
use serde_json::{json, Value};
use std::collections::{BTreeMap, BTreeSet};

pub const PREDECESSOR_STAGE3_SHA: &str = "db42a2bc760bc241b7d2fbb9744301e606381e61";

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum SeatRole {
    Owner,
    Astra,
    Neon,
    Sol,
}

impl SeatRole {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Owner => "owner",
            Self::Astra => "astra",
            Self::Neon => "neon",
            Self::Sol => "sol",
        }
    }

    pub fn parse(s: &str) -> Result<Self, &'static str> {
        match s {
            "owner" => Ok(Self::Owner),
            "astra" => Ok(Self::Astra),
            "neon" => Ok(Self::Neon),
            "sol" => Ok(Self::Sol),
            _ => Err("unknown_role"),
        }
    }
}

pub fn is_permitted(role: SeatRole, permission: &str) -> bool {
    match (role, permission) {
        (_, "read_own_settings") => true,
        (_, "edit_own_settings") => true,
        (SeatRole::Owner, "approve_policy") => true,
        _ => false,
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SeatProfile {
    pub seat_id: String,
    pub role: SeatRole,
    pub theme_preset: String,
    pub model_readiness: String,
    pub observed_generation: String,
    pub consent_token_id: Option<String>,
    pub background_dispatch: bool,
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FourSeatStore {
    pub active_seat: String,
    pub profiles: BTreeMap<String, SeatProfile>,
}

impl FourSeatStore {
    pub fn synthetic_four_seats() -> Self {
        let mut profiles = BTreeMap::new();
        for (id, role, theme) in [
            ("O-OWNER-01", SeatRole::Owner, "slate"),
            ("A-ASTRA-01", SeatRole::Astra, "cobalt"),
            ("F-NEON-01", SeatRole::Neon, "emerald"),
            ("F-SOL-01", SeatRole::Sol, "amber"),
        ] {
            profiles.insert(id.into(), SeatProfile {
                seat_id: id.into(),
                role,
                theme_preset: theme.into(),
                model_readiness: "Not checked".into(),
                observed_generation: "None observed".into(),
                consent_token_id: None,
                background_dispatch: false,
            });
        }
        Self { active_seat: "F-NEON-01".into(), profiles }
    }

    pub fn switch_seat(&mut self, seat_id: &str) -> Result<&SeatProfile, &'static str> {
        if !self.profiles.contains_key(seat_id) {
            return Err("unknown_seat");
        }
        self.active_seat = seat_id.into();
        Ok(&self.profiles[seat_id])
    }

    pub fn mutate_theme(
        &mut self,
        actor_role: SeatRole,
        target_seat: &str,
        new_theme: &str,
        permission: &str,
    ) -> Result<(), &'static str> {
        if !is_permitted(actor_role, permission) {
            return Err("permission_denied_no_action");
        }
        let prof = self.profiles.get_mut(target_seat).ok_or("unknown_seat")?;
        if prof.role != actor_role {
            return Err("wrong_role_mutation_refused");
        }
        prof.theme_preset = redact_private_inputs(new_theme);
        Ok(())
    }

    pub fn format_seat_status(&self, seat_id: &str) -> Result<String, &'static str> {
        let p = self.profiles.get(seat_id).ok_or("unknown_seat")?;
        Ok(format!(
            "seat={} role={} theme={} readiness={} observed_generation={} bg_dispatch={}",
            p.seat_id, p.role.as_str(), p.theme_preset,
            p.model_readiness, p.observed_generation, p.background_dispatch
        ))
    }

    pub fn serialize_json(&self) -> String {
        let arr: Vec<Value> = self.profiles.values().map(|p| json!({
            "seat_id": p.seat_id, "role": p.role.as_str(),
            "theme_preset": p.theme_preset, "model_readiness": p.model_readiness,
            "observed_generation": p.observed_generation,
            "consent_token_id": p.consent_token_id,
            "background_dispatch": p.background_dispatch,
        })).collect();
        json!({ "contract_sha": PREDECESSOR_STAGE3_SHA, "active_seat": self.active_seat, "profiles": arr }).to_string()
    }

    pub fn reopen_json(raw: &str) -> Result<Self, &'static str> {
        let v: Value = serde_json::from_str(raw).map_err(|_| "malformed_settings")?;
        let active = v.get("active_seat").and_then(Value::as_str).ok_or("missing_active_seat")?;
        let arr = v.get("profiles").and_then(Value::as_array).ok_or("missing_profiles")?;
        let mut profiles = BTreeMap::new();
        let mut seen_tokens = BTreeSet::new();
        for item in arr {
            if item.get("background_dispatch").and_then(Value::as_bool).unwrap_or(false) {
                return Err("background_dispatch_forbidden");
            }
            let sid = item.get("seat_id").and_then(Value::as_str).ok_or("missing_seat_id")?;
            let role = SeatRole::parse(item.get("role").and_then(Value::as_str).unwrap_or(""))?;
            let tok = item.get("consent_token_id").and_then(Value::as_str).map(String::from);
            if let Some(ref t) = tok {
                if !seen_tokens.insert(t.clone()) {
                    return Err("cross_seat_consent_reuse_rejected");
                }
            }
            profiles.insert(sid.into(), SeatProfile {
                seat_id: sid.into(), role,
                theme_preset: item.get("theme_preset").and_then(Value::as_str).unwrap_or("default").into(),
                model_readiness: item.get("model_readiness").and_then(Value::as_str).unwrap_or("Not checked").into(),
                observed_generation: item.get("observed_generation").and_then(Value::as_str).unwrap_or("None observed").into(),
                consent_token_id: tok, background_dispatch: false,
            });
        }
        if !profiles.contains_key(active) { return Err("unknown_seat"); }
        Ok(Self { active_seat: active.into(), profiles })
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn four_seats_persist_switch_and_reopen_without_leakage() {
        let mut store = FourSeatStore::synthetic_four_seats();
        store.mutate_theme(SeatRole::Neon, "F-NEON-01", "graphite", "edit_own_settings").unwrap();
        store.switch_seat("F-SOL-01").unwrap();
        let reopened = FourSeatStore::reopen_json(&store.serialize_json()).unwrap();
        assert_eq!(reopened.active_seat, "F-SOL-01");
        assert_eq!(reopened.profiles["F-NEON-01"].theme_preset, "graphite");
        assert_eq!(reopened.profiles["F-SOL-01"].theme_preset, "amber");
        assert_eq!(reopened.profiles["O-OWNER-01"].theme_preset, "slate");
        assert_eq!(reopened.profiles["A-ASTRA-01"].theme_preset, "cobalt");
    }

    #[test]
    fn wrong_role_mutation_and_unknown_permission_refuse() {
        let mut store = FourSeatStore::synthetic_four_seats();
        assert_eq!(store.mutate_theme(SeatRole::Sol, "F-NEON-01", "red", "edit_own_settings"), Err("wrong_role_mutation_refused"));
        assert_eq!(store.mutate_theme(SeatRole::Neon, "F-NEON-01", "red", "unknown_perm"), Err("permission_denied_no_action"));
        assert_eq!(store.profiles["F-NEON-01"].theme_preset, "emerald");
    }

    #[test]
    fn readiness_separate_from_generation_and_no_consent_reuse() {
        let mut store = FourSeatStore::synthetic_four_seats();
        store.profiles.get_mut("F-NEON-01").unwrap().model_readiness = "Unverified".into();
        let st = store.format_seat_status("F-NEON-01").unwrap();
        assert!(st.contains("readiness=Unverified") && st.contains("observed_generation=None observed") && st.contains("bg_dispatch=false"));
        store.profiles.get_mut("F-NEON-01").unwrap().consent_token_id = Some("tok-1".into());
        store.profiles.get_mut("F-SOL-01").unwrap().consent_token_id = Some("tok-1".into());
        assert_eq!(FourSeatStore::reopen_json(&store.serialize_json()), Err("cross_seat_consent_reuse_rejected"));
    }
}
