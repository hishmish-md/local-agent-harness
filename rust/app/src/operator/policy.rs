//! Process-local seat policy. A display slot selects preferences, never an authority.
use crate::views::seat_settings::{runtime::Authority, FourSeatStore, Pace};

// Explicit operator-slot -> settings identity. These are bindings, not administrator grants.
const IDS: [&str; 4] = ["F-NEON-01", "O-OWNER-01", "A-ASTRA-01", "F-SOL-01"];
#[derive(Clone, Copy, Debug)]
pub(super) struct Policy {
    pub cap: u32,
    pub pace: Pace,
}
pub(super) fn for_slot(store: &FourSeatStore, i: usize) -> Result<Policy, &'static str> {
    let seat = *IDS.get(i).ok_or("unknown_seat")?;
    let (cap, pace) = store.runtime_values(seat)?;
    Ok(Policy { cap, pace })
}

/// Optional admin-only launch override. Never persist it or accept a role from the request.
/// The syntax names one seat: --seat-runtime=F-NEON-01:4096:fast
fn configure(
    args: impl Iterator<Item = std::ffi::OsString>,
    admin: bool,
) -> Result<FourSeatStore, &'static str> {
    let mut store = FourSeatStore::synthetic_four_seats();
    let mut seen = std::collections::HashSet::new();
    for arg in args {
        let raw = arg.to_string_lossy();
        if !raw.starts_with("--seat-runtime") {
            continue;
        }
        if !admin {
            return Err("admin_required");
        }
        let spec = raw
            .strip_prefix("--seat-runtime=")
            .ok_or("invalid_runtime_option")?;
        let mut parts = spec.split(':');
        let id = parts.next().ok_or("unknown_seat")?;
        if !seen.insert(id.to_owned()) {
            return Err("duplicate_seat_policy");
        }
        let cap = match parts.next() {
            Some("2048") => 2048,
            Some("4096") => 4096,
            _ => return Err("invalid_context_cap"),
        };
        let pace = match parts.next() {
            Some("slow") => Pace::Slow,
            Some("fast") => Pace::Fast,
            _ => return Err("invalid_pace"),
        };
        if parts.next().is_some() {
            return Err("invalid_runtime_option");
        }
        // Authority valid only for this startup call, never serialized or exposed to UI.
        store.set_runtime(Authority::AdminUntil(1), 0, id, cap, pace)?;
    }
    Ok(store)
}
#[link(name = "shell32")]
extern "system" {
    fn IsUserAnAdmin() -> i32;
}
pub(super) fn current(slot: usize) -> Result<Policy, &'static str> {
    use std::sync::OnceLock;
    static STORE: OnceLock<Result<FourSeatStore, &'static str>> = OnceLock::new();
    let store = STORE
        .get_or_init(|| configure(std::env::args_os().skip(1), unsafe { IsUserAnAdmin() != 0 }))
        .as_ref()
        .map_err(|e| *e)?;
    for_slot(store, slot)
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    #[ignore = "requires explicit colocated pinned CPU runtime and local model"]
    fn live_high_cap_with_synthetic_admin_authority() {
        let store = configure(
            ["--seat-runtime=F-SOL-01:4096:fast".into()].into_iter(),
            true,
        )
        .unwrap();
        let seat = for_slot(&store, 3).unwrap();
        assert_eq!(seat.cap, 4096);
        assert_eq!(
            crate::qat::generate(seat.cap).as_deref(),
            Ok(crate::flow::DIGEST)
        );
    }
    #[test]
    fn request_is_not_authority() {
        let config = |arg: &str, admin| configure([arg.into()].into_iter(), admin);
        assert_eq!(
            config("--seat-runtime=O-OWNER-01:4096:fast", false).unwrap_err(),
            "admin_required"
        );
        for arg in [
            "--seat-runtime=X:2048:slow",
            "--seat-runtime=F-SOL-01:512:fast",
            "--seat-runtime=F-SOL-01:4096:x",
        ] {
            assert!(config(arg, true).is_err());
        }
        let store = config("--seat-runtime=F-SOL-01:4096:fast", true).unwrap();
        assert_eq!(for_slot(&store, 3).unwrap().cap, 4096);
        assert_eq!(for_slot(&store, 0).unwrap().cap, 2048);
    }
}
