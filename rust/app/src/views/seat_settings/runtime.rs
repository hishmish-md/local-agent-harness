use super::*;
/// Trusted service context, not a client request field or a persisted seat role.
/// Both timestamps must originate from the same monotonic service clock.
#[derive(Clone, Copy)]
pub enum Authority {
    SignedOut,
    Employee,
    AdminUntil(u64),
}
impl FourSeatStore {
    pub fn set_runtime(
        &mut self,
        actor: Authority,
        now: u64,
        seat: &str,
        limit: u64,
        pace: Pace,
    ) -> Result<(), &'static str> {
        if !matches!(actor, Authority::AdminUntil(expires) if now < expires) {
            return Err("admin_required");
        }
        let limit = cap(limit)?;
        let profile = self.profiles.get_mut(seat).ok_or("unknown_seat")?;
        profile.context_cap = limit;
        profile.pace = pace;
        Ok(())
    }
}

impl SeatProfile {
    /// Count the complete templated input (including policy, consent, tools and evidence)
    /// with the backend tokenizer. Never trim it here: ask for smaller input instead.
    pub fn check_budget(
        &self,
        templated_tokens: u64,
        backend_capacity: u64,
    ) -> Result<(), &'static str> {
        if self.consent_token_id.as_deref().unwrap_or("").is_empty() {
            return Err("fresh_consent_required");
        }
        if backend_capacity < self.context_cap {
            return Err("backend_capacity_unsupported");
        }
        if templated_tokens == 0 || templated_tokens > self.context_cap - 512 {
            return Err("clarification_required");
        }
        Ok(())
    }
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum WaitState {
    Waiting,
    Checking,
    Cancelled,
    TimedOut,
    Acted,
}

