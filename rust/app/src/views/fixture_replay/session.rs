use super::store;
use std::time::{Duration, Instant};
#[derive(Clone, Copy)]
pub(super) struct Step {
    beta: bool,
    wait: u16,
}
impl Step {
    fn preset(beta: bool) -> Self {
        Self {
            beta,
            wait: if beta { 500 } else { 100 },
        }
    }
    pub(super) fn parts(self) -> (&'static str, u16) {
        (if self.beta { "Beta" } else { "Alpha" }, self.wait)
    }
    pub(super) fn parse(s: &str, wait: u16) -> Option<Self> {
        if !matches!(wait, 100 | 500) {
            return None;
        }
        Some(Self {
            beta: match s {
                "Beta" => true,
                "Alpha" => false,
                _ => return None,
            },
            wait,
        })
    }
    // Deterministic fixture readiness, measured from each step's virtual start.
    fn ready(self) -> bool {
        self.wait >= if self.beta { 250 } else { 50 }
    }
}
#[derive(Default)]
enum Recording {
    #[default]
    Off,
    Active(Instant),
    Paused(Instant),
}
#[derive(Default)]
enum Review {
    #[default]
    None,
    Preview(Instant),
    Approved(Instant),
}
#[derive(Default)]
pub(super) struct Session {
    record: Recording,
    plan: Vec<Step>,
    saved: Option<Vec<u8>>,
    previous: Option<Vec<Step>>,
    review: Review,
    alpha: u32,
    beta: u32,
}
impl Session {
    pub(super) fn command(&mut self, id: usize, now: Instant) -> String {
        use Recording::*;
        if matches!(self.record,Active(end)|Paused(end) if now>=end) {
            self.discard();
        }
        let until = now + Duration::from_secs(60);
        match id {
            200 => {
                self.discard();
                self.record = Active(until);
                "Recording"
            }
            201 => {
                self.review = Review::None;
                if !matches!(self.record, Off) {
                    self.discard();
                }
                "Refused / revoked"
            }
            202 | 203 if !matches!(self.record, Active(_)) => "Not recording",
            203 => "Excluded: password field",
            202 if self.plan.len() >= 8 => "Step limit (8)",
            202 => {
                self.plan.push(Step::preset(false));
                return format!("Recorded steps={}", self.plan.len());
            }
            204 => {
                if let Active(end) = self.record {
                    self.record = Paused(end);
                    "Paused"
                } else {
                    "Not recording"
                }
            }
            205 => {
                if let Paused(end) = self.record {
                    self.record = Active(end);
                    "Recording"
                } else {
                    "Not recording"
                }
            }
            207 if matches!(self.record, Off) => "Not recording",
            207 => {
                self.record = Off;
                if self.plan.is_empty() {
                    return "Empty; not saved".into();
                }
                match store::save(&self.plan, None) {
                    Ok(b) => {
                        self.saved = Some(b);
                        "Saved"
                    }
                    Err(_) => {
                        self.discard();
                        "Cannot save"
                    }
                }
            }
            212 => {
                self.discard();
                if let Some((p, previous, b)) = store::open() {
                    self.previous = previous;
                    self.plan = p;
                    self.saved = Some(b);
                    "Opened; fresh dry-run and approval required"
                } else {
                    "Cannot open"
                }
            }
            211 if !matches!(self.review,Review::Approved(end) if now<end) => {
                self.review = Review::None;
                "Fresh approval required"
            }
            206 | 208..=211 | 214 if self.saved.is_none() => "No saved skill",
            206 | 208..=211 | 214 if store::blob().ok().as_ref() != self.saved.as_ref() => {
                self.discard();
                "Saved skill changed"
            }
            206 | 208 => {
                self.review = Review::None;
                let mut edited = self.plan.clone();
                if id == 208 {
                    edited[0] = Step::preset(!edited[0].beta);
                } else {
                    edited[0].wait = if edited[0].wait == 100 { 500 } else { 100 };
                }
                match store::save(&edited, Some(&self.plan)) {
                    Ok(b) => {
                        self.previous = Some(std::mem::replace(&mut self.plan, edited));
                        self.saved = Some(b);
                        if id == 208 {
                            "Edited first selector and wait"
                        } else {
                            "Edited wait"
                        }
                    }
                    Err(_) => "Cannot save",
                }
            }
            214 => {
                self.review = Review::None;
                let Some(previous) = &self.previous else {
                    return "No previous version".into();
                };
                match store::save(previous, None) {
                    Ok(b) => {
                        self.saved = Some(b);
                        self.plan = self.previous.take().unwrap();
                        "Rolled back; fresh dry-run and approval required"
                    }
                    Err(_) => "Cannot save",
                }
            }
            209 => {
                if let Some(s) = self.plan.iter().find(|s| !s.ready()) {
                    self.review = Review::None;
                    return format!("Timeout: {}", s.parts().0);
                }
                self.review = Review::Preview(until);
                return format!(
                    "Dry-run: {}",
                    self.plan
                        .iter()
                        .map(|s| {
                            let (n, w) = s.parts();
                            format!("{n}@{w}")
                        })
                        .collect::<Vec<_>>()
                        .join(", ")
                );
            }
            210 => {
                if matches!(self.review,Review::Preview(end) if now<end) {
                    self.review = Review::Approved(until);
                    "Approved for one fixture replay"
                } else {
                    self.review = Review::None;
                    "Dry-run required"
                }
            }
            211 => {
                self.review = Review::None;
                for step in &self.plan {
                    if step.beta {
                        self.beta += 1;
                    } else {
                        self.alpha += 1;
                    }
                }
                return format!("Replayed: Beta={} Alpha={}", self.beta, self.alpha);
            }
            _ => "Unknown fixture command",
        }
        .into()
    }
    fn discard(&mut self) {
        self.review = Review::None;
        self.record = Recording::Off;
        self.saved = None;
        self.previous = None;
        self.plan.clear();
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn pause_does_not_extend_scope_and_expiry_discards_unsaved_steps() {
        let start = Instant::now();
        let mut s = Session::default();
        s.command(200, start);
        s.command(202, start);
        s.command(204, start);
        assert_eq!(
            s.command(205, start + Duration::from_secs(60)),
            "Not recording"
        );
        assert!(s.plan.is_empty());
        assert_eq!(
            s.command(207, start + Duration::from_secs(61)),
            "Not recording"
        );
    }
    #[test]
    fn expired_replay_authorization_dispatches_nothing() {
        let now = Instant::now();
        let mut s = Session {
            plan: vec![Step::preset(false)],
            review: Review::Approved(now),
            ..Default::default()
        };
        assert_eq!(s.command(211, now), "Fresh approval required");
        assert_eq!((s.alpha, s.beta), (0, 0));
    }
}