/// Driven on the controller event loop; no background timer survives a dropped run.
pub struct ReadinessWait {
    pace: Pace,
    state: std::cell::Cell<WaitState>,
    next_ms: std::cell::Cell<u64>,
}
impl SeatProfile {
    pub fn begin_wait(
        &self,
        templated_tokens: u64,
        backend_capacity: u64,
    ) -> Result<ReadinessWait, &'static str> {
        self.check_budget(templated_tokens, backend_capacity)?;
        Ok(ReadinessWait::after_approval(self.pace, 0))
    }
}
impl ReadinessWait {
    pub(crate) fn after_approval(pace: Pace, first_ms: u64) -> Self {
        Self {
            pace,
            state: WaitState::Waiting.into(),
            next_ms: first_ms.into(),
        }
    }
    pub fn state(&self) -> WaitState {
        self.state.get()
    }
    /// Stop or revoke must be delivered here before polling again.
    pub fn cancel(&self) {
        if matches!(self.state(), WaitState::Waiting | WaitState::Checking) {
            self.state.set(WaitState::Cancelled);
        }
    }
    /// Nonblocking readiness snapshot and action callback on the same event loop.
    pub fn poll(&self, elapsed_ms: u64, ready: impl FnOnce() -> bool, act: impl FnOnce()) {
        if self.state() != WaitState::Waiting {
            return;
        }
        if elapsed_ms >= 10_000 {
            self.state.set(WaitState::TimedOut);
            return;
        }
        if elapsed_ms < self.next_ms.get() {
            return;
        }
        self.state.set(WaitState::Checking);
        let observed = ready();
        if self.state() != WaitState::Checking {
            return;
        }
        if observed {
            self.state.set(WaitState::Acted);
            act();
        } else {
            self.next_ms.set(elapsed_ms + self.pace.interval_ms());
            self.state.set(WaitState::Waiting);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn bounded_waits_dispatch_once_or_not_at_all() {
        let mut s = FourSeatStore::synthetic_four_seats();
        let seat = "F-NEON-01";
        s.profiles.get_mut(seat).unwrap().consent_token_id = Some("fixture-session".into());
        for pace in [Pace::Slow, Pace::Fast] {
            s.set_runtime(Authority::AdminUntil(10), 1, seat, 2048, pace)
                .unwrap();
            for delay in [Some(0), Some(2000), Some(8000), None] {
                for stop in [false, true] {
                    let w = s.profiles[seat].begin_wait(100, 4096).unwrap();
                    let mut actions = vec![];
                    let mut probes = vec![];
                    for elapsed in (0..=12000).step_by(25) {
                        if stop && elapsed == 0 {
                            w.cancel();
                        }
                        w.poll(
                            elapsed,
                            || {
                                probes.push(elapsed);
                                delay.is_some_and(|d| elapsed >= d)
                            },
                            || actions.push(elapsed),
                        );
                    }
                    if let Some(d) = delay.filter(|_| !stop) {
                        assert_eq!(actions, [d]);
                    } else {
                        assert!(actions.is_empty());
                    }
                    if stop {
                        assert_eq!(w.state(), WaitState::Cancelled);
                        assert!(probes.is_empty());
                    } else if delay.is_none() {
                        assert_eq!(w.state(), WaitState::TimedOut);
                        assert_eq!(probes[1], if pace == Pace::Slow { 500 } else { 100 });
                    }
                }
            }
            let w = s.profiles[seat].begin_wait(100, 4096).unwrap();
            w.poll(
                0,
                || {
                    w.cancel();
                    true
                },
                || panic!("acted after revocation"),
            );
            w.poll(8000, || true, || panic!("late action"));
            assert_eq!(w.state(), WaitState::Cancelled);
        }
    }

    #[test]
    fn settings_round_trip_on_disk_without_a_grant_or_a_pending_wait() {
        let mut s = FourSeatStore::synthetic_four_seats();
        let seat = "F-SOL-01";
        s.set_runtime(Authority::AdminUntil(9), 2, seat, 4096, Pace::Fast)
            .unwrap();
        s.switch_seat(seat).unwrap();
        s.profiles.get_mut(seat).unwrap().consent_token_id = Some("synthetic-volatile".into());
        let wait = s.profiles[seat].begin_wait(300, 4096).unwrap();
        wait.poll(0, || false, || panic!("too early"));
        let path = std::env::temp_dir().join(format!(
            "role-policy-{}-{}.json",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        use std::io::Write;
        let mut f = std::fs::File::create_new(&path).unwrap();
        f.write_all(s.serialize_json().as_bytes()).unwrap();
        drop(f);
        drop(s);
        let bytes = std::fs::read_to_string(&path).unwrap();
        std::fs::remove_file(path).unwrap();
        let new = FourSeatStore::reopen_json(&bytes).unwrap();
        assert_eq!(new.active_seat, seat);
        assert_eq!(new.profiles[seat].context_cap, 4096);
        assert_eq!(new.profiles[seat].pace, Pace::Fast);
        assert!(matches!(
            new.profiles[seat].begin_wait(300, 4096),
            Err("fresh_consent_required")
        ));
    }

    #[test]
    fn budget_never_truncates_or_forgets_consent() {
        let mut s = FourSeatStore::synthetic_four_seats();
        for cap in [2048, 4096] {
            s.set_runtime(Authority::AdminUntil(1), 0, "F-NEON-01", cap, Pace::Fast)
                .unwrap();
            let p = s.profiles.get_mut("F-NEON-01").unwrap();
            assert_eq!(p.check_budget(1, cap), Err("fresh_consent_required"));
            p.consent_token_id = Some("fixture-session".into());
            for used in [cap - 512, cap - 511, u64::MAX] {
                let expected = if used == cap - 512 {
                    Ok(())
                } else {
                    Err("clarification_required")
                };
                assert_eq!(p.check_budget(used, cap), expected);
                assert_eq!(p.consent_token_id.as_deref(), Some("fixture-session"));
            }
            assert_eq!(p.check_budget(1, 512), Err("backend_capacity_unsupported"));
            p.consent_token_id = None;
        }
    }

    #[test]
    fn only_current_admin_can_apply_an_atomic_seat_policy() {
        let mut s = FourSeatStore::synthetic_four_seats();
        let seat = "F-NEON-01";
        let admin = Authority::AdminUntil(10);
        let before = s.serialize_json();
        for auth in [
            Authority::Employee,
            Authority::SignedOut,
            Authority::AdminUntil(4),
        ] {
            assert_eq!(
                s.set_runtime(auth, 4, seat, 4096, Pace::Fast),
                Err("admin_required")
            );
        }
        for cap in [0, 2047, 2049, 4097, u64::MAX] {
            assert!(s.set_runtime(admin, 4, seat, cap, Pace::Fast).is_err());
        }
        assert_eq!(s.serialize_json(), before);
        for cap in [4096, 2048] {
            s.set_runtime(admin, 4, seat, cap, Pace::Fast).unwrap();
            let reopened = FourSeatStore::reopen_json(&s.serialize_json()).unwrap();
            assert_eq!(reopened.profiles[seat].context_cap, cap);
            assert_eq!(reopened.profiles[seat].pace, Pace::Fast);
            assert_eq!(reopened.profiles["F-SOL-01"].pace, Pace::Slow);
        }
    }
}
